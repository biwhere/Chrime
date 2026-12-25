use crate::config::{user_data_dir, INTERNAL_SCHEME};
use crate::win32_util::{process_memory_kb, to_wide};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{mpsc, Arc, RwLock};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    CreateCoreWebView2EnvironmentWithOptions, ICoreWebView2Controller,
    ICoreWebView2CustomSchemeRegistration, ICoreWebView2Environment, ICoreWebView2Environment10,
    ICoreWebView2Environment8, ICoreWebView2EnvironmentOptions,
    COREWEBVIEW2_PROCESS_KIND_BROWSER, COREWEBVIEW2_PROCESS_KIND_GPU,
    COREWEBVIEW2_PROCESS_KIND_PPAPI_BROKER, COREWEBVIEW2_PROCESS_KIND_PPAPI_PLUGIN,
    COREWEBVIEW2_PROCESS_KIND_RENDERER, COREWEBVIEW2_PROCESS_KIND_UTILITY,
    COREWEBVIEW2_SCROLLBAR_STYLE_FLUENT_OVERLAY,
};
use webview2_com::{
    wait_with_pump, CoreWebView2CustomSchemeRegistration, CoreWebView2EnvironmentOptions,
    CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler,
};
use windows::core::{Interface, PCWSTR};
use windows::Win32::Foundation::HWND;

/// Thread-safe runtime flags readable directly inside WebView2 COM callbacks
#[derive(Clone)]
pub struct RuntimeFlags {
    pub adblock_enabled: Arc<AtomicBool>,
    pub do_not_track: Arc<AtomicBool>,
    pub download_dir: Arc<RwLock<PathBuf>>,
    pub ask_download_location: Arc<AtomicBool>,
    pub theme: Arc<RwLock<String>>,
    pub user_agent_override: Arc<RwLock<String>>,
    pub ext_js: Arc<RwLock<String>>,
    pub ext_css: Arc<RwLock<String>>,
}

impl RuntimeFlags {
    pub fn new(
        adblock: bool,
        dnt: bool,
        dl_dir: PathBuf,
        ask_dl: bool,
        theme: String,
        ua: String,
    ) -> Self {
        Self {
            adblock_enabled: Arc::new(AtomicBool::new(adblock)),
            do_not_track: Arc::new(AtomicBool::new(dnt)),
            download_dir: Arc::new(RwLock::new(dl_dir)),
            ask_download_location: Arc::new(AtomicBool::new(ask_dl)),
            theme: Arc::new(RwLock::new(theme)),
            user_agent_override: Arc::new(RwLock::new(ua)),
            ext_js: Arc::new(RwLock::new(String::new())),
            ext_css: Arc::new(RwLock::new(String::new())),
        }
    }

    pub fn current_theme(&self) -> String {
        self.theme
            .read()
            .map(|t| t.clone())
            .unwrap_or_else(|_| "dark".into())
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ChromiumProcessRow {
    pub pid: u32,
    pub kind: String,
    pub memory_kb: u64,
}

#[derive(Clone)]
pub struct ChromiumEnv {
    pub env: ICoreWebView2Environment,
    pub browser_version: String,
}

impl ChromiumEnv {
    /// Initialize the shared Chromium WebView2 environment with real `chrime://` scheme & Chrome Extensions enabled
    pub fn create() -> Result<Self, String> {
        let data_dir = user_data_dir().join("Chromium");
        let _ = std::fs::create_dir_all(&data_dir);
        let data_w = to_wide(&data_dir.to_string_lossy());

        let scheme_reg: ICoreWebView2CustomSchemeRegistration =
            CoreWebView2CustomSchemeRegistration::new(INTERNAL_SCHEME.to_string()).into();
        unsafe {
            let _ = scheme_reg.SetTreatAsSecure(true);
            let _ = scheme_reg.SetHasAuthorityComponent(true);
        }

        let opts_impl = CoreWebView2EnvironmentOptions::default();
        unsafe {
            opts_impl.set_are_browser_extensions_enabled(true);
            opts_impl.set_language("en-US".to_string());
            opts_impl.set_scheme_registrations(vec![Some(scheme_reg)]);
            opts_impl.set_scroll_bar_style(COREWEBVIEW2_SCROLLBAR_STYLE_FLUENT_OVERLAY);
            // Keep WebView2 clean like Google Chrome without Edge-specific side overlays
            opts_impl.set_additional_browser_arguments(
                "--disable-features=msEdgeMouseGestureDefaultEnabled,msSmartScreenProtection".to_string(),
            );
        }
        let opts: ICoreWebView2EnvironmentOptions = opts_impl.into();

        let (tx, rx) = mpsc::channel::<Result<ICoreWebView2Environment, String>>();
        let handler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
            move |err, env_opt| {
                let res = match (err, env_opt) {
                    (Ok(()), Some(e)) => Ok(e),
                    (Err(e), _) => Err(format!("WebView2 environment error: {}", e)),
                    _ => Err("WebView2 environment returned None".into()),
                };
                let _ = tx.send(res);
                Ok(())
            },
        ));

        unsafe {
            CreateCoreWebView2EnvironmentWithOptions(
                PCWSTR::null(),
                PCWSTR(data_w.as_ptr()),
                &opts,
                &handler,
            )
            .map_err(|e| format!("CreateCoreWebView2EnvironmentWithOptions failed: {}", e))?;
        }

        let env = wait_with_pump(rx)
            .map_err(|e| format!("WebView2 pump failed: {}", e))??;

        let browser_version = unsafe {
            let mut p = windows::core::PWSTR::null();
            if env.BrowserVersionString(&mut p).is_ok() {
                crate::win32_util::take_pwstr(p)
            } else {
                "Chromium".into()
            }
        };

        Ok(Self { env, browser_version })
    }

    pub fn create_controller(
        &self,
        parent_hwnd: HWND,
        is_incognito: bool,
        on_ready: impl FnOnce(Option<ICoreWebView2Controller>) + 'static,
    ) {
        let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
            move |_err, ctrl_opt| {
                on_ready(ctrl_opt);
                Ok(())
            },
        ));

        let started = if let Ok(env10) = self.env.cast::<ICoreWebView2Environment10>() {
            if let Ok(opts) = unsafe { env10.CreateCoreWebView2ControllerOptions() } {
                unsafe {
                    let _ = opts.SetIsInPrivateModeEnabled(is_incognito);
                    env10
                        .CreateCoreWebView2ControllerWithOptions(parent_hwnd, &opts, &handler)
                        .is_ok()
                }
            } else {
                false
            }
        } else {
            false
        };

        if !started {
            let _ = unsafe { self.env.CreateCoreWebView2Controller(parent_hwnd, &handler) };
        }
    }

    /// Real Chromium OS process list with live working-set memory (for `chrime://tasks`)
    pub fn process_infos(&self) -> Vec<ChromiumProcessRow> {
        let mut rows = Vec::new();
        // Include Chrime browser process itself first
        let my_pid = std::process::id();
        rows.push(ChromiumProcessRow {
            pid: my_pid,
            kind: "Chrime Browser (Main UI)".into(),
            memory_kb: process_memory_kb(my_pid),
        });

        let Ok(env8) = self.env.cast::<ICoreWebView2Environment8>() else {
            return rows;
        };
        let Ok(list) = (unsafe { env8.GetProcessInfos() }) else {
            return rows;
        };
        let mut count = 0u32;
        if unsafe { list.Count(&mut count) }.is_err() {
            return rows;
        }
        for i in 0..count {
            if let Ok(info) = unsafe { list.GetValueAtIndex(i) } {
                let mut pid = 0i32;
                let mut kind = COREWEBVIEW2_PROCESS_KIND_BROWSER;
                let _ = unsafe { info.ProcessId(&mut pid) };
                let _ = unsafe { info.Kind(&mut kind) };
                let kind_str = if kind == COREWEBVIEW2_PROCESS_KIND_BROWSER {
                    "Chromium Browser Engine"
                } else if kind == COREWEBVIEW2_PROCESS_KIND_RENDERER {
                    "Tab Renderer"
                } else if kind == COREWEBVIEW2_PROCESS_KIND_GPU {
                    "GPU Process"
                } else if kind == COREWEBVIEW2_PROCESS_KIND_UTILITY {
                    "Network / Storage Utility"
                } else if kind == COREWEBVIEW2_PROCESS_KIND_PPAPI_PLUGIN
                    || kind == COREWEBVIEW2_PROCESS_KIND_PPAPI_BROKER
                {
                    "Plugin"
                } else {
                    "Chromium Helper"
                };
                let upid = pid.max(0) as u32;
                rows.push(ChromiumProcessRow {
                    pid: upid,
                    kind: kind_str.into(),
                    memory_kb: process_memory_kb(upid),
                });
            }
        }
        rows
    }
}

use crate::adblock;
use crate::config::extract_internal_route;
use crate::engine::env::{ChromiumEnv, RuntimeFlags};
use crate::pages;
use crate::theme::ThemePalette;
use crate::ui::d2d::D2dResources;
use crate::ui::popup_browser::spawn_popup_browser_window;
use crate::win32_util::{create_mem_stream, read_istream_bytes, take_pwstr, to_wide};
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::Ordering;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2, ICoreWebView2Controller, ICoreWebView2Controller2, ICoreWebView2Deferral,
    ICoreWebView2DownloadOperation, ICoreWebView2NewWindowRequestedEventArgs,
    ICoreWebView2PermissionRequestedEventArgs, ICoreWebView2Profile2, ICoreWebView2Profile7,
    ICoreWebView2Settings6, ICoreWebView2_12, ICoreWebView2_13, ICoreWebView2_15, ICoreWebView2_16,
    ICoreWebView2_2, ICoreWebView2_4, ICoreWebView2_8, COREWEBVIEW2_COLOR,
    COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED, COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS,
    COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN,
    COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN, COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC,
    COREWEBVIEW2_PERMISSION_KIND_CAMERA, COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ,
    COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION, COREWEBVIEW2_PERMISSION_KIND_MICROPHONE,
    COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS, COREWEBVIEW2_PERMISSION_STATE_ALLOW,
    COREWEBVIEW2_PERMISSION_STATE_DENY, COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK,
    COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT, COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
};
use webview2_com::{
    AcceleratorKeyPressedEventHandler, BrowserExtensionEnableCompletedHandler,
    BrowserExtensionRemoveCompletedHandler, BytesReceivedChangedEventHandler,
    ClearBrowsingDataCompletedHandler, ContainsFullScreenElementChangedEventHandler,
    DocumentTitleChangedEventHandler, DownloadStartingEventHandler, FaviconChangedEventHandler,
    FocusChangedEventHandler, GetFaviconCompletedHandler, HistoryChangedEventHandler,
    IsDocumentPlayingAudioChangedEventHandler, NavigationCompletedEventHandler,
    NavigationStartingEventHandler, NewWindowRequestedEventHandler,
    PermissionRequestedEventHandler, ProfileAddBrowserExtensionCompletedHandler,
    ProfileGetBrowserExtensionsCompletedHandler, SourceChangedEventHandler, StateChangedEventHandler,
    StatusBarTextChangedEventHandler, WebMessageReceivedEventHandler,
    WebResourceRequestedEventHandler, WindowCloseRequestedEventHandler,
};
use windows::core::{w, Interface, PCWSTR, PWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub const WM_APP_ENGINE_EVENT: u32 = WM_APP + 102;

pub enum EngineEvent {
    TabReady {
        tab_id: String,
        controller: ICoreWebView2Controller,
        core: ICoreWebView2,
        pending_new_window: Option<(ICoreWebView2NewWindowRequestedEventArgs, ICoreWebView2Deferral)>,
    },
    TitleChanged {
        tab_id: String,
        title: String,
    },
    SourceChanged {
        tab_id: String,
        url: String,
    },
    LoadingChanged {
        tab_id: String,
        loading: bool,
    },
    HistoryChanged {
        tab_id: String,
        can_back: bool,
        can_forward: bool,
    },
    FaviconUpdated {
        tab_id: String,
        uri: String,
        png_bytes: Option<Vec<u8>>,
    },
    AudibleChanged {
        tab_id: String,
        audible: bool,
    },
    StatusBarChanged {
        tab_id: String,
        text: String,
    },
    FullScreenChanged {
        tab_id: String,
        fullscreen: bool,
    },
    WebViewGotFocus,
    WindowCloseRequested {
        tab_id: String,
    },
    AdBlocked {
        tab_id: String,
    },
    Shortcut {
        action: String,
    },
    NewTabRequested {
        url: String,
        args: ICoreWebView2NewWindowRequestedEventArgs,
        deferral: ICoreWebView2Deferral,
    },
    PermissionRequested {
        origin: String,
        kind_label: String,
        kind_key: String,
        args: ICoreWebView2PermissionRequestedEventArgs,
        deferral: ICoreWebView2Deferral,
    },
    DownloadUpdated {
        id: String,
        filename: String,
        url: String,
        file_path: String,
        total_bytes: u64,
        received_bytes: u64,
        state: String,
        mime_type: String,
    },
    WebMessage {
        tab_id: String,
        body: String,
    },
    ChromeExtensionLoaded {
        id: String,
        name: String,
        version: String,
        description: String,
        icon_data: String,
        action_icon_png: Option<Vec<u8>>,
        default_popup: String,
        default_title: String,
        options_page: String,
        source_path: String,
        enabled: bool,
        is_reload: bool,
    },
    ChromeExtensionsSynced {
        items: Vec<(String, String, bool)>,
    },
    ExtensionBadgeUpdated {
        ext_id: String,
        text: String,
        color: Option<[u8; 4]>,
        title: Option<String>,
    },
    ExtBridgeReady {
        ext_id: String,
        bridge: ExtBadgeBridge,
    },
    ExtPopupClosed {
        ext_id: String,
    },
    ExtensionNotice {
        message: String,
        is_error: bool,
    },
    ExtPopupOpenTab {
        url: String,
    },
}

thread_local! {
    static ENGINE_EVENTS: RefCell<HashMap<isize, VecDeque<EngineEvent>>> = RefCell::new(HashMap::new());
    static LIVE_DOWNLOADS: RefCell<HashMap<String, ICoreWebView2DownloadOperation>> = RefCell::new(HashMap::new());
}

pub fn emit_engine_event(owner: HWND, evt: EngineEvent) {
    ENGINE_EVENTS.with(|q| {
        q.borrow_mut()
            .entry(owner.0 as isize)
            .or_default()
            .push_back(evt);
    });
    unsafe {
        let _ = PostMessageW(Some(owner), WM_APP_ENGINE_EVENT, WPARAM(0), LPARAM(0));
    }
}

pub fn drain_engine_events(owner: HWND) -> Vec<EngineEvent> {
    ENGINE_EVENTS.with(|q| {
        q.borrow_mut()
            .remove(&(owner.0 as isize))
            .map(|d| d.into_iter().collect())
            .unwrap_or_default()
    })
}

pub fn cancel_live_download(id: &str) {
    LIVE_DOWNLOADS.with(|m| {
        if let Some(op) = m.borrow().get(id) {
            unsafe {
                let _ = op.Cancel();
            }
        }
    });
}

pub fn pause_live_download(id: &str) {
    LIVE_DOWNLOADS.with(|m| {
        if let Some(op) = m.borrow().get(id) {
            unsafe {
                let _ = op.Pause();
            }
        }
    });
}

pub fn resume_live_download(id: &str) {
    LIVE_DOWNLOADS.with(|m| {
        if let Some(op) = m.borrow().get(id) {
            unsafe {
                let _ = op.Resume();
            }
        }
    });
}

pub struct WebTabHost {
    pub controller: Option<ICoreWebView2Controller>,
    pub core: Option<ICoreWebView2>,
    pub pending_url: Option<String>,
    pub pending_bounds: RECT,
    pub pending_visible: bool,
    pub pending_zoom: f64,
}

impl WebTabHost {
    pub fn new(initial_url: Option<String>, bounds: RECT, visible: bool, zoom: f64) -> Self {
        Self {
            controller: None,
            core: None,
            pending_url: initial_url,
            pending_bounds: bounds,
            pending_visible: visible,
            pending_zoom: zoom,
        }
    }

    pub fn set_bounds(&mut self, rc: RECT) {
        self.pending_bounds = rc;
        if let Some(ctrl) = &self.controller {
            unsafe {
                let _ = ctrl.SetBounds(rc);
            }
        }
    }

    pub fn set_visible(&mut self, vis: bool) {
        self.pending_visible = vis;
        if let Some(ctrl) = &self.controller {
            unsafe {
                let _ = ctrl.SetIsVisible(vis);
            }
        }
    }

    pub fn focus(&self) {
        if let Some(ctrl) = &self.controller {
            unsafe {
                let _ = ctrl.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
            }
        }
    }

    pub fn navigate(&mut self, url: &str) {
        if let Some(core) = &self.core {
            let w = to_wide(url);
            unsafe {
                let _ = core.Navigate(PCWSTR(w.as_ptr()));
            }
        } else {
            self.pending_url = Some(url.to_string());
        }
    }

    pub fn reload(&self, ignore_cache: bool) {
        if let Some(core) = &self.core {
            if ignore_cache {
                self.eval_script("location.reload(true);");
            } else {
                unsafe {
                    let _ = core.Reload();
                }
            }
        }
    }

    pub fn stop(&self) {
        if let Some(core) = &self.core {
            unsafe {
                let _ = core.Stop();
            }
        }
    }

    pub fn go_back(&self) {
        if let Some(core) = &self.core {
            unsafe {
                let _ = core.GoBack();
            }
        }
    }

    pub fn go_forward(&self) {
        if let Some(core) = &self.core {
            unsafe {
                let _ = core.GoForward();
            }
        }
    }

    pub fn set_zoom(&mut self, factor: f64) {
        self.pending_zoom = factor;
        if let Some(ctrl) = &self.controller {
            unsafe {
                let _ = ctrl.SetZoomFactor(factor);
            }
        }
    }

    pub fn set_muted(&self, muted: bool) {
        if let Some(core) = &self.core {
            if let Ok(core8) = core.cast::<ICoreWebView2_8>() {
                unsafe {
                    let _ = core8.SetIsMuted(muted);
                }
            }
        }
    }

    pub fn open_devtools(&self) {
        if let Some(core) = &self.core {
            unsafe {
                let _ = core.OpenDevToolsWindow();
            }
        }
    }

    pub fn show_print_ui(&self) {
        if let Some(core) = &self.core {
            if let Ok(core16) = core.cast::<ICoreWebView2_16>() {
                unsafe {
                    let _ = core16.ShowPrintUI(COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER);
                }
            } else {
                self.eval_script("window.print();");
            }
        }
    }

    pub fn eval_script(&self, js: &str) {
        if let Some(core) = &self.core {
            let w = to_wide(js);
            unsafe {
                let _ = core.ExecuteScript(PCWSTR(w.as_ptr()), None);
            }
        }
    }

    pub fn set_default_bg(&self, r: u8, g: u8, b: u8) {
        if let Some(ctrl) = &self.controller {
            if let Ok(ctrl2) = ctrl.cast::<ICoreWebView2Controller2>() {
                unsafe {
                    let _ = ctrl2.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR {
                        A: 255,
                        R: r,
                        G: g,
                        B: b,
                    });
                }
            }
        }
    }

    pub fn apply_theme(&self, palette: &ThemePalette, is_internal: bool) {
        if is_internal {
            let (r, g, b) = palette.webview_bg_rgb();
            self.set_default_bg(r, g, b);
        } else {
            // Standard Chromium HTML canvas color for external websites (matches Google Chrome)
            self.set_default_bg(255, 255, 255);
        }
        if let Some(core) = &self.core {
            if let Ok(core13) = core.cast::<ICoreWebView2_13>() {
                if let Ok(profile) = unsafe { core13.Profile() } {
                    let scheme = if palette.is_dark {
                        COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK
                    } else {
                        COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT
                    };
                    unsafe {
                        let _ = profile.SetPreferredColorScheme(scheme);
                    }
                }
            }
        }
    }

    pub fn clear_browsing_data(&self) {
        let Some(core) = &self.core else { return };
        if let Ok(core2) = core.cast::<ICoreWebView2_2>() {
            if let Ok(cm) = unsafe { core2.CookieManager() } {
                unsafe {
                    let _ = cm.DeleteAllCookies();
                }
            }
        }
        if let Ok(core13) = core.cast::<ICoreWebView2_13>() {
            if let Ok(profile) = unsafe { core13.Profile() } {
                if let Ok(profile2) = profile.cast::<ICoreWebView2Profile2>() {
                    let h = ClearBrowsingDataCompletedHandler::create(Box::new(|_| Ok(())));
                    unsafe {
                        let _ = profile2.ClearBrowsingDataAll(&h);
                    }
                }
            }
        }
    }

    pub fn close(&mut self) {
        if let Some(ctrl) = self.controller.take() {
            unsafe {
                let _ = ctrl.Close();
            }
        }
        self.core = None;
    }
}

impl Drop for WebTabHost {
    fn drop(&mut self) {
        self.close();
    }
}

pub fn build_tab_init_script(ext_js: &str, ext_css: &str) -> String {
    let css_json = serde_json::to_string(ext_css).unwrap_or_else(|_| "\"\"".into());
    format!(
        r#"(function() {{
  if (window.__chrimeV2Init) return;
  window.__chrimeV2Init = true;
  const post = (obj) => {{
    try {{ window.chrome && window.chrome.webview && window.chrome.webview.postMessage(JSON.stringify(obj)); }} catch (_) {{}}
  }};

  // Inject enabled user-extension CSS
  const extCss = {css_json};
  if (extCss && extCss.trim().length > 0) {{
    const applyCss = () => {{
      if (document.getElementById('__chrime_ext_css')) return;
      const st = document.createElement('style');
      st.id = '__chrime_ext_css';
      st.textContent = extCss;
      (document.head || document.documentElement).appendChild(st);
    }};
    if (document.head || document.documentElement) applyCss();
    document.addEventListener('DOMContentLoaded', applyCss, {{ once: true }});
  }}

  // Find-in-page with live match count reporting
  window.__chrimeFind = (text, forward) => {{
    if (!text) {{
      try {{ window.getSelection()?.removeAllRanges(); }} catch (_) {{}}
      post({{ __chrime_find_result: '' }});
      return;
    }}
    let total = 0;
    try {{
      const bodyText = (document.body && document.body.innerText) || '';
      const esc = text.replace(/[.*+?^${{}}()|[\]\\]/g, '\\$&');
      const m = bodyText.match(new RegExp(esc, 'gi'));
      total = m ? m.length : 0;
    }} catch (_) {{}}
    let found = false;
    try {{
      found = window.find(text, false, !forward, true, false, true, false);
    }} catch (_) {{}}
    post({{ __chrime_find_result: total > 0 ? (found ? total + ' matches' : '0/' + total) : '0/0' }});
  }};

  // Detect signed-in Google account on Google account surfaces only
  try {{
    const host = (location.hostname || '').toLowerCase();
    if (host === 'www.google.com' || host === 'myaccount.google.com' || host === 'accounts.google.com') {{
      let sentKey = '';
      const scan = () => {{
        try {{
          const els = document.querySelectorAll('[aria-label*="@"]');
          for (const el of els) {{
            const lbl = el.getAttribute('aria-label') || '';
            const m = lbl.match(/(?:Google Account|Akun Google)\s*:\s*([^(]+?)\s*\(([^)\s]+@[^)\s]+)\)/i);
            if (m) {{
              const name = m[1].trim();
              const email = m[2].trim();
              const img = el.querySelector('img[src*="googleusercontent.com"]')
                || document.querySelector('img[src*="googleusercontent.com/a"]');
              const avatar_url = img ? img.src : '';
              const key = email + '|' + name + '|' + avatar_url;
              if (key !== sentKey) {{
                sentKey = key;
                post({{ __chrime_google_account: {{ name, email, avatar_url }} }});
              }}
              return;
            }}
          }}
        }} catch (_) {{}}
      }};
      if (document.readyState === 'complete' || document.readyState === 'interactive') {{
        setTimeout(scan, 800);
        setTimeout(scan, 2400);
      }} else {{
        window.addEventListener('DOMContentLoaded', () => {{
          setTimeout(scan, 800);
          setTimeout(scan, 2400);
        }}, {{ once: true }});
      }}
    }}
  }} catch (_) {{}}

  try {{ {ext_js} }} catch (_) {{}}
}})();"#,
        css_json = css_json,
        ext_js = ext_js
    )
}

/// Spawn a tab's WebView2 controller asynchronously and attach ALL native Chromium event hooks
pub fn spawn_tab_webview(
    owner_hwnd: HWND,
    env: ChromiumEnv,
    d2d: Rc<D2dResources>,
    flags: RuntimeFlags,
    is_incognito: bool,
    tab_id: String,
    palette: ThemePalette,
    starts_internal: bool,
    pending_new_window: Option<(ICoreWebView2NewWindowRequestedEventArgs, ICoreWebView2Deferral)>,
) {
    let owner_raw = owner_hwnd.0 as isize;
    let env_clone = env.clone();
    env.create_controller(owner_hwnd, is_incognito, move |ctrl_opt| {
        let owner = HWND(owner_raw as *mut _);
        let Some(ctrl) = ctrl_opt else {
            if let Some((args, def)) = pending_new_window {
                unsafe {
                    let _ = args.SetHandled(false);
                    let _ = def.Complete();
                }
            }
            return;
        };

        let Ok(core) = (unsafe { ctrl.CoreWebView2() }) else {
            if let Some((args, def)) = pending_new_window {
                unsafe {
                    let _ = args.SetHandled(false);
                    let _ = def.Complete();
                }
            }
            return;
        };

        // Use theme background for chrime:// internal pages (zero flash), standard white canvas for external web pages!
        let (r, g, b) = if starts_internal {
            palette.webview_bg_rgb()
        } else {
            (255, 255, 255)
        };
        if let Ok(ctrl2) = ctrl.cast::<ICoreWebView2Controller2>() {
            unsafe {
                let _ = ctrl2.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR {
                    A: 255,
                    R: r,
                    G: g,
                    B: b,
                });
            }
        }
        if let Ok(core13) = core.cast::<ICoreWebView2_13>() {
            if let Ok(profile) = unsafe { core13.Profile() } {
                let scheme = if palette.is_dark {
                    COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK
                } else {
                    COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT
                };
                unsafe {
                    let _ = profile.SetPreferredColorScheme(scheme);
                }
            }
        }

        // Settings
        if let Ok(settings) = unsafe { core.Settings() } {
            unsafe {
                let _ = settings.SetIsWebMessageEnabled(true);
                let _ = settings.SetAreDevToolsEnabled(true);
                let _ = settings.SetAreDefaultContextMenusEnabled(true);
                let _ = settings.SetIsStatusBarEnabled(false); // We render native Chrome StatusBubble!
                let _ = settings.SetIsZoomControlEnabled(true);
                let _ = settings.SetIsBuiltInErrorPageEnabled(true);
                let _ = settings.SetAreDefaultScriptDialogsEnabled(true);
            }
            if let Ok(s6) = settings.cast::<ICoreWebView2Settings6>() {
                unsafe {
                    let _ = s6.SetIsSwipeNavigationEnabled(true);
                    let _ = s6.SetIsPinchZoomEnabled(true);
                }
            }
            if let Ok(s2) = settings.cast::<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Settings2>() {
                if let Ok(ua) = flags.user_agent_override.read() {
                    if !ua.trim().is_empty() {
                        let w = to_wide(ua.trim());
                        unsafe {
                            let _ = s2.SetUserAgent(PCWSTR(w.as_ptr()));
                        }
                    }
                }
            }
        }

        // Inject init script
        let (ejs, ecss) = (
            flags.ext_js.read().map(|s| s.clone()).unwrap_or_default(),
            flags.ext_css.read().map(|s| s.clone()).unwrap_or_default(),
        );
        let init_js = build_tab_init_script(&ejs, &ecss);
        let init_w = to_wide(&init_js);
        unsafe {
            let _ = core.AddScriptToExecuteOnDocumentCreated(PCWSTR(init_w.as_ptr()), None);
        }

        // 1. GotFocus -> dismiss popups & unfocus native Omnibox immediately!
        {
            let mut tok = 0i64;
            let h = FocusChangedEventHandler::create(Box::new(move |_, _| {
                emit_engine_event(owner, EngineEvent::WebViewGotFocus);
                Ok(())
            }));
            unsafe {
                let _ = ctrl.add_GotFocus(&h, &mut tok);
            }
        }

        // 2. Native Chromium AcceleratorKeyPressed -> browser shortcuts work on ALL pages/PDFs/videos!
        {
            let mut tok = 0i64;
            let h = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args_opt| {
                let Some(args) = args_opt else { return Ok(()) };
                let mut kind = COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN;
                let mut vk = 0u32;
                unsafe {
                    let _ = args.KeyEventKind(&mut kind);
                    let _ = args.VirtualKey(&mut vk);
                }
                if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                    && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN
                {
                    return Ok(());
                }
                let ctrl_down = unsafe { (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0 };
                let shift_down = unsafe { (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0 };
                let alt_down = unsafe { (GetKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0 };

                if let Some(action) = map_browser_shortcut(vk as u16, ctrl_down, shift_down, alt_down) {
                    unsafe {
                        let _ = args.SetHandled(true);
                    }
                    emit_engine_event(owner, EngineEvent::Shortcut { action });
                }
                Ok(())
            }));
            unsafe {
                let _ = ctrl.add_AcceleratorKeyPressed(&h, &mut tok);
            }
        }

        // 3. NavigationStarting / NavigationCompleted
        {
            let tid = tab_id.clone();
            let mut tok = 0i64;
            let h = NavigationStartingEventHandler::create(Box::new(move |_, args_opt| {
                if let Some(a) = args_opt {
                    let mut p = PWSTR::null();
                    if unsafe { a.Uri(&mut p) }.is_ok() {
                        let u = unsafe { take_pwstr(p) };
                        if !u.is_empty() {
                            emit_engine_event(owner, EngineEvent::SourceChanged { tab_id: tid.clone(), url: u });
                        }
                    }
                }
                emit_engine_event(owner, EngineEvent::LoadingChanged { tab_id: tid.clone(), loading: true });
                Ok(())
            }));
            unsafe {
                let _ = core.add_NavigationStarting(&h, &mut tok);
            }
        }
        {
            let tid = tab_id.clone();
            let mut tok = 0i64;
            let h = NavigationCompletedEventHandler::create(Box::new(move |sender, _| {
                if let Some(wv) = sender {
                    let mut p = PWSTR::null();
                    if unsafe { wv.Source(&mut p) }.is_ok() {
                        let u = unsafe { take_pwstr(p) };
                        if !u.is_empty() {
                            emit_engine_event(owner, EngineEvent::SourceChanged { tab_id: tid.clone(), url: u });
                        }
                    }
                }
                emit_engine_event(owner, EngineEvent::LoadingChanged { tab_id: tid.clone(), loading: false });
                Ok(())
            }));
            unsafe {
                let _ = core.add_NavigationCompleted(&h, &mut tok);
            }
        }

        // 4. DocumentTitleChanged
        {
            let tid = tab_id.clone();
            let mut tok = 0i64;
            let h = DocumentTitleChangedEventHandler::create(Box::new(move |sender, _| {
                if let Some(wv) = sender {
                    let mut p = PWSTR::null();
                    if unsafe { wv.DocumentTitle(&mut p) }.is_ok() {
                        let title = unsafe { take_pwstr(p) };
                        emit_engine_event(owner, EngineEvent::TitleChanged { tab_id: tid.clone(), title });
                    }
                }
                Ok(())
            }));
            unsafe {
                let _ = core.add_DocumentTitleChanged(&h, &mut tok);
            }
        }

        // 5. SourceChanged (SPA pushState)
        {
            let tid = tab_id.clone();
            let mut tok = 0i64;
            let h = SourceChangedEventHandler::create(Box::new(move |sender, _| {
                if let Some(wv) = sender {
                    let mut p = PWSTR::null();
                    if unsafe { wv.Source(&mut p) }.is_ok() {
                        let url = unsafe { take_pwstr(p) };
                        emit_engine_event(owner, EngineEvent::SourceChanged { tab_id: tid.clone(), url });
                    }
                }
                Ok(())
            }));
            unsafe {
                let _ = core.add_SourceChanged(&h, &mut tok);
            }
        }

        // 6. HistoryChanged (Back / Forward)
        {
            let tid = tab_id.clone();
            let mut tok = 0i64;
            let h = HistoryChangedEventHandler::create(Box::new(move |sender, _| {
                if let Some(wv) = sender {
                    let mut cb = windows_core::BOOL::from(false);
                    let mut cf = windows_core::BOOL::from(false);
                    let _ = unsafe { wv.CanGoBack(&mut cb) };
                    let _ = unsafe { wv.CanGoForward(&mut cf) };
                    emit_engine_event(
                        owner,
                        EngineEvent::HistoryChanged {
                            tab_id: tid.clone(),
                            can_back: cb.as_bool(),
                            can_forward: cf.as_bool(),
                        },
                    );
                }
                Ok(())
            }));
            unsafe {
                let _ = core.add_HistoryChanged(&h, &mut tok);
            }
        }

        // 7. FaviconChanged + real PNG bytes via GetFavicon!
        if let Ok(core15) = core.cast::<ICoreWebView2_15>() {
            let tid = tab_id.clone();
            let mut tok = 0i64;
            let h = FaviconChangedEventHandler::create(Box::new(move |sender, _| {
                if let Some(wv) = sender {
                    if let Ok(wv15) = wv.cast::<ICoreWebView2_15>() {
                        let mut p = PWSTR::null();
                        let uri = if unsafe { wv15.FaviconUri(&mut p) }.is_ok() {
                            unsafe { take_pwstr(p) }
                        } else {
                            String::new()
                        };
                        let tid2 = tid.clone();
                        let uri2 = uri.clone();
                        let gh = GetFaviconCompletedHandler::create(Box::new(move |_hr, stream_opt| {
                            let png_bytes = stream_opt.map(|s| read_istream_bytes(&s)).filter(|v| !v.is_empty());
                            emit_engine_event(
                                owner,
                                EngineEvent::FaviconUpdated {
                                    tab_id: tid2.clone(),
                                    uri: uri2.clone(),
                                    png_bytes,
                                },
                            );
                            Ok(())
                        }));
                        unsafe {
                            let _ = wv15.GetFavicon(COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, &gh);
                        }
                    }
                }
                Ok(())
            }));
            unsafe {
                let _ = core15.add_FaviconChanged(&h, &mut tok);
            }
        }

        // 8. Playing Audio Changed
        if let Ok(core8) = core.cast::<ICoreWebView2_8>() {
            let tid = tab_id.clone();
            let mut tok = 0i64;
            let h = IsDocumentPlayingAudioChangedEventHandler::create(Box::new(move |sender, _| {
                if let Some(wv) = sender {
                    if let Ok(wv8) = wv.cast::<ICoreWebView2_8>() {
                        let mut audible = windows_core::BOOL::from(false);
                        if unsafe { wv8.IsDocumentPlayingAudio(&mut audible) }.is_ok() {
                            emit_engine_event(
                                owner,
                                EngineEvent::AudibleChanged {
                                    tab_id: tid.clone(),
                                    audible: audible.as_bool(),
                                },
                            );
                        }
                    }
                }
                Ok(())
            }));
            unsafe {
                let _ = core8.add_IsDocumentPlayingAudioChanged(&h, &mut tok);
            }
        }

        // 9. Native StatusBarTextChanged (bottom-left hover link bubble via ICoreWebView2_12!)
        if let Ok(core12) = core.cast::<ICoreWebView2_12>() {
            let tid = tab_id.clone();
            let mut tok = 0i64;
            let h = StatusBarTextChangedEventHandler::create(Box::new(move |sender, _| {
                if let Some(wv) = sender {
                    if let Ok(wv12) = wv.cast::<ICoreWebView2_12>() {
                        let mut p = PWSTR::null();
                        let text = if unsafe { wv12.StatusBarText(&mut p) }.is_ok() {
                            unsafe { take_pwstr(p) }
                        } else {
                            String::new()
                        };
                        emit_engine_event(owner, EngineEvent::StatusBarChanged { tab_id: tid.clone(), text });
                    }
                }
                Ok(())
            }));
            unsafe {
                let _ = core12.add_StatusBarTextChanged(&h, &mut tok);
            }
        }

        // 10. ContainsFullScreenElementChanged (real YouTube / HTML5 video fullscreen!)
        {
            let tid = tab_id.clone();
            let mut tok = 0i64;
            let h = ContainsFullScreenElementChangedEventHandler::create(Box::new(move |sender, _| {
                if let Some(wv) = sender {
                    let mut fs = windows_core::BOOL::from(false);
                    if unsafe { wv.ContainsFullScreenElement(&mut fs) }.is_ok() {
                        emit_engine_event(
                            owner,
                            EngineEvent::FullScreenChanged {
                                tab_id: tid.clone(),
                                fullscreen: fs.as_bool(),
                            },
                        );
                    }
                }
                Ok(())
            }));
            unsafe {
                let _ = core.add_ContainsFullScreenElementChanged(&h, &mut tok);
            }
        }

        // 11. WindowCloseRequested (`window.close()` closes the tab!)
        {
            let tid = tab_id.clone();
            let mut tok = 0i64;
            let h = WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
                emit_engine_event(owner, EngineEvent::WindowCloseRequested { tab_id: tid.clone() });
                Ok(())
            }));
            unsafe {
                let _ = core.add_WindowCloseRequested(&h, &mut tok);
            }
        }

        // 12. PermissionRequested (Camera, Microphone, Geolocation, Notifications, Clipboard)
        {
            let mut tok = 0i64;
            let h = PermissionRequestedEventHandler::create(Box::new(move |_, args_opt| {
                let Some(args) = args_opt else { return Ok(()) };
                let mut uri_p = PWSTR::null();
                let uri = if unsafe { args.Uri(&mut uri_p) }.is_ok() {
                    unsafe { take_pwstr(uri_p) }
                } else {
                    String::new()
                };
                let origin = url::Url::parse(&uri)
                    .ok()
                    .and_then(|u| u.host_str().map(|s| s.to_string()))
                    .unwrap_or_else(|| uri.clone());
                let mut kind = COREWEBVIEW2_PERMISSION_KIND_CAMERA;
                let _ = unsafe { args.PermissionKind(&mut kind) };
                let (kind_key, kind_label) = if kind == COREWEBVIEW2_PERMISSION_KIND_CAMERA {
                    ("camera", "Camera")
                } else if kind == COREWEBVIEW2_PERMISSION_KIND_MICROPHONE {
                    ("microphone", "Microphone")
                } else if kind == COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION {
                    ("geolocation", "Location")
                } else if kind == COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS {
                    ("notifications", "Notifications")
                } else if kind == COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ {
                    ("clipboard", "Clipboard")
                } else {
                    return Ok(());
                };
                if let Ok(def) = unsafe { args.GetDeferral() } {
                    emit_engine_event(
                        owner,
                        EngineEvent::PermissionRequested {
                            origin,
                            kind_label: kind_label.into(),
                            kind_key: kind_key.into(),
                            args,
                            deferral: def,
                        },
                    );
                }
                Ok(())
            }));
            unsafe {
                let _ = core.add_PermissionRequested(&h, &mut tok);
            }
        }

        // 13. TRUE CHROME NewWindowRequested (OAuth popups like Google Sign-In + target="_blank" tabs!)
        {
            let env_for_popup = env_clone.env.clone();
            let d2d_for_popup = d2d.clone();
            let flags_for_popup = flags.clone();
            let mut tok = 0i64;
            let h = NewWindowRequestedEventHandler::create(Box::new(move |_, args_opt| {
                let Some(args) = args_opt else { return Ok(()) };
                let mut uri_p = PWSTR::null();
                let uri = if unsafe { args.Uri(&mut uri_p) }.is_ok() {
                    unsafe { take_pwstr(uri_p) }
                } else {
                    String::new()
                };
                let lower = uri.to_lowercase();
                let mut has_size = windows_core::BOOL::from(false);
                let mut has_toolbar = windows_core::BOOL::from(true);
                let mut req_w = 500u32;
                let mut req_h = 660u32;
                if let Ok(feat) = unsafe { args.WindowFeatures() } {
                    unsafe {
                        let _ = feat.HasSize(&mut has_size);
                        let _ = feat.ShouldDisplayToolbar(&mut has_toolbar);
                        if has_size.as_bool() {
                            let mut w = 0u32;
                            let mut h = 0u32;
                            if feat.Width(&mut w).is_ok() && w >= 240 {
                                req_w = w;
                            }
                            if feat.Height(&mut h).is_ok() && h >= 240 {
                                req_h = h;
                            }
                        }
                    }
                }
                let is_oauth_or_popup = has_size.as_bool()
                    || !has_toolbar.as_bool()
                    || lower.is_empty()
                    || lower == "about:blank"
                    || lower.contains("accounts.google.com")
                    || lower.contains("/gsi/")
                    || lower.contains("/oauth")
                    || lower.contains("signin")
                    || lower.contains("discord.com/oauth2")
                    || lower.contains("github.com/login/oauth")
                    || lower.contains("login.microsoftonline.com")
                    || lower.contains("appleid.apple.com")
                    || lower.contains("facebook.com/dialog/oauth")
                    || lower.contains("steamcommunity.com/openid")
                    || lower.contains("paypal.com");

                if let Ok(def) = unsafe { args.GetDeferral() } {
                    if is_oauth_or_popup {
                        let cur_theme = flags_for_popup.current_theme();
                        let cur_pal = ThemePalette::for_mode(&cur_theme, is_incognito);
                        spawn_popup_browser_window(
                            owner,
                            env_for_popup.clone(),
                            is_incognito,
                            d2d_for_popup.clone(),
                            cur_pal,
                            uri,
                            req_w,
                            req_h,
                            args,
                            def,
                        );
                    } else {
                        emit_engine_event(
                            owner,
                            EngineEvent::NewTabRequested {
                                url: uri,
                                args,
                                deferral: def,
                            },
                        );
                    }
                }
                Ok(())
            }));
            unsafe {
                let _ = core.add_NewWindowRequested(&h, &mut tok);
            }
        }

        // 14. DownloadStarting with Pause / Resume / Cancel + real-time byte progress!
        if let Ok(core4) = core.cast::<ICoreWebView2_4>() {
            let flags_dl = flags.clone();
            let mut tok = 0i64;
            let h = DownloadStartingEventHandler::create(Box::new(move |_, args_opt| {
                let Some(args) = args_opt else { return Ok(()) };
                let Ok(op) = (unsafe { args.DownloadOperation() }) else {
                    return Ok(());
                };
                let _ = unsafe { args.SetHandled(true) }; // Hide Edge download popup; use Chrime Downloads!

                let mut url_p = PWSTR::null();
                let url = if unsafe { op.Uri(&mut url_p) }.is_ok() {
                    unsafe { take_pwstr(url_p) }
                } else {
                    String::new()
                };
                let mut mime_p = PWSTR::null();
                let mime_type = if unsafe { op.MimeType(&mut mime_p) }.is_ok() {
                    unsafe { take_pwstr(mime_p) }
                } else {
                    String::new()
                };
                let mut path_p = PWSTR::null();
                let default_path = if unsafe { args.ResultFilePath(&mut path_p) }.is_ok() {
                    unsafe { take_pwstr(path_p) }
                } else {
                    String::new()
                };
                let filename = Path::new(&default_path)
                    .file_name()
                    .map(|f| f.to_string_lossy().to_string())
                    .unwrap_or_else(|| "download.bin".into());

                let dl_dir = flags_dl
                    .download_dir
                    .read()
                    .map(|d| d.clone())
                    .unwrap_or_else(|_| crate::config::default_download_dir());
                let _ = std::fs::create_dir_all(&dl_dir);

                let target_path = if flags_dl.ask_download_location.load(Ordering::Relaxed) {
                    if let Some(chosen) = rfd::FileDialog::new()
                        .set_directory(&dl_dir)
                        .set_file_name(&filename)
                        .save_file()
                    {
                        chosen
                    } else {
                        let _ = unsafe { args.SetCancel(true) };
                        return Ok(());
                    }
                } else {
                    unique_download_path(&dl_dir, &filename)
                };

                let target_str = target_path.to_string_lossy().to_string();
                let target_w = to_wide(&target_str);
                let _ = unsafe { args.SetResultFilePath(PCWSTR(target_w.as_ptr())) };

                let dl_id = uuid::Uuid::new_v4().to_string();
                LIVE_DOWNLOADS.with(|m| {
                    m.borrow_mut().insert(dl_id.clone(), op.clone());
                });

                let mut total = 0i64;
                let _ = unsafe { op.TotalBytesToReceive(&mut total) };
                emit_engine_event(
                    owner,
                    EngineEvent::DownloadUpdated {
                        id: dl_id.clone(),
                        filename: filename.clone(),
                        url: url.clone(),
                        file_path: target_str.clone(),
                        total_bytes: total.max(0) as u64,
                        received_bytes: 0,
                        state: "in_progress".into(),
                        mime_type: mime_type.clone(),
                    },
                );

                // Progress handler
                {
                    let id2 = dl_id.clone();
                    let fn2 = filename.clone();
                    let u2 = url.clone();
                    let fp2 = target_str.clone();
                    let mt2 = mime_type.clone();
                    let mut t2 = 0i64;
                    let bh = BytesReceivedChangedEventHandler::create(Box::new(move |sender, _| {
                        if let Some(o) = sender {
                            let mut tot = 0i64;
                            let mut rec = 0i64;
                            let _ = unsafe { o.TotalBytesToReceive(&mut tot) };
                            let _ = unsafe { o.BytesReceived(&mut rec) };
                            emit_engine_event(
                                owner,
                                EngineEvent::DownloadUpdated {
                                    id: id2.clone(),
                                    filename: fn2.clone(),
                                    url: u2.clone(),
                                    file_path: fp2.clone(),
                                    total_bytes: tot.max(0) as u64,
                                    received_bytes: rec.max(0) as u64,
                                    state: "in_progress".into(),
                                    mime_type: mt2.clone(),
                                },
                            );
                        }
                        Ok(())
                    }));
                    let _ = unsafe { op.add_BytesReceivedChanged(&bh, &mut t2) };
                }

                // State changed handler
                {
                    let id2 = dl_id.clone();
                    let fn2 = filename.clone();
                    let u2 = url.clone();
                    let fp2 = target_str.clone();
                    let mt2 = mime_type.clone();
                    let mut t2 = 0i64;
                    let sh = StateChangedEventHandler::create(Box::new(move |sender, _| {
                        if let Some(o) = sender {
                            let mut tot = 0i64;
                            let mut rec = 0i64;
                            let mut st = COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS;
                            let _ = unsafe { o.TotalBytesToReceive(&mut tot) };
                            let _ = unsafe { o.BytesReceived(&mut rec) };
                            let _ = unsafe { o.State(&mut st) };
                            let state_s = if st == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED {
                                LIVE_DOWNLOADS.with(|m| { m.borrow_mut().remove(&id2); });
                                "completed"
                            } else if st == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS {
                                "in_progress"
                            } else {
                                LIVE_DOWNLOADS.with(|m| { m.borrow_mut().remove(&id2); });
                                "interrupted"
                            };
                            emit_engine_event(
                                owner,
                                EngineEvent::DownloadUpdated {
                                    id: id2.clone(),
                                    filename: fn2.clone(),
                                    url: u2.clone(),
                                    file_path: fp2.clone(),
                                    total_bytes: tot.max(0) as u64,
                                    received_bytes: rec.max(0) as u64,
                                    state: state_s.into(),
                                    mime_type: mt2.clone(),
                                },
                            );
                        }
                        Ok(())
                    }));
                    let _ = unsafe { op.add_StateChanged(&sh, &mut t2) };
                }
                Ok(())
            }));
            unsafe {
                let _ = core4.add_DownloadStarting(&h, &mut tok);
            }
        }

        // 15. WebResourceRequested -> Serve `chrime://*` WebUI pages from RAM + Chrime Shield Adblock!
        {
            unsafe {
                let _ = core.AddWebResourceRequestedFilter(w!("chrime://*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL);
                let _ = core.AddWebResourceRequestedFilter(w!("http://*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL);
                let _ = core.AddWebResourceRequestedFilter(w!("https://*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL);
            }
            let tid = tab_id.clone();
            let flags_wr = flags.clone();
            let env_wr = env_clone.env.clone();
            let mut tok = 0i64;
            let h = WebResourceRequestedEventHandler::create(Box::new(move |_, args_opt| {
                let Some(args) = args_opt else { return Ok(()) };
                let Ok(req) = (unsafe { args.Request() }) else {
                    return Ok(());
                };
                let mut uri_p = PWSTR::null();
                let uri = if unsafe { req.Uri(&mut uri_p) }.is_ok() {
                    unsafe { take_pwstr(uri_p) }
                } else {
                    return Ok(());
                };

                // Serve internal chrime:// WebUI pages cleanly straight from memory!
                if let Some(route) = extract_internal_route(&uri) {
                    let theme = flags_wr.current_theme();
                    let html = pages::render_internal_page(&route, &theme, is_incognito);
                    if let Some(stream) = create_mem_stream(html.as_bytes()) {
                        let hdrs = w!("Content-Type: text/html; charset=utf-8\r\nCache-Control: no-store");
                        if let Ok(resp) = unsafe {
                            env_wr.CreateWebResourceResponse(&stream, 200, w!("OK"), hdrs)
                        } {
                            let _ = unsafe { args.SetResponse(&resp) };
                        }
                    }
                    return Ok(());
                }

                // Chrime Shield ad & tracker blocker (never touches Google OAuth/Sign-In domains!)
                if flags_wr.adblock_enabled.load(Ordering::Relaxed) && adblock::should_block(&uri) {
                    if let Some(empty) = create_mem_stream(b"") {
                        if let Ok(resp) = unsafe {
                            env_wr.CreateWebResourceResponse(&empty, 204, w!("Blocked by Chrime Shield"), w!(""))
                        } {
                            let _ = unsafe { args.SetResponse(&resp) };
                            emit_engine_event(owner, EngineEvent::AdBlocked { tab_id: tid.clone() });
                            return Ok(());
                        }
                    }
                }

                // Do Not Track header (skip Google OAuth/GSI domains so auth stays pristine)
                if flags_wr.do_not_track.load(Ordering::Relaxed) {
                    let lower = uri.to_lowercase();
                    if !lower.contains("accounts.google.com")
                        && !lower.contains("googleapis.com")
                        && !lower.contains("gstatic.com")
                    {
                        if let Ok(headers) = unsafe { req.Headers() } {
                            let _ = unsafe { headers.SetHeader(w!("DNT"), w!("1")) };
                        }
                    }
                }
                Ok(())
            }));
            unsafe {
                let _ = core.add_WebResourceRequested(&h, &mut tok);
            }
        }

        // 16. WebMessageReceived (chrime:// WebUI IPC + Google account detection + Find results)
        {
            let tid = tab_id.clone();
            let mut tok = 0i64;
            let h = WebMessageReceivedEventHandler::create(Box::new(move |_, args_opt| {
                let Some(args) = args_opt else { return Ok(()) };
                let mut msg_p = PWSTR::null();
                let body = if unsafe { args.TryGetWebMessageAsString(&mut msg_p) }.is_ok() {
                    unsafe { take_pwstr(msg_p) }
                } else {
                    String::new()
                };
                if !body.is_empty() {
                    emit_engine_event(owner, EngineEvent::WebMessage { tab_id: tid.clone(), body });
                }
                Ok(())
            }));
            unsafe {
                let _ = core.add_WebMessageReceived(&h, &mut tok);
            }
        }

        emit_engine_event(
            owner,
            EngineEvent::TabReady {
                tab_id,
                controller: ctrl,
                core,
                pending_new_window,
            },
        );
    });
}

pub fn complete_permission(
    args: ICoreWebView2PermissionRequestedEventArgs,
    deferral: ICoreWebView2Deferral,
    allow: bool,
) {
    unsafe {
        let _ = args.SetState(if allow {
            COREWEBVIEW2_PERMISSION_STATE_ALLOW
        } else {
            COREWEBVIEW2_PERMISSION_STATE_DENY
        });
        let _ = deferral.Complete();
    }
}

#[derive(Debug, Clone)]
pub struct ExtensionManifestInfo {
    pub name: String,
    pub version: String,
    pub description: String,
    pub icon_data: String,
    pub action_icon_png: Option<Vec<u8>>,
    pub default_popup: String,
    pub default_title: String,
    pub options_page: String,
}

fn read_icon_from_value(folder: &Path, val: &serde_json::Value, preferred_keys: &[&str]) -> Option<(String, Vec<u8>)> {
    if let Some(rel) = val.as_str() {
        let rel_clean = rel.trim_start_matches('/');
        if let Ok(bytes) = std::fs::read(folder.join(rel_clean)) {
            let mime = if rel_clean.to_lowercase().ends_with(".svg") { "image/svg+xml" } else { "image/png" };
            let uri = format!("data:{};base64,{}", mime, base64_encode(&bytes));
            return Some((uri, bytes));
        }
    } else if let Some(obj) = val.as_object() {
        for key in preferred_keys {
            if let Some(rel) = obj.get(*key).and_then(|x| x.as_str()) {
                let rel_clean = rel.trim_start_matches('/');
                if let Ok(bytes) = std::fs::read(folder.join(rel_clean)) {
                    let mime = if rel_clean.to_lowercase().ends_with(".svg") { "image/svg+xml" } else { "image/png" };
                    let uri = format!("data:{};base64,{}", mime, base64_encode(&bytes));
                    return Some((uri, bytes));
                }
            }
        }
        // Fallback to any remaining entry in the icon map
        for (_, v) in obj {
            if let Some(rel) = v.as_str() {
                let rel_clean = rel.trim_start_matches('/');
                if let Ok(bytes) = std::fs::read(folder.join(rel_clean)) {
                    let mime = if rel_clean.to_lowercase().ends_with(".svg") { "image/svg+xml" } else { "image/png" };
                    let uri = format!("data:{};base64,{}", mime, base64_encode(&bytes));
                    return Some((uri, bytes));
                }
            }
        }
    }
    None
}

pub fn read_extension_manifest_full(folder: &Path) -> ExtensionManifestInfo {
    let fallback_name = folder
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "Extension".into());
    let Ok(raw) = std::fs::read_to_string(folder.join("manifest.json")) else {
        return ExtensionManifestInfo {
            name: fallback_name.clone(),
            version: "1.0.0".into(),
            description: "Chrome extension".into(),
            icon_data: "puzzle".into(),
            action_icon_png: None,
            default_popup: String::new(),
            default_title: fallback_name,
            options_page: String::new(),
        };
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return ExtensionManifestInfo {
            name: fallback_name.clone(),
            version: "1.0.0".into(),
            description: "Chrome extension".into(),
            icon_data: "puzzle".into(),
            action_icon_png: None,
            default_popup: String::new(),
            default_title: fallback_name,
            options_page: String::new(),
        };
    };

    let name = v
        .get("name")
        .and_then(|x| x.as_str())
        .filter(|s| !s.starts_with("__MSG_"))
        .unwrap_or(&fallback_name)
        .to_string();
    let version = v.get("version").and_then(|x| x.as_str()).unwrap_or("1.0.0").to_string();
    let description = v
        .get("description")
        .and_then(|x| x.as_str())
        .filter(|s| !s.starts_with("__MSG_"))
        .unwrap_or("Unpacked Chrome extension")
        .to_string();

    // MV3 `action`, MV2 `browser_action` / `page_action`
    let action_obj = v
        .get("action")
        .or_else(|| v.get("browser_action"))
        .or_else(|| v.get("page_action"));

    let default_popup = action_obj
        .and_then(|a| a.get("default_popup"))
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim_start_matches('/')
        .to_string();

    let default_title = action_obj
        .and_then(|a| a.get("default_title"))
        .and_then(|x| x.as_str())
        .filter(|s| !s.is_empty() && !s.starts_with("__MSG_"))
        .unwrap_or(&name)
        .to_string();

    let options_page = v
        .get("options_ui")
        .and_then(|o| o.get("page"))
        .and_then(|x| x.as_str())
        .or_else(|| v.get("options_page").and_then(|x| x.as_str()))
        .unwrap_or("")
        .trim_start_matches('/')
        .to_string();

    // Toolbar icon priority: action.default_icon (32/16/48/128) -> icons (32/48/128/16)
    let action_icon = action_obj
        .and_then(|a| a.get("default_icon"))
        .and_then(|di| read_icon_from_value(folder, di, &["32", "16", "48", "128", "64"]))
        .or_else(|| {
            v.get("icons")
                .and_then(|ic| read_icon_from_value(folder, ic, &["32", "48", "128", "16", "64"]))
        });

    // High-res card icon for chrime://extensions
    let card_icon = v
        .get("icons")
        .and_then(|ic| read_icon_from_value(folder, ic, &["48", "128", "32", "64", "16"]))
        .or_else(|| action_icon.clone());

    let icon_data = card_icon.map(|(u, _)| u).unwrap_or_else(|| "puzzle".into());
    let action_icon_png = action_icon.map(|(_, b)| b);

    ExtensionManifestInfo {
        name,
        version,
        description,
        icon_data,
        action_icon_png,
        default_popup,
        default_title,
        options_page,
    }
}

pub fn hydrate_extension_from_manifest(ext: &mut crate::state::ExtensionItem) {
    if ext.kind == "chrome" && !ext.source_path.is_empty() {
        let folder = PathBuf::from(&ext.source_path);
        if folder.join("manifest.json").exists() {
            let m = read_extension_manifest_full(&folder);
            ext.name = m.name;
            ext.version = m.version;
            ext.description = m.description;
            ext.icon = m.icon_data;
            ext.action_icon_png = m.action_icon_png;
            ext.default_popup = m.default_popup;
            ext.default_title = m.default_title;
            ext.options_page = m.options_page;
            return;
        }
    }
    if ext.default_title.is_empty() {
        ext.default_title = ext.name.clone();
    }
    if ext.action_icon_png.is_none() && ext.icon.starts_with("data:image/") {
        if let Some((_, b64)) = ext.icon.split_once("base64,") {
            let decoded = base64_decode(b64);
            if !decoded.is_empty() {
                ext.action_icon_png = Some(decoded);
            }
        }
    }
}

pub fn parse_badge_color(val: &serde_json::Value) -> Option<[u8; 4]> {
    if let Some(arr) = val.as_array() {
        if arr.len() >= 3 {
            let r = arr[0].as_u64()? as u8;
            let g = arr[1].as_u64()? as u8;
            let b = arr[2].as_u64()? as u8;
            let a = arr.get(3).and_then(|x| x.as_u64()).unwrap_or(255) as u8;
            if a == 0 {
                return None;
            }
            return Some([r, g, b, a]);
        }
    }
    if let Some(s) = val.as_str() {
        let hex = s.trim().trim_start_matches('#');
        if hex.len() == 6 {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            return Some([r, g, b, 255]);
        }
        if hex.len() == 3 {
            let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
            let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
            let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
            return Some([r, g, b, 255]);
        }
    }
    None
}

/// Real Chrome Extension support via WebView2 `ICoreWebView2Profile7`
pub fn add_browser_extension(owner_hwnd: HWND, core: &ICoreWebView2, folder: PathBuf) {
    add_browser_extension_inner(owner_hwnd, core, folder, false);
}

fn add_browser_extension_inner(
    owner_hwnd: HWND,
    core: &ICoreWebView2,
    folder: PathBuf,
    is_reload: bool,
) {
    let Ok(core13) = core.cast::<ICoreWebView2_13>() else { return };
    let Ok(profile) = (unsafe { core13.Profile() }) else { return };
    let Ok(profile7) = profile.cast::<ICoreWebView2Profile7>() else {
        emit_engine_event(
            owner_hwnd,
            EngineEvent::ExtensionNotice {
                message: "WebView2 runtime does not support Chrome extensions".into(),
                is_error: true,
            },
        );
        return;
    };

    let m = read_extension_manifest_full(&folder);
    let path_str = folder.to_string_lossy().to_string();
    let path_w = to_wide(&path_str);
    let owner_raw = owner_hwnd.0 as isize;

    let h = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |err, ext_opt| {
        let owner = HWND(owner_raw as *mut _);
        match (err, ext_opt) {
            (Ok(()), Some(ext)) => {
                let mut id_p = PWSTR::null();
                let mut name_p = PWSTR::null();
                let mut en = windows_core::BOOL::from(true);
                let id = if unsafe { ext.Id(&mut id_p) }.is_ok() {
                    unsafe { take_pwstr(id_p) }
                } else {
                    uuid::Uuid::new_v4().to_string()
                };
                let name = if unsafe { ext.Name(&mut name_p) }.is_ok() {
                    let s = unsafe { take_pwstr(name_p) };
                    if s.is_empty() { m.name.clone() } else { s }
                } else {
                    m.name.clone()
                };
                let _ = unsafe { ext.IsEnabled(&mut en) };
                emit_engine_event(
                    owner,
                    EngineEvent::ChromeExtensionLoaded {
                        id,
                        name,
                        version: m.version.clone(),
                        description: m.description.clone(),
                        icon_data: m.icon_data.clone(),
                        action_icon_png: m.action_icon_png.clone(),
                        default_popup: m.default_popup.clone(),
                        default_title: m.default_title.clone(),
                        options_page: m.options_page.clone(),
                        source_path: path_str.clone(),
                        enabled: en.as_bool(),
                        is_reload,
                    },
                );
            }
            (Err(e), _) => {
                emit_engine_event(
                    owner,
                    EngineEvent::ExtensionNotice {
                        message: format!("Failed to load extension (check manifest.json): {}", e),
                        is_error: true,
                    },
                );
            }
            _ => {
                emit_engine_event(
                    owner,
                    EngineEvent::ExtensionNotice {
                        message: "Extension could not be loaded".into(),
                        is_error: true,
                    },
                );
            }
        }
        Ok(())
    }));

    unsafe {
        let _ = profile7.AddBrowserExtension(PCWSTR(path_w.as_ptr()), &h);
    }
}

/// Reload an unpacked Chrome extension from disk (Remove old -> AddBrowserExtension fresh)
pub fn reload_browser_extension(
    owner_hwnd: HWND,
    core: &ICoreWebView2,
    target_id: String,
    folder: PathBuf,
) {
    if !folder.join("manifest.json").exists() {
        emit_engine_event(
            owner_hwnd,
            EngineEvent::ExtensionNotice {
                message: format!("Cannot reload: manifest.json not found in {}", folder.display()),
                is_error: true,
            },
        );
        return;
    }
    let Ok(core13) = core.cast::<ICoreWebView2_13>() else { return };
    let Ok(profile) = (unsafe { core13.Profile() }) else { return };
    let Ok(profile7) = profile.cast::<ICoreWebView2Profile7>() else { return };
    let core_clone = core.clone();
    let owner_raw = owner_hwnd.0 as isize;

    let h = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |_err, list| {
        let mut found = false;
        if let Some(list) = list {
            let mut count = 0u32;
            let _ = unsafe { list.Count(&mut count) };
            for i in 0..count {
                if let Ok(ext) = unsafe { list.GetValueAtIndex(i) } {
                    let mut id_p = PWSTR::null();
                    if unsafe { ext.Id(&mut id_p) }.is_ok() && unsafe { take_pwstr(id_p) } == target_id {
                        found = true;
                        let core2 = core_clone.clone();
                        let folder2 = folder.clone();
                        let rh = BrowserExtensionRemoveCompletedHandler::create(Box::new(move |_| {
                            add_browser_extension_inner(HWND(owner_raw as *mut _), &core2, folder2.clone(), true);
                            Ok(())
                        }));
                        let _ = unsafe { ext.Remove(&rh) };
                        break;
                    }
                }
            }
        }
        if !found {
            add_browser_extension_inner(HWND(owner_raw as *mut _), &core_clone, folder.clone(), true);
        }
        Ok(())
    }));
    unsafe {
        let _ = profile7.GetBrowserExtensions(&h);
    }
}

/// Hidden per-extension bridge WebView2 living inside `chrome-extension://<id>` origin
/// to read real `chrome.action.getBadgeText` / `getBadgeBackgroundColor` / `getTitle` & dispatch clicks!
pub struct ExtBadgeBridge {
    pub controller: Option<ICoreWebView2Controller>,
    pub core: Option<ICoreWebView2>,
}

impl ExtBadgeBridge {
    pub fn dispatch_action_click(&self) {
        if let Some(core) = &self.core {
            let js = r#"(async function(){
                try {
                    if (typeof chrome !== 'undefined' && chrome.tabs && chrome.tabs.query) {
                        const tabs = await chrome.tabs.query({ active: true, currentWindow: true });
                        const tab = tabs && tabs[0] ? tabs[0] : undefined;
                        if (chrome.action && chrome.action.onClicked && typeof chrome.action.onClicked.dispatch === 'function') {
                            chrome.action.onClicked.dispatch(tab);
                            return;
                        }
                        if (chrome.runtime && chrome.runtime.sendMessage) {
                            chrome.runtime.sendMessage({ type: 'CHRIME_ACTION_CLICKED', tab }).catch(()=>{});
                        }
                    }
                } catch (_) {}
            })();"#;
            let w = to_wide(js);
            unsafe {
                let _ = core.ExecuteScript(PCWSTR(w.as_ptr()), None);
            }
        }
    }

    pub fn poll_now(&self) {
        if let Some(core) = &self.core {
            let w = to_wide("window.__chrimePollExtBadge && window.__chrimePollExtBadge();");
            unsafe {
                let _ = core.ExecuteScript(PCWSTR(w.as_ptr()), None);
            }
        }
    }

    pub fn close(&mut self) {
        if let Some(ctrl) = self.controller.take() {
            unsafe {
                let _ = ctrl.Close();
            }
        }
        self.core = None;
    }
}

impl Drop for ExtBadgeBridge {
    fn drop(&mut self) {
        self.close();
    }
}

pub fn build_ext_badge_poller_js(ext_id: &str) -> String {
    let eid_json = serde_json::to_string(ext_id).unwrap_or_else(|_| "\"\"".into());
    format!(
        r#"(function() {{
  if (window.__chrimeExtBadgeInit) return;
  window.__chrimeExtBadgeInit = true;
  const extId = {eid_json} || location.hostname || '';
  const post = (obj) => {{
    try {{ window.chrome && window.chrome.webview && window.chrome.webview.postMessage(JSON.stringify(obj)); }} catch (_) {{}}
  }};
  let lastKey = '';
  async function pollBadge() {{
    try {{
      if (typeof chrome === 'undefined') return;
      const api = chrome.action || chrome.browserAction;
      if (!api) return;
      let text = '';
      let color = null;
      let title = '';
      if (typeof api.getBadgeText === 'function') {{
        text = (await new Promise((res) => {{
          try {{
            const p = api.getBadgeText({{}}, (v) => res(v));
            if (p && typeof p.then === 'function') p.then(res, () => res(''));
          }} catch (_) {{ res(''); }}
        }})) || '';
      }}
      if (typeof api.getBadgeBackgroundColor === 'function') {{
        color = await new Promise((res) => {{
          try {{
            const p = api.getBadgeBackgroundColor({{}}, (v) => res(v));
            if (p && typeof p.then === 'function') p.then(res, () => res(null));
          }} catch (_) {{ res(null); }}
        }});
      }}
      if (typeof api.getTitle === 'function') {{
        title = (await new Promise((res) => {{
          try {{
            const p = api.getTitle({{}}, (v) => res(v));
            if (p && typeof p.then === 'function') p.then(res, () => res(''));
          }} catch (_) {{ res(''); }}
        }})) || '';
      }}
      const key = JSON.stringify([text, color, title]);
      if (key !== lastKey) {{
        lastKey = key;
        post({{ __chrime_ext_badge: {{ ext_id: extId, text: String(text), color, title: String(title) }} }});
      }}
    }} catch (_) {{}}
  }}
  window.__chrimePollExtBadge = pollBadge;

  // Hook setBadgeText / setBadgeBackgroundColor if called in this context (e.g. popup.js)
  try {{
    const api = typeof chrome !== 'undefined' ? (chrome.action || chrome.browserAction) : null;
    if (api) {{
      const origText = api.setBadgeText;
      if (typeof origText === 'function') {{
        api.setBadgeText = function(...args) {{
          const r = origText.apply(this, args);
          setTimeout(pollBadge, 40);
          return r;
        }};
      }}
      const origCol = api.setBadgeBackgroundColor;
      if (typeof origCol === 'function') {{
        api.setBadgeBackgroundColor = function(...args) {{
          const r = origCol.apply(this, args);
          setTimeout(pollBadge, 40);
          return r;
        }};
      }}
    }}
  }} catch (_) {{}}

  try {{
    if (typeof chrome !== 'undefined' && chrome.storage && chrome.storage.onChanged) {{
      chrome.storage.onChanged.addListener(() => setTimeout(pollBadge, 180));
    }}
  }} catch (_) {{}}

  pollBadge();
  setTimeout(pollBadge, 600);
  setInterval(pollBadge, 1500);
}})();"#,
        eid_json = eid_json
    )
}

pub fn spawn_ext_badge_bridge(
    owner_hwnd: HWND,
    env: ChromiumEnv,
    is_incognito: bool,
    ext_id: String,
) {
    let owner_raw = owner_hwnd.0 as isize;
    let env_raw = env.env.clone();
    let eid = ext_id.clone();

    env.create_controller(owner_hwnd, is_incognito, move |ctrl_opt| {
        let Some(ctrl) = ctrl_opt else { return };
        unsafe {
            let _ = ctrl.SetIsVisible(false);
            let _ = ctrl.SetBounds(RECT { left: 0, top: 0, right: 1, bottom: 1 });
        }
        let Ok(core) = (unsafe { ctrl.CoreWebView2() }) else { return };
        if let Ok(settings) = unsafe { core.Settings() } {
            unsafe {
                let _ = settings.SetIsWebMessageEnabled(true);
            }
        }

        // Intercept chrome-extension://<id>/__chrime_bridge.html -> clean HTMLDocument in extension origin!
        let bridge_url = format!("chrome-extension://{}/__chrime_bridge.html", eid);
        let fallback_url = format!("chrome-extension://{}/manifest.json", eid);
        {
            let filter_w = to_wide(&format!("chrome-extension://{}/__chrime_bridge.html*", eid));
            let env_wr = env_raw.clone();
            let mut tok = 0i64;
            unsafe {
                let _ = core.AddWebResourceRequestedFilter(PCWSTR(filter_w.as_ptr()), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL);
            }
            let h = WebResourceRequestedEventHandler::create(Box::new(move |_, args_opt| {
                if let Some(args) = args_opt {
                    let html = b"<!doctype html><html><head><meta charset=utf-8></head><body></body></html>";
                    if let Some(stream) = create_mem_stream(html) {
                        if let Ok(resp) = unsafe {
                            env_wr.CreateWebResourceResponse(
                                &stream,
                                200,
                                w!("OK"),
                                w!("Content-Type: text/html; charset=utf-8"),
                            )
                        } {
                            let _ = unsafe { args.SetResponse(&resp) };
                        }
                    }
                }
                Ok(())
            }));
            unsafe {
                let _ = core.add_WebResourceRequested(&h, &mut tok);
            }
        }

        // Inject badge poller script on document creation
        let poller_js = build_ext_badge_poller_js(&eid);
        let poller_w = to_wide(&poller_js);
        unsafe {
            let _ = core.AddScriptToExecuteOnDocumentCreated(PCWSTR(poller_w.as_ptr()), None);
        }

        // Fallback to manifest.json if synthetic bridge URL fails to load; also ExecuteScript on success
        {
            let fb = fallback_url.clone();
            let pjs = poller_js.clone();
            let tried_fb = std::rc::Rc::new(std::cell::Cell::new(false));
            let mut tok = 0i64;
            let h = NavigationCompletedEventHandler::create(Box::new(move |sender, args_opt| {
                if let (Some(wv), Some(args)) = (sender, args_opt) {
                    let mut ok = windows_core::BOOL::from(false);
                    let _ = unsafe { args.IsSuccess(&mut ok) };
                    if !ok.as_bool() && !tried_fb.get() {
                        tried_fb.set(true);
                        let w = to_wide(&fb);
                        let _ = unsafe { wv.Navigate(PCWSTR(w.as_ptr())) };
                    } else if ok.as_bool() {
                        let w = to_wide(&pjs);
                        let _ = unsafe { wv.ExecuteScript(PCWSTR(w.as_ptr()), None) };
                    }
                }
                Ok(())
            }));
            unsafe {
                let _ = core.add_NavigationCompleted(&h, &mut tok);
            }
        }

        // Receive badge updates via WebMessageReceived
        {
            let mut tok = 0i64;
            let h = WebMessageReceivedEventHandler::create(Box::new(move |_, args_opt| {
                if let Some(args) = args_opt {
                    let mut p = PWSTR::null();
                    if unsafe { args.TryGetWebMessageAsString(&mut p) }.is_ok() {
                        let s = unsafe { take_pwstr(p) };
                        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&s) {
                            if let Some(b) = v.get("__chrime_ext_badge") {
                                let ext_id = b.get("ext_id").and_then(|x| x.as_str()).unwrap_or("").to_string();
                                let text = b.get("text").and_then(|x| x.as_str()).unwrap_or("").to_string();
                                let color = b.get("color").and_then(parse_badge_color);
                                let title = b.get("title").and_then(|x| x.as_str()).filter(|s| !s.is_empty()).map(|s| s.to_string());
                                if !ext_id.is_empty() {
                                    emit_engine_event(
                                        HWND(owner_raw as *mut _),
                                        EngineEvent::ExtensionBadgeUpdated { ext_id, text, color, title },
                                    );
                                }
                            }
                        }
                    }
                }
                Ok(())
            }));
            unsafe {
                let _ = core.add_WebMessageReceived(&h, &mut tok);
            }
        }

        let nav_w = to_wide(&bridge_url);
        unsafe {
            let _ = core.Navigate(PCWSTR(nav_w.as_ptr()));
        }

        emit_engine_event(
            HWND(owner_raw as *mut _),
            EngineEvent::ExtBridgeReady {
                ext_id: eid,
                bridge: ExtBadgeBridge {
                    controller: Some(ctrl),
                    core: Some(core),
                },
            },
        );
    });
}

pub fn sync_browser_extensions(owner_hwnd: HWND, core: &ICoreWebView2) {
    let Ok(core13) = core.cast::<ICoreWebView2_13>() else { return };
    let Ok(profile) = (unsafe { core13.Profile() }) else { return };
    let Ok(profile7) = profile.cast::<ICoreWebView2Profile7>() else { return };
    let owner_raw = owner_hwnd.0 as isize;

    let h = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |_err, list| {
        let mut items = Vec::new();
        if let Some(list) = list {
            let mut count = 0u32;
            let _ = unsafe { list.Count(&mut count) };
            for i in 0..count {
                if let Ok(ext) = unsafe { list.GetValueAtIndex(i) } {
                    let mut id_p = PWSTR::null();
                    let mut name_p = PWSTR::null();
                    let mut en = windows_core::BOOL::from(false);
                    let id = if unsafe { ext.Id(&mut id_p) }.is_ok() {
                        unsafe { take_pwstr(id_p) }
                    } else {
                        continue;
                    };
                    let name = if unsafe { ext.Name(&mut name_p) }.is_ok() {
                        unsafe { take_pwstr(name_p) }
                    } else {
                        "Extension".into()
                    };
                    let _ = unsafe { ext.IsEnabled(&mut en) };
                    items.push((id, name, en.as_bool()));
                }
            }
        }
        emit_engine_event(HWND(owner_raw as *mut _), EngineEvent::ChromeExtensionsSynced { items });
        Ok(())
    }));
    unsafe {
        let _ = profile7.GetBrowserExtensions(&h);
    }
}

pub fn set_browser_extension_enabled(core: &ICoreWebView2, target_id: String, enabled: bool) {
    let Ok(core13) = core.cast::<ICoreWebView2_13>() else { return };
    let Ok(profile) = (unsafe { core13.Profile() }) else { return };
    let Ok(profile7) = profile.cast::<ICoreWebView2Profile7>() else { return };

    let h = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |_err, list| {
        if let Some(list) = list {
            let mut count = 0u32;
            let _ = unsafe { list.Count(&mut count) };
            for i in 0..count {
                if let Ok(ext) = unsafe { list.GetValueAtIndex(i) } {
                    let mut id_p = PWSTR::null();
                    if unsafe { ext.Id(&mut id_p) }.is_ok() && unsafe { take_pwstr(id_p) } == target_id {
                        let eh = BrowserExtensionEnableCompletedHandler::create(Box::new(|_| Ok(())));
                        let _ = unsafe { ext.Enable(enabled, &eh) };
                        break;
                    }
                }
            }
        }
        Ok(())
    }));
    unsafe {
        let _ = profile7.GetBrowserExtensions(&h);
    }
}

pub fn remove_browser_extension(core: &ICoreWebView2, target_id: String) {
    let Ok(core13) = core.cast::<ICoreWebView2_13>() else { return };
    let Ok(profile) = (unsafe { core13.Profile() }) else { return };
    let Ok(profile7) = profile.cast::<ICoreWebView2Profile7>() else { return };

    let h = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |_err, list| {
        if let Some(list) = list {
            let mut count = 0u32;
            let _ = unsafe { list.Count(&mut count) };
            for i in 0..count {
                if let Ok(ext) = unsafe { list.GetValueAtIndex(i) } {
                    let mut id_p = PWSTR::null();
                    if unsafe { ext.Id(&mut id_p) }.is_ok() && unsafe { take_pwstr(id_p) } == target_id {
                        let rh = BrowserExtensionRemoveCompletedHandler::create(Box::new(|_| Ok(())));
                        let _ = unsafe { ext.Remove(&rh) };
                        break;
                    }
                }
            }
        }
        Ok(())
    }));
    unsafe {
        let _ = profile7.GetBrowserExtensions(&h);
    }
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((input.len() + 2) / 3 * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(n & 63) as usize] as char } else { '=' });
    }
    out
}

pub fn base64_decode(input: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0u8;
    for b in input.bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => continue,
        };
        buf = (buf << 6) | (v as u32);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xff) as u8);
        }
    }
    out
}

fn unique_download_path(dir: &Path, filename: &str) -> PathBuf {
    let candidate = dir.join(filename);
    if !candidate.exists() {
        return candidate;
    }
    let path = Path::new(filename);
    let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "file".into());
    let ext = path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    for i in 1..1000 {
        let next = dir.join(format!("{} ({}){}", stem, i, ext));
        if !next.exists() {
            return next;
        }
    }
    candidate
}

pub fn map_browser_shortcut(vk: u16, ctrl: bool, shift: bool, alt: bool) -> Option<String> {
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    if !ctrl && !alt {
        if vk == VK_F11.0 { return Some("fullscreen".into()); }
        if vk == VK_F12.0 { return Some("devtools".into()); }
        if vk == VK_F5.0 { return Some(if shift { "hard_reload" } else { "reload" }.into()); }
        if vk == VK_ESCAPE.0 && shift { return Some("task_manager".into()); }
    }
    if alt && !ctrl && !shift {
        if vk == VK_LEFT.0 { return Some("back".into()); }
        if vk == VK_RIGHT.0 { return Some("forward".into()); }
        if vk == VK_D.0 { return Some("focus_omnibox".into()); }
        if vk == VK_HOME.0 { return Some("home".into()); }
    }
    if ctrl && !alt {
        if !shift {
            if vk == VK_T.0 { return Some("new_tab".into()); }
            if vk == VK_W.0 { return Some("close_tab".into()); }
            if vk == VK_N.0 { return Some("new_window".into()); }
            if vk == VK_L.0 { return Some("focus_omnibox".into()); }
            if vk == VK_R.0 { return Some("reload".into()); }
            if vk == VK_D.0 { return Some("bookmark_page".into()); }
            if vk == VK_H.0 { return Some("open_history".into()); }
            if vk == VK_J.0 { return Some("open_downloads".into()); }
            if vk == VK_F.0 { return Some("find".into()); }
            if vk == VK_P.0 { return Some("print".into()); }
            if vk == VK_U.0 { return Some("view_source".into()); }
            if vk == VK_OEM_PLUS.0 || vk == VK_ADD.0 { return Some("zoom_in".into()); }
            if vk == VK_OEM_MINUS.0 || vk == VK_SUBTRACT.0 { return Some("zoom_out".into()); }
            if vk == VK_0.0 || vk == VK_NUMPAD0.0 { return Some("zoom_reset".into()); }
            if vk == VK_TAB.0 { return Some("next_tab".into()); }
            if vk >= VK_1.0 && vk <= VK_9.0 {
                return Some(format!("tab_index_{}", (vk - VK_1.0) + 1));
            }
        } else {
            if vk == VK_T.0 { return Some("reopen_tab".into()); }
            if vk == VK_N.0 { return Some("new_incognito".into()); }
            if vk == VK_B.0 { return Some("toggle_bookmarks_bar".into()); }
            if vk == VK_I.0 { return Some("devtools".into()); }
            if vk == VK_R.0 { return Some("hard_reload".into()); }
            if vk == VK_A.0 { return Some("tab_search".into()); }
            if vk == VK_O.0 { return Some("open_bookmarks".into()); }
            if vk == VK_DELETE.0 || vk == VK_BACK.0 { return Some("clear_data".into()); }
            if vk == VK_TAB.0 { return Some("prev_tab".into()); }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn badge_color_parsing() {
        assert_eq!(
            parse_badge_color(&serde_json::json!([16, 185, 129, 255])),
            Some([16, 185, 129, 255])
        );
        assert_eq!(
            parse_badge_color(&serde_json::json!([82, 82, 91, 255])),
            Some([82, 82, 91, 255])
        );
        assert_eq!(
            parse_badge_color(&serde_json::json!("#10b981")),
            Some([0x10, 0xb9, 0x81, 255])
        );
        assert_eq!(
            parse_badge_color(&serde_json::json!("#f59e0b")),
            Some([0xf5, 0x9e, 0x0b, 255])
        );
        assert_eq!(parse_badge_color(&serde_json::json!([0, 0, 0, 0])), None);
    }

    #[test]
    fn base64_roundtrip() {
        let src = b"\x89PNG\r\n\x1a\nhello-chrime";
        let enc = base64_encode(src);
        assert_eq!(base64_decode(&enc), src);
    }

    #[test]
    fn manifest_hydrates_action_icon_and_popup() {
        let dir = std::env::temp_dir().join(format!("chrime_ext_test_{}", uuid::Uuid::new_v4()));
        let icons_dir = dir.join("icons");
        std::fs::create_dir_all(&icons_dir).unwrap();
        // Minimal 1x1 valid PNG header + payload for unit test
        let png_bytes: &[u8] = &[
            0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a,
            0x00, 0x00, 0x00, 0x0d, b'I', b'H', b'D', b'R',
            0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01,
            0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4, 0x89,
        ];
        std::fs::write(icons_dir.join("icon32.png"), png_bytes).unwrap();
        std::fs::write(
            dir.join("manifest.json"),
            r#"{
              "manifest_version": 3,
              "name": "Sample MV3 Extension",
              "version": "1.2.3",
              "description": "Test extension",
              "action": {
                "default_popup": "popup.html",
                "default_title": "Sample Tooltip",
                "default_icon": { "32": "icons/icon32.png" }
              }
            }"#,
        )
        .unwrap();

        let info = read_extension_manifest_full(&dir);
        let _ = std::fs::remove_dir_all(&dir);

        assert_eq!(info.name, "Sample MV3 Extension");
        assert_eq!(info.version, "1.2.3");
        assert_eq!(info.default_popup, "popup.html");
        assert_eq!(info.default_title, "Sample Tooltip");
        assert!(info.icon_data.starts_with("data:image/png;base64,"));
        assert_eq!(info.action_icon_png.as_deref(), Some(png_bytes));
    }
}

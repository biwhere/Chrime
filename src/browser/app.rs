use crate::config::{
    chrome_bar_height, display_url, extract_internal_route, find_search_engine, internal_url,
    is_internal_url, resolve_omnibox_input, SIDE_PANEL_WIDTH, TAB_STRIP_HEIGHT,
};
use crate::engine::env::{ChromiumEnv, RuntimeFlags};
use crate::engine::tab_host::{
    add_browser_extension, cancel_live_download, complete_permission, drain_engine_events,
    map_browser_shortcut, pause_live_download, reload_browser_extension, remove_browser_extension,
    resume_live_download, set_browser_extension_enabled, spawn_ext_badge_bridge, spawn_tab_webview,
    sync_browser_extensions, EngineEvent, ExtBadgeBridge, WebTabHost, WM_APP_ENGINE_EVENT,
};
use crate::omnibox_engine::{build_suggestions, OmniboxSuggestion};
use crate::state::{
    internal_tab_title, AppMeta, Bookmark, DownloadEntry, ExtensionItem, GoogleAccount,
    HistoryEntry, NewTabShortcut, ProfileData, ReadingListItem, SavedPassword, TabGroup, TabMeta,
    TabSnapshot,
};
use crate::storage;
use crate::theme::ThemePalette;
use crate::ui::chrome_bar::{ChromeBar, ChromeBarSnapshot, ChromeHit};
use crate::ui::d2d::{D2dResources, RectF};
use crate::ui::ext_popup::ExtPopupWindow;
use crate::ui::popup_browser::update_all_popup_browser_themes;
use crate::ui::popup_window::{
    drain_popup_actions, NativePopup, PopupAction, PopupContent, TabSearchRow, WM_APP_POPUP_ACTION,
};
use crate::ui::status_bubble::StatusBubble;
use crate::win32_util::{
    apply_dwm_frame_style, apply_embedded_window_icon, client_size_px, clipboard_set_text,
    to_wide, window_dpi_scale,
};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::time::Instant;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2Deferral, ICoreWebView2PermissionRequestedEventArgs,
};
use windows::core::{Interface, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::{ID2D1HwndRenderTarget, ID2D1RenderTarget};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, ClientToScreen, EndPaint, InvalidateRect, ScreenToClient, PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, SetFocus, TrackMouseEvent, TME_LEAVE,
    TRACKMOUSEEVENT, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_MENU, VK_RETURN, VK_SHIFT, VK_UP,
};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
    GetSystemMetrics, GetWindowLongPtrW, IsIconic, IsZoomed, KillTimer, LoadCursorW,
    PostMessageW, PostQuitMessage, RegisterClassExW, SetCursor, SetTimer, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, TranslateMessage, CS_DBLCLKS, CS_HREDRAW, CS_VREDRAW, GWL_STYLE, HTBOTTOM,
    HTBOTTOMLEFT, HTBOTTOMRIGHT, HTCAPTION, HTCLIENT, HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT,
    HTTOPRIGHT, IDC_ARROW, IDC_IBEAM, MINMAXINFO, MSG, NCCALCSIZE_PARAMS, SM_CXFRAME,
    SM_CXPADDEDBORDER, SWP_FRAMECHANGED, SWP_NOOWNERZORDER, SWP_NOZORDER, SW_MAXIMIZE, SW_MINIMIZE,
    SW_RESTORE, SW_SHOW, WM_ACTIVATEAPP, WM_CHAR, WM_CLOSE, WM_DESTROY, WM_DPICHANGED,
    WM_ERASEBKGND, WM_GETMINMAXINFO, WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MBUTTONUP, WM_MOUSEMOVE, WM_MOVE, WM_NCACTIVATE, WM_NCCALCSIZE, WM_NCHITTEST,
    WM_PAINT, WM_RBUTTONUP, WM_SETCURSOR, WM_SIZE, WM_SYSKEYDOWN, WM_TIMER, WNDCLASSEXW,
    WS_CLIPCHILDREN, WS_OVERLAPPEDWINDOW, WS_POPUP,
};

const MAIN_CLASS: &str = "ChrimeBrowserWindow";
const TIMER_TICK: usize = 77;
const SIDE_PANEL_TAB_ID: &str = "__sidepanel__";

struct PendingPermission {
    args: ICoreWebView2PermissionRequestedEventArgs,
    deferral: ICoreWebView2Deferral,
}

struct BrowserWindow {
    hwnd: HWND,
    is_incognito: bool,
    rt: Option<ID2D1HwndRenderTarget>,
    chrome_bar: ChromeBar,
    popup: NativePopup,
    ext_popup: ExtPopupWindow,
    status_bubble: StatusBubble,
    tooltip_bubble: StatusBubble,
    tabs: Vec<TabMeta>,
    tab_hosts: HashMap<String, WebTabHost>,
    active_tab_id: String,
    groups: Vec<TabGroup>,
    side_panel: Option<WebTabHost>,
    side_panel_mode: String, // "none" | "bookmarks" | "reading" | "history"
    is_fullscreen: bool,
    saved_placement_rect: Option<RECT>,
    tracking_mouse: bool,
    omnibox_suggestions: Vec<OmniboxSuggestion>,
    omnibox_selected_idx: i32,
    pending_permission: Option<PendingPermission>,
    last_popup_closed: Option<(String, Instant)>,
    last_ext_popup_closed: Option<(String, Instant)>,
    hover_tooltip_target: Option<(String, RectF, Instant)>,
    tooltip_shown_for: Option<String>,
}

struct BrowserApp {
    env: ChromiumEnv,
    d2d: Rc<D2dResources>,
    meta: AppMeta,
    profile_data: ProfileData,
    flags: RuntimeFlags,
    windows: HashMap<u64, BrowserWindow>,
    hwnd_to_win: HashMap<isize, u64>,
    next_win_id: u64,
    ext_bridges: HashMap<String, (u64, ExtBadgeBridge)>,
    ext_bridges_pending: HashSet<String>,
}

enum DeferredDialog {
    BookmarkImport(u64),
    BookmarkExport,
    DownloadChooseDir(u64),
    ExtensionLoadUnpacked(u64),
}

thread_local! {
    static APP: RefCell<Option<BrowserApp>> = const { RefCell::new(None) };
    static DEFERRED_DIALOG: RefCell<Option<DeferredDialog>> = const { RefCell::new(None) };
}

fn palette_for(theme: &str, is_incognito: bool) -> ThemePalette {
    ThemePalette::for_mode(theme, is_incognito)
}

impl BrowserApp {
    fn effective_bookmarks_bar_visible(&self) -> bool {
        self.profile_data.settings.show_bookmarks_bar
            && self
                .profile_data
                .bookmarks
                .iter()
                .any(|b| b.folder == "Bookmarks Bar")
    }

    fn save(&self) {
        storage::save_profile(&self.meta.active_profile_id, &self.profile_data);
    }

    fn sync_flags(&self) {
        self.flags
            .adblock_enabled
            .store(self.profile_data.settings.adblock_enabled, Ordering::Relaxed);
        self.flags
            .do_not_track
            .store(self.profile_data.settings.do_not_track, Ordering::Relaxed);
        self.flags.ask_download_location.store(
            self.profile_data.settings.ask_download_location,
            Ordering::Relaxed,
        );
        if let Ok(mut d) = self.flags.download_dir.write() {
            *d = PathBuf::from(&self.profile_data.settings.download_dir);
        }
        if let Ok(mut t) = self.flags.theme.write() {
            *t = self.profile_data.settings.theme.clone();
        }
        if let Ok(mut u) = self.flags.user_agent_override.write() {
            *u = self.profile_data.settings.user_agent_override.clone();
        }
        let mut js = String::new();
        let mut css = String::new();
        for ext in &self.profile_data.extensions {
            if !ext.enabled {
                continue;
            }
            if !ext.js_code.trim().is_empty() {
                js.push_str(&format!("\ntry {{ {} }} catch (_) {{}}\n", ext.js_code));
            }
            if !ext.css_code.trim().is_empty() {
                css.push_str(&format!("\n{}\n", ext.css_code));
            }
        }
        if let Ok(mut j) = self.flags.ext_js.write() {
            *j = js;
        }
        if let Ok(mut c) = self.flags.ext_css.write() {
            *c = css;
        }
    }

    fn create_window(&mut self, is_incognito: bool, initial_urls: Vec<String>) -> Option<u64> {
        let win_id = self.next_win_id;
        self.next_win_id += 1;

        let class_w = to_wide(MAIN_CLASS);
        let title_w = to_wide(if is_incognito { "Chrime (Incognito)" } else { "Chrime" });
        let hinst = unsafe { GetModuleHandleW(None).unwrap_or_default() };

        let work = unsafe {
            let mut rc = RECT { left: 0, top: 0, right: 1920, bottom: 1040 };
            let _ = windows::Win32::UI::WindowsAndMessaging::SystemParametersInfoW(
                windows::Win32::UI::WindowsAndMessaging::SPI_GETWORKAREA,
                0,
                Some(&mut rc as *mut _ as *mut _),
                Default::default(),
            );
            rc
        };
        let w = 1280i32.min(work.right - work.left - 40).max(760);
        let h = 820i32.min(work.bottom - work.top - 40).max(520);
        let x = work.left + ((work.right - work.left) - w) / 2 + ((win_id as i32 - 1) % 5) * 24;
        let y = work.top + ((work.bottom - work.top) - h) / 2 + ((win_id as i32 - 1) % 5) * 24;

        let hwnd = unsafe {
            CreateWindowExW(
                Default::default(),
                PCWSTR(class_w.as_ptr()),
                PCWSTR(title_w.as_ptr()),
                WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
                x,
                y,
                w,
                h,
                None,
                None,
                Some(hinst.into()),
                None,
            )
            .ok()?
        };

        let pal = palette_for(&self.profile_data.settings.theme, is_incognito);
        apply_dwm_frame_style(hwnd, pal.is_dark, true);
        apply_embedded_window_icon(hwnd);

        let popup = NativePopup::new(hwnd, self.d2d.clone(), pal)?;
        let ext_popup = ExtPopupWindow::new(hwnd, self.d2d.clone(), pal)?;
        let status_bubble = StatusBubble::new(hwnd, self.d2d.clone(), pal)?;
        let tooltip_bubble = StatusBubble::new(hwnd, self.d2d.clone(), pal)?;

        let bw = BrowserWindow {
            hwnd,
            is_incognito,
            rt: None,
            chrome_bar: ChromeBar::new(),
            popup,
            ext_popup,
            status_bubble,
            tooltip_bubble,
            tabs: Vec::new(),
            tab_hosts: HashMap::new(),
            active_tab_id: String::new(),
            groups: Vec::new(),
            side_panel: None,
            side_panel_mode: "none".into(),
            is_fullscreen: false,
            saved_placement_rect: None,
            tracking_mouse: false,
            omnibox_suggestions: Vec::new(),
            omnibox_selected_idx: -1,
            pending_permission: None,
            last_popup_closed: None,
            last_ext_popup_closed: None,
            hover_tooltip_target: None,
            tooltip_shown_for: None,
        };

        self.hwnd_to_win.insert(hwnd.0 as isize, win_id);
        self.windows.insert(win_id, bw);

        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
            SetTimer(Some(hwnd), TIMER_TICK, 45, None);
        }

        let restored_tabs: Vec<(String, bool, Option<String>)> = if initial_urls.is_empty() {
            if is_incognito {
                vec![(internal_url("incognito"), false, None)]
            } else {
                match self.profile_data.settings.startup_mode.as_str() {
                    "continue" if !self.profile_data.last_session.is_empty() => self
                        .profile_data
                        .last_session
                        .iter()
                        .map(|s| (s.url.clone(), s.pinned, s.group_id.clone()))
                        .collect(),
                    "specific" => vec![(
                        resolve_omnibox_input(
                            &self.profile_data.settings.startup_url,
                            &self.profile_data.settings.search_engine,
                        ),
                        false,
                        None,
                    )],
                    _ => vec![(internal_url("newtab"), false, None)],
                }
            }
        } else {
            initial_urls.into_iter().map(|u| (u, false, None)).collect()
        };

        for (i, (u, pinned, group_id)) in restored_tabs.into_iter().enumerate() {
            if let Some(tid) = self.create_tab(win_id, u, i == 0, None) {
                if pinned || group_id.is_some() {
                    if let Some(win) = self.windows.get_mut(&win_id) {
                        if let Some(t) = win.tabs.iter_mut().find(|t| t.id == tid) {
                            t.is_pinned = pinned;
                            t.group_id = group_id;
                        }
                    }
                }
            }
        }

        if !is_incognito {
            self.ensure_ext_bridges();
        }
        self.invalidate_win(win_id);
        Some(win_id)
    }

    fn ensure_ext_bridges(&mut self) {
        let host_win = self
            .windows
            .iter()
            .find(|(_, w)| !w.is_incognito)
            .or_else(|| self.windows.iter().next())
            .map(|(&wid, w)| (wid, w.hwnd));
        let Some((_, owner_hwnd)) = host_win else { return };

        let to_spawn: Vec<String> = self
            .profile_data
            .extensions
            .iter()
            .filter(|e| {
                e.kind == "chrome"
                    && e.enabled
                    && !self.ext_bridges.contains_key(&e.id)
                    && !self.ext_bridges_pending.contains(&e.id)
            })
            .map(|e| e.id.clone())
            .collect();

        for ext_id in to_spawn {
            self.ext_bridges_pending.insert(ext_id.clone());
            spawn_ext_badge_bridge(owner_hwnd, self.env.clone(), false, ext_id);
        }
    }

    fn teardown_ext_bridge(&mut self, ext_id: &str) {
        self.ext_bridges_pending.remove(ext_id);
        if let Some((_, mut br)) = self.ext_bridges.remove(ext_id) {
            br.close();
        }
    }

    fn open_extension_action(&mut self, win_id: u64, ext_id: &str, anchor_override: Option<RectF>) {
        // Check toggle-on-reclick & debounce before opening
        if let Some(win) = self.windows.get_mut(&win_id) {
            win.tooltip_bubble.hide();
            win.hover_tooltip_target = None;
            win.tooltip_shown_for = None;
            win.popup.hide();
            if win.ext_popup.current_ext_id().as_deref() == Some(ext_id) {
                win.ext_popup.close();
                win.last_ext_popup_closed = Some((ext_id.to_string(), Instant::now()));
                self.invalidate_win(win_id);
                return;
            }
            if let Some((last_id, t)) = &win.last_ext_popup_closed {
                if last_id == ext_id && t.elapsed().as_millis() < 260 {
                    win.last_ext_popup_closed = None;
                    return;
                }
            }
        }

        let Some(ext) = self.profile_data.extensions.iter().find(|e| e.id == ext_id).cloned() else {
            return;
        };

        if !ext.enabled {
            self.create_tab(win_id, internal_url("extensions"), true, None);
            return;
        }

        if ext.kind == "chrome" {
            if !ext.default_popup.is_empty() {
                let Some(win) = self.windows.get(&win_id) else { return };
                let anchor = anchor_override
                    .or_else(|| {
                        win.chrome_bar
                            .pinned_ext_rects
                            .iter()
                            .find(|(id, _)| id == ext_id)
                            .map(|(_, r)| *r)
                    })
                    .unwrap_or(win.chrome_bar.extensions_rect);
                let (ar, ab) = Self::client_dip_to_screen_px(win.hwnd, anchor.right(), anchor.bottom() + 4.0);
                let popup_url = format!(
                    "chrome-extension://{}/{}",
                    ext.id,
                    ext.default_popup.trim_start_matches('/')
                );
                let pal = palette_for(&self.profile_data.settings.theme, win.is_incognito);
                win.ext_popup.open(
                    ext.id.clone(),
                    popup_url,
                    ar,
                    ab,
                    self.env.clone(),
                    win.is_incognito,
                    pal,
                );
                self.invalidate_win(win_id);
            } else {
                // No default_popup -> forward click to chrome.action.onClicked
                if let Some((_, br)) = self.ext_bridges.get(&ext.id) {
                    br.dispatch_action_click();
                } else {
                    self.ensure_ext_bridges();
                }
            }
            return;
        }

        // Built-in or userscript extensions: never silently toggle enable/disable on toolbar left-click
        if ext.id == "ext-adblock" {
            let anchor = self
                .windows
                .get(&win_id)
                .map(|w| w.chrome_bar.site_info_rect)
                .unwrap_or_default();
            let act = self
                .windows
                .get(&win_id)
                .and_then(|w| w.tabs.iter().find(|t| t.id == w.active_tab_id).cloned());
            let url = act.as_ref().map(|t| t.url.clone()).unwrap_or_default();
            let host = url::Url::parse(&url)
                .ok()
                .and_then(|u| u.host_str().map(|s| s.to_string()))
                .unwrap_or_else(|| "Chrime".into());
            let content = PopupContent::SiteInfo {
                host,
                url: display_url(&url),
                is_secure: act.as_ref().map(|t| t.is_secure).unwrap_or(true),
                blocked_count: act.as_ref().map(|t| t.blocked_count).unwrap_or(0),
                adblock_enabled: self.profile_data.settings.adblock_enabled,
                do_not_track: self.profile_data.settings.do_not_track,
            };
            self.show_or_toggle_popup(win_id, anchor, false, content, None);
        } else {
            self.create_tab(win_id, internal_url("extensions"), true, None);
        }
    }

    fn reload_extension(&mut self, win_id: u64, id: &str) {
        let source_path = self
            .profile_data
            .extensions
            .iter()
            .find(|e| e.id == id && e.kind == "chrome")
            .map(|e| e.source_path.clone())
            .unwrap_or_default();
        if source_path.is_empty() {
            self.notify_extensions_page("Extension folder path not available for reload", true);
            return;
        }
        for w in self.windows.values() {
            if w.ext_popup.current_ext_id().as_deref() == Some(id) {
                w.ext_popup.close();
            }
        }
        self.teardown_ext_bridge(id);

        let core_and_hwnd = self
            .windows
            .get(&win_id)
            .and_then(|w| {
                w.tab_hosts
                    .get(&w.active_tab_id)
                    .and_then(|h| h.core.clone())
                    .or_else(|| w.tab_hosts.values().find_map(|h| h.core.clone()))
                    .map(|c| (w.hwnd, c))
            })
            .or_else(|| {
                self.windows
                    .values()
                    .find_map(|w| w.tab_hosts.values().find_map(|h| h.core.clone()).map(|c| (w.hwnd, c)))
            });
        if let Some((hwnd, core)) = core_and_hwnd {
            reload_browser_extension(hwnd, &core, id.to_string(), PathBuf::from(source_path));
        }
    }

    fn remove_extension(&mut self, win_id: u64, id: &str) {
        let is_chrome = self
            .profile_data
            .extensions
            .iter()
            .any(|e| e.id == id && e.kind == "chrome");
        for w in self.windows.values() {
            if w.ext_popup.current_ext_id().as_deref() == Some(id) {
                w.ext_popup.close();
            }
        }
        self.teardown_ext_bridge(id);
        if is_chrome {
            if let Some(core) = self
                .windows
                .get(&win_id)
                .and_then(|w| w.tab_hosts.get(&w.active_tab_id).and_then(|h| h.core.as_ref()))
                .or_else(|| {
                    self.windows
                        .values()
                        .find_map(|w| w.tab_hosts.values().find_map(|h| h.core.as_ref()))
                })
            {
                remove_browser_extension(core, id.to_string());
            }
        }
        self.profile_data.extensions.retain(|e| e.id != id || e.builtin);
        self.sync_flags();
        self.save();
        self.refresh_all_internal_tabs("extensions");
        self.refresh_popup_if_open(win_id);
        for wid in self.windows.keys().copied().collect::<Vec<_>>() {
            self.invalidate_win(wid);
        }
    }

    fn content_bounds_px(&self, win_id: u64) -> (RECT, Option<RECT>) {
        let Some(win) = self.windows.get(&win_id) else {
            return (RECT::default(), None);
        };
        let (pw, ph) = client_size_px(win.hwnd);
        let scale = window_dpi_scale(win.hwnd);
        let top_px = if win.is_fullscreen {
            0
        } else {
            (chrome_bar_height(self.effective_bookmarks_bar_visible()) * scale).round() as i32
        };
        let sp_open = !win.is_fullscreen && win.side_panel_mode != "none" && win.side_panel.is_some();
        let sp_w = if sp_open { (SIDE_PANEL_WIDTH * scale).round() as i32 } else { 0 };
        let tab_r = RECT {
            left: 0,
            top: top_px,
            right: (pw - sp_w).max(1),
            bottom: ph.max(top_px + 1),
        };
        let sp_r = if sp_open {
            Some(RECT {
                left: (pw - sp_w).max(0),
                top: top_px,
                right: pw,
                bottom: ph.max(top_px + 1),
            })
        } else {
            None
        };
        (tab_r, sp_r)
    }

    fn layout_window(&mut self, win_id: u64) {
        let (tab_r, sp_r) = self.content_bounds_px(win_id);
        if let Some(win) = self.windows.get_mut(&win_id) {
            for (tid, host) in &mut win.tab_hosts {
                let vis = tid == &win.active_tab_id;
                host.set_visible(vis);
                if vis {
                    host.set_bounds(tab_r);
                }
            }
            if let Some(sp) = &mut win.side_panel {
                if let Some(sr) = sp_r {
                    sp.set_bounds(sr);
                    sp.set_visible(true);
                } else {
                    sp.set_visible(false);
                }
            }
        }
        self.invalidate_win(win_id);
    }

    fn invalidate_win(&self, win_id: u64) {
        if let Some(win) = self.windows.get(&win_id) {
            unsafe {
                let _ = InvalidateRect(Some(win.hwnd), None, false);
            }
        }
    }

    fn create_tab(
        &mut self,
        win_id: u64,
        raw_url: String,
        activate: bool,
        pending_nw: Option<(
            webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2NewWindowRequestedEventArgs,
            ICoreWebView2Deferral,
        )>,
    ) -> Option<String> {
        let resolved = if pending_nw.is_some() {
            raw_url
        } else if raw_url.starts_with("http://")
            || raw_url.starts_with("https://")
            || raw_url.starts_with("file://")
            || raw_url.starts_with("data:")
            || raw_url.starts_with("view-source:")
            || raw_url.starts_with("chrime://")
        {
            raw_url
        } else {
            resolve_omnibox_input(&raw_url, &self.profile_data.settings.search_engine)
        };

        // Reuse singleton internal pages (settings, history, extensions, etc.)
        if pending_nw.is_none() && is_internal_url(&resolved) {
            let route = extract_internal_route(&resolved);
            let is_singleton = matches!(
                route.as_deref(),
                Some("history" | "bookmarks" | "downloads" | "extensions" | "settings" | "passwords" | "flags" | "tasks" | "reading" | "help" | "version")
            );
            if is_singleton {
                let existing = self.windows.get(&win_id).and_then(|w| {
                    w.tabs
                        .iter()
                        .find(|t| extract_internal_route(&t.url) == route)
                        .map(|t| t.id.clone())
                });
                if let Some(eid) = existing {
                    self.activate_tab(win_id, &eid);
                    if let Some(r) = route {
                        self.push_page_data(win_id, &eid, &r);
                    }
                    return Some(eid);
                }
            }
        }

        let tab_id = uuid::Uuid::new_v4().to_string();
        let tab = TabMeta::new(tab_id.clone(), resolved.clone());
        let (bounds, _) = self.content_bounds_px(win_id);
        let default_zoom = self.profile_data.settings.default_zoom;
        let is_incog = self.windows.get(&win_id)?.is_incognito;
        let hwnd = self.windows.get(&win_id)?.hwnd;
        let pal = palette_for(&self.profile_data.settings.theme, is_incog);

        let initial_nav = if pending_nw.is_some() { None } else { Some(resolved) };
        let host = WebTabHost::new(initial_nav, bounds, activate, default_zoom);

        let starts_internal = tab.is_internal;
        if let Some(win) = self.windows.get_mut(&win_id) {
            win.tabs.push(tab);
            win.tab_hosts.insert(tab_id.clone(), host);
        }

        spawn_tab_webview(
            hwnd,
            self.env.clone(),
            self.d2d.clone(),
            self.flags.clone(),
            is_incog,
            tab_id.clone(),
            pal,
            starts_internal,
            pending_nw,
        );

        if activate {
            self.activate_tab(win_id, &tab_id);
        } else {
            self.invalidate_win(win_id);
        }
        Some(tab_id)
    }

    fn activate_tab(&mut self, win_id: u64, tab_id: &str) {
        if let Some(win) = self.windows.get_mut(&win_id) {
            if !win.tabs.iter().any(|t| t.id == tab_id) {
                return;
            }
            win.active_tab_id = tab_id.to_string();
            win.popup.hide();
            win.ext_popup.close();
            win.status_bubble.hide();
            win.tooltip_bubble.hide();
            win.hover_tooltip_target = None;
            win.tooltip_shown_for = None;
            win.chrome_bar.omnibox.focused = false;
            win.chrome_bar.omnibox.dirty = false;
            let active_clone = win.tabs.iter().find(|t| t.id == tab_id).cloned();
            win.chrome_bar.sync_omnibox_url(active_clone.as_ref(), true);
            if let Some(tab) = active_clone {
                let wt = if win.is_incognito {
                    format!("{} — Chrime (Incognito)", tab.title)
                } else {
                    format!("{} — Chrime", tab.title)
                };
                let w = to_wide(&wt);
                unsafe {
                    let _ = windows::Win32::UI::WindowsAndMessaging::SetWindowTextW(win.hwnd, PCWSTR(w.as_ptr()));
                }
            }
        }
        self.layout_window(win_id);
    }

    fn close_tab(&mut self, win_id: u64, tab_id: &str) {
        let mut closed_snap: Option<TabSnapshot> = None;
        let mut next_active: Option<String> = None;
        let mut should_close_window = false;

        if let Some(win) = self.windows.get_mut(&win_id) {
            if let Some(idx) = win.tabs.iter().position(|t| t.id == tab_id) {
                let t = win.tabs.remove(idx);
                if !win.is_incognito && !t.is_internal {
                    closed_snap = Some(TabSnapshot {
                        url: t.url,
                        title: t.title,
                        pinned: t.is_pinned,
                        group_id: t.group_id,
                    });
                }
                if let Some(mut host) = win.tab_hosts.remove(tab_id) {
                    host.close();
                }
                if win.tabs.is_empty() {
                    should_close_window = true;
                } else if win.active_tab_id == tab_id {
                    let ni = idx.min(win.tabs.len() - 1);
                    next_active = Some(win.tabs[ni].id.clone());
                }
            } else {
                return;
            }
        } else {
            return;
        }

        if let Some(snap) = closed_snap {
            self.profile_data.recently_closed.insert(0, snap);
            self.profile_data.recently_closed.truncate(25);
            self.save();
            self.refresh_all_internal_tabs("history");
        }

        if should_close_window {
            if let Some(win) = self.windows.get(&win_id) {
                unsafe {
                    let _ = PostMessageW(Some(win.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
            }
            return;
        }
        self.save_session(win_id);
        if let Some(na) = next_active {
            self.activate_tab(win_id, &na);
        } else {
            self.invalidate_win(win_id);
        }
    }

    fn save_session(&mut self, win_id: u64) {
        if let Some(win) = self.windows.get(&win_id) {
            if !win.is_incognito && !win.tabs.is_empty() {
                self.profile_data.last_session = win
                    .tabs
                    .iter()
                    .map(|t| TabSnapshot {
                        url: t.url.clone(),
                        title: t.title.clone(),
                        pinned: t.is_pinned,
                        group_id: t.group_id.clone(),
                    })
                    .collect();
                self.save();
            }
        }
    }

    fn navigate_active(&mut self, win_id: u64, raw_url: &str, new_tab: bool) {
        let resolved = resolve_omnibox_input(raw_url, &self.profile_data.settings.search_engine);
        if new_tab {
            self.create_tab(win_id, resolved, true, None);
            return;
        }
        if let Some(win) = self.windows.get_mut(&win_id) {
            win.popup.hide();
            win.chrome_bar.omnibox.focused = false;
            win.chrome_bar.omnibox.dirty = false;
            win.chrome_bar.omnibox.inline_suffix.clear();
            let active = win.active_tab_id.clone();
            if let Some(t) = win.tabs.iter_mut().find(|t| t.id == active) {
                t.url = resolved.clone();
                t.is_internal = is_internal_url(&resolved);
                t.is_secure = resolved.starts_with("https://") || t.is_internal;
                t.blocked_count = 0;
                t.favicon_png = None;
                if t.is_internal {
                    t.title = internal_tab_title(&resolved);
                }
            }
            let clone_tab = win.tabs.iter().find(|t| t.id == active).cloned();
            win.chrome_bar.sync_omnibox_url(clone_tab.as_ref(), true);
            let is_int = is_internal_url(&resolved);
            let pal = palette_for(&self.profile_data.settings.theme, win.is_incognito);
            if let Some(host) = win.tab_hosts.get_mut(&active) {
                if is_int {
                    let (r, g, b) = pal.webview_bg_rgb();
                    host.set_default_bg(r, g, b);
                } else {
                    host.set_default_bg(255, 255, 255);
                }
                host.navigate(&resolved);
                host.focus();
            }
        }
        self.invalidate_win(win_id);
    }

    fn record_history(&mut self, win_id: u64, url: &str, title: &str, favicon: &str) {
        if is_internal_url(url) || url.is_empty() || url.starts_with("about:") {
            return;
        }
        if self.windows.get(&win_id).map(|w| w.is_incognito).unwrap_or(false) {
            return;
        }
        let ul = url.to_lowercase();
        if ul.contains("accounts.google.com/gsi/") || ul.contains("accounts.google.com/v3/signin") {
            return;
        }
        let now = chrono::Utc::now().timestamp();
        let norm = url.trim_end_matches('/');
        if let Some(pos) = self
            .profile_data
            .history
            .iter()
            .position(|h| h.url.trim_end_matches('/') == norm)
        {
            let mut ex = self.profile_data.history.remove(pos);
            if !title.is_empty() {
                ex.title = title.to_string();
            }
            if !favicon.is_empty() {
                ex.favicon = favicon.to_string();
            }
            ex.visited_at = now;
            ex.visit_count += 1;
            self.profile_data.history.insert(0, ex);
        } else {
            self.profile_data.history.insert(
                0,
                HistoryEntry {
                    id: uuid::Uuid::new_v4().to_string(),
                    title: if title.is_empty() { url.to_string() } else { title.to_string() },
                    url: url.to_string(),
                    favicon: favicon.to_string(),
                    visited_at: now,
                    visit_count: 1,
                },
            );
            self.profile_data.history.truncate(2000);
        }
        self.save();
        self.refresh_all_internal_tabs("history");
        self.refresh_all_internal_tabs("newtab");
    }

    fn apply_theme_everywhere(&mut self) {
        let theme = self.profile_data.settings.theme.clone();
        let theme_json = serde_json::to_string(&theme).unwrap_or_else(|_| "\"dark\"".into());
        let js_page = format!("window.__setTheme && window.__setTheme({});", theme_json);
        for win in self.windows.values_mut() {
            let pal = palette_for(&theme, win.is_incognito);
            apply_dwm_frame_style(win.hwnd, pal.is_dark, true);
            win.popup.set_theme(pal);
            win.ext_popup.set_theme(pal);
            win.status_bubble.set_theme(pal);
            win.tooltip_bubble.set_theme(pal);
            for (tid, host) in &win.tab_hosts {
                let is_int = win.tabs.iter().any(|t| &t.id == tid && t.is_internal);
                host.apply_theme(&pal, is_int);
                if is_int {
                    host.eval_script(&js_page);
                }
            }
            if let Some(sp) = &win.side_panel {
                sp.apply_theme(&pal, true);
                sp.eval_script(&format!(
                    "window.__setTheme && window.__setTheme({}, {});",
                    theme_json, win.is_incognito
                ));
            }
            unsafe {
                let _ = InvalidateRect(Some(win.hwnd), None, false);
            }
        }
        update_all_popup_browser_themes(palette_for(&theme, false));
    }

    fn toggle_fullscreen(&mut self, win_id: u64) {
        if let Some(win) = self.windows.get_mut(&win_id) {
            win.is_fullscreen = !win.is_fullscreen;
            unsafe {
                if win.is_fullscreen {
                    win.saved_placement_rect = Some(crate::win32_util::window_rect_px(win.hwnd));
                    let mon = windows::Win32::Graphics::Gdi::MonitorFromWindow(
                        win.hwnd,
                        windows::Win32::Graphics::Gdi::MONITOR_DEFAULTTONEAREST,
                    );
                    let mut mi = windows::Win32::Graphics::Gdi::MONITORINFO {
                        cbSize: std::mem::size_of::<windows::Win32::Graphics::Gdi::MONITORINFO>() as u32,
                        ..Default::default()
                    };
                    let _ = windows::Win32::Graphics::Gdi::GetMonitorInfoW(mon, &mut mi);
                    let style = GetWindowLongPtrW(win.hwnd, GWL_STYLE);
                    SetWindowLongPtrW(win.hwnd, GWL_STYLE, (style & !(WS_OVERLAPPEDWINDOW.0 as isize)) | (WS_POPUP.0 as isize));
                    let _ = SetWindowPos(
                        win.hwnd,
                        None,
                        mi.rcMonitor.left,
                        mi.rcMonitor.top,
                        mi.rcMonitor.right - mi.rcMonitor.left,
                        mi.rcMonitor.bottom - mi.rcMonitor.top,
                        SWP_NOZORDER | SWP_FRAMECHANGED | SWP_NOOWNERZORDER,
                    );
                } else {
                    let style = GetWindowLongPtrW(win.hwnd, GWL_STYLE);
                    SetWindowLongPtrW(win.hwnd, GWL_STYLE, (style & !(WS_POPUP.0 as isize)) | (WS_OVERLAPPEDWINDOW.0 as isize));
                    if let Some(rc) = win.saved_placement_rect.take() {
                        let _ = SetWindowPos(
                            win.hwnd,
                            None,
                            rc.left,
                            rc.top,
                            rc.right - rc.left,
                            rc.bottom - rc.top,
                            SWP_NOZORDER | SWP_FRAMECHANGED | SWP_NOOWNERZORDER,
                        );
                    }
                }
            }
        }
        self.layout_window(win_id);
    }

    fn toggle_side_panel(&mut self, win_id: u64, mode: &str) {
        let mut need_spawn = false;
        let is_incog;
        let hwnd;
        {
            let Some(win) = self.windows.get_mut(&win_id) else { return };
            is_incog = win.is_incognito;
            hwnd = win.hwnd;
            let next = if mode == "toggle" {
                if win.side_panel_mode == "none" { "bookmarks".to_string() } else { "none".to_string() }
            } else {
                mode.to_string()
            };
            win.side_panel_mode = next.clone();
            if next != "none" && win.side_panel.is_none() {
                need_spawn = true;
            }
        }
        if need_spawn {
            let (_, sp_r) = self.content_bounds_px(win_id);
            let rect = sp_r.unwrap_or(RECT { left: 0, top: 78, right: 320, bottom: 700 });
            let pal = palette_for(&self.profile_data.settings.theme, is_incog);
            let host = WebTabHost::new(Some(internal_url("sidepanel")), rect, true, 1.0);
            if let Some(win) = self.windows.get_mut(&win_id) {
                win.side_panel = Some(host);
            }
            spawn_tab_webview(
                hwnd,
                self.env.clone(),
                self.d2d.clone(),
                self.flags.clone(),
                is_incog,
                SIDE_PANEL_TAB_ID.into(),
                pal,
                true,
                None,
            );
        }
        self.layout_window(win_id);
        self.push_side_panel_data(win_id);
    }

    fn push_side_panel_data(&self, win_id: u64) {
        let Some(win) = self.windows.get(&win_id) else { return };
        let Some(sp) = &win.side_panel else { return };
        let data = json!({
            "mode": win.side_panel_mode,
            "bookmarks": self.profile_data.bookmarks,
            "reading_list": self.profile_data.reading_list,
            "history": self.profile_data.history,
        });
        sp.eval_script(&format!(
            "window.__applySidePanel && window.__applySidePanel({});",
            serde_json::to_string(&data).unwrap_or_else(|_| "{}".into())
        ));
    }

    fn build_page_data(&self, page: &str) -> Value {
        match page {
            "newtab" => {
                let manual_hosts: std::collections::HashSet<String> = self
                    .profile_data
                    .shortcuts
                    .iter()
                    .filter_map(|s| url::Url::parse(&s.url).ok().and_then(|u| u.host_str().map(|h| h.to_lowercase())))
                    .collect();
                let mut host_stats: HashMap<String, (u32, String, String, String)> = HashMap::new();
                for h in &self.profile_data.history {
                    if let Ok(parsed) = url::Url::parse(&h.url) {
                        if let Some(hr) = parsed.host_str() {
                            let host = hr.to_lowercase();
                            if manual_hosts.contains(&host)
                                || host.is_empty()
                                || host.starts_with("accounts.")
                                || host.contains("oauth")
                            {
                                continue;
                            }
                            let label = host.trim_start_matches("www.").split('.').next().unwrap_or(&host);
                            let mut chars = label.chars();
                            let title = match chars.next() {
                                Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
                                None => host.clone(),
                            };
                            let origin = format!("{}://{}", parsed.scheme(), hr);
                            let e = host_stats.entry(host).or_insert((0, title, origin, h.favicon.clone()));
                            e.0 += h.visit_count.max(1);
                            if e.3.is_empty() && !h.favicon.is_empty() {
                                e.3 = h.favicon.clone();
                            }
                        }
                    }
                }
                let mut top: Vec<_> = host_stats.into_values().collect();
                top.sort_by(|a, b| b.0.cmp(&a.0));
                let mv: Vec<Value> = top
                    .into_iter()
                    .take((8usize).saturating_sub(self.profile_data.shortcuts.len()))
                    .map(|(visits, title, url, favicon)| json!({ "title": title, "url": url, "favicon": favicon, "visits": visits }))
                    .collect();
                json!({
                    "ntp_wallpaper": self.profile_data.settings.ntp_wallpaper,
                    "search_engine_name": find_search_engine(&self.profile_data.settings.search_engine).name,
                    "shortcuts": self.profile_data.shortcuts,
                    "most_visited": mv,
                    "adblock_enabled": self.profile_data.settings.adblock_enabled,
                })
            }
            "history" => json!({
                "history": self.profile_data.history,
                "recently_closed": self.profile_data.recently_closed,
            }),
            "bookmarks" => json!({ "bookmarks": self.profile_data.bookmarks }),
            "downloads" => json!({ "downloads": self.profile_data.downloads }),
            "settings" => json!({
                "settings": self.profile_data.settings,
                "site_permissions": self.profile_data.site_permissions,
            }),
            "extensions" => json!({
                "extensions": self.profile_data.extensions,
                "developer_mode": self.profile_data.settings.developer_mode,
                "pin_new_extensions": self.profile_data.settings.pin_new_extensions,
            }),
            "passwords" => json!({ "passwords": self.profile_data.passwords }),
            "flags" => json!({ "flags": self.profile_data.settings.flags }),
            "reading" => json!({ "reading_list": self.profile_data.reading_list }),
            "version" => json!({ "engine_version": self.env.browser_version }),
            "tasks" => {
                let tabs: Vec<Value> = self
                    .windows
                    .values()
                    .flat_map(|w| {
                        w.tabs.iter().map(|t| {
                            json!({
                                "id": t.id,
                                "title": t.title,
                                "url": t.url,
                                "display_url": display_url(&t.url),
                                "is_loading": t.is_loading,
                                "is_audible": t.is_audible,
                                "is_muted": t.is_muted,
                                "is_pinned": t.is_pinned,
                                "blocked_count": t.blocked_count,
                                "zoom_factor": t.zoom_factor,
                            })
                        })
                    })
                    .collect();
                let procs = self.env.process_infos();
                json!({ "tabs": tabs, "processes": procs })
            }
            _ => json!({}),
        }
    }

    fn push_page_data(&self, win_id: u64, tab_id: &str, page: &str) {
        let Some(win) = self.windows.get(&win_id) else { return };
        let Some(host) = win.tab_hosts.get(tab_id) else { return };
        let data = self.build_page_data(page);
        host.eval_script(&format!(
            "window.__onPageData && window.__onPageData({});",
            serde_json::to_string(&data).unwrap_or_else(|_| "{}".into())
        ));
    }

    fn refresh_all_internal_tabs(&self, route: &str) {
        for wid in self.windows.keys().copied().collect::<Vec<_>>() {
            if matches!(route, "bookmarks" | "reading" | "history") {
                self.push_side_panel_data(wid);
            }
        }
        let targets: Vec<(u64, String)> = self
            .windows
            .iter()
            .flat_map(|(wid, w)| {
                w.tabs
                    .iter()
                    .filter(|t| extract_internal_route(&t.url).as_deref() == Some(route))
                    .map(|t| (*wid, t.id.clone()))
                    .collect::<Vec<_>>()
            })
            .collect();
        for (wid, tid) in targets {
            self.push_page_data(wid, &tid, route);
        }
    }

    fn client_dip_to_screen_px(hwnd: HWND, x_dip: f32, y_dip: f32) -> (i32, i32) {
        let scale = window_dpi_scale(hwnd);
        let mut pt = POINT {
            x: (x_dip * scale).round() as i32,
            y: (y_dip * scale).round() as i32,
        };
        unsafe {
            let _ = ClientToScreen(hwnd, &mut pt);
        }
        (pt.x, pt.y)
    }

    fn show_or_toggle_popup(
        &mut self,
        win_id: u64,
        anchor_rect: RectF,
        align_right: bool,
        content: PopupContent,
        initial_input: Option<(&str, &str)>,
    ) {
        let kind = content.kind_name().unwrap_or("");
        let Some(win) = self.windows.get_mut(&win_id) else { return };
        win.tooltip_bubble.hide();
        win.hover_tooltip_target = None;
        win.tooltip_shown_for = None;
        if kind != "omnibox" {
            win.ext_popup.close();
            if win.popup.current_kind() == Some(kind) {
                win.popup.hide();
                win.last_popup_closed = Some((kind.into(), Instant::now()));
                self.invalidate_win(win_id);
                return;
            }
            if let Some((last_k, t)) = &win.last_popup_closed {
                if last_k == kind && t.elapsed().as_millis() < 240 {
                    win.last_popup_closed = None;
                    return;
                }
            }
        }
        let ax = if align_right { anchor_rect.right() } else { anchor_rect.x };
        let ay = anchor_rect.bottom() + 4.0;
        let (sx, sy) = Self::client_dip_to_screen_px(win.hwnd, ax, ay);
        win.popup.show(sx, sy, anchor_rect.w, align_right, content, initial_input);
        self.invalidate_win(win_id);
    }

    fn update_omnibox_dropdown(&mut self, win_id: u64, allow_inline: bool) {
        let query = match self.windows.get(&win_id) {
            Some(w) => w.chrome_bar.omnibox.text.clone(),
            None => return,
        };
        if query.trim().is_empty() {
            if let Some(win) = self.windows.get_mut(&win_id) {
                win.chrome_bar.omnibox.inline_suffix.clear();
                win.omnibox_suggestions.clear();
                win.omnibox_selected_idx = -1;
                if win.popup.current_kind() == Some("omnibox") {
                    win.popup.hide();
                }
            }
            self.invalidate_win(win_id);
            return;
        }
        let res = build_suggestions(&query, &self.profile_data, allow_inline);
        if let Some(win) = self.windows.get_mut(&win_id) {
            win.chrome_bar.omnibox.inline_suffix = res.inline_suffix;
            win.omnibox_suggestions = res.suggestions.clone();
            win.omnibox_selected_idx = if res.suggestions.is_empty() { -1 } else { 0 };
            let anchor = win.chrome_bar.omnibox_wrap_rect;
            let (sx, sy) = Self::client_dip_to_screen_px(win.hwnd, anchor.x, anchor.bottom() + 4.0);
            win.popup.show(
                sx,
                sy,
                anchor.w,
                false,
                PopupContent::Omnibox {
                    suggestions: res.suggestions,
                    selected_idx: win.omnibox_selected_idx,
                },
                None,
            );
        }
        self.invalidate_win(win_id);
    }

    fn open_find_bar(&mut self, win_id: u64) {
        let (sx, sy, w) = {
            let Some(win) = self.windows.get(&win_id) else { return };
            let (pw, _) = client_size_px(win.hwnd);
            let scale = window_dpi_scale(win.hwnd);
            let lw = pw as f32 / scale;
            let y = chrome_bar_height(self.effective_bookmarks_bar_visible()) + 6.0;
            let (sx, sy) = Self::client_dip_to_screen_px(win.hwnd, lw - 16.0, y);
            (sx, sy, 340.0)
        };
        if let Some(win) = self.windows.get_mut(&win_id) {
            win.popup.show(
                sx,
                sy,
                w,
                true,
                PopupContent::FindBar { match_info: String::new() },
                Some(("", "Find in page")),
            );
        }
    }

    fn handle_shortcut(&mut self, win_id: u64, action: &str) {
        match action {
            "new_tab" => {
                let u = if self.windows.get(&win_id).map(|w| w.is_incognito).unwrap_or(false) {
                    internal_url("incognito")
                } else {
                    internal_url("newtab")
                };
                self.create_tab(win_id, u, true, None);
            }
            "close_tab" => {
                if let Some(tid) = self.windows.get(&win_id).map(|w| w.active_tab_id.clone()) {
                    self.close_tab(win_id, &tid);
                }
            }
            "reopen_tab" => {
                if let Some(snap) = self.profile_data.recently_closed.first().cloned() {
                    self.profile_data.recently_closed.remove(0);
                    self.save();
                    self.create_tab(win_id, snap.url, true, None);
                }
            }
            "new_window" => { self.create_window(false, vec![]); }
            "new_incognito" => { self.create_window(true, vec![]); }
            "focus_omnibox" => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    win.popup.hide();
                    win.chrome_bar.omnibox.focused = true;
                    win.chrome_bar.omnibox.select_all();
                    unsafe { let _ = SetFocus(Some(win.hwnd)); }
                }
                self.invalidate_win(win_id);
            }
            "reload" => {
                if let Some(win) = self.windows.get(&win_id) {
                    if let Some(h) = win.tab_hosts.get(&win.active_tab_id) { h.reload(false); }
                }
            }
            "hard_reload" => {
                if let Some(win) = self.windows.get(&win_id) {
                    if let Some(h) = win.tab_hosts.get(&win.active_tab_id) { h.reload(true); }
                }
            }
            "back" => {
                if let Some(win) = self.windows.get(&win_id) {
                    if let Some(h) = win.tab_hosts.get(&win.active_tab_id) { h.go_back(); }
                }
            }
            "forward" => {
                if let Some(win) = self.windows.get(&win_id) {
                    if let Some(h) = win.tab_hosts.get(&win.active_tab_id) { h.go_forward(); }
                }
            }
            "home" => {
                let h = self.profile_data.settings.home_url.clone();
                self.navigate_active(win_id, &h, false);
            }
            "bookmark_page" => self.open_bookmark_star_popup(win_id),
            "toggle_bookmarks_bar" => {
                self.profile_data.settings.show_bookmarks_bar = !self.profile_data.settings.show_bookmarks_bar;
                self.save();
                for wid in self.windows.keys().copied().collect::<Vec<_>>() {
                    self.layout_window(wid);
                }
            }
            "open_history" => { self.create_tab(win_id, internal_url("history"), true, None); }
            "open_downloads" => { self.create_tab(win_id, internal_url("downloads"), true, None); }
            "open_bookmarks" => { self.create_tab(win_id, internal_url("bookmarks"), true, None); }
            "task_manager" => { self.create_tab(win_id, internal_url("tasks"), true, None); }
            "clear_data" => { self.create_tab(win_id, internal_url("history"), true, None); }
            "find" => self.open_find_bar(win_id),
            "print" => {
                if let Some(win) = self.windows.get(&win_id) {
                    if let Some(h) = win.tab_hosts.get(&win.active_tab_id) { h.show_print_ui(); }
                }
            }
            "devtools" => {
                if let Some(win) = self.windows.get(&win_id) {
                    if let Some(h) = win.tab_hosts.get(&win.active_tab_id) { h.open_devtools(); }
                }
            }
            "view_source" => {
                let url = self.windows.get(&win_id).and_then(|w| {
                    w.tabs.iter().find(|t| t.id == w.active_tab_id).filter(|t| !t.is_internal).map(|t| t.url.clone())
                });
                if let Some(u) = url {
                    self.create_tab(win_id, format!("view-source:{}", u), true, None);
                }
            }
            "zoom_in" => self.adjust_zoom(win_id, 0.1),
            "zoom_out" => self.adjust_zoom(win_id, -0.1),
            "zoom_reset" => self.set_zoom(win_id, 1.0),
            "fullscreen" => self.toggle_fullscreen(win_id),
            "tab_search" => self.open_tab_search_popup(win_id),
            "next_tab" | "prev_tab" => {
                let next_id = self.windows.get(&win_id).and_then(|w| {
                    if w.tabs.len() < 2 { return None; }
                    let idx = w.tabs.iter().position(|t| t.id == w.active_tab_id).unwrap_or(0);
                    let n = if action == "next_tab" { (idx + 1) % w.tabs.len() } else { (idx + w.tabs.len() - 1) % w.tabs.len() };
                    Some(w.tabs[n].id.clone())
                });
                if let Some(id) = next_id { self.activate_tab(win_id, &id); }
            }
            s if s.starts_with("tab_index_") => {
                if let Ok(n) = s["tab_index_".len()..].parse::<usize>() {
                    let tid = self.windows.get(&win_id).and_then(|w| {
                        if n == 9 { w.tabs.last().map(|t| t.id.clone()) } else { w.tabs.get(n.saturating_sub(1)).map(|t| t.id.clone()) }
                    });
                    if let Some(id) = tid { self.activate_tab(win_id, &id); }
                }
            }
            _ => {}
        }
    }

    fn adjust_zoom(&mut self, win_id: u64, delta: f64) {
        let cur = self
            .windows
            .get(&win_id)
            .and_then(|w| w.tabs.iter().find(|t| t.id == w.active_tab_id).map(|t| t.zoom_factor))
            .unwrap_or(1.0);
        self.set_zoom(win_id, (cur + delta).clamp(0.25, 3.0));
    }

    fn set_zoom(&mut self, win_id: u64, factor: f64) {
        let f = factor.clamp(0.25, 3.0);
        if let Some(win) = self.windows.get_mut(&win_id) {
            let active = win.active_tab_id.clone();
            if let Some(t) = win.tabs.iter_mut().find(|t| t.id == active) {
                t.zoom_factor = f;
            }
            if let Some(h) = win.tab_hosts.get_mut(&active) {
                h.set_zoom(f);
            }
        }
        self.invalidate_win(win_id);
        self.refresh_popup_if_open(win_id);
    }

    fn open_bookmark_star_popup(&mut self, win_id: u64) {
        let cur = self.windows.get(&win_id).and_then(|w| {
            let t = w.tabs.iter().find(|t| t.id == w.active_tab_id)?;
            if t.is_internal { return None; }
            Some((t.title.clone(), t.url.clone(), t.favicon_uri.clone(), w.chrome_bar.star_rect))
        });
        let Some((title, url, fav, star_r)) = cur else { return };
        if !self.profile_data.bookmarks.iter().any(|b| b.url == url) {
            self.profile_data.bookmarks.push(Bookmark {
                id: uuid::Uuid::new_v4().to_string(),
                title: title.clone(),
                url: url.clone(),
                folder: "Bookmarks Bar".into(),
                favicon: fav,
                created_at: chrono::Utc::now().timestamp(),
            });
            self.profile_data.settings.show_bookmarks_bar = true;
            self.save();
            for wid in self.windows.keys().copied().collect::<Vec<_>>() {
                self.layout_window(wid);
            }
            self.refresh_all_internal_tabs("bookmarks");
        }
        let Some(bm) = self.profile_data.bookmarks.iter().find(|b| b.url == url).cloned() else { return };
        let mut folders = vec!["Bookmarks Bar".to_string(), "Other Bookmarks".to_string()];
        for b in &self.profile_data.bookmarks {
            if !b.folder.is_empty() && !folders.contains(&b.folder) {
                folders.push(b.folder.clone());
            }
        }
        self.show_or_toggle_popup(
            win_id,
            star_r,
            true,
            PopupContent::BookmarkEditor {
                id: bm.id,
                url: bm.url,
                folder: bm.folder,
                folders,
            },
            Some((&bm.title, "Bookmark name")),
        );
    }

    fn open_tab_search_popup(&mut self, win_id: u64) {
        let (anchor, rows) = match self.windows.get(&win_id) {
            Some(w) => (
                w.chrome_bar.tab_search_rect,
                w.tabs
                    .iter()
                    .map(|t| TabSearchRow {
                        id: t.id.clone(),
                        title: t.title.clone(),
                        display_url: display_url(&t.url),
                        active: t.id == w.active_tab_id,
                    })
                    .collect(),
            ),
            None => return,
        };
        self.show_or_toggle_popup(
            win_id,
            anchor,
            false,
            PopupContent::TabSearch { tabs: rows },
            Some(("", "Search open tabs")),
        );
    }

    fn refresh_popup_if_open(&mut self, win_id: u64) {
        let kind = match self.windows.get(&win_id).and_then(|w| w.popup.current_kind()) {
            Some(k) => k,
            None => return,
        };
        match kind {
            "menu" => {
                let (anchor, z) = match self.windows.get(&win_id) {
                    Some(w) => (
                        w.chrome_bar.menu_rect,
                        w.tabs.iter().find(|t| t.id == w.active_tab_id).map(|t| (t.zoom_factor * 100.0).round() as i32).unwrap_or(100),
                    ),
                    None => return,
                };
                let (sx, sy) = Self::client_dip_to_screen_px(self.windows[&win_id].hwnd, anchor.right(), anchor.bottom() + 4.0);
                let show_bm = self.effective_bookmarks_bar_visible();
                self.windows.get_mut(&win_id).unwrap().popup.show(sx, sy, anchor.w, true, PopupContent::MainMenu { zoom_pct: z, show_bookmarks_bar: show_bm }, None);
            }
            "zoom" => {
                let (anchor, z) = match self.windows.get(&win_id) {
                    Some(w) => (
                        w.chrome_bar.zoom_rect,
                        w.tabs.iter().find(|t| t.id == w.active_tab_id).map(|t| (t.zoom_factor * 100.0).round() as i32).unwrap_or(100),
                    ),
                    None => return,
                };
                let (sx, sy) = Self::client_dip_to_screen_px(self.windows[&win_id].hwnd, anchor.right(), anchor.bottom() + 4.0);
                self.windows.get_mut(&win_id).unwrap().popup.show(sx, sy, anchor.w, true, PopupContent::Zoom { zoom_pct: z }, None);
            }
            "site_info" => self.reopen_site_info(win_id),
            "downloads" => {
                let anchor = self.windows[&win_id].chrome_bar.downloads_rect;
                let (sx, sy) = Self::client_dip_to_screen_px(self.windows[&win_id].hwnd, anchor.right(), anchor.bottom() + 4.0);
                let dls = self.profile_data.downloads.clone();
                self.windows.get_mut(&win_id).unwrap().popup.show(sx, sy, anchor.w, true, PopupContent::Downloads { downloads: dls }, None);
            }
            "extensions" => {
                let anchor = self.windows[&win_id].chrome_bar.extensions_rect;
                let (sx, sy) = Self::client_dip_to_screen_px(self.windows[&win_id].hwnd, anchor.right(), anchor.bottom() + 4.0);
                let exts = self.profile_data.extensions.clone();
                self.windows.get_mut(&win_id).unwrap().popup.show(sx, sy, anchor.w, true, PopupContent::Extensions { extensions: exts }, None);
            }
            _ => {}
        }
    }

    fn reopen_site_info(&mut self, win_id: u64) {
        let Some(win) = self.windows.get(&win_id) else { return };
        let act = win.tabs.iter().find(|t| t.id == win.active_tab_id);
        let url = act.map(|t| t.url.clone()).unwrap_or_default();
        let host = url::Url::parse(&url)
            .ok()
            .and_then(|u| u.host_str().map(|s| s.to_string()))
            .unwrap_or_else(|| "Chrime".into());
        let anchor = win.chrome_bar.site_info_rect;
        let (sx, sy) = Self::client_dip_to_screen_px(win.hwnd, anchor.x, anchor.bottom() + 4.0);
        let content = PopupContent::SiteInfo {
            host,
            url: display_url(&url),
            is_secure: act.map(|t| t.is_secure).unwrap_or(true),
            blocked_count: act.map(|t| t.blocked_count).unwrap_or(0),
            adblock_enabled: self.profile_data.settings.adblock_enabled,
            do_not_track: self.profile_data.settings.do_not_track,
        };
        self.windows.get_mut(&win_id).unwrap().popup.show(sx, sy, anchor.w, false, content, None);
    }

    fn handle_popup_action(&mut self, win_id: u64, action: PopupAction) {
        match action {
            PopupAction::Close => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    if let Some(k) = win.popup.hide() {
                        win.last_popup_closed = Some((k.into(), Instant::now()));
                    }
                    // If a pending permission prompt was dismissed, deny cleanly so deferral completes
                    if let Some(pp) = win.pending_permission.take() {
                        complete_permission(pp.args, pp.deferral, false);
                    }
                }
                self.invalidate_win(win_id);
            }
            PopupAction::Navigate(url) => self.navigate_active(win_id, &url, false),
            PopupAction::DeleteHistoryItem(id) => {
                self.profile_data.history.retain(|h| h.id != id);
                self.save();
                self.refresh_all_internal_tabs("history");
                self.update_omnibox_dropdown(win_id, false);
            }
            PopupAction::NewTab(url) => {
                let u = url.unwrap_or_else(|| {
                    if self.windows.get(&win_id).map(|w| w.is_incognito).unwrap_or(false) {
                        internal_url("incognito")
                    } else {
                        internal_url("newtab")
                    }
                });
                self.create_tab(win_id, u, true, None);
            }
            PopupAction::NewWindow(incog) => { self.create_window(incog, vec![]); }
            PopupAction::ToggleSidePanel => self.toggle_side_panel(win_id, "toggle"),
            PopupAction::ToggleBookmarksBar => self.handle_shortcut(win_id, "toggle_bookmarks_bar"),
            PopupAction::ZoomIn => self.adjust_zoom(win_id, 0.1),
            PopupAction::ZoomOut => self.adjust_zoom(win_id, -0.1),
            PopupAction::ZoomReset => self.set_zoom(win_id, 1.0),
            PopupAction::ToggleFullscreen => self.toggle_fullscreen(win_id),
            PopupAction::Print => self.handle_shortcut(win_id, "print"),
            PopupAction::OpenFind => self.open_find_bar(win_id),
            PopupAction::ViewSource => self.handle_shortcut(win_id, "view_source"),
            PopupAction::OpenDevTools => self.handle_shortcut(win_id, "devtools"),
            PopupAction::ExitWindow => {
                if let Some(win) = self.windows.get(&win_id) {
                    unsafe { let _ = PostMessageW(Some(win.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)); }
                }
            }
            PopupAction::TabDuplicate(id) => {
                if let Some(u) = self.windows.get(&win_id).and_then(|w| w.tabs.iter().find(|t| t.id == id).map(|t| t.url.clone())) {
                    self.create_tab(win_id, u, true, None);
                }
            }
            PopupAction::TabPin(id) => {
                if let Some(w) = self.windows.get_mut(&win_id) {
                    if let Some(t) = w.tabs.iter_mut().find(|t| t.id == id) {
                        t.is_pinned = !t.is_pinned;
                    }
                    w.tabs.sort_by_key(|t| !t.is_pinned);
                }
                self.invalidate_win(win_id);
            }
            PopupAction::TabMute(id) => {
                if let Some(w) = self.windows.get_mut(&win_id) {
                    let mut muted = false;
                    if let Some(t) = w.tabs.iter_mut().find(|t| t.id == id) {
                        t.is_muted = !t.is_muted;
                        muted = t.is_muted;
                    }
                    if let Some(h) = w.tab_hosts.get(&id) { h.set_muted(muted); }
                }
                self.invalidate_win(win_id);
            }
            PopupAction::TabNewGroup(tab_id) => {
                let gid = uuid::Uuid::new_v4().to_string();
                if let Some(w) = self.windows.get_mut(&win_id) {
                    w.groups.push(TabGroup { id: gid.clone(), title: "Group".into(), color: "orange".into(), collapsed: false });
                    if let Some(t) = w.tabs.iter_mut().find(|t| t.id == tab_id) {
                        t.group_id = Some(gid);
                    }
                }
                self.invalidate_win(win_id);
            }
            PopupAction::TabAddToGroup(tab_id, gid) => {
                if let Some(w) = self.windows.get_mut(&win_id) {
                    if let Some(t) = w.tabs.iter_mut().find(|t| t.id == tab_id) {
                        t.group_id = gid;
                    }
                }
                self.invalidate_win(win_id);
            }
            PopupAction::TabReopenClosed => self.handle_shortcut(win_id, "reopen_tab"),
            PopupAction::TabClose(id) => self.close_tab(win_id, &id),
            PopupAction::TabCloseOthers(id) => {
                let ids: Vec<String> = self.windows.get(&win_id).map(|w| w.tabs.iter().filter(|t| t.id != id).map(|t| t.id.clone()).collect()).unwrap_or_default();
                for oid in ids { self.close_tab(win_id, &oid); }
            }
            PopupAction::TabCloseRight(id) => {
                let ids: Vec<String> = self.windows.get(&win_id).map(|w| {
                    w.tabs.iter().position(|t| t.id == id).map(|i| w.tabs[i + 1..].iter().map(|t| t.id.clone()).collect()).unwrap_or_default()
                }).unwrap_or_default();
                for rid in ids { self.close_tab(win_id, &rid); }
            }
            PopupAction::TabActivate(id) => self.activate_tab(win_id, &id),
            PopupAction::GroupSave { id, title, color } => {
                if let Some(w) = self.windows.get_mut(&win_id) {
                    if let Some(g) = w.groups.iter_mut().find(|g| g.id == id) {
                        g.title = title;
                        g.color = color;
                    }
                }
                self.invalidate_win(win_id);
            }
            PopupAction::GroupToggle(id) => {
                if let Some(w) = self.windows.get_mut(&win_id) {
                    if let Some(g) = w.groups.iter_mut().find(|g| g.id == id) {
                        g.collapsed = !g.collapsed;
                    }
                }
                self.invalidate_win(win_id);
            }
            PopupAction::GroupClose(gid) => {
                let ids: Vec<String> = self.windows.get(&win_id).map(|w| w.tabs.iter().filter(|t| t.group_id.as_deref() == Some(gid.as_str())).map(|t| t.id.clone()).collect()).unwrap_or_default();
                for tid in ids { self.close_tab(win_id, &tid); }
                if let Some(w) = self.windows.get_mut(&win_id) {
                    w.groups.retain(|g| g.id != gid);
                }
                self.invalidate_win(win_id);
            }
            PopupAction::BookmarkSave { id, title, url, folder } => {
                if folder == "Bookmarks Bar" {
                    self.profile_data.settings.show_bookmarks_bar = true;
                }
                if let Some(b) = self.profile_data.bookmarks.iter_mut().find(|b| b.id == id) {
                    if !title.is_empty() { b.title = title; }
                    b.url = url;
                    b.folder = folder;
                }
                self.save();
                for wid in self.windows.keys().copied().collect::<Vec<_>>() { self.layout_window(wid); }
                self.refresh_all_internal_tabs("bookmarks");
            }
            PopupAction::BookmarkDelete(id) => {
                self.profile_data.bookmarks.retain(|b| b.id != id);
                self.save();
                for wid in self.windows.keys().copied().collect::<Vec<_>>() { self.layout_window(wid); }
                self.refresh_all_internal_tabs("bookmarks");
            }
            PopupAction::FindQuery { text, forward } => {
                if let Some(win) = self.windows.get(&win_id) {
                    if let Some(h) = win.tab_hosts.get(&win.active_tab_id) {
                        let t = serde_json::to_string(&text).unwrap_or_else(|_| "\"\"".into());
                        h.eval_script(&format!("window.__chrimeFind && window.__chrimeFind({}, {});", t, forward));
                    }
                }
            }
            PopupAction::FindClear => {
                if let Some(win) = self.windows.get(&win_id) {
                    if let Some(h) = win.tab_hosts.get(&win.active_tab_id) {
                        h.eval_script("window.__chrimeFind && window.__chrimeFind('', true);");
                    }
                }
            }
            PopupAction::ToggleAdblock => {
                self.profile_data.settings.adblock_enabled = !self.profile_data.settings.adblock_enabled;
                if let Some(e) = self.profile_data.extensions.iter_mut().find(|e| e.id == "ext-adblock") {
                    e.enabled = self.profile_data.settings.adblock_enabled;
                }
                self.sync_flags();
                self.save();
                self.refresh_popup_if_open(win_id);
                self.refresh_all_internal_tabs("settings");
                self.refresh_all_internal_tabs("newtab");
                self.refresh_all_internal_tabs("extensions");
            }
            PopupAction::ToggleDnt => {
                self.profile_data.settings.do_not_track = !self.profile_data.settings.do_not_track;
                self.sync_flags();
                self.save();
                self.refresh_popup_if_open(win_id);
                self.refresh_all_internal_tabs("settings");
            }
            PopupAction::CopyUrl(url) => {
                if let Some(w) = self.windows.get(&win_id) {
                    clipboard_set_text(w.hwnd, &url);
                }
            }
            PopupAction::AddReadingList => {
                if let Some(t) = self.windows.get(&win_id).and_then(|w| w.tabs.iter().find(|x| x.id == w.active_tab_id).cloned()) {
                    if !self.profile_data.reading_list.iter().any(|r| r.url == t.url) {
                        self.profile_data.reading_list.insert(0, ReadingListItem {
                            id: uuid::Uuid::new_v4().to_string(),
                            title: t.title,
                            url: t.url,
                            added_at: chrono::Utc::now().timestamp(),
                            read: false,
                        });
                        self.save();
                        self.refresh_all_internal_tabs("reading");
                    }
                }
            }
            PopupAction::DownloadOpen(id) => {
                if let Some(d) = self.profile_data.downloads.iter().find(|d| d.id == id) {
                    let _ = std::process::Command::new("cmd").args(["/C", "start", "", &d.file_path]).spawn();
                }
            }
            PopupAction::DownloadShowFolder(id) => {
                if let Some(d) = self.profile_data.downloads.iter().find(|d| d.id == id) {
                    let _ = std::process::Command::new("explorer").arg(format!("/select,{}", d.file_path)).spawn();
                }
            }
            PopupAction::ExtensionOpenPopup(id) => self.open_extension_action(win_id, &id, None),
            PopupAction::ExtensionReload(id) => self.reload_extension(win_id, &id),
            PopupAction::ExtensionRemove(id) => self.remove_extension(win_id, &id),
            PopupAction::ExtensionPin(id) => {
                if let Some(e) = self.profile_data.extensions.iter_mut().find(|e| e.id == id) {
                    e.pinned = !e.pinned;
                }
                self.save();
                self.refresh_all_internal_tabs("extensions");
                self.refresh_popup_if_open(win_id);
                for wid in self.windows.keys().copied().collect::<Vec<_>>() { self.invalidate_win(wid); }
            }
            PopupAction::GoogleSignIn => {
                self.create_tab(win_id, "https://accounts.google.com/ServiceLogin?continue=https://myaccount.google.com/".into(), true, None);
            }
            PopupAction::GoogleSignOut => {
                self.meta.google_account = None;
                storage::save_meta(&self.meta);
                if let Some(w) = self.windows.get(&win_id) {
                    if let Some(h) = w.tab_hosts.get(&w.active_tab_id) { h.clear_browsing_data(); }
                }
                for wid in self.windows.keys().copied().collect::<Vec<_>>() { self.invalidate_win(wid); }
                self.create_tab(win_id, "https://accounts.google.com/Logout".into(), true, None);
            }
            PopupAction::PermissionReply { origin, kind, allow } => {
                if let Some(w) = self.windows.get_mut(&win_id) {
                    if let Some(pp) = w.pending_permission.take() {
                        complete_permission(pp.args, pp.deferral, allow);
                    }
                }
                self.profile_data.site_permissions.insert(format!("{}|{}", origin, kind), allow);
                self.save();
                self.refresh_all_internal_tabs("settings");
            }
        }
    }

    fn toggle_extension(&mut self, win_id: u64, id: &str) {
        let mut chrome_toggle = None;
        if let Some(e) = self.profile_data.extensions.iter_mut().find(|e| e.id == id) {
            e.enabled = !e.enabled;
            if !e.enabled {
                e.badge_text.clear();
                e.badge_bg = None;
            }
            if e.id == "ext-adblock" {
                self.profile_data.settings.adblock_enabled = e.enabled;
            }
            if e.kind == "chrome" {
                chrome_toggle = Some((e.id.clone(), e.enabled));
            }
        }
        if let Some((cid, en)) = chrome_toggle {
            if !en {
                for w in self.windows.values() {
                    if w.ext_popup.current_ext_id().as_deref() == Some(cid.as_str()) {
                        w.ext_popup.close();
                    }
                }
                self.teardown_ext_bridge(&cid);
            }
            if let Some(core) = self.windows.get(&win_id).and_then(|w| w.tab_hosts.get(&w.active_tab_id)).and_then(|h| h.core.as_ref()) {
                set_browser_extension_enabled(core, cid, en);
            }
            if en {
                self.ensure_ext_bridges();
            }
        }
        self.sync_flags();
        self.save();
        self.refresh_all_internal_tabs("extensions");
        self.refresh_popup_if_open(win_id);
        for wid in self.windows.keys().copied().collect::<Vec<_>>() { self.invalidate_win(wid); }
    }

    fn handle_engine_event(&mut self, win_id: u64, evt: EngineEvent) {
        match evt {
            EngineEvent::TabReady { tab_id, controller, core, pending_new_window } => {
                let (tab_r, sp_r) = self.content_bounds_px(win_id);
                if tab_id == SIDE_PANEL_TAB_ID {
                    if let Some(win) = self.windows.get_mut(&win_id) {
                        if let Some(sp) = &mut win.side_panel {
                            sp.controller = Some(controller);
                            sp.core = Some(core);
                            if let Some(sr) = sp_r {
                                sp.set_bounds(sr);
                                sp.set_visible(true);
                            }
                            if let Some(u) = sp.pending_url.take() {
                                sp.navigate(&u);
                            }
                        }
                    }
                    return;
                }
                if let Some(win) = self.windows.get_mut(&win_id) {
                    let is_active = win.active_tab_id == tab_id;
                    if let Some(host) = win.tab_hosts.get_mut(&tab_id) {
                        host.controller = Some(controller);
                        host.core = Some(core.clone());
                        host.set_bounds(tab_r);
                        host.set_visible(is_active);
                        let z = host.pending_zoom;
                        if (z - 1.0).abs() > 0.01 {
                            host.set_zoom(z);
                        }
                        if let Some((args, def)) = pending_new_window {
                            unsafe {
                                let _ = args.SetNewWindow(&core);
                                let _ = args.SetHandled(true);
                                let _ = def.Complete();
                            }
                        } else if let Some(u) = host.pending_url.take() {
                            host.navigate(&u);
                        }
                    }
                }
            }
            EngineEvent::TitleChanged { tab_id, title } => {
                let mut hist_rec = None;
                if let Some(win) = self.windows.get_mut(&win_id) {
                    if let Some(t) = win.tabs.iter_mut().find(|t| t.id == tab_id) {
                        if !t.is_internal {
                            t.title = if title.is_empty() { display_url(&t.url) } else { title.clone() };
                            hist_rec = Some((t.url.clone(), t.title.clone(), t.favicon_uri.clone()));
                        }
                        if win.active_tab_id == tab_id {
                            let wt = if win.is_incognito { format!("{} — Chrime (Incognito)", t.title) } else { format!("{} — Chrime", t.title) };
                            let w = to_wide(&wt);
                            unsafe { let _ = windows::Win32::UI::WindowsAndMessaging::SetWindowTextW(win.hwnd, PCWSTR(w.as_ptr())); }
                        }
                    }
                }
                if let Some((u, ti, fav)) = hist_rec {
                    self.record_history(win_id, &u, &ti, &fav);
                }
                self.invalidate_win(win_id);
            }
            EngineEvent::SourceChanged { tab_id, url } => {
                let mut hist_rec = None;
                if let Some(win) = self.windows.get_mut(&win_id) {
                    let is_act = win.active_tab_id == tab_id;
                    let is_int_now = is_internal_url(&url);
                    let pal = palette_for(&self.profile_data.settings.theme, win.is_incognito);
                    if let Some(t) = win.tabs.iter_mut().find(|t| t.id == tab_id) {
                        let changed = t.url != url;
                        let int_changed = t.is_internal != is_int_now;
                        t.url = url.clone();
                        t.is_internal = is_int_now;
                        t.is_secure = url.starts_with("https://") || t.is_internal;
                        if t.is_internal {
                            t.title = internal_tab_title(&url);
                        } else if changed {
                            hist_rec = Some((t.url.clone(), t.title.clone(), t.favicon_uri.clone()));
                        }
                        if int_changed {
                            if let Some(h) = win.tab_hosts.get(&tab_id) {
                                if is_int_now {
                                    let (r, g, b) = pal.webview_bg_rgb();
                                    h.set_default_bg(r, g, b);
                                } else {
                                    h.set_default_bg(255, 255, 255);
                                }
                            }
                        }
                    }
                    if is_act {
                        let act = win.tabs.iter().find(|t| t.id == tab_id).cloned();
                        win.chrome_bar.sync_omnibox_url(act.as_ref(), false);
                    }
                }
                if let Some((u, ti, fav)) = hist_rec {
                    self.record_history(win_id, &u, &ti, &fav);
                    self.save_session(win_id);
                }
                self.invalidate_win(win_id);
            }
            EngineEvent::LoadingChanged { tab_id, loading } => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    if let Some(t) = win.tabs.iter_mut().find(|t| t.id == tab_id) {
                        t.is_loading = loading;
                    }
                }
                self.invalidate_win(win_id);
            }
            EngineEvent::HistoryChanged { tab_id, can_back, can_forward } => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    if let Some(t) = win.tabs.iter_mut().find(|t| t.id == tab_id) {
                        t.can_go_back = can_back;
                        t.can_go_forward = can_forward;
                    }
                }
                self.invalidate_win(win_id);
            }
            EngineEvent::FaviconUpdated { tab_id, uri, png_bytes } => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    if let Some(t) = win.tabs.iter_mut().find(|t| t.id == tab_id) {
                        t.favicon_uri = uri;
                        t.favicon_png = png_bytes;
                    }
                }
                self.invalidate_win(win_id);
            }
            EngineEvent::AudibleChanged { tab_id, audible } => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    if let Some(t) = win.tabs.iter_mut().find(|t| t.id == tab_id) {
                        t.is_audible = audible;
                    }
                }
                self.invalidate_win(win_id);
            }
            EngineEvent::StatusBarChanged { tab_id, text } => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    if win.active_tab_id == tab_id {
                        if let Some(t) = win.tabs.iter_mut().find(|t| t.id == tab_id) {
                            t.status_text = text.clone();
                        }
                        win.status_bubble.update_text(&text);
                    }
                }
            }
            EngineEvent::FullScreenChanged { tab_id, fullscreen } => {
                let should_toggle = self.windows.get(&win_id).map(|w| w.active_tab_id == tab_id && w.is_fullscreen != fullscreen).unwrap_or(false);
                if should_toggle {
                    self.toggle_fullscreen(win_id);
                }
            }
            EngineEvent::WebViewGotFocus => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    if win.chrome_bar.omnibox.focused {
                        win.chrome_bar.omnibox.focused = false;
                        win.chrome_bar.omnibox.inline_suffix.clear();
                    }
                    if win.popup.current_kind().is_some() {
                        win.popup.hide();
                    }
                    win.ext_popup.close();
                    win.tooltip_bubble.hide();
                    win.hover_tooltip_target = None;
                    win.tooltip_shown_for = None;
                }
                self.invalidate_win(win_id);
            }
            EngineEvent::WindowCloseRequested { tab_id } => {
                if tab_id != SIDE_PANEL_TAB_ID {
                    self.close_tab(win_id, &tab_id);
                }
            }
            EngineEvent::AdBlocked { tab_id } => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    if let Some(t) = win.tabs.iter_mut().find(|t| t.id == tab_id) {
                        t.blocked_count += 1;
                    }
                }
                self.invalidate_win(win_id);
            }
            EngineEvent::Shortcut { action } => self.handle_shortcut(win_id, &action),
            EngineEvent::NewTabRequested { url, args, deferral } => {
                self.create_tab(win_id, url, true, Some((args, deferral)));
            }
            EngineEvent::PermissionRequested { origin, kind_label, kind_key, args, deferral } => {
                let key = format!("{}|{}", origin, kind_key);
                if let Some(&saved) = self.profile_data.site_permissions.get(&key) {
                    complete_permission(args, deferral, saved);
                    return;
                }
                if let Some(win) = self.windows.get_mut(&win_id) {
                    if let Some(prev) = win.pending_permission.take() {
                        complete_permission(prev.args, prev.deferral, false);
                    }
                    win.pending_permission = Some(PendingPermission {
                        args,
                        deferral,
                    });
                    let anchor = win.chrome_bar.site_info_rect;
                    let (sx, sy) = Self::client_dip_to_screen_px(win.hwnd, anchor.x, anchor.bottom() + 6.0);
                    win.popup.show(
                        sx,
                        sy,
                        320.0,
                        false,
                        PopupContent::PermissionPrompt { origin, kind_label, kind_key },
                        None,
                    );
                }
            }
            EngineEvent::DownloadUpdated { id, filename, url, file_path, total_bytes, received_bytes, state, mime_type } => {
                if let Some(d) = self.profile_data.downloads.iter_mut().find(|d| d.id == id) {
                    d.total_bytes = total_bytes;
                    d.received_bytes = received_bytes;
                    d.state = state;
                } else {
                    self.profile_data.downloads.insert(0, DownloadEntry {
                        id, filename, url, file_path, total_bytes, received_bytes, state,
                        started_at: chrono::Utc::now().timestamp(), mime_type,
                    });
                }
                self.save();
                self.refresh_all_internal_tabs("downloads");
                for wid in self.windows.keys().copied().collect::<Vec<_>>() {
                    self.invalidate_win(wid);
                    if self.windows.get(&wid).and_then(|w| w.popup.current_kind()) == Some("downloads") {
                        self.refresh_popup_if_open(wid);
                    }
                }
            }
            EngineEvent::WebMessage { tab_id, body } => self.handle_web_message(win_id, &tab_id, &body),
            EngineEvent::ChromeExtensionLoaded {
                id,
                name,
                version,
                description,
                icon_data,
                action_icon_png,
                default_popup,
                default_title,
                options_page,
                source_path,
                enabled,
                is_reload,
            } => {
                if let Some(e) = self.profile_data.extensions.iter_mut().find(|e| e.id == id) {
                    e.name = name.clone();
                    e.version = version;
                    e.description = description;
                    e.icon = if icon_data.is_empty() { "puzzle".into() } else { icon_data };
                    e.action_icon_png = action_icon_png;
                    e.default_popup = default_popup;
                    e.default_title = if default_title.is_empty() { name.clone() } else { default_title };
                    e.options_page = options_page;
                    e.source_path = source_path;
                    e.enabled = enabled;
                    e.kind = "chrome".into();
                    if is_reload {
                        e.badge_text.clear();
                        e.badge_bg = None;
                    }
                } else {
                    self.profile_data.extensions.push(ExtensionItem {
                        id: id.clone(),
                        name: name.clone(),
                        version,
                        description,
                        enabled,
                        icon: if icon_data.is_empty() { "puzzle".into() } else { icon_data },
                        builtin: false,
                        js_code: String::new(),
                        css_code: String::new(),
                        matches: "*".into(),
                        pinned: self.profile_data.settings.pin_new_extensions,
                        kind: "chrome".into(),
                        source_path,
                        default_popup,
                        default_title: if default_title.is_empty() { name.clone() } else { default_title },
                        options_page,
                        action_icon_png,
                        badge_text: String::new(),
                        badge_bg: None,
                    });
                }
                self.save();
                self.teardown_ext_bridge(&id);
                if enabled {
                    self.ensure_ext_bridges();
                }
                self.refresh_all_internal_tabs("extensions");
                self.notify_extensions_page(
                    &format!("Extension '{}' {}", name, if is_reload { "reloaded" } else { "loaded" }),
                    false,
                );
                for w in self.windows.values_mut() {
                    w.chrome_bar.clear_bitmap_cache();
                }
                for wid in self.windows.keys().copied().collect::<Vec<_>>() {
                    self.invalidate_win(wid);
                }
            }
            EngineEvent::ChromeExtensionsSynced { items } => {
                let mut changed = false;
                for (id, name, enabled) in items {
                    if let Some(e) = self.profile_data.extensions.iter_mut().find(|e| e.id == id) {
                        if e.enabled != enabled {
                            e.enabled = enabled;
                            changed = true;
                        }
                    } else {
                        self.profile_data.extensions.push(ExtensionItem {
                            id,
                            name: name.clone(),
                            version: "1.0.0".into(),
                            description: "Installed Chrome extension".into(),
                            enabled,
                            icon: "puzzle".into(),
                            builtin: false,
                            js_code: String::new(),
                            css_code: String::new(),
                            matches: "*".into(),
                            pinned: self.profile_data.settings.pin_new_extensions,
                            kind: "chrome".into(),
                            source_path: String::new(),
                            default_popup: String::new(),
                            default_title: name,
                            options_page: String::new(),
                            action_icon_png: None,
                            badge_text: String::new(),
                            badge_bg: None,
                        });
                        changed = true;
                    }
                }
                self.ensure_ext_bridges();
                if changed {
                    self.save();
                    self.refresh_all_internal_tabs("extensions");
                    for wid in self.windows.keys().copied().collect::<Vec<_>>() { self.invalidate_win(wid); }
                }
            }
            EngineEvent::ExtensionBadgeUpdated { ext_id, text, color, title } => {
                let mut changed = false;
                if let Some(e) = self.profile_data.extensions.iter_mut().find(|e| e.id == ext_id) {
                    if e.badge_text != text || e.badge_bg != color {
                        e.badge_text = text;
                        e.badge_bg = color;
                        changed = true;
                    }
                    if let Some(t) = title {
                        if !t.is_empty() && e.default_title != t {
                            e.default_title = t;
                            changed = true;
                        }
                    }
                }
                if changed {
                    for wid in self.windows.keys().copied().collect::<Vec<_>>() {
                        self.invalidate_win(wid);
                        if self.windows.get(&wid).and_then(|w| w.popup.current_kind()) == Some("extensions") {
                            self.refresh_popup_if_open(wid);
                        }
                    }
                }
            }
            EngineEvent::ExtBridgeReady { ext_id, mut bridge } => {
                self.ext_bridges_pending.remove(&ext_id);
                let still_active = self
                    .profile_data
                    .extensions
                    .iter()
                    .any(|e| e.id == ext_id && e.kind == "chrome" && e.enabled);
                if still_active && self.windows.contains_key(&win_id) {
                    if let Some((_, mut old)) = self.ext_bridges.insert(ext_id, (win_id, bridge)) {
                        old.close();
                    }
                } else {
                    bridge.close();
                }
            }
            EngineEvent::ExtPopupClosed { ext_id } => {
                if let Some(win) = self.windows.get_mut(&win_id) {
                    win.last_ext_popup_closed = Some((ext_id.clone(), Instant::now()));
                }
                if let Some((_, br)) = self.ext_bridges.get(&ext_id) {
                    br.poll_now();
                }
                self.invalidate_win(win_id);
            }
            EngineEvent::ExtPopupOpenTab { url } => {
                self.create_tab(win_id, url, true, None);
            }
            EngineEvent::ExtensionNotice { message, is_error } => {
                self.notify_extensions_page(&message, is_error);
            }
        }
    }

    fn notify_extensions_page(&self, msg: &str, is_error: bool) {
        let js = format!(
            "window.__onExtNotice && window.__onExtNotice({});",
            serde_json::to_string(&json!({ "message": msg, "is_error": is_error })).unwrap_or_default()
        );
        for w in self.windows.values() {
            for t in &w.tabs {
                if extract_internal_route(&t.url).as_deref() == Some("extensions") {
                    if let Some(h) = w.tab_hosts.get(&t.id) { h.eval_script(&js); }
                }
            }
        }
    }

    fn handle_web_message(&mut self, win_id: u64, tab_id: &str, body: &str) {
        let Ok(v) = serde_json::from_str::<Value>(body) else { return };

        if let Some(fr) = v.get("__chrime_find_result").and_then(|x| x.as_str()) {
            if let Some(win) = self.windows.get(&win_id) {
                win.popup.update_find_match_info(fr.to_string());
            }
            return;
        }
        if let Some(ga) = v.get("__chrime_google_account") {
            let name = ga.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string();
            let email = ga.get("email").and_then(|x| x.as_str()).unwrap_or("").to_string();
            let avatar_url = ga.get("avatar_url").and_then(|x| x.as_str()).unwrap_or("").to_string();
            if !email.is_empty() || !name.is_empty() {
                let changed = match &self.meta.google_account {
                    Some(cur) => cur.email != email || cur.name != name || cur.avatar_url != avatar_url,
                    None => true,
                };
                if changed {
                    self.meta.google_account = Some(GoogleAccount {
                        name, email, avatar_url, signed_in_at: chrono::Utc::now().timestamp(),
                    });
                    storage::save_meta(&self.meta);
                    for wid in self.windows.keys().copied().collect::<Vec<_>>() { self.invalidate_win(wid); }
                }
            }
            return;
        }

        let Some(cmd) = v.get("cmd").and_then(|x| x.as_str()) else { return };
        let str_arg = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();

        match cmd {
            "request_page_data" => {
                let page = str_arg("page");
                if page == "sidepanel" {
                    self.push_side_panel_data(win_id);
                } else {
                    self.push_page_data(win_id, tab_id, &page);
                }
            }
            "navigate" => self.navigate_active(win_id, &str_arg("url"), false),
            "tab_new" => {
                let u = v.get("url").and_then(|x| x.as_str()).map(|s| s.to_string()).unwrap_or_else(|| internal_url("newtab"));
                self.create_tab(win_id, u, true, None);
            }
            "tab_activate" => self.activate_tab(win_id, &str_arg("id")),
            "tab_close" => self.close_tab(win_id, &str_arg("id")),
            "side_panel_toggle" => self.toggle_side_panel(win_id, &str_arg("mode")),
            "shortcut_add" => {
                self.profile_data.shortcuts.push(NewTabShortcut {
                    id: uuid::Uuid::new_v4().to_string(),
                    title: str_arg("title"),
                    url: str_arg("url"),
                    color: str_arg("color"),
                });
                self.save();
                self.refresh_all_internal_tabs("newtab");
            }
            "shortcut_delete" => {
                let id = str_arg("id");
                self.profile_data.shortcuts.retain(|s| s.id != id);
                self.save();
                self.refresh_all_internal_tabs("newtab");
            }
            "bookmark_add" => {
                let folder = {
                    let f = str_arg("folder");
                    if f.is_empty() { "Bookmarks Bar".into() } else { f }
                };
                if folder == "Bookmarks Bar" { self.profile_data.settings.show_bookmarks_bar = true; }
                self.profile_data.bookmarks.push(Bookmark {
                    id: uuid::Uuid::new_v4().to_string(),
                    title: str_arg("title"),
                    url: str_arg("url"),
                    folder,
                    favicon: String::new(),
                    created_at: chrono::Utc::now().timestamp(),
                });
                self.save();
                for wid in self.windows.keys().copied().collect::<Vec<_>>() { self.layout_window(wid); }
                self.refresh_all_internal_tabs("bookmarks");
            }
            "bookmark_update" => {
                let id = str_arg("id");
                let folder = str_arg("folder");
                if folder == "Bookmarks Bar" { self.profile_data.settings.show_bookmarks_bar = true; }
                if let Some(b) = self.profile_data.bookmarks.iter_mut().find(|b| b.id == id) {
                    b.title = str_arg("title");
                    b.url = str_arg("url");
                    b.folder = folder;
                }
                self.save();
                for wid in self.windows.keys().copied().collect::<Vec<_>>() { self.layout_window(wid); }
                self.refresh_all_internal_tabs("bookmarks");
            }
            "bookmark_delete" => {
                let id = str_arg("id");
                self.profile_data.bookmarks.retain(|b| b.id != id);
                self.save();
                for wid in self.windows.keys().copied().collect::<Vec<_>>() { self.layout_window(wid); }
                self.refresh_all_internal_tabs("bookmarks");
            }
            "bookmarks_open_all" => {
                let folder = str_arg("folder");
                let urls: Vec<String> = self.profile_data.bookmarks.iter().filter(|b| b.folder == folder).map(|b| b.url.clone()).collect();
                for (i, u) in urls.into_iter().enumerate() { self.create_tab(win_id, u, i == 0, None); }
            }
            "bookmark_import" => { DEFERRED_DIALOG.with(|d| *d.borrow_mut() = Some(DeferredDialog::BookmarkImport(win_id))); }
            "bookmark_export" => { DEFERRED_DIALOG.with(|d| *d.borrow_mut() = Some(DeferredDialog::BookmarkExport)); }
            "history_delete" => {
                let id = str_arg("id");
                self.profile_data.history.retain(|h| h.id != id);
                self.save();
                self.refresh_all_internal_tabs("history");
            }
            "history_clear" => {
                let range = str_arg("range");
                let now = chrono::Utc::now().timestamp();
                let cutoff = match range.as_str() {
                    "hour" => now - 3600,
                    "day" => now - 86400,
                    "week" => now - 7 * 86400,
                    "month" => now - 28 * 86400,
                    _ => 0,
                };
                if v.get("clear_history").and_then(|x| x.as_bool()).unwrap_or(false) {
                    if cutoff == 0 { self.profile_data.history.clear(); } else { self.profile_data.history.retain(|h| h.visited_at < cutoff); }
                }
                if v.get("clear_downloads").and_then(|x| x.as_bool()).unwrap_or(false) {
                    if cutoff == 0 { self.profile_data.downloads.clear(); } else { self.profile_data.downloads.retain(|d| d.started_at < cutoff); }
                }
                if v.get("clear_cookies").and_then(|x| x.as_bool()).unwrap_or(false) {
                    if let Some(h) = self.windows.get(&win_id).and_then(|w| w.tab_hosts.get(&w.active_tab_id)) {
                        h.clear_browsing_data();
                    }
                }
                self.save();
                self.refresh_all_internal_tabs("history");
                self.refresh_all_internal_tabs("downloads");
                self.refresh_all_internal_tabs("newtab");
            }
            "download_open" => self.handle_popup_action(win_id, PopupAction::DownloadOpen(str_arg("id"))),
            "download_show_folder" => self.handle_popup_action(win_id, PopupAction::DownloadShowFolder(str_arg("id"))),
            "download_pause" => pause_live_download(&str_arg("id")),
            "download_resume" => resume_live_download(&str_arg("id")),
            "download_cancel" => cancel_live_download(&str_arg("id")),
            "download_remove" => {
                let id = str_arg("id");
                self.profile_data.downloads.retain(|d| d.id != id);
                self.save();
                self.refresh_all_internal_tabs("downloads");
            }
            "download_clear_all" => {
                self.profile_data.downloads.retain(|d| d.state == "in_progress");
                self.save();
                self.refresh_all_internal_tabs("downloads");
            }
            "download_choose_dir" => { DEFERRED_DIALOG.with(|d| *d.borrow_mut() = Some(DeferredDialog::DownloadChooseDir(win_id))); }
            "download_open_dir" => {
                let _ = std::process::Command::new("explorer").arg(&self.profile_data.settings.download_dir).spawn();
            }
            "settings_update" => {
                if let Some(patch) = v.get("patch") {
                    if let Ok(mut cur) = serde_json::to_value(&self.profile_data.settings) {
                        if let (Some(dst), Some(src)) = (cur.as_object_mut(), patch.as_object()) {
                            for (k, val) in src { dst.insert(k.clone(), val.clone()); }
                        }
                        if let Ok(updated) = serde_json::from_value(cur) {
                            self.profile_data.settings = updated;
                            self.sync_flags();
                            self.save();
                            self.apply_theme_everywhere();
                            for wid in self.windows.keys().copied().collect::<Vec<_>>() { self.layout_window(wid); }
                            self.refresh_all_internal_tabs("settings");
                            self.refresh_all_internal_tabs("newtab");
                            self.refresh_all_internal_tabs("extensions");
                        }
                    }
                }
            }
            "settings_flag_toggle" => {
                let key = str_arg("key");
                let val = v.get("value").and_then(|x| x.as_bool()).unwrap_or(false);
                self.profile_data.settings.flags.insert(key, val);
                self.save();
                self.refresh_all_internal_tabs("flags");
            }
            "settings_reset" => {
                self.profile_data.settings = crate::state::BrowserSettings::default();
                self.sync_flags();
                self.save();
                self.apply_theme_everywhere();
                for wid in self.windows.keys().copied().collect::<Vec<_>>() { self.layout_window(wid); }
                self.refresh_all_internal_tabs("settings");
            }
            "permission_revoke" => {
                let key = str_arg("key");
                self.profile_data.site_permissions.remove(&key);
                self.save();
                self.refresh_all_internal_tabs("settings");
            }
            "extension_toggle" => self.toggle_extension(win_id, &str_arg("id")),
            "extension_pin" => self.handle_popup_action(win_id, PopupAction::ExtensionPin(str_arg("id"))),
            "extension_reload" => self.reload_extension(win_id, &str_arg("id")),
            "extension_load_unpacked" => { DEFERRED_DIALOG.with(|d| *d.borrow_mut() = Some(DeferredDialog::ExtensionLoadUnpacked(win_id))); }
            "extension_update_all" => {
                if let Some(w) = self.windows.get(&win_id) {
                    if let Some(core) = w.tab_hosts.get(&w.active_tab_id).and_then(|h| h.core.as_ref()) {
                        sync_browser_extensions(w.hwnd, core);
                    }
                }
                self.notify_extensions_page("Extensions list updated", false);
            }
            "extension_add" => {
                let name = str_arg("name");
                self.profile_data.extensions.push(ExtensionItem {
                    id: uuid::Uuid::new_v4().to_string(),
                    name: name.clone(),
                    version: "1.0.0".into(),
                    description: str_arg("description"),
                    enabled: true,
                    icon: "puzzle".into(),
                    builtin: false,
                    js_code: str_arg("js_code"),
                    css_code: str_arg("css_code"),
                    matches: { let m = str_arg("matches"); if m.is_empty() { "*".into() } else { m } },
                    pinned: self.profile_data.settings.pin_new_extensions,
                    kind: "userscript".into(),
                    source_path: String::new(),
                    default_popup: String::new(),
                    default_title: name,
                    options_page: String::new(),
                    action_icon_png: None,
                    badge_text: String::new(),
                    badge_bg: None,
                });
                self.sync_flags();
                self.save();
                self.refresh_all_internal_tabs("extensions");
                for wid in self.windows.keys().copied().collect::<Vec<_>>() { self.invalidate_win(wid); }
            }
            "extension_delete" => self.remove_extension(win_id, &str_arg("id")),
            "password_add" => {
                self.profile_data.passwords.push(SavedPassword {
                    id: uuid::Uuid::new_v4().to_string(),
                    site: str_arg("site"),
                    username: str_arg("username"),
                    password: str_arg("password"),
                    note: str_arg("note"),
                    updated_at: chrono::Utc::now().timestamp(),
                });
                self.save();
                self.refresh_all_internal_tabs("passwords");
            }
            "password_delete" => {
                let id = str_arg("id");
                self.profile_data.passwords.retain(|p| p.id != id);
                self.save();
                self.refresh_all_internal_tabs("passwords");
            }
            "reading_list_add_current" => self.handle_popup_action(win_id, PopupAction::AddReadingList),
            "reading_list_toggle_read" => {
                let id = str_arg("id");
                if let Some(r) = self.profile_data.reading_list.iter_mut().find(|r| r.id == id) { r.read = !r.read; }
                self.save();
                self.refresh_all_internal_tabs("reading");
            }
            "reading_list_delete" => {
                let id = str_arg("id");
                self.profile_data.reading_list.retain(|r| r.id != id);
                self.save();
                self.refresh_all_internal_tabs("reading");
            }
            _ => {}
        }
    }

    fn paint_window(&mut self, win_id: u64) {
        let show_bm = self.effective_bookmarks_bar_visible();
        let show_home = self.profile_data.settings.show_home_button;
        let theme = self.profile_data.settings.theme.clone();
        let bm_bar: Vec<Bookmark> = self.profile_data.bookmarks.iter().filter(|b| b.folder == "Bookmarks Bar").take(18).cloned().collect();
        let pinned_exts: Vec<ExtensionItem> = self.profile_data.extensions.iter().filter(|e| e.pinned).cloned().collect();
        let active_dl_prog = self.profile_data.downloads.iter().find(|d| d.state == "in_progress").map(|d| {
            if d.total_bytes > 0 { (d.received_bytes as f32 / d.total_bytes as f32).clamp(0.05, 0.99) } else { 0.35 }
        });
        let g_acc = self.meta.google_account.clone();
        let d2d = self.d2d.clone();

        let Some(win) = self.windows.get_mut(&win_id) else { return };
        let (pw, ph) = client_size_px(win.hwnd);
        let scale = window_dpi_scale(win.hwnd);
        if win.rt.is_none() {
            win.rt = d2d.create_hwnd_target(win.hwnd, pw as u32, ph as u32, scale).ok();
            win.chrome_bar.clear_bitmap_cache();
        }
        let Some(rt_hwnd) = win.rt.clone() else { return };
        unsafe {
            let _ = rt_hwnd.Resize(&windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U {
                width: pw as u32,
                height: ph as u32,
            });
            rt_hwnd.SetDpi(96.0 * scale, 96.0 * scale);
        }
        let rt: ID2D1RenderTarget = rt_hwnd.cast().unwrap();
        let lw = pw as f32 / scale;
        let lh = ph as f32 / scale;
        let pal = palette_for(&theme, win.is_incognito);
        let is_max = unsafe { IsZoomed(win.hwnd).as_bool() };
        let active_url = win.tabs.iter().find(|t| t.id == win.active_tab_id).map(|t| t.url.as_str()).unwrap_or("");
        let is_bm = self.profile_data.bookmarks.iter().any(|b| b.url == active_url);
        let active_popup = win.popup.current_kind();
        let active_ext_popup = win.ext_popup.current_ext_id();

        unsafe { rt.BeginDraw() };
        d2d.fill_rect(&rt, RectF::new(0.0, 0.0, lw, lh), pal.page_bg);
        if !win.is_fullscreen {
            let snap = ChromeBarSnapshot {
                tabs: &win.tabs,
                active_tab_id: &win.active_tab_id,
                groups: &win.groups,
                show_bookmarks_bar: show_bm,
                show_home_button: show_home,
                bookmarks_bar: &bm_bar,
                pinned_extensions: &pinned_exts,
                is_incognito: win.is_incognito,
                is_maximized: is_max,
                active_popup,
                active_ext_popup: active_ext_popup.as_deref(),
                google_account: g_acc.as_ref(),
                active_download_progress: active_dl_prog,
                is_active_bookmarked: is_bm,
            };
            win.chrome_bar.render(&d2d, &rt, lw, &pal, &snap);
        }
        if unsafe { rt.EndDraw(None, None) }.is_err() {
            win.rt = None;
            win.chrome_bar.clear_bitmap_cache();
        }
    }
}

fn process_deferred_dialog() {
    let dlg = DEFERRED_DIALOG.with(|d| d.borrow_mut().take());
    let Some(dlg) = dlg else { return };

    match dlg {
        DeferredDialog::BookmarkImport(win_id) => {
            if let Some(path) = rfd::FileDialog::new().add_filter("HTML Bookmarks", &["html", "htm"]).pick_file() {
                if let Ok(content) = std::fs::read_to_string(path) {
                    let imported = storage::import_bookmarks_html(&content);
                    APP.with(|cell| {
                        if let Ok(mut guard) = cell.try_borrow_mut() {
                            if let Some(app) = guard.as_mut() {
                                for b in imported {
                                    if !app.profile_data.bookmarks.iter().any(|x| x.url == b.url) {
                                        app.profile_data.bookmarks.push(b);
                                    }
                                }
                                app.save();
                                app.layout_window(win_id);
                                app.refresh_all_internal_tabs("bookmarks");
                            }
                        }
                    });
                }
            }
        }
        DeferredDialog::BookmarkExport => {
            let html = APP.with(|cell| {
                cell.try_borrow().ok().and_then(|g| g.as_ref().map(|a| storage::export_bookmarks_html(&a.profile_data.bookmarks)))
            });
            if let Some(html) = html {
                if let Some(path) = rfd::FileDialog::new().set_file_name("chrime_bookmarks.html").add_filter("HTML Bookmarks", &["html"]).save_file() {
                    let _ = std::fs::write(path, html);
                }
            }
        }
        DeferredDialog::DownloadChooseDir(win_id) => {
            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                APP.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(app) = guard.as_mut() {
                            app.profile_data.settings.download_dir = dir.to_string_lossy().to_string();
                            app.sync_flags();
                            app.save();
                            app.refresh_all_internal_tabs("settings");
                            app.invalidate_win(win_id);
                        }
                    }
                });
            }
        }
        DeferredDialog::ExtensionLoadUnpacked(win_id) => {
            if let Some(folder) = rfd::FileDialog::new().set_title("Select Chrome extension folder (manifest.json)").pick_folder() {
                APP.with(|cell| {
                    if let Ok(guard) = cell.try_borrow() {
                        if let Some(app) = guard.as_ref() {
                            if let Some(w) = app.windows.get(&win_id) {
                                if let Some(core) = w.tab_hosts.get(&w.active_tab_id).and_then(|h| h.core.as_ref()) {
                                    add_browser_extension(w.hwnd, core, folder);
                                }
                            }
                        }
                    }
                });
            }
        }
    }
}

unsafe extern "system" fn main_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_NCACTIVATE => {
            // Prevent Windows from repainting a classic titlebar when activation changes
            if IsIconic(hwnd).as_bool() {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            } else {
                LRESULT(1)
            }
        }
        WM_NCCALCSIZE => {
            if wparam.0 != 0 {
                if IsZoomed(hwnd).as_bool() {
                    let params = &mut *(lparam.0 as *mut NCCALCSIZE_PARAMS);
                    let pad = GetSystemMetrics(SM_CXFRAME) + GetSystemMetrics(SM_CXPADDEDBORDER);
                    params.rgrc[0].left += pad;
                    params.rgrc[0].top += pad;
                    params.rgrc[0].right -= pad;
                    params.rgrc[0].bottom -= pad;
                }
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_GETMINMAXINFO => {
            let mmi = &mut *(lparam.0 as *mut MINMAXINFO);
            let scale = window_dpi_scale(hwnd);
            mmi.ptMinTrackSize.x = (520.0 * scale) as i32;
            mmi.ptMinTrackSize.y = (400.0 * scale) as i32;
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_NCHITTEST => {
            let sx = (lparam.0 & 0xffff) as i16 as i32;
            let sy = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
            let mut pt = POINT { x: sx, y: sy };
            let _ = ScreenToClient(hwnd, &mut pt);
            let (pw, ph) = client_size_px(hwnd);
            let scale = window_dpi_scale(hwnd);
            let border = (6.0 * scale) as i32;
            let is_max = IsZoomed(hwnd).as_bool();
            let is_fs = APP.with(|c| {
                c.try_borrow().ok().and_then(|g| g.as_ref().and_then(|a| a.hwnd_to_win.get(&(hwnd.0 as isize)).and_then(|wid| a.windows.get(wid)).map(|w| w.is_fullscreen))).unwrap_or(false)
            });

            if !is_max && !is_fs {
                let left = pt.x < border;
                let right = pt.x >= pw - border;
                let top = pt.y < border;
                let bottom = pt.y >= ph - border;
                if top && left { return LRESULT(HTTOPLEFT as isize); }
                if top && right { return LRESULT(HTTOPRIGHT as isize); }
                if bottom && left { return LRESULT(HTBOTTOMLEFT as isize); }
                if bottom && right { return LRESULT(HTBOTTOMRIGHT as isize); }
                if left { return LRESULT(HTLEFT as isize); }
                if right { return LRESULT(HTRIGHT as isize); }
                if top { return LRESULT(HTTOP as isize); }
                if bottom { return LRESULT(HTBOTTOM as isize); }
            }

            if !is_fs {
                let lx = pt.x as f32 / scale;
                let ly = pt.y as f32 / scale;
                if ly < TAB_STRIP_HEIGHT {
                    let hit = APP.with(|c| {
                        c.try_borrow().ok().and_then(|g| g.as_ref().and_then(|a| a.hwnd_to_win.get(&(hwnd.0 as isize)).and_then(|wid| a.windows.get(wid)).map(|w| w.chrome_bar.hit_test(lx, ly))))
                    });
                    if matches!(hit, Some(ChromeHit::CaptionDrag)) {
                        return LRESULT(HTCAPTION as isize);
                    }
                }
            }
            LRESULT(HTCLIENT as isize)
        }
        WM_SETCURSOR => {
            if (lparam.0 & 0xffff) as u32 == HTCLIENT {
                let on_omni = APP.with(|c| {
                    c.try_borrow().ok().and_then(|g| g.as_ref().and_then(|a| a.hwnd_to_win.get(&(hwnd.0 as isize)).and_then(|wid| a.windows.get(wid)).map(|w| matches!(w.chrome_bar.hover, ChromeHit::OmniboxText)))).unwrap_or(false)
                });
                let cur = LoadCursorW(None, if on_omni { IDC_IBEAM } else { IDC_ARROW }).unwrap_or_default();
                let _ = SetCursor(Some(cur));
                return LRESULT(1);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_ACTIVATEAPP => {
            if wparam.0 == 0 {
                // Switched to another app -> immediately dismiss popups & status bubble!
                APP.with(|c| {
                    if let Ok(mut g) = c.try_borrow_mut() {
                        if let Some(app) = g.as_mut() {
                            if let Some(&wid) = app.hwnd_to_win.get(&(hwnd.0 as isize)) {
                                if let Some(w) = app.windows.get_mut(&wid) {
                                    w.popup.hide();
                                    w.ext_popup.close();
                                    w.status_bubble.hide();
                                    w.tooltip_bubble.hide();
                                    w.hover_tooltip_target = None;
                                    w.tooltip_shown_for = None;
                                    w.chrome_bar.omnibox.focused = false;
                                }
                                app.invalidate_win(wid);
                            }
                        }
                    }
                });
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_KILLFOCUS => {
            APP.with(|c| {
                if let Ok(mut g) = c.try_borrow_mut() {
                    if let Some(app) = g.as_mut() {
                        if let Some(&wid) = app.hwnd_to_win.get(&(hwnd.0 as isize)) {
                            if let Some(w) = app.windows.get_mut(&wid) {
                                if w.chrome_bar.omnibox.focused {
                                    w.chrome_bar.omnibox.focused = false;
                                    w.chrome_bar.omnibox.inline_suffix.clear();
                                    if w.popup.current_kind() == Some("omnibox") {
                                        w.popup.hide();
                                    }
                                }
                            }
                            app.invalidate_win(wid);
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_MOVE => {
            APP.with(|c| {
                if let Ok(mut g) = c.try_borrow_mut() {
                    if let Some(app) = g.as_mut() {
                        if let Some(&wid) = app.hwnd_to_win.get(&(hwnd.0 as isize)) {
                            if let Some(w) = app.windows.get_mut(&wid) {
                                w.popup.hide();
                                w.ext_popup.close();
                                w.status_bubble.hide();
                                w.tooltip_bubble.hide();
                                w.hover_tooltip_target = None;
                                w.tooltip_shown_for = None;
                            }
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_SIZE | WM_DPICHANGED => {
            APP.with(|c| {
                if let Ok(mut g) = c.try_borrow_mut() {
                    if let Some(app) = g.as_mut() {
                        if let Some(&wid) = app.hwnd_to_win.get(&(hwnd.0 as isize)) {
                            if let Some(w) = app.windows.get_mut(&wid) {
                                w.popup.hide();
                                w.ext_popup.close();
                                w.status_bubble.hide();
                                w.tooltip_bubble.hide();
                                w.hover_tooltip_target = None;
                                w.tooltip_shown_for = None;
                            }
                            app.layout_window(wid);
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == TIMER_TICK {
                APP.with(|c| {
                    if let Ok(mut g) = c.try_borrow_mut() {
                        if let Some(app) = g.as_mut() {
                            if let Some(&wid) = app.hwnd_to_win.get(&(hwnd.0 as isize)) {
                                let mut need_paint = false;
                                let mut show_tip: Option<(String, RectF)> = None;
                                if let Some(w) = app.windows.get_mut(&wid) {
                                    if w.tabs.iter().any(|t| t.is_loading) {
                                        w.chrome_bar.spinner_angle = (w.chrome_bar.spinner_angle + 0.24) % std::f32::consts::TAU;
                                        need_paint = true;
                                    }
                                    if w.chrome_bar.omnibox.tick_blink() {
                                        need_paint = true;
                                    }
                                    if w.popup.current_kind().is_none() && w.ext_popup.current_ext_id().is_none() {
                                        if let Some((eid, rect, since)) = &w.hover_tooltip_target {
                                            if since.elapsed().as_millis() >= 280 && w.tooltip_shown_for.as_deref() != Some(eid.as_str()) {
                                                show_tip = Some((eid.clone(), *rect));
                                            }
                                        }
                                    }
                                }
                                if let Some((eid, rect)) = show_tip {
                                    let label = app
                                        .profile_data
                                        .extensions
                                        .iter()
                                        .find(|e| e.id == eid)
                                        .map(|e| {
                                            let base = if !e.default_title.is_empty() {
                                                e.default_title.as_str()
                                            } else {
                                                e.name.as_str()
                                            };
                                            if e.enabled {
                                                base.to_string()
                                            } else {
                                                format!("{} (Disabled)", base)
                                            }
                                        });
                                    if let (Some(txt), Some(w)) = (label, app.windows.get_mut(&wid)) {
                                        let (cx_px, top_px) = BrowserApp::client_dip_to_screen_px(w.hwnd, rect.cx(), rect.bottom() + 6.0);
                                        w.tooltip_bubble.show_tooltip_at(&txt, cx_px, top_px);
                                        w.tooltip_shown_for = Some(eid);
                                    }
                                }
                                if need_paint {
                                    app.invalidate_win(wid);
                                }
                            }
                        }
                    }
                });
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let scale = window_dpi_scale(hwnd);
            let lx = (lparam.0 & 0xffff) as i16 as f32 / scale;
            let ly = ((lparam.0 >> 16) & 0xffff) as i16 as f32 / scale;
            APP.with(|c| {
                if let Ok(mut g) = c.try_borrow_mut() {
                    if let Some(app) = g.as_mut() {
                        if let Some(&wid) = app.hwnd_to_win.get(&(hwnd.0 as isize)) {
                            let d2d = app.d2d.clone();
                            let mut repaint = false;
                            if let Some(w) = app.windows.get_mut(&wid) {
                                if !w.tracking_mouse {
                                    w.tracking_mouse = true;
                                    let mut tme = TRACKMOUSEEVENT {
                                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                                        dwFlags: TME_LEAVE,
                                        hwndTrack: hwnd,
                                        dwHoverTime: 0,
                                    };
                                    let _ = TrackMouseEvent(&mut tme);
                                }
                                if w.chrome_bar.omnibox.selecting {
                                    let r = w.chrome_bar.omnibox_text_rect;
                                    if w.chrome_bar.omnibox.on_mouse_move(&d2d, &d2d.font_ui, r, lx) {
                                        repaint = true;
                                    }
                                }
                                // Live horizontal drag-to-reorder tabs!
                                if let Some((drag_id, start_x)) = w.chrome_bar.dragging_tab.clone() {
                                    if (lx - start_x).abs() > 14.0 {
                                        if let Some((target_id, _, _, _)) = w.chrome_bar.tab_rects.iter().find(|(tid, r, _, _)| tid != &drag_id && lx >= r.x && lx <= r.right()).cloned() {
                                            if let (Some(fi), Some(ti)) = (
                                                w.tabs.iter().position(|t| t.id == drag_id),
                                                w.tabs.iter().position(|t| t.id == target_id),
                                            ) {
                                                let item = w.tabs.remove(fi);
                                                w.tabs.insert(ti, item);
                                                w.chrome_bar.dragging_tab = Some((drag_id, lx));
                                                repaint = true;
                                            }
                                        }
                                    }
                                }
                                let hit = w.chrome_bar.hit_test(lx, ly);
                                if hit != w.chrome_bar.hover {
                                    match &hit {
                                        ChromeHit::PinnedExtension(eid) => {
                                            if let Some((_, rect)) = w.chrome_bar.pinned_ext_rects.iter().find(|(id, _)| id == eid).cloned() {
                                                if w.tooltip_shown_for.as_deref() != Some(eid.as_str()) {
                                                    w.tooltip_bubble.hide();
                                                    w.tooltip_shown_for = None;
                                                }
                                                w.hover_tooltip_target = Some((eid.clone(), rect, Instant::now()));
                                            }
                                        }
                                        _ => {
                                            if w.hover_tooltip_target.is_some() || w.tooltip_shown_for.is_some() {
                                                w.hover_tooltip_target = None;
                                                w.tooltip_shown_for = None;
                                                w.tooltip_bubble.hide();
                                            }
                                        }
                                    }
                                    w.chrome_bar.hover = hit;
                                    repaint = true;
                                }
                            }
                            if repaint { app.invalidate_win(wid); }
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            APP.with(|c| {
                if let Ok(mut g) = c.try_borrow_mut() {
                    if let Some(app) = g.as_mut() {
                        if let Some(&wid) = app.hwnd_to_win.get(&(hwnd.0 as isize)) {
                            if let Some(w) = app.windows.get_mut(&wid) {
                                w.tracking_mouse = false;
                                w.chrome_bar.hover = ChromeHit::None;
                                w.hover_tooltip_target = None;
                                w.tooltip_shown_for = None;
                                w.tooltip_bubble.hide();
                            }
                            app.invalidate_win(wid);
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            let scale = window_dpi_scale(hwnd);
            let lx = (lparam.0 & 0xffff) as i16 as f32 / scale;
            let ly = ((lparam.0 >> 16) & 0xffff) as i16 as f32 / scale;
            let shift = (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
            APP.with(|c| {
                if let Ok(mut g) = c.try_borrow_mut() {
                    if let Some(app) = g.as_mut() {
                        if let Some(&wid) = app.hwnd_to_win.get(&(hwnd.0 as isize)) {
                            let d2d = app.d2d.clone();
                            let hit = app.windows.get(&wid).map(|w| w.chrome_bar.hit_test(lx, ly)).unwrap_or(ChromeHit::None);
                            if hit == ChromeHit::OmniboxText {
                                let _ = SetFocus(Some(hwnd));
                                let _ = SetCapture(hwnd);
                                if let Some(w) = app.windows.get_mut(&wid) {
                                    if w.popup.current_kind() != Some("omnibox") {
                                        w.popup.hide();
                                    }
                                    let r = w.chrome_bar.omnibox_text_rect;
                                    w.chrome_bar.omnibox.on_mouse_down(&d2d, &d2d.font_ui, r, lx, shift);
                                }
                                app.invalidate_win(wid);
                                return;
                            }
                            if let Some(w) = app.windows.get_mut(&wid) {
                                w.tooltip_bubble.hide();
                                w.hover_tooltip_target = None;
                                w.tooltip_shown_for = None;
                                w.chrome_bar.pressed = hit.clone();
                                if w.chrome_bar.omnibox.focused {
                                    w.chrome_bar.omnibox.focused = false;
                                    w.chrome_bar.omnibox.inline_suffix.clear();
                                    if w.popup.current_kind() == Some("omnibox") {
                                        w.popup.hide();
                                    }
                                }
                                if let ChromeHit::Tab(tid) = &hit {
                                    w.chrome_bar.dragging_tab = Some((tid.clone(), lx));
                                    let _ = SetCapture(hwnd);
                                }
                            }
                            if let ChromeHit::Tab(tid) = hit {
                                app.activate_tab(wid, &tid);
                            }
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let _ = ReleaseCapture();
            let scale = window_dpi_scale(hwnd);
            let lx = (lparam.0 & 0xffff) as i16 as f32 / scale;
            let ly = ((lparam.0 >> 16) & 0xffff) as i16 as f32 / scale;
            APP.with(|c| {
                if let Ok(mut g) = c.try_borrow_mut() {
                    if let Some(app) = g.as_mut() {
                        if let Some(&wid) = app.hwnd_to_win.get(&(hwnd.0 as isize)) {
                            let hit = app.windows.get_mut(&wid).map(|w| {
                                w.chrome_bar.omnibox.on_mouse_up();
                                w.chrome_bar.dragging_tab = None;
                                w.chrome_bar.pressed = ChromeHit::None;
                                w.chrome_bar.hit_test(lx, ly)
                            }).unwrap_or(ChromeHit::None);

                            match hit {
                                ChromeHit::WinMinimize => { let _ = ShowWindow(hwnd, SW_MINIMIZE); }
                                ChromeHit::WinMaximize => {
                                    let _ = ShowWindow(hwnd, if IsZoomed(hwnd).as_bool() { SW_RESTORE } else { SW_MAXIMIZE });
                                }
                                ChromeHit::WinClose => { let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)); }
                                ChromeHit::NewTab => app.handle_shortcut(wid, "new_tab"),
                                ChromeHit::TabClose(tid) => app.close_tab(wid, &tid),
                                ChromeHit::TabAudio(tid) => app.handle_popup_action(wid, PopupAction::TabMute(tid)),
                                ChromeHit::GroupChip(gid) => app.handle_popup_action(wid, PopupAction::GroupToggle(gid)),
                                ChromeHit::TabSearch => app.open_tab_search_popup(wid),
                                ChromeHit::Back => app.handle_shortcut(wid, "back"),
                                ChromeHit::Forward => app.handle_shortcut(wid, "forward"),
                                ChromeHit::Reload => {
                                    let loading = app.windows.get(&wid).and_then(|w| w.tabs.iter().find(|t| t.id == w.active_tab_id).map(|t| t.is_loading)).unwrap_or(false);
                                    if loading {
                                        if let Some(h) = app.windows.get(&wid).and_then(|w| w.tab_hosts.get(&w.active_tab_id)) { h.stop(); }
                                    } else {
                                        app.handle_shortcut(wid, "reload");
                                    }
                                }
                                ChromeHit::Home => app.handle_shortcut(wid, "home"),
                                ChromeHit::SiteInfo | ChromeHit::ShieldPill => {
                                    let anchor = app.windows[&wid].chrome_bar.site_info_rect;
                                    let act = app.windows[&wid].tabs.iter().find(|t| t.id == app.windows[&wid].active_tab_id).cloned();
                                    let url = act.as_ref().map(|t| t.url.clone()).unwrap_or_default();
                                    let host = url::Url::parse(&url).ok().and_then(|u| u.host_str().map(|s| s.to_string())).unwrap_or_else(|| "Chrime".into());
                                    let content = PopupContent::SiteInfo {
                                        host,
                                        url: display_url(&url),
                                        is_secure: act.as_ref().map(|t| t.is_secure).unwrap_or(true),
                                        blocked_count: act.as_ref().map(|t| t.blocked_count).unwrap_or(0),
                                        adblock_enabled: app.profile_data.settings.adblock_enabled,
                                        do_not_track: app.profile_data.settings.do_not_track,
                                    };
                                    app.show_or_toggle_popup(wid, anchor, false, content, None);
                                }
                                ChromeHit::ZoomPill => {
                                    let anchor = app.windows[&wid].chrome_bar.zoom_rect;
                                    let z = app.windows[&wid].tabs.iter().find(|t| t.id == app.windows[&wid].active_tab_id).map(|t| (t.zoom_factor * 100.0).round() as i32).unwrap_or(100);
                                    app.show_or_toggle_popup(wid, anchor, true, PopupContent::Zoom { zoom_pct: z }, None);
                                }
                                ChromeHit::BookmarkStar => app.open_bookmark_star_popup(wid),
                                ChromeHit::PinnedExtension(eid) => app.open_extension_action(wid, &eid, None),
                                ChromeHit::Extensions => {
                                    let anchor = app.windows[&wid].chrome_bar.extensions_rect;
                                    let exts = app.profile_data.extensions.clone();
                                    app.show_or_toggle_popup(wid, anchor, true, PopupContent::Extensions { extensions: exts }, None);
                                }
                                ChromeHit::Downloads => {
                                    let anchor = app.windows[&wid].chrome_bar.downloads_rect;
                                    let dls = app.profile_data.downloads.clone();
                                    app.show_or_toggle_popup(wid, anchor, true, PopupContent::Downloads { downloads: dls }, None);
                                }
                                ChromeHit::Profile => {
                                    let anchor = app.windows[&wid].chrome_bar.profile_rect;
                                    let is_incog = app.windows[&wid].is_incognito;
                                    let ga = if is_incog { None } else { app.meta.google_account.clone() };
                                    app.show_or_toggle_popup(wid, anchor, true, PopupContent::Profile { google_account: ga, is_incognito: is_incog }, None);
                                }
                                ChromeHit::Menu => {
                                    let anchor = app.windows[&wid].chrome_bar.menu_rect;
                                    let z = app.windows[&wid].tabs.iter().find(|t| t.id == app.windows[&wid].active_tab_id).map(|t| (t.zoom_factor * 100.0).round() as i32).unwrap_or(100);
                                    let show_bm = app.effective_bookmarks_bar_visible();
                                    app.show_or_toggle_popup(wid, anchor, true, PopupContent::MainMenu { zoom_pct: z, show_bookmarks_bar: show_bm }, None);
                                }
                                ChromeHit::BookmarkBarItem(url) => app.navigate_active(wid, &url, false),
                                _ => {}
                            }
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_MBUTTONUP => {
            let scale = window_dpi_scale(hwnd);
            let lx = (lparam.0 & 0xffff) as i16 as f32 / scale;
            let ly = ((lparam.0 >> 16) & 0xffff) as i16 as f32 / scale;
            APP.with(|c| {
                if let Ok(mut g) = c.try_borrow_mut() {
                    if let Some(app) = g.as_mut() {
                        if let Some(&wid) = app.hwnd_to_win.get(&(hwnd.0 as isize)) {
                            let hit = app.windows.get(&wid).map(|w| w.chrome_bar.hit_test(lx, ly)).unwrap_or(ChromeHit::None);
                            match hit {
                                ChromeHit::Tab(tid) | ChromeHit::TabClose(tid) | ChromeHit::TabAudio(tid) => app.close_tab(wid, &tid),
                                ChromeHit::BookmarkBarItem(url) => { app.create_tab(wid, url, true, None); }
                                _ => {}
                            }
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            let scale = window_dpi_scale(hwnd);
            let lx = (lparam.0 & 0xffff) as i16 as f32 / scale;
            let ly = ((lparam.0 >> 16) & 0xffff) as i16 as f32 / scale;
            APP.with(|c| {
                if let Ok(mut g) = c.try_borrow_mut() {
                    if let Some(app) = g.as_mut() {
                        if let Some(&wid) = app.hwnd_to_win.get(&(hwnd.0 as isize)) {
                            let hit = app.windows.get(&wid).map(|w| w.chrome_bar.hit_test(lx, ly)).unwrap_or(ChromeHit::None);
                            let anchor = RectF::new(lx, ly, 1.0, 1.0);
                            match hit {
                                ChromeHit::Tab(tid) | ChromeHit::TabClose(tid) | ChromeHit::TabAudio(tid) => {
                                    if let Some(w) = app.windows.get(&wid) {
                                        if let Some(t) = w.tabs.iter().find(|x| x.id == tid) {
                                            let content = PopupContent::TabMenu {
                                                tab_id: t.id.clone(),
                                                is_pinned: t.is_pinned,
                                                is_muted: t.is_muted,
                                                group_id: t.group_id.clone(),
                                                groups: w.groups.clone(),
                                            };
                                            app.show_or_toggle_popup(wid, anchor, false, content, None);
                                        }
                                    }
                                }
                                ChromeHit::GroupChip(gid) => {
                                    if let Some(grp) = app.windows.get(&wid).and_then(|w| w.groups.iter().find(|g| g.id == gid).cloned()) {
                                        let title = grp.title.clone();
                                        app.show_or_toggle_popup(
                                            wid,
                                            anchor,
                                            false,
                                            PopupContent::GroupEditor { group: grp },
                                            Some((&title, "Group name")),
                                        );
                                    }
                                }
                                ChromeHit::PinnedExtension(eid) => {
                                    if let Some(ext) = app.profile_data.extensions.iter().find(|e| e.id == eid).cloned() {
                                        let btn_anchor = app
                                            .windows
                                            .get(&wid)
                                            .and_then(|w| {
                                                w.chrome_bar
                                                    .pinned_ext_rects
                                                    .iter()
                                                    .find(|(id, _)| id == &eid)
                                                    .map(|(_, r)| *r)
                                            })
                                            .unwrap_or(anchor);
                                        let content = PopupContent::ExtensionMenu {
                                            id: ext.id,
                                            name: if ext.default_title.is_empty() { ext.name } else { ext.default_title },
                                            enabled: ext.enabled,
                                            has_popup: ext.kind == "chrome" && !ext.default_popup.is_empty(),
                                            can_reload: ext.kind == "chrome" && !ext.source_path.is_empty(),
                                            builtin: ext.builtin,
                                            pinned: ext.pinned,
                                        };
                                        app.show_or_toggle_popup(wid, btn_anchor, true, content, None);
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let vk = wparam.0 as u16;
            let ctrl = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
            let shift = (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
            let alt = (GetKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0;

            APP.with(|c| {
                if let Ok(mut g) = c.try_borrow_mut() {
                    if let Some(app) = g.as_mut() {
                        if let Some(&wid) = app.hwnd_to_win.get(&(hwnd.0 as isize)) {
                            let omni_focused = app.windows.get(&wid).map(|w| w.chrome_bar.omnibox.focused).unwrap_or(false);

                            // Global browser shortcuts even while Omnibox has focus (except Ctrl+A/C/V/X)
                            if let Some(act) = map_browser_shortcut(vk, ctrl, shift, alt) {
                                if !(omni_focused && ctrl && !shift && !alt && matches!(act.as_str(), "tab_search")) {
                                    app.handle_shortcut(wid, &act);
                                    return;
                                }
                            }

                            if omni_focused {
                                if vk == VK_ESCAPE.0 {
                                    if let Some(w) = app.windows.get_mut(&wid) {
                                        w.popup.hide();
                                        w.chrome_bar.omnibox.focused = false;
                                        w.chrome_bar.omnibox.dirty = false;
                                        w.chrome_bar.omnibox.inline_suffix.clear();
                                        let act = w.tabs.iter().find(|t| t.id == w.active_tab_id).cloned();
                                        w.chrome_bar.sync_omnibox_url(act.as_ref(), true);
                                        if let Some(h) = w.tab_hosts.get(&w.active_tab_id) { h.focus(); }
                                    }
                                    app.invalidate_win(wid);
                                    return;
                                }
                                if vk == VK_RETURN.0 {
                                    let target_url = app.windows.get(&wid).map(|w| {
                                        if w.omnibox_selected_idx >= 0 {
                                            if let Some(s) = w.omnibox_suggestions.get(w.omnibox_selected_idx as usize) {
                                                return s.url.clone();
                                            }
                                        }
                                        w.chrome_bar.omnibox.effective_value()
                                    }).unwrap_or_default();
                                    app.navigate_active(wid, &target_url, alt);
                                    return;
                                }
                                if vk == VK_DOWN.0 || vk == VK_UP.0 {
                                    if let Some(w) = app.windows.get_mut(&wid) {
                                        let n = w.omnibox_suggestions.len() as i32;
                                        if n > 0 {
                                            w.omnibox_selected_idx = if vk == VK_DOWN.0 {
                                                (w.omnibox_selected_idx + 1).rem_euclid(n)
                                            } else {
                                                (w.omnibox_selected_idx - 1).rem_euclid(n)
                                            };
                                            if let Some(sel) = w.omnibox_suggestions.get(w.omnibox_selected_idx as usize) {
                                                w.chrome_bar.omnibox.set_text(&sel.fill_text);
                                                w.chrome_bar.omnibox.dirty = true;
                                            }
                                            let sugs = w.omnibox_suggestions.clone();
                                            let idx = w.omnibox_selected_idx;
                                            w.popup.update_omnibox_selection(sugs, idx);
                                        }
                                    }
                                    app.invalidate_win(wid);
                                    return;
                                }

                                let (handled, changed, allow_inline) = app
                                    .windows
                                    .get_mut(&wid)
                                    .map(|w| w.chrome_bar.omnibox.on_keydown(vk, ctrl, shift, hwnd))
                                    .unwrap_or((false, false, false));
                                if changed {
                                    app.update_omnibox_dropdown(wid, allow_inline);
                                } else if handled {
                                    app.invalidate_win(wid);
                                }
                            } else if vk == VK_ESCAPE.0 {
                                if let Some(w) = app.windows.get_mut(&wid) {
                                    w.popup.hide();
                                    w.ext_popup.close();
                                }
                                if app.windows.get(&wid).map(|w| w.is_fullscreen).unwrap_or(false) {
                                    app.toggle_fullscreen(wid);
                                }
                            }
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_CHAR => {
            if let Some(ch) = char::from_u32(wparam.0 as u32) {
                APP.with(|c| {
                    if let Ok(mut g) = c.try_borrow_mut() {
                        if let Some(app) = g.as_mut() {
                            if let Some(&wid) = app.hwnd_to_win.get(&(hwnd.0 as isize)) {
                                let res = app.windows.get_mut(&wid).and_then(|w| {
                                    if w.chrome_bar.omnibox.focused {
                                        Some(w.chrome_bar.omnibox.on_char(ch))
                                    } else {
                                        None
                                    }
                                });
                                if let Some((true, allow_inline)) = res {
                                    app.update_omnibox_dropdown(wid, allow_inline);
                                }
                            }
                        }
                    }
                });
            }
            LRESULT(0)
        }
        WM_APP_POPUP_ACTION => {
            let actions = drain_popup_actions(hwnd);
            APP.with(|c| {
                if let Ok(mut g) = c.try_borrow_mut() {
                    if let Some(app) = g.as_mut() {
                        if let Some(&wid) = app.hwnd_to_win.get(&(hwnd.0 as isize)) {
                            for act in actions {
                                app.handle_popup_action(wid, act);
                            }
                        }
                    }
                }
            });
            process_deferred_dialog();
            LRESULT(0)
        }
        WM_APP_ENGINE_EVENT => {
            let evts = drain_engine_events(hwnd);
            APP.with(|c| {
                if let Ok(mut g) = c.try_borrow_mut() {
                    if let Some(app) = g.as_mut() {
                        if let Some(&wid) = app.hwnd_to_win.get(&(hwnd.0 as isize)) {
                            for ev in evts {
                                app.handle_engine_event(wid, ev);
                            }
                        }
                    }
                }
            });
            process_deferred_dialog();
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            APP.with(|c| {
                if let Ok(mut g) = c.try_borrow_mut() {
                    if let Some(app) = g.as_mut() {
                        if let Some(&wid) = app.hwnd_to_win.get(&(hwnd.0 as isize)) {
                            app.paint_window(wid);
                        }
                    }
                }
            });
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            let _ = KillTimer(Some(hwnd), TIMER_TICK);
            let quit = APP.with(|c| {
                if let Ok(mut g) = c.try_borrow_mut() {
                    if let Some(app) = g.as_mut() {
                        if let Some(wid) = app.hwnd_to_win.remove(&(hwnd.0 as isize)) {
                            app.save_session(wid);
                            let owned_bridges: Vec<String> = app
                                .ext_bridges
                                .iter()
                                .filter(|(_, (owner_wid, _))| *owner_wid == wid)
                                .map(|(k, _)| k.clone())
                                .collect();
                            for eid in owned_bridges {
                                app.teardown_ext_bridge(&eid);
                            }
                            if let Some(mut w) = app.windows.remove(&wid) {
                                w.ext_popup.close();
                                if let Some(pp) = w.pending_permission.take() {
                                    complete_permission(pp.args, pp.deferral, false);
                                }
                                for (_, mut h) in w.tab_hosts.drain() { h.close(); }
                                if let Some(mut sp) = w.side_panel.take() { sp.close(); }
                            }
                            if !app.windows.is_empty() {
                                app.ensure_ext_bridges();
                            }
                        }
                        return app.windows.is_empty();
                    }
                }
                true
            });
            if quit {
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub fn run() -> Result<(), String> {
    let class_w = to_wide(MAIN_CLASS);
    let hinst = unsafe { GetModuleHandleW(None).unwrap_or_default() };
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
        lpfnWndProc: Some(main_wnd_proc),
        hInstance: hinst.into(),
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
        lpszClassName: PCWSTR(class_w.as_ptr()),
        ..Default::default()
    };
    unsafe { RegisterClassExW(&wc) };

    let env = ChromiumEnv::create()?;
    let d2d = Rc::new(D2dResources::new().map_err(|e| format!("Direct2D init failed: {}", e))?);

    let meta = storage::load_meta();
    let profile_data = storage::load_profile(&meta.active_profile_id);
    let flags = RuntimeFlags::new(
        profile_data.settings.adblock_enabled,
        profile_data.settings.do_not_track,
        PathBuf::from(&profile_data.settings.download_dir),
        profile_data.settings.ask_download_location,
        profile_data.settings.theme.clone(),
        profile_data.settings.user_agent_override.clone(),
    );

    let mut app = BrowserApp {
        env,
        d2d,
        meta,
        profile_data,
        flags,
        windows: HashMap::new(),
        hwnd_to_win: HashMap::new(),
        next_win_id: 1,
        ext_bridges: HashMap::new(),
        ext_bridges_pending: HashSet::new(),
    };
    app.sync_flags();
    app.create_window(false, vec![])
        .ok_or_else(|| "Failed to create initial browser window".to_string())?;

    APP.with(|c| *c.borrow_mut() = Some(app));

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    APP.with(|c| *c.borrow_mut() = None);
    Ok(())
}

use crate::engine::env::ChromiumEnv;
use crate::engine::tab_host::{
    build_ext_badge_poller_js, emit_engine_event, parse_badge_color, EngineEvent,
};
use crate::theme::ThemePalette;
use crate::ui::d2d::{D2dResources, RectF};
use crate::win32_util::{
    apply_dwm_frame_style, client_size_px, monitor_work_area, take_pwstr, to_wide,
    window_dpi_scale,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2, ICoreWebView2Controller, ICoreWebView2Controller2, ICoreWebView2_13,
    ICoreWebView2_2, COREWEBVIEW2_COLOR, COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN,
    COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC, COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK,
    COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT,
};
use webview2_com::{
    AcceleratorKeyPressedEventHandler, DOMContentLoadedEventHandler,
    NavigationCompletedEventHandler, NewWindowRequestedEventHandler,
    WebMessageReceivedEventHandler, WindowCloseRequestedEventHandler,
};
use windows::core::{Interface, PCWSTR, PWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::{ID2D1HwndRenderTarget, ID2D1RenderTarget};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{SetFocus, VK_ESCAPE};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, LoadCursorW, RegisterClassExW,
    SetForegroundWindow, SetWindowPos, ShowWindow, CS_HREDRAW, CS_VREDRAW, HWND_TOP, IDC_ARROW,
    SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_NOZORDER, SW_HIDE, SW_SHOW, WM_ACTIVATE, WM_ERASEBKGND,
    WM_KEYDOWN, WM_PAINT, WM_SIZE, WNDCLASSEXW, WS_CLIPCHILDREN, WS_EX_TOOLWINDOW, WS_POPUP,
};

const EXT_POPUP_CLASS: &str = "ChrimeV2ExtPopupWindow";
const DEFAULT_W_DIP: f32 = 360.0;
const DEFAULT_H_DIP: f32 = 480.0;
const MIN_W_DIP: f32 = 240.0;
const MAX_W_DIP: f32 = 800.0;
const MIN_H_DIP: f32 = 120.0;
const MAX_H_DIP: f32 = 600.0;

struct ExtPopupState {
    owner: HWND,
    d2d: Rc<D2dResources>,
    rt: Option<ID2D1HwndRenderTarget>,
    palette: ThemePalette,
    controller: Option<ICoreWebView2Controller>,
    core: Option<ICoreWebView2>,
    ext_id: Option<String>,
    visible: bool,
    generation: u64,
    anchor_right_px: i32,
    anchor_bottom_px: i32,
    width_dip: f32,
    height_dip: f32,
    opened_at: Option<Instant>,
}

thread_local! {
    static EXT_POPUPS: RefCell<HashMap<isize, RefCell<ExtPopupState>>> = RefCell::new(HashMap::new());
    static EXT_POPUP_REGISTERED: RefCell<bool> = const { RefCell::new(false) };
}

fn ensure_class() {
    EXT_POPUP_REGISTERED.with(|reg| {
        if *reg.borrow() {
            return;
        }
        let class_w = to_wide(EXT_POPUP_CLASS);
        let hinst = unsafe { GetModuleHandleW(None).unwrap_or_default() };
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(ext_popup_wnd_proc),
            hInstance: hinst.into(),
            hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
            lpszClassName: PCWSTR(class_w.as_ptr()),
            ..Default::default()
        };
        unsafe { RegisterClassExW(&wc) };
        *reg.borrow_mut() = true;
    });
}

fn position_ext_popup(
    hwnd: HWND,
    owner: HWND,
    anchor_right_px: i32,
    anchor_bottom_px: i32,
    w_dip: f32,
    h_dip: f32,
    is_resize: bool,
) {
    let scale = window_dpi_scale(owner);
    let work = monitor_work_area(owner);
    let avail_h_dip = (((work.bottom - anchor_bottom_px - 16) as f32) / scale).clamp(240.0, MAX_H_DIP);
    let clamped_w = w_dip.clamp(MIN_W_DIP, MAX_W_DIP);
    let clamped_h = h_dip.clamp(MIN_H_DIP, avail_h_dip);
    // Add 2px for crisp 1px outer border on all sides
    let pw = ((clamped_w * scale).ceil() as i32) + 2;
    let ph = ((clamped_h * scale).ceil() as i32) + 2;
    let sx = (anchor_right_px - pw).clamp(work.left + 8, (work.right - pw - 8).max(work.left + 8));
    let sy = anchor_bottom_px.clamp(work.top + 8, (work.bottom - ph - 8).max(work.top + 8));
    let flags = if is_resize {
        SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER
    } else {
        SWP_NOOWNERZORDER
    };
    unsafe {
        let _ = SetWindowPos(hwnd, Some(HWND_TOP), sx, sy, pw, ph, flags);
    }
}

fn layout_controller(hwnd: HWND, ctrl: &ICoreWebView2Controller) {
    let (pw, ph) = client_size_px(hwnd);
    let bounds = RECT {
        left: 1,
        top: 1,
        right: (pw - 1).max(2),
        bottom: (ph - 1).max(2),
    };
    unsafe {
        let _ = ctrl.SetBounds(bounds);
    }
}

fn close_ext_popup_hwnd(hwnd: HWND, notify_owner: bool) -> Option<String> {
    let (owner, closed_id) = EXT_POPUPS.with(|m| {
        if let Some(cell) = m.borrow().get(&(hwnd.0 as isize)) {
            let mut st = cell.borrow_mut();
            if !st.visible && st.controller.is_none() {
                return (st.owner, None);
            }
            st.generation = st.generation.wrapping_add(1);
            st.visible = false;
            st.opened_at = None;
            let eid = st.ext_id.take();
            if let Some(ctrl) = st.controller.take() {
                unsafe {
                    let _ = ctrl.SetIsVisible(false);
                    let _ = ctrl.Close();
                }
            }
            st.core = None;
            (st.owner, eid)
        } else {
            (HWND::default(), None)
        }
    });

    if closed_id.is_some() {
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
        if notify_owner {
            if let Some(eid) = &closed_id {
                emit_engine_event(owner, EngineEvent::ExtPopupClosed { ext_id: eid.clone() });
            }
        }
    }
    closed_id
}

fn build_popup_autosize_js() -> String {
    r#"(function() {
  if (window.__chrimeExtPopupHelper) return;
  window.__chrimeExtPopupHelper = true;
  const post = (obj) => {
    try { window.chrome && window.chrome.webview && window.chrome.webview.postMessage(JSON.stringify(obj)); } catch (_) {}
  };

  let lastW = 0;
  let lastH = 0;
  let rafId = 0;

  function measureNow() {
    rafId = 0;
    try {
      const html = document.documentElement;
      const body = document.body;
      if (!body || !html) return;

      const cs = getComputedStyle(body);
      const mx = (parseFloat(cs.marginLeft) || 0) + (parseFloat(cs.marginRight) || 0);
      const my = (parseFloat(cs.marginTop) || 0) + (parseFloat(cs.marginBottom) || 0);

      // Compute natural document height first so we know if root scrolling needs scrollbar width
      const rectH = Math.ceil(body.getBoundingClientRect().height + my);
      const bodyH = Math.ceil(Math.max(body.scrollHeight, body.offsetHeight) + my);
      let h = Math.max(rectH, bodyH);
      if (h < 120) h = Math.max(h, Math.ceil(html.scrollHeight));
      const clampedH = Math.max(120, Math.min(600, h));
      const hostClamped = lastH > 0 && Math.abs(clampedH - lastH) < 2 && window.innerHeight < clampedH - 2;
      const needsRootScroll = (h > 600 || hostClamped) && cs.overflowY !== 'auto' && cs.overflowY !== 'scroll' && cs.overflowY !== 'hidden';
      h = clampedH;

      // Respect explicit body width (e.g. 340px, 390px) while also catching wide child/root overflow
      const bodyW = Math.ceil(Math.max(body.offsetWidth, body.scrollWidth) + mx);
      const rootOverflowW = html.scrollWidth > window.innerWidth ? Math.ceil(html.scrollWidth) : 0;
      let w = Math.max(bodyW, rootOverflowW);
      if (w < 200) w = Math.max(w, Math.ceil(html.scrollWidth), 320);
      if (needsRootScroll) {
        const sb = (window.innerWidth - html.clientWidth) > 0 ? (window.innerWidth - html.clientWidth) : 16;
        w += sb;
      }
      w = Math.max(240, Math.min(800, w));

      if (Math.abs(w - lastW) >= 2 || Math.abs(h - lastH) >= 2) {
        lastW = w;
        lastH = h;
        post({ __chrime_ext_resize: { w, h } });
      }
    } catch (_) {}
  }
  window.__chrimeExtPopupMeasure = measureNow;

  function scheduleMeasure() {
    if (!rafId) rafId = requestAnimationFrame(measureNow);
  }

  window.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && !e.defaultPrevented) {
      e.preventDefault();
      post({ __chrime_ext_close: true });
    }
  }, true);

  function hookObservers() {
    try {
      if (typeof ResizeObserver !== 'undefined') {
        const ro = new ResizeObserver(scheduleMeasure);
        if (document.documentElement) ro.observe(document.documentElement);
        if (document.body) ro.observe(document.body);
      }
      if (typeof MutationObserver !== 'undefined' && document.body) {
        const mo = new MutationObserver(scheduleMeasure);
        mo.observe(document.body, { childList: true, subtree: true, attributes: true, characterData: true });
      }
    } catch (_) {}
    scheduleMeasure();
    setTimeout(measureNow, 60);
    setTimeout(measureNow, 180);
    setTimeout(measureNow, 450);
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', hookObservers, { once: true });
  } else {
    hookObservers();
  }
  window.addEventListener('load', () => {
    scheduleMeasure();
    setTimeout(measureNow, 100);
  }, { once: true });
})();"#.to_string()
}

unsafe extern "system" fn ext_popup_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_ACTIVATE => {
            let active_state = (wparam.0 & 0xffff) as u32;
            if active_state == 0 {
                let should_close = EXT_POPUPS.with(|m| {
                    m.borrow()
                        .get(&(hwnd.0 as isize))
                        .map(|c| {
                            let st = c.borrow();
                            st.visible
                                && st
                                    .opened_at
                                    .map(|t| t.elapsed().as_millis() >= 120)
                                    .unwrap_or(true)
                        })
                        .unwrap_or(false)
                });
                if should_close {
                    close_ext_popup_hwnd(hwnd, true);
                }
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if (wparam.0 as u16) == VK_ESCAPE.0 {
                close_ext_popup_hwnd(hwnd, true);
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_SIZE => {
            EXT_POPUPS.with(|m| {
                if let Some(cell) = m.borrow().get(&(hwnd.0 as isize)) {
                    let st = cell.borrow();
                    if let Some(ctrl) = &st.controller {
                        layout_controller(hwnd, ctrl);
                    }
                }
            });
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            EXT_POPUPS.with(|m| {
                if let Some(cell) = m.borrow().get(&(hwnd.0 as isize)) {
                    let mut st = cell.borrow_mut();
                    let (pw, ph) = client_size_px(hwnd);
                    let scale = window_dpi_scale(hwnd);
                    if st.rt.is_none() {
                        st.rt = st.d2d.create_hwnd_target(hwnd, pw as u32, ph as u32, scale).ok();
                    }
                    if let Some(rt_hwnd) = &st.rt {
                        let _ = rt_hwnd.Resize(&windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U {
                            width: pw as u32,
                            height: ph as u32,
                        });
                        rt_hwnd.SetDpi(96.0 * scale, 96.0 * scale);
                        let rt: ID2D1RenderTarget = rt_hwnd.cast().unwrap();
                        rt.BeginDraw();
                        let lw = pw as f32 / scale;
                        let lh = ph as f32 / scale;
                        st.d2d.fill_rect(&rt, RectF::new(0.0, 0.0, lw, lh), st.palette.popup_bg);
                        st.d2d.stroke_rect(&rt, RectF::new(0.0, 0.0, lw, lh), st.palette.border_strong, 1.0);
                        if rt.EndDraw(None, None).is_err() {
                            st.rt = None;
                        }
                    }
                }
            });
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub struct ExtPopupWindow {
    hwnd: HWND,
    owner: HWND,
}

impl ExtPopupWindow {
    pub fn new(owner: HWND, d2d: Rc<D2dResources>, palette: ThemePalette) -> Option<Self> {
        ensure_class();
        let class_w = to_wide(EXT_POPUP_CLASS);
        let hinst = unsafe { GetModuleHandleW(None).unwrap_or_default() };
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                PCWSTR(class_w.as_ptr()),
                PCWSTR::null(),
                WS_POPUP | WS_CLIPCHILDREN,
                0,
                0,
                362,
                482,
                Some(owner),
                None,
                Some(hinst.into()),
                None,
            )
            .ok()?
        };
        apply_dwm_frame_style(hwnd, palette.is_dark, false);
        EXT_POPUPS.with(|m| {
            m.borrow_mut().insert(
                hwnd.0 as isize,
                RefCell::new(ExtPopupState {
                    owner,
                    d2d,
                    rt: None,
                    palette,
                    controller: None,
                    core: None,
                    ext_id: None,
                    visible: false,
                    generation: 0,
                    anchor_right_px: 0,
                    anchor_bottom_px: 0,
                    width_dip: DEFAULT_W_DIP,
                    height_dip: DEFAULT_H_DIP,
                    opened_at: None,
                }),
            );
        });
        Some(Self { hwnd, owner })
    }

    pub fn current_ext_id(&self) -> Option<String> {
        EXT_POPUPS.with(|m| {
            m.borrow().get(&(self.hwnd.0 as isize)).and_then(|c| {
                let st = c.borrow();
                if st.visible { st.ext_id.clone() } else { None }
            })
        })
    }

    pub fn set_theme(&self, palette: ThemePalette) {
        apply_dwm_frame_style(self.hwnd, palette.is_dark, false);
        EXT_POPUPS.with(|m| {
            if let Some(cell) = m.borrow().get(&(self.hwnd.0 as isize)) {
                cell.borrow_mut().palette = palette;
            }
        });
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    pub fn close(&self) -> Option<String> {
        close_ext_popup_hwnd(self.hwnd, false)
    }

    pub fn open(
        &self,
        ext_id: String,
        popup_url: String,
        anchor_right_px: i32,
        anchor_bottom_px: i32,
        env: ChromiumEnv,
        is_incognito: bool,
        palette: ThemePalette,
    ) {
        let my_gen = EXT_POPUPS.with(|m| {
            if let Some(cell) = m.borrow().get(&(self.hwnd.0 as isize)) {
                let mut st = cell.borrow_mut();
                if let Some(ctrl) = st.controller.take() {
                    unsafe {
                        let _ = ctrl.SetIsVisible(false);
                        let _ = ctrl.Close();
                    }
                }
                st.core = None;
                st.generation = st.generation.wrapping_add(1);
                st.ext_id = Some(ext_id.clone());
                st.palette = palette;
                st.anchor_right_px = anchor_right_px;
                st.anchor_bottom_px = anchor_bottom_px;
                st.width_dip = DEFAULT_W_DIP;
                st.height_dip = DEFAULT_H_DIP;
                st.visible = true;
                st.opened_at = Some(Instant::now());
                st.generation
            } else {
                0
            }
        });
        if my_gen == 0 {
            return;
        }

        apply_dwm_frame_style(self.hwnd, palette.is_dark, false);
        position_ext_popup(
            self.hwnd,
            self.owner,
            anchor_right_px,
            anchor_bottom_px,
            DEFAULT_W_DIP,
            DEFAULT_H_DIP,
            false,
        );
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(self.hwnd);
            let _ = SetFocus(Some(self.hwnd));
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }

        let popup_hwnd_raw = self.hwnd.0 as isize;
        let owner_raw = self.owner.0 as isize;
        let eid = ext_id.clone();

        env.create_controller(self.hwnd, is_incognito, move |ctrl_opt| {
            let Some(ctrl) = ctrl_opt else { return };
            let popup_hwnd = HWND(popup_hwnd_raw as *mut _);
            let owner = HWND(owner_raw as *mut _);

            // Guard against stale async creation if closed or switched to another extension
            let still_valid = EXT_POPUPS.with(|m| {
                m.borrow()
                    .get(&popup_hwnd_raw)
                    .map(|c| {
                        let st = c.borrow();
                        st.visible && st.generation == my_gen
                    })
                    .unwrap_or(false)
            });
            if !still_valid {
                unsafe {
                    let _ = ctrl.Close();
                }
                return;
            }

            if let Ok(ctrl2) = ctrl.cast::<ICoreWebView2Controller2>() {
                let (r, g, b) = palette.webview_bg_rgb();
                unsafe {
                    let _ = ctrl2.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR { A: 255, R: r, G: g, B: b });
                }
            }

            let Ok(core) = (unsafe { ctrl.CoreWebView2() }) else {
                unsafe { let _ = ctrl.Close(); }
                return;
            };

            // Match browser dark/light preference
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

            if let Ok(settings) = unsafe { core.Settings() } {
                unsafe {
                    let _ = settings.SetIsWebMessageEnabled(true);
                    let _ = settings.SetAreDevToolsEnabled(true);
                    let _ = settings.SetAreDefaultContextMenusEnabled(true);
                    let _ = settings.SetIsStatusBarEnabled(false);
                    let _ = settings.SetIsZoomControlEnabled(false);
                }
            }

            // Inject auto-sizer + Escape close + live chrome.action badge hook.
            // Note: WebView2 may skip AddScriptToExecuteOnDocumentCreated on chrome-extension:// pages,
            // so we ALSO execute via DOMContentLoaded and NavigationCompleted (idempotent guards inside JS).
            let combined_js = format!(
                "{}\n{}",
                build_popup_autosize_js(),
                build_ext_badge_poller_js(&eid)
            );
            let combined_w = to_wide(&combined_js);
            unsafe {
                let _ = core.AddScriptToExecuteOnDocumentCreated(PCWSTR(combined_w.as_ptr()), None);
            }
            if let Ok(core2) = core.cast::<ICoreWebView2_2>() {
                let js_dom = combined_js.clone();
                let mut tok = 0i64;
                let h = DOMContentLoadedEventHandler::create(Box::new(move |sender, _| {
                    if let Some(wv) = sender {
                        let w = to_wide(&js_dom);
                        unsafe {
                            let _ = wv.ExecuteScript(PCWSTR(w.as_ptr()), None);
                        }
                    }
                    Ok(())
                }));
                unsafe {
                    let _ = core2.add_DOMContentLoaded(&h, &mut tok);
                }
            }
            {
                let js_nav = combined_js.clone();
                let mut tok = 0i64;
                let h = NavigationCompletedEventHandler::create(Box::new(move |sender, _| {
                    if let Some(wv) = sender {
                        let run_js = format!(
                            "{}\nwindow.__chrimeExtPopupMeasure && window.__chrimeExtPopupMeasure();",
                            js_nav
                        );
                        let w = to_wide(&run_js);
                        unsafe {
                            let _ = wv.ExecuteScript(PCWSTR(w.as_ptr()), None);
                        }
                    }
                    Ok(())
                }));
                unsafe {
                    let _ = core.add_NavigationCompleted(&h, &mut tok);
                }
            }

            // Escape accelerator closes popup even if WebView2 owns keyboard focus
            {
                let mut tok = 0i64;
                let h = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args_opt| {
                    if let Some(args) = args_opt {
                        let mut kind = COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN;
                        let mut vk = 0u32;
                        unsafe {
                            let _ = args.KeyEventKind(&mut kind);
                            let _ = args.VirtualKey(&mut vk);
                        }
                        if kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN && vk as u16 == VK_ESCAPE.0 {
                            unsafe {
                                let _ = args.SetHandled(true);
                            }
                            close_ext_popup_hwnd(HWND(popup_hwnd_raw as *mut _), true);
                        }
                    }
                    Ok(())
                }));
                unsafe {
                    let _ = ctrl.add_AcceleratorKeyPressed(&h, &mut tok);
                }
            }

            // window.close() inside extension popup closes the popover cleanly
            {
                let mut tok = 0i64;
                let h = WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
                    close_ext_popup_hwnd(HWND(popup_hwnd_raw as *mut _), true);
                    Ok(())
                }));
                unsafe {
                    let _ = core.add_WindowCloseRequested(&h, &mut tok);
                }
            }

            // Links opened from extension popup (target="_blank" / window.open) open in a tab in Chrime!
            {
                let mut tok = 0i64;
                let h = NewWindowRequestedEventHandler::create(Box::new(move |_, args_opt| {
                    if let Some(args) = args_opt {
                        let mut p = PWSTR::null();
                        let url = if unsafe { args.Uri(&mut p) }.is_ok() {
                            unsafe { take_pwstr(p) }
                        } else {
                            String::new()
                        };
                        unsafe {
                            let _ = args.SetHandled(true);
                        }
                        if !url.is_empty() {
                            emit_engine_event(owner, EngineEvent::ExtPopupOpenTab { url });
                            close_ext_popup_hwnd(HWND(popup_hwnd_raw as *mut _), true);
                        }
                    }
                    Ok(())
                }));
                unsafe {
                    let _ = core.add_NewWindowRequested(&h, &mut tok);
                }
            }

            // Handle auto-resize, Escape close, and immediate badge updates from popup.js
            {
                let mut tok = 0i64;
                let h = WebMessageReceivedEventHandler::create(Box::new(move |_, args_opt| {
                    let Some(args) = args_opt else { return Ok(()) };
                    let mut p = PWSTR::null();
                    if unsafe { args.TryGetWebMessageAsString(&mut p) }.is_err() {
                        return Ok(());
                    }
                    let body = unsafe { take_pwstr(p) };
                    let Ok(v) = serde_json::from_str::<serde_json::Value>(&body) else {
                        return Ok(());
                    };
                    if v.get("__chrime_ext_close").and_then(|x| x.as_bool()).unwrap_or(false) {
                        close_ext_popup_hwnd(HWND(popup_hwnd_raw as *mut _), true);
                        return Ok(());
                    }
                    if let Some(rs) = v.get("__chrime_ext_resize") {
                        let w = rs.get("w").and_then(|x| x.as_f64()).unwrap_or(DEFAULT_W_DIP as f64) as f32;
                        let h_val = rs.get("h").and_then(|x| x.as_f64()).unwrap_or(DEFAULT_H_DIP as f64) as f32;
                        let mut resize_args = None;
                        EXT_POPUPS.with(|m| {
                            if let Some(cell) = m.borrow().get(&popup_hwnd_raw) {
                                let mut st = cell.borrow_mut();
                                if st.visible && st.generation == my_gen {
                                    let nw = w.clamp(MIN_W_DIP, MAX_W_DIP);
                                    let nh = h_val.clamp(MIN_H_DIP, MAX_H_DIP);
                                    if (nw - st.width_dip).abs() >= 2.0 || (nh - st.height_dip).abs() >= 2.0 {
                                        st.width_dip = nw;
                                        st.height_dip = nh;
                                        resize_args = Some((st.owner, st.anchor_right_px, st.anchor_bottom_px, nw, nh));
                                    }
                                }
                            }
                        });
                        if let Some((own, ar, ab, nw, nh)) = resize_args {
                            let phwnd = HWND(popup_hwnd_raw as *mut _);
                            position_ext_popup(phwnd, own, ar, ab, nw, nh, true);
                            EXT_POPUPS.with(|m| {
                                if let Some(cell) = m.borrow().get(&popup_hwnd_raw) {
                                    if let Some(c) = &cell.borrow().controller {
                                        layout_controller(phwnd, c);
                                    }
                                }
                            });
                            unsafe {
                                let _ = InvalidateRect(Some(phwnd), None, false);
                            }
                        }
                    }
                    if let Some(b) = v.get("__chrime_ext_badge") {
                        let ext_id = b.get("ext_id").and_then(|x| x.as_str()).unwrap_or("").to_string();
                        let text = b.get("text").and_then(|x| x.as_str()).unwrap_or("").to_string();
                        let color = b.get("color").and_then(parse_badge_color);
                        let title = b
                            .get("title")
                            .and_then(|x| x.as_str())
                            .filter(|s| !s.is_empty())
                            .map(|s| s.to_string());
                        if !ext_id.is_empty() {
                            emit_engine_event(
                                owner,
                                EngineEvent::ExtensionBadgeUpdated { ext_id, text, color, title },
                            );
                        }
                    }
                    Ok(())
                }));
                unsafe {
                    let _ = core.add_WebMessageReceived(&h, &mut tok);
                }
            }

            layout_controller(popup_hwnd, &ctrl);
            unsafe {
                let _ = ctrl.SetIsVisible(true);
                let _ = ctrl.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
                let nav_w = to_wide(&popup_url);
                let _ = core.Navigate(PCWSTR(nav_w.as_ptr()));
            }

            EXT_POPUPS.with(|m| {
                if let Some(cell) = m.borrow().get(&popup_hwnd_raw) {
                    let mut st = cell.borrow_mut();
                    st.controller = Some(ctrl);
                    st.core = Some(core);
                }
            });
        });
    }
}

impl Drop for ExtPopupWindow {
    fn drop(&mut self) {
        close_ext_popup_hwnd(self.hwnd, false);
        EXT_POPUPS.with(|m| {
            m.borrow_mut().remove(&(self.hwnd.0 as isize));
        });
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

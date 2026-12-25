use crate::config::{POPUP_BROWSER_TITLE_HEIGHT, POPUP_BROWSER_URL_HEIGHT};
use crate::theme::{rgb, ThemePalette};
use crate::ui::d2d::{D2dResources, Icon, RectF};
use crate::win32_util::{
    apply_dwm_frame_style, apply_embedded_window_icon, client_size_px, monitor_work_area,
    take_pwstr, to_wide, window_dpi_scale, window_rect_px,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2Controller, ICoreWebView2Controller2, ICoreWebView2Deferral,
    ICoreWebView2Environment, ICoreWebView2Environment10, ICoreWebView2NewWindowRequestedEventArgs,
    COREWEBVIEW2_COLOR,
};
use webview2_com::{
    CreateCoreWebView2ControllerCompletedHandler, DocumentTitleChangedEventHandler,
    SourceChangedEventHandler, WindowCloseRequestedEventHandler,
};
use windows::core::{Interface, PCWSTR, PWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::{ID2D1HwndRenderTarget, ID2D1RenderTarget};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, InvalidateRect, ScreenToClient, PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetSystemMetrics, IsIconic, IsZoomed,
    LoadCursorW, PostMessageW, RegisterClassExW, ShowWindow, CS_HREDRAW, CS_VREDRAW, HTBOTTOM,
    HTBOTTOMLEFT, HTBOTTOMRIGHT, HTCAPTION, HTCLIENT, HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT,
    HTTOPRIGHT, IDC_ARROW, NCCALCSIZE_PARAMS, SM_CXFRAME, SM_CXPADDEDBORDER, SW_MAXIMIZE,
    SW_MINIMIZE, SW_RESTORE, SW_SHOW, WM_CLOSE, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCACTIVATE, WM_NCCALCSIZE, WM_NCHITTEST, WM_PAINT, WM_SIZE,
    WNDCLASSEXW, WS_CLIPCHILDREN, WS_OVERLAPPEDWINDOW,
};

const POPUP_BROWSER_CLASS: &str = "ChrimeV2PopupBrowserWindow";

struct PopupBrowserState {
    d2d: Rc<D2dResources>,
    rt: Option<ID2D1HwndRenderTarget>,
    controller: Option<ICoreWebView2Controller>,
    palette: ThemePalette,
    title: String,
    url: String,
    is_secure: bool,
    hover_btn: u8, // 0=none, 1=min, 2=max, 3=close
    tracking_mouse: bool,
    min_rect: RectF,
    max_rect: RectF,
    close_rect: RectF,
}

thread_local! {
    static POPUP_BROWSERS: RefCell<HashMap<isize, RefCell<PopupBrowserState>>> = RefCell::new(HashMap::new());
    static POPUP_BROWSER_REGISTERED: RefCell<bool> = const { RefCell::new(false) };
}

fn ensure_class() {
    POPUP_BROWSER_REGISTERED.with(|reg| {
        if *reg.borrow() {
            return;
        }
        let class_w = to_wide(POPUP_BROWSER_CLASS);
        let hinst = unsafe { GetModuleHandleW(None).unwrap_or_default() };
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(popup_browser_wnd_proc),
            hInstance: hinst.into(),
            hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
            lpszClassName: PCWSTR(class_w.as_ptr()),
            ..Default::default()
        };
        unsafe { RegisterClassExW(&wc) };
        *reg.borrow_mut() = true;
    });
}

fn header_height_px(hwnd: HWND) -> i32 {
    let scale = window_dpi_scale(hwnd);
    ((POPUP_BROWSER_TITLE_HEIGHT + POPUP_BROWSER_URL_HEIGHT) * scale).round() as i32
}

fn layout_popup_webview(hwnd: HWND, st: &PopupBrowserState) {
    let Some(ctrl) = &st.controller else { return };
    let (pw, ph) = client_size_px(hwnd);
    let top = header_height_px(hwnd);
    let bounds = RECT {
        left: 0,
        top,
        right: pw,
        bottom: ph.max(top + 1),
    };
    unsafe {
        let _ = ctrl.SetBounds(bounds);
    }
}

unsafe extern "system" fn popup_browser_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_NCACTIVATE => {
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
        WM_ERASEBKGND => LRESULT(1),
        WM_NCHITTEST => {
            let sx = (lparam.0 & 0xffff) as i16 as i32;
            let sy = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
            let mut pt = POINT { x: sx, y: sy };
            let _ = ScreenToClient(hwnd, &mut pt);
            let (pw, ph) = client_size_px(hwnd);
            let scale = window_dpi_scale(hwnd);
            let border = (6.0 * scale) as i32;
            let maximized = IsZoomed(hwnd).as_bool();

            if !maximized {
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

            let lx = pt.x as f32 / scale;
            let ly = pt.y as f32 / scale;
            if ly < POPUP_BROWSER_TITLE_HEIGHT {
                let on_btn = POPUP_BROWSERS.with(|m| {
                    m.borrow()
                        .get(&(hwnd.0 as isize))
                        .map(|c| {
                            let s = c.borrow();
                            s.min_rect.contains(lx, ly)
                                || s.max_rect.contains(lx, ly)
                                || s.close_rect.contains(lx, ly)
                        })
                        .unwrap_or(false)
                });
                if !on_btn {
                    return LRESULT(HTCAPTION as isize);
                }
            }
            LRESULT(HTCLIENT as isize)
        }
        WM_MOUSEMOVE => {
            let scale = window_dpi_scale(hwnd);
            let lx = (lparam.0 & 0xffff) as i16 as f32 / scale;
            let ly = ((lparam.0 >> 16) & 0xffff) as i16 as f32 / scale;
            let mut changed = false;
            POPUP_BROWSERS.with(|m| {
                if let Some(c) = m.borrow().get(&(hwnd.0 as isize)) {
                    let mut st = c.borrow_mut();
                    if !st.tracking_mouse {
                        st.tracking_mouse = true;
                        let mut tme = TRACKMOUSEEVENT {
                            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        let _ = TrackMouseEvent(&mut tme);
                    }
                    let next = if st.close_rect.contains(lx, ly) {
                        3
                    } else if st.max_rect.contains(lx, ly) {
                        2
                    } else if st.min_rect.contains(lx, ly) {
                        1
                    } else {
                        0
                    };
                    if next != st.hover_btn {
                        st.hover_btn = next;
                        changed = true;
                    }
                }
            });
            if changed {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            POPUP_BROWSERS.with(|m| {
                if let Some(c) = m.borrow().get(&(hwnd.0 as isize)) {
                    let mut st = c.borrow_mut();
                    st.tracking_mouse = false;
                    st.hover_btn = 0;
                }
            });
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let scale = window_dpi_scale(hwnd);
            let lx = (lparam.0 & 0xffff) as i16 as f32 / scale;
            let ly = ((lparam.0 >> 16) & 0xffff) as i16 as f32 / scale;
            let hit = POPUP_BROWSERS.with(|m| {
                m.borrow()
                    .get(&(hwnd.0 as isize))
                    .map(|c| {
                        let s = c.borrow();
                        if s.close_rect.contains(lx, ly) {
                            3
                        } else if s.max_rect.contains(lx, ly) {
                            2
                        } else if s.min_rect.contains(lx, ly) {
                            1
                        } else {
                            0
                        }
                    })
                    .unwrap_or(0)
            });
            match hit {
                1 => { let _ = ShowWindow(hwnd, SW_MINIMIZE); }
                2 => {
                    let _ = ShowWindow(hwnd, if IsZoomed(hwnd).as_bool() { SW_RESTORE } else { SW_MAXIMIZE });
                }
                3 => { let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)); }
                _ => {}
            }
            LRESULT(0)
        }
        WM_SIZE | WM_DPICHANGED => {
            POPUP_BROWSERS.with(|m| {
                if let Some(c) = m.borrow().get(&(hwnd.0 as isize)) {
                    let st = c.borrow();
                    layout_popup_webview(hwnd, &st);
                }
            });
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            POPUP_BROWSERS.with(|m| {
                if let Some(c) = m.borrow().get(&(hwnd.0 as isize)) {
                    let mut st = c.borrow_mut();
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
                        let pal = st.palette;
                        let th = POPUP_BROWSER_TITLE_HEIGHT;
                        let uh = POPUP_BROWSER_URL_HEIGHT;

                        st.d2d.fill_rect(&rt, RectF::new(0.0, 0.0, lw, lh), pal.page_bg);
                        st.d2d.fill_rect(&rt, RectF::new(0.0, 0.0, lw, th), pal.tabstrip_bg);
                        st.d2d.fill_rect(&rt, RectF::new(0.0, th, lw, uh), pal.toolbar_bg);
                        st.d2d.draw_line(&rt, 0.0, th + uh - 0.5, lw, th + uh - 0.5, pal.border, 1.0);

                        // Caption buttons
                        let bw = 42.0;
                        st.close_rect = RectF::new(lw - bw, 0.0, bw, th);
                        st.max_rect = RectF::new(lw - bw * 2.0, 0.0, bw, th);
                        st.min_rect = RectF::new(lw - bw * 3.0, 0.0, bw, th);

                        let is_max = IsZoomed(hwnd).as_bool();
                        for (idx, r, ic, is_c) in [
                            (1u8, st.min_rect, Icon::Minus, false),
                            (2u8, st.max_rect, if is_max { Icon::Restore } else { Icon::Maximize }, false),
                            (3u8, st.close_rect, Icon::Close, true),
                        ] {
                            let hov = st.hover_btn == idx;
                            if hov {
                                st.d2d.fill_rect(&rt, r, if is_c { pal.close_hover } else { pal.btn_hover });
                            }
                            let fg = if hov && is_c { rgb(255, 255, 255) } else { pal.text_secondary };
                            st.d2d.draw_icon(&rt, ic, r.cx(), r.cy(), 12.0, fg, pal.accent);
                        }

                        // Title row
                        st.d2d.draw_icon(&rt, Icon::BrandMark, 18.0, th * 0.5, 14.0, pal.text_primary, pal.accent);
                        let title_txt = if st.title.is_empty() { "Chrime" } else { &st.title };
                        st.d2d.draw_text(
                            &rt,
                            title_txt,
                            &st.d2d.font_tab_active,
                            RectF::new(32.0, 0.0, (st.min_rect.x - 40.0).max(20.0), th),
                            pal.text_primary,
                        );

                        // Read-only HTTPS origin/URL bar (just like Chrome OAuth popup!)
                        let url_bar = RectF::new(8.0, th + 3.0, (lw - 16.0).max(40.0), uh - 6.0);
                        st.d2d.fill_round_rect(&rt, url_bar, 6.0, pal.omnibox_bg);
                        st.d2d.stroke_round_rect(&rt, url_bar, 6.0, pal.border, 1.0);
                        st.d2d.draw_icon(
                            &rt,
                            if st.is_secure { Icon::Lock } else { Icon::AlertTriangle },
                            url_bar.x + 12.0,
                            url_bar.cy(),
                            12.0,
                            if st.is_secure { pal.positive } else { pal.accent },
                            pal.accent,
                        );
                        let url_display = if st.url.is_empty() { "Loading..." } else { &st.url };
                        st.d2d.draw_text(
                            &rt,
                            url_display,
                            &st.d2d.font_small,
                            RectF::new(url_bar.x + 24.0, url_bar.y, (url_bar.w - 32.0).max(20.0), url_bar.h),
                            pal.text_secondary,
                        );

                        if rt.EndDraw(None, None).is_err() {
                            st.rt = None;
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
            POPUP_BROWSERS.with(|m| {
                if let Some(cell) = m.borrow_mut().remove(&(hwnd.0 as isize)) {
                    if let Some(ctrl) = cell.borrow_mut().controller.take() {
                        let _ = ctrl.Close();
                    }
                }
            });
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Spawn a genuine Chrome-style Popup Browser Window (OAuth, Google Sign-In, Payment Popups)
/// sharing the exact same CoreWebView2Environment & preserving `window.opener` via `SetNewWindow`!
pub fn spawn_popup_browser_window(
    parent_hwnd: HWND,
    env: ICoreWebView2Environment,
    is_incognito: bool,
    d2d: Rc<D2dResources>,
    palette: ThemePalette,
    initial_url: String,
    req_w: u32,
    req_h: u32,
    args: ICoreWebView2NewWindowRequestedEventArgs,
    deferral: ICoreWebView2Deferral,
) {
    ensure_class();
    let scale = window_dpi_scale(parent_hwnd);
    let w = (req_w.clamp(380, 960) as f32 * scale).round() as i32;
    let h = ((req_h.clamp(480, 860) as f32 + POPUP_BROWSER_TITLE_HEIGHT + POPUP_BROWSER_URL_HEIGHT) * scale).round() as i32;

    let parent_rc = window_rect_px(parent_hwnd);
    let work = monitor_work_area(parent_hwnd);
    let mut x = parent_rc.left + ((parent_rc.right - parent_rc.left) - w) / 2;
    let mut y = parent_rc.top + ((parent_rc.bottom - parent_rc.top) - h) / 2;
    x = x.clamp(work.left + 16, (work.right - w - 16).max(work.left + 16));
    y = y.clamp(work.top + 16, (work.bottom - h - 16).max(work.top + 16));

    let class_w = to_wide(POPUP_BROWSER_CLASS);
    let title_w = to_wide("Chrime");
    let hinst = unsafe { GetModuleHandleW(None).unwrap_or_default() };
    let Ok(hwnd) = (unsafe {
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
    }) else {
        unsafe {
            let _ = args.SetHandled(false);
            let _ = deferral.Complete();
        }
        return;
    };

    apply_dwm_frame_style(hwnd, palette.is_dark, true);
    apply_embedded_window_icon(hwnd);
    let is_sec = initial_url.starts_with("https://") || initial_url.is_empty();
    POPUP_BROWSERS.with(|m| {
        m.borrow_mut().insert(
            hwnd.0 as isize,
            RefCell::new(PopupBrowserState {
                d2d,
                rt: None,
                controller: None,
                palette,
                title: "Sign in — Chrime".into(),
                url: initial_url,
                is_secure: is_sec,
                hover_btn: 0,
                tracking_mouse: false,
                min_rect: RectF::default(),
                max_rect: RectF::default(),
                close_rect: RectF::default(),
            }),
        );
    });
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
    }

    let hwnd_val = hwnd.0 as isize;
    let args_fallback = args.clone();
    let deferral_fallback = deferral.clone();
    let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
        move |_err, controller_opt| {
            let hwnd = HWND(hwnd_val as *mut _);
            if let Some(ctrl) = controller_opt {
                if let Ok(ctrl2) = ctrl.cast::<ICoreWebView2Controller2>() {
                    unsafe {
                        // Standard white HTML canvas so external login popups never render black-on-black
                        let _ = ctrl2.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR {
                            A: 255,
                            R: 255,
                            G: 255,
                            B: 255,
                        });
                    }
                }
                if let Ok(core) = unsafe { ctrl.CoreWebView2() } {
                    // Wire WindowCloseRequested -> close popup automatically after Google login succeeds!
                    let mut tok_close = 0i64;
                    let close_h = WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
                        unsafe {
                            let _ = PostMessageW(Some(HWND(hwnd_val as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0));
                        }
                        Ok(())
                    }));
                    let _ = unsafe { core.add_WindowCloseRequested(&close_h, &mut tok_close) };

                    // Keep popup title synced
                    let mut tok_title = 0i64;
                    let title_h = DocumentTitleChangedEventHandler::create(Box::new(move |sender, _| {
                        if let Some(wv) = sender {
                            let mut p = PWSTR::null();
                            if unsafe { wv.DocumentTitle(&mut p) }.is_ok() {
                                let t = unsafe { take_pwstr(p) };
                                POPUP_BROWSERS.with(|m| {
                                    if let Some(c) = m.borrow().get(&hwnd_val) {
                                        c.borrow_mut().title = t;
                                    }
                                });
                                unsafe {
                                    let _ = InvalidateRect(Some(HWND(hwnd_val as *mut _)), None, false);
                                }
                            }
                        }
                        Ok(())
                    }));
                    let _ = unsafe { core.add_DocumentTitleChanged(&title_h, &mut tok_title) };

                    // Keep read-only HTTPS origin bar synced
                    let mut tok_src = 0i64;
                    let src_h = SourceChangedEventHandler::create(Box::new(move |sender, _| {
                        if let Some(wv) = sender {
                            let mut p = PWSTR::null();
                            if unsafe { wv.Source(&mut p) }.is_ok() {
                                let u = unsafe { take_pwstr(p) };
                                POPUP_BROWSERS.with(|m| {
                                    if let Some(c) = m.borrow().get(&hwnd_val) {
                                        let mut st = c.borrow_mut();
                                        st.is_secure = u.starts_with("https://");
                                        st.url = u;
                                    }
                                });
                                unsafe {
                                    let _ = InvalidateRect(Some(HWND(hwnd_val as *mut _)), None, false);
                                }
                            }
                        }
                        Ok(())
                    }));
                    let _ = unsafe { core.add_SourceChanged(&src_h, &mut tok_src) };

                    // Hand this live ICoreWebView2 back to Chromium so window.opener & GSI postMessage work 100%!
                    unsafe {
                        let _ = args.SetNewWindow(&core);
                        let _ = args.SetHandled(true);
                    }
                }
                POPUP_BROWSERS.with(|m| {
                    if let Some(c) = m.borrow().get(&hwnd_val) {
                        let mut st = c.borrow_mut();
                        st.controller = Some(ctrl.clone());
                        layout_popup_webview(hwnd, &st);
                    }
                });
                unsafe {
                    let _ = ctrl.SetIsVisible(true);
                }
            }
            unsafe {
                let _ = deferral.Complete();
            }
            Ok(())
        },
    ));

    // Use CreateCoreWebView2ControllerWithOptions when available to preserve InPrivate/Profile state
    let started = if let Ok(env10) = env.cast::<ICoreWebView2Environment10>() {
        if let Ok(opts) = unsafe { env10.CreateCoreWebView2ControllerOptions() } {
            unsafe {
                let _ = opts.SetIsInPrivateModeEnabled(is_incognito);
                env10
                    .CreateCoreWebView2ControllerWithOptions(hwnd, &opts, &handler)
                    .is_ok()
            }
        } else {
            false
        }
    } else {
        false
    };
    if !started {
        let ok = unsafe { env.CreateCoreWebView2Controller(hwnd, &handler).is_ok() };
        if !ok {
            unsafe {
                let _ = args_fallback.SetHandled(false);
                let _ = deferral_fallback.Complete();
            }
        }
    }
}

pub fn update_all_popup_browser_themes(palette: ThemePalette) {
    POPUP_BROWSERS.with(|m| {
        for (&h_val, cell) in m.borrow().iter() {
            cell.borrow_mut().palette = palette;
            let hwnd = HWND(h_val as *mut _);
            apply_dwm_frame_style(hwnd, palette.is_dark, true);
            unsafe {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
        }
    });
}

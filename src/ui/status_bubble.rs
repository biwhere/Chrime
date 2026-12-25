use crate::theme::ThemePalette;
use crate::ui::d2d::{D2dResources, RectF};
use crate::win32_util::{
    apply_dwm_frame_style, client_size_px, monitor_work_area, to_wide, window_dpi_scale,
    window_rect_px,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use windows::core::{Interface, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Direct2D::{ID2D1HwndRenderTarget, ID2D1RenderTarget};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassExW, SetWindowPos, ShowWindow,
    CS_HREDRAW, CS_VREDRAW, HWND_TOP, SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_SHOWWINDOW, SW_HIDE,
    WM_ERASEBKGND, WM_PAINT, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
    WS_POPUP,
};

const STATUS_CLASS: &str = "ChrimeV2StatusBubble";

struct StatusState {
    d2d: Rc<D2dResources>,
    rt: Option<ID2D1HwndRenderTarget>,
    text: String,
    palette: ThemePalette,
    visible: bool,
}

thread_local! {
    static STATUS_MAP: RefCell<HashMap<isize, RefCell<StatusState>>> = RefCell::new(HashMap::new());
    static STATUS_REGISTERED: RefCell<bool> = const { RefCell::new(false) };
}

fn ensure_class() {
    STATUS_REGISTERED.with(|reg| {
        if *reg.borrow() {
            return;
        }
        let class_w = to_wide(STATUS_CLASS);
        let hinst = unsafe { GetModuleHandleW(None).unwrap_or_default() };
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(status_wnd_proc),
            hInstance: hinst.into(),
            lpszClassName: PCWSTR(class_w.as_ptr()),
            ..Default::default()
        };
        unsafe { RegisterClassExW(&wc) };
        *reg.borrow_mut() = true;
    });
}

unsafe extern "system" fn status_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            STATUS_MAP.with(|m| {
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
                        st.d2d.draw_text(
                            &rt,
                            &st.text,
                            &st.d2d.font_small,
                            RectF::new(8.0, 0.0, (lw - 16.0).max(4.0), lh),
                            st.palette.text_secondary,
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
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub struct StatusBubble {
    hwnd: HWND,
    owner: HWND,
}

impl StatusBubble {
    pub fn new(owner: HWND, d2d: Rc<D2dResources>, palette: ThemePalette) -> Option<Self> {
        ensure_class();
        let class_w = to_wide(STATUS_CLASS);
        let hinst = unsafe { GetModuleHandleW(None).unwrap_or_default() };
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
                PCWSTR(class_w.as_ptr()),
                PCWSTR::null(),
                WS_POPUP,
                0,
                0,
                200,
                22,
                Some(owner),
                None,
                Some(hinst.into()),
                None,
            )
            .ok()?
        };
        apply_dwm_frame_style(hwnd, palette.is_dark, false);
        STATUS_MAP.with(|m| {
            m.borrow_mut().insert(
                hwnd.0 as isize,
                RefCell::new(StatusState {
                    d2d,
                    rt: None,
                    text: String::new(),
                    palette,
                    visible: false,
                }),
            );
        });
        Some(Self { hwnd, owner })
    }

    pub fn set_theme(&self, palette: ThemePalette) {
        apply_dwm_frame_style(self.hwnd, palette.is_dark, false);
        STATUS_MAP.with(|m| {
            if let Some(cell) = m.borrow().get(&(self.hwnd.0 as isize)) {
                cell.borrow_mut().palette = palette;
            }
        });
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    pub fn update_text(&self, text: &str) {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            self.hide();
            return;
        }
        let scale = window_dpi_scale(self.owner);
        let owner_rc = window_rect_px(self.owner);
        let owner_w = ((owner_rc.right - owner_rc.left) as f32 / scale).max(200.0);
        let max_w = (owner_w * 0.55).clamp(160.0, 560.0);

        let mut desired_w = 240.0f32;
        STATUS_MAP.with(|m| {
            if let Some(cell) = m.borrow().get(&(self.hwnd.0 as isize)) {
                let mut st = cell.borrow_mut();
                desired_w = (st.d2d.measure_text_width(trimmed, &st.d2d.font_small) + 18.0)
                    .clamp(80.0, max_w);
                st.text = trimmed.to_string();
                st.visible = true;
            }
        });

        let pw = (desired_w * scale).round() as i32;
        let ph = (22.0 * scale).round() as i32;
        let x = owner_rc.left + (2.0 * scale) as i32;
        let y = owner_rc.bottom - ph - (2.0 * scale) as i32;
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOP),
                x,
                y,
                pw,
                ph,
                SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER,
            );
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    pub fn show_tooltip_at(&self, text: &str, screen_center_x_px: i32, screen_top_y_px: i32) {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            self.hide();
            return;
        }
        let scale = window_dpi_scale(self.owner);
        let mut desired_w = 140.0f32;
        STATUS_MAP.with(|m| {
            if let Some(cell) = m.borrow().get(&(self.hwnd.0 as isize)) {
                let mut st = cell.borrow_mut();
                desired_w = (st.d2d.measure_text_width(trimmed, &st.d2d.font_small) + 18.0)
                    .clamp(48.0, 340.0);
                st.text = trimmed.to_string();
                st.visible = true;
            }
        });
        let pw = (desired_w * scale).round() as i32;
        let ph = (24.0 * scale).round() as i32;
        let work = monitor_work_area(self.owner);
        let x = (screen_center_x_px - pw / 2).clamp(work.left + 6, (work.right - pw - 6).max(work.left + 6));
        let y = screen_top_y_px.clamp(work.top + 6, (work.bottom - ph - 6).max(work.top + 6));
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOP),
                x,
                y,
                pw,
                ph,
                SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER,
            );
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    pub fn hide(&self) {
        let was_visible = STATUS_MAP.with(|m| {
            if let Some(cell) = m.borrow().get(&(self.hwnd.0 as isize)) {
                let mut st = cell.borrow_mut();
                let v = st.visible;
                st.visible = false;
                st.text.clear();
                v
            } else {
                false
            }
        });
        if was_visible {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }
}

impl Drop for StatusBubble {
    fn drop(&mut self) {
        STATUS_MAP.with(|m| {
            m.borrow_mut().remove(&(self.hwnd.0 as isize));
        });
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

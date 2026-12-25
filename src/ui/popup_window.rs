use crate::omnibox_engine::{OmniboxSuggestion, SuggestionKind};
use crate::state::{DownloadEntry, ExtensionItem, GoogleAccount, TabGroup};
use crate::theme::{group_color_d2d, ThemePalette, GROUP_COLOR_NAMES};
use crate::ui::d2d::{D2dResources, Icon, RectF};
use crate::ui::textfield::TextField;
use crate::win32_util::{
    apply_dwm_frame_style, client_size_px, decode_bytes_to_d2d_bitmap, monitor_work_area, to_wide,
    window_dpi_scale,
};
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use windows::core::{Interface, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Direct2D::{ID2D1Bitmap, ID2D1HwndRenderTarget, ID2D1RenderTarget};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_CONTROL, VK_ESCAPE,
    VK_RETURN, VK_SHIFT,
};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW, KillTimer, LoadCursorW,
    PostMessageW, RegisterClassExW, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    CS_HREDRAW, CS_VREDRAW, GWL_EXSTYLE, HWND_TOP, IDC_ARROW, MA_NOACTIVATE, SWP_NOACTIVATE,
    SWP_NOOWNERZORDER, SWP_SHOWWINDOW, SW_HIDE, SW_SHOW, WM_ACTIVATE, WM_APP, WM_CHAR,
    WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_PAINT, WM_TIMER, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
};

pub const WM_APP_POPUP_ACTION: u32 = WM_APP + 101;
const POPUP_CLASS: &str = "ChrimeV2NativePopup";
const TIMER_CARET: usize = 91;

#[derive(Debug, Clone)]
pub enum PopupAction {
    Close,
    Navigate(String),
    DeleteHistoryItem(String),
    NewTab(Option<String>),
    NewWindow(bool), // incognito
    ToggleSidePanel,
    ToggleBookmarksBar,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    ToggleFullscreen,
    Print,
    OpenFind,
    ViewSource,
    OpenDevTools,
    ExitWindow,
    TabDuplicate(String),
    TabPin(String),
    TabMute(String),
    TabNewGroup(String),
    TabAddToGroup(String, Option<String>),
    TabReopenClosed,
    TabClose(String),
    TabCloseOthers(String),
    TabCloseRight(String),
    TabActivate(String),
    GroupSave { id: String, title: String, color: String },
    GroupToggle(String),
    GroupClose(String),
    BookmarkSave { id: String, title: String, url: String, folder: String },
    BookmarkDelete(String),
    FindQuery { text: String, forward: bool },
    FindClear,
    ToggleAdblock,
    ToggleDnt,
    CopyUrl(String),
    AddReadingList,
    DownloadOpen(String),
    DownloadShowFolder(String),
    ExtensionOpenPopup(String),
    ExtensionPin(String),
    ExtensionReload(String),
    ExtensionRemove(String),
    GoogleSignIn,
    GoogleSignOut,
    PermissionReply { origin: String, kind: String, allow: bool },
}

#[derive(Debug, Clone)]
pub struct TabSearchRow {
    pub id: String,
    pub title: String,
    pub display_url: String,
    pub active: bool,
}

#[derive(Debug, Clone)]
pub enum PopupContent {
    None,
    Omnibox {
        suggestions: Vec<OmniboxSuggestion>,
        selected_idx: i32,
    },
    MainMenu {
        zoom_pct: i32,
        show_bookmarks_bar: bool,
    },
    TabMenu {
        tab_id: String,
        is_pinned: bool,
        is_muted: bool,
        group_id: Option<String>,
        groups: Vec<TabGroup>,
    },
    GroupEditor {
        group: TabGroup,
    },
    BookmarkEditor {
        id: String,
        url: String,
        folder: String,
        folders: Vec<String>,
    },
    FindBar {
        match_info: String,
    },
    TabSearch {
        tabs: Vec<TabSearchRow>,
    },
    SiteInfo {
        host: String,
        url: String,
        is_secure: bool,
        blocked_count: u32,
        adblock_enabled: bool,
        do_not_track: bool,
    },
    Downloads {
        downloads: Vec<DownloadEntry>,
    },
    Extensions {
        extensions: Vec<ExtensionItem>,
    },
    ExtensionMenu {
        id: String,
        name: String,
        enabled: bool,
        has_popup: bool,
        can_reload: bool,
        builtin: bool,
        pinned: bool,
    },
    Profile {
        google_account: Option<GoogleAccount>,
        is_incognito: bool,
    },
    Zoom {
        zoom_pct: i32,
    },
    PermissionPrompt {
        origin: String,
        kind_label: String,
        kind_key: String,
    },
}

impl PopupContent {
    pub fn kind_name(&self) -> Option<&'static str> {
        match self {
            PopupContent::None => None,
            PopupContent::Omnibox { .. } => Some("omnibox"),
            PopupContent::MainMenu { .. } => Some("menu"),
            PopupContent::TabMenu { .. } => Some("tab_menu"),
            PopupContent::GroupEditor { .. } => Some("group_menu"),
            PopupContent::BookmarkEditor { .. } => Some("bookmark"),
            PopupContent::FindBar { .. } => Some("find"),
            PopupContent::TabSearch { .. } => Some("tab_search"),
            PopupContent::SiteInfo { .. } => Some("site_info"),
            PopupContent::Downloads { .. } => Some("downloads"),
            PopupContent::Extensions { .. } => Some("extensions"),
            PopupContent::ExtensionMenu { .. } => Some("ext_menu"),
            PopupContent::Profile { .. } => Some("profiles"),
            PopupContent::Zoom { .. } => Some("zoom"),
            PopupContent::PermissionPrompt { .. } => Some("permission"),
        }
    }

    pub fn is_non_activating(&self) -> bool {
        matches!(self, PopupContent::Omnibox { .. })
    }

    pub fn has_text_input(&self) -> bool {
        matches!(
            self,
            PopupContent::FindBar { .. }
                | PopupContent::TabSearch { .. }
                | PopupContent::BookmarkEditor { .. }
                | PopupContent::GroupEditor { .. }
        )
    }

    pub fn preferred_size(&self, custom_w: f32) -> (f32, f32) {
        match self {
            PopupContent::None => (200.0, 100.0),
            PopupContent::Omnibox { suggestions, .. } => {
                let n = suggestions.len().max(1);
                (custom_w.max(360.0), (n as f32 * 36.0 + 12.0).clamp(48.0, 304.0))
            }
            PopupContent::MainMenu { .. } => (284.0, 560.0),
            PopupContent::TabMenu { groups, group_id, .. } => {
                let rows = 9 + groups.len() + if group_id.is_some() { 1 } else { 0 };
                (236.0, (rows as f32 * 32.0 + 28.0).clamp(180.0, 420.0))
            }
            PopupContent::GroupEditor { .. } => (248.0, 212.0),
            PopupContent::BookmarkEditor { .. } => (320.0, 204.0),
            PopupContent::FindBar { .. } => (340.0, 48.0),
            PopupContent::TabSearch { .. } => (320.0, 360.0),
            PopupContent::SiteInfo { .. } => (304.0, 296.0),
            PopupContent::Downloads { downloads } => {
                let h = if downloads.is_empty() {
                    124.0
                } else {
                    (44.0 + downloads.len().min(6) as f32 * 52.0).clamp(140.0, 356.0)
                };
                (344.0, h)
            }
            PopupContent::Extensions { extensions } => {
                let h = if extensions.is_empty() {
                    124.0
                } else {
                    (44.0 + extensions.len().min(7) as f32 * 44.0).clamp(140.0, 356.0)
                };
                (312.0, h)
            }
            PopupContent::ExtensionMenu { can_reload, builtin, .. } => {
                // Header (30) + Open popup (30) + [Reload (30)] + Manage (30) + Pin/Unpin (30) + [sep(9) + Remove(30)] + padding(16)
                let mut h = 30.0 + 30.0 + 30.0 + 30.0 + 18.0;
                if *can_reload {
                    h += 30.0;
                }
                if !*builtin {
                    h += 9.0 + 30.0;
                }
                (218.0, h)
            }
            PopupContent::Profile { google_account, .. } => {
                if google_account.is_some() {
                    (268.0, 244.0)
                } else {
                    (268.0, 272.0)
                }
            }
            PopupContent::Zoom { .. } => (212.0, 104.0),
            PopupContent::PermissionPrompt { .. } => (320.0, 136.0),
        }
    }
}

struct ClickZone {
    rect: RectF,
    action: PopupAction,
    close_on_click: bool,
}

struct PopupState {
    owner: HWND,
    d2d: Rc<D2dResources>,
    rt: Option<ID2D1HwndRenderTarget>,
    palette: ThemePalette,
    content: PopupContent,
    visible: bool,
    no_activate: bool,
    tracking_mouse: bool,
    hover_x: f32,
    hover_y: f32,
    scroll_y: f32,
    max_scroll: f32,
    zones: Vec<ClickZone>,
    input: TextField,
    input_rect: RectF,
    selected_color: String,
    selected_folder_idx: usize,
    icon_cache: HashMap<String, ID2D1Bitmap>,
}

thread_local! {
    static POPUP_MAP: RefCell<HashMap<isize, RefCell<PopupState>>> = RefCell::new(HashMap::new());
    static POPUP_REGISTERED: RefCell<bool> = const { RefCell::new(false) };
    static ACTION_QUEUE: RefCell<HashMap<isize, VecDeque<PopupAction>>> = RefCell::new(HashMap::new());
}

pub fn drain_popup_actions(owner_hwnd: HWND) -> Vec<PopupAction> {
    ACTION_QUEUE.with(|q| {
        q.borrow_mut()
            .remove(&(owner_hwnd.0 as isize))
            .map(|d| d.into_iter().collect())
            .unwrap_or_default()
    })
}

fn emit_action(owner: HWND, action: PopupAction) {
    ACTION_QUEUE.with(|q| {
        q.borrow_mut()
            .entry(owner.0 as isize)
            .or_default()
            .push_back(action);
    });
    unsafe {
        let _ = PostMessageW(Some(owner), WM_APP_POPUP_ACTION, WPARAM(0), LPARAM(0));
    }
}

fn ensure_class() {
    POPUP_REGISTERED.with(|reg| {
        if *reg.borrow() {
            return;
        }
        let class_w = to_wide(POPUP_CLASS);
        let hinst = unsafe { GetModuleHandleW(None).unwrap_or_default() };
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(popup_wnd_proc),
            hInstance: hinst.into(),
            hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
            lpszClassName: PCWSTR(class_w.as_ptr()),
            ..Default::default()
        };
        unsafe { RegisterClassExW(&wc) };
        *reg.borrow_mut() = true;
    });
}

fn set_no_activate_style(hwnd: HWND, no_activate: bool) {
    unsafe {
        let cur = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let base = cur | (WS_EX_TOOLWINDOW.0 as isize);
        let next = if no_activate {
            base | (WS_EX_NOACTIVATE.0 as isize)
        } else {
            base & !(WS_EX_NOACTIVATE.0 as isize)
        };
        if next != cur {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next);
        }
    }
}

fn fmt_bytes(b: u64) -> String {
    if b < 1024 {
        format!("{} B", b)
    } else if b < 1048576 {
        format!("{:.1} KB", b as f64 / 1024.0)
    } else if b < 1073741824 {
        format!("{:.1} MB", b as f64 / 1048576.0)
    } else {
        format!("{:.2} GB", b as f64 / 1073741824.0)
    }
}

unsafe extern "system" fn popup_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_MOUSEACTIVATE => {
            let no_act = POPUP_MAP.with(|m| {
                m.borrow()
                    .get(&(hwnd.0 as isize))
                    .map(|c| c.borrow().no_activate)
                    .unwrap_or(true)
            });
            if no_act {
                return LRESULT(MA_NOACTIVATE as isize);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_ACTIVATE => {
            let active_state = (wparam.0 & 0xffff) as u32;
            if active_state == 0 {
                // Lost focus on an interactive popup -> close cleanly!
                let should_close = POPUP_MAP.with(|m| {
                    m.borrow()
                        .get(&(hwnd.0 as isize))
                        .map(|c| {
                            let s = c.borrow();
                            s.visible && !s.no_activate
                        })
                        .unwrap_or(false)
                });
                if should_close {
                    let owner = POPUP_MAP.with(|m| {
                        m.borrow()
                            .get(&(hwnd.0 as isize))
                            .map(|c| c.borrow().owner)
                            .unwrap_or_default()
                    });
                    emit_action(owner, PopupAction::Close);
                }
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == TIMER_CARET {
                let repaint = POPUP_MAP.with(|m| {
                    m.borrow()
                        .get(&(hwnd.0 as isize))
                        .map(|c| c.borrow_mut().input.tick_blink())
                        .unwrap_or(false)
                });
                if repaint {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) as i16) as f32;
            POPUP_MAP.with(|m| {
                if let Some(c) = m.borrow().get(&(hwnd.0 as isize)) {
                    let mut st = c.borrow_mut();
                    st.scroll_y = (st.scroll_y - delta * 0.35).clamp(0.0, st.max_scroll);
                }
            });
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let scale = window_dpi_scale(hwnd);
            let lx = (lparam.0 & 0xffff) as i16 as f32 / scale;
            let ly = ((lparam.0 >> 16) & 0xffff) as i16 as f32 / scale;
            POPUP_MAP.with(|m| {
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
                    st.hover_x = lx;
                    st.hover_y = ly;
                    if st.input.selecting {
                        let d2d = st.d2d.clone();
                        let ir = st.input_rect;
                        st.input.on_mouse_move(&d2d, &d2d.font_ui, ir, lx);
                    }
                }
            });
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            POPUP_MAP.with(|m| {
                if let Some(c) = m.borrow().get(&(hwnd.0 as isize)) {
                    let mut st = c.borrow_mut();
                    st.tracking_mouse = false;
                    st.hover_x = -999.0;
                    st.hover_y = -999.0;
                }
            });
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let scale = window_dpi_scale(hwnd);
            let lx = (lparam.0 & 0xffff) as i16 as f32 / scale;
            let ly = ((lparam.0 >> 16) & 0xffff) as i16 as f32 / scale;
            let shift = (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;

            let mut to_emit: Option<(HWND, PopupAction, bool)> = None;
            let mut local_handled = false;

            POPUP_MAP.with(|m| {
                if let Some(c) = m.borrow().get(&(hwnd.0 as isize)) {
                    let mut st = c.borrow_mut();
                    if st.content.has_text_input() && st.input_rect.contains(lx, ly) {
                        let d2d = st.d2d.clone();
                        let ir = st.input_rect;
                        st.input.on_mouse_down(&d2d, &d2d.font_ui, ir, lx, shift);
                        local_handled = true;
                        return;
                    }
                    // Check reverse order so inner buttons (like × delete history or Folder button) win over outer row!
                    let matched = st
                        .zones
                        .iter()
                        .rev()
                        .find(|z| z.rect.contains(lx, ly))
                        .map(|z| (z.action.clone(), z.close_on_click));
                    if let Some((mut action, close_on_click)) = matched {
                        // Handle local state transitions for Bookmark folder cycle / Group color swatch
                        match &mut action {
                            PopupAction::GroupSave { title, color, .. } => {
                                if title == "__USE_INPUT__" {
                                    *title = if st.input.text.trim().is_empty() {
                                        "Group".into()
                                    } else {
                                        st.input.text.trim().to_string()
                                    };
                                }
                                if color == "__USE_COLOR__" {
                                    *color = st.selected_color.clone();
                                } else {
                                    st.selected_color = color.clone();
                                }
                            }
                            PopupAction::BookmarkSave { title, folder, .. } => {
                                if title == "__CYCLE_FOLDER__" {
                                    if let PopupContent::BookmarkEditor { folders, .. } = &st.content {
                                        if !folders.is_empty() {
                                            st.selected_folder_idx = (st.selected_folder_idx + 1) % folders.len();
                                        }
                                    }
                                    local_handled = true;
                                    return;
                                }
                                *title = st.input.text.trim().to_string();
                                if let PopupContent::BookmarkEditor { folders, .. } = &st.content {
                                    if let Some(f) = folders.get(st.selected_folder_idx) {
                                        *folder = f.clone();
                                    }
                                }
                            }
                            PopupAction::FindQuery { text, .. } => {
                                *text = st.input.text.clone();
                            }
                            _ => {}
                        }
                        to_emit = Some((st.owner, action, close_on_click));
                    }
                }
            });

            if local_handled {
                let _ = InvalidateRect(Some(hwnd), None, false);
                return LRESULT(0);
            }
            if let Some((owner, act, close_after)) = to_emit {
                emit_action(owner, act);
                if close_after {
                    emit_action(owner, PopupAction::Close);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            POPUP_MAP.with(|m| {
                if let Some(c) = m.borrow().get(&(hwnd.0 as isize)) {
                    c.borrow_mut().input.on_mouse_up();
                }
            });
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            let ctrl = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
            let shift = (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;

            let mut to_emit: Vec<(HWND, PopupAction)> = Vec::new();
            let mut repaint = false;

            POPUP_MAP.with(|m| {
                if let Some(c) = m.borrow().get(&(hwnd.0 as isize)) {
                    let mut st = c.borrow_mut();
                    if vk == VK_ESCAPE.0 {
                        if matches!(st.content, PopupContent::FindBar { .. }) {
                            to_emit.push((st.owner, PopupAction::FindClear));
                        }
                        to_emit.push((st.owner, PopupAction::Close));
                        return;
                    }
                    if vk == VK_RETURN.0 && st.content.has_text_input() {
                        match &st.content {
                            PopupContent::FindBar { .. } => {
                                to_emit.push((
                                    st.owner,
                                    PopupAction::FindQuery {
                                        text: st.input.text.clone(),
                                        forward: !shift,
                                    },
                                ));
                            }
                            PopupContent::BookmarkEditor { id, url, folders, .. } => {
                                let f = folders
                                    .get(st.selected_folder_idx)
                                    .cloned()
                                    .unwrap_or_else(|| "Bookmarks Bar".into());
                                to_emit.push((
                                    st.owner,
                                    PopupAction::BookmarkSave {
                                        id: id.clone(),
                                        title: st.input.text.trim().to_string(),
                                        url: url.clone(),
                                        folder: f,
                                    },
                                ));
                                to_emit.push((st.owner, PopupAction::Close));
                            }
                            PopupContent::GroupEditor { group } => {
                                let t = if st.input.text.trim().is_empty() {
                                    "Group".into()
                                } else {
                                    st.input.text.trim().to_string()
                                };
                                to_emit.push((
                                    st.owner,
                                    PopupAction::GroupSave {
                                        id: group.id.clone(),
                                        title: t,
                                        color: st.selected_color.clone(),
                                    },
                                ));
                                to_emit.push((st.owner, PopupAction::Close));
                            }
                            PopupContent::TabSearch { tabs } => {
                                let ql = st.input.text.to_lowercase();
                                if let Some(first) = tabs.iter().find(|t| {
                                    ql.is_empty()
                                        || t.title.to_lowercase().contains(&ql)
                                        || t.display_url.to_lowercase().contains(&ql)
                                }) {
                                    to_emit.push((st.owner, PopupAction::TabActivate(first.id.clone())));
                                    to_emit.push((st.owner, PopupAction::Close));
                                }
                            }
                            _ => {}
                        }
                        return;
                    }
                    if st.content.has_text_input() {
                        let (handled, changed, _) = st.input.on_keydown(vk, ctrl, shift, hwnd);
                        if handled {
                            repaint = true;
                        }
                        if changed && matches!(st.content, PopupContent::FindBar { .. }) {
                            to_emit.push((
                                st.owner,
                                PopupAction::FindQuery {
                                    text: st.input.text.clone(),
                                    forward: true,
                                },
                            ));
                        }
                    }
                }
            });

            for (owner, act) in to_emit {
                emit_action(owner, act);
            }
            if repaint {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_CHAR => {
            if let Some(ch) = char::from_u32(wparam.0 as u32) {
                let mut find_emit: Option<(HWND, String)> = None;
                let mut repaint = false;
                POPUP_MAP.with(|m| {
                    if let Some(c) = m.borrow().get(&(hwnd.0 as isize)) {
                        let mut st = c.borrow_mut();
                        if st.content.has_text_input() {
                            let (changed, _) = st.input.on_char(ch);
                            if changed {
                                repaint = true;
                                if matches!(st.content, PopupContent::FindBar { .. }) {
                                    find_emit = Some((st.owner, st.input.text.clone()));
                                }
                            }
                        }
                    }
                });
                if let Some((owner, text)) = find_emit {
                    emit_action(owner, PopupAction::FindQuery { text, forward: true });
                }
                if repaint {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            POPUP_MAP.with(|m| {
                if let Some(c) = m.borrow().get(&(hwnd.0 as isize)) {
                    let mut st = c.borrow_mut();
                    paint_popup(hwnd, &mut st);
                }
            });
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn paint_popup(hwnd: HWND, st: &mut PopupState) {
    let (pw, ph) = client_size_px(hwnd);
    let scale = window_dpi_scale(hwnd);
    if st.rt.is_none() {
        st.rt = st.d2d.create_hwnd_target(hwnd, pw as u32, ph as u32, scale).ok();
        st.icon_cache.clear();
    }
    let Some(rt_hwnd) = st.rt.clone() else { return };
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
    let pal = st.palette;
    let d2d = st.d2d.clone();

    st.zones.clear();
    st.input_rect = RectF::default();
    st.max_scroll = 0.0;

    unsafe { rt.BeginDraw() };
    d2d.fill_rect(&rt, RectF::new(0.0, 0.0, lw, lh), pal.popup_bg);

    let hx = st.hover_x;
    let hy = st.hover_y;
    let scroll = st.scroll_y;
    let content = st.content.clone();

    match content {
        PopupContent::None => {}
        PopupContent::Omnibox { suggestions, selected_idx } => {
            let mut y = 6.0;
            if suggestions.is_empty() {
                d2d.draw_icon(&rt, Icon::Search, 24.0, y + 18.0, 14.0, pal.text_muted, pal.accent);
                d2d.draw_text(
                    &rt,
                    "Type a URL or search query",
                    &d2d.font_ui,
                    RectF::new(42.0, y, lw - 52.0, 36.0),
                    pal.text_muted,
                );
            } else {
                for (idx, it) in suggestions.iter().enumerate() {
                    let row = RectF::new(6.0, y, lw - 12.0, 36.0);
                    let is_sel = idx as i32 == selected_idx;
                    let is_hov = row.contains(hx, hy);
                    if is_sel || is_hov {
                        d2d.fill_round_rect(&rt, row, 7.0, pal.popup_hover);
                        if is_sel {
                            d2d.fill_round_rect(&rt, RectF::new(row.x, row.y + 7.0, 3.0, row.h - 14.0), 1.5, pal.accent);
                        }
                    }

                    let ic = match it.kind {
                        SuggestionKind::Search => Icon::Search,
                        SuggestionKind::Url => Icon::Globe,
                        SuggestionKind::History => Icon::History,
                        SuggestionKind::Bookmark => Icon::Star,
                        SuggestionKind::Calc => Icon::Sliders,
                        SuggestionKind::InternalPage => Icon::BrandMark,
                    };
                    let ic_col = if it.kind == SuggestionKind::Bookmark {
                        pal.accent
                    } else if is_sel {
                        pal.text_primary
                    } else {
                        pal.text_muted
                    };
                    d2d.draw_icon(&rt, ic, row.x + 18.0, row.cy(), 14.5, ic_col, pal.accent);

                    let right_pad = if it.history_id.is_some() { 34.0 } else { 12.0 };
                    let text_x = row.x + 38.0;
                    let avail = (row.right() - right_pad - text_x).max(40.0);
                    let title_fmt = if is_sel { &d2d.font_ui_med } else { &d2d.font_ui };
                    let title_w = d2d.measure_text_width(&it.title, title_fmt).min(avail * 0.56);
                    d2d.draw_text(
                        &rt,
                        &it.title,
                        title_fmt,
                        RectF::new(text_x, row.y, title_w + 4.0, row.h),
                        pal.text_primary,
                    );
                    if !it.subtitle.is_empty() && it.subtitle != it.title {
                        let sub_x = text_x + title_w + 8.0;
                        let sub_w = (row.right() - right_pad - sub_x).max(0.0);
                        if sub_w > 16.0 {
                            let sub_txt = format!("— {}", it.subtitle);
                            let sub_col = if matches!(it.kind, SuggestionKind::Url | SuggestionKind::History | SuggestionKind::Bookmark) {
                                pal.accent
                            } else {
                                pal.text_muted
                            };
                            d2d.draw_text(&rt, &sub_txt, &d2d.font_tab, RectF::new(sub_x, row.y, sub_w, row.h), sub_col);
                        }
                    }

                    st.zones.push(ClickZone {
                        rect: row,
                        action: PopupAction::Navigate(it.url.clone()),
                        close_on_click: true,
                    });

                    // Hover × remove history item button (just like Chrome!)
                    if let Some(hid) = &it.history_id {
                        if is_hov || is_sel {
                            let xr = RectF::new(row.right() - 28.0, row.cy() - 11.0, 22.0, 22.0);
                            if xr.contains(hx, hy) {
                                d2d.fill_round_rect(&rt, xr, 5.0, pal.btn_active);
                            }
                            d2d.draw_icon(&rt, Icon::Close, xr.cx(), xr.cy(), 11.0, pal.text_muted, pal.accent);
                            st.zones.push(ClickZone {
                                rect: xr,
                                action: PopupAction::DeleteHistoryItem(hid.clone()),
                                close_on_click: false,
                            });
                        }
                    }
                    y += 36.0;
                }
            }
        }
        PopupContent::MainMenu { zoom_pct, show_bookmarks_bar } => {
            let mut y = 8.0 - scroll;
            let push_item = |zones: &mut Vec<ClickZone>, y: &mut f32, icon: Icon, label: &str, kbd: &str, act: PopupAction, danger: bool| {
                let r = RectF::new(8.0, *y, lw - 16.0, 30.0);
                if r.bottom() > 0.0 && r.y < lh {
                    let hov = r.contains(hx, hy);
                    if hov {
                        d2d.fill_round_rect(&rt, r, 6.0, pal.popup_hover);
                    }
                    let col = if danger { pal.danger } else { pal.text_primary };
                    let icol = if danger { pal.danger } else { pal.text_muted };
                    d2d.draw_icon(&rt, icon, r.x + 15.0, r.cy(), 14.5, icol, pal.accent);
                    let kbd_w = if kbd.is_empty() { 0.0 } else { d2d.measure_text_width(kbd, &d2d.font_mono) + 14.0 };
                    d2d.draw_text(&rt, label, &d2d.font_ui, RectF::new(r.x + 34.0, r.y, (r.w - 42.0 - kbd_w).max(20.0), r.h), col);
                    if !kbd.is_empty() {
                        let kr = RectF::new(r.right() - kbd_w - 4.0, r.cy() - 9.0, kbd_w, 18.0);
                        d2d.fill_round_rect(&rt, kr, 4.0, pal.popup_raised);
                        d2d.stroke_round_rect(&rt, kr, 4.0, pal.border, 1.0);
                        d2d.draw_text_centered(&rt, kbd, &d2d.font_mono, kr, pal.text_muted);
                    }
                    let close_on_click = !matches!(act, PopupAction::OpenFind);
                    zones.push(ClickZone {
                        rect: r,
                        action: act,
                        close_on_click,
                    });
                }
                *y += 30.0;
            };
            let push_sep = |y: &mut f32| {
                if *y > 0.0 && *y < lh {
                    d2d.draw_line(&rt, 12.0, *y + 4.0, lw - 12.0, *y + 4.0, pal.border, 1.0);
                }
                *y += 9.0;
            };

            push_item(&mut st.zones, &mut y, Icon::Plus, "New tab", "Ctrl+T", PopupAction::NewTab(None), false);
            push_item(&mut st.zones, &mut y, Icon::WindowNew, "New window", "Ctrl+N", PopupAction::NewWindow(false), false);
            push_item(&mut st.zones, &mut y, Icon::Incognito, "New Incognito window", "Ctrl+Shift+N", PopupAction::NewWindow(true), false);
            push_sep(&mut y);
            push_item(&mut st.zones, &mut y, Icon::History, "History", "Ctrl+H", PopupAction::NewTab(Some("chrime://history".into())), false);
            push_item(&mut st.zones, &mut y, Icon::Download, "Downloads", "Ctrl+J", PopupAction::NewTab(Some("chrime://downloads".into())), false);
            push_item(&mut st.zones, &mut y, Icon::Bookmark, "Bookmarks", "Ctrl+Shift+O", PopupAction::NewTab(Some("chrime://bookmarks".into())), false);
            push_item(&mut st.zones, &mut y, Icon::BookOpen, "Reading list", "", PopupAction::NewTab(Some("chrime://reading".into())), false);
            push_item(&mut st.zones, &mut y, Icon::Layers, "Toggle side panel", "", PopupAction::ToggleSidePanel, false);
            push_item(
                &mut st.zones,
                &mut y,
                Icon::Bookmark,
                if show_bookmarks_bar { "Hide bookmarks bar" } else { "Show bookmarks bar" },
                "Ctrl+Shift+B",
                PopupAction::ToggleBookmarksBar,
                false,
            );
            push_item(&mut st.zones, &mut y, Icon::Key, "Password manager", "", PopupAction::NewTab(Some("chrime://passwords".into())), false);
            push_item(&mut st.zones, &mut y, Icon::Puzzle, "Extensions", "", PopupAction::NewTab(Some("chrime://extensions".into())), false);
            push_sep(&mut y);

            // Zoom inline row
            let zr = RectF::new(8.0, y, lw - 16.0, 32.0);
            if zr.bottom() > 0.0 && zr.y < lh {
                d2d.draw_icon(&rt, Icon::Search, zr.x + 15.0, zr.cy(), 14.5, pal.text_muted, pal.accent);
                d2d.draw_text(&rt, "Zoom", &d2d.font_ui, RectF::new(zr.x + 34.0, zr.y, 70.0, zr.h), pal.text_primary);
                let mut rx = zr.right() - 4.0;
                for (w, lbl, ic_opt, act, close) in [
                    (28.0, "", Some(Icon::Maximize), PopupAction::ToggleFullscreen, true),
                    (28.0, "+", None, PopupAction::ZoomIn, false),
                    (46.0, &format!("{}%", zoom_pct), None, PopupAction::ZoomReset, false),
                    (28.0, "-", None, PopupAction::ZoomOut, false),
                ] {
                    rx -= w;
                    let br = RectF::new(rx, zr.cy() - 12.0, w, 24.0);
                    d2d.fill_round_rect(&rt, br, 5.0, if br.contains(hx, hy) { pal.popup_hover } else { pal.popup_raised });
                    d2d.stroke_round_rect(&rt, br, 5.0, pal.border, 1.0);
                    if let Some(ic) = ic_opt {
                        d2d.draw_icon(&rt, ic, br.cx(), br.cy(), 12.0, pal.text_primary, pal.accent);
                    } else {
                        d2d.draw_text_centered(&rt, lbl, &d2d.font_mono, br, pal.text_primary);
                    }
                    st.zones.push(ClickZone { rect: br, action: act, close_on_click: close });
                    rx -= 4.0;
                }
            }
            y += 32.0;
            push_sep(&mut y);

            push_item(&mut st.zones, &mut y, Icon::Printer, "Print", "Ctrl+P", PopupAction::Print, false);
            push_item(&mut st.zones, &mut y, Icon::Search, "Find in page", "Ctrl+F", PopupAction::OpenFind, false);
            push_item(&mut st.zones, &mut y, Icon::Code, "View page source", "Ctrl+U", PopupAction::ViewSource, false);
            push_item(&mut st.zones, &mut y, Icon::Terminal, "DevTools", "F12", PopupAction::OpenDevTools, false);
            push_item(&mut st.zones, &mut y, Icon::Sliders, "Task manager", "Shift+Esc", PopupAction::NewTab(Some("chrime://tasks".into())), false);
            push_sep(&mut y);
            push_item(&mut st.zones, &mut y, Icon::Flask, "Experiments (Flags)", "", PopupAction::NewTab(Some("chrime://flags".into())), false);
            push_item(&mut st.zones, &mut y, Icon::Settings, "Settings", "", PopupAction::NewTab(Some("chrime://settings".into())), false);
            push_item(&mut st.zones, &mut y, Icon::Help, "Keyboard shortcuts", "", PopupAction::NewTab(Some("chrime://help".into())), false);
            push_item(&mut st.zones, &mut y, Icon::Info, "About Chrime", "", PopupAction::NewTab(Some("chrime://version".into())), false);
            push_sep(&mut y);
            push_item(&mut st.zones, &mut y, Icon::Power, "Exit", "", PopupAction::ExitWindow, true);

            let total_h = (y + scroll) + 8.0;
            st.max_scroll = (total_h - lh).max(0.0);
        }
        PopupContent::TabMenu { tab_id, is_pinned, is_muted, group_id, groups } => {
            let mut y = 8.0;
            let mut row_item = |y: &mut f32, icon: Icon, label: &str, act: PopupAction| {
                let r = RectF::new(8.0, *y, lw - 16.0, 30.0);
                if r.contains(hx, hy) {
                    d2d.fill_round_rect(&rt, r, 6.0, pal.popup_hover);
                }
                d2d.draw_icon(&rt, icon, r.x + 14.0, r.cy(), 14.0, pal.text_muted, pal.accent);
                d2d.draw_text(&rt, label, &d2d.font_ui, RectF::new(r.x + 32.0, r.y, r.w - 40.0, r.h), pal.text_primary);
                st.zones.push(ClickZone { rect: r, action: act, close_on_click: true });
                *y += 30.0;
            };
            row_item(&mut y, Icon::Plus, "New tab", PopupAction::NewTab(None));
            row_item(&mut y, Icon::Copy, "Duplicate", PopupAction::TabDuplicate(tab_id.clone()));
            row_item(&mut y, Icon::Pin, if is_pinned { "Unpin" } else { "Pin" }, PopupAction::TabPin(tab_id.clone()));
            row_item(&mut y, if is_muted { Icon::Volume } else { Icon::VolumeX }, if is_muted { "Unmute site" } else { "Mute site" }, PopupAction::TabMute(tab_id.clone()));
            row_item(&mut y, Icon::Layers, "Add to new group", PopupAction::TabNewGroup(tab_id.clone()));
            for g in &groups {
                row_item(&mut y, Icon::Layers, &format!("Move to {}", g.title), PopupAction::TabAddToGroup(tab_id.clone(), Some(g.id.clone())));
            }
            if group_id.is_some() {
                row_item(&mut y, Icon::RotateCcw, "Remove from group", PopupAction::TabAddToGroup(tab_id.clone(), None));
            }
            d2d.draw_line(&rt, 12.0, y + 4.0, lw - 12.0, y + 4.0, pal.border, 1.0);
            y += 9.0;
            row_item(&mut y, Icon::RotateCcw, "Reopen closed tab", PopupAction::TabReopenClosed);
            row_item(&mut y, Icon::Close, "Close", PopupAction::TabClose(tab_id.clone()));
            row_item(&mut y, Icon::Close, "Close other tabs", PopupAction::TabCloseOthers(tab_id.clone()));
            row_item(&mut y, Icon::Close, "Close tabs to the right", PopupAction::TabCloseRight(tab_id));
        }
        PopupContent::GroupEditor { group } => {
            let inp_wrap = RectF::new(12.0, 12.0, lw - 24.0, 32.0);
            d2d.fill_round_rect(&rt, inp_wrap, 6.0, pal.popup_raised);
            d2d.stroke_round_rect(&rt, inp_wrap, 6.0, pal.accent, 1.2);
            st.input_rect = RectF::new(inp_wrap.x + 8.0, inp_wrap.y, inp_wrap.w - 16.0, inp_wrap.h);
            st.input.render(&d2d, &rt, &d2d.font_ui, st.input_rect, &pal);

            let mut cx = 22.0;
            let cy = 62.0;
            for cname in GROUP_COLOR_NAMES {
                let cr = RectF::new(cx - 10.0, cy - 10.0, 20.0, 20.0);
                d2d.fill_circle(&rt, cx, cy, 8.0, group_color_d2d(cname));
                if st.selected_color == *cname {
                    d2d.stroke_circle(&rt, cx, cy, 10.0, pal.text_primary, 1.6);
                }
                st.zones.push(ClickZone {
                    rect: cr,
                    action: PopupAction::GroupSave {
                        id: group.id.clone(),
                        title: "__USE_INPUT__".into(),
                        color: (*cname).to_string(),
                    },
                    close_on_click: false,
                });
                cx += 25.0;
            }
            d2d.draw_line(&rt, 12.0, 82.0, lw - 12.0, 82.0, pal.border, 1.0);

            let mut y = 90.0;
            for (ic, lbl, act, danger) in [
                (Icon::Check, "Save group", PopupAction::GroupSave { id: group.id.clone(), title: "__USE_INPUT__".into(), color: "__USE_COLOR__".into() }, false),
                (Icon::Layers, if group.collapsed { "Expand group" } else { "Collapse group" }, PopupAction::GroupToggle(group.id.clone()), false),
                (Icon::Close, "Close group", PopupAction::GroupClose(group.id.clone()), true),
            ] {
                let r = RectF::new(8.0, y, lw - 16.0, 32.0);
                if r.contains(hx, hy) {
                    d2d.fill_round_rect(&rt, r, 6.0, pal.popup_hover);
                }
                let col = if danger { pal.danger } else { pal.text_primary };
                d2d.draw_icon(&rt, ic, r.x + 14.0, r.cy(), 14.0, if danger { pal.danger } else { pal.text_muted }, pal.accent);
                d2d.draw_text(&rt, lbl, &d2d.font_ui, RectF::new(r.x + 32.0, r.y, r.w - 40.0, r.h), col);
                st.zones.push(ClickZone { rect: r, action: act, close_on_click: true });
                y += 34.0;
            }
        }
        PopupContent::BookmarkEditor { id, url, folders, .. } => {
            d2d.draw_text(&rt, "Bookmark saved", &d2d.font_title, RectF::new(14.0, 12.0, lw - 28.0, 22.0), pal.text_primary);
            d2d.draw_text(&rt, "Name", &d2d.font_small, RectF::new(14.0, 40.0, lw - 28.0, 16.0), pal.text_muted);

            let inp_wrap = RectF::new(14.0, 58.0, lw - 28.0, 32.0);
            d2d.fill_round_rect(&rt, inp_wrap, 6.0, pal.popup_raised);
            d2d.stroke_round_rect(&rt, inp_wrap, 6.0, pal.accent, 1.2);
            st.input_rect = RectF::new(inp_wrap.x + 8.0, inp_wrap.y, inp_wrap.w - 16.0, inp_wrap.h);
            st.input.render(&d2d, &rt, &d2d.font_ui, st.input_rect, &pal);

            d2d.draw_text(&rt, "Folder (click to switch)", &d2d.font_small, RectF::new(14.0, 98.0, lw - 28.0, 16.0), pal.text_muted);
            let cur_folder = folders.get(st.selected_folder_idx).cloned().unwrap_or_else(|| "Bookmarks Bar".into());
            let fr = RectF::new(14.0, 116.0, lw - 28.0, 30.0);
            d2d.fill_round_rect(&rt, fr, 6.0, if fr.contains(hx, hy) { pal.popup_hover } else { pal.popup_raised });
            d2d.stroke_round_rect(&rt, fr, 6.0, pal.border, 1.0);
            d2d.draw_icon(&rt, Icon::Folder, fr.x + 14.0, fr.cy(), 13.5, pal.text_muted, pal.accent);
            d2d.draw_text(&rt, &cur_folder, &d2d.font_ui, RectF::new(fr.x + 30.0, fr.y, fr.w - 50.0, fr.h), pal.text_primary);
            d2d.draw_icon(&rt, Icon::ChevronDown, fr.right() - 14.0, fr.cy(), 13.0, pal.text_muted, pal.accent);
            st.zones.push(ClickZone {
                rect: fr,
                action: PopupAction::BookmarkSave {
                    id: id.clone(),
                    title: "__CYCLE_FOLDER__".into(),
                    url: url.clone(),
                    folder: cur_folder.clone(),
                },
                close_on_click: false,
            });

            // Footer buttons: Remove | Cancel | Done
            let rm_r = RectF::new(14.0, 160.0, 74.0, 28.0);
            d2d.fill_round_rect(&rt, rm_r, 6.0, if rm_r.contains(hx, hy) { pal.popup_hover } else { pal.popup_raised });
            d2d.stroke_round_rect(&rt, rm_r, 6.0, pal.border, 1.0);
            d2d.draw_text_centered(&rt, "Remove", &d2d.font_tab_active, rm_r, pal.danger);
            st.zones.push(ClickZone { rect: rm_r, action: PopupAction::BookmarkDelete(id.clone()), close_on_click: true });

            let done_r = RectF::new(lw - 78.0, 160.0, 64.0, 28.0);
            d2d.fill_round_rect(&rt, done_r, 6.0, pal.accent);
            d2d.draw_text_centered(&rt, "Done", &d2d.font_tab_active, done_r, pal.accent_fg);
            st.zones.push(ClickZone {
                rect: done_r,
                action: PopupAction::BookmarkSave { id, title: String::new(), url, folder: cur_folder },
                close_on_click: true,
            });

            let cancel_r = RectF::new(done_r.x - 72.0, 160.0, 64.0, 28.0);
            d2d.fill_round_rect(&rt, cancel_r, 6.0, if cancel_r.contains(hx, hy) { pal.popup_hover } else { pal.popup_raised });
            d2d.stroke_round_rect(&rt, cancel_r, 6.0, pal.border, 1.0);
            d2d.draw_text_centered(&rt, "Cancel", &d2d.font_tab_active, cancel_r, pal.text_primary);
            st.zones.push(ClickZone { rect: cancel_r, action: PopupAction::Close, close_on_click: true });
        }
        PopupContent::FindBar { match_info } => {
            let inp_wrap = RectF::new(8.0, 8.0, lw - 116.0, 32.0);
            d2d.fill_round_rect(&rt, inp_wrap, 6.0, pal.popup_raised);
            d2d.stroke_round_rect(&rt, inp_wrap, 6.0, pal.accent, 1.2);
            let cnt_w = if match_info.is_empty() { 0.0 } else { 42.0 };
            st.input_rect = RectF::new(inp_wrap.x + 8.0, inp_wrap.y, (inp_wrap.w - 14.0 - cnt_w).max(20.0), inp_wrap.h);
            st.input.render(&d2d, &rt, &d2d.font_ui, st.input_rect, &pal);
            if !match_info.is_empty() {
                d2d.draw_text_right(&rt, &match_info, &d2d.font_mono, RectF::new(inp_wrap.right() - cnt_w - 6.0, inp_wrap.y, cnt_w, inp_wrap.h), pal.text_muted);
            }

            let mut bx = inp_wrap.right() + 6.0;
            for (ic, act, close) in [
                (Icon::ChevronUp, PopupAction::FindQuery { text: String::new(), forward: false }, false),
                (Icon::ChevronDown, PopupAction::FindQuery { text: String::new(), forward: true }, false),
                (Icon::Close, PopupAction::FindClear, true),
            ] {
                let r = RectF::new(bx, 10.0, 28.0, 28.0);
                d2d.fill_round_rect(&rt, r, 6.0, if r.contains(hx, hy) { pal.popup_hover } else { pal.popup_raised });
                d2d.stroke_round_rect(&rt, r, 6.0, pal.border, 1.0);
                d2d.draw_icon(&rt, ic, r.cx(), r.cy(), 13.0, pal.text_primary, pal.accent);
                st.zones.push(ClickZone { rect: r, action: act, close_on_click: close });
                bx += 32.0;
            }
        }
        PopupContent::TabSearch { tabs } => {
            let inp_wrap = RectF::new(10.0, 10.0, lw - 20.0, 32.0);
            d2d.fill_round_rect(&rt, inp_wrap, 6.0, pal.popup_raised);
            d2d.stroke_round_rect(&rt, inp_wrap, 6.0, pal.accent, 1.2);
            st.input_rect = RectF::new(inp_wrap.x + 10.0, inp_wrap.y, inp_wrap.w - 20.0, inp_wrap.h);
            st.input.render(&d2d, &rt, &d2d.font_ui, st.input_rect, &pal);

            let ql = st.input.text.to_lowercase();
            let filtered: Vec<&TabSearchRow> = tabs
                .iter()
                .filter(|t| {
                    ql.is_empty()
                        || t.title.to_lowercase().contains(&ql)
                        || t.display_url.to_lowercase().contains(&ql)
                })
                .collect();

            let mut y = 50.0 - scroll;
            if filtered.is_empty() {
                d2d.draw_text_centered(&rt, "No matching tabs", &d2d.font_ui, RectF::new(10.0, 80.0, lw - 20.0, 30.0), pal.text_muted);
            } else {
                for t in &filtered {
                    let r = RectF::new(8.0, y, lw - 16.0, 44.0);
                    if r.bottom() > 46.0 && r.y < lh {
                        if r.contains(hx, hy) {
                            d2d.fill_round_rect(&rt, r, 6.0, pal.popup_hover);
                        }
                        d2d.draw_icon(
                            &rt,
                            if t.active { Icon::ArrowRight } else { Icon::Globe },
                            r.x + 16.0,
                            r.cy(),
                            14.0,
                            if t.active { pal.accent } else { pal.text_muted },
                            pal.accent,
                        );
                        d2d.draw_text_top_left(&rt, &t.title, &d2d.font_ui_med, RectF::new(r.x + 34.0, r.y + 5.0, r.w - 44.0, 18.0), pal.text_primary);
                        d2d.draw_text_top_left(&rt, &t.display_url, &d2d.font_small, RectF::new(r.x + 34.0, r.y + 23.0, r.w - 44.0, 16.0), pal.text_muted);
                        st.zones.push(ClickZone { rect: r, action: PopupAction::TabActivate(t.id.clone()), close_on_click: true });
                    }
                    y += 46.0;
                }
            }
            st.max_scroll = ((y + scroll) + 8.0 - lh).max(0.0);
        }
        PopupContent::SiteInfo { host, url, is_secure, blocked_count, adblock_enabled, do_not_track } => {
            d2d.draw_text(&rt, &host, &d2d.font_title, RectF::new(14.0, 10.0, lw - 28.0, 22.0), pal.text_primary);
            d2d.draw_icon(
                &rt,
                if is_secure { Icon::Lock } else { Icon::AlertTriangle },
                24.0,
                52.0,
                15.0,
                if is_secure { pal.positive } else { pal.accent },
                pal.accent,
            );
            d2d.draw_text_top_left(
                &rt,
                if is_secure { "Connection is secure" } else { "Connection is not secure" },
                &d2d.font_ui_med,
                RectF::new(40.0, 38.0, lw - 52.0, 18.0),
                pal.text_primary,
            );
            d2d.draw_text_top_left(&rt, &url, &d2d.font_small, RectF::new(40.0, 56.0, lw - 52.0, 16.0), pal.text_muted);
            d2d.draw_line(&rt, 12.0, 80.0, lw - 12.0, 80.0, pal.border, 1.0);

            // Toggle helper
            let mut draw_toggle_row = |y: f32, ic: Icon, title: &str, sub: &str, on: bool, act: PopupAction| {
                d2d.draw_icon(&rt, ic, 24.0, y + 18.0, 15.0, pal.text_muted, pal.accent);
                d2d.draw_text_top_left(&rt, title, &d2d.font_ui, RectF::new(40.0, y + 4.0, lw - 102.0, 18.0), pal.text_primary);
                if !sub.is_empty() {
                    d2d.draw_text_top_left(&rt, sub, &d2d.font_small, RectF::new(40.0, y + 21.0, lw - 102.0, 15.0), pal.text_muted);
                }
                let tr = RectF::new(lw - 48.0, y + 9.0, 34.0, 18.0);
                d2d.fill_round_rect(&rt, tr, 9.0, if on { pal.accent } else { pal.popup_raised });
                d2d.stroke_round_rect(&rt, tr, 9.0, if on { pal.accent } else { pal.border_strong }, 1.0);
                let kx = if on { tr.right() - 9.0 } else { tr.x + 9.0 };
                d2d.fill_circle(&rt, kx, tr.cy(), 6.0, if on { pal.accent_fg } else { pal.text_secondary });
                st.zones.push(ClickZone { rect: tr, action: act, close_on_click: false });
            };
            draw_toggle_row(88.0, Icon::Shield, "Chrime Shield", &format!("{} trackers blocked", blocked_count), adblock_enabled, PopupAction::ToggleAdblock);
            draw_toggle_row(130.0, Icon::Info, "Do Not Track", "Send DNT header", do_not_track, PopupAction::ToggleDnt);
            d2d.draw_line(&rt, 12.0, 174.0, lw - 12.0, 174.0, pal.border, 1.0);

            let mut y = 182.0;
            for (ic, lbl, act) in [
                (Icon::Copy, "Copy URL", PopupAction::CopyUrl(url)),
                (Icon::BookOpen, "Save to reading list", PopupAction::AddReadingList),
                (Icon::Settings, "Site settings", PopupAction::NewTab(Some("chrime://settings".into()))),
            ] {
                let r = RectF::new(8.0, y, lw - 16.0, 32.0);
                if r.contains(hx, hy) {
                    d2d.fill_round_rect(&rt, r, 6.0, pal.popup_hover);
                }
                d2d.draw_icon(&rt, ic, r.x + 16.0, r.cy(), 14.5, pal.text_muted, pal.accent);
                d2d.draw_text(&rt, lbl, &d2d.font_ui, RectF::new(r.x + 34.0, r.y, r.w - 42.0, r.h), pal.text_primary);
                st.zones.push(ClickZone { rect: r, action: act, close_on_click: true });
                y += 34.0;
            }
        }
        PopupContent::Downloads { downloads } => {
            d2d.draw_text(&rt, "Recent downloads", &d2d.font_tab_active, RectF::new(14.0, 10.0, 180.0, 24.0), pal.text_muted);
            let all_r = RectF::new(lw - 74.0, 10.0, 62.0, 24.0);
            d2d.draw_text_right(&rt, "View all", &d2d.font_tab_active, all_r, pal.accent);
            st.zones.push(ClickZone {
                rect: all_r,
                action: PopupAction::NewTab(Some("chrime://downloads".into())),
                close_on_click: true,
            });
            d2d.draw_line(&rt, 12.0, 38.0, lw - 12.0, 38.0, pal.border, 1.0);

            if downloads.is_empty() {
                d2d.draw_text_centered(&rt, "No downloads yet", &d2d.font_ui, RectF::new(12.0, 56.0, lw - 24.0, 40.0), pal.text_muted);
            } else {
                let mut y = 44.0;
                for dl in downloads.iter().take(6) {
                    let r = RectF::new(8.0, y, lw - 16.0, 48.0);
                    if r.contains(hx, hy) {
                        d2d.fill_round_rect(&rt, r, 6.0, pal.popup_hover);
                    }
                    d2d.draw_icon(&rt, Icon::Download, r.x + 16.0, r.cy(), 14.5, pal.text_muted, pal.accent);
                    let pct = if dl.total_bytes > 0 {
                        (dl.received_bytes as f32 / dl.total_bytes as f32).clamp(0.0, 1.0)
                    } else if dl.state == "completed" {
                        1.0
                    } else {
                        0.0
                    };
                    let sub = if dl.state == "completed" {
                        format!("Done · {}", fmt_bytes(dl.received_bytes.max(dl.total_bytes)))
                    } else if dl.state == "in_progress" {
                        format!("{}% · {}", (pct * 100.0) as u32, fmt_bytes(dl.received_bytes))
                    } else {
                        dl.state.clone()
                    };
                    d2d.draw_text_top_left(&rt, &dl.filename, &d2d.font_ui_med, RectF::new(r.x + 34.0, r.y + 5.0, r.w - 102.0, 18.0), pal.text_primary);
                    d2d.draw_text_top_left(&rt, &sub, &d2d.font_small, RectF::new(r.x + 34.0, r.y + 24.0, r.w - 102.0, 15.0), pal.text_muted);
                    if dl.state == "in_progress" {
                        let bar = RectF::new(r.x + 34.0, r.bottom() - 5.0, r.w - 106.0, 3.0);
                        d2d.fill_round_rect(&rt, bar, 1.5, pal.popup_raised);
                        d2d.fill_round_rect(&rt, RectF::new(bar.x, bar.y, (bar.w * pct).max(4.0), bar.h), 1.5, pal.accent);
                    }
                    st.zones.push(ClickZone { rect: r, action: PopupAction::DownloadOpen(dl.id.clone()), close_on_click: true });

                    let fr = RectF::new(r.right() - 58.0, r.cy() - 12.0, 52.0, 24.0);
                    d2d.fill_round_rect(&rt, fr, 5.0, if fr.contains(hx, hy) { pal.btn_active } else { pal.popup_raised });
                    d2d.stroke_round_rect(&rt, fr, 5.0, pal.border, 1.0);
                    d2d.draw_text_centered(&rt, "Folder", &d2d.font_small, fr, pal.text_primary);
                    st.zones.push(ClickZone { rect: fr, action: PopupAction::DownloadShowFolder(dl.id.clone()), close_on_click: true });
                    y += 50.0;
                }
            }
        }
        PopupContent::Extensions { extensions } => {
            d2d.draw_text(&rt, "Extensions", &d2d.font_tab_active, RectF::new(14.0, 10.0, 160.0, 24.0), pal.text_muted);
            let m_r = RectF::new(lw - 74.0, 10.0, 62.0, 24.0);
            d2d.draw_text_right(&rt, "Manage", &d2d.font_tab_active, m_r, pal.accent);
            st.zones.push(ClickZone {
                rect: m_r,
                action: PopupAction::NewTab(Some("chrime://extensions".into())),
                close_on_click: true,
            });
            d2d.draw_line(&rt, 12.0, 38.0, lw - 12.0, 38.0, pal.border, 1.0);

            if extensions.is_empty() {
                d2d.draw_text_centered(&rt, "No extensions installed", &d2d.font_ui, RectF::new(12.0, 56.0, lw - 24.0, 40.0), pal.text_muted);
            } else {
                let mut y = 44.0 - scroll;
                for ex in &extensions {
                    let r = RectF::new(8.0, y, lw - 16.0, 42.0);
                    if r.bottom() > 38.0 && r.y < lh {
                        let pr = RectF::new(r.right() - 30.0, r.cy() - 12.0, 24.0, 24.0);
                        let row_hov = r.contains(hx, hy) && !pr.contains(hx, hy);
                        if row_hov {
                            d2d.fill_round_rect(&rt, r, 6.0, pal.popup_hover);
                        }

                        // Render real extension icon if available, else fallback vector icon
                        let mut drew_bmp = false;
                        if let Some(bytes) = &ex.action_icon_png {
                            if !bytes.is_empty() {
                                let head = bytes.get(0..4).unwrap_or(&[]);
                                let key = format!("pext:{}:{}:{:?}", ex.id, bytes.len(), head);
                                if !st.icon_cache.contains_key(&key) {
                                    if let Some(wic) = &d2d.wic {
                                        if let Some(bmp) = decode_bytes_to_d2d_bitmap(wic, &rt, bytes) {
                                            if st.icon_cache.len() > 64 {
                                                st.icon_cache.clear();
                                            }
                                            st.icon_cache.insert(key.clone(), bmp);
                                        }
                                    }
                                }
                                if let Some(bmp) = st.icon_cache.get(&key) {
                                    let dst = RectF::new(r.x + 7.0, r.cy() - 9.0, 18.0, 18.0).to_d2d();
                                    unsafe {
                                        rt.DrawBitmap(
                                            bmp,
                                            Some(&dst),
                                            if ex.enabled { 1.0 } else { 0.42 },
                                            windows::Win32::Graphics::Direct2D::D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                                            None,
                                        );
                                    }
                                    drew_bmp = true;
                                }
                            }
                        }
                        if !drew_bmp {
                            let ic = match ex.icon.as_str() {
                                "shield" => Icon::Shield,
                                "moon" => Icon::Moon,
                                "copy" => Icon::Copy,
                                "video" => Icon::Video,
                                _ => Icon::Puzzle,
                            };
                            let mut icol = pal.text_muted;
                            if !ex.enabled {
                                icol.a = 0.45;
                            }
                            d2d.draw_icon(&rt, ic, r.x + 16.0, r.cy(), 15.0, icol, pal.accent);
                        }

                        let title_col = if ex.enabled { pal.text_primary } else { pal.text_muted };
                        d2d.draw_text_top_left(&rt, &ex.name, &d2d.font_ui_med, RectF::new(r.x + 34.0, r.y + 4.0, r.w - 72.0, 18.0), title_col);
                        let sub = if !ex.enabled {
                            format!("Disabled · v{}", ex.version)
                        } else if !ex.badge_text.is_empty() {
                            format!("{} · v{}", ex.badge_text, ex.version)
                        } else {
                            format!("Enabled · v{}", ex.version)
                        };
                        d2d.draw_text_top_left(&rt, &sub, &d2d.font_small, RectF::new(r.x + 34.0, r.y + 22.0, r.w - 72.0, 15.0), pal.text_muted);

                        // Clicking the row opens the extension popup (or Manage page if disabled)
                        st.zones.push(ClickZone {
                            rect: r,
                            action: if ex.enabled {
                                PopupAction::ExtensionOpenPopup(ex.id.clone())
                            } else {
                                PopupAction::NewTab(Some("chrime://extensions".into()))
                            },
                            close_on_click: true,
                        });

                        // Pin button on right (takes priority over row zone because zones are hit-tested in reverse)
                        d2d.fill_round_rect(&rt, pr, 5.0, if pr.contains(hx, hy) { pal.btn_active } else { pal.popup_raised });
                        d2d.stroke_round_rect(&rt, pr, 5.0, pal.border, 1.0);
                        d2d.draw_icon(&rt, Icon::Pin, pr.cx(), pr.cy(), 12.0, if ex.pinned { pal.accent } else { pal.text_muted }, pal.accent);
                        st.zones.push(ClickZone { rect: pr, action: PopupAction::ExtensionPin(ex.id.clone()), close_on_click: false });
                    }
                    y += 44.0;
                }
                st.max_scroll = ((y + scroll) + 8.0 - lh).max(0.0);
            }
        }
        PopupContent::ExtensionMenu { id, name, enabled, has_popup, can_reload, builtin, pinned } => {
            d2d.draw_text(&rt, &name, &d2d.font_tab_active, RectF::new(14.0, 8.0, lw - 28.0, 22.0), pal.text_muted);
            d2d.draw_line(&rt, 10.0, 32.0, lw - 10.0, 32.0, pal.border, 1.0);

            let mut y = 38.0;
            let mut push_row = |y: &mut f32, icon: Icon, label: &str, act: Option<PopupAction>, danger: bool| {
                let r = RectF::new(8.0, *y, lw - 16.0, 30.0);
                let interactive = act.is_some();
                if interactive && r.contains(hx, hy) {
                    d2d.fill_round_rect(&rt, r, 6.0, pal.popup_hover);
                }
                let col = if !interactive {
                    let mut c = pal.text_muted;
                    c.a = 0.5;
                    c
                } else if danger {
                    pal.danger
                } else {
                    pal.text_primary
                };
                let icol = if !interactive {
                    let mut c = pal.text_muted;
                    c.a = 0.45;
                    c
                } else if danger {
                    pal.danger
                } else {
                    pal.text_muted
                };
                d2d.draw_icon(&rt, icon, r.x + 14.0, r.cy(), 14.0, icol, pal.accent);
                d2d.draw_text(&rt, label, &d2d.font_ui, RectF::new(r.x + 32.0, r.y, r.w - 40.0, r.h), col);
                if let Some(a) = act {
                    st.zones.push(ClickZone { rect: r, action: a, close_on_click: true });
                }
                *y += 30.0;
            };

            let open_lbl = if !enabled {
                "Open popup (Disabled)"
            } else if has_popup {
                "Open popup"
            } else {
                "Run extension"
            };
            push_row(
                &mut y,
                Icon::ArrowRight,
                open_lbl,
                if enabled { Some(PopupAction::ExtensionOpenPopup(id.clone())) } else { None },
                false,
            );
            if can_reload {
                push_row(&mut y, Icon::Reload, "Reload extension", Some(PopupAction::ExtensionReload(id.clone())), false);
            }
            push_row(
                &mut y,
                Icon::Settings,
                "Manage extension",
                Some(PopupAction::NewTab(Some("chrime://extensions".into()))),
                false,
            );
            push_row(
                &mut y,
                Icon::Pin,
                if pinned { "Unpin" } else { "Pin to toolbar" },
                Some(PopupAction::ExtensionPin(id.clone())),
                false,
            );
            if !builtin {
                d2d.draw_line(&rt, 12.0, y + 4.0, lw - 12.0, y + 4.0, pal.border, 1.0);
                y += 9.0;
                push_row(&mut y, Icon::Close, "Remove", Some(PopupAction::ExtensionRemove(id)), true);
            }
        }
        PopupContent::Profile { google_account, is_incognito } => {
            if let Some(ga) = google_account.filter(|_| !is_incognito) {
                let av = RectF::new(16.0, 16.0, 36.0, 36.0);
                d2d.fill_round_rect(&rt, av, 8.0, pal.accent);
                let init = ga.name.chars().next().or_else(|| ga.email.chars().next()).unwrap_or('G').to_uppercase().to_string();
                d2d.draw_text_centered(&rt, &init, &d2d.font_title, av, pal.accent_fg);
                d2d.draw_text_top_left(&rt, if ga.name.is_empty() { "Google Account" } else { &ga.name }, &d2d.font_title, RectF::new(62.0, 16.0, lw - 76.0, 20.0), pal.text_primary);
                d2d.draw_text_top_left(&rt, &ga.email, &d2d.font_small, RectF::new(62.0, 36.0, lw - 76.0, 16.0), pal.text_muted);
                d2d.draw_line(&rt, 12.0, 64.0, lw - 12.0, 64.0, pal.border, 1.0);

                let mut y = 72.0;
                for (ic, lbl, act, danger) in [
                    (Icon::User, "Manage Google Account", PopupAction::NewTab(Some("https://myaccount.google.com/".into())), false),
                    (Icon::Key, "Password manager", PopupAction::NewTab(Some("chrime://passwords".into())), false),
                    (Icon::Incognito, "New Incognito window", PopupAction::NewWindow(true), false),
                    (Icon::Power, "Sign out", PopupAction::GoogleSignOut, true),
                ] {
                    let r = RectF::new(8.0, y, lw - 16.0, 34.0);
                    if r.contains(hx, hy) {
                        d2d.fill_round_rect(&rt, r, 6.0, pal.popup_hover);
                    }
                    d2d.draw_icon(&rt, ic, r.x + 16.0, r.cy(), 14.5, if danger { pal.danger } else { pal.text_muted }, pal.accent);
                    d2d.draw_text(&rt, lbl, &d2d.font_ui, RectF::new(r.x + 34.0, r.y, r.w - 42.0, r.h), if danger { pal.danger } else { pal.text_primary });
                    st.zones.push(ClickZone { rect: r, action: act, close_on_click: true });
                    y += 38.0;
                }
            } else {
                let badge = RectF::new(lw * 0.5 - 20.0, 16.0, 40.0, 40.0);
                d2d.fill_round_rect(&rt, badge, 10.0, pal.popup_raised);
                d2d.stroke_round_rect(&rt, badge, 10.0, pal.border, 1.0);
                d2d.draw_icon(&rt, if is_incognito { Icon::Incognito } else { Icon::User }, badge.cx(), badge.cy(), 18.0, pal.text_muted, pal.accent);

                d2d.draw_text_centered(
                    &rt,
                    if is_incognito { "Incognito mode" } else { "Not signed in" },
                    &d2d.font_title,
                    RectF::new(14.0, 64.0, lw - 28.0, 20.0),
                    pal.text_primary,
                );
                d2d.draw_text_centered(
                    &rt,
                    "Sign in with Google to sync profile",
                    &d2d.font_small,
                    RectF::new(14.0, 86.0, lw - 28.0, 18.0),
                    pal.text_muted,
                );

                let btn = RectF::new(16.0, 114.0, lw - 32.0, 32.0);
                d2d.fill_round_rect(&rt, btn, 7.0, pal.accent);
                d2d.draw_text_centered(&rt, "Sign in with Google", &d2d.font_ui_med, btn, pal.accent_fg);
                st.zones.push(ClickZone { rect: btn, action: PopupAction::GoogleSignIn, close_on_click: true });

                d2d.draw_line(&rt, 12.0, 158.0, lw - 12.0, 158.0, pal.border, 1.0);
                let mut y = 166.0;
                for (ic, lbl, act) in [
                    (Icon::Key, "Password manager", PopupAction::NewTab(Some("chrime://passwords".into()))),
                    (Icon::Incognito, "New Incognito window", PopupAction::NewWindow(true)),
                ] {
                    let r = RectF::new(8.0, y, lw - 16.0, 34.0);
                    if r.contains(hx, hy) {
                        d2d.fill_round_rect(&rt, r, 6.0, pal.popup_hover);
                    }
                    d2d.draw_icon(&rt, ic, r.x + 16.0, r.cy(), 14.5, pal.text_muted, pal.accent);
                    d2d.draw_text(&rt, lbl, &d2d.font_ui, RectF::new(r.x + 34.0, r.y, r.w - 42.0, r.h), pal.text_primary);
                    st.zones.push(ClickZone { rect: r, action: act, close_on_click: true });
                    y += 38.0;
                }
            }
        }
        PopupContent::Zoom { zoom_pct } => {
            let row_y = 16.0;
            let minus_r = RectF::new(26.0, row_y, 34.0, 28.0);
            let pct_r = RectF::new(68.0, row_y, 76.0, 28.0);
            let plus_r = RectF::new(152.0, row_y, 34.0, 28.0);
            for (r, lbl, act) in [
                (minus_r, "-", PopupAction::ZoomOut),
                (plus_r, "+", PopupAction::ZoomIn),
            ] {
                d2d.fill_round_rect(&rt, r, 6.0, if r.contains(hx, hy) { pal.popup_hover } else { pal.popup_raised });
                d2d.stroke_round_rect(&rt, r, 6.0, pal.border, 1.0);
                d2d.draw_text_centered(&rt, lbl, &d2d.font_title, r, pal.text_primary);
                st.zones.push(ClickZone { rect: r, action: act, close_on_click: false });
            }
            d2d.draw_text_centered(&rt, &format!("{}%", zoom_pct), &d2d.font_mono, pct_r, pal.text_primary);

            let rst = RectF::new(46.0, 60.0, lw - 92.0, 28.0);
            d2d.fill_round_rect(&rt, rst, 6.0, pal.accent);
            d2d.draw_text_centered(&rt, "Reset 100%", &d2d.font_tab_active, rst, pal.accent_fg);
            st.zones.push(ClickZone { rect: rst, action: PopupAction::ZoomReset, close_on_click: false });
        }
        PopupContent::PermissionPrompt { origin, kind_label, kind_key } => {
            d2d.draw_icon(&rt, Icon::Shield, 26.0, 26.0, 16.0, pal.accent, pal.accent);
            d2d.draw_text(&rt, &origin, &d2d.font_title, RectF::new(44.0, 14.0, lw - 58.0, 24.0), pal.text_primary);
            d2d.draw_text(
                &rt,
                &format!("Wants to access your {}", kind_label),
                &d2d.font_ui,
                RectF::new(16.0, 48.0, lw - 32.0, 24.0),
                pal.text_secondary,
            );
            let block_r = RectF::new(lw - 172.0, 90.0, 74.0, 30.0);
            let allow_r = RectF::new(lw - 90.0, 90.0, 74.0, 30.0);

            d2d.fill_round_rect(&rt, block_r, 6.0, if block_r.contains(hx, hy) { pal.popup_hover } else { pal.popup_raised });
            d2d.stroke_round_rect(&rt, block_r, 6.0, pal.border, 1.0);
            d2d.draw_text_centered(&rt, "Block", &d2d.font_ui_med, block_r, pal.text_primary);
            st.zones.push(ClickZone {
                rect: block_r,
                action: PopupAction::PermissionReply { origin: origin.clone(), kind: kind_key.clone(), allow: false },
                close_on_click: true,
            });

            d2d.fill_round_rect(&rt, allow_r, 6.0, pal.accent);
            d2d.draw_text_centered(&rt, "Allow", &d2d.font_ui_med, allow_r, pal.accent_fg);
            st.zones.push(ClickZone {
                rect: allow_r,
                action: PopupAction::PermissionReply { origin, kind: kind_key, allow: true },
                close_on_click: true,
            });
        }
    }

    // Crisp outer border
    d2d.stroke_rect(&rt, RectF::new(0.0, 0.0, lw, lh), pal.border_strong, 1.0);
    if unsafe { rt.EndDraw(None, None) }.is_err() {
        st.rt = None;
        st.icon_cache.clear();
    }
}

pub struct NativePopup {
    pub hwnd: HWND,
    owner: HWND,
}

impl NativePopup {
    pub fn new(owner: HWND, d2d: Rc<D2dResources>, palette: ThemePalette) -> Option<Self> {
        ensure_class();
        let class_w = to_wide(POPUP_CLASS);
        let hinst = unsafe { GetModuleHandleW(None).unwrap_or_default() };
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                PCWSTR(class_w.as_ptr()),
                PCWSTR::null(),
                WS_POPUP,
                0,
                0,
                280,
                200,
                Some(owner),
                None,
                Some(hinst.into()),
                None,
            )
            .ok()?
        };
        apply_dwm_frame_style(hwnd, palette.is_dark, false);
        POPUP_MAP.with(|m| {
            m.borrow_mut().insert(
                hwnd.0 as isize,
                RefCell::new(PopupState {
                    owner,
                    d2d,
                    rt: None,
                    palette,
                    content: PopupContent::None,
                    visible: false,
                    no_activate: true,
                    tracking_mouse: false,
                    hover_x: -999.0,
                    hover_y: -999.0,
                    scroll_y: 0.0,
                    max_scroll: 0.0,
                    zones: Vec::new(),
                    input: TextField::new("", false),
                    input_rect: RectF::default(),
                    selected_color: "orange".into(),
                    selected_folder_idx: 0,
                    icon_cache: HashMap::new(),
                }),
            );
        });
        Some(Self { hwnd, owner })
    }

    pub fn current_kind(&self) -> Option<&'static str> {
        POPUP_MAP.with(|m| {
            m.borrow()
                .get(&(self.hwnd.0 as isize))
                .and_then(|c| {
                    let s = c.borrow();
                    if s.visible { s.content.kind_name() } else { None }
                })
        })
    }

    pub fn set_theme(&self, palette: ThemePalette) {
        apply_dwm_frame_style(self.hwnd, palette.is_dark, false);
        POPUP_MAP.with(|m| {
            if let Some(c) = m.borrow().get(&(self.hwnd.0 as isize)) {
                c.borrow_mut().palette = palette;
            }
        });
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    pub fn show(
        &self,
        screen_x_px: i32,
        screen_y_px: i32,
        custom_width_dip: f32,
        align_right: bool,
        content: PopupContent,
        initial_input: Option<(&str, &str)>, // (value, placeholder)
    ) {
        let scale = window_dpi_scale(self.owner);
        let (lw, lh) = content.preferred_size(custom_width_dip);
        let pw = (lw * scale).round() as i32;
        let ph = (lh * scale).round() as i32;

        let work = monitor_work_area(self.owner);
        let mut sx = if align_right { screen_x_px - pw } else { screen_x_px };
        let mut sy = screen_y_px;
        sx = sx.clamp(work.left + 6, (work.right - pw - 6).max(work.left + 6));
        sy = sy.clamp(work.top + 6, (work.bottom - ph - 6).max(work.top + 6));

        let no_act = content.is_non_activating();
        let needs_timer = content.has_text_input();
        set_no_activate_style(self.hwnd, no_act);

        POPUP_MAP.with(|m| {
            if let Some(c) = m.borrow().get(&(self.hwnd.0 as isize)) {
                let mut st = c.borrow_mut();
                let same_kind = st.visible && st.content.kind_name() == content.kind_name();
                if let PopupContent::GroupEditor { group } = &content {
                    if !same_kind {
                        st.selected_color = group.color.clone();
                    }
                }
                if let PopupContent::BookmarkEditor { folder, folders, .. } = &content {
                    if !same_kind {
                        st.selected_folder_idx = folders.iter().position(|f| f == folder).unwrap_or(0);
                    }
                }
                if !same_kind {
                    st.scroll_y = 0.0;
                    st.hover_x = -999.0;
                    st.hover_y = -999.0;
                    if let Some((val, ph)) = initial_input {
                        st.input = TextField::new(ph, false);
                        st.input.set_text(val);
                        st.input.focused = true;
                        if !val.is_empty() {
                            st.input.select_all();
                        }
                    }
                }
                st.content = content;
                st.no_activate = no_act;
                st.visible = true;
            }
        });

        unsafe {
            if no_act {
                // Omnibox: NEVER activate, NEVER steal focus from main_hwnd!
                let _ = SetWindowPos(
                    self.hwnd,
                    Some(HWND_TOP),
                    sx,
                    sy,
                    pw,
                    ph,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER,
                );
            } else {
                let _ = SetWindowPos(
                    self.hwnd,
                    Some(HWND_TOP),
                    sx,
                    sy,
                    pw,
                    ph,
                    SWP_NOOWNERZORDER,
                );
                let _ = ShowWindow(self.hwnd, SW_SHOW);
                let _ = SetFocus(Some(self.hwnd));
            }
            if needs_timer {
                SetTimer(Some(self.hwnd), TIMER_CARET, 250, None);
            } else {
                let _ = KillTimer(Some(self.hwnd), TIMER_CARET);
            }
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    pub fn update_omnibox_selection(&self, suggestions: Vec<OmniboxSuggestion>, selected_idx: i32) {
        let mut resize_h_dip = None;
        POPUP_MAP.with(|m| {
            if let Some(c) = m.borrow().get(&(self.hwnd.0 as isize)) {
                let mut st = c.borrow_mut();
                if st.visible && matches!(st.content, PopupContent::Omnibox { .. }) {
                    let content = PopupContent::Omnibox { suggestions, selected_idx };
                    let (_, h) = content.preferred_size(360.0);
                    st.content = content;
                    resize_h_dip = Some(h);
                }
            }
        });
        if let Some(h) = resize_h_dip {
            let scale = window_dpi_scale(self.owner);
            let rc = crate::win32_util::window_rect_px(self.hwnd);
            let pw = rc.right - rc.left;
            let ph = (h * scale).round() as i32;
            unsafe {
                let _ = SetWindowPos(
                    self.hwnd,
                    Some(HWND_TOP),
                    rc.left,
                    rc.top,
                    pw,
                    ph,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER,
                );
                let _ = InvalidateRect(Some(self.hwnd), None, false);
            }
        }
    }

    pub fn update_find_match_info(&self, info: String) {
        POPUP_MAP.with(|m| {
            if let Some(c) = m.borrow().get(&(self.hwnd.0 as isize)) {
                let mut st = c.borrow_mut();
                if let PopupContent::FindBar { match_info } = &mut st.content {
                    *match_info = info;
                }
            }
        });
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    pub fn hide(&self) -> Option<&'static str> {
        let closed = POPUP_MAP.with(|m| {
            if let Some(c) = m.borrow().get(&(self.hwnd.0 as isize)) {
                let mut st = c.borrow_mut();
                if !st.visible {
                    return None;
                }
                let kind = st.content.kind_name();
                st.visible = false;
                st.content = PopupContent::None;
                st.zones.clear();
                kind
            } else {
                None
            }
        });
        if closed.is_some() {
            unsafe {
                let _ = KillTimer(Some(self.hwnd), TIMER_CARET);
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
        closed
    }
}

impl Drop for NativePopup {
    fn drop(&mut self) {
        POPUP_MAP.with(|m| {
            m.borrow_mut().remove(&(self.hwnd.0 as isize));
        });
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

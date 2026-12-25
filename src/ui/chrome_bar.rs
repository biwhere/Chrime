use crate::config::{display_url, BOOKMARKS_BAR_HEIGHT, TAB_STRIP_HEIGHT, TOOLBAR_HEIGHT};
use crate::state::{Bookmark, ExtensionItem, GoogleAccount, TabGroup, TabMeta};
use crate::theme::{group_color_d2d, rgb, ThemePalette};
use crate::ui::d2d::{D2dResources, Icon, RectF};
use crate::ui::textfield::TextField;
use crate::win32_util::decode_bytes_to_d2d_bitmap;
use std::collections::HashMap;
use windows::Win32::Graphics::Direct2D::{ID2D1Bitmap, ID2D1RenderTarget};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChromeHit {
    None,
    CaptionDrag,
    TabSearch,
    GroupChip(String),
    Tab(String),
    TabClose(String),
    TabAudio(String),
    NewTab,
    WinMinimize,
    WinMaximize,
    WinClose,
    Back,
    Forward,
    Reload,
    Home,
    SiteInfo,
    OmniboxText,
    ShieldPill,
    ZoomPill,
    BookmarkStar,
    PinnedExtension(String),
    Extensions,
    Downloads,
    Profile,
    Menu,
    BookmarkBarItem(String), // url
}

pub struct ChromeBarSnapshot<'a> {
    pub tabs: &'a [TabMeta],
    pub active_tab_id: &'a str,
    pub groups: &'a [TabGroup],
    pub show_bookmarks_bar: bool,
    pub show_home_button: bool,
    pub bookmarks_bar: &'a [Bookmark],
    pub pinned_extensions: &'a [ExtensionItem],
    pub is_incognito: bool,
    pub is_maximized: bool,
    pub active_popup: Option<&'a str>,
    pub active_ext_popup: Option<&'a str>,
    pub google_account: Option<&'a GoogleAccount>,
    pub active_download_progress: Option<f32>, // 0.0..1.0 when downloading
    pub is_active_bookmarked: bool,
}

pub struct ChromeBar {
    pub omnibox: TextField,
    pub hover: ChromeHit,
    pub pressed: ChromeHit,
    pub dragging_tab: Option<(String, f32)>,
    pub spinner_angle: f32,

    // Cached layout hitboxes from last paint (in logical DIPs)
    pub tab_search_rect: RectF,
    pub group_rects: Vec<(String, RectF)>,
    pub tab_rects: Vec<(String, RectF, Option<RectF>, Option<RectF>)>, // (id, full, close, audio)
    pub new_tab_rect: RectF,
    pub drag_spacer_rect: RectF,
    pub min_rect: RectF,
    pub max_rect: RectF,
    pub close_rect: RectF,

    pub back_rect: RectF,
    pub fwd_rect: RectF,
    pub reload_rect: RectF,
    pub home_rect: RectF,
    pub omnibox_wrap_rect: RectF,
    pub site_info_rect: RectF,
    pub omnibox_text_rect: RectF,
    pub shield_rect: RectF,
    pub zoom_rect: RectF,
    pub star_rect: RectF,

    pub pinned_ext_rects: Vec<(String, RectF)>,
    pub extensions_rect: RectF,
    pub downloads_rect: RectF,
    pub profile_rect: RectF,
    pub menu_rect: RectF,
    pub bookmark_item_rects: Vec<(String, RectF)>, // (url, rect)

    // Decoded Direct2D bitmaps for favicons (keyed by tab_id + uri len) & extensions
    favicon_cache: HashMap<String, ID2D1Bitmap>,
}

impl ChromeBar {
    pub fn new() -> Self {
        Self {
            omnibox: TextField::new("Search or enter address", true),
            hover: ChromeHit::None,
            pressed: ChromeHit::None,
            dragging_tab: None,
            spinner_angle: 0.0,
            tab_search_rect: RectF::default(),
            group_rects: Vec::new(),
            tab_rects: Vec::new(),
            new_tab_rect: RectF::default(),
            drag_spacer_rect: RectF::default(),
            min_rect: RectF::default(),
            max_rect: RectF::default(),
            close_rect: RectF::default(),
            back_rect: RectF::default(),
            fwd_rect: RectF::default(),
            reload_rect: RectF::default(),
            home_rect: RectF::default(),
            omnibox_wrap_rect: RectF::default(),
            site_info_rect: RectF::default(),
            omnibox_text_rect: RectF::default(),
            shield_rect: RectF::default(),
            zoom_rect: RectF::default(),
            star_rect: RectF::default(),
            pinned_ext_rects: Vec::new(),
            extensions_rect: RectF::default(),
            downloads_rect: RectF::default(),
            profile_rect: RectF::default(),
            menu_rect: RectF::default(),
            bookmark_item_rects: Vec::new(),
            favicon_cache: HashMap::new(),
        }
    }

    pub fn clear_bitmap_cache(&mut self) {
        self.favicon_cache.clear();
    }

    pub fn sync_omnibox_url(&mut self, active_tab: Option<&TabMeta>, force: bool) {
        if !force && (self.omnibox.focused || self.omnibox.dirty) {
            return;
        }
        let Some(tab) = active_tab else {
            self.omnibox.set_text("");
            return;
        };
        let d = display_url(&tab.url);
        if d == "chrime://newtab" || d == "chrime://incognito" {
            self.omnibox.set_text("");
        } else {
            self.omnibox.set_text(&d);
        }
        self.omnibox.dirty = false;
    }

    pub fn hit_test(&self, x: f32, y: f32) -> ChromeHit {
        if self.close_rect.contains(x, y) {
            return ChromeHit::WinClose;
        }
        if self.max_rect.contains(x, y) {
            return ChromeHit::WinMaximize;
        }
        if self.min_rect.contains(x, y) {
            return ChromeHit::WinMinimize;
        }
        if self.tab_search_rect.contains(x, y) {
            return ChromeHit::TabSearch;
        }
        for (gid, r) in &self.group_rects {
            if r.contains(x, y) {
                return ChromeHit::GroupChip(gid.clone());
            }
        }
        for (tid, r, close_r, audio_r) in &self.tab_rects {
            if let Some(cr) = close_r {
                if cr.contains(x, y) {
                    return ChromeHit::TabClose(tid.clone());
                }
            }
            if let Some(ar) = audio_r {
                if ar.contains(x, y) {
                    return ChromeHit::TabAudio(tid.clone());
                }
            }
            if r.contains(x, y) {
                return ChromeHit::Tab(tid.clone());
            }
        }
        if self.new_tab_rect.contains(x, y) {
            return ChromeHit::NewTab;
        }
        if self.drag_spacer_rect.contains(x, y) || y < TAB_STRIP_HEIGHT {
            return ChromeHit::CaptionDrag;
        }

        if self.back_rect.contains(x, y) {
            return ChromeHit::Back;
        }
        if self.fwd_rect.contains(x, y) {
            return ChromeHit::Forward;
        }
        if self.reload_rect.contains(x, y) {
            return ChromeHit::Reload;
        }
        if self.home_rect.w > 0.0 && self.home_rect.contains(x, y) {
            return ChromeHit::Home;
        }
        if self.site_info_rect.contains(x, y) {
            return ChromeHit::SiteInfo;
        }
        if self.shield_rect.w > 0.0 && self.shield_rect.contains(x, y) {
            return ChromeHit::ShieldPill;
        }
        if self.zoom_rect.w > 0.0 && self.zoom_rect.contains(x, y) {
            return ChromeHit::ZoomPill;
        }
        if self.star_rect.w > 0.0 && self.star_rect.contains(x, y) {
            return ChromeHit::BookmarkStar;
        }
        if self.omnibox_wrap_rect.contains(x, y) {
            return ChromeHit::OmniboxText;
        }
        for (eid, r) in &self.pinned_ext_rects {
            if r.contains(x, y) {
                return ChromeHit::PinnedExtension(eid.clone());
            }
        }
        if self.extensions_rect.contains(x, y) {
            return ChromeHit::Extensions;
        }
        if self.downloads_rect.contains(x, y) {
            return ChromeHit::Downloads;
        }
        if self.profile_rect.contains(x, y) {
            return ChromeHit::Profile;
        }
        if self.menu_rect.contains(x, y) {
            return ChromeHit::Menu;
        }
        for (url, r) in &self.bookmark_item_rects {
            if r.contains(x, y) {
                return ChromeHit::BookmarkBarItem(url.clone());
            }
        }
        ChromeHit::None
    }

    pub fn render(
        &mut self,
        d2d: &D2dResources,
        rt: &ID2D1RenderTarget,
        width: f32,
        palette: &ThemePalette,
        snap: &ChromeBarSnapshot<'_>,
    ) {
        let active_tab = snap.tabs.iter().find(|t| t.id == snap.active_tab_id);

        // ============================================================
        // 1. TAB STRIP (38px)
        // ============================================================
        d2d.fill_rect(rt, RectF::new(0.0, 0.0, width, TAB_STRIP_HEIGHT), palette.tabstrip_bg);

        // Window controls on far right (46px x 38px each — native Windows 11 geometry)
        let wc_w = 46.0;
        self.close_rect = RectF::new(width - wc_w, 0.0, wc_w, TAB_STRIP_HEIGHT);
        self.max_rect = RectF::new(width - wc_w * 2.0, 0.0, wc_w, TAB_STRIP_HEIGHT);
        self.min_rect = RectF::new(width - wc_w * 3.0, 0.0, wc_w, TAB_STRIP_HEIGHT);

        let draw_win_btn = |rect: RectF, hit: ChromeHit, icon: Icon, is_close: bool| {
            let hovered = self.hover == hit;
            if hovered {
                d2d.fill_rect(rt, rect, if is_close { palette.close_hover } else { palette.btn_hover });
            }
            let fg = if hovered && is_close {
                rgb(255, 255, 255)
            } else if hovered {
                palette.text_primary
            } else {
                palette.text_secondary
            };
            d2d.draw_icon(rt, icon, rect.cx(), rect.cy(), 13.0, fg, palette.accent);
        };
        draw_win_btn(self.min_rect, ChromeHit::WinMinimize, Icon::Minus, false);
        draw_win_btn(
            self.max_rect,
            ChromeHit::WinMaximize,
            if snap.is_maximized { Icon::Restore } else { Icon::Maximize },
            false,
        );
        draw_win_btn(self.close_rect, ChromeHit::WinClose, Icon::Close, true);

        // Tab Search chevron button (left)
        self.tab_search_rect = RectF::new(8.0, 6.0, 26.0, 26.0);
        let ts_open = snap.active_popup == Some("tab_search");
        if ts_open {
            d2d.fill_round_rect(rt, self.tab_search_rect, 6.0, palette.accent_soft);
        } else if self.hover == ChromeHit::TabSearch {
            d2d.fill_round_rect(rt, self.tab_search_rect, 6.0, palette.btn_hover);
        }
        d2d.draw_icon(
            rt,
            Icon::ChevronDown,
            self.tab_search_rect.cx(),
            self.tab_search_rect.cy(),
            14.0,
            if ts_open { palette.accent } else { palette.text_muted },
            palette.accent,
        );

        // Compute visible tabs & groups
        let tabs_start_x = 40.0;
        let tabs_max_right = (self.min_rect.x - 42.0 - 34.0).max(tabs_start_x + 80.0);
        let avail_w = (tabs_max_right - tabs_start_x).max(60.0);

        let mut visible_tabs: Vec<&TabMeta> = Vec::new();
        for t in snap.tabs {
            if let Some(gid) = &t.group_id {
                if let Some(g) = snap.groups.iter().find(|g| &g.id == gid) {
                    if g.collapsed && t.id != snap.active_tab_id {
                        continue;
                    }
                }
            }
            visible_tabs.push(t);
        }

        let pinned_count = visible_tabs.iter().filter(|t| t.is_pinned).count();
        let normal_count = visible_tabs.len().saturating_sub(pinned_count);
        let mut group_chips_w = 0.0f32;
        let mut seen_g_w: Vec<&str> = Vec::new();
        for t in &visible_tabs {
            if let Some(gid) = &t.group_id {
                if !seen_g_w.contains(&gid.as_str()) {
                    seen_g_w.push(gid.as_str());
                    let title = snap
                        .groups
                        .iter()
                        .find(|g| &g.id == gid)
                        .map(|g| g.title.as_str())
                        .unwrap_or("Group");
                    group_chips_w += d2d.measure_text_width(title, &d2d.font_small) + 22.0;
                }
            }
        }
        let rem_for_normal = (avail_w - pinned_count as f32 * 38.0 - group_chips_w).max(60.0);
        let normal_w = if normal_count > 0 {
            (rem_for_normal / normal_count as f32).clamp(64.0, 220.0)
        } else {
            212.0
        };

        self.group_rects.clear();
        self.tab_rects.clear();

        let mut cur_x = tabs_start_x;
        let mut rendered_groups: Vec<&str> = Vec::new();
        let tab_top = 5.0;
        let tab_h = TAB_STRIP_HEIGHT - tab_top;

        for (i, tab) in visible_tabs.iter().enumerate() {
            let group = tab
                .group_id
                .as_deref()
                .and_then(|gid| snap.groups.iter().find(|g| g.id == gid));
            if let Some(g) = group {
                if !rendered_groups.contains(&g.id.as_str()) {
                    rendered_groups.push(&g.id);
                    let chip_w = (d2d.measure_text_width(&g.title, &d2d.font_small) + 16.0).clamp(32.0, 110.0);
                    let chip_r = RectF::new(cur_x, 9.0, chip_w, 20.0);
                    d2d.fill_round_rect(rt, chip_r, 5.0, group_color_d2d(&g.color));
                    d2d.draw_text_centered(rt, &g.title, &d2d.font_small, chip_r, rgb(0x11, 0x11, 0x12));
                    self.group_rects.push((g.id.clone(), chip_r));
                    cur_x += chip_w + 4.0;
                }
            }

            let tw = if tab.is_pinned { 36.0 } else { normal_w };
            let tr = RectF::new(cur_x, tab_top, tw, tab_h);
            let is_active = tab.id == snap.active_tab_id;
            let is_hovered = matches!(
                &self.hover,
                ChromeHit::Tab(id) | ChromeHit::TabClose(id) | ChromeHit::TabAudio(id) if id == &tab.id
            );

            if is_active {
                d2d.fill_top_round_rect(rt, tr, 8.0, palette.tab_active_bg);
                // Crisp accent top hairline (Forged Copper) or Group color bar
                let bar_col = group.map(|g| group_color_d2d(&g.color)).unwrap_or(palette.accent);
                d2d.fill_round_rect(rt, RectF::new(tr.x + 10.0, tr.y, (tr.w - 20.0).max(8.0), 2.0), 1.0, bar_col);
            } else {
                if is_hovered {
                    d2d.fill_top_round_rect(rt, tr, 8.0, palette.tab_hover_bg);
                } else if i + 1 < visible_tabs.len() && visible_tabs[i + 1].id != snap.active_tab_id {
                    // Subtle Chrome-style divider between inactive tabs
                    d2d.draw_line(rt, tr.right() + 0.5, tr.y + 8.0, tr.right() + 0.5, tr.bottom() - 8.0, palette.separator, 1.0);
                }
                if let Some(g) = group {
                    d2d.fill_round_rect(rt, RectF::new(tr.x + 8.0, tr.y, (tr.w - 16.0).max(8.0), 2.0), 1.0, group_color_d2d(&g.color));
                }
            }

            // Favicon / Spinner / Brand mark
            let fav_cx = if tab.is_pinned { tr.cx() } else { tr.x + 18.0 };
            let fav_cy = tr.cy() + 0.5;
            if tab.is_loading {
                d2d.stroke_circle(rt, fav_cx, fav_cy, 6.0, palette.border_strong, 1.5);
                d2d.draw_arc(rt, fav_cx, fav_cy, 6.0, self.spinner_angle, 2.3, palette.accent, 1.6);
            } else if tab.is_internal {
                d2d.draw_icon(rt, Icon::BrandMark, fav_cx, fav_cy, 15.0, palette.text_primary, palette.accent);
            } else if let Some(png) = &tab.favicon_png {
                let cache_key = format!("fav:{}:{}", tab.id, png.len());
                if !self.favicon_cache.contains_key(&cache_key) {
                    if let Some(wic) = &d2d.wic {
                        if let Some(bmp) = decode_bytes_to_d2d_bitmap(wic, rt, png) {
                            if self.favicon_cache.len() > 96 {
                                self.favicon_cache.clear();
                            }
                            self.favicon_cache.insert(cache_key.clone(), bmp);
                        }
                    }
                }
                if let Some(bmp) = self.favicon_cache.get(&cache_key) {
                    let dst = RectF::new(fav_cx - 7.5, fav_cy - 7.5, 15.0, 15.0).to_d2d();
                    unsafe {
                        rt.DrawBitmap(
                            bmp,
                            Some(&dst),
                            1.0,
                            windows::Win32::Graphics::Direct2D::D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                            None,
                        );
                    }
                } else {
                    d2d.draw_icon(rt, Icon::Globe, fav_cx, fav_cy, 14.0, palette.text_muted, palette.accent);
                }
            } else {
                d2d.draw_icon(rt, Icon::Globe, fav_cx, fav_cy, 14.0, palette.text_muted, palette.accent);
            }

            // Close button & Audio button & Title (non-pinned tabs)
            let mut close_r = None;
            let mut audio_r = None;
            if !tab.is_pinned {
                let mut right_edge = tr.right() - 6.0;
                if is_active || is_hovered || tr.w >= 96.0 {
                    let cr = RectF::new(right_edge - 20.0, tr.cy() - 10.0, 20.0, 20.0);
                    if self.hover == ChromeHit::TabClose(tab.id.clone()) {
                        d2d.fill_round_rect(rt, cr, 5.0, palette.btn_hover);
                    }
                    d2d.draw_icon(
                        rt,
                        Icon::Close,
                        cr.cx(),
                        cr.cy(),
                        11.5,
                        if is_active || is_hovered { palette.text_secondary } else { palette.text_muted },
                        palette.accent,
                    );
                    close_r = Some(cr);
                    right_edge = cr.x - 2.0;
                }
                if tab.is_audible || tab.is_muted {
                    let ar = RectF::new(right_edge - 20.0, tr.cy() - 10.0, 20.0, 20.0);
                    if self.hover == ChromeHit::TabAudio(tab.id.clone()) {
                        d2d.fill_round_rect(rt, ar, 5.0, palette.btn_hover);
                    }
                    d2d.draw_icon(
                        rt,
                        if tab.is_muted { Icon::VolumeX } else { Icon::Volume },
                        ar.cx(),
                        ar.cy(),
                        13.0,
                        if tab.is_muted { palette.text_muted } else { palette.accent },
                        palette.accent,
                    );
                    audio_r = Some(ar);
                    right_edge = ar.x - 2.0;
                }
                let title_x = tr.x + 31.0;
                let title_w = (right_edge - title_x).max(0.0);
                if title_w > 8.0 {
                    d2d.draw_text(
                        rt,
                        &tab.title,
                        if is_active { &d2d.font_tab_active } else { &d2d.font_tab },
                        RectF::new(title_x, tr.y, title_w, tr.h),
                        if is_active { palette.text_primary } else if is_hovered { palette.text_secondary } else { palette.text_muted },
                    );
                }
            }

            self.tab_rects.push((tab.id.clone(), tr, close_r, audio_r));
            cur_x += tw + 2.0;
        }

        // `+` New Tab button hugging right after last tab!
        self.new_tab_rect = RectF::new(cur_x + 4.0, 6.0, 26.0, 26.0);
        if self.hover == ChromeHit::NewTab {
            d2d.fill_round_rect(rt, self.new_tab_rect, 6.0, palette.btn_hover);
        }
        d2d.draw_icon(
            rt,
            Icon::Plus,
            self.new_tab_rect.cx(),
            self.new_tab_rect.cy(),
            14.5,
            if self.hover == ChromeHit::NewTab { palette.text_primary } else { palette.text_secondary },
            palette.accent,
        );

        self.drag_spacer_rect = RectF::new(
            self.new_tab_rect.right() + 4.0,
            0.0,
            (self.min_rect.x - (self.new_tab_rect.right() + 4.0)).max(0.0),
            TAB_STRIP_HEIGHT,
        );

        // ============================================================
        // 2. TOOLBAR (40px)
        // ============================================================
        let tb_y = TAB_STRIP_HEIGHT;
        d2d.fill_rect(rt, RectF::new(0.0, tb_y, width, TOOLBAR_HEIGHT), palette.toolbar_bg);
        d2d.draw_line(rt, 0.0, tb_y + TOOLBAR_HEIGHT - 0.5, width, tb_y + TOOLBAR_HEIGHT - 0.5, palette.border, 1.0);

        let btn_y = tb_y + 5.0;
        let btn_s = 30.0;
        let mut lx = 8.0;

        let draw_nav_btn = |rect: RectF, hit: ChromeHit, icon: Icon, enabled: bool, open: bool| {
            if open {
                d2d.fill_round_rect(rt, rect, 6.0, palette.accent_soft);
            } else if enabled && self.hover == hit {
                d2d.fill_round_rect(rt, rect, 6.0, palette.btn_hover);
            }
            let fg = if !enabled {
                let mut c = palette.text_muted;
                c.a = 0.32;
                c
            } else if open {
                palette.accent
            } else if self.hover == hit {
                palette.text_primary
            } else {
                palette.text_secondary
            };
            d2d.draw_icon(rt, icon, rect.cx(), rect.cy(), 15.5, fg, palette.accent);
        };

        let can_back = active_tab.map(|t| t.can_go_back).unwrap_or(false);
        let can_fwd = active_tab.map(|t| t.can_go_forward).unwrap_or(false);
        let is_loading = active_tab.map(|t| t.is_loading).unwrap_or(false);

        self.back_rect = RectF::new(lx, btn_y, btn_s, btn_s);
        draw_nav_btn(self.back_rect, ChromeHit::Back, Icon::ChevronLeft, can_back, false);
        lx += btn_s + 2.0;

        self.fwd_rect = RectF::new(lx, btn_y, btn_s, btn_s);
        draw_nav_btn(self.fwd_rect, ChromeHit::Forward, Icon::ChevronRight, can_fwd, false);
        lx += btn_s + 2.0;

        self.reload_rect = RectF::new(lx, btn_y, btn_s, btn_s);
        draw_nav_btn(
            self.reload_rect,
            ChromeHit::Reload,
            if is_loading { Icon::Close } else { Icon::Reload },
            true,
            false,
        );
        lx += btn_s + 2.0;

        if snap.show_home_button {
            self.home_rect = RectF::new(lx, btn_y, btn_s, btn_s);
            draw_nav_btn(self.home_rect, ChromeHit::Home, Icon::Home, true, false);
            lx += btn_s + 2.0;
        } else {
            self.home_rect = RectF::default();
        }

        // Right-side clean Chrome toolbar actions (Menu, Profile, Incognito, Downloads, Extensions, Pinned Extensions)
        let mut rx = width - 8.0;

        rx -= btn_s;
        self.menu_rect = RectF::new(rx, btn_y, btn_s, btn_s);
        draw_nav_btn(self.menu_rect, ChromeHit::Menu, Icon::MoreVertical, true, snap.active_popup == Some("menu"));
        rx -= 4.0;

        rx -= btn_s;
        self.profile_rect = RectF::new(rx, btn_y, btn_s, btn_s);
        let prof_open = snap.active_popup == Some("profiles");
        if let Some(ga) = snap.google_account.filter(|_| !snap.is_incognito) {
            let av_r = RectF::new(self.profile_rect.x + 3.0, self.profile_rect.y + 3.0, 24.0, 24.0);
            d2d.fill_round_rect(rt, av_r, 6.0, palette.accent);
            let init = ga
                .name
                .chars()
                .next()
                .or_else(|| ga.email.chars().next())
                .unwrap_or('G')
                .to_uppercase()
                .to_string();
            d2d.draw_text_centered(rt, &init, &d2d.font_tab_active, av_r, palette.accent_fg);
        } else {
            draw_nav_btn(self.profile_rect, ChromeHit::Profile, Icon::User, true, prof_open);
        }
        rx -= 4.0;

        if snap.is_incognito {
            let badge_w = 82.0;
            rx -= badge_w;
            let br = RectF::new(rx, tb_y + 8.0, badge_w, 24.0);
            d2d.fill_round_rect(rt, br, 6.0, palette.btn_hover);
            d2d.stroke_round_rect(rt, br, 6.0, palette.border_strong, 1.0);
            d2d.draw_icon(rt, Icon::Incognito, br.x + 14.0, br.cy(), 13.0, palette.text_secondary, palette.accent);
            d2d.draw_text(rt, "Incognito", &d2d.font_small, RectF::new(br.x + 25.0, br.y, badge_w - 28.0, br.h), palette.text_secondary);
            rx -= 6.0;
        }

        rx -= btn_s;
        self.downloads_rect = RectF::new(rx, btn_y, btn_s, btn_s);
        draw_nav_btn(self.downloads_rect, ChromeHit::Downloads, Icon::Download, true, snap.active_popup == Some("downloads"));
        if let Some(pct) = snap.active_download_progress {
            d2d.draw_arc(
                rt,
                self.downloads_rect.cx(),
                self.downloads_rect.cy(),
                12.5,
                -std::f32::consts::FRAC_PI_2,
                pct.clamp(0.08, 0.99) * std::f32::consts::TAU,
                palette.accent,
                1.8,
            );
        }
        rx -= 2.0;

        rx -= btn_s;
        self.extensions_rect = RectF::new(rx, btn_y, btn_s, btn_s);
        draw_nav_btn(self.extensions_rect, ChromeHit::Extensions, Icon::Puzzle, true, snap.active_popup == Some("extensions"));
        rx -= 2.0;

        self.pinned_ext_rects.clear();
        for ext in snap.pinned_extensions.iter().rev() {
            rx -= btn_s;
            let er = RectF::new(rx, btn_y, btn_s, btn_s);
            let is_open = snap.active_ext_popup == Some(ext.id.as_str());
            let is_hov = self.hover == ChromeHit::PinnedExtension(ext.id.clone());
            if is_open {
                d2d.fill_round_rect(rt, er, 6.0, palette.accent_soft);
            } else if is_hov {
                d2d.fill_round_rect(rt, er, 6.0, palette.btn_hover);
            }

            // 1. Prefer real extension icon decoded from manifest (action.default_icon -> icons[])
            let mut drew_real_icon = false;
            if let Some(png_bytes) = &ext.action_icon_png {
                if !png_bytes.is_empty() {
                    let head = png_bytes.get(0..4).unwrap_or(&[]);
                    let tail = png_bytes.get(png_bytes.len().saturating_sub(4)..).unwrap_or(&[]);
                    let cache_key = format!("ext:{}:{}:{:?}:{:?}", ext.id, png_bytes.len(), head, tail);
                    if !self.favicon_cache.contains_key(&cache_key) {
                        if let Some(wic) = &d2d.wic {
                            if let Some(bmp) = decode_bytes_to_d2d_bitmap(wic, rt, png_bytes) {
                                if self.favicon_cache.len() > 128 {
                                    self.favicon_cache.clear();
                                }
                                self.favicon_cache.insert(cache_key.clone(), bmp);
                            }
                        }
                    }
                    if let Some(bmp) = self.favicon_cache.get(&cache_key) {
                        let dst = RectF::new(er.cx() - 9.0, er.cy() - 9.0, 18.0, 18.0).to_d2d();
                        let opacity = if ext.enabled { 1.0 } else { 0.42 };
                        unsafe {
                            rt.DrawBitmap(
                                bmp,
                                Some(&dst),
                                opacity,
                                windows::Win32::Graphics::Direct2D::D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                                None,
                            );
                        }
                        drew_real_icon = true;
                    }
                }
            }

            // 2. Fallback to vector icon ONLY when no icon exists in manifest (e.g. built-ins / userscripts)
            if !drew_real_icon {
                let ic = match ext.icon.as_str() {
                    "shield" => Icon::Shield,
                    "moon" => Icon::Moon,
                    "copy" => Icon::Copy,
                    "video" => Icon::Video,
                    _ => Icon::Puzzle,
                };
                let mut fg = if is_open || is_hov {
                    palette.text_primary
                } else {
                    palette.text_secondary
                };
                if !ext.enabled {
                    fg.a = 0.40;
                }
                d2d.draw_icon(rt, ic, er.cx(), er.cy(), 15.5, fg, palette.accent);
            }

            // 3. Render live chrome.action badge text & color (e.g. green "ON", grey "OFF", amber count)
            if ext.enabled && !ext.badge_text.is_empty() {
                let badge: String = ext.badge_text.chars().take(4).collect();
                let (br, bg, bb, ba) = match ext.badge_bg {
                    Some([r, g, b, a]) => (r, g, b, a),
                    None => (0x42, 0x85, 0xf4, 255),
                };
                let bg_col = windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
                    r: br as f32 / 255.0,
                    g: bg as f32 / 255.0,
                    b: bb as f32 / 255.0,
                    a: ba as f32 / 255.0,
                };
                let lum = 0.299 * br as f32 + 0.587 * bg as f32 + 0.114 * bb as f32;
                let text_col = if lum > 172.0 {
                    rgb(0x11, 0x11, 0x12)
                } else {
                    rgb(0xff, 0xff, 0xff)
                };
                let bw = (d2d.measure_text_width(&badge, &d2d.font_badge) + 5.0).clamp(13.0, 24.0);
                let bh = 12.0;
                let badge_r = RectF::new(er.right() - bw - 0.5, er.bottom() - bh - 0.5, bw, bh);
                let halo_r = RectF::new(badge_r.x - 1.0, badge_r.y - 1.0, badge_r.w + 2.0, badge_r.h + 2.0);
                d2d.fill_round_rect(rt, halo_r, 3.5, palette.toolbar_bg);
                d2d.fill_round_rect(rt, badge_r, 3.0, bg_col);
                d2d.draw_text_centered(
                    rt,
                    &badge,
                    &d2d.font_badge,
                    RectF::new(badge_r.x, badge_r.y - 0.5, badge_r.w, badge_r.h),
                    text_col,
                );
            }

            self.pinned_ext_rects.push((ext.id.clone(), er));
            rx -= 2.0;
        }

        // ---- NATIVE OMNIBOX ----
        let omni_x = lx + 6.0;
        let omni_w = (rx - 8.0 - omni_x).max(120.0);
        self.omnibox_wrap_rect = RectF::new(omni_x, tb_y + 4.0, omni_w, 32.0);
        d2d.fill_round_rect(
            rt,
            self.omnibox_wrap_rect,
            10.0,
            if self.omnibox.focused { palette.omnibox_focus_bg } else { palette.omnibox_bg },
        );
        d2d.stroke_round_rect(
            rt,
            self.omnibox_wrap_rect,
            10.0,
            if self.omnibox.focused { palette.accent } else { palette.border },
            if self.omnibox.focused { 1.4 } else { 1.0 },
        );

        // Site info icon button inside omnibox (left)
        self.site_info_rect = RectF::new(self.omnibox_wrap_rect.x + 5.0, self.omnibox_wrap_rect.y + 4.0, 24.0, 24.0);
        if snap.active_popup == Some("site_info") {
            d2d.fill_round_rect(rt, self.site_info_rect, 6.0, palette.accent_soft);
        } else if self.hover == ChromeHit::SiteInfo {
            d2d.fill_round_rect(rt, self.site_info_rect, 6.0, palette.btn_hover);
        }
        let site_icon = if active_tab.map(|t| t.is_internal).unwrap_or(true) {
            Icon::BrandMark
        } else if active_tab.map(|t| t.is_secure).unwrap_or(true) {
            Icon::Lock
        } else {
            Icon::AlertTriangle
        };
        d2d.draw_icon(
            rt,
            site_icon,
            self.site_info_rect.cx(),
            self.site_info_rect.cy(),
            13.5,
            if site_icon == Icon::BrandMark { palette.text_primary } else { palette.text_muted },
            palette.accent,
        );

        // Inside-right omnibox actions: Star (hidden on internal pages), Zoom pill, Shield pill
        let mut orx = self.omnibox_wrap_rect.right() - 6.0;
        let is_internal = active_tab.map(|t| t.is_internal).unwrap_or(true);
        if !is_internal {
            orx -= 24.0;
            self.star_rect = RectF::new(orx, self.omnibox_wrap_rect.y + 4.0, 24.0, 24.0);
            if self.hover == ChromeHit::BookmarkStar {
                d2d.fill_round_rect(rt, self.star_rect, 6.0, palette.btn_hover);
            }
            d2d.draw_icon(
                rt,
                if snap.is_active_bookmarked { Icon::StarFilled } else { Icon::Star },
                self.star_rect.cx(),
                self.star_rect.cy(),
                13.5,
                if snap.is_active_bookmarked { palette.accent } else { palette.text_muted },
                palette.accent,
            );
            orx -= 4.0;
        } else {
            self.star_rect = RectF::default();
        }

        let zoom_pct = ((active_tab.map(|t| t.zoom_factor).unwrap_or(1.0) * 100.0).round()) as i32;
        if zoom_pct != 100 {
            let ztxt = format!("{}%", zoom_pct);
            let zw = d2d.measure_text_width(&ztxt, &d2d.font_mono) + 12.0;
            orx -= zw;
            self.zoom_rect = RectF::new(orx, self.omnibox_wrap_rect.y + 5.0, zw, 22.0);
            d2d.fill_round_rect(rt, self.zoom_rect, 4.0, palette.btn_hover);
            d2d.stroke_round_rect(rt, self.zoom_rect, 4.0, palette.border, 1.0);
            d2d.draw_text_centered(rt, &ztxt, &d2d.font_mono, self.zoom_rect, palette.text_secondary);
            orx -= 4.0;
        } else {
            self.zoom_rect = RectF::default();
        }

        let blocked = active_tab.map(|t| t.blocked_count).unwrap_or(0);
        if blocked > 0 {
            let btxt = blocked.to_string();
            let bw = d2d.measure_text_width(&btxt, &d2d.font_mono) + 24.0;
            orx -= bw;
            self.shield_rect = RectF::new(orx, self.omnibox_wrap_rect.y + 5.0, bw, 22.0);
            d2d.fill_round_rect(rt, self.shield_rect, 4.0, palette.btn_hover);
            d2d.stroke_round_rect(rt, self.shield_rect, 4.0, palette.border, 1.0);
            d2d.draw_icon(rt, Icon::Shield, self.shield_rect.x + 10.0, self.shield_rect.cy(), 11.5, palette.positive, palette.accent);
            d2d.draw_text(
                rt,
                &btxt,
                &d2d.font_mono,
                RectF::new(self.shield_rect.x + 19.0, self.shield_rect.y, bw - 21.0, self.shield_rect.h),
                palette.positive,
            );
            orx -= 4.0;
        } else {
            self.shield_rect = RectF::default();
        }

        self.omnibox_text_rect = RectF::new(
            self.site_info_rect.right() + 4.0,
            self.omnibox_wrap_rect.y,
            (orx - (self.site_info_rect.right() + 4.0)).max(24.0),
            self.omnibox_wrap_rect.h,
        );
        self.omnibox.render(d2d, rt, &d2d.font_ui, self.omnibox_text_rect, palette);

        // ============================================================
        // 3. BOOKMARKS BAR (28px, auto-hidden when empty)
        // ============================================================
        self.bookmark_item_rects.clear();
        if snap.show_bookmarks_bar {
            let bm_y = TAB_STRIP_HEIGHT + TOOLBAR_HEIGHT;
            d2d.fill_rect(rt, RectF::new(0.0, bm_y, width, BOOKMARKS_BAR_HEIGHT), palette.toolbar_bg);
            d2d.draw_line(rt, 0.0, bm_y + BOOKMARKS_BAR_HEIGHT - 0.5, width, bm_y + BOOKMARKS_BAR_HEIGHT - 0.5, palette.border, 1.0);

            let mut bx = 8.0;
            for bm in snap.bookmarks_bar {
                let tw = d2d.measure_text_width(&bm.title, &d2d.font_tab).min(136.0);
                let item_w = tw + 30.0;
                if bx + item_w > width - 12.0 {
                    break;
                }
                let br = RectF::new(bx, bm_y + 2.0, item_w, 24.0);
                let hovered = matches!(&self.hover, ChromeHit::BookmarkBarItem(u) if u == &bm.url);
                if hovered {
                    d2d.fill_round_rect(rt, br, 6.0, palette.btn_hover);
                }
                d2d.draw_icon(rt, Icon::Globe, br.x + 12.0, br.cy(), 12.5, palette.text_muted, palette.accent);
                d2d.draw_text(
                    rt,
                    &bm.title,
                    &d2d.font_tab,
                    RectF::new(br.x + 22.0, br.y, item_w - 26.0, br.h),
                    if hovered { palette.text_primary } else { palette.text_secondary },
                );
                self.bookmark_item_rects.push((bm.url.clone(), br));
                bx += item_w + 4.0;
            }
        }

        // Subtle 2px loading indicator along the bottom edge of Chrome bar
        if is_loading {
            let bar_bottom = if snap.show_bookmarks_bar {
                TAB_STRIP_HEIGHT + TOOLBAR_HEIGHT + BOOKMARKS_BAR_HEIGHT
            } else {
                TAB_STRIP_HEIGHT + TOOLBAR_HEIGHT
            };
            let phase = (self.spinner_angle / std::f32::consts::TAU).fract();
            let prog_w = width * (0.28 + 0.45 * phase);
            d2d.fill_rect(rt, RectF::new(0.0, bar_bottom - 2.0, prog_w, 2.0), palette.accent);
        }
    }
}

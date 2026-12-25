use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;

/// Unified Graphite & Forged Copper theme palette shared by Native Direct2D UI & chrime:// WebUI
#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub is_dark: bool,

    pub tabstrip_bg: D2D1_COLOR_F,
    pub toolbar_bg: D2D1_COLOR_F,
    pub tab_active_bg: D2D1_COLOR_F,
    pub tab_hover_bg: D2D1_COLOR_F,
    pub omnibox_bg: D2D1_COLOR_F,
    pub omnibox_focus_bg: D2D1_COLOR_F,
    pub page_bg: D2D1_COLOR_F,
    pub popup_bg: D2D1_COLOR_F,
    pub popup_raised: D2D1_COLOR_F,
    pub popup_hover: D2D1_COLOR_F,

    pub border: D2D1_COLOR_F,
    pub border_strong: D2D1_COLOR_F,
    pub separator: D2D1_COLOR_F,

    pub text_primary: D2D1_COLOR_F,
    pub text_secondary: D2D1_COLOR_F,
    pub text_muted: D2D1_COLOR_F,

    pub accent: D2D1_COLOR_F,
    pub accent_soft: D2D1_COLOR_F,
    pub accent_fg: D2D1_COLOR_F,
    pub selection_bg: D2D1_COLOR_F,

    pub positive: D2D1_COLOR_F,
    pub danger: D2D1_COLOR_F,
    pub btn_hover: D2D1_COLOR_F,
    pub btn_active: D2D1_COLOR_F,
    pub close_hover: D2D1_COLOR_F,
}

pub const fn rgba(r: u8, g: u8, b: u8, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: (r as f32) / 255.0,
        g: (g as f32) / 255.0,
        b: (b as f32) / 255.0,
        a,
    }
}

pub const fn rgb(r: u8, g: u8, b: u8) -> D2D1_COLOR_F {
    rgba(r, g, b, 1.0)
}

impl ThemePalette {
    pub fn for_mode(theme: &str, is_incognito: bool) -> Self {
        if is_incognito {
            Self {
                is_dark: true,
                tabstrip_bg: rgb(0x0b, 0x0b, 0x0c),
                toolbar_bg: rgb(0x16, 0x16, 0x19),
                tab_active_bg: rgb(0x16, 0x16, 0x19),
                tab_hover_bg: rgb(0x1f, 0x1f, 0x23),
                omnibox_bg: rgb(0x0e, 0x0e, 0x11),
                omnibox_focus_bg: rgb(0x19, 0x19, 0x1d),
                page_bg: rgb(0x10, 0x10, 0x12),
                popup_bg: rgb(0x18, 0x18, 0x1b),
                popup_raised: rgb(0x22, 0x22, 0x26),
                popup_hover: rgb(0x29, 0x29, 0x2f),
                border: rgba(0xed, 0xed, 0xed, 0.09),
                border_strong: rgba(0xed, 0xed, 0xed, 0.16),
                separator: rgba(0xed, 0xed, 0xed, 0.12),
                text_primary: rgb(0xed, 0xed, 0xed),
                text_secondary: rgb(0xb4, 0xb8, 0xc2),
                text_muted: rgb(0x7f, 0x83, 0x8d),
                accent: rgb(0xb4, 0xb8, 0xc2),
                accent_soft: rgba(0xb4, 0xb8, 0xc2, 0.14),
                accent_fg: rgb(0x11, 0x11, 0x12),
                selection_bg: rgba(0xb4, 0xb8, 0xc2, 0.28),
                positive: rgb(0x4c, 0xc3, 0x8a),
                danger: rgb(0xe5, 0x48, 0x4d),
                btn_hover: rgba(0xff, 0xff, 0xff, 0.08),
                btn_active: rgba(0xff, 0xff, 0xff, 0.13),
                close_hover: rgb(0xc4, 0x2b, 0x1c),
            }
        } else if theme == "light" {
            Self {
                is_dark: false,
                tabstrip_bg: rgb(0xe7, 0xe5, 0xe0),
                toolbar_bg: rgb(0xf7, 0xf6, 0xf3),
                tab_active_bg: rgb(0xf7, 0xf6, 0xf3),
                tab_hover_bg: rgba(0xff, 0xff, 0xff, 0.58),
                omnibox_bg: rgb(0xff, 0xff, 0xff),
                omnibox_focus_bg: rgb(0xff, 0xff, 0xff),
                page_bg: rgb(0xf7, 0xf6, 0xf3),
                popup_bg: rgb(0xff, 0xff, 0xff),
                popup_raised: rgb(0xf1, 0xf0, 0xec),
                popup_hover: rgb(0xec, 0xea, 0xe4),
                border: rgba(0x17, 0x17, 0x17, 0.09),
                border_strong: rgba(0x17, 0x17, 0x17, 0.16),
                separator: rgba(0x17, 0x17, 0x17, 0.13),
                text_primary: rgb(0x17, 0x17, 0x17),
                text_secondary: rgb(0x52, 0x52, 0x52),
                text_muted: rgb(0x6e, 0x6e, 0x73),
                accent: rgb(0xb4, 0x53, 0x09),
                accent_soft: rgba(0xb4, 0x53, 0x09, 0.11),
                accent_fg: rgb(0xff, 0xff, 0xff),
                selection_bg: rgba(0xb4, 0x53, 0x09, 0.22),
                positive: rgb(0x16, 0xa3, 0x4a),
                danger: rgb(0xdc, 0x26, 0x26),
                btn_hover: rgba(0x17, 0x17, 0x17, 0.06),
                btn_active: rgba(0x17, 0x17, 0x17, 0.11),
                close_hover: rgb(0xc4, 0x2b, 0x1c),
            }
        } else {
            // Default: Graphite & Forged Copper (Dark)
            Self {
                is_dark: true,
                tabstrip_bg: rgb(0x0f, 0x0f, 0x10),
                toolbar_bg: rgb(0x19, 0x19, 0x1b),
                tab_active_bg: rgb(0x19, 0x19, 0x1b),
                tab_hover_bg: rgb(0x1f, 0x1f, 0x22),
                omnibox_bg: rgb(0x11, 0x11, 0x13),
                omnibox_focus_bg: rgb(0x14, 0x14, 0x17),
                page_bg: rgb(0x0f, 0x0f, 0x10),
                popup_bg: rgb(0x1a, 0x1a, 0x1c),
                popup_raised: rgb(0x23, 0x23, 0x26),
                popup_hover: rgb(0x2a, 0x2a, 0x2f),
                border: rgba(0xed, 0xed, 0xed, 0.09),
                border_strong: rgba(0xed, 0xed, 0xed, 0.15),
                separator: rgba(0xed, 0xed, 0xed, 0.12),
                text_primary: rgb(0xed, 0xed, 0xed),
                text_secondary: rgb(0xa1, 0xa1, 0xa6),
                text_muted: rgb(0x7c, 0x7c, 0x83),
                accent: rgb(0xe0, 0x8b, 0x3e),
                accent_soft: rgba(0xe0, 0x8b, 0x3e, 0.14),
                accent_fg: rgb(0x11, 0x11, 0x12),
                selection_bg: rgba(0xe0, 0x8b, 0x3e, 0.32),
                positive: rgb(0x4c, 0xc3, 0x8a),
                danger: rgb(0xe5, 0x48, 0x4d),
                btn_hover: rgba(0xff, 0xff, 0xff, 0.08),
                btn_active: rgba(0xff, 0xff, 0xff, 0.13),
                close_hover: rgb(0xc4, 0x2b, 0x1c),
            }
        }
    }

    pub fn webview_bg_rgb(&self) -> (u8, u8, u8) {
        (
            (self.page_bg.r * 255.0) as u8,
            (self.page_bg.g * 255.0) as u8,
            (self.page_bg.b * 255.0) as u8,
        )
    }
}

pub fn group_color_d2d(name: &str) -> D2D1_COLOR_F {
    match name {
        "grey" => rgb(0xa1, 0xa1, 0xa6),
        "blue" => rgb(0x7a, 0xa2, 0xf7),
        "red" => rgb(0xe5, 0x48, 0x4d),
        "yellow" => rgb(0xd9, 0xa0, 0x43),
        "green" => rgb(0x4c, 0xc3, 0x8a),
        "pink" => rgb(0xd9, 0x7b, 0x9f),
        "purple" => rgb(0x9b, 0x8c, 0xc4),
        "cyan" => rgb(0x66, 0xb2, 0xb2),
        _ => rgb(0xe0, 0x8b, 0x3e), // orange / copper
    }
}

pub const GROUP_COLOR_NAMES: &[&str] = &[
    "grey", "blue", "red", "yellow", "green", "pink", "purple", "cyan", "orange",
];

use crate::theme::ThemePalette;
use crate::ui::d2d::{D2dResources, RectF};
use crate::win32_util::{clipboard_get_text, clipboard_set_text};
use std::time::Instant;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::ID2D1RenderTarget;
use windows_numerics::Vector2;
use windows::Win32::Graphics::DirectWrite::{
    IDWriteTextFormat, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_A, VK_BACK, VK_C, VK_DELETE, VK_END, VK_HOME, VK_LEFT, VK_RIGHT, VK_V, VK_X,
};

/// Native Chrome-grade single-line text input widget rendered in Direct2D + DirectWrite.
/// Supports selection, clipboard (Ctrl+C/V/X/A), word navigation, double/triple-click,
/// horizontal scrolling, domain highlighting when unfocused, and true Chrome inline autocomplete!
pub struct TextField {
    pub text: String,
    pub placeholder: String,
    /// Inline autocomplete suffix (e.g. text="gi", inline_suffix="thub.com")
    pub inline_suffix: String,
    /// Character indices (not byte offsets!)
    pub cursor: usize,
    pub anchor: usize,
    pub scroll_x: f32,
    pub focused: bool,
    pub dirty: bool,
    pub selecting: bool,
    pub caret_visible: bool,
    pub last_blink: Instant,
    last_click: Option<(Instant, f32, u8)>,
    pub domain_emphasis: bool,
}

impl TextField {
    pub fn new(placeholder: &str, domain_emphasis: bool) -> Self {
        Self {
            text: String::new(),
            placeholder: placeholder.into(),
            inline_suffix: String::new(),
            cursor: 0,
            anchor: 0,
            scroll_x: 0.0,
            focused: false,
            dirty: false,
            selecting: false,
            caret_visible: true,
            last_blink: Instant::now(),
            last_click: None,
            domain_emphasis,
        }
    }

    pub fn char_len(&self) -> usize {
        self.text.chars().count()
    }

    fn char_to_byte(&self, ci: usize) -> usize {
        self.text
            .char_indices()
            .nth(ci)
            .map(|(b, _)| b)
            .unwrap_or(self.text.len())
    }

    fn utf16_len_to_char(&self, ci: usize) -> u32 {
        let b = self.char_to_byte(ci);
        self.text[..b].encode_utf16().count() as u32
    }

    fn utf16_pos_to_char(&self, utf16_pos: u32) -> usize {
        let mut acc = 0u32;
        for (idx, ch) in self.text.chars().enumerate() {
            if acc >= utf16_pos {
                return idx;
            }
            acc += ch.len_utf16() as u32;
        }
        self.char_len()
    }

    pub fn full_display_text(&self) -> String {
        if self.focused && !self.inline_suffix.is_empty() {
            format!("{}{}", self.text, self.inline_suffix)
        } else {
            self.text.clone()
        }
    }

    pub fn effective_value(&self) -> String {
        if !self.inline_suffix.is_empty() {
            format!("{}{}", self.text, self.inline_suffix)
        } else {
            self.text.clone()
        }
    }

    pub fn set_text(&mut self, s: &str) {
        self.text = s.to_string();
        self.inline_suffix.clear();
        let len = self.char_len();
        self.cursor = len;
        self.anchor = len;
        self.scroll_x = 0.0;
    }

    pub fn select_all(&mut self) {
        self.inline_suffix.clear();
        self.anchor = 0;
        self.cursor = self.char_len();
        self.reset_blink();
    }

    pub fn has_selection(&self) -> bool {
        self.cursor != self.anchor
    }

    pub fn selection_range(&self) -> (usize, usize) {
        if self.cursor <= self.anchor {
            (self.cursor, self.anchor)
        } else {
            (self.anchor, self.cursor)
        }
    }

    pub fn reset_blink(&mut self) {
        self.caret_visible = true;
        self.last_blink = Instant::now();
    }

    pub fn tick_blink(&mut self) -> bool {
        if !self.focused {
            return false;
        }
        if self.last_blink.elapsed().as_millis() >= 530 {
            self.caret_visible = !self.caret_visible;
            self.last_blink = Instant::now();
            return true;
        }
        false
    }

    pub fn delete_selection(&mut self) -> bool {
        if !self.has_selection() {
            return false;
        }
        let (s, e) = self.selection_range();
        let bs = self.char_to_byte(s);
        let be = self.char_to_byte(e);
        self.text.replace_range(bs..be, "");
        self.cursor = s;
        self.anchor = s;
        self.inline_suffix.clear();
        true
    }

    fn selected_text(&self) -> String {
        if !self.inline_suffix.is_empty() && !self.has_selection() {
            return self.effective_value();
        }
        let (s, e) = self.selection_range();
        let bs = self.char_to_byte(s);
        let be = self.char_to_byte(e);
        self.text[bs..be].to_string()
    }

    fn prev_word_boundary(&self, from: usize) -> usize {
        let chars: Vec<char> = self.text.chars().collect();
        let mut i = from.min(chars.len());
        while i > 0 && !chars[i - 1].is_alphanumeric() {
            i -= 1;
        }
        while i > 0 && chars[i - 1].is_alphanumeric() {
            i -= 1;
        }
        i
    }

    fn next_word_boundary(&self, from: usize) -> usize {
        let chars: Vec<char> = self.text.chars().collect();
        let mut i = from.min(chars.len());
        while i < chars.len() && chars[i].is_alphanumeric() {
            i += 1;
        }
        while i < chars.len() && !chars[i].is_alphanumeric() {
            i += 1;
        }
        i
    }

    /// Returns `(text_changed, allow_inline_autocomplete)`
    pub fn on_char(&mut self, ch: char) -> (bool, bool) {
        if ch.is_control() {
            return (false, false);
        }
        self.reset_blink();
        self.dirty = true;
        if self.has_selection() {
            self.delete_selection();
        }
        // If user types the exact next character of inline_suffix, advance seamlessly!
        let at_end = self.cursor == self.char_len();
        if at_end && !self.inline_suffix.is_empty() {
            let mut it = self.inline_suffix.chars();
            if let Some(first) = it.next() {
                if first.to_lowercase().to_string() == ch.to_lowercase().to_string() {
                    self.text.push(ch);
                    self.cursor += 1;
                    self.anchor = self.cursor;
                    self.inline_suffix = it.as_str().to_string();
                    return (true, true);
                }
            }
        }
        self.inline_suffix.clear();
        let b = self.char_to_byte(self.cursor);
        self.text.insert(b, ch);
        self.cursor += 1;
        self.anchor = self.cursor;
        (true, at_end)
    }

    /// Returns `(handled, text_changed, allow_inline)`
    pub fn on_keydown(&mut self, vk: u16, ctrl: bool, shift: bool, hwnd: HWND) -> (bool, bool, bool) {
        self.reset_blink();
        if ctrl {
            if vk == VK_A.0 {
                if !self.inline_suffix.is_empty() {
                    let full = self.effective_value();
                    self.text = full;
                    self.inline_suffix.clear();
                }
                self.select_all();
                return (true, false, false);
            }
            if vk == VK_C.0 {
                let sel = self.selected_text();
                if !sel.is_empty() {
                    clipboard_set_text(hwnd, &sel);
                }
                return (true, false, false);
            }
            if vk == VK_X.0 {
                let sel = self.selected_text();
                if !sel.is_empty() {
                    clipboard_set_text(hwnd, &sel);
                    if self.has_selection() {
                        self.delete_selection();
                    } else {
                        self.text.clear();
                        self.inline_suffix.clear();
                        self.cursor = 0;
                        self.anchor = 0;
                    }
                    self.dirty = true;
                    return (true, true, false);
                }
                return (true, false, false);
            }
            if vk == VK_V.0 {
                if let Some(clip) = clipboard_get_text(hwnd) {
                    let clean: String = clip.chars().filter(|c| *c != '\r' && *c != '\n').collect();
                    if !clean.is_empty() {
                        self.delete_selection();
                        self.inline_suffix.clear();
                        let b = self.char_to_byte(self.cursor);
                        self.text.insert_str(b, &clean);
                        self.cursor += clean.chars().count();
                        self.anchor = self.cursor;
                        self.dirty = true;
                        return (true, true, false);
                    }
                }
                return (true, false, false);
            }
        }

        if vk == VK_BACK.0 {
            self.dirty = true;
            // Like Chrome: if inline autocomplete suffix is shown, Backspace clears only the suffix first!
            if !self.inline_suffix.is_empty() && !self.has_selection() {
                self.inline_suffix.clear();
                return (true, true, false);
            }
            if self.delete_selection() {
                return (true, true, false);
            }
            if self.cursor > 0 {
                let target = if ctrl {
                    self.prev_word_boundary(self.cursor)
                } else {
                    self.cursor - 1
                };
                let bs = self.char_to_byte(target);
                let be = self.char_to_byte(self.cursor);
                self.text.replace_range(bs..be, "");
                self.cursor = target;
                self.anchor = target;
                return (true, true, false);
            }
            return (true, false, false);
        }

        if vk == VK_DELETE.0 {
            self.dirty = true;
            if !self.inline_suffix.is_empty() && !self.has_selection() {
                self.inline_suffix.clear();
                return (true, true, false);
            }
            if self.delete_selection() {
                return (true, true, false);
            }
            if self.cursor < self.char_len() {
                let target = if ctrl {
                    self.next_word_boundary(self.cursor)
                } else {
                    self.cursor + 1
                };
                let bs = self.char_to_byte(self.cursor);
                let be = self.char_to_byte(target);
                self.text.replace_range(bs..be, "");
                return (true, true, false);
            }
            return (true, false, false);
        }

        if vk == VK_LEFT.0 {
            self.inline_suffix.clear();
            if !shift && self.has_selection() {
                let (s, _) = self.selection_range();
                self.cursor = s;
                self.anchor = s;
            } else if self.cursor > 0 {
                self.cursor = if ctrl {
                    self.prev_word_boundary(self.cursor)
                } else {
                    self.cursor - 1
                };
                if !shift {
                    self.anchor = self.cursor;
                }
            }
            return (true, false, false);
        }

        if vk == VK_RIGHT.0 {
            if !self.inline_suffix.is_empty() && !shift {
                // Accept inline autocomplete on Right arrow just like Chrome!
                let full = self.effective_value();
                self.text = full;
                self.inline_suffix.clear();
                let len = self.char_len();
                self.cursor = len;
                self.anchor = len;
                return (true, true, false);
            }
            self.inline_suffix.clear();
            if !shift && self.has_selection() {
                let (_, e) = self.selection_range();
                self.cursor = e;
                self.anchor = e;
            } else if self.cursor < self.char_len() {
                self.cursor = if ctrl {
                    self.next_word_boundary(self.cursor)
                } else {
                    self.cursor + 1
                };
                if !shift {
                    self.anchor = self.cursor;
                }
            }
            return (true, false, false);
        }

        if vk == VK_HOME.0 {
            self.inline_suffix.clear();
            self.cursor = 0;
            if !shift {
                self.anchor = 0;
            }
            return (true, false, false);
        }

        if vk == VK_END.0 {
            if !self.inline_suffix.is_empty() {
                let full = self.effective_value();
                self.text = full;
                self.inline_suffix.clear();
            }
            let len = self.char_len();
            self.cursor = len;
            if !shift {
                self.anchor = len;
            }
            return (true, false, false);
        }

        (false, false, false)
    }

    pub fn hit_test_char(&self, d2d: &D2dResources, fmt: &IDWriteTextFormat, rect: RectF, px: f32) -> usize {
        if self.text.is_empty() {
            return 0;
        }
        let rel_x = (px - rect.x + self.scroll_x).max(0.0);
        let Some(layout) = d2d.create_layout(&self.text, fmt, 10000.0, rect.h) else {
            return self.char_len();
        };
        let mut trailing = windows::core::BOOL::from(false);
        let mut inside = windows::core::BOOL::from(false);
        let mut metrics = windows::Win32::Graphics::DirectWrite::DWRITE_HIT_TEST_METRICS::default();
        if unsafe { layout.HitTestPoint(rel_x, rect.h * 0.5, &mut trailing, &mut inside, &mut metrics) }.is_ok() {
            let pos = metrics.textPosition + if trailing.as_bool() { 1 } else { 0 };
            self.utf16_pos_to_char(pos)
        } else {
            self.char_len()
        }
    }

    pub fn on_mouse_down(&mut self, d2d: &D2dResources, fmt: &IDWriteTextFormat, rect: RectF, px: f32, shift: bool) {
        self.reset_blink();
        if !self.focused {
            self.focused = true;
            self.selecting = false;
            self.select_all();
            self.last_click = Some((Instant::now(), px, 1));
            return;
        }

        let now = Instant::now();
        let count = match self.last_click {
            Some((t, lx, c)) if t.elapsed().as_millis() < 420 && (px - lx).abs() < 6.0 => (c % 3) + 1,
            _ => 1,
        };
        self.last_click = Some((now, px, count));

        if !self.inline_suffix.is_empty() {
            self.text = self.effective_value();
            self.inline_suffix.clear();
        }

        if count == 3 {
            self.select_all();
            self.selecting = false;
            return;
        }
        let idx = self.hit_test_char(d2d, fmt, rect, px);
        if count == 2 {
            self.anchor = self.prev_word_boundary(idx);
            self.cursor = self.next_word_boundary(idx);
            self.selecting = false;
            return;
        }
        self.cursor = idx;
        if !shift {
            self.anchor = idx;
        }
        self.selecting = true;
    }

    pub fn on_mouse_move(&mut self, d2d: &D2dResources, fmt: &IDWriteTextFormat, rect: RectF, px: f32) -> bool {
        if !self.selecting || !self.focused {
            return false;
        }
        let idx = self.hit_test_char(d2d, fmt, rect, px);
        if idx != self.cursor {
            self.cursor = idx;
            self.reset_blink();
            return true;
        }
        false
    }

    pub fn on_mouse_up(&mut self) {
        self.selecting = false;
    }

    fn caret_x(&self, d2d: &D2dResources, fmt: &IDWriteTextFormat, rect_h: f32, char_idx: usize) -> f32 {
        let display = self.full_display_text();
        if display.is_empty() || char_idx == 0 {
            return 0.0;
        }
        let Some(layout) = d2d.create_layout(&display, fmt, 10000.0, rect_h) else {
            return 0.0;
        };
        let utf16_idx = if char_idx <= self.char_len() {
            self.utf16_len_to_char(char_idx)
        } else {
            display.encode_utf16().count() as u32
        };
        let mut x = 0.0f32;
        let mut y = 0.0f32;
        let mut metrics = windows::Win32::Graphics::DirectWrite::DWRITE_HIT_TEST_METRICS::default();
        if unsafe { layout.HitTestTextPosition(utf16_idx, false, &mut x, &mut y, &mut metrics) }.is_ok() {
            x
        } else {
            d2d.measure_text_width(&display, fmt)
        }
    }

    pub fn render(
        &mut self,
        d2d: &D2dResources,
        rt: &ID2D1RenderTarget,
        fmt: &IDWriteTextFormat,
        rect: RectF,
        palette: &ThemePalette,
    ) {
        if rect.w <= 4.0 {
            return;
        }
        unsafe {
            rt.PushAxisAlignedClip(
                &rect.to_d2d(),
                windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            );
        }

        let display = self.full_display_text();
        if display.is_empty() {
            d2d.draw_text(rt, &self.placeholder, fmt, rect, palette.text_muted);
            if self.focused && self.caret_visible {
                d2d.draw_line(rt, rect.x + 1.0, rect.y + 5.0, rect.x + 1.0, rect.bottom() - 5.0, palette.accent, 1.5);
            }
            unsafe { rt.PopAxisAlignedClip() };
            return;
        }

        // Update horizontal scroll so cursor is always visible inside rect
        if self.focused {
            let cx = self.caret_x(d2d, fmt, rect.h, self.cursor);
            let pad = 6.0;
            if cx - self.scroll_x > rect.w - pad {
                self.scroll_x = (cx - rect.w + pad).max(0.0);
            } else if cx - self.scroll_x < 0.0 {
                self.scroll_x = cx.max(0.0);
            }
        } else {
            self.scroll_x = 0.0;
        }

        // Draw selection or inline autocomplete highlight
        if self.focused {
            if self.has_selection() {
                let (s, e) = self.selection_range();
                let x1 = rect.x + self.caret_x(d2d, fmt, rect.h, s) - self.scroll_x;
                let x2 = rect.x + self.caret_x(d2d, fmt, rect.h, e) - self.scroll_x;
                d2d.fill_round_rect(
                    rt,
                    RectF::new(x1, rect.y + 4.0, (x2 - x1).max(2.0), rect.h - 8.0),
                    3.0,
                    palette.selection_bg,
                );
            } else if !self.inline_suffix.is_empty() {
                let x1 = rect.x + self.caret_x(d2d, fmt, rect.h, self.char_len()) - self.scroll_x;
                let total_chars = display.chars().count();
                let x2 = rect.x + self.caret_x(d2d, fmt, rect.h, total_chars) - self.scroll_x;
                d2d.fill_round_rect(
                    rt,
                    RectF::new(x1, rect.y + 4.0, (x2 - x1).max(2.0), rect.h - 8.0),
                    3.0,
                    palette.selection_bg,
                );
            }
        }

        // Draw text (with Chrome-style URL domain emphasis when unfocused!)
        if !self.focused && self.domain_emphasis {
            self.render_domain_emphasized(d2d, rt, fmt, rect, palette);
        } else if let Some(layout) = d2d.create_layout(&display, fmt, 10000.0, rect.h) {
            if let Some(b) = d2d.brush(rt, palette.text_primary) {
                unsafe {
                    let _ = layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                    let _ = layout.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                    rt.DrawTextLayout(
                        Vector2 {
                            X: rect.x - self.scroll_x,
                            Y: rect.y,
                        },
                        &layout,
                        &b,
                        windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_NONE,
                    );
                }
            }
        }

        // Draw crisp caret
        if self.focused && self.caret_visible && !self.has_selection() {
            let cx = rect.x + self.caret_x(d2d, fmt, rect.h, self.cursor) - self.scroll_x;
            d2d.draw_line(
                rt,
                cx + 0.5,
                rect.y + 5.0,
                cx + 0.5,
                rect.bottom() - 5.0,
                palette.accent,
                1.5,
            );
        }

        unsafe { rt.PopAxisAlignedClip() };
    }

    fn render_domain_emphasized(
        &self,
        d2d: &D2dResources,
        rt: &ID2D1RenderTarget,
        fmt: &IDWriteTextFormat,
        rect: RectF,
        palette: &ThemePalette,
    ) {
        // Split URL into (scheme_prefix, host, rest) so host is primary and scheme/path are muted just like Chrome
        let text = &self.text;
        let parts = if let Some(idx) = text.find("://") {
            let scheme = &text[..idx + 3];
            let after = &text[idx + 3..];
            let host_end = after.find(['/', '?', '#']).unwrap_or(after.len());
            (scheme, &after[..host_end], &after[host_end..])
        } else {
            ("", text.as_str(), "")
        };

        if parts.0.is_empty() && parts.2.is_empty() {
            d2d.draw_text(rt, text, fmt, rect, palette.text_primary);
            return;
        }

        let mut x = rect.x;
        if !parts.0.is_empty() {
            let w = d2d.measure_text_width(parts.0, fmt);
            d2d.draw_text(rt, parts.0, fmt, RectF::new(x, rect.y, (rect.right() - x).max(1.0), rect.h), palette.text_muted);
            x += w;
        }
        if !parts.1.is_empty() && x < rect.right() {
            let w = d2d.measure_text_width(parts.1, fmt);
            d2d.draw_text(rt, parts.1, fmt, RectF::new(x, rect.y, (rect.right() - x).max(1.0), rect.h), palette.text_primary);
            x += w;
        }
        if !parts.2.is_empty() && x < rect.right() {
            d2d.draw_text(rt, parts.2, fmt, RectF::new(x, rect.y, (rect.right() - x).max(1.0), rect.h), palette.text_muted);
        }
    }
}

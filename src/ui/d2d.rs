use crate::win32_util::{create_wic_factory, to_wide};
use windows::core::PCWSTR;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_PIXEL_FORMAT,
    D2D_RECT_F, D2D_SIZE_F, D2D_SIZE_U,
};
use windows_numerics::Vector2;
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1RenderTarget,
    ID2D1SolidColorBrush, ID2D1StrokeStyle, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE,
    D2D1_ARC_SIZE_SMALL, D2D1_CAP_STYLE_ROUND, D2D1_ELLIPSE, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_LINE_JOIN_ROUND, D2D1_PRESENT_OPTIONS_NONE,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES,
    D2D1_SWEEP_DIRECTION_CLOCKWISE, D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, IDWriteTextLayout,
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Imaging::IWICImagingFactory;

#[derive(Debug, Clone, Copy, Default)]
pub struct RectF {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl RectF {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn cx(&self) -> f32 {
        self.x + self.w * 0.5
    }
    pub fn cy(&self) -> f32 {
        self.y + self.h * 0.5
    }
    pub fn to_d2d(&self) -> D2D_RECT_F {
        D2D_RECT_F {
            left: self.x,
            top: self.y,
            right: self.x + self.w,
            bottom: self.y + self.h,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    BrandMark,
    ChevronDown,
    ChevronUp,
    ChevronLeft,
    ChevronRight,
    Plus,
    Minus,
    Maximize,
    Restore,
    Close,
    Reload,
    Home,
    Lock,
    AlertTriangle,
    Shield,
    Star,
    StarFilled,
    Puzzle,
    Download,
    User,
    MoreVertical,
    Globe,
    Search,
    History,
    Bookmark,
    BookOpen,
    Layers,
    Key,
    Printer,
    Code,
    Terminal,
    Sliders,
    Flask,
    Settings,
    Help,
    Info,
    Power,
    Copy,
    Pin,
    Volume,
    VolumeX,
    Incognito,
    WindowNew,
    Check,
    Folder,
    RotateCcw,
    Moon,
    Video,
    ArrowRight,
}

pub struct D2dResources {
    pub factory: ID2D1Factory,
    pub dwrite: IDWriteFactory,
    pub wic: Option<IWICImagingFactory>,
    pub stroke_round: ID2D1StrokeStyle,

    pub font_ui: IDWriteTextFormat,
    pub font_ui_med: IDWriteTextFormat,
    pub font_tab: IDWriteTextFormat,
    pub font_tab_active: IDWriteTextFormat,
    pub font_small: IDWriteTextFormat,
    pub font_badge: IDWriteTextFormat,
    pub font_mono: IDWriteTextFormat,
    pub font_title: IDWriteTextFormat,
}

impl D2dResources {
    pub fn new() -> windows::core::Result<Self> {
        let factory: ID2D1Factory =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
        let dwrite: IDWriteFactory =
            unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        let wic = create_wic_factory();

        let stroke_props = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            dashCap: D2D1_CAP_STYLE_ROUND,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            miterLimit: 4.0,
            ..Default::default()
        };
        let stroke_round = unsafe { factory.CreateStrokeStyle(&stroke_props, None)? };

        let make_fmt = |family: &str, size: f32, weight: windows::Win32::Graphics::DirectWrite::DWRITE_FONT_WEIGHT| -> windows::core::Result<IDWriteTextFormat> {
            let fam = to_wide(family);
            let loc = to_wide("en-US");
            unsafe {
                let fmt = dwrite.CreateTextFormat(
                    PCWSTR(fam.as_ptr()),
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    PCWSTR(loc.as_ptr()),
                )?;
                let _ = fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                let _ = fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                let trim = DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    delimiter: 0,
                    delimiterCount: 0,
                };
                if let Ok(ellipsis) = dwrite.CreateEllipsisTrimmingSign(&fmt) {
                    let _ = fmt.SetTrimming(&trim, &ellipsis);
                }
                Ok(fmt)
            }
        };

        let font_ui = make_fmt("Segoe UI", 13.0, DWRITE_FONT_WEIGHT_NORMAL)?;
        let font_ui_med = make_fmt("Segoe UI", 13.0, DWRITE_FONT_WEIGHT_MEDIUM)?;
        let font_tab = make_fmt("Segoe UI", 12.0, DWRITE_FONT_WEIGHT_NORMAL)?;
        let font_tab_active = make_fmt("Segoe UI", 12.0, DWRITE_FONT_WEIGHT_MEDIUM)?;
        let font_small = make_fmt("Segoe UI", 11.5, DWRITE_FONT_WEIGHT_NORMAL)?;
        let font_badge = {
            let fam = to_wide("Segoe UI");
            let loc = to_wide("en-US");
            unsafe {
                let fmt = dwrite.CreateTextFormat(
                    PCWSTR(fam.as_ptr()),
                    None,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    8.5,
                    PCWSTR(loc.as_ptr()),
                )?;
                let _ = fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                let _ = fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                let _ = fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                fmt
            }
        };
        let font_mono = make_fmt("Consolas", 11.0, DWRITE_FONT_WEIGHT_MEDIUM)?;
        let font_title = make_fmt("Segoe UI", 14.0, DWRITE_FONT_WEIGHT_MEDIUM)?;

        Ok(Self {
            factory,
            dwrite,
            wic,
            stroke_round,
            font_ui,
            font_ui_med,
            font_tab,
            font_tab_active,
            font_small,
            font_badge,
            font_mono,
            font_title,
        })
    }

    pub fn create_hwnd_target(
        &self,
        hwnd: HWND,
        width_px: u32,
        height_px: u32,
        dpi_scale: f32,
    ) -> windows::core::Result<ID2D1HwndRenderTarget> {
        let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0 * dpi_scale,
            dpiY: 96.0 * dpi_scale,
            ..Default::default()
        };
        let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
            hwnd,
            pixelSize: D2D_SIZE_U {
                width: width_px.max(1),
                height: height_px.max(1),
            },
            presentOptions: D2D1_PRESENT_OPTIONS_NONE,
        };
        unsafe {
            let rt = self.factory.CreateHwndRenderTarget(&rt_props, &hwnd_props)?;
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE);
            Ok(rt)
        }
    }

    pub fn brush(&self, rt: &ID2D1RenderTarget, color: D2D1_COLOR_F) -> Option<ID2D1SolidColorBrush> {
        unsafe { rt.CreateSolidColorBrush(&color, None).ok() }
    }

    pub fn fill_rect(&self, rt: &ID2D1RenderTarget, r: RectF, color: D2D1_COLOR_F) {
        if let Some(b) = self.brush(rt, color) {
            unsafe { rt.FillRectangle(&r.to_d2d(), &b) };
        }
    }

    pub fn stroke_rect(&self, rt: &ID2D1RenderTarget, r: RectF, color: D2D1_COLOR_F, width: f32) {
        if let Some(b) = self.brush(rt, color) {
            let half = width * 0.5;
            let dr = D2D_RECT_F {
                left: r.x + half,
                top: r.y + half,
                right: r.x + r.w - half,
                bottom: r.y + r.h - half,
            };
            unsafe { rt.DrawRectangle(&dr, &b, width, None) };
        }
    }

    pub fn fill_round_rect(&self, rt: &ID2D1RenderTarget, r: RectF, radius: f32, color: D2D1_COLOR_F) {
        if let Some(b) = self.brush(rt, color) {
            let rr = D2D1_ROUNDED_RECT {
                rect: r.to_d2d(),
                radiusX: radius,
                radiusY: radius,
            };
            unsafe { rt.FillRoundedRectangle(&rr, &b) };
        }
    }

    pub fn stroke_round_rect(
        &self,
        rt: &ID2D1RenderTarget,
        r: RectF,
        radius: f32,
        color: D2D1_COLOR_F,
        width: f32,
    ) {
        if let Some(b) = self.brush(rt, color) {
            let half = width * 0.5;
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: r.x + half,
                    top: r.y + half,
                    right: r.x + r.w - half,
                    bottom: r.y + r.h - half,
                },
                radiusX: radius,
                radiusY: radius,
            };
            unsafe { rt.DrawRoundedRectangle(&rr, &b, width, None) };
        }
    }

    pub fn fill_top_round_rect(&self, rt: &ID2D1RenderTarget, r: RectF, radius: f32, color: D2D1_COLOR_F) {
        let Some(b) = self.brush(rt, color) else { return };
        let Ok(geo) = (unsafe { self.factory.CreatePathGeometry() }) else { return };
        let Ok(sink) = (unsafe { geo.Open() }) else { return };
        let rad = radius.min(r.w * 0.5).min(r.h);
        unsafe {
            sink.BeginFigure(Vector2 { X: r.x, Y: r.bottom() }, D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLine(Vector2 { X: r.x, Y: r.y + rad });
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: Vector2 { X: r.x + rad, Y: r.y },
                size: D2D_SIZE_F { width: rad, height: rad },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
            sink.AddLine(Vector2 { X: r.right() - rad, Y: r.y });
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: Vector2 { X: r.right(), Y: r.y + rad },
                size: D2D_SIZE_F { width: rad, height: rad },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
            sink.AddLine(Vector2 { X: r.right(), Y: r.bottom() });
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            let _ = sink.Close();
            rt.FillGeometry(&geo, &b, None);
        }
    }

    pub fn draw_line(
        &self,
        rt: &ID2D1RenderTarget,
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        color: D2D1_COLOR_F,
        width: f32,
    ) {
        if let Some(b) = self.brush(rt, color) {
            unsafe {
                rt.DrawLine(
                    Vector2 { X: x1, Y: y1 },
                    Vector2 { X: x2, Y: y2 },
                    &b,
                    width,
                    Some(&self.stroke_round),
                );
            }
        }
    }

    pub fn fill_circle(&self, rt: &ID2D1RenderTarget, cx: f32, cy: f32, r: f32, color: D2D1_COLOR_F) {
        if let Some(b) = self.brush(rt, color) {
            let e = D2D1_ELLIPSE {
                point: Vector2 { X: cx, Y: cy },
                radiusX: r,
                radiusY: r,
            };
            unsafe { rt.FillEllipse(&e, &b) };
        }
    }

    pub fn stroke_circle(
        &self,
        rt: &ID2D1RenderTarget,
        cx: f32,
        cy: f32,
        r: f32,
        color: D2D1_COLOR_F,
        width: f32,
    ) {
        if let Some(b) = self.brush(rt, color) {
            let e = D2D1_ELLIPSE {
                point: Vector2 { X: cx, Y: cy },
                radiusX: r,
                radiusY: r,
            };
            unsafe { rt.DrawEllipse(&e, &b, width, Some(&self.stroke_round)) };
        }
    }

    pub fn draw_arc(
        &self,
        rt: &ID2D1RenderTarget,
        cx: f32,
        cy: f32,
        r: f32,
        start_rad: f32,
        sweep_rad: f32,
        color: D2D1_COLOR_F,
        width: f32,
    ) {
        let Some(b) = self.brush(rt, color) else { return };
        let Ok(geo) = (unsafe { self.factory.CreatePathGeometry() }) else { return };
        let Ok(sink) = (unsafe { geo.Open() }) else { return };
        let clamped = sweep_rad.clamp(0.05, std::f32::consts::TAU - 0.05);
        let sx = cx + r * start_rad.cos();
        let sy = cy + r * start_rad.sin();
        let ex = cx + r * (start_rad + clamped).cos();
        let ey = cy + r * (start_rad + clamped).sin();
        let large = if clamped > std::f32::consts::PI {
            D2D1_ARC_SIZE_LARGE
        } else {
            D2D1_ARC_SIZE_SMALL
        };
        unsafe {
            sink.BeginFigure(Vector2 { X: sx, Y: sy }, D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: Vector2 { X: ex, Y: ey },
                size: D2D_SIZE_F { width: r, height: r },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: large,
            });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            let _ = sink.Close();
            rt.DrawGeometry(&geo, &b, width, Some(&self.stroke_round));
        }
    }

    pub fn create_layout(
        &self,
        text: &str,
        fmt: &IDWriteTextFormat,
        max_w: f32,
        max_h: f32,
    ) -> Option<IDWriteTextLayout> {
        let wide: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            self.dwrite
                .CreateTextLayout(&wide, fmt, max_w.max(1.0), max_h.max(1.0))
                .ok()
        }
    }

    pub fn measure_text_width(&self, text: &str, fmt: &IDWriteTextFormat) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let Some(layout) = self.create_layout(text, fmt, 10000.0, 40.0) else {
            return 0.0;
        };
        let mut m = windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_METRICS::default();
        if unsafe { layout.GetMetrics(&mut m) }.is_ok() {
            m.widthIncludingTrailingWhitespace
        } else {
            0.0
        }
    }

    pub fn draw_text(
        &self,
        rt: &ID2D1RenderTarget,
        text: &str,
        fmt: &IDWriteTextFormat,
        rect: RectF,
        color: D2D1_COLOR_F,
    ) {
        if text.is_empty() || rect.w <= 1.0 {
            return;
        }
        let Some(b) = self.brush(rt, color) else { return };
        let Some(layout) = self.create_layout(text, fmt, rect.w, rect.h) else { return };
        unsafe {
            let _ = layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
            let _ = layout.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            rt.DrawTextLayout(
                Vector2 { X: rect.x, Y: rect.y },
                &layout,
                &b,
                windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
        }
    }

    pub fn draw_text_centered(
        &self,
        rt: &ID2D1RenderTarget,
        text: &str,
        fmt: &IDWriteTextFormat,
        rect: RectF,
        color: D2D1_COLOR_F,
    ) {
        if text.is_empty() {
            return;
        }
        let Some(b) = self.brush(rt, color) else { return };
        let Some(layout) = self.create_layout(text, fmt, rect.w, rect.h) else { return };
        unsafe {
            let _ = layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
            let _ = layout.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            rt.DrawTextLayout(
                Vector2 { X: rect.x, Y: rect.y },
                &layout,
                &b,
                windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
        }
    }

    pub fn draw_text_right(
        &self,
        rt: &ID2D1RenderTarget,
        text: &str,
        fmt: &IDWriteTextFormat,
        rect: RectF,
        color: D2D1_COLOR_F,
    ) {
        if text.is_empty() {
            return;
        }
        let Some(b) = self.brush(rt, color) else { return };
        let Some(layout) = self.create_layout(text, fmt, rect.w, rect.h) else { return };
        unsafe {
            let _ = layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING);
            let _ = layout.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            rt.DrawTextLayout(
                Vector2 { X: rect.x, Y: rect.y },
                &layout,
                &b,
                windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
        }
    }

    pub fn draw_text_top_left(
        &self,
        rt: &ID2D1RenderTarget,
        text: &str,
        fmt: &IDWriteTextFormat,
        rect: RectF,
        color: D2D1_COLOR_F,
    ) {
        if text.is_empty() {
            return;
        }
        let Some(b) = self.brush(rt, color) else { return };
        let Some(layout) = self.create_layout(text, fmt, rect.w, rect.h) else { return };
        unsafe {
            let _ = layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
            let _ = layout.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR);
            rt.DrawTextLayout(
                Vector2 { X: rect.x, Y: rect.y },
                &layout,
                &b,
                windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
        }
    }

    /// Unified Lucide-style crisp vector stroke icons (zero emojis anywhere in Chrime V2)
    pub fn draw_icon(
        &self,
        rt: &ID2D1RenderTarget,
        icon: Icon,
        cx: f32,
        cy: f32,
        size: f32,
        color: D2D1_COLOR_F,
        accent: D2D1_COLOR_F,
    ) {
        let s = size / 16.0;
        let sw = (1.55 * s).clamp(1.2, 2.0);
        let p = |lx: f32, ly: f32| -> (f32, f32) { (cx + (lx - 8.0) * s, cy + (ly - 8.0) * s) };
        let line = |x1: f32, y1: f32, x2: f32, y2: f32| {
            let (ax, ay) = p(x1, y1);
            let (bx, by) = p(x2, y2);
            self.draw_line(rt, ax, ay, bx, by, color, sw);
        };
        let poly = |pts: &[(f32, f32)], closed: bool| {
            let Some(b) = self.brush(rt, color) else { return };
            let Ok(geo) = (unsafe { self.factory.CreatePathGeometry() }) else { return };
            let Ok(sink) = (unsafe { geo.Open() }) else { return };
            if pts.is_empty() {
                return;
            }
            unsafe {
                let (x0, y0) = p(pts[0].0, pts[0].1);
                sink.BeginFigure(Vector2 { X: x0, Y: y0 }, D2D1_FIGURE_BEGIN_HOLLOW);
                for &(px, py) in &pts[1..] {
                    let (x, y) = p(px, py);
                    sink.AddLine(Vector2 { X: x, Y: y });
                }
                sink.EndFigure(if closed {
                    D2D1_FIGURE_END_CLOSED
                } else {
                    D2D1_FIGURE_END_OPEN
                });
                let _ = sink.Close();
                rt.DrawGeometry(&geo, &b, sw, Some(&self.stroke_round));
            }
        };

        match icon {
            Icon::BrandMark => {
                // Crisp Chrime aperture ring + Forged Copper center dot
                self.draw_arc(rt, cx, cy, 5.8 * s, 0.28, std::f32::consts::TAU - 0.85, color, 1.8 * s);
                self.fill_circle(rt, cx, cy, 2.6 * s, accent);
            }
            Icon::ChevronDown => poly(&[(4.5, 6.2), (8.0, 9.8), (11.5, 6.2)], false),
            Icon::ChevronUp => poly(&[(4.5, 9.8), (8.0, 6.2), (11.5, 9.8)], false),
            Icon::ChevronLeft => poly(&[(10.0, 3.8), (5.8, 8.0), (10.0, 12.2)], false),
            Icon::ChevronRight => poly(&[(6.0, 3.8), (10.2, 8.0), (6.0, 12.2)], false),
            Icon::ArrowRight => {
                line(3.5, 8.0, 12.5, 8.0);
                poly(&[(8.8, 4.3), (12.5, 8.0), (8.8, 11.7)], false);
            }
            Icon::Plus => {
                line(8.0, 3.4, 8.0, 12.6);
                line(3.4, 8.0, 12.6, 8.0);
            }
            Icon::Minus => line(3.5, 8.0, 12.5, 8.0),
            Icon::Maximize => {
                self.stroke_round_rect(
                    rt,
                    RectF::new(cx - 4.8 * s, cy - 4.8 * s, 9.6 * s, 9.6 * s),
                    0.8 * s,
                    color,
                    1.2 * s,
                );
            }
            Icon::Restore => {
                self.stroke_round_rect(
                    rt,
                    RectF::new(cx - 4.8 * s, cy - 2.6 * s, 7.6 * s, 7.6 * s),
                    0.8 * s,
                    color,
                    1.2 * s,
                );
                poly(&[(5.4, 5.2), (5.4, 3.2), (12.8, 3.2), (12.8, 10.6), (10.8, 10.6)], false);
            }
            Icon::Close => {
                line(4.2, 4.2, 11.8, 11.8);
                line(11.8, 4.2, 4.2, 11.8);
            }
            Icon::Reload => {
                self.draw_arc(rt, cx, cy, 5.0 * s, -0.35, 5.1, color, sw);
                poly(&[(11.2, 2.6), (13.3, 5.2), (10.2, 5.6)], false);
            }
            Icon::RotateCcw => {
                self.draw_arc(rt, cx, cy, 5.0 * s, -2.7, 5.1, color, sw);
                poly(&[(4.8, 2.6), (2.7, 5.2), (5.8, 5.6)], false);
            }
            Icon::Home => {
                poly(&[(2.8, 7.6), (8.0, 3.0), (13.2, 7.6)], false);
                poly(&[(4.4, 6.6), (4.4, 13.0), (11.6, 13.0), (11.6, 6.6)], false);
                poly(&[(6.8, 13.0), (6.8, 9.4), (9.2, 9.4), (9.2, 13.0)], false);
            }
            Icon::Lock => {
                self.stroke_round_rect(
                    rt,
                    RectF::new(cx - 4.2 * s, cy - 0.5 * s, 8.4 * s, 6.0 * s),
                    1.6 * s,
                    color,
                    sw,
                );
                self.draw_arc(rt, cx, cy - 1.2 * s, 2.6 * s, std::f32::consts::PI, std::f32::consts::PI, color, sw);
            }
            Icon::AlertTriangle => {
                poly(&[(8.0, 2.6), (13.6, 12.6), (2.4, 12.6)], true);
                line(8.0, 6.2, 8.0, 9.4);
                self.fill_circle(rt, cx, cy + 3.4 * s, 0.85 * s, color);
            }
            Icon::Shield => {
                poly(&[(8.0, 2.2), (13.0, 4.2), (13.0, 8.2), (8.0, 13.8), (3.0, 8.2), (3.0, 4.2)], true);
            }
            Icon::Star | Icon::StarFilled => {
                let pts = [
                    (8.0, 2.0), (9.75, 5.6), (13.8, 6.2), (10.9, 9.0),
                    (11.6, 13.0), (8.0, 11.1), (4.4, 13.0), (5.1, 9.0),
                    (2.2, 6.2), (6.25, 5.6),
                ];
                if icon == Icon::StarFilled {
                    let Some(b) = self.brush(rt, accent) else { return };
                    let Ok(geo) = (unsafe { self.factory.CreatePathGeometry() }) else { return };
                    let Ok(sink) = (unsafe { geo.Open() }) else { return };
                    unsafe {
                        let (x0, y0) = p(pts[0].0, pts[0].1);
                        sink.BeginFigure(Vector2 { X: x0, Y: y0 }, D2D1_FIGURE_BEGIN_FILLED);
                        for &(px, py) in &pts[1..] {
                            let (x, y) = p(px, py);
                            sink.AddLine(Vector2 { X: x, Y: y });
                        }
                        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                        let _ = sink.Close();
                        rt.FillGeometry(&geo, &b, None);
                    }
                } else {
                    poly(&pts, true);
                }
            }
            Icon::Puzzle => {
                poly(&[(3.2, 5.2), (6.4, 5.2), (6.4, 3.6), (9.6, 3.6), (9.6, 5.2), (12.8, 5.2), (12.8, 8.2), (11.2, 8.2), (11.2, 10.6), (12.8, 10.6), (12.8, 13.2), (3.2, 13.2)], true);
            }
            Icon::Download => {
                line(8.0, 2.6, 8.0, 10.2);
                poly(&[(5.0, 7.6), (8.0, 10.6), (11.0, 7.6)], false);
                poly(&[(3.0, 11.4), (3.0, 13.2), (13.0, 13.2), (13.0, 11.4)], false);
            }
            Icon::User => {
                self.stroke_circle(rt, cx, cy - 2.6 * s, 2.5 * s, color, sw);
                self.draw_arc(rt, cx, cy + 5.6 * s, 4.6 * s, std::f32::consts::PI + 0.35, std::f32::consts::PI - 0.7, color, sw);
            }
            Icon::MoreVertical => {
                self.fill_circle(rt, cx, cy - 4.2 * s, 1.15 * s, color);
                self.fill_circle(rt, cx, cy, 1.15 * s, color);
                self.fill_circle(rt, cx, cy + 4.2 * s, 1.15 * s, color);
            }
            Icon::Globe => {
                self.stroke_circle(rt, cx, cy, 5.4 * s, color, sw);
                line(2.8, 8.0, 13.2, 8.0);
                let e = D2D1_ELLIPSE {
                    point: Vector2 { X: cx, Y: cy },
                    radiusX: 2.5 * s,
                    radiusY: 5.4 * s,
                };
                if let Some(b) = self.brush(rt, color) {
                    unsafe { rt.DrawEllipse(&e, &b, sw * 0.9, None) };
                }
            }
            Icon::Search => {
                self.stroke_circle(rt, cx - 1.0 * s, cy - 1.0 * s, 4.2 * s, color, sw);
                line(10.2, 10.2, 13.6, 13.6);
            }
            Icon::History => {
                self.draw_arc(rt, cx, cy, 5.2 * s, -2.5, 5.2, color, sw);
                poly(&[(2.4, 4.4), (2.8, 7.2), (5.4, 6.4)], false);
                line(8.0, 5.0, 8.0, 8.2);
                line(8.0, 8.2, 10.4, 9.6);
            }
            Icon::Bookmark => {
                poly(&[(4.2, 2.4), (11.8, 2.4), (11.8, 13.6), (8.0, 10.8), (4.2, 13.6)], true);
            }
            Icon::BookOpen => {
                poly(&[(2.4, 3.6), (7.6, 4.4), (7.6, 12.8), (2.4, 12.0)], true);
                poly(&[(13.6, 3.6), (8.4, 4.4), (8.4, 12.8), (13.6, 12.0)], true);
            }
            Icon::Layers => {
                poly(&[(8.0, 2.6), (13.4, 5.6), (8.0, 8.6), (2.6, 5.6)], true);
                poly(&[(2.6, 8.4), (8.0, 11.4), (13.4, 8.4)], false);
                poly(&[(2.6, 11.0), (8.0, 14.0), (13.4, 11.0)], false);
            }
            Icon::Key => {
                self.stroke_circle(rt, cx - 2.6 * s, cy - 0.5 * s, 2.7 * s, color, sw);
                line(8.1, 7.5, 13.6, 7.5);
                line(11.4, 7.5, 11.4, 10.0);
                line(13.4, 7.5, 13.4, 9.5);
            }
            Icon::Printer => {
                poly(&[(4.5, 5.5), (4.5, 2.8), (11.5, 2.8), (11.5, 5.5)], false);
                self.stroke_round_rect(rt, RectF::new(cx - 5.5 * s, cy - 2.4 * s, 11.0 * s, 5.8 * s), 1.5 * s, color, sw);
                poly(&[(4.8, 9.8), (4.8, 13.2), (11.2, 13.2), (11.2, 9.8)], false);
            }
            Icon::Code => {
                poly(&[(5.4, 4.6), (2.4, 8.0), (5.4, 11.4)], false);
                poly(&[(10.6, 4.6), (13.6, 8.0), (10.6, 11.4)], false);
                line(9.2, 3.6, 6.8, 12.4);
            }
            Icon::Terminal => {
                poly(&[(3.2, 5.0), (6.6, 8.0), (3.2, 11.0)], false);
                line(8.2, 11.0, 12.8, 11.0);
            }
            Icon::Sliders => {
                line(2.8, 4.5, 13.2, 4.5);
                line(2.8, 8.0, 13.2, 8.0);
                line(2.8, 11.5, 13.2, 11.5);
                self.fill_circle(rt, cx - 2.2 * s, cy - 3.5 * s, 1.5 * s, color);
                self.fill_circle(rt, cx + 2.2 * s, cy, 1.5 * s, color);
                self.fill_circle(rt, cx - 1.0 * s, cy + 3.5 * s, 1.5 * s, color);
            }
            Icon::Flask => {
                line(6.0, 2.5, 10.0, 2.5);
                poly(&[(6.6, 2.5), (6.6, 6.2), (3.0, 12.4), (3.6, 13.4), (12.4, 13.4), (13.0, 12.4), (9.4, 6.2), (9.4, 2.5)], false);
            }
            Icon::Settings => {
                self.stroke_circle(rt, cx, cy, 2.3 * s, color, sw);
                self.stroke_circle(rt, cx, cy, 5.0 * s, color, sw * 0.9);
            }
            Icon::Help => {
                self.stroke_circle(rt, cx, cy, 5.5 * s, color, sw);
                self.draw_arc(rt, cx, cy - 1.2 * s, 1.8 * s, std::f32::consts::PI, std::f32::consts::PI + 1.0, color, sw);
                self.fill_circle(rt, cx, cy + 2.8 * s, 0.85 * s, color);
            }
            Icon::Info => {
                self.stroke_circle(rt, cx, cy, 5.5 * s, color, sw);
                line(8.0, 7.4, 8.0, 11.2);
                self.fill_circle(rt, cx, cy - 2.6 * s, 0.85 * s, color);
            }
            Icon::Power => {
                line(8.0, 2.4, 8.0, 7.6);
                self.draw_arc(rt, cx, cy + 0.5 * s, 4.8 * s, -0.9, 4.9, color, sw);
            }
            Icon::Copy => {
                self.stroke_round_rect(rt, RectF::new(cx - 2.2 * s, cy - 2.2 * s, 7.4 * s, 7.4 * s), 1.4 * s, color, sw);
                poly(&[(5.4, 10.6), (3.2, 10.6), (3.2, 3.2), (10.6, 3.2), (10.6, 5.4)], false);
            }
            Icon::Pin => {
                line(8.0, 9.6, 8.0, 13.6);
                poly(&[(5.2, 3.0), (10.8, 3.0), (10.2, 7.0), (12.0, 9.6), (4.0, 9.6), (5.8, 7.0)], true);
            }
            Icon::Volume => {
                poly(&[(3.0, 6.2), (5.6, 6.2), (9.0, 3.4), (9.0, 12.6), (5.6, 9.8), (3.0, 9.8)], true);
                self.draw_arc(rt, cx + 1.5 * s, cy, 3.2 * s, -0.8, 1.6, color, sw);
            }
            Icon::VolumeX => {
                poly(&[(2.6, 6.2), (5.2, 6.2), (8.4, 3.6), (8.4, 12.4), (5.2, 9.8), (2.6, 9.8)], true);
                line(10.6, 6.0, 13.6, 10.0);
                line(13.6, 6.0, 10.6, 10.0);
            }
            Icon::Incognito => {
                line(2.2, 7.4, 13.8, 7.4);
                poly(&[(4.4, 7.4), (5.8, 3.6), (10.2, 3.6), (11.6, 7.4)], false);
                self.stroke_circle(rt, cx - 2.5 * s, cy + 2.8 * s, 1.9 * s, color, sw);
                self.stroke_circle(rt, cx + 2.5 * s, cy + 2.8 * s, 1.9 * s, color, sw);
            }
            Icon::WindowNew => {
                self.stroke_round_rect(rt, RectF::new(cx - 5.4 * s, cy - 4.8 * s, 10.8 * s, 9.6 * s), 1.6 * s, color, sw);
                line(2.8, 6.0, 13.2, 6.0);
            }
            Icon::Check => poly(&[(3.4, 8.2), (6.6, 11.4), (12.8, 4.8)], false),
            Icon::Folder => {
                poly(&[(2.4, 4.2), (6.4, 4.2), (7.8, 5.8), (13.6, 5.8), (13.6, 12.6), (2.4, 12.6)], true);
            }
            Icon::Moon => {
                self.draw_arc(rt, cx, cy, 4.8 * s, 0.7, 4.5, color, sw);
            }
            Icon::Video => {
                self.stroke_round_rect(rt, RectF::new(cx - 5.6 * s, cy - 4.0 * s, 11.2 * s, 8.0 * s), 1.6 * s, color, sw);
                poly(&[(6.8, 6.0), (10.4, 8.0), (6.8, 10.0)], true);
            }
        }
    }
}

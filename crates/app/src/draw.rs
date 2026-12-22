//! Direct2D/DirectWrite çizimi. Fırça ve yazı biçimleri bir kez oluşturulur.
use crate::snow::Flake;
use crate::theme::Palette;
use crate::view::Scene;
use crate::widgets::{Align, Icon, Id, Kind, Rect, Size, Tone, Widget};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D_SIZE_U, D2D1_COLOR_F};
use windows::Win32::Graphics::Direct2D::{
    D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_PRESENT_OPTIONS_IMMEDIATELY,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_ROUNDED_RECT,
    D2D1CreateFactory, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_WORD_WRAPPING_NO_WRAP, DWriteCreateFactory,
    IDWriteFactory, IDWriteTextFormat,
};
use windows::core::{Result, w};
use windows_numerics::Vector2;

const SIZES: [Size; 6] = [
    Size::Small,
    Size::Body,
    Size::Bold,
    Size::Title,
    Size::Big,
    Size::Note,
];
const ALIGNS: [Align; 3] = [Align::Left, Align::Center, Align::Right];

pub struct Renderer {
    factory: ID2D1Factory,
    /// `SIZES` × `ALIGNS` sırasında.
    formats: Vec<IDWriteTextFormat>,
    target: Option<(ID2D1HwndRenderTarget, ID2D1SolidColorBrush)>,
}

/// Kare başına çizim durumu.
pub struct Frame<'a> {
    pub palette: Palette,
    pub flakes: &'a [Flake],
    pub focus: Option<Id>,
    pub hover: Option<Id>,
}

fn color(rgb: u32, alpha: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((rgb >> 16) & 0xFF) as f32 / 255.0,
        g: ((rgb >> 8) & 0xFF) as f32 / 255.0,
        b: (rgb & 0xFF) as f32 / 255.0,
        a: alpha,
    }
}

fn d2d(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x,
        top: r.y,
        right: r.x + r.w,
        bottom: r.y + r.h,
    }
}

fn point(x: f32, y: f32) -> Vector2 {
    Vector2 { x, y }
}

fn inset(r: Rect, by: f32) -> Rect {
    Rect::new(r.x + by, r.y + by, r.w - 2.0 * by, r.h - 2.0 * by)
}

fn formats(dwrite: &IDWriteFactory) -> Result<Vec<IDWriteTextFormat>> {
    let mut formats = Vec::with_capacity(SIZES.len() * ALIGNS.len());
    for size in SIZES {
        let (px, weight) = match size {
            Size::Small | Size::Note => (12.0, DWRITE_FONT_WEIGHT_NORMAL),
            Size::Body => (14.0, DWRITE_FONT_WEIGHT_NORMAL),
            Size::Bold => (14.0, DWRITE_FONT_WEIGHT_SEMI_BOLD),
            Size::Title => (17.0, DWRITE_FONT_WEIGHT_SEMI_BOLD),
            Size::Big => (22.0, DWRITE_FONT_WEIGHT_SEMI_BOLD),
        };
        for align in ALIGNS {
            // SAFETY: sabit, sıfır sonlu dizgeler.
            let format = unsafe {
                dwrite.CreateTextFormat(
                    w!("Segoe UI"),
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    px,
                    w!("tr-TR"),
                )?
            };
            // SAFETY: biçim yeni oluşturuldu.
            unsafe {
                format.SetTextAlignment(match align {
                    Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                    Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                    Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
                })?;
                format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                if size == Size::Note {
                    format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                }
            }
            formats.push(format);
        }
    }
    Ok(formats)
}

impl Renderer {
    pub fn new() -> Result<Self> {
        // SAFETY: tek iş parçacıklı fabrika yalnızca arayüz iş parçacığında kullanılır.
        let (factory, dwrite): (ID2D1Factory, IDWriteFactory) = unsafe {
            (
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?,
                DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
            )
        };
        Ok(Self {
            formats: formats(&dwrite)?,
            factory,
            target: None,
        })
    }

    /// Pencere boyutu değişince; hata olursa hedef sonraki karede yeniden kurulur.
    pub fn resize(&mut self, width: u32, height: u32) {
        if let Some((target, _)) = &self.target {
            let size = D2D_SIZE_U { width, height };
            // SAFETY: geçerli hedef.
            if unsafe { target.Resize(&size) }.is_err() {
                self.target = None;
            }
        }
    }

    pub fn discard(&mut self) {
        self.target = None;
    }

    fn create_target(
        &self,
        hwnd: HWND,
        size: D2D_SIZE_U,
        dpi: f32,
    ) -> Result<(ID2D1HwndRenderTarget, ID2D1SolidColorBrush)> {
        // Küçük, seyrek çizilen bir pencerede yazılım hedefi GPU aygıtı açmaz:
        // belirgin biçimde daha az bellek ve iş parçacığı.
        let properties = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            dpiX: dpi,
            dpiY: dpi,
            ..Default::default()
        };
        let window = D2D1_HWND_RENDER_TARGET_PROPERTIES {
            hwnd,
            pixelSize: size,
            presentOptions: D2D1_PRESENT_OPTIONS_IMMEDIATELY,
        };
        // SAFETY: pencere geçerli; yapılar çağrı boyunca yaşıyor.
        unsafe {
            let target = self.factory.CreateHwndRenderTarget(&properties, &window)?;
            let brush = target.CreateSolidColorBrush(&color(0, 1.0), None)?;
            Ok((target, brush))
        }
    }

    /// Çizim hedefi yitirildiyse aynı karede yeniden kurulup bir kez daha denenir.
    pub fn draw(
        &mut self,
        hwnd: HWND,
        pixels: (u32, u32),
        dpi: f32,
        scene: &Scene,
        frame: &Frame<'_>,
    ) {
        if !self.try_draw(hwnd, pixels, dpi, scene, frame) {
            self.try_draw(hwnd, pixels, dpi, scene, frame);
        }
    }

    fn try_draw(
        &mut self,
        hwnd: HWND,
        pixels: (u32, u32),
        dpi: f32,
        scene: &Scene,
        frame: &Frame<'_>,
    ) -> bool {
        if self.target.is_none() {
            let size = D2D_SIZE_U {
                width: pixels.0,
                height: pixels.1,
            };
            self.target = self.create_target(hwnd, size, dpi).ok();
        }
        let Some((target, brush)) = &self.target else {
            return false;
        };
        let painter = Painter {
            target,
            brush,
            formats: &self.formats,
            p: frame.palette,
        };
        // SAFETY: BeginDraw ile EndDraw arasında yalnızca bu hedefe çiziliyor.
        let result = unsafe {
            target.BeginDraw();
            target.SetDpi(dpi, dpi);
            target.Clear(Some(&color(frame.palette.bg, 1.0)));
            for f in frame.flakes {
                painter.dot(f.x, f.y, f.radius, frame.palette.muted, 0.45);
            }
            for widget in &scene.widgets {
                painter.widget(widget, frame);
            }
            let (w, h) = scene.size;
            painter.stroke(
                Rect::new(0.5, 0.5, w - 1.0, h - 1.0),
                0.0,
                frame.palette.border,
                1.0,
            );
            target.EndDraw(None, None)
        };
        if result.is_err() {
            self.target = None;
        }
        result.is_ok()
    }
}

struct Painter<'a> {
    target: &'a ID2D1HwndRenderTarget,
    brush: &'a ID2D1SolidColorBrush,
    formats: &'a [IDWriteTextFormat],
    p: Palette,
}

impl Painter<'_> {
    fn paint(&self, rgb: u32, alpha: f32) -> &ID2D1SolidColorBrush {
        // SAFETY: fırça bu hedefe ait.
        unsafe { self.brush.SetColor(&color(rgb, alpha)) };
        self.brush
    }

    fn fill(&self, r: Rect, radius: f32, rgb: u32, alpha: f32) {
        let rounded = D2D1_ROUNDED_RECT {
            rect: d2d(r),
            radiusX: radius,
            radiusY: radius,
        };
        // SAFETY: çizim oturumu açık.
        unsafe {
            self.target
                .FillRoundedRectangle(&rounded, self.paint(rgb, alpha))
        };
    }

    fn stroke(&self, r: Rect, radius: f32, rgb: u32, width: f32) {
        let rounded = D2D1_ROUNDED_RECT {
            rect: d2d(r),
            radiusX: radius,
            radiusY: radius,
        };
        // SAFETY: çizim oturumu açık.
        unsafe {
            self.target
                .DrawRoundedRectangle(&rounded, self.paint(rgb, 1.0), width, None)
        };
    }

    fn line(&self, a: (f32, f32), b: (f32, f32), rgb: u32, width: f32) {
        // SAFETY: çizim oturumu açık.
        unsafe {
            self.target.DrawLine(
                point(a.0, a.1),
                point(b.0, b.1),
                self.paint(rgb, 1.0),
                width,
                None,
            )
        };
    }

    fn ellipse(x: f32, y: f32, r: f32) -> D2D1_ELLIPSE {
        D2D1_ELLIPSE {
            point: point(x, y),
            radiusX: r,
            radiusY: r,
        }
    }

    fn dot(&self, x: f32, y: f32, r: f32, rgb: u32, alpha: f32) {
        // SAFETY: çizim oturumu açık.
        unsafe {
            self.target
                .FillEllipse(&Self::ellipse(x, y, r), self.paint(rgb, alpha))
        };
    }

    fn ring(&self, x: f32, y: f32, r: f32, rgb: u32, width: f32) {
        // SAFETY: çizim oturumu açık.
        unsafe {
            self.target
                .DrawEllipse(&Self::ellipse(x, y, r), self.paint(rgb, 1.0), width, None)
        };
    }

    fn text(&self, r: Rect, text: &str, size: Size, align: Align, rgb: u32) {
        let index = SIZES.iter().position(|s| *s == size).unwrap_or(0) * ALIGNS.len()
            + ALIGNS.iter().position(|a| *a == align).unwrap_or(0);
        let wide: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: biçim ve fırça geçerli, dilim çağrı boyunca yaşıyor.
        unsafe {
            self.target.DrawText(
                &wide,
                &self.formats[index],
                &d2d(r),
                self.paint(rgb, 1.0),
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            )
        };
    }

    fn icon(&self, icon: Icon, r: Rect, rgb: u32) {
        let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        let at = |dx: f32, dy: f32| (x + dx, y + dy);
        match icon {
            Icon::Gear => {
                self.ring(x, y, 5.0, rgb, 1.6);
                for i in 0..8u8 {
                    let angle = std::f32::consts::TAU * f32::from(i) / 8.0;
                    let (s, c) = angle.sin_cos();
                    self.line(at(c * 6.0, s * 6.0), at(c * 8.5, s * 8.5), rgb, 2.2);
                }
            }
            Icon::Mouse => {
                self.stroke(Rect::new(x - 5.5, y - 8.0, 11.0, 16.0), 5.5, rgb, 1.6);
                self.line(at(0.0, -5.0), at(0.0, -1.0), rgb, 1.6);
            }
            Icon::Pin => {
                self.line(at(-4.0, -7.0), at(4.0, -7.0), rgb, 1.6);
                self.line(at(-2.5, -7.0), at(-2.5, -1.0), rgb, 1.6);
                self.line(at(2.5, -7.0), at(2.5, -1.0), rgb, 1.6);
                self.line(at(-5.5, 0.0), at(5.5, 0.0), rgb, 1.6);
                self.line(at(0.0, 0.0), at(0.0, 7.0), rgb, 1.6);
            }
            Icon::Minimize => self.line(at(-6.0, 0.0), at(6.0, 0.0), rgb, 1.5),
            Icon::Close => {
                self.line(at(-5.0, -5.0), at(5.0, 5.0), rgb, 1.5);
                self.line(at(-5.0, 5.0), at(5.0, -5.0), rgb, 1.5);
            }
        }
    }

    /// Seçili ya da vurgulu kutu zemini; yazı rengini döndürür.
    fn plate(&self, r: Rect, selected: bool, hover: bool) -> u32 {
        let p = self.p;
        if selected {
            self.fill(r, 7.0, p.accent, 1.0);
            return p.on_accent;
        }
        self.fill(r, 7.0, if hover { p.border } else { p.field }, 1.0);
        p.text
    }

    fn widget(&self, widget: &Widget, frame: &Frame<'_>) {
        let (r, p) = (widget.rect, self.p);
        let hover = widget.id.is_some() && widget.id == frame.hover;
        let middle = r.y + r.h / 2.0;
        match &widget.kind {
            Kind::Card => {
                self.fill(r, 11.0, p.card, 0.94);
                self.stroke(r, 11.0, p.border, 1.0);
            }
            Kind::Line => self.fill(
                r,
                0.0,
                if r.h > 1.5 && r.w > r.h {
                    p.accent
                } else {
                    p.border
                },
                1.0,
            ),
            Kind::Text {
                text,
                size,
                tone,
                align,
            } => {
                let rgb = match tone {
                    Tone::Normal => p.text,
                    Tone::Muted => p.muted,
                    Tone::Accent => p.accent,
                    Tone::Danger => p.danger,
                };
                self.text(r, text, *size, *align, rgb);
            }
            Kind::Segment { text, selected } => {
                let rgb = self.plate(r, *selected, hover);
                self.text(r, text, Size::Bold, Align::Center, rgb);
            }
            Kind::Button { text, primary } => {
                let rgb = self.plate(r, *primary, hover && !primary);
                self.text(r, text, Size::Bold, Align::Center, rgb);
            }
            Kind::Input { text, editing } => {
                self.fill(r, 7.0, p.field, 1.0);
                if *editing {
                    self.stroke(r, 7.0, p.accent, 1.5);
                }
                let inner = Rect::new(r.x + 10.0, r.y, r.w - 16.0, r.h);
                let shown = if *editing {
                    format!("{text}|")
                } else {
                    text.clone()
                };
                self.text(inner, &shown, Size::Title, Align::Left, p.text);
            }
            Kind::Dropdown(text) => {
                self.fill(r, 7.0, if hover { p.border } else { p.field }, 1.0);
                let inner = Rect::new(r.x + 10.0, r.y, r.w - 32.0, r.h);
                self.text(inner, text, Size::Bold, Align::Left, p.text);
                let x = r.x + r.w - 15.0;
                self.line((x - 4.0, middle - 2.0), (x, middle + 2.0), p.muted, 1.6);
                self.line((x, middle + 2.0), (x + 4.0, middle - 2.0), p.muted, 1.6);
            }
            Kind::MenuItem { text, selected } => {
                let rgb = self.plate(r, *selected, hover);
                let inner = Rect::new(r.x + 10.0, r.y, r.w - 16.0, r.h);
                self.text(inner, text, Size::Body, Align::Left, rgb);
            }
            Kind::Toggle(on) => {
                let radius = r.h / 2.0;
                self.fill(r, radius, if *on { p.accent } else { p.border }, 1.0);
                let x = if *on {
                    r.x + r.w - radius
                } else {
                    r.x + radius
                };
                let knob = if *on { p.on_accent } else { p.text };
                self.dot(x, middle, radius - 3.0, knob, 1.0);
            }
            Kind::Slider(value) => {
                let track = Rect::new(r.x, middle - 2.0, r.w, 4.0);
                self.fill(track, 2.0, p.border, 1.0);
                let x = r.x + r.w * value;
                self.fill(Rect::new(r.x, track.y, x - r.x, 4.0), 2.0, p.accent, 1.0);
                self.dot(x, middle, if hover { 9.0 } else { 8.0 }, p.accent, 1.0);
            }
            Kind::Icon { icon, active } => {
                if *active || hover {
                    self.fill(r, 8.0, p.field, 1.0);
                }
                self.icon(*icon, r, if *active { p.accent } else { p.muted });
            }
            Kind::Nav { text, selected } => {
                if *selected || hover {
                    self.fill(r, 8.0, p.field, 1.0);
                }
                if *selected {
                    self.fill(
                        Rect::new(r.x + 4.0, r.y + 9.0, 3.0, r.h - 18.0),
                        1.5,
                        p.accent,
                        1.0,
                    );
                }
                let rgb = if *selected { p.text } else { p.muted };
                let inner = Rect::new(r.x + 16.0, r.y, r.w - 16.0, r.h);
                self.text(inner, text, Size::Bold, Align::Left, rgb);
            }
            Kind::Bars(values) => {
                let base = r.y + r.h;
                self.fill(Rect::new(r.x, base - 1.0, r.w, 1.0), 0.0, p.border, 1.0);
                let step = r.w / values.len().max(1) as f32;
                for (i, v) in values.iter().enumerate() {
                    let height = (v * (r.h - 4.0)).max(if *v > 0.0 { 2.0 } else { 0.0 });
                    let bar = Rect::new(
                        r.x + step * i as f32 + 1.0,
                        base - height,
                        (step - 2.0).max(1.0),
                        height,
                    );
                    self.fill(bar, 2.0, p.accent, 1.0);
                }
            }
            Kind::Swatch { color, selected } => {
                self.fill(r, 8.0, *color, 1.0);
                if *selected {
                    self.stroke(inset(r, -3.0), 10.0, p.text, 2.0);
                }
            }
            Kind::Dot(on) => {
                let x = r.x + r.w / 2.0;
                if *on {
                    self.dot(x, middle, r.w / 2.0, p.accent, 1.0);
                } else {
                    self.ring(x, middle, r.w / 2.0 - 1.0, p.muted, 1.5);
                }
            }
        }
        if widget.id.is_some() && widget.id == frame.focus {
            self.stroke(inset(r, -2.0), 9.0, p.text, 2.0);
        }
    }
}

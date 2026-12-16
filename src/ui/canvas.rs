use super::*;
use windows::Win32::Graphics::{
    Direct2D::{Common::*, *},
    DirectWrite::*,
};

pub struct Canvas {
    target: ID2D1HwndRenderTarget,
    brush: ID2D1SolidColorBrush,
    fonts: Vec<IDWriteTextFormat>,
    pub gpu: bool,
    pub dark: bool,
    pub bg: u32,
    pub card: u32,
    pub ink: u32,
    pub sub: u32,
    pub line: u32,
    pub accent: u32,
    pub active: u32,
}
fn color(rgb: u32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: (rgb >> 16) as f32 / 255.,
        g: ((rgb >> 8) & 255) as f32 / 255.,
        b: (rgb & 255) as f32 / 255.,
        a,
    }
}
fn rect([x, y, w, h]: [i32; 4]) -> D2D_RECT_F {
    D2D_RECT_F {
        left: x as f32,
        top: y as f32,
        right: (x + w) as f32,
        bottom: (y + h) as f32,
    }
}
impl Canvas {
    pub fn new(hwnd: HWND, dark: bool, gpu: bool) -> Result<Self> {
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let dpi = GetDpiForWindow(hwnd) as f32;
            let mut client = RECT::default();
            GetClientRect(hwnd, &mut client)?;
            let props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                hwnd,
                pixelSize: D2D_SIZE_U {
                    width: client.right as u32,
                    height: client.bottom as u32,
                },
                ..Default::default()
            };
            let create = |kind| {
                factory.CreateHwndRenderTarget(
                    &D2D1_RENDER_TARGET_PROPERTIES {
                        r#type: kind,
                        dpiX: dpi,
                        dpiY: dpi,
                        ..Default::default()
                    },
                    &props,
                )
            };
            let target = if gpu {
                create(D2D1_RENDER_TARGET_TYPE_HARDWARE)
                    .or_else(|_| create(D2D1_RENDER_TARGET_TYPE_SOFTWARE))?
            } else {
                create(D2D1_RENDER_TARGET_TYPE_SOFTWARE)?
            };
            let brush = target.CreateSolidColorBrush(&color(0, 1.), None)?;
            let mut fonts = Vec::new();
            for (index, size) in [14., 13., 14., 24., 18., 19., 12.].into_iter().enumerate() {
                let f = write.CreateTextFormat(
                    if index == 4 {
                        w!("Segoe Fluent Icons")
                    } else {
                        w!("Segoe UI")
                    },
                    None,
                    if matches!(index, 2 | 3 | 5) {
                        DWRITE_FONT_WEIGHT_SEMI_BOLD
                    } else {
                        DWRITE_FONT_WEIGHT_NORMAL
                    },
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!("en-us"),
                )?;
                f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                let sign = write.CreateEllipsisTrimmingSign(&f)?;
                f.SetTrimming(
                    &DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        ..Default::default()
                    },
                    &sign,
                )?;
                fonts.push(f);
            }
            let [bg, card, ink, sub, line, accent, active] = if dark {
                [
                    0x19191d, 0x242429, 0xf7f7fa, 0xb8b8c2, 0x36363e, 0xff7787, 0x422932,
                ]
            } else {
                [
                    0xf4f5f8, 0xffffff, 0x202127, 0x585d6a, 0xe5e6eb, 0xb81736, 0xfde8ed,
                ]
            };
            Ok(Self {
                target,
                brush,
                fonts,
                gpu,
                dark,
                bg,
                card,
                ink,
                sub,
                line,
                accent,
                active,
            })
        }
    }
    pub fn begin(&self) {
        unsafe {
            self.target.BeginDraw();
            self.target.Clear(Some(&color(self.bg, 1.)));
        }
    }
    pub fn end(&self) -> Result<()> {
        unsafe { self.target.EndDraw(None, None) }
    }
    pub fn fill(&self, area: [i32; 4], rgb: u32, radius: f32) {
        unsafe {
            self.brush.SetColor(&color(rgb, 1.));
            if radius == 0. {
                self.target.FillRectangle(&rect(area), &self.brush);
            } else {
                self.target.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: rect(area),
                        radiusX: radius,
                        radiusY: radius,
                    },
                    &self.brush,
                );
            }
        }
    }
    pub fn label(&self, area: [i32; 4], s: &str, font: usize, rgb: u32) {
        unsafe {
            self.brush.SetColor(&color(rgb, 1.));
            self.target.DrawText(
                &s.encode_utf16().collect::<Vec<_>>(),
                &self.fonts[font],
                &rect(area),
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }
    pub fn segment(&self, (x, y): (f32, f32), (u, v): (f32, f32), rgb: u32) {
        let mut a = D2D1_ELLIPSE::default().point;
        a.X = x;
        a.Y = y;
        let mut b = a;
        b.X = u;
        b.Y = v;
        unsafe {
            self.brush.SetColor(&color(rgb, 1.));
            self.target.DrawLine(a, b, &self.brush, 2., None);
        }
    }
}
pub fn blend(a: u32, b: u32, t: f32) -> u32 {
    [0, 8, 16]
        .into_iter()
        .map(|n| {
            ((((a >> n) & 255u32) as f32 * (1. - t) + ((b >> n) & 255u32) as f32 * t) as u32) << n
        })
        .sum()
}

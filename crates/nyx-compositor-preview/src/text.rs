//! Text layout + rasterization for the preview, backed by `fontdue`.
//!
//! Only Latin text, digits and basic punctuation are drawn through the font;
//! all iconography is vector-drawn elsewhere, so we never depend on a glyph
//! being present. Fonts are loaded from the host (SF on macOS) with a small
//! fallback chain.

use fontdue::{Font, FontSettings};
use nyx_design::Color;

use crate::canvas::Canvas;

pub struct Fonts {
    pub sans: Font,
    pub mono: Font,
}

const SANS_CANDIDATES: &[&str] = &[
    "/System/Library/Fonts/SFNS.ttf",
    "/System/Library/Fonts/HelveticaNeue.ttc",
    "/System/Library/Fonts/Helvetica.ttc",
    "/System/Library/Fonts/Supplemental/Arial.ttf",
    "/System/Library/Fonts/Geneva.ttf",
];

const MONO_CANDIDATES: &[&str] = &[
    "/System/Library/Fonts/SFNSMono.ttf",
    "/System/Library/Fonts/Menlo.ttc",
    "/System/Library/Fonts/Monaco.ttf",
    "/System/Library/Fonts/Supplemental/Andale Mono.ttf",
];

fn load_first(paths: &[&str]) -> Result<Font, String> {
    for p in paths {
        if let Ok(bytes) = std::fs::read(p) {
            if let Ok(font) = Font::from_bytes(bytes, FontSettings::default()) {
                return Ok(font);
            }
        }
    }
    Err(format!("no usable font among: {paths:?}"))
}

impl Fonts {
    pub fn load() -> Result<Fonts, String> {
        // Allow explicit overrides for portability/CI.
        let sans = match std::env::var("NYX_SANS") {
            Ok(p) => load_first(&[&p])?,
            Err(_) => load_first(SANS_CANDIDATES)?,
        };
        let mono = match std::env::var("NYX_MONO") {
            Ok(p) => load_first(&[&p])?,
            Err(_) => load_first(MONO_CANDIDATES).or_else(|_| load_first(SANS_CANDIDATES))?,
        };
        Ok(Fonts { sans, mono })
    }
}

#[derive(Clone, Copy)]
pub struct TextStyle {
    pub px: f32,
    pub color: Color,
    pub bold: bool,
    /// Extra letter spacing in device pixels.
    pub tracking: f32,
    pub mono: bool,
}

impl TextStyle {
    pub fn new(px: f32, color: Color) -> Self {
        TextStyle {
            px,
            color,
            bold: false,
            tracking: 0.0,
            mono: false,
        }
    }
    pub fn bold(mut self) -> Self {
        self.bold = true;
        self
    }
    pub fn mono(mut self) -> Self {
        self.mono = true;
        self
    }
    pub fn tracking(mut self, t: f32) -> Self {
        self.tracking = t;
        self
    }
    #[allow(dead_code)]
    pub fn color(mut self, c: Color) -> Self {
        self.color = c;
        self
    }
}

impl Fonts {
    fn font(&self, style: &TextStyle) -> &Font {
        if style.mono {
            &self.mono
        } else {
            &self.sans
        }
    }

    /// Total advance width of a string in device pixels.
    pub fn measure(&self, text: &str, style: &TextStyle) -> f32 {
        let font = self.font(style);
        let mut w = 0.0;
        for ch in text.chars() {
            let m = font.metrics(ch, style.px);
            w += m.advance_width + style.tracking;
        }
        (w - style.tracking).max(0.0)
    }

    /// Cap height (height of an uppercase `H`) for optical vertical centering.
    pub fn cap_height(&self, style: &TextStyle) -> f32 {
        let m = self.font(style).metrics('H', style.px);
        m.height as f32
    }
}

/// Draw text with its baseline at `baseline_y`, left edge at `x`.
pub fn draw(canvas: &mut Canvas, fonts: &Fonts, x: f32, baseline_y: f32, text: &str, style: &TextStyle) {
    let font = fonts.font(style);
    let mut pen = x;
    for ch in text.chars() {
        let (m, cov) = font.rasterize(ch, style.px);
        if m.width > 0 && m.height > 0 {
            let gx = (pen + m.xmin as f32).round() as i32;
            let gy = (baseline_y - m.height as f32 - m.ymin as f32).round() as i32;
            blit_coverage(canvas, gx, gy, m.width, m.height, &cov, style.color, style.bold);
        }
        pen += m.advance_width + style.tracking;
    }
}

/// Draw text left-aligned, vertically centered on `center_y`.
pub fn draw_left(canvas: &mut Canvas, fonts: &Fonts, x: f32, center_y: f32, text: &str, style: &TextStyle) {
    let baseline = center_y + fonts.cap_height(style) / 2.0;
    draw(canvas, fonts, x, baseline, text, style);
}

/// Draw text centered horizontally on `center_x`, vertically on `center_y`.
pub fn draw_center(canvas: &mut Canvas, fonts: &Fonts, center_x: f32, center_y: f32, text: &str, style: &TextStyle) {
    let w = fonts.measure(text, style);
    draw_left(canvas, fonts, center_x - w / 2.0, center_y, text, style);
}

/// Draw text right-aligned so its right edge sits at `right_x`.
pub fn draw_right(canvas: &mut Canvas, fonts: &Fonts, right_x: f32, center_y: f32, text: &str, style: &TextStyle) {
    let w = fonts.measure(text, style);
    draw_left(canvas, fonts, right_x - w, center_y, text, style);
}

/// Composite an 8-bit coverage glyph onto the (premultiplied) pixmap.
fn blit_coverage(
    canvas: &mut Canvas,
    gx: i32,
    gy: i32,
    gw: usize,
    gh: usize,
    coverage: &[u8],
    color: Color,
    embolden: bool,
) {
    let w = canvas.pixmap.width() as i32;
    let h = canvas.pixmap.height() as i32;
    let data = canvas.pixmap.data_mut();
    let base_a = color.a as f32 / 255.0;
    let (cr, cg, cb) = (color.r as f32, color.g as f32, color.b as f32);

    for row in 0..gh {
        let py = gy + row as i32;
        if py < 0 || py >= h {
            continue;
        }
        for col in 0..gw {
            let cov = coverage[row * gw + col];
            if cov == 0 {
                continue;
            }
            // Optional 1px horizontal dilation for a heavier (faux-bold) stroke.
            let spread = if embolden { 0..2 } else { 0..1 };
            for dx in spread {
                let px = gx + col as i32 + dx;
                if px < 0 || px >= w {
                    continue;
                }
                let idx = ((py * w + px) * 4) as usize;
                let sa = (cov as f32 / 255.0) * base_a;
                if sa <= 0.0 {
                    continue;
                }
                let inv = 1.0 - sa;
                // Premultiplied source-over.
                data[idx] = (cr * sa + data[idx] as f32 * inv).round().clamp(0.0, 255.0) as u8;
                data[idx + 1] =
                    (cg * sa + data[idx + 1] as f32 * inv).round().clamp(0.0, 255.0) as u8;
                data[idx + 2] =
                    (cb * sa + data[idx + 2] as f32 * inv).round().clamp(0.0, 255.0) as u8;
                data[idx + 3] =
                    (sa * 255.0 + data[idx + 3] as f32 * inv).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

//! Minimal monochrome vector icons, drawn from paths so the look is crisp
//! and never depends on a font shipping a particular glyph.

use nyx_design::Color;
use tiny_skia::PathBuilder;

use crate::canvas::Canvas;

/// Sample a stroked arc by walking points along it.
fn arc_path(cx: f32, cy: f32, r: f32, a0: f32, a1: f32) -> Option<tiny_skia::Path> {
    let segs = 24;
    let mut pb = PathBuilder::new();
    for i in 0..=segs {
        let t = i as f32 / segs as f32;
        let a = a0 + (a1 - a0) * t;
        let (x, y) = (cx + r * a.cos(), cy + r * a.sin());
        if i == 0 {
            pb.move_to(x, y);
        } else {
            pb.line_to(x, y);
        }
    }
    pb.finish()
}

/// The Nyx AI mark: a four-point concave star ("spark").
pub fn sparkle(c: &mut Canvas, cx: f32, cy: f32, size: f32, color: Color) {
    let r = size / 2.0;
    let inner = r * 0.34;
    let d = inner * 0.7071;
    let mut pb = PathBuilder::new();
    pb.move_to(cx, cy - r);
    pb.line_to(cx + d, cy - d);
    pb.line_to(cx + r, cy);
    pb.line_to(cx + d, cy + d);
    pb.line_to(cx, cy + r);
    pb.line_to(cx - d, cy + d);
    pb.line_to(cx - r, cy);
    pb.line_to(cx - d, cy - d);
    pb.close();
    if let Some(path) = pb.finish() {
        c.fill_path(&path, color);
    }
}

/// A second, smaller spark offset from a primary one — the "AI" cluster.
pub fn sparkle_cluster(c: &mut Canvas, cx: f32, cy: f32, size: f32, color: Color) {
    sparkle(c, cx, cy, size, color);
    sparkle(c, cx + size * 0.52, cy + size * 0.42, size * 0.42, color.with_alpha(190));
}

pub fn search(c: &mut Canvas, cx: f32, cy: f32, size: f32, stroke: f32, color: Color) {
    let r = size * 0.30;
    let ox = cx - size * 0.08;
    let oy = cy - size * 0.08;
    c.stroke_circle(ox, oy, r, stroke, color);
    let s = std::f32::consts::FRAC_1_SQRT_2;
    c.line(
        ox + r * s,
        oy + r * s,
        cx + size * 0.42,
        cy + size * 0.42,
        stroke,
        color,
    );
}

/// Nine-dot launcher / "all apps" grid.
#[allow(dead_code)]
pub fn apps_grid(c: &mut Canvas, cx: f32, cy: f32, size: f32, color: Color) {
    let step = size * 0.32;
    let r = size * 0.075;
    for j in -1..=1 {
        for i in -1..=1 {
            c.fill_circle(cx + i as f32 * step, cy + j as f32 * step, r, color);
        }
    }
}

/// Settings: a ring with radial ticks and a center dot.
pub fn gear(c: &mut Canvas, cx: f32, cy: f32, size: f32, stroke: f32, color: Color) {
    let r = size * 0.30;
    c.stroke_circle(cx, cy, r, stroke, color);
    for i in 0..8 {
        let a = i as f32 * std::f32::consts::PI / 4.0;
        let (dx, dy) = (a.cos(), a.sin());
        c.line(
            cx + dx * r,
            cy + dy * r,
            cx + dx * (r + size * 0.12),
            cy + dy * (r + size * 0.12),
            stroke,
            color,
        );
    }
    c.fill_circle(cx, cy, size * 0.07, color);
}

pub fn wifi(c: &mut Canvas, cx: f32, cy: f32, size: f32, stroke: f32, color: Color) {
    use std::f32::consts::PI;
    let base_y = cy + size * 0.26;
    let a0 = PI * 1.25;
    let a1 = PI * 1.75;
    for (i, mul) in [0.95_f32, 0.62, 0.30].iter().enumerate() {
        let alpha = if i == 0 { color } else { color };
        if let Some(p) = arc_path(cx, base_y, size * 0.5 * mul, a0, a1) {
            c.stroke_path(&p, stroke, alpha, true);
        }
    }
    c.fill_circle(cx, base_y, stroke * 0.95, color);
}

pub fn battery(c: &mut Canvas, cx: f32, cy: f32, size: f32, stroke: f32, color: Color, level: f32) {
    let w = size * 0.92;
    let h = size * 0.46;
    let x = cx - w / 2.0;
    let y = cy - h / 2.0;
    c.stroke_rounded(x, y, w, h, h * 0.28, stroke, color);
    // Terminal nub.
    c.fill_rounded(x + w + stroke * 0.6, cy - h * 0.16, size * 0.05, h * 0.32, size * 0.02, color);
    // Fill level.
    let pad = stroke * 1.4;
    let fw = ((w - pad * 2.0) * level.clamp(0.0, 1.0)).max(0.0);
    if fw > 0.0 {
        c.fill_rounded(x + pad, y + pad, fw, h - pad * 2.0, (h - pad * 2.0) * 0.3, color);
    }
}

/// A small clock face.
#[allow(dead_code)]
pub fn clock(c: &mut Canvas, cx: f32, cy: f32, size: f32, stroke: f32, color: Color) {
    let r = size * 0.42;
    c.stroke_circle(cx, cy, r, stroke, color);
    c.line(cx, cy, cx, cy - r * 0.55, stroke, color);
    c.line(cx, cy, cx + r * 0.42, cy + r * 0.12, stroke, color);
}

pub fn folder(c: &mut Canvas, cx: f32, cy: f32, size: f32, color: Color) {
    let w = size * 0.86;
    let h = size * 0.62;
    let x = cx - w / 2.0;
    let y = cy - h / 2.0 + size * 0.04;
    // Tab.
    c.fill_rounded(x, y - size * 0.12, w * 0.42, size * 0.2, size * 0.05, color);
    // Body.
    c.fill_rounded(x, y, w, h, size * 0.08, color);
}

/// Terminal: rounded square with a chevron and prompt underscore.
pub fn terminal(c: &mut Canvas, cx: f32, cy: f32, size: f32, stroke: f32, bg: Color, fg: Color) {
    let s = size * 0.92;
    c.fill_rounded(cx - s / 2.0, cy - s / 2.0, s, s, size * 0.22, bg);
    let cxx = cx - s * 0.12;
    c.line(cxx - s * 0.16, cy - s * 0.14, cxx + s * 0.02, cy, stroke, fg);
    c.line(cxx + s * 0.02, cy, cxx - s * 0.16, cy + s * 0.14, stroke, fg);
    c.line(cx + s * 0.06, cy + s * 0.16, cx + s * 0.26, cy + s * 0.16, stroke, fg);
}

/// Right-pointing chevron (list disclosure).
pub fn chevron(c: &mut Canvas, cx: f32, cy: f32, size: f32, stroke: f32, color: Color) {
    c.line(cx - size * 0.16, cy - size * 0.26, cx + size * 0.16, cy, stroke, color);
    c.line(cx + size * 0.16, cy, cx - size * 0.16, cy + size * 0.26, stroke, color);
}

/// A return / enter key glyph (↵).
pub fn enter_key(c: &mut Canvas, cx: f32, cy: f32, size: f32, stroke: f32, color: Color) {
    let r = size * 0.3;
    c.line(cx + r, cy - r * 0.9, cx + r, cy, stroke, color);
    c.line(cx + r, cy, cx - r, cy, stroke, color);
    c.line(cx - r, cy, cx - r * 0.3, cy - r * 0.5, stroke, color);
    c.line(cx - r, cy, cx - r * 0.3, cy + r * 0.5, stroke, color);
}

/// macOS-style window controls rendered in mono (three soft dots).
pub fn window_dots(c: &mut Canvas, x: f32, cy: f32, r: f32, gap: f32, color: Color) {
    for i in 0..3 {
        c.fill_circle(x + i as f32 * gap, cy, r, color.with_alpha(color.a.saturating_sub(i as u8 * 22)));
    }
}

/// A simple checkmark.
pub fn check(c: &mut Canvas, cx: f32, cy: f32, size: f32, stroke: f32, color: Color) {
    c.line(cx - size * 0.28, cy + size * 0.02, cx - size * 0.06, cy + size * 0.24, stroke, color);
    c.line(cx - size * 0.06, cy + size * 0.24, cx + size * 0.3, cy - size * 0.22, stroke, color);
}

/// A padlock glyph.
pub fn lock(c: &mut Canvas, cx: f32, cy: f32, size: f32, stroke: f32, color: Color) {
    let bw = size * 0.6;
    let bh = size * 0.46;
    let bx = cx - bw / 2.0;
    let by = cy - bh * 0.04;
    // Body.
    c.fill_rounded(bx, by, bw, bh, size * 0.1, color);
    // Shackle (upper semicircle).
    use std::f32::consts::PI;
    if let Some(p) = arc_path(cx, by, size * 0.2, PI, 2.0 * PI) {
        c.stroke_path(&p, stroke, color, true);
    }
}

/// A microphone glyph for voice input.
pub fn mic(c: &mut Canvas, cx: f32, cy: f32, size: f32, stroke: f32, color: Color) {
    let w = size * 0.34;
    let h = size * 0.5;
    c.fill_rounded(cx - w / 2.0, cy - h * 0.7, w, h, w / 2.0, color);
    use std::f32::consts::PI;
    if let Some(p) = arc_path(cx, cy - h * 0.2, size * 0.32, PI * 0.15, PI * 0.85) {
        c.stroke_path(&p, stroke, color, true);
    }
    c.line(cx, cy + size * 0.12, cx, cy + size * 0.32, stroke, color);
}

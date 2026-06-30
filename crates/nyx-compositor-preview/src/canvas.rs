//! A thin drawing surface over `tiny-skia` with the primitives the Nyx
//! desktop preview needs: rounded rectangles, vertical gradients, circles,
//! soft drop shadows, radial glows, and frosted-glass backdrop blur.
//!
//! Everything works in device pixels. Colors come in as [`nyx_design::Color`]
//! (straight sRGB) and are converted at the boundary.

use nyx_design::{Color, Shadow};
use tiny_skia::{
    BlendMode, Color as SkColor, FillRule, FilterQuality, GradientStop, LinearGradient, Mask,
    Paint, PathBuilder, Pixmap, PixmapPaint, Point, Rect, SpreadMode, Stroke, Transform,
};

#[inline]
fn sk(c: Color) -> SkColor {
    SkColor::from_rgba8(c.r, c.g, c.b, c.a)
}

/// Build a rounded-rectangle path using cubic corners (kappa).
pub fn rounded_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    let k = 0.5522847498 * r;
    let (l, t, rt, b) = (x, y, x + w, y + h);
    let mut pb = PathBuilder::new();
    pb.move_to(l + r, t);
    pb.line_to(rt - r, t);
    pb.cubic_to(rt - r + k, t, rt, t + r - k, rt, t + r);
    pb.line_to(rt, b - r);
    pb.cubic_to(rt, b - r + k, rt - r + k, b, rt - r, b);
    pb.line_to(l + r, b);
    pb.cubic_to(l + r - k, b, l, b - r + k, l, b - r);
    pb.line_to(l, t + r);
    pb.cubic_to(l, t + r - k, l + r - k, t, l + r, t);
    pb.close();
    pb.finish()
}

pub struct Canvas {
    pub pixmap: Pixmap,
}

impl Canvas {
    pub fn new(w: u32, h: u32) -> Self {
        Canvas {
            pixmap: Pixmap::new(w, h).expect("allocate pixmap"),
        }
    }

    pub fn width(&self) -> f32 {
        self.pixmap.width() as f32
    }

    pub fn height(&self) -> f32 {
        self.pixmap.height() as f32
    }

    pub fn fill(&mut self, c: Color) {
        self.pixmap.fill(sk(c));
    }

    /// Build a clip mask in this canvas's coordinate space from a rounded rect.
    pub fn rounded_mask(&self, x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Mask> {
        let path = rounded_rect_path(x, y, w, h, r)?;
        let mut mask = Mask::new(self.pixmap.width(), self.pixmap.height())?;
        mask.fill_path(&path, FillRule::Winding, true, Transform::identity());
        Some(mask)
    }

    pub fn fill_rounded(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, color: Color) {
        self.fill_rounded_clipped(x, y, w, h, r, color, None);
    }

    pub fn fill_rounded_clipped(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        color: Color,
        clip: Option<&Mask>,
    ) {
        if let Some(path) = rounded_rect_path(x, y, w, h, r) {
            let mut paint = Paint::default();
            paint.anti_alias = true;
            paint.set_color(sk(color));
            self.pixmap
                .fill_path(&path, &paint, FillRule::Winding, Transform::identity(), clip);
        }
    }

    pub fn stroke_rounded(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        width: f32,
        color: Color,
    ) {
        if let Some(path) = rounded_rect_path(x, y, w, h, r) {
            let mut paint = Paint::default();
            paint.anti_alias = true;
            paint.set_color(sk(color));
            let stroke = Stroke {
                width,
                ..Default::default()
            };
            self.pixmap
                .stroke_path(&path, &paint, &stroke, Transform::identity(), None);
        }
    }

    /// Vertical two-stop gradient fill of a rectangle.
    pub fn fill_rect_vgrad(&mut self, x: f32, y: f32, w: f32, h: f32, top: Color, bottom: Color) {
        let shader = LinearGradient::new(
            Point::from_xy(x, y),
            Point::from_xy(x, y + h),
            vec![
                GradientStop::new(0.0, sk(top)),
                GradientStop::new(1.0, sk(bottom)),
            ],
            SpreadMode::Pad,
            Transform::identity(),
        );
        let mut paint = Paint::default();
        paint.anti_alias = true;
        match shader {
            Some(s) => paint.shader = s,
            None => paint.set_color(sk(top)),
        }
        if let Some(rect) = Rect::from_xywh(x, y, w, h) {
            self.pixmap
                .fill_rect(rect, &paint, Transform::identity(), None);
        }
    }

    /// Rounded rect filled with a vertical gradient (clipped via a mask).
    #[allow(dead_code)] // part of the drawing toolkit; not used by every scene
    pub fn fill_rounded_vgrad(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        top: Color,
        bottom: Color,
    ) {
        let shader = LinearGradient::new(
            Point::from_xy(x, y),
            Point::from_xy(x, y + h),
            vec![
                GradientStop::new(0.0, sk(top)),
                GradientStop::new(1.0, sk(bottom)),
            ],
            SpreadMode::Pad,
            Transform::identity(),
        );
        if let (Some(path), Some(s)) = (rounded_rect_path(x, y, w, h, r), shader) {
            let mut paint = Paint::default();
            paint.anti_alias = true;
            paint.shader = s;
            self.pixmap
                .fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
        }
    }

    pub fn fill_circle(&mut self, cx: f32, cy: f32, r: f32, color: Color) {
        if r <= 0.0 {
            return;
        }
        if let Some(path) = PathBuilder::from_circle(cx, cy, r) {
            let mut paint = Paint::default();
            paint.anti_alias = true;
            paint.set_color(sk(color));
            self.pixmap
                .fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
        }
    }

    pub fn stroke_circle(&mut self, cx: f32, cy: f32, r: f32, width: f32, color: Color) {
        if r <= 0.0 {
            return;
        }
        if let Some(path) = PathBuilder::from_circle(cx, cy, r) {
            let mut paint = Paint::default();
            paint.anti_alias = true;
            paint.set_color(sk(color));
            let stroke = Stroke {
                width,
                ..Default::default()
            };
            self.pixmap
                .stroke_path(&path, &paint, &stroke, Transform::identity(), None);
        }
    }

    pub fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, color: Color) {
        let mut pb = PathBuilder::new();
        pb.move_to(x0, y0);
        pb.line_to(x1, y1);
        if let Some(path) = pb.finish() {
            let mut paint = Paint::default();
            paint.anti_alias = true;
            paint.set_color(sk(color));
            let stroke = Stroke {
                width,
                line_cap: tiny_skia::LineCap::Round,
                ..Default::default()
            };
            self.pixmap
                .stroke_path(&path, &paint, &stroke, Transform::identity(), None);
        }
    }

    /// Stroke (or fill) an arbitrary path with a solid color.
    pub fn stroke_path(&mut self, path: &tiny_skia::Path, width: f32, color: Color, round: bool) {
        let mut paint = Paint::default();
        paint.anti_alias = true;
        paint.set_color(sk(color));
        let stroke = Stroke {
            width,
            line_cap: if round {
                tiny_skia::LineCap::Round
            } else {
                tiny_skia::LineCap::Butt
            },
            line_join: tiny_skia::LineJoin::Round,
            ..Default::default()
        };
        self.pixmap
            .stroke_path(path, &paint, &stroke, Transform::identity(), None);
    }

    pub fn fill_path(&mut self, path: &tiny_skia::Path, color: Color) {
        let mut paint = Paint::default();
        paint.anti_alias = true;
        paint.set_color(sk(color));
        self.pixmap
            .fill_path(path, &paint, FillRule::Winding, Transform::identity(), None);
    }

    /// A soft radial glow built from stacked translucent circles. Cheap and
    /// reliable; falloff is weighted toward the center.
    pub fn soft_glow(&mut self, cx: f32, cy: f32, radius: f32, color: Color, strength: f32) {
        let steps = 56;
        for i in 0..steps {
            let t = i as f32 / steps as f32; // 0 outer .. 1 inner
            let rr = radius * (1.0 - t);
            // Quadratic build-up toward the center, scaled by strength.
            let a = (color.a as f32 / steps as f32 * (0.4 + t * 1.6) * strength)
                .clamp(0.0, 255.0) as u8;
            if a == 0 {
                continue;
            }
            self.fill_circle(cx, cy, rr, color.with_alpha(a));
        }
    }

    /// Draw a soft drop shadow for a rounded rect by rasterizing the shape
    /// into a padded scratch pixmap, box-blurring it, and compositing.
    pub fn drop_shadow(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, shadow: Shadow) {
        if shadow.color.a == 0 {
            return;
        }
        let blur = shadow.blur.max(0.0);
        let pad = blur.ceil() + 4.0;
        let s = shadow.spread;
        let shape_w = (w + 2.0 * s).max(1.0);
        let shape_h = (h + 2.0 * s).max(1.0);
        let tw = (shape_w + 2.0 * pad).ceil() as u32;
        let th = (shape_h + 2.0 * pad).ceil() as u32;
        let mut scratch = match Pixmap::new(tw, th) {
            Some(p) => p,
            None => return,
        };
        if let Some(path) = rounded_rect_path(pad, pad, shape_w, shape_h, (r + s).max(0.0)) {
            let mut paint = Paint::default();
            paint.anti_alias = true;
            paint.set_color(sk(shadow.color));
            scratch
                .fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
        }
        blur_pixmap(&mut scratch, blur);
        let dest_x = (x - s + shadow.dx - pad).round() as i32;
        let dest_y = (y - s + shadow.dy - pad).round() as i32;
        self.pixmap.draw_pixmap(
            dest_x,
            dest_y,
            scratch.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }

    /// Composite another pixmap on top, clipped to `mask`, at the given opacity.
    pub fn draw_pixmap_clipped(&mut self, src: &Pixmap, mask: &Mask, opacity: f32) {
        let paint = PixmapPaint {
            opacity,
            blend_mode: BlendMode::SourceOver,
            quality: FilterQuality::Bilinear,
        };
        self.pixmap
            .draw_pixmap(0, 0, src.as_ref(), &paint, Transform::identity(), Some(mask));
    }

    /// Frosted-glass backdrop: blur a copy of everything drawn so far,
    /// composite it inside the panel's rounded mask, then a translucent tint.
    /// Returns nothing — the caller draws borders/content afterwards.
    pub fn frost(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        tint: Color,
        blur_radius: f32,
    ) {
        let mask = match self.rounded_mask(x, y, w, h, r) {
            Some(m) => m,
            None => return,
        };
        let mut backdrop = self.pixmap.clone();
        blur_pixmap(&mut backdrop, blur_radius);
        self.draw_pixmap_clipped(&backdrop, &mask, 1.0);
        // Tint over the blurred backdrop for the glass color/translucency.
        self.fill_rounded_clipped(x, y, w, h, r, tint, Some(&mask));
    }
}

/// In-place separable box blur (3 passes ≈ Gaussian) over premultiplied RGBA.
pub fn blur_pixmap(pixmap: &mut Pixmap, radius: f32) {
    let r = radius.round() as usize;
    if r == 0 {
        return;
    }
    let w = pixmap.width() as usize;
    let h = pixmap.height() as usize;
    if w == 0 || h == 0 {
        return;
    }
    let data = pixmap.data_mut();
    for _ in 0..3 {
        box_blur_h(data, w, h, r);
        box_blur_v(data, w, h, r);
    }
}

fn box_blur_h(data: &mut [u8], w: usize, h: usize, r: usize) {
    let win = (2 * r + 1) as i32;
    let mut tmp = vec![0u8; w * 4];
    let wi = w as i32;
    for y in 0..h {
        let row = &mut data[y * w * 4..(y + 1) * w * 4];
        for c in 0..4 {
            let mut sum: i32 = 0;
            for k in -(r as i32)..=(r as i32) {
                let xx = k.clamp(0, wi - 1) as usize;
                sum += row[xx * 4 + c] as i32;
            }
            for x in 0..w {
                tmp[x * 4 + c] = (sum / win) as u8;
                let x_add = (x as i32 + r as i32 + 1).clamp(0, wi - 1) as usize;
                let x_sub = (x as i32 - r as i32).clamp(0, wi - 1) as usize;
                sum += row[x_add * 4 + c] as i32 - row[x_sub * 4 + c] as i32;
            }
        }
        row.copy_from_slice(&tmp);
    }
}

fn box_blur_v(data: &mut [u8], w: usize, h: usize, r: usize) {
    let win = (2 * r + 1) as i32;
    let mut tmp = vec![0u8; h * 4];
    let hi = h as i32;
    for x in 0..w {
        for c in 0..4 {
            let mut sum: i32 = 0;
            for k in -(r as i32)..=(r as i32) {
                let yy = k.clamp(0, hi - 1) as usize;
                sum += data[(yy * w + x) * 4 + c] as i32;
            }
            for y in 0..h {
                tmp[y * 4 + c] = (sum / win) as u8;
                let y_add = (y as i32 + r as i32 + 1).clamp(0, hi - 1) as usize;
                let y_sub = (y as i32 - r as i32).clamp(0, hi - 1) as usize;
                sum += data[(y_add * w + x) * 4 + c] as i32 - data[(y_sub * w + x) * 4 + c] as i32;
            }
            for y in 0..h {
                data[(y * w + x) * 4 + c] = tmp[y * 4 + c];
            }
        }
    }
}

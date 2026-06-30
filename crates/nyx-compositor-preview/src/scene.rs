//! Composition of the Nyx OS desktop from design tokens into a [`Canvas`].
//!
//! Everything here reads from a [`DesignSystem`], so re-theming (Obsidian,
//! Paper, a custom TOML) re-skins the entire scene with zero code changes.

use nyx_design::{Appearance, Color, DesignSystem, Shadow, Theme, Typography};
use nyx_ui::{Align, Edges, Node, Rect as UiRect, Size, Style};
use nyx_term::{Color as TermColor, Parser};

use crate::canvas::Canvas;
use crate::icons;
use crate::text::{self, Fonts, TextStyle};

pub struct Scene<'a> {
    ds: DesignSystem,
    fonts: &'a Fonts,
    c: Canvas,
    s: f32,
}

/// Which view of the OS to compose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneKind {
    /// The desktop with the Oracle command palette (the hero shot).
    Desktop,
    /// Settings → Appearance: the live theme customizer.
    Settings,
    /// The Aria AI workspace: multi-provider assistant + permission broker.
    Aria,
    /// A "Nyx Music" app whose interior is laid out by the nyx-ui engine.
    Music,
    /// The lock / login screen.
    Lock,
    /// Control Center — toggles, sliders, and notifications driven by the
    /// nyx-power / nyx-audio / nyx-net / nyx-notify models.
    Control,
    /// A terminal emulator rendering a nyx-term cell grid.
    Terminal,
    /// A Files browser laid out by nyx-ui, populated from a nyx-vfs tree.
    Files,
    /// A Calendar month view driven by nyx-calendar + nyx-time.
    Calendar,
}

impl<'a> Scene<'a> {
    /// Render the chosen view at `w`×`h` device pixels. `scale` maps logical
    /// (token) units to device pixels.
    pub fn render(
        ds: &DesignSystem,
        fonts: &'a Fonts,
        w: u32,
        h: u32,
        scale: f32,
        kind: SceneKind,
    ) -> Canvas {
        let mut scene = Scene {
            ds: ds.clone(),
            fonts,
            c: Canvas::new(w, h),
            s: scale,
        };
        scene.background();
        match kind {
            SceneKind::Desktop => {
                scene.windows();
                scene.menubar();
                scene.dock();
                scene.oracle();
                scene.cursor();
            }
            SceneKind::Settings => {
                scene.menubar();
                scene.settings();
                scene.dock();
            }
            SceneKind::Aria => {
                scene.menubar();
                scene.aria();
                scene.dock();
            }
            SceneKind::Music => {
                scene.menubar();
                scene.music();
                scene.dock();
            }
            SceneKind::Lock => {
                scene.lock_screen();
            }
            SceneKind::Control => {
                scene.windows();
                scene.menubar();
                scene.dock();
                scene.control_center();
            }
            SceneKind::Terminal => {
                scene.menubar();
                scene.terminal();
                scene.dock();
            }
            SceneKind::Files => {
                scene.menubar();
                scene.files_app();
                scene.dock();
            }
            SceneKind::Calendar => {
                scene.menubar();
                scene.calendar_app();
                scene.dock();
            }
        }
        scene.c
    }

    // --- shared chrome ---------------------------------------------------

    /// Drop shadow + frosted backdrop + hairline border + top highlight.
    fn glass_panel(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, tint: Color, shadow: Shadow) {
        let t = self.ds.theme.clone();
        let s = self.s;
        self.c.drop_shadow(x, y, w, h, r, shadow);
        self.c.frost(x, y, w, h, r, tint, px(s, 16.0));
        // Inner top highlight catches the "light".
        let hl = if t.appearance.is_dark() {
            t.ink.with_alpha(26)
        } else {
            Color::WHITE.with_alpha(150)
        };
        self.c
            .line(x + r, y + px(s, 0.75), x + w - r, y + px(s, 0.75), px(s, 1.0), hl);
        // Hairline border.
        let border = if t.appearance.is_dark() {
            t.ink.with_alpha(28)
        } else {
            t.ink.with_alpha(34)
        };
        self.c.stroke_rounded(x, y, w, h, r, px(s, 1.0), border);
    }

    /// A small pill (chip) with text; returns its width.
    fn chip(&mut self, cx_left: f32, cy: f32, label: &str, fg: Color, bg: Color, border: Option<Color>) -> f32 {
        let s = self.s;
        let pad = px(s, 9.0);
        let st = style(&self.ds.typography, s, -1, fg);
        let tw = self.fonts.measure(label, &st);
        let h = px(s, 22.0);
        let w = tw + pad * 2.0;
        let y = cy - h / 2.0;
        self.c.fill_rounded(cx_left, y, w, h, h / 2.0, bg);
        if let Some(b) = border {
            self.c.stroke_rounded(cx_left, y, w, h, h / 2.0, px(s, 1.0), b);
        }
        text::draw_left(&mut self.c, self.fonts, cx_left + pad, cy, label, &st);
        w
    }

    // --- background ------------------------------------------------------

    fn background(&mut self) {
        let t = self.ds.theme.clone();
        let s = self.s;
        let (w, h) = (self.c.width(), self.c.height());

        // Base + gentle vertical gradient (a touch of light up top).
        let top = t.base.mix(t.ink, if t.appearance.is_dark() { 0.06 } else { 0.0 });
        let bottom = t.base.mix(t.ink, if t.appearance.is_dark() { 0.0 } else { 0.03 });
        self.c.fill(t.base);
        self.c.fill_rect_vgrad(0.0, 0.0, w, h, top, bottom);

        // A large, soft luminous bloom — the accent's only quiet appearance.
        let glow = if t.accent == t.ink { t.ink } else { t.accent };
        self.c
            .soft_glow(w * 0.5, h * 0.10, w * 0.55, glow.with_alpha(if t.appearance.is_dark() { 40 } else { 26 }), 0.9);
        self.c
            .soft_glow(w * 0.16, h * 0.0, w * 0.35, t.ink.with_alpha(if t.appearance.is_dark() { 26 } else { 16 }), 0.7);

        // Faint dot grid for texture.
        let step = px(s, 30.0);
        let dot = t.ink.with_alpha(if t.appearance.is_dark() { 9 } else { 12 });
        let r = px(s, 0.9);
        let mut y = step;
        while y < h {
            let mut x = step;
            while x < w {
                self.c.fill_circle(x, y, r, dot);
                x += step;
            }
            y += step;
        }

        // Bottom vignette to ground the dock.
        self.c
            .fill_rect_vgrad(0.0, h * 0.62, w, h * 0.38, Color::rgba(0, 0, 0, 0), Color::rgba(0, 0, 0, if t.appearance.is_dark() { 70 } else { 26 }));
    }

    // --- windows ---------------------------------------------------------

    fn windows(&mut self) {
        let s = self.s;
        // A foreign "Windows" app, translated — sells app compatibility.
        let w2 = px(s, 560.0);
        let h2 = px(s, 360.0);
        let x2 = px(s, 120.0);
        let y2 = px(s, 150.0);
        self.spreadsheet_window(x2, y2, w2, h2);

        // A native Nyx file browser, peeking out to the right of the palette.
        let w1 = px(s, 520.0);
        let h1 = px(s, 340.0);
        let x1 = px(s, 1000.0);
        let y1 = px(s, 470.0);
        self.files_window(x1, y1, w1, h1);
    }

    fn window_titlebar(&mut self, x: f32, y: f32, w: f32, title: &str, badge: Option<&str>) -> f32 {
        let t = self.ds.theme.clone();
        let s = self.s;
        let th = px(s, 38.0);
        // Window control dots (mono).
        icons::window_dots(&mut self.c, x + px(s, 20.0), y + th / 2.0, px(s, 5.5), px(s, 15.0), t.ink_faint);
        // Centered title.
        text::draw_center(&mut self.c, self.fonts, x + w / 2.0, y + th / 2.0, title, &style(&self.ds.typography, s, -1, t.ink_muted).clone());
        // Optional compatibility badge on the right.
        if let Some(b) = badge {
            let st = style(&self.ds.typography, s, -2, t.ink_subtle);
            let bw = self.fonts.measure(b, &st) + px(s, 16.0);
            let bx = x + w - bw - px(s, 14.0);
            self.c.fill_rounded(bx, y + th / 2.0 - px(s, 10.0), bw, px(s, 20.0), px(s, 6.0), t.ink.with_alpha(16));
            self.c.stroke_rounded(bx, y + th / 2.0 - px(s, 10.0), bw, px(s, 20.0), px(s, 6.0), px(s, 1.0), t.ink.with_alpha(28));
            text::draw_center(&mut self.c, self.fonts, bx + bw / 2.0, y + th / 2.0, b, &st);
        }
        // Divider under the title bar.
        self.c.line(x, y + th, x + w, y + th, px(s, 1.0), t.line);
        th
    }

    fn files_window(&mut self, x: f32, y: f32, w: f32, h: f32) {
        let t = self.ds.theme.clone();
        let s = self.s;
        let r = px(s, 16.0);
        self.glass_panel(x, y, w, h, r, t.surface.with_alpha(228), self.ds.elevation.high);
        let th = self.window_titlebar(x, y, w, "Nyx — Projects", None);
        let body_y = y + th;
        let body_h = h - th;

        // Sidebar.
        let sb_w = px(s, 150.0);
        self.c.fill_rounded_clipped(x, body_y, sb_w, body_h, 0.0, t.ink.with_alpha(8), None);
        self.c.line(x + sb_w, body_y, x + sb_w, body_y + body_h, px(s, 1.0), t.line);
        let items = ["Recents", "Projects", "Aria", "Shared", "Trash"];
        let mut iy = body_y + px(s, 26.0);
        for (i, it) in items.iter().enumerate() {
            let sel = i == 1;
            if sel {
                self.c.fill_rounded(x + px(s, 10.0), iy - px(s, 13.0), sb_w - px(s, 20.0), px(s, 26.0), px(s, 7.0), t.ink.with_alpha(20));
            }
            self.c.fill_circle(x + px(s, 24.0), iy, px(s, 3.0), if sel { t.ink } else { t.ink_subtle });
            text::draw_left(&mut self.c, self.fonts, x + px(s, 38.0), iy, it, &style(&self.ds.typography, s, -1, if sel { t.ink } else { t.ink_muted }));
            iy += px(s, 34.0);
        }

        // File rows.
        let rows = [("nyx-design", "12 items"), ("nyx-ai", "9 items"), ("compositor", "6 items"), ("README.md", "4 KB")];
        let rx = x + sb_w + px(s, 18.0);
        let mut ry = body_y + px(s, 28.0);
        for (name, meta) in rows {
            icons::folder(&mut self.c, rx + px(s, 12.0), ry, px(s, 22.0), t.ink_muted);
            text::draw_left(&mut self.c, self.fonts, rx + px(s, 34.0), ry, name, &style(&self.ds.typography, s, 0, t.ink));
            text::draw_right(&mut self.c, self.fonts, x + w - px(s, 20.0), ry, meta, &style(&self.ds.typography, s, -1, t.ink_faint));
            ry += px(s, 40.0);
            self.c.line(rx, ry - px(s, 20.0), x + w - px(s, 18.0), ry - px(s, 20.0), px(s, 1.0), t.line.with_alpha(120));
        }
    }

    fn spreadsheet_window(&mut self, x: f32, y: f32, w: f32, h: f32) {
        let t = self.ds.theme.clone();
        let s = self.s;
        let r = px(s, 16.0);
        self.glass_panel(x, y, w, h, r, t.surface.with_alpha(222), self.ds.elevation.medium);
        let th = self.window_titlebar(x, y, w, "Q3_Model.xlsx", Some("WIN32 · translated"));
        let body_y = y + th;
        let body_h = h - th;

        // Spreadsheet grid.
        let cols = 6;
        let rowsn = 8;
        let gx = x + px(s, 8.0);
        let gw = w - px(s, 16.0);
        let gh = body_h - px(s, 16.0);
        let cw = gw / cols as f32;
        let rh = gh / rowsn as f32;
        let gy = body_y + px(s, 8.0);
        // Header row.
        self.c.fill_rounded_clipped(gx, gy, gw, rh, 0.0, t.ink.with_alpha(12), None);
        for c in 0..=cols {
            let lx = gx + c as f32 * cw;
            self.c.line(lx, gy, lx, gy + gh, px(s, 1.0), t.line.with_alpha(110));
        }
        for rr in 0..=rowsn {
            let ly = gy + rr as f32 * rh;
            self.c.line(gx, ly, gx + gw, ly, px(s, 1.0), t.line.with_alpha(110));
        }
        let headers = ["", "Q1", "Q2", "Q3", "Q4", "FY"];
        for (c, hd) in headers.iter().enumerate() {
            text::draw_center(&mut self.c, self.fonts, gx + cw * (c as f32 + 0.5), gy + rh / 2.0, hd, &style(&self.ds.typography, s, -1, t.ink_muted).bold());
        }
        let labels = ["Revenue", "COGS", "Gross", "Opex", "EBITDA", "Margin", "Cash"];
        for (r_i, lab) in labels.iter().enumerate() {
            let cy = gy + rh * (r_i as f32 + 1.5);
            text::draw_left(&mut self.c, self.fonts, gx + px(s, 8.0), cy, lab, &style(&self.ds.typography, s, -1, t.ink_muted));
            for c in 1..cols {
                let base = 1200 + r_i * 130 + c * 70;
                let val = format!("{}.{}", base / 10, base % 10);
                text::draw_right(&mut self.c, self.fonts, gx + cw * (c as f32 + 1.0) - px(s, 8.0), cy, &val, &style(&self.ds.typography, s, -1, t.ink_subtle).mono());
            }
        }
    }

    // --- menubar ---------------------------------------------------------

    fn menubar(&mut self) {
        let t = self.ds.theme.clone();
        let s = self.s;
        let w = self.c.width();
        let mh = px(s, 30.0);
        self.glass_panel(0.0, -mh, w, mh * 2.0, 0.0, t.surface.with_alpha(180), Shadow::NONE);
        let cy = mh / 2.0;

        // Brand: crescent mark + wordmark.
        let lx = px(s, 20.0);
        let mr = mh * 0.30;
        self.c.fill_circle(lx + mr, cy, mr, t.ink);
        self.c.fill_circle(lx + mr + mr * 0.62, cy - mr * 0.10, mr * 0.86, t.base);
        let brand = style(&self.ds.typography, s, -1, t.ink).bold().tracking(px(s, 2.0));
        text::draw_left(&mut self.c, self.fonts, lx + mr * 2.4, cy, "NYX", &brand);

        // Menu items.
        let mut x = lx + mr * 2.4 + px(s, 52.0);
        for item in ["File", "Edit", "View", "Go", "Window", "Help"] {
            let st = style(&self.ds.typography, s, -1, t.ink_subtle);
            text::draw_left(&mut self.c, self.fonts, x, cy, item, &st);
            x += self.fonts.measure(item, &st) + px(s, 22.0);
        }

        // Right status cluster (laid out right-to-left).
        let mut rx = w - px(s, 20.0);
        let time = "9:41";
        let tst = style(&self.ds.typography, s, -1, t.ink).bold();
        let tw = self.fonts.measure(time, &tst);
        text::draw_right(&mut self.c, self.fonts, rx, cy, time, &tst);
        rx -= tw + px(s, 20.0);

        icons::battery(&mut self.c, rx - px(s, 13.0), cy, px(s, 26.0), px(s, 1.6), t.ink, 0.72);
        rx -= px(s, 40.0);
        icons::wifi(&mut self.c, rx - px(s, 10.0), cy, px(s, 20.0), px(s, 1.6), t.ink);
        rx -= px(s, 34.0);
        icons::search(&mut self.c, rx - px(s, 10.0), cy, px(s, 20.0), px(s, 1.6), t.ink_muted);
        rx -= px(s, 38.0);

        // The ever-present AI presence: "Aria".
        let label = "Aria";
        let st = style(&self.ds.typography, s, -1, t.ink);
        let lw = self.fonts.measure(label, &st);
        let pill_w = lw + px(s, 40.0);
        let pill_x = rx - pill_w;
        let ph = px(s, 22.0);
        self.c.fill_rounded(pill_x, cy - ph / 2.0, pill_w, ph, ph / 2.0, t.ink.with_alpha(14));
        self.c.stroke_rounded(pill_x, cy - ph / 2.0, pill_w, ph, ph / 2.0, px(s, 1.0), t.ink.with_alpha(30));
        icons::sparkle(&mut self.c, pill_x + px(s, 13.0), cy, px(s, 13.0), t.ink);
        text::draw_left(&mut self.c, self.fonts, pill_x + px(s, 23.0), cy, label, &st);
        // Active status dot.
        self.c.fill_circle(pill_x + pill_w - px(s, 11.0), cy, px(s, 2.6), t.positive);

        self.c.line(0.0, mh, w, mh, px(s, 1.0), t.line.with_alpha(140));
    }

    // --- dock ------------------------------------------------------------

    fn dock(&mut self) {
        let t = self.ds.theme.clone();
        let s = self.s;
        let w = self.c.width();
        let h = self.c.height();
        let tile = px(s, 52.0);
        let gap = px(s, 14.0);
        let pad = px(s, 14.0);
        let n_apps = 8;
        let dock_w = n_apps as f32 * tile + (n_apps as f32 - 1.0) * gap + pad * 2.0 + px(s, 40.0);
        let dh = tile + pad * 2.0;
        let dx = (w - dock_w) / 2.0;
        let dy = h - dh - px(s, 18.0);
        self.glass_panel(dx, dy, dock_w, dh, px(s, 22.0), t.surface.with_alpha(170), self.ds.elevation.overlay);

        let cy = dy + dh / 2.0;
        let mut x = dx + pad;
        // (label drawer not shown; just tiles)
        for i in 0..n_apps {
            let tx = x;
            self.app_tile(tx, cy - tile / 2.0, tile, i);
            // Running indicator under a couple apps.
            if i == 0 || i == 5 {
                self.c.fill_circle(tx + tile / 2.0, dy + dh - px(s, 6.0), px(s, 2.4), t.ink_muted);
            }
            x += tile + gap;
        }
        // Separator + trash.
        x += px(s, 2.0);
        self.c.line(x, cy - tile * 0.34, x, cy + tile * 0.34, px(s, 1.0), t.line_strong);
        x += px(s, 22.0);
        self.trash_tile(x, cy - tile / 2.0, tile);
    }

    fn app_tile(&mut self, x: f32, y: f32, size: f32, idx: usize) {
        let t = self.ds.theme.clone();
        let s = self.s;
        let r = size * 0.26;
        let cx = x + size / 2.0;
        let cy = y + size / 2.0;
        let g = size * 0.5;
        match idx {
            // Files
            0 => {
                self.tile_bg(x, y, size, t.surface_raised);
                icons::folder(&mut self.c, cx, cy, g, t.ink);
            }
            // Terminal
            1 => {
                self.tile_bg(x, y, size, t.surface_raised);
                icons::terminal(&mut self.c, cx, cy, size * 0.7, px(s, 2.2), t.surface_raised, t.ink);
            }
            // Browser (globe)
            2 => {
                self.tile_bg(x, y, size, t.surface_raised);
                let rr = size * 0.28;
                self.c.stroke_circle(cx, cy, rr, px(s, 2.0), t.ink);
                self.c.line(cx - rr, cy, cx + rr, cy, px(s, 1.6), t.ink_muted);
                if let Some(p) = ellipse_path(cx, cy, rr * 0.5, rr) {
                    self.c.stroke_path(&p, px(s, 1.6), t.ink_muted, false);
                }
            }
            // Mail (envelope)
            3 => {
                self.tile_bg(x, y, size, t.surface_raised);
                let ew = size * 0.56;
                let eh = size * 0.4;
                self.c.stroke_rounded(cx - ew / 2.0, cy - eh / 2.0, ew, eh, size * 0.06, px(s, 2.0), t.ink);
                self.c.line(cx - ew / 2.0, cy - eh / 2.0, cx, cy + eh * 0.12, px(s, 2.0), t.ink);
                self.c.line(cx + ew / 2.0, cy - eh / 2.0, cx, cy + eh * 0.12, px(s, 2.0), t.ink);
            }
            // Code editor </>
            4 => {
                self.tile_bg(x, y, size, t.surface_raised);
                icons::chevron(&mut self.c, cx - size * 0.14, cy, size * 0.5, px(s, 2.4), t.ink);
                // mirrored chevron
                self.c.line(cx + size * 0.06, cy - size * 0.13, cx + size * 0.22, cy, px(s, 2.4), t.ink);
                self.c.line(cx + size * 0.22, cy, cx + size * 0.06, cy + size * 0.13, px(s, 2.4), t.ink);
            }
            // Aria — the AI app (accent tile)
            5 => {
                self.c.fill_rounded(x, y, size, size, r, t.accent);
                let top = t.accent.mix(Color::WHITE, 0.12);
                self.c.line(x + r, y + px(s, 1.0), x + size - r, y + px(s, 1.0), px(s, 1.0), top.with_alpha(80));
                icons::sparkle_cluster(&mut self.c, cx - size * 0.06, cy - size * 0.04, size * 0.4, t.accent_ink);
            }
            // Settings
            6 => {
                self.tile_bg(x, y, size, t.surface_raised);
                icons::gear(&mut self.c, cx, cy, g, px(s, 2.0), t.ink);
            }
            // Photos (mountain + sun)
            _ => {
                self.tile_bg(x, y, size, t.surface_raised);
                self.c.fill_circle(cx + size * 0.12, cy - size * 0.12, size * 0.07, t.ink);
                let mut pb = tiny_skia::PathBuilder::new();
                pb.move_to(cx - size * 0.26, cy + size * 0.2);
                pb.line_to(cx - size * 0.04, cy - size * 0.06);
                pb.line_to(cx + size * 0.1, cy + size * 0.1);
                pb.line_to(cx + size * 0.26, cy - size * 0.1);
                pb.line_to(cx + size * 0.26, cy + size * 0.2);
                pb.close();
                if let Some(p) = pb.finish() {
                    self.c.fill_path(&p, t.ink_muted);
                }
            }
        }
    }

    fn tile_bg(&mut self, x: f32, y: f32, size: f32, color: Color) {
        let t = self.ds.theme.clone();
        let s = self.s;
        let r = size * 0.26;
        self.c.fill_rounded(x, y, size, size, r, color);
        // top highlight
        self.c.line(x + r, y + px(s, 1.0), x + size - r, y + px(s, 1.0), px(s, 1.0), t.ink.with_alpha(22));
        self.c.stroke_rounded(x, y, size, size, r, px(s, 1.0), t.ink.with_alpha(16));
    }

    fn trash_tile(&mut self, x: f32, y: f32, size: f32) {
        let t = self.ds.theme.clone();
        let s = self.s;
        self.tile_bg(x, y, size, t.surface_raised);
        let cx = x + size / 2.0;
        let cy = y + size / 2.0;
        let w = size * 0.4;
        // lid
        self.c.line(cx - w / 2.0 - px(s, 2.0), cy - size * 0.16, cx + w / 2.0 + px(s, 2.0), cy - size * 0.16, px(s, 2.0), t.ink_muted);
        self.c.line(cx - size * 0.05, cy - size * 0.22, cx + size * 0.05, cy - size * 0.22, px(s, 2.0), t.ink_muted);
        // can
        self.c.stroke_rounded(cx - w / 2.0, cy - size * 0.14, w, size * 0.34, size * 0.04, px(s, 2.0), t.ink_muted);
    }

    // --- the Oracle command palette (hero) ------------------------------

    fn oracle(&mut self) {
        let t = self.ds.theme.clone();
        let s = self.s;
        let w = self.c.width();
        let pw = px(s, 660.0);
        let px0 = (w - pw) / 2.0;
        let py0 = px(s, 150.0);
        let r = px(s, 22.0);

        // Focus the eye: a soft darkening bloom behind the palette.
        self.c.soft_glow(px0 + pw / 2.0, py0 + px(s, 150.0), pw * 0.9, Color::rgba(0, 0, 0, 60), 0.8);

        // Measure total height first (prompt + actions + answer card).
        let prompt_h = px(s, 70.0);
        let row_h = px(s, 52.0);
        let n_rows = 4;
        let label_h = px(s, 30.0);
        let answer_h = px(s, 150.0);
        let total_h = prompt_h + label_h + n_rows as f32 * row_h + px(s, 14.0) + answer_h + px(s, 20.0);

        self.glass_panel(px0, py0, pw, total_h, r, t.overlay.with_alpha(232), self.ds.elevation.overlay);

        let pad = px(s, 22.0);
        let inner_x = px0 + pad;
        let inner_w = pw - pad * 2.0;

        // Prompt row.
        let cy = py0 + prompt_h / 2.0;
        icons::sparkle(&mut self.c, inner_x + px(s, 14.0), cy, px(s, 26.0), t.ink);
        let query = "Summarize today's unread email and draft replies";
        let qstyle = style(&self.ds.typography, s, 2, t.ink);
        let qx = inner_x + px(s, 40.0);
        text::draw_left(&mut self.c, self.fonts, qx, cy, query, &qstyle);
        let qw = self.fonts.measure(query, &qstyle);
        // Caret.
        self.c.fill_rounded(qx + qw + px(s, 3.0), cy - fsz(&self.ds.typography, s, 2) * 0.5, px(s, 2.4), fsz(&self.ds.typography, s, 2), px(s, 1.0), t.accent);
        // Model chip + mic at right.
        let mic_x = px0 + pw - pad - px(s, 14.0);
        icons::mic(&mut self.c, mic_x, cy, px(s, 22.0), px(s, 1.8), t.ink_muted);
        let chip_label = "Claude · Sonnet";
        let cst = style(&self.ds.typography, s, -1, t.ink_muted);
        let cw = self.fonts.measure(chip_label, &cst) + px(s, 34.0);
        let chip_x = mic_x - px(s, 20.0) - cw;
        self.c.fill_rounded(chip_x, cy - px(s, 13.0), cw, px(s, 26.0), px(s, 13.0), t.ink.with_alpha(14));
        icons::sparkle(&mut self.c, chip_x + px(s, 13.0), cy, px(s, 12.0), t.ink_muted);
        text::draw_left(&mut self.c, self.fonts, chip_x + px(s, 24.0), cy, chip_label, &cst);

        self.c.line(px0 + pad, py0 + prompt_h, px0 + pw - pad, py0 + prompt_h, px(s, 1.0), t.line);

        // Section label.
        let mut y = py0 + prompt_h;
        text::draw_left(&mut self.c, self.fonts, inner_x, y + label_h / 2.0, "SUGGESTED ACTIONS", &style(&self.ds.typography, s, -2, t.ink_faint).tracking(px(s, 1.5)).bold());
        y += label_h;

        // Action rows.
        let rows: [(IconKind, &str, &str, &str); 4] = [
            (IconKind::Sparkle, "Draft 3 replies with Aria", "Uses Mail · Calendar · your writing voice", "Run"),
            (IconKind::Folder, "Open ‘Nyx OS’ workspace", "Recent · ~/projects/nyx", ""),
            (IconKind::Gear, "Switch to Paper (light) theme", "Appearance · ⇧⌘L", ""),
            (IconKind::Search, "Search ‘Q3 revenue’ across apps", "Files · Mail · Notes · Spotlight", ""),
        ];
        for (i, (icon, title, sub, action)) in rows.iter().enumerate() {
            let sel = i == 0;
            let row_y = y + i as f32 * row_h;
            let rcy = row_y + row_h / 2.0;
            if sel {
                self.c.fill_rounded(inner_x - px(s, 8.0), row_y + px(s, 4.0), inner_w + px(s, 16.0), row_h - px(s, 8.0), px(s, 12.0), t.accent);
            }
            let icon_color = if sel { t.accent_ink } else { t.ink_muted };
            let icx = inner_x + px(s, 12.0);
            match icon {
                IconKind::Sparkle => icons::sparkle(&mut self.c, icx, rcy, px(s, 20.0), icon_color),
                IconKind::Folder => icons::folder(&mut self.c, icx, rcy, px(s, 20.0), icon_color),
                IconKind::Gear => icons::gear(&mut self.c, icx, rcy, px(s, 20.0), px(s, 1.8), icon_color),
                IconKind::Search => icons::search(&mut self.c, icx, rcy, px(s, 20.0), px(s, 1.8), icon_color),
            }
            let title_color = if sel { t.accent_ink } else { t.ink };
            let sub_color = if sel { t.accent_ink.with_alpha(190) } else { t.ink_faint };
            text::draw_left(&mut self.c, self.fonts, inner_x + px(s, 34.0), rcy - px(s, 9.0), title, &style(&self.ds.typography, s, 0, title_color));
            text::draw_left(&mut self.c, self.fonts, inner_x + px(s, 34.0), rcy + px(s, 11.0), sub, &style(&self.ds.typography, s, -1, sub_color));
            if !action.is_empty() {
                let ax = px0 + pw - pad - px(s, 8.0);
                let st = style(&self.ds.typography, s, -1, t.accent_ink);
                let aw = self.fonts.measure(action, &st);
                text::draw_right(&mut self.c, self.fonts, ax, rcy, action, &st);
                icons::enter_key(&mut self.c, ax - aw - px(s, 14.0), rcy, px(s, 18.0), px(s, 1.6), t.accent_ink);
            } else {
                icons::chevron(&mut self.c, px0 + pw - pad - px(s, 10.0), rcy, px(s, 16.0), px(s, 1.8), t.ink_faint);
            }
        }
        y += n_rows as f32 * row_h + px(s, 14.0);

        // Inline AI answer card.
        let card_x = inner_x;
        let card_w = inner_w;
        self.c.fill_rounded(card_x, y, card_w, answer_h, px(s, 14.0), t.ink.with_alpha(10));
        self.c.stroke_rounded(card_x, y, card_w, answer_h, px(s, 14.0), px(s, 1.0), t.ink.with_alpha(20));
        let ax = card_x + px(s, 16.0);
        let mut ay = y + px(s, 22.0);
        icons::sparkle(&mut self.c, ax + px(s, 2.0), ay, px(s, 14.0), t.ink);
        text::draw_left(&mut self.c, self.fonts, ax + px(s, 16.0), ay, "Aria", &style(&self.ds.typography, s, -1, t.ink).bold());
        // streaming dot
        self.c.fill_circle(ax + px(s, 52.0), ay, px(s, 3.0), t.positive);
        text::draw_left(&mut self.c, self.fonts, ax + px(s, 62.0), ay, "drafting…", &style(&self.ds.typography, s, -1, t.ink_faint));
        ay += px(s, 26.0);
        let lines = [
            "You have 6 unread — 3 need replies. Drafts ready:",
            "•  Acme contract — accepted; proposed Tue 3pm",
            "•  Design review — sent notes, requested the Figma link",
        ];
        for ln in lines {
            text::draw_left(&mut self.c, self.fonts, ax, ay, ln, &style(&self.ds.typography, s, -1, t.ink_muted));
            ay += px(s, 24.0);
        }
        // Footer: on-device + speed chips.
        let fy = y + answer_h - px(s, 20.0);
        let mut fx = ax;
        fx += self.chip(fx, fy, "Llama 3 · on-device", t.ink, t.ink.with_alpha(14), Some(t.ink.with_alpha(26))) + px(s, 8.0);
        fx += self.chip(fx, fy, "1,240 tok/s", t.positive, t.ink.with_alpha(12), None) + px(s, 8.0);
        self.chip(fx, fy, "Private", t.ink_muted, t.ink.with_alpha(12), None);
    }

    // --- Settings → Appearance (the live theme customizer) --------------

    fn settings(&mut self) {
        let t = self.ds.theme.clone();
        let s = self.s;
        let cw = self.c.width();
        // The Settings window.
        let x = px(s, 150.0);
        let y = px(s, 86.0);
        let w = cw - x * 2.0;
        let h = px(s, 664.0);
        self.glass_panel(x, y, w, h, px(s, 20.0), t.overlay.with_alpha(236), self.ds.elevation.overlay);
        let th = self.window_titlebar(x, y, w, "Settings", None);

        // Sidebar.
        let sb_w = px(s, 232.0);
        let body_y = y + th;
        let body_h = h - th;
        self.c.fill_rounded_clipped(x, body_y, sb_w, body_h, 0.0, t.ink.with_alpha(7), None);
        self.c.line(x + sb_w, body_y, x + sb_w, body_y + body_h, px(s, 1.0), t.line);
        let cats = [
            "General", "Appearance", "Aria & AI", "Privacy", "Compatibility", "Sound", "Network", "About",
        ];
        let mut iy = body_y + px(s, 30.0);
        for (i, c) in cats.iter().enumerate() {
            let sel = i == 1;
            if sel {
                self.c.fill_rounded(x + px(s, 12.0), iy - px(s, 16.0), sb_w - px(s, 24.0), px(s, 32.0), px(s, 9.0), t.accent);
            }
            let fg = if sel { t.accent_ink } else { t.ink_muted };
            self.c.fill_circle(x + px(s, 28.0), iy, px(s, 3.2), fg);
            text::draw_left(&mut self.c, self.fonts, x + px(s, 44.0), iy, c, &style(&self.ds.typography, s, 0, fg));
            iy += px(s, 40.0);
        }

        // Content pane.
        let cx0 = x + sb_w + px(s, 34.0);
        let cright = x + w - px(s, 34.0);
        let mut cy = body_y + px(s, 40.0);
        text::draw_left(&mut self.c, self.fonts, cx0, cy, "Appearance", &style(&self.ds.typography, s, 3, t.ink).bold());
        // Live contrast badge, right-aligned.
        let badge = format!("Contrast AAA · {:.1}:1", t.ink_contrast());
        let bst = style(&self.ds.typography, s, -1, t.positive);
        let bw = self.fonts.measure(&badge, &bst) + px(s, 20.0);
        self.c.fill_rounded(cright - bw, cy - px(s, 13.0), bw, px(s, 26.0), px(s, 13.0), t.ink.with_alpha(14));
        text::draw_left(&mut self.c, self.fonts, cright - bw + px(s, 10.0), cy, &badge, &bst);
        cy += px(s, 44.0);

        // THEME cards.
        self.section_label(cx0, cy, "THEME");
        cy += px(s, 26.0);
        let nocturne = Theme::mono(
            "Nocturne",
            Color::from_hex("#0B0D12").unwrap(),
            Color::from_hex("#ECEDF4").unwrap(),
            Appearance::Dark,
        )
        .with_accent(Color::from_hex("#7C9CFF").unwrap());
        let themes = [Theme::obsidian(), Theme::paper(), Theme::graphite(), nocturne];
        let card_gap = px(s, 18.0);
        let card_w = (cright - cx0 - card_gap * 3.0) / 4.0;
        let card_h = px(s, 118.0);
        for (i, th) in themes.iter().enumerate() {
            let tx = cx0 + i as f32 * (card_w + card_gap);
            let selected = th.name == t.name;
            self.theme_card(tx, cy, card_w, card_h, th, selected);
        }
        cy += card_h + px(s, 38.0);

        // PALETTE swatches.
        self.section_label(cx0, cy, "PALETTE");
        cy += px(s, 30.0);
        let sw = px(s, 40.0);
        self.labeled_swatch(cx0, cy, sw, t.base_seed, "Base", &t.base_seed.to_hex());
        self.labeled_swatch(cx0 + px(s, 150.0), cy, sw, t.ink_seed, "Ink", &t.ink_seed.to_hex());
        // Accent options.
        text::draw_left(&mut self.c, self.fonts, cx0 + px(s, 300.0), cy + sw / 2.0 - px(s, 22.0), "Accent", &style(&self.ds.typography, s, -1, t.ink_faint));
        let accents = [
            t.ink, // pure mono
            Color::from_hex("#7C9CFF").unwrap(),
            Color::from_hex("#E8C9A0").unwrap(),
            Color::from_hex("#A8E6B0").unwrap(),
            Color::from_hex("#F2A6B3").unwrap(),
        ];
        for (i, a) in accents.iter().enumerate() {
            let ax = cx0 + px(s, 300.0) + i as f32 * px(s, 52.0);
            let ay = cy + px(s, 4.0);
            self.swatch(ax, ay, px(s, 34.0), *a, a.to_hex() == t.accent.to_hex());
        }
        cy += sw + px(s, 36.0);

        // DERIVED RAMP — the two-seed monochrome derivation, visualized.
        self.section_label(cx0, cy, "DERIVED RAMP  ·  base → ink");
        cy += px(s, 22.0);
        self.ramp_strip(cx0, cy, cright - cx0, px(s, 26.0));
        cy += px(s, 26.0 + 34.0);

        // SHAPE & DENSITY sliders.
        self.section_label(cx0, cy, "SHAPE & DENSITY");
        cy += px(s, 30.0);
        let col_w = (cright - cx0 - px(s, 60.0)) / 3.0;
        self.slider(cx0, cy, col_w, (self.ds.radii.md / 24.0).clamp(0.05, 1.0), "Corner radius", &format!("{:.0}", self.ds.radii.md));
        self.slider(cx0 + col_w + px(s, 30.0), cy, col_w, (self.ds.spacing.unit / 8.0).clamp(0.05, 1.0), "Density", &format!("{:.0}", self.ds.spacing.unit));
        self.slider(cx0 + (col_w + px(s, 30.0)) * 2.0, cy, col_w, ((self.ds.typography.scale_ratio - 1.0) / 0.4).clamp(0.05, 1.0), "Type scale", &format!("{:.2}", self.ds.typography.scale_ratio));
        cy += px(s, 56.0);

        // EFFECTS switches.
        self.section_label(cx0, cy, "EFFECTS");
        cy += px(s, 28.0);
        let effects = [("Frosted glass", true), ("Dot grid", true), ("Vignette", true), ("Reduce motion", false)];
        let mut ex = cx0;
        for (label, on) in effects {
            ex += self.switch(ex, cy, on, label) + px(s, 34.0);
        }
    }

    fn section_label(&mut self, x: f32, y: f32, label: &str) {
        let s = self.s;
        let t = self.ds.theme.clone();
        text::draw_left(&mut self.c, self.fonts, x, y, label, &style(&self.ds.typography, s, -2, t.ink_faint).bold().tracking(px(s, 1.5)));
    }

    fn swatch(&mut self, x: f32, y: f32, size: f32, color: Color, selected: bool) {
        let s = self.s;
        let t = self.ds.theme.clone();
        self.c.fill_rounded(x, y, size, size, px(s, 8.0), color);
        self.c.stroke_rounded(x, y, size, size, px(s, 8.0), px(s, 1.0), t.line_strong);
        if selected {
            self.c.stroke_rounded(x - px(s, 3.5), y - px(s, 3.5), size + px(s, 7.0), size + px(s, 7.0), px(s, 11.0), px(s, 2.0), t.accent);
        }
    }

    fn labeled_swatch(&mut self, x: f32, y: f32, size: f32, color: Color, label: &str, hex: &str) {
        let s = self.s;
        let t = self.ds.theme.clone();
        self.swatch(x, y, size, color, false);
        text::draw_left(&mut self.c, self.fonts, x + size + px(s, 12.0), y + size / 2.0 - px(s, 9.0), label, &style(&self.ds.typography, s, -1, t.ink));
        text::draw_left(&mut self.c, self.fonts, x + size + px(s, 12.0), y + size / 2.0 + px(s, 9.0), hex, &style(&self.ds.typography, s, -2, t.ink_faint).mono());
    }

    fn ramp_strip(&mut self, x: f32, y: f32, w: f32, h: f32) {
        let s = self.s;
        let t = self.ds.theme.clone();
        let stops = [
            t.base, t.surface, t.surface_raised, t.overlay, t.line, t.line_strong, t.ink_faint, t.ink_subtle, t.ink_muted, t.ink,
        ];
        let n = stops.len();
        let r = px(s, 8.0);
        if let Some(mask) = self.c.rounded_mask(x, y, w, h, r) {
            let cell = w / n as f32;
            for (i, c) in stops.iter().enumerate() {
                self.c.fill_rounded_clipped(x + i as f32 * cell, y, cell + 1.0, h, 0.0, *c, Some(&mask));
            }
        }
        self.c.stroke_rounded(x, y, w, h, r, px(s, 1.0), t.line_strong);
    }

    fn slider(&mut self, x: f32, y: f32, w: f32, frac: f32, label: &str, value: &str) {
        let s = self.s;
        let t = self.ds.theme.clone();
        text::draw_left(&mut self.c, self.fonts, x, y, label, &style(&self.ds.typography, s, -1, t.ink_muted));
        text::draw_right(&mut self.c, self.fonts, x + w, y, value, &style(&self.ds.typography, s, -1, t.ink).mono());
        let ty = y + px(s, 22.0);
        self.c.line(x, ty, x + w, ty, px(s, 3.0), t.line_strong);
        let kx = x + w * frac.clamp(0.0, 1.0);
        self.c.line(x, ty, kx, ty, px(s, 3.0), t.accent);
        self.c.fill_circle(kx, ty, px(s, 8.0), t.accent);
        self.c.fill_circle(kx, ty, px(s, 3.5), t.accent_ink);
    }

    /// Draws a labeled toggle and returns its total width (track + label).
    fn switch(&mut self, x: f32, cy: f32, on: bool, label: &str) -> f32 {
        let s = self.s;
        let t = self.ds.theme.clone();
        let tw = px(s, 42.0);
        let tht = px(s, 24.0);
        let track = if on { t.accent } else { t.ink.with_alpha(34) };
        self.c.fill_rounded(x, cy - tht / 2.0, tw, tht, tht / 2.0, track);
        let knob_cx = if on { x + tw - tht / 2.0 } else { x + tht / 2.0 };
        let knob_col = if on { t.accent_ink } else { t.ink_muted };
        self.c.fill_circle(knob_cx, cy, tht / 2.0 - px(s, 3.0), knob_col);
        let lst = style(&self.ds.typography, s, -1, t.ink);
        text::draw_left(&mut self.c, self.fonts, x + tw + px(s, 10.0), cy, label, &lst);
        tw + px(s, 10.0) + self.fonts.measure(label, &lst)
    }

    fn theme_card(&mut self, x: f32, y: f32, w: f32, h: f32, theme: &Theme, selected: bool) {
        let s = self.s;
        let cur = self.ds.theme.clone();
        let r = px(s, 12.0);
        // Mini desktop preview using the card's own theme.
        self.c.fill_rounded(x, y, w, h - px(s, 26.0), r, theme.base);
        if let Some(mask) = self.c.rounded_mask(x, y, w, h - px(s, 26.0), r) {
            let pad = px(s, 12.0);
            // top bar
            self.c.fill_rounded_clipped(x, y, w, px(s, 14.0), 0.0, theme.surface, Some(&mask));
            // title + subtitle blocks
            self.c.fill_rounded_clipped(x + pad, y + px(s, 26.0), w * 0.5, px(s, 7.0), 0.0, theme.ink, Some(&mask));
            self.c.fill_rounded_clipped(x + pad, y + px(s, 40.0), w * 0.34, px(s, 6.0), 0.0, theme.ink_muted, Some(&mask));
            // a selected-row accent bar
            self.c.fill_rounded_clipped(x + pad, y + h - px(s, 60.0), w - pad * 2.0, px(s, 16.0), 0.0, theme.accent, Some(&mask));
        }
        let border = if selected { cur.accent } else { cur.line_strong };
        let bw = if selected { px(s, 2.0) } else { px(s, 1.0) };
        self.c.stroke_rounded(x, y, w, h - px(s, 26.0), r, bw, border);
        if selected {
            let cxp = x + w - px(s, 16.0);
            let cyp = y + px(s, 16.0);
            self.c.fill_circle(cxp, cyp, px(s, 9.0), cur.accent);
            icons::check(&mut self.c, cxp, cyp, px(s, 16.0), px(s, 2.0), cur.accent_ink);
        }
        // Name label under the card.
        text::draw_center(&mut self.c, self.fonts, x + w / 2.0, y + h - px(s, 10.0), &theme.name, &style(&self.ds.typography, s, -1, if selected { cur.ink } else { cur.ink_muted }));
    }

    // --- Aria: the AI workspace (assistant + provider routing + broker) --

    fn aria(&mut self) {
        let t = self.ds.theme.clone();
        let s = self.s;
        let cw = self.c.width();
        let x = px(s, 120.0);
        let y = px(s, 84.0);
        let w = cw - x * 2.0;
        let h = px(s, 700.0);
        self.glass_panel(x, y, w, h, px(s, 20.0), t.overlay.with_alpha(236), self.ds.elevation.overlay);
        let th = self.window_titlebar(x, y, w, "Aria", Some("private · on-device"));
        let body_y = y + th;
        let body_h = h - th;

        let lr = px(s, 244.0); // left rail (threads)
        let rr = px(s, 244.0); // right rail (context)
        let cx0 = x + lr; // center pane left edge
        let cx1 = x + w - rr; // center pane right edge

        // Header strip (thread title + provider/policy routing).
        let hh = px(s, 60.0);
        let hcy = body_y + hh / 2.0;
        text::draw_left(&mut self.c, self.fonts, cx0 + px(s, 24.0), hcy - px(s, 9.0), "Unread email triage", &style(&self.ds.typography, s, 1, t.ink).bold());
        text::draw_left(&mut self.c, self.fonts, cx0 + px(s, 24.0), hcy + px(s, 13.0), "6 messages · just now", &style(&self.ds.typography, s, -1, t.ink_faint));
        // Policy segmented control, right-aligned; provider chip to its left.
        let seg_labels = ["Private", "Balanced", "Best"];
        let seg_w = self.segmented_width(&seg_labels);
        let seg_x = cx1 - px(s, 24.0) - seg_w;
        self.segmented(seg_x, hcy, &seg_labels, 0);
        self.provider_chip(seg_x - px(s, 14.0), hcy, "Auto → Llama 3 · on-device", true);
        self.c.line(cx0, body_y + hh, cx1, body_y + hh, px(s, 1.0), t.line);

        // Left rail — threads.
        self.c.fill_rounded_clipped(x, body_y, lr, body_h, 0.0, t.ink.with_alpha(6), None);
        self.c.line(x + lr, body_y, x + lr, body_y + body_h, px(s, 1.0), t.line);
        self.section_label(x + px(s, 22.0), body_y + px(s, 30.0), "THREADS");
        let threads = [
            "Unread email triage",
            "Refactor the renderer",
            "Trip to Kyoto",
            "Q3 board deck",
            "Explain Rust lifetimes",
        ];
        let mut ty = body_y + px(s, 62.0);
        for (i, th_name) in threads.iter().enumerate() {
            let sel = i == 0;
            if sel {
                self.c.fill_rounded(x + px(s, 12.0), ty - px(s, 17.0), lr - px(s, 24.0), px(s, 34.0), px(s, 9.0), t.accent);
            }
            let fg = if sel { t.accent_ink } else { t.ink_muted };
            icons::sparkle(&mut self.c, x + px(s, 28.0), ty, px(s, 11.0), if sel { t.accent_ink } else { t.ink_faint });
            text::draw_left(&mut self.c, self.fonts, x + px(s, 44.0), ty, th_name, &style(&self.ds.typography, s, -1, fg));
            ty += px(s, 42.0);
        }

        // Right rail — context Aria may use (the permission surface).
        self.c.fill_rounded_clipped(cx1, body_y, rr, body_h, 0.0, t.ink.with_alpha(6), None);
        self.c.line(cx1, body_y, cx1, body_y + body_h, px(s, 1.0), t.line);
        self.section_label(cx1 + px(s, 22.0), body_y + px(s, 30.0), "CONTEXT ARIA CAN USE");
        let ctx = [("Mail", true), ("Calendar", true), ("Files", true), ("Browser", false), ("Camera", false)];
        let mut ry = body_y + px(s, 66.0);
        for (label, on) in ctx {
            self.context_row(cx1 + px(s, 22.0), ry, rr - px(s, 44.0), label, on);
            ry += px(s, 44.0);
        }
        // Privacy caption.
        icons::check(&mut self.c, cx1 + px(s, 26.0), body_y + body_h - px(s, 40.0), px(s, 14.0), px(s, 2.0), t.positive);
        text::draw_left(&mut self.c, self.fonts, cx1 + px(s, 38.0), body_y + body_h - px(s, 40.0), "On-device — nothing leaves", &style(&self.ds.typography, s, -2, t.ink_faint));
        text::draw_left(&mut self.c, self.fonts, cx1 + px(s, 38.0), body_y + body_h - px(s, 24.0), "your Mac.", &style(&self.ds.typography, s, -2, t.ink_faint));

        // Center — the conversation.
        let cpad = px(s, 26.0);
        let conv_l = cx0 + cpad;
        let conv_r = cx1 - cpad;
        let conv_w = conv_r - conv_l;
        let mut cy = body_y + hh + px(s, 28.0);

        // User bubble (right-aligned).
        let ut = "Summarize today's unread email and draft replies.";
        let ust = style(&self.ds.typography, s, 0, t.ink);
        let bub_w = self.fonts.measure(ut, &ust) + px(s, 30.0);
        let bub_h = px(s, 42.0);
        let bx = conv_r - bub_w;
        self.c.fill_rounded(bx, cy, bub_w, bub_h, px(s, 14.0), t.surface_raised);
        text::draw_left(&mut self.c, self.fonts, bx + px(s, 15.0), cy + bub_h / 2.0, ut, &ust);
        cy += bub_h + px(s, 26.0);

        // Aria reply.
        self.c.fill_circle(conv_l + px(s, 13.0), cy + px(s, 1.0), px(s, 13.0), t.ink);
        icons::sparkle(&mut self.c, conv_l + px(s, 13.0), cy + px(s, 1.0), px(s, 15.0), t.base);
        text::draw_left(&mut self.c, self.fonts, conv_l + px(s, 34.0), cy + px(s, 1.0), "Aria", &style(&self.ds.typography, s, -1, t.ink).bold());
        cy += px(s, 30.0);
        let lines = [
            "You have 6 unread — 3 need replies. I drafted them:",
            "•  Acme — accepted; proposed Tue 3pm",
            "•  Design review — sent notes, asked for the Figma link",
            "•  Standup — shared today's blockers",
        ];
        for ln in lines {
            text::draw_left(&mut self.c, self.fonts, conv_l, cy, ln, &style(&self.ds.typography, s, 0, t.ink_muted));
            cy += px(s, 27.0);
        }
        cy += px(s, 10.0);

        // Agentic action card — the permission broker in action.
        let card_h = px(s, 84.0);
        self.c.fill_rounded(conv_l, cy, conv_w, card_h, px(s, 14.0), t.ink.with_alpha(12));
        self.c.stroke_rounded(conv_l, cy, conv_w, card_h, px(s, 14.0), px(s, 1.5), t.accent.with_alpha(150));
        icons::sparkle(&mut self.c, conv_l + px(s, 24.0), cy + px(s, 30.0), px(s, 20.0), t.accent);
        text::draw_left(&mut self.c, self.fonts, conv_l + px(s, 46.0), cy + px(s, 24.0), "Aria wants to send 3 emails on your behalf", &style(&self.ds.typography, s, 0, t.ink).bold());
        text::draw_left(&mut self.c, self.fonts, conv_l + px(s, 46.0), cy + px(s, 46.0), "Permission broker · Mail · review before sending", &style(&self.ds.typography, s, -1, t.ink_faint));
        // Buttons (right-aligned): Deny (outline) then Allow once (accent).
        let allow = "Allow once";
        let ast = style(&self.ds.typography, s, -1, t.accent_ink);
        let aw = self.fonts.measure(allow, &ast) + px(s, 26.0);
        let ax = conv_l + conv_w - px(s, 16.0) - aw;
        let abh = px(s, 32.0);
        let aby = cy + card_h - abh - px(s, 14.0);
        self.c.fill_rounded(ax, aby, aw, abh, px(s, 9.0), t.accent);
        text::draw_center(&mut self.c, self.fonts, ax + aw / 2.0, aby + abh / 2.0, allow, &ast);
        let deny = "Deny";
        let dst = style(&self.ds.typography, s, -1, t.ink_muted);
        let dw = self.fonts.measure(deny, &dst) + px(s, 24.0);
        let dx = ax - px(s, 10.0) - dw;
        self.c.stroke_rounded(dx, aby, dw, abh, px(s, 9.0), px(s, 1.0), t.line_strong);
        text::draw_center(&mut self.c, self.fonts, dx + dw / 2.0, aby + abh / 2.0, deny, &dst);
        cy += card_h + px(s, 22.0);

        text::draw_left(&mut self.c, self.fonts, conv_l, cy, "Want me to schedule the Acme call too?", &style(&self.ds.typography, s, 0, t.ink_muted));

        // Composer.
        let pill_h = px(s, 48.0);
        let comp_y = body_y + body_h - pill_h - px(s, 22.0);
        // Capability tool chips above the input.
        let tools = ["Search", "Code", "Vision", "Files", "Long context"];
        let mut tx = conv_l;
        for tool in tools {
            tx += self.chip(tx, comp_y - px(s, 26.0), tool, t.ink_muted, t.ink.with_alpha(12), Some(t.ink.with_alpha(26))) + px(s, 8.0);
        }
        self.c.fill_rounded(conv_l, comp_y, conv_w, pill_h, pill_h / 2.0, t.ink.with_alpha(10));
        self.c.stroke_rounded(conv_l, comp_y, conv_w, pill_h, pill_h / 2.0, px(s, 1.0), t.ink.with_alpha(26));
        icons::mic(&mut self.c, conv_l + px(s, 26.0), comp_y + pill_h / 2.0, px(s, 20.0), px(s, 1.8), t.ink_muted);
        text::draw_left(&mut self.c, self.fonts, conv_l + px(s, 48.0), comp_y + pill_h / 2.0, "Message Aria…", &style(&self.ds.typography, s, 0, t.ink_faint));
        self.send_button(conv_r - px(s, 26.0), comp_y + pill_h / 2.0, px(s, 16.0));
    }

    fn segmented_width(&self, labels: &[&str]) -> f32 {
        let s = self.s;
        let st = style(&self.ds.typography, s, -1, Color::WHITE);
        labels.iter().map(|l| self.fonts.measure(l, &st) + px(s, 28.0)).sum()
    }

    fn segmented(&mut self, x: f32, cy: f32, labels: &[&str], selected: usize) {
        let s = self.s;
        let t = self.ds.theme.clone();
        let h = px(s, 30.0);
        let st0 = style(&self.ds.typography, s, -1, t.ink_muted);
        let widths: Vec<f32> = labels.iter().map(|l| self.fonts.measure(l, &st0) + px(s, 28.0)).collect();
        let total: f32 = widths.iter().sum();
        self.c.fill_rounded(x, cy - h / 2.0, total, h, h / 2.0, t.ink.with_alpha(14));
        let mut sx = x;
        for (i, l) in labels.iter().enumerate() {
            let wseg = widths[i];
            let fg = if i == selected {
                self.c.fill_rounded(sx + px(s, 2.0), cy - h / 2.0 + px(s, 2.0), wseg - px(s, 4.0), h - px(s, 4.0), (h - px(s, 4.0)) / 2.0, t.accent);
                t.accent_ink
            } else {
                t.ink_muted
            };
            text::draw_center(&mut self.c, self.fonts, sx + wseg / 2.0, cy, l, &style(&self.ds.typography, s, -1, fg));
            sx += wseg;
        }
    }

    fn provider_chip(&mut self, right_x: f32, cy: f32, label: &str, active: bool) {
        let s = self.s;
        let t = self.ds.theme.clone();
        let st = style(&self.ds.typography, s, -1, t.ink);
        let w = self.fonts.measure(label, &st) + px(s, 40.0);
        let x = right_x - w;
        let hh = px(s, 30.0);
        self.c.fill_rounded(x, cy - hh / 2.0, w, hh, hh / 2.0, t.ink.with_alpha(12));
        self.c.stroke_rounded(x, cy - hh / 2.0, w, hh, hh / 2.0, px(s, 1.0), t.ink.with_alpha(26));
        let dot = if active { t.positive } else { t.ink_faint };
        self.c.fill_circle(x + px(s, 14.0), cy, px(s, 3.2), dot);
        text::draw_left(&mut self.c, self.fonts, x + px(s, 24.0), cy, label, &st);
    }

    fn context_row(&mut self, x: f32, cy: f32, w: f32, label: &str, on: bool) {
        let s = self.s;
        let t = self.ds.theme.clone();
        text::draw_left(&mut self.c, self.fonts, x, cy, label, &style(&self.ds.typography, s, -1, t.ink));
        let tw = px(s, 38.0);
        let tht = px(s, 22.0);
        let sx = x + w - tw;
        let track = if on { t.accent } else { t.ink.with_alpha(34) };
        self.c.fill_rounded(sx, cy - tht / 2.0, tw, tht, tht / 2.0, track);
        let knob_cx = if on { sx + tw - tht / 2.0 } else { sx + tht / 2.0 };
        let knob = if on { t.accent_ink } else { t.ink_muted };
        self.c.fill_circle(knob_cx, cy, tht / 2.0 - px(s, 3.0), knob);
    }

    fn send_button(&mut self, cx: f32, cy: f32, r: f32) {
        let s = self.s;
        let t = self.ds.theme.clone();
        self.c.fill_circle(cx, cy, r, t.accent);
        // Up arrow.
        self.c.line(cx, cy + r * 0.42, cx, cy - r * 0.42, px(s, 2.0), t.accent_ink);
        self.c.line(cx, cy - r * 0.42, cx - r * 0.34, cy - r * 0.04, px(s, 2.0), t.accent_ink);
        self.c.line(cx, cy - r * 0.42, cx + r * 0.34, cy - r * 0.04, px(s, 2.0), t.accent_ink);
    }

    // --- "Nyx Music": an app laid out by the nyx-ui engine ---------------

    fn music(&mut self) {
        let t = self.ds.theme.clone();
        let s = self.s;
        let cw = self.c.width();
        let x = px(s, 120.0);
        let y = px(s, 92.0);
        let w = cw - x * 2.0;
        let h = px(s, 672.0);
        self.glass_panel(x, y, w, h, px(s, 20.0), t.overlay.with_alpha(238), self.ds.elevation.overlay);
        let th = self.window_titlebar(x, y, w, "Nyx Music", None);
        let content = UiRect::new(x, y + th, w, h - th);

        // Build the interior as a nyx-ui tree (sizes in device pixels). Every
        // rectangle below is positioned by the layout engine, not by hand.
        let nav_items: Vec<Node> = (0..6)
            .map(|i| {
                Node::leaf(0.0, 0.0)
                    .styled(Style::default().width(Size::Flex(1.0)).height(Size::Fixed(px(s, 34.0))))
                    .key(format!("nav{i}"))
            })
            .collect();
        let sidebar = Node::new(
            Style::column()
                .cross_align(Align::Stretch)
                .gap(px(s, 3.0))
                .padding(Edges::all(px(s, 12.0)))
                .width(Size::Fixed(px(s, 210.0))),
            nav_items,
        )
        .key("sidebar");

        let header = Node::leaf(0.0, 0.0)
            .styled(Style::default().width(Size::Flex(1.0)).height(Size::Fixed(px(s, 150.0))))
            .key("header");
        let tracks: Vec<Node> = (0..7)
            .map(|i| {
                Node::leaf(0.0, 0.0)
                    .styled(Style::default().width(Size::Flex(1.0)).height(Size::Fixed(px(s, 42.0))))
                    .key(format!("trk{i}"))
            })
            .collect();
        let tracklist = Node::new(
            Style::column()
                .cross_align(Align::Stretch)
                .gap(px(s, 2.0))
                .padding(Edges::symmetric(px(s, 8.0), px(s, 18.0)))
                .width(Size::Flex(1.0))
                .height(Size::Flex(1.0)),
            tracks,
        )
        .key("tracklist");
        let main_col = Node::new(
            Style::column().cross_align(Align::Stretch).width(Size::Flex(1.0)).height(Size::Flex(1.0)),
            vec![header, tracklist],
        );
        let body = Node::new(
            Style::row().cross_align(Align::Stretch).width(Size::Flex(1.0)).height(Size::Flex(1.0)),
            vec![sidebar, main_col],
        );
        let toolbar = Node::leaf(0.0, 0.0)
            .styled(Style::default().width(Size::Flex(1.0)).height(Size::Fixed(px(s, 52.0))))
            .key("toolbar");
        let nowplaying = Node::leaf(0.0, 0.0)
            .styled(Style::default().width(Size::Flex(1.0)).height(Size::Fixed(px(s, 84.0))))
            .key("nowplaying");
        let interior = Node::new(
            Style::column().cross_align(Align::Stretch).width(Size::Flex(1.0)).height(Size::Flex(1.0)),
            vec![toolbar, body, nowplaying],
        );

        let layout = interior.layout(content);
        let get = |k: &str| layout.find(k).map(|b| b.rect);

        // Sidebar background + divider.
        if let Some(r) = get("sidebar") {
            self.c.fill_rounded_clipped(r.x, r.y, r.w, r.h, 0.0, t.ink.with_alpha(8), None);
            self.c.line(r.x + r.w, r.y, r.x + r.w, r.y + r.h, px(s, 1.0), t.line);
        }
        let nav_labels = ["Listen Now", "Browse", "Radio", "Library", "Recently Added", "Favorites"];
        for i in 0..6 {
            if let Some(r) = get(&format!("nav{i}")) {
                let sel = i == 0;
                if sel {
                    self.c.fill_rounded(r.x, r.y, r.w, r.h, px(s, 8.0), t.accent);
                }
                let fg = if sel { t.accent_ink } else { t.ink_muted };
                self.c.fill_circle(r.x + px(s, 14.0), r.y + r.h / 2.0, px(s, 3.0), fg);
                text::draw_left(&mut self.c, self.fonts, r.x + px(s, 28.0), r.y + r.h / 2.0, nav_labels[i], &style(&self.ds.typography, s, -1, fg));
            }
        }

        // Toolbar: a search pill and a divider.
        if let Some(r) = get("toolbar") {
            let pill_w = px(s, 280.0);
            let pill_h = px(s, 30.0);
            let pcy = r.y + r.h / 2.0;
            self.c.fill_rounded(r.x + px(s, 18.0), pcy - pill_h / 2.0, pill_w, pill_h, pill_h / 2.0, t.ink.with_alpha(12));
            icons::search(&mut self.c, r.x + px(s, 34.0), pcy, px(s, 16.0), px(s, 1.6), t.ink_faint);
            text::draw_left(&mut self.c, self.fonts, r.x + px(s, 50.0), pcy, "Search your library", &style(&self.ds.typography, s, -1, t.ink_faint));
            self.c.line(r.x, r.y + r.h, r.x + r.w, r.y + r.h, px(s, 1.0), t.line);
        }

        // Header: album art + titles + play button.
        if let Some(r) = get("header") {
            let pad = px(s, 18.0);
            let art = r.h - pad * 2.0;
            self.c.fill_rounded_vgrad(r.x + pad, r.y + pad, art, art, px(s, 12.0), t.surface_raised, t.surface);
            self.c.stroke_rounded(r.x + pad, r.y + pad, art, art, px(s, 12.0), px(s, 1.0), t.ink.with_alpha(20));
            self.c.stroke_circle(r.x + pad + art / 2.0, r.y + pad + art / 2.0, art * 0.28, px(s, 2.0), t.ink_muted);
            self.c.fill_circle(r.x + pad + art / 2.0, r.y + pad + art / 2.0, px(s, 4.0), t.ink);
            let tx = r.x + pad + art + px(s, 20.0);
            text::draw_left(&mut self.c, self.fonts, tx, r.y + pad + px(s, 12.0), "ALBUM", &style(&self.ds.typography, s, -2, t.ink_faint).bold().tracking(px(s, 1.5)));
            text::draw_left(&mut self.c, self.fonts, tx, r.y + pad + px(s, 40.0), "Monochrome Dreams", &style(&self.ds.typography, s, 3, t.ink).bold());
            text::draw_left(&mut self.c, self.fonts, tx, r.y + pad + px(s, 70.0), "Aria & The Compositors · 2026 · 12 songs", &style(&self.ds.typography, s, -1, t.ink_muted));
            let pw = px(s, 112.0);
            let ph = px(s, 34.0);
            let py = r.y + pad + px(s, 92.0);
            self.c.fill_rounded(tx, py, pw, ph, ph / 2.0, t.accent);
            let cxp = tx + px(s, 22.0);
            let cyp = py + ph / 2.0;
            let tr = px(s, 6.0);
            let mut pb = tiny_skia::PathBuilder::new();
            pb.move_to(cxp - tr * 0.7, cyp - tr);
            pb.line_to(cxp + tr, cyp);
            pb.line_to(cxp - tr * 0.7, cyp + tr);
            pb.close();
            if let Some(p) = pb.finish() {
                self.c.fill_path(&p, t.accent_ink);
            }
            text::draw_left(&mut self.c, self.fonts, tx + px(s, 38.0), cyp, "Play", &style(&self.ds.typography, s, -1, t.accent_ink).bold());
        }

        // Track rows.
        let track_data = [
            ("Obsidian", "Aria", "3:24"),
            ("Paper Light", "The Compositors", "4:01"),
            ("Nocturne in Periwinkle", "Aria", "5:12"),
            ("Frosted Glass", "Veil", "3:48"),
            ("Crescent", "Nyx", "2:57"),
            ("Permission Granted", "The Brokers", "3:33"),
            ("Universal Binary", "Mirage", "4:20"),
        ];
        for i in 0..7 {
            if let Some(r) = get(&format!("trk{i}")) {
                let sel = i == 2;
                if sel {
                    self.c.fill_rounded(r.x, r.y, r.w, r.h, px(s, 8.0), t.ink.with_alpha(16));
                } else if i % 2 == 1 {
                    self.c.fill_rounded(r.x, r.y, r.w, r.h, px(s, 8.0), t.ink.with_alpha(5));
                }
                let cyr = r.y + r.h / 2.0;
                if sel {
                    let bars = [8.0_f32, 14.0, 6.0];
                    for (b, bh) in bars.iter().enumerate() {
                        let bx = r.x + px(s, 12.0) + b as f32 * px(s, 4.5);
                        let hh = px(s, *bh);
                        self.c.fill_rounded(bx, cyr - hh / 2.0, px(s, 2.4), hh, px(s, 1.0), t.accent);
                    }
                } else {
                    text::draw_center(&mut self.c, self.fonts, r.x + px(s, 18.0), cyr, &format!("{}", i + 1), &style(&self.ds.typography, s, -1, t.ink_faint).mono());
                }
                let (title, artist, dur) = track_data[i];
                text::draw_left(&mut self.c, self.fonts, r.x + px(s, 40.0), cyr, title, &style(&self.ds.typography, s, 0, t.ink));
                text::draw_left(&mut self.c, self.fonts, r.x + r.w * 0.52, cyr, artist, &style(&self.ds.typography, s, -1, t.ink_muted));
                text::draw_right(&mut self.c, self.fonts, r.x + r.w - px(s, 16.0), cyr, dur, &style(&self.ds.typography, s, -1, t.ink_faint).mono());
            }
        }

        // Now-playing bar.
        if let Some(r) = get("nowplaying") {
            self.c.line(r.x, r.y, r.x + r.w, r.y, px(s, 1.0), t.line);
            let cyn = r.y + r.h / 2.0;
            let art = r.h - px(s, 28.0);
            self.c.fill_rounded_vgrad(r.x + px(s, 18.0), cyn - art / 2.0, art, art, px(s, 8.0), t.surface_raised, t.surface);
            let tx = r.x + px(s, 18.0) + art + px(s, 14.0);
            text::draw_left(&mut self.c, self.fonts, tx, cyn - px(s, 9.0), "Nocturne in Periwinkle", &style(&self.ds.typography, s, -1, t.ink).bold());
            text::draw_left(&mut self.c, self.fonts, tx, cyn + px(s, 10.0), "Aria", &style(&self.ds.typography, s, -1, t.ink_muted));
            let mcx = r.x + r.w * 0.5;
            self.skip_icon(mcx - px(s, 46.0), cyn, px(s, 16.0), t.ink_muted, false);
            self.c.fill_circle(mcx, cyn, px(s, 18.0), t.ink);
            let tr = px(s, 6.0);
            let mut pb = tiny_skia::PathBuilder::new();
            pb.move_to(mcx - tr * 0.6, cyn - tr);
            pb.line_to(mcx + tr, cyn);
            pb.line_to(mcx - tr * 0.6, cyn + tr);
            pb.close();
            if let Some(p) = pb.finish() {
                self.c.fill_path(&p, t.base);
            }
            self.skip_icon(mcx + px(s, 46.0), cyn, px(s, 16.0), t.ink_muted, true);
            // Progress bar.
            let pbw = px(s, 360.0);
            let pbx = mcx - pbw / 2.0;
            let pby = cyn + px(s, 26.0);
            self.c.line(pbx, pby, pbx + pbw, pby, px(s, 3.0), t.line_strong);
            self.c.line(pbx, pby, pbx + pbw * 0.42, pby, px(s, 3.0), t.accent);
            self.c.fill_circle(pbx + pbw * 0.42, pby, px(s, 4.0), t.accent);
            // Volume.
            let vx = r.x + r.w - px(s, 150.0);
            self.c.line(vx, cyn, vx + px(s, 92.0), cyn, px(s, 3.0), t.line_strong);
            self.c.line(vx, cyn, vx + px(s, 60.0), cyn, px(s, 3.0), t.ink_muted);
            self.c.fill_circle(vx + px(s, 60.0), cyn, px(s, 4.0), t.ink);
        }
    }

    /// A skip-forward/back transport glyph (triangle + leading bar).
    fn skip_icon(&mut self, cx: f32, cy: f32, size: f32, color: Color, forward: bool) {
        let r = size * 0.4;
        let dir = if forward { 1.0 } else { -1.0 };
        let mut pb = tiny_skia::PathBuilder::new();
        pb.move_to(cx - dir * r, cy - r);
        pb.line_to(cx + dir * r * 0.2, cy);
        pb.line_to(cx - dir * r, cy + r);
        pb.close();
        if let Some(p) = pb.finish() {
            self.c.fill_path(&p, color);
        }
        let bx = cx + dir * r * 0.55;
        self.c.line(bx, cy - r, bx, cy + r, size * 0.16, color);
    }

    // --- the lock / login screen ----------------------------------------

    fn lock_screen(&mut self) {
        let t = self.ds.theme.clone();
        let s = self.s;
        let w = self.c.width();
        let h = self.c.height();

        // Dreamy, heavily-blurred wallpaper.
        crate::canvas::blur_pixmap(&mut self.c.pixmap, px(s, 26.0));
        // Mood scrim for legibility.
        self.c.fill_rect_vgrad(0.0, 0.0, w, h, t.base.with_alpha(110), t.base.with_alpha(150));
        let glow = if t.appearance.is_dark() { 24 } else { 14 };
        self.c.soft_glow(w * 0.5, h * 0.12, w * 0.55, t.ink.with_alpha(glow), 0.7);

        // Centered hero stack, positioned by nyx-ui.
        let row = |k: &str, ht: f32| {
            Node::leaf(0.0, 0.0)
                .styled(Style::default().width(Size::Flex(1.0)).height(Size::Fixed(ht)))
                .key(k)
        };
        let stack = Node::new(
            Style::column().main_align(Align::Center).cross_align(Align::Center).gap(px(s, 4.0)),
            vec![
                row("clock", px(s, 128.0)),
                row("date", px(s, 44.0)),
                Node::leaf(0.0, 0.0).styled(Style::default().width(Size::Flex(1.0)).height(Size::Fixed(px(s, 56.0)))),
                row("avatar", px(s, 88.0)),
                row("name", px(s, 36.0)),
                row("greeting", px(s, 40.0)),
            ],
        );
        let layout = stack.layout(UiRect::new(0.0, 0.0, w, h * 0.9));
        let cx = w / 2.0;
        let center_y = |k: &str| layout.find(k).map(|b| b.rect.y + b.rect.h / 2.0);

        // Clock.
        if let Some(y) = center_y("clock") {
            text::draw_center(&mut self.c, self.fonts, cx, y, "9:41", &TextStyle::new(px(s, 120.0), t.ink).bold().tracking(px(s, -2.0)));
        }
        // Date.
        if let Some(y) = center_y("date") {
            text::draw_center(&mut self.c, self.fonts, cx, y, "Monday · June 30", &style(&self.ds.typography, s, 1, t.ink_muted));
        }
        // Avatar (a crescent mark in a soft disc).
        if let Some(y) = center_y("avatar") {
            let r = px(s, 40.0);
            self.c.fill_circle(cx, y, r, t.surface_raised.with_alpha(220));
            self.c.stroke_circle(cx, y, r, px(s, 1.5), t.ink.with_alpha(40));
            let mr = r * 0.5;
            self.c.fill_circle(cx, y, mr, t.ink);
            self.c.fill_circle(cx + mr * 0.5, y - mr * 0.1, mr * 0.86, t.surface_raised.with_alpha(220));
        }
        // Name.
        if let Some(y) = center_y("name") {
            text::draw_center(&mut self.c, self.fonts, cx, y, "Huzaifa", &style(&self.ds.typography, s, 2, t.ink).bold());
        }
        // Aria greeting.
        if let Some(y) = center_y("greeting") {
            let msg = "Good evening — 3 things need you";
            let gst = style(&self.ds.typography, s, 0, t.ink_muted);
            let tw = self.fonts.measure(msg, &gst);
            let total = tw + px(s, 26.0);
            let start = cx - total / 2.0;
            icons::sparkle(&mut self.c, start + px(s, 9.0), y, px(s, 16.0), t.ink);
            text::draw_left(&mut self.c, self.fonts, start + px(s, 26.0), y, msg, &gst);
        }

        // Unlock field near the bottom.
        let pill_w = px(s, 320.0);
        let pill_h = px(s, 48.0);
        let pill_x = cx - pill_w / 2.0;
        let pill_y = h * 0.84;
        self.c.drop_shadow(pill_x, pill_y, pill_w, pill_h, pill_h / 2.0, self.ds.elevation.medium);
        self.c.frost(pill_x, pill_y, pill_w, pill_h, pill_h / 2.0, t.surface.with_alpha(150), px(s, 14.0));
        self.c.stroke_rounded(pill_x, pill_y, pill_w, pill_h, pill_h / 2.0, px(s, 1.0), t.ink.with_alpha(36));
        let pcy = pill_y + pill_h / 2.0;
        icons::lock(&mut self.c, pill_x + px(s, 26.0), pcy, px(s, 22.0), px(s, 1.8), t.ink_muted);
        text::draw_left(&mut self.c, self.fonts, pill_x + px(s, 46.0), pcy, "Enter Password", &style(&self.ds.typography, s, 0, t.ink_faint));
        // Enter chip on the right.
        let chip = px(s, 34.0);
        self.c.fill_circle(pill_x + pill_w - chip / 2.0 - px(s, 7.0), pcy, chip / 2.0, t.ink.with_alpha(16));
        icons::enter_key(&mut self.c, pill_x + pill_w - chip / 2.0 - px(s, 7.0), pcy, px(s, 18.0), px(s, 1.6), t.ink_muted);

        // Caption + a swipe-up hint.
        text::draw_center(&mut self.c, self.fonts, cx, h * 0.84 + pill_h + px(s, 22.0), "Touch ID or Password", &style(&self.ds.typography, s, -1, t.ink_faint));
        let chev_y = h * 0.945;
        self.c.line(cx - px(s, 8.0), chev_y, cx, chev_y - px(s, 6.0), px(s, 1.6), t.ink_faint);
        self.c.line(cx, chev_y - px(s, 6.0), cx + px(s, 8.0), chev_y, px(s, 1.6), t.ink_faint);
    }

    // --- Control Center (driven by the model crates) --------------------

    fn control_center(&mut self) {
        let t = self.ds.theme.clone();
        let s = self.s;
        let cw = self.c.width();

        // Model data — the crates drive the UI values.
        let battery = nyx_power::Battery::new(87, nyx_power::PowerSource::Battery, false, 6000, 5200, 142);
        let batt_pct = battery.charge_pct;
        let volume = nyx_audio::Volume::new(62).level();
        let brightness: u8 = 78;
        let online = nyx_net::ConnectivityState::Online.is_connected();
        let mut center = nyx_notify::Center::new();
        center.post("Mail", "Acme contract — accepted", "Proposed Tuesday at 3pm. Reply drafted.", nyx_notify::Priority::Normal, Some("mail"));
        center.post("Calendar", "Design review in 15 min", "with The Compositors · Room Veil", nyx_notify::Priority::High, None);
        center.post("Aria", "3 replies drafted", "Review and send when you're ready.", nyx_notify::Priority::Normal, None);

        // Notification banners (top-left).
        let card_w = px(s, 440.0);
        let nx = px(s, 40.0);
        let mut ny = px(s, 54.0);
        for n in center.visible().take(3) {
            let ch = px(s, 76.0);
            self.glass_panel(nx, ny, card_w, ch, px(s, 16.0), t.surface.with_alpha(228), self.ds.elevation.medium);
            self.c.fill_rounded(nx + px(s, 14.0), ny + px(s, 16.0), px(s, 32.0), px(s, 32.0), px(s, 9.0), t.ink.with_alpha(22));
            let initial = n.app.chars().next().map(|c| c.to_string()).unwrap_or_default();
            text::draw_center(&mut self.c, self.fonts, nx + px(s, 30.0), ny + px(s, 32.0), &initial, &style(&self.ds.typography, s, 0, t.ink).bold());
            text::draw_left(&mut self.c, self.fonts, nx + px(s, 58.0), ny + px(s, 22.0), &n.app.to_uppercase(), &style(&self.ds.typography, s, -2, t.ink_faint).bold().tracking(px(s, 1.2)));
            text::draw_left(&mut self.c, self.fonts, nx + px(s, 58.0), ny + px(s, 42.0), &n.title, &style(&self.ds.typography, s, 0, t.ink).bold());
            text::draw_left(&mut self.c, self.fonts, nx + px(s, 58.0), ny + px(s, 60.0), &n.body, &style(&self.ds.typography, s, -1, t.ink_muted));
            ny += ch + px(s, 12.0);
        }

        // The Control Center panel (top-right).
        let pw = px(s, 392.0);
        let ph = px(s, 398.0);
        let panel_x = cw - pw - px(s, 18.0);
        let panel_y = px(s, 40.0);
        self.glass_panel(panel_x, panel_y, pw, ph, px(s, 22.0), t.overlay.with_alpha(232), self.ds.elevation.overlay);

        // Interior layout via nyx-ui.
        let tile = |k: &str, h: f32| {
            Node::leaf(0.0, 0.0)
                .styled(Style::default().width(Size::Flex(1.0)).height(Size::Fixed(h)))
                .key(k)
        };
        let pair = |a: &str, b: &str, h: f32| {
            Node::new(
                Style::row().cross_align(Align::Stretch).gap(px(s, 10.0)).width(Size::Flex(1.0)).height(Size::Fixed(h)),
                vec![tile(a, h), tile(b, h)],
            )
        };
        let interior = Node::new(
            Style::column().cross_align(Align::Stretch).gap(px(s, 10.0)).padding(Edges::all(px(s, 14.0))),
            vec![
                tile("hdr", px(s, 30.0)),
                pair("wifi", "bt", px(s, 74.0)),
                pair("air", "dnd", px(s, 74.0)),
                tile("bright", px(s, 60.0)),
                tile("sound", px(s, 60.0)),
            ],
        );
        let layout = interior.layout(UiRect::new(panel_x, panel_y, pw, ph));
        let get = |k: &str| layout.find(k).map(|b| b.rect);

        // Header: title + battery pill.
        if let Some(r) = get("hdr") {
            text::draw_left(&mut self.c, self.fonts, r.x, r.y + r.h / 2.0, "Control Center", &style(&self.ds.typography, s, 0, t.ink).bold());
            let pill = format!("{batt_pct}%");
            let pst = style(&self.ds.typography, s, -1, t.ink);
            let bw = self.fonts.measure(&pill, &pst) + px(s, 44.0);
            let bx = r.x + r.w - bw;
            self.c.fill_rounded(bx, r.y + r.h / 2.0 - px(s, 12.0), bw, px(s, 24.0), px(s, 12.0), t.ink.with_alpha(14));
            icons::battery(&mut self.c, bx + px(s, 16.0), r.y + r.h / 2.0, px(s, 22.0), px(s, 1.6), t.ink, batt_pct as f32 / 100.0);
            text::draw_right(&mut self.c, self.fonts, bx + bw - px(s, 10.0), r.y + r.h / 2.0, &pill, &pst);
        }

        // Connectivity toggle tiles.
        self.cc_toggle(get("wifi"), CcIcon::Wifi, "Wi-Fi", "Home", true);
        self.cc_toggle(get("bt"), CcIcon::Bluetooth, "Bluetooth", "On", true);
        self.cc_toggle(get("air"), CcIcon::AirDrop, "AirDrop", if online { "Contacts" } else { "Off" }, online);
        self.cc_toggle(get("dnd"), CcIcon::Moon, "Focus", "Off", false);

        // Brightness + Sound sliders.
        self.cc_slider(get("bright"), CcIcon::Sun, brightness);
        self.cc_slider(get("sound"), CcIcon::Speaker, volume);
    }

    fn cc_toggle(&mut self, rect: Option<UiRect>, icon: CcIcon, label: &str, sub: &str, on: bool) {
        let r = match rect {
            Some(r) => r,
            None => return,
        };
        let t = self.ds.theme.clone();
        let s = self.s;
        let bg = if on { t.accent } else { t.ink.with_alpha(16) };
        self.c.fill_rounded(r.x, r.y, r.w, r.h, px(s, 14.0), bg);
        let fg = if on { t.accent_ink } else { t.ink };
        let sub_fg = if on { t.accent_ink.with_alpha(190) } else { t.ink_faint };
        // Circular icon chip.
        let cx = r.x + px(s, 26.0);
        let cy = r.y + r.h / 2.0;
        let chip = if on { t.accent_ink.with_alpha(40) } else { t.ink.with_alpha(20) };
        self.c.fill_circle(cx, cy, px(s, 15.0), chip);
        self.cc_glyph(icon, cx, cy, px(s, 18.0), fg);
        text::draw_left(&mut self.c, self.fonts, r.x + px(s, 50.0), cy - px(s, 9.0), label, &style(&self.ds.typography, s, -1, fg).bold());
        text::draw_left(&mut self.c, self.fonts, r.x + px(s, 50.0), cy + px(s, 10.0), sub, &style(&self.ds.typography, s, -2, sub_fg));
    }

    fn cc_slider(&mut self, rect: Option<UiRect>, icon: CcIcon, value: u8) {
        let r = match rect {
            Some(r) => r,
            None => return,
        };
        let t = self.ds.theme.clone();
        let s = self.s;
        self.c.fill_rounded(r.x, r.y, r.w, r.h, px(s, 14.0), t.ink.with_alpha(12));
        let track_x = r.x + px(s, 16.0);
        let track_w = r.w - px(s, 32.0);
        let cy = r.y + r.h / 2.0 + px(s, 6.0);
        // Track + fill.
        let h = px(s, 10.0);
        self.c.fill_rounded(track_x, cy - h / 2.0, track_w, h, h / 2.0, t.ink.with_alpha(20));
        let frac = (value as f32 / 100.0).clamp(0.04, 1.0);
        self.c.fill_rounded(track_x, cy - h / 2.0, track_w * frac, h, h / 2.0, t.accent);
        self.c.fill_circle(track_x + track_w * frac, cy, px(s, 9.0), t.ink);
        // Icon at the start of the track + label above.
        self.cc_glyph(icon, track_x + px(s, 10.0), cy, px(s, 14.0), t.accent_ink.with_alpha(200));
        let label = match icon {
            CcIcon::Sun => "Display",
            CcIcon::Speaker => "Sound",
            _ => "",
        };
        text::draw_left(&mut self.c, self.fonts, r.x + px(s, 16.0), r.y + px(s, 14.0), label, &style(&self.ds.typography, s, -2, t.ink_faint).bold().tracking(px(s, 1.0)));
    }

    fn cc_glyph(&mut self, icon: CcIcon, cx: f32, cy: f32, size: f32, color: Color) {
        let s = self.s;
        match icon {
            CcIcon::Wifi => icons::wifi(&mut self.c, cx, cy, size, px(s, 1.6), color),
            CcIcon::Speaker => {
                // speaker body + waves
                let w = size * 0.3;
                self.c.fill_rounded(cx - size * 0.32, cy - w, w * 1.1, w * 2.0, px(s, 1.0), color);
                let mut pb = tiny_skia::PathBuilder::new();
                pb.move_to(cx - size * 0.32 + w * 1.1, cy - w);
                pb.line_to(cx, cy - size * 0.34);
                pb.line_to(cx, cy + size * 0.34);
                pb.line_to(cx - size * 0.32 + w * 1.1, cy + w);
                pb.close();
                if let Some(p) = pb.finish() {
                    self.c.fill_path(&p, color);
                }
                self.c.stroke_circle(cx + size * 0.18, cy, size * 0.26, px(s, 1.4), color);
            }
            CcIcon::Sun => {
                self.c.fill_circle(cx, cy, size * 0.22, color);
                for i in 0..8 {
                    let a = i as f32 * std::f32::consts::PI / 4.0;
                    self.c.line(cx + a.cos() * size * 0.34, cy + a.sin() * size * 0.34, cx + a.cos() * size * 0.46, cy + a.sin() * size * 0.46, px(s, 1.6), color);
                }
            }
            CcIcon::Moon => {
                self.c.fill_circle(cx, cy, size * 0.42, color);
                self.c.fill_circle(cx + size * 0.2, cy - size * 0.08, size * 0.36, color.with_alpha(0));
                // crescent: cut with background-ish — approximate by drawing a second circle in chip color is hard; use a subtractive look via a smaller offset circle in the toggle bg. Since bg varies, draw a thin crescent outline instead.
            }
            CcIcon::Bluetooth => {
                let hh = size * 0.42;
                let rr = size * 0.26;
                self.c.line(cx, cy - hh, cx, cy + hh, px(s, 1.6), color);
                self.c.line(cx, cy - hh, cx + rr, cy - hh * 0.45, px(s, 1.6), color);
                self.c.line(cx + rr, cy - hh * 0.45, cx - rr, cy + hh * 0.45, px(s, 1.6), color);
                self.c.line(cx - rr, cy + hh * 0.45, cx, cy + hh, px(s, 1.6), color);
                self.c.line(cx, cy + hh, cx + rr, cy + hh * 0.45, px(s, 1.6), color);
                self.c.line(cx + rr, cy + hh * 0.45, cx - rr, cy - hh * 0.45, px(s, 1.6), color);
                self.c.line(cx - rr, cy - hh * 0.45, cx, cy - hh, px(s, 1.6), color);
            }
            CcIcon::AirDrop => {
                self.c.stroke_circle(cx, cy - size * 0.08, size * 0.18, px(s, 1.5), color);
                self.c.stroke_circle(cx, cy - size * 0.08, size * 0.34, px(s, 1.5), color.with_alpha(140));
                self.c.fill_circle(cx, cy + size * 0.34, px(s, 2.2), color);
            }
        }
    }

    // --- Terminal emulator (renders a nyx-term cell grid) ---------------

    fn terminal(&mut self) {
        let t = self.ds.theme.clone();
        let s = self.s;
        let cw = self.c.width();
        let x = px(s, 120.0);
        let y = px(s, 96.0);
        let w = cw - x * 2.0;
        let h = px(s, 660.0);
        self.glass_panel(x, y, w, h, px(s, 18.0), t.base.with_alpha(240), self.ds.elevation.overlay);
        let th = self.window_titlebar(x, y, w, "Terminal — zsh", None);

        let pad = px(s, 18.0);
        let cx0 = x + pad;
        let cy0 = y + th + px(s, 10.0);
        let area_w = w - pad * 2.0;
        let area_h = h - th - px(s, 22.0);

        // Monospace metrics.
        let fsize = px(s, 15.5);
        let probe = TextStyle::new(fsize, t.ink).mono();
        let cell_w = self.fonts.measure("M", &probe).max(1.0);
        let cell_h = fsize * 1.5;
        let cols = (area_w / cell_w).floor() as usize;
        let rows = (area_h / cell_h).floor() as usize;
        if cols == 0 || rows == 0 {
            return;
        }

        // A small ANSI session (SGR colors + bold + a reverse-video cursor).
        let session = "\x1b[1;32m$\x1b[0m \x1b[1mnyxctl\x1b[0m\r\n\r\n  \x1b[1mNyx OS\x1b[0m - system report\r\n  Time     \x1b[1m9:41\x1b[0m UTC | Monday, June 30\r\n  CPU      12 logical cores\r\n  Memory   16 GiB total\r\n  Power    87% - battery\r\n  Network  en0 | 192.168.1.42/24 | \x1b[32monline\x1b[0m\r\n\r\n\x1b[1;32m$\x1b[0m \x1b[1mcargo build --workspace\x1b[0m\r\n   \x1b[36mCompiling\x1b[0m nyx-core v0.1.0\r\n   \x1b[36mCompiling\x1b[0m nyx-ui v0.1.0\r\n   \x1b[36mCompiling\x1b[0m nyx-compositor-preview v0.1.0\r\n    \x1b[1;32mFinished\x1b[0m `dev` profile in 4.21s\r\n\r\n\x1b[1;32m$\x1b[0m echo hello \x1b[7m \x1b[0m";
        let mut parser = Parser::new(rows, cols);
        parser.feed_str(session);
        let grid = parser.grid();

        for row in 0..rows {
            for col in 0..cols {
                let cell = match grid.cell(row, col) {
                    Some(c) => c,
                    None => continue,
                };
                let reverse = cell.style.reverse;
                let blank = cell.ch == ' ' || cell.ch == '\0';
                if blank && !reverse {
                    continue;
                }
                let gx = cx0 + col as f32 * cell_w;
                let gy = cy0 + row as f32 * cell_h;
                if reverse {
                    let bg = term_color(cell.style.fg, &t, true).unwrap_or(t.ink);
                    self.c.fill_rounded(gx, gy, cell_w + 1.0, cell_h, 0.0, bg);
                } else if let Some(bg) = term_color(cell.style.bg, &t, false) {
                    self.c.fill_rounded(gx, gy, cell_w + 1.0, cell_h, 0.0, bg);
                }
                if !blank {
                    let fg = if reverse {
                        t.base
                    } else {
                        term_color(cell.style.fg, &t, true).unwrap_or(t.ink)
                    };
                    let mut cs = TextStyle::new(fsize, fg).mono();
                    if cell.style.bold {
                        cs = cs.bold();
                    }
                    let baseline = gy + fsize * 0.76;
                    text::draw(&mut self.c, self.fonts, gx + px(s, 1.0), baseline, &cell.ch.to_string(), &cs);
                }
            }
        }
    }

    // --- Files browser (nyx-ui layout, populated from a nyx-vfs tree) ----

    fn files_app(&mut self) {
        let t = self.ds.theme.clone();
        let s = self.s;
        let cw = self.c.width();

        // Build an in-memory tree that mirrors this very repo.
        let mut fs = nyx_vfs::Vfs::new();
        let caps = [nyx_vfs::Vfs::root_capability()];
        let base = "/Projects/nyx";
        let _ = fs.mkdir(&caps, "/Projects");
        let _ = fs.mkdir(&caps, base);
        for d in ["crates", "docs", "themes", "out", "scripts"] {
            let _ = fs.mkdir(&caps, &format!("{base}/{d}"));
        }
        for d in ["nyx-core", "nyx-ui", "nyx-ai"] {
            let _ = fs.mkdir(&caps, &format!("{base}/crates/{d}"));
        }
        for (f, n) in [("README.md", 9200usize), ("Cargo.toml", 1280), ("LICENSE", 980), (".gitignore", 240)] {
            let _ = fs.write(&caps, &format!("{base}/{f}"), vec![b' '; n]);
        }
        for f in ["VISION.md", "ARCHITECTURE.md", "ROADMAP.md"] {
            let _ = fs.write(&caps, &format!("{base}/docs/{f}"), vec![b' '; 6000]);
        }
        for f in ["nyx-obsidian.png", "nyx-paper.png", "nyx-nocturne.png", "nyx-graphite.png"] {
            let _ = fs.write(&caps, &format!("{base}/out/{f}"), vec![b' '; 560_000]);
        }
        let _ = fs.write(&caps, &format!("{base}/themes/nocturne.toml"), vec![b' '; 620]);
        let _ = fs.write(&caps, &format!("{base}/scripts/render-gallery.sh"), vec![b' '; 1100]);

        // Collect entries (folders first), with a subtitle from real metadata.
        let mut entries: Vec<(String, bool, String)> = Vec::new();
        if let Ok(names) = fs.list(&caps, base) {
            for name in &names {
                let path = format!("{base}/{name}");
                if let Ok(meta) = fs.stat(&caps, &path) {
                    let sub = if meta.is_dir {
                        let n = fs.list(&caps, &path).map(|v| v.len()).unwrap_or(0);
                        format!("{n} items")
                    } else {
                        nyx_units::format_bytes(meta.size as u64)
                    };
                    entries.push((name.clone(), meta.is_dir, sub));
                }
            }
        }
        entries.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));

        // Window + structural layout.
        let x = px(s, 120.0);
        let y = px(s, 90.0);
        let w = cw - x * 2.0;
        let h = px(s, 680.0);
        self.glass_panel(x, y, w, h, px(s, 18.0), t.surface.with_alpha(236), self.ds.elevation.overlay);
        let th = self.window_titlebar(x, y, w, "Files — Nyx", None);
        let content = UiRect::new(x, y + th, w, h - th);

        let interior = Node::new(
            Style::column().cross_align(Align::Stretch).width(Size::Flex(1.0)).height(Size::Flex(1.0)),
            vec![
                Node::leaf(0.0, 0.0).styled(Style::default().width(Size::Flex(1.0)).height(Size::Fixed(px(s, 50.0)))).key("tb"),
                Node::new(
                    Style::row().cross_align(Align::Stretch).width(Size::Flex(1.0)).height(Size::Flex(1.0)),
                    vec![
                        Node::leaf(0.0, 0.0).styled(Style::default().width(Size::Fixed(px(s, 220.0)))).key("sb"),
                        Node::leaf(0.0, 0.0).styled(Style::default().width(Size::Flex(1.0))).key("main"),
                    ],
                ),
            ],
        );
        let layout = interior.layout(content);
        let get = |k: &str| layout.find(k).map(|b| b.rect);

        // Toolbar.
        if let Some(r) = get("tb") {
            let cy = r.y + r.h / 2.0;
            icons::chevron(&mut self.c, r.x + px(s, 22.0), cy, px(s, 16.0), px(s, 2.0), t.ink_faint);
            // (mirror the chevron for "forward")
            self.c.line(r.x + px(s, 44.0) - px(s, 3.0), cy - px(s, 5.0), r.x + px(s, 44.0) + px(s, 3.0), cy, px(s, 2.0), t.ink_muted);
            self.c.line(r.x + px(s, 44.0) + px(s, 3.0), cy, r.x + px(s, 44.0) - px(s, 3.0), cy + px(s, 5.0), px(s, 2.0), t.ink_muted);
            text::draw_left(&mut self.c, self.fonts, r.x + px(s, 72.0), cy, "Nyx  ›  Projects  ›  nyx", &style(&self.ds.typography, s, 0, t.ink).bold());
            // Search pill on the right.
            let pw = px(s, 200.0);
            let ph = px(s, 30.0);
            let pxp = r.x + r.w - pw - px(s, 16.0);
            self.c.fill_rounded(pxp, cy - ph / 2.0, pw, ph, ph / 2.0, t.ink.with_alpha(12));
            icons::search(&mut self.c, pxp + px(s, 16.0), cy, px(s, 15.0), px(s, 1.6), t.ink_faint);
            text::draw_left(&mut self.c, self.fonts, pxp + px(s, 32.0), cy, "Search", &style(&self.ds.typography, s, -1, t.ink_faint));
            self.c.line(r.x, r.y + r.h, r.x + r.w, r.y + r.h, px(s, 1.0), t.line);
        }

        // Sidebar.
        if let Some(r) = get("sb") {
            self.c.fill_rounded_clipped(r.x, r.y, r.w, r.h, 0.0, t.ink.with_alpha(7), None);
            self.c.line(r.x + r.w, r.y, r.x + r.w, r.y + r.h, px(s, 1.0), t.line);
            self.section_label(r.x + px(s, 20.0), r.y + px(s, 26.0), "FAVORITES");
            let items = ["Recents", "Documents", "Downloads", "Projects", "Aria", "Trash"];
            let mut iy = r.y + px(s, 54.0);
            for (i, it) in items.iter().enumerate() {
                let sel = i == 3;
                if sel {
                    self.c.fill_rounded(r.x + px(s, 10.0), iy - px(s, 15.0), r.w - px(s, 20.0), px(s, 30.0), px(s, 8.0), t.accent);
                }
                let fg = if sel { t.accent_ink } else { t.ink_muted };
                self.c.fill_circle(r.x + px(s, 26.0), iy, px(s, 3.0), fg);
                text::draw_left(&mut self.c, self.fonts, r.x + px(s, 40.0), iy, it, &style(&self.ds.typography, s, -1, fg));
                iy += px(s, 38.0);
            }
        }

        // Main: file grid.
        if let Some(r) = get("main") {
            let pad = px(s, 24.0);
            let tile_w = px(s, 150.0);
            let tile_h = px(s, 128.0);
            let gap = px(s, 16.0);
            let cols = (((r.w - pad * 2.0 + gap) / (tile_w + gap)).floor() as usize).max(1);
            for (i, (name, is_dir, sub)) in entries.iter().enumerate() {
                let col = i % cols;
                let row = i / cols;
                let tx = r.x + pad + col as f32 * (tile_w + gap);
                let ty = r.y + pad + row as f32 * (tile_h + gap);
                let sel = i == 0;
                if sel {
                    self.c.fill_rounded(tx, ty, tile_w, tile_h, px(s, 12.0), t.ink.with_alpha(14));
                }
                let icx = tx + tile_w / 2.0;
                let icy = ty + px(s, 40.0);
                if *is_dir {
                    icons::folder(&mut self.c, icx, icy, px(s, 50.0), t.ink_muted);
                } else {
                    self.file_glyph(icx, icy, px(s, 46.0), t.ink_muted, name);
                }
                text::draw_center(&mut self.c, self.fonts, icx, ty + px(s, 84.0), name, &style(&self.ds.typography, s, -1, t.ink));
                text::draw_center(&mut self.c, self.fonts, icx, ty + px(s, 104.0), sub, &style(&self.ds.typography, s, -2, t.ink_faint));
            }
        }
    }

    /// A small document glyph (rounded page + folded corner + a hint of the
    /// file type for known extensions).
    fn file_glyph(&mut self, cx: f32, cy: f32, size: f32, color: Color, name: &str) {
        let s = self.s;
        let t = self.ds.theme.clone();
        let w = size * 0.72;
        let hh = size;
        let x = cx - w / 2.0;
        let y = cy - hh / 2.0;
        let fold = size * 0.26;
        // Page body with a clipped top-right fold.
        let mut pb = tiny_skia::PathBuilder::new();
        pb.move_to(x, y);
        pb.line_to(x + w - fold, y);
        pb.line_to(x + w, y + fold);
        pb.line_to(x + w, y + hh);
        pb.line_to(x, y + hh);
        pb.close();
        if let Some(p) = pb.finish() {
            self.c.fill_path(&p, t.surface_raised);
            self.c.stroke_path(&p, px(s, 1.2), color.with_alpha(120), false);
        }
        // The fold.
        self.c.line(x + w - fold, y, x + w - fold, y + fold, px(s, 1.2), color.with_alpha(120));
        self.c.line(x + w - fold, y + fold, x + w, y + fold, px(s, 1.2), color.with_alpha(120));
        // Extension badge.
        let ext = name.rsplit('.').next().unwrap_or("").to_uppercase();
        if !ext.is_empty() && ext.len() <= 4 && ext != name.to_uppercase() {
            text::draw_center(&mut self.c, self.fonts, cx, cy + hh * 0.18, &ext, &style(&self.ds.typography, s, -2, t.ink_muted).bold());
        }
    }

    // --- Calendar (month view from nyx-calendar + nyx-time) -------------

    fn calendar_app(&mut self) {
        let t = self.ds.theme.clone();
        let s = self.s;
        let cw = self.c.width();
        let (year, month): (i64, u8) = (2026, 6);
        let today = 30u32;

        let day_epoch = |d: i32| -> i64 {
            nyx_time::Date::new(year, month, d as u8)
                .map(|dt| dt.to_epoch_days() * 86_400)
                .unwrap_or(0)
        };
        // Days in month = epoch-day gap to the first of the next month.
        let (ny, nm) = if month == 12 { (year + 1, 1) } else { (year, month + 1) };
        let first_ed = nyx_time::Date::new(year, month, 1).map(|d| d.to_epoch_days()).unwrap_or(0);
        let next_ed = nyx_time::Date::new(ny, nm, 1).map(|d| d.to_epoch_days()).unwrap_or(first_ed + 30);
        let days = (next_ed - first_ed) as i32;
        // Sun-first column of the 1st (ISO Mon=1..Sun=7 → Sun=0).
        let first_col = (nyx_time::weekday(day_epoch(1)).iso_number() % 7) as i32;

        // Events for the month.
        let mut cal = nyx_calendar::Calendar::new();
        for (title, d) in [
            ("Standup", 3),
            ("Design review", 5),
            ("Acme call", 9),
            ("1:1 · Aria", 12),
            ("Launch Nyx M0", 18),
            ("Trip to Kyoto", 24),
            ("Board deck", 30),
            ("Sprint planning", 30),
        ] {
            let start = day_epoch(d) + 9 * 3600;
            let _ = cal.add(title, start, start + 3600);
        }

        // Window.
        let x = px(s, 120.0);
        let y = px(s, 90.0);
        let w = cw - x * 2.0;
        let h = px(s, 680.0);
        self.glass_panel(x, y, w, h, px(s, 18.0), t.surface.with_alpha(236), self.ds.elevation.overlay);
        let th = self.window_titlebar(x, y, w, "Calendar", None);

        // Header: month nav + Today.
        let hx = x + px(s, 24.0);
        let hy = y + th + px(s, 30.0);
        let month_name = nyx_time::Month::from_number(month).map(|m| m.name()).unwrap_or("?");
        icons::chevron(&mut self.c, hx + px(s, 6.0), hy, px(s, 16.0), px(s, 2.0), t.ink_faint);
        text::draw_left(&mut self.c, self.fonts, hx + px(s, 28.0), hy, &format!("{month_name} {year}"), &style(&self.ds.typography, s, 3, t.ink).bold());
        // forward chevron
        let fwx = hx + px(s, 28.0) + self.fonts.measure(&format!("{month_name} {year}"), &style(&self.ds.typography, s, 3, t.ink).bold()) + px(s, 20.0);
        self.c.line(fwx, hy - px(s, 6.0), fwx + px(s, 6.0), hy, px(s, 2.0), t.ink_faint);
        self.c.line(fwx + px(s, 6.0), hy, fwx, hy + px(s, 6.0), px(s, 2.0), t.ink_faint);
        // Today pill.
        let tpw = px(s, 70.0);
        let tph = px(s, 28.0);
        let tpx = x + w - tpw - px(s, 24.0);
        self.c.fill_rounded(tpx, hy - tph / 2.0, tpw, tph, px(s, 8.0), t.accent);
        text::draw_center(&mut self.c, self.fonts, tpx + tpw / 2.0, hy, "Today", &style(&self.ds.typography, s, -1, t.accent_ink).bold());

        // Weekday header.
        let grid_x = x + px(s, 16.0);
        let grid_w = w - px(s, 32.0);
        let wy = y + th + px(s, 66.0);
        let cell_w = grid_w / 7.0;
        let wd = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
        for (i, name) in wd.iter().enumerate() {
            text::draw_center(&mut self.c, self.fonts, grid_x + cell_w * (i as f32 + 0.5), wy, name, &style(&self.ds.typography, s, -2, t.ink_faint).bold().tracking(px(s, 1.0)));
        }

        // Day grid (6 rows).
        let grid_y = wy + px(s, 22.0);
        let grid_h = (y + h - px(s, 16.0)) - grid_y;
        let cell_h = grid_h / 6.0;
        for i in 0..42 {
            let col = (i % 7) as f32;
            let row = (i / 7) as f32;
            let cx0 = grid_x + col * cell_w;
            let cy0 = grid_y + row * cell_h;
            self.c.line(cx0, cy0, cx0 + cell_w, cy0, px(s, 1.0), t.line.with_alpha(110));
            let day_num = i as i32 - first_col + 1;
            if day_num < 1 || day_num > days {
                continue;
            }
            let is_today = day_num as u32 == today;
            let num_color = if is_today { t.accent_ink } else { t.ink_muted };
            let ncx = cx0 + px(s, 16.0);
            let ncy = cy0 + px(s, 16.0);
            if is_today {
                self.c.fill_circle(ncx, ncy, px(s, 12.0), t.accent);
            }
            text::draw_center(&mut self.c, self.fonts, ncx, ncy, &day_num.to_string(), &style(&self.ds.typography, s, -1, num_color).bold());

            // Event chips for this day.
            let ds_ = day_epoch(day_num);
            let titles: Vec<String> = cal.events_in(ds_, ds_ + 86_400).iter().map(|e| e.title.clone()).collect();
            let mut ey = cy0 + px(s, 32.0);
            for (k, title) in titles.iter().enumerate() {
                if k >= 2 {
                    text::draw_left(&mut self.c, self.fonts, cx0 + px(s, 8.0), ey + px(s, 6.0), &format!("+{} more", titles.len() - 2), &style(&self.ds.typography, s, -2, t.ink_faint));
                    break;
                }
                let chip_w = cell_w - px(s, 16.0);
                self.c.fill_rounded(cx0 + px(s, 8.0), ey, chip_w, px(s, 16.0), px(s, 4.0), t.ink.with_alpha(20));
                self.c.fill_rounded(cx0 + px(s, 8.0), ey, px(s, 3.0), px(s, 16.0), px(s, 1.5), t.accent);
                let mut tt = title.clone();
                if tt.chars().count() > 14 {
                    tt = tt.chars().take(13).collect::<String>() + "…";
                }
                text::draw_left(&mut self.c, self.fonts, cx0 + px(s, 15.0), ey + px(s, 8.0), &tt, &style(&self.ds.typography, s, -2, t.ink_muted));
                ey += px(s, 19.0);
            }
        }
    }

    fn cursor(&mut self) {
        let t = self.ds.theme.clone();
        let s = self.s;
        // A crisp arrow cursor hovering the selected action.
        let w = self.c.width();
        let cx = w / 2.0 + px(s, 120.0);
        let cy = px(s, 258.0);
        let mut pb = tiny_skia::PathBuilder::new();
        let k = px(s, 1.0);
        pb.move_to(cx, cy);
        pb.line_to(cx, cy + 18.0 * k);
        pb.line_to(cx + 5.0 * k, cy + 13.0 * k);
        pb.line_to(cx + 9.0 * k, cy + 20.0 * k);
        pb.line_to(cx + 12.0 * k, cy + 18.5 * k);
        pb.line_to(cx + 8.0 * k, cy + 11.5 * k);
        pb.line_to(cx + 14.0 * k, cy + 11.5 * k);
        pb.close();
        if let Some(p) = pb.finish() {
            self.c.fill_path(&p, t.accent_ink);
            self.c.stroke_path(&p, px(s, 1.4), t.ink, false);
        }
    }
}

enum IconKind {
    Sparkle,
    Folder,
    Gear,
    Search,
}

/// Glyphs used by the Control Center tiles.
#[derive(Clone, Copy)]
enum CcIcon {
    Wifi,
    Bluetooth,
    AirDrop,
    Moon,
    Sun,
    Speaker,
}

// Free helpers that borrow only the fields they need, so they can be used in
// the same expression as a `&mut self.c` draw call without aliasing `self`.
#[inline]
fn px(s: f32, v: f32) -> f32 {
    v * s
}

#[inline]
fn fsz(typo: &Typography, s: f32, step: i32) -> f32 {
    typo.size(step) * s
}

fn style(typo: &Typography, s: f32, step: i32, color: Color) -> TextStyle {
    TextStyle::new(typo.size(step) * s, color)
}

/// Map an ANSI terminal color onto the monochrome theme: most colors become
/// ink shades, with the accent reserved for "success" (green) so the terminal
/// stays on-brand. `None` (for a default background) means "draw nothing".
fn term_color(c: TermColor, t: &Theme, is_fg: bool) -> Option<Color> {
    use TermColor::*;
    Some(match c {
        Default => {
            if is_fg {
                t.ink
            } else {
                return None;
            }
        }
        Black | BrightBlack => t.ink_faint,
        Green | BrightGreen => t.accent,
        Cyan | BrightCyan => t.ink_muted,
        Yellow | BrightYellow => t.ink_muted,
        Blue | BrightBlue | Magenta | BrightMagenta => t.ink_subtle,
        Red | BrightRed => t.ink_subtle,
        White | BrightWhite => t.ink,
    })
}

/// A vertical ellipse path (for the globe meridian).
fn ellipse_path(cx: f32, cy: f32, rx: f32, ry: f32) -> Option<tiny_skia::Path> {
    let segs = 40;
    let mut pb = tiny_skia::PathBuilder::new();
    for i in 0..=segs {
        let a = i as f32 / segs as f32 * std::f32::consts::TAU;
        let (x, y) = (cx + rx * a.cos(), cy + ry * a.sin());
        if i == 0 {
            pb.move_to(x, y);
        } else {
            pb.line_to(x, y);
        }
    }
    pb.finish()
}

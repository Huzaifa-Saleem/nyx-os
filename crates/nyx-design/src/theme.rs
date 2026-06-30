//! The Nyx theme model.
//!
//! Nyx is *monochrome by design*: a coherent theme is derived from just two
//! seed colors — a `base` (the deepest background) and an `ink` (the
//! strongest foreground) — by interpolating a fixed ramp between them. That
//! makes a full, accessible UI palette fall out of a single decision, while
//! still letting a power user override any individual role. An optional
//! `accent` adds one color of personality without breaking the monochrome
//! character.

use serde::{Deserialize, Serialize};

use crate::color::Color;

/// Whether a theme reads as dark-on-light or light-on-dark. Used to pick
/// elevation/shadow behavior and to let apps adapt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    Dark,
    Light,
}

impl Appearance {
    pub fn is_dark(self) -> bool {
        matches!(self, Appearance::Dark)
    }
}

/// The resolved set of semantic color roles the renderer consumes.
///
/// Roles flow from background to foreground:
/// `base → surface → surface_raised → overlay`, with `ink*` as foreground
/// strengths and `line*` as structure.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Theme {
    pub name: String,
    pub appearance: Appearance,

    /// Seeds kept for reference / re-derivation in editors.
    pub base_seed: Color,
    pub ink_seed: Color,

    // Surfaces, deepest to highest.
    pub base: Color,
    pub surface: Color,
    pub surface_raised: Color,
    pub overlay: Color,

    // Foreground strengths, strongest to faintest.
    pub ink: Color,
    pub ink_muted: Color,
    pub ink_subtle: Color,
    pub ink_faint: Color,

    // Structure.
    pub line: Color,
    pub line_strong: Color,

    // The single accent + readable text on it.
    pub accent: Color,
    pub accent_ink: Color,

    // Effects.
    pub shadow: Color,
    pub glow: Color,
    /// Dim layer drawn behind modals.
    pub scrim: Color,
    /// Positive/negative status inks (kept near-mono by default).
    pub positive: Color,
    pub negative: Color,
}

/// The fixed interpolation stops (`mix(base, ink, t)`) that turn two seeds
/// into a full role set. Tuned for both dark and light because the mix is
/// symmetric in the seeds.
mod stop {
    pub const SURFACE: f32 = 0.045;
    pub const SURFACE_RAISED: f32 = 0.085;
    pub const OVERLAY: f32 = 0.12;
    pub const LINE: f32 = 0.16;
    pub const LINE_STRONG: f32 = 0.28;
    pub const INK_MUTED: f32 = 0.74;
    pub const INK_SUBTLE: f32 = 0.56;
    pub const INK_FAINT: f32 = 0.40;
}

impl Theme {
    /// Derive a complete monochrome theme from two seeds.
    ///
    /// `accent` defaults to `ink` (pure monochrome). Pass a colored accent
    /// later via [`Theme::with_accent`].
    pub fn mono(
        name: impl Into<String>,
        base: Color,
        ink: Color,
        appearance: Appearance,
    ) -> Self {
        let base = base.with_alpha(255);
        let ink = ink.with_alpha(255);
        let m = |t: f32| base.mix(ink, t);

        let overlay = m(stop::OVERLAY);
        Theme {
            name: name.into(),
            appearance,
            base_seed: base,
            ink_seed: ink,

            base,
            surface: m(stop::SURFACE),
            surface_raised: m(stop::SURFACE_RAISED),
            overlay,

            ink,
            ink_muted: m(stop::INK_MUTED),
            ink_subtle: m(stop::INK_SUBTLE),
            ink_faint: m(stop::INK_FAINT),

            line: m(stop::LINE),
            line_strong: m(stop::LINE_STRONG),

            accent: ink,
            accent_ink: base,

            shadow: Color::rgba(0, 0, 0, if appearance.is_dark() { 160 } else { 60 }),
            glow: ink.with_alpha(28),
            scrim: base.with_alpha(if appearance.is_dark() { 170 } else { 120 }),
            positive: ink, // overridden by presets that want a tinted status
            negative: ink,
        }
    }

    /// Return a copy with a colored accent. `accent_ink` is auto-chosen for
    /// readable contrast on the accent.
    pub fn with_accent(mut self, accent: Color) -> Self {
        self.accent = accent;
        self.accent_ink = accent.best_ink();
        self
    }

    /// Override the status inks (positive/negative).
    pub fn with_status(mut self, positive: Color, negative: Color) -> Self {
        self.positive = positive;
        self.negative = negative;
        self
    }

    /// Flip a theme to the opposite appearance by swapping the seeds. The
    /// derived ramp regenerates, so `obsidian().inverted()` is a clean
    /// light counterpart.
    pub fn inverted(&self) -> Theme {
        let appearance = if self.appearance.is_dark() {
            Appearance::Light
        } else {
            Appearance::Dark
        };
        Theme::mono(
            format!("{} (inverted)", self.name),
            self.ink_seed,
            self.base_seed,
            appearance,
        )
        .with_accent(self.accent)
    }

    /// Contrast ratio of primary ink over the base surface — should be
    /// comfortably AAA (>= 7.0) for any sane theme.
    pub fn ink_contrast(&self) -> f64 {
        self.ink.contrast_ratio(&self.base)
    }

    // ---- Built-in presets ------------------------------------------------

    /// The flagship dark theme: near-black base, near-white ink.
    pub fn obsidian() -> Self {
        Theme::mono(
            "Obsidian",
            Color::rgb(0x0A, 0x0A, 0x0B),
            Color::rgb(0xF5, 0xF5, 0xF4),
            Appearance::Dark,
        )
        .with_status(Color::rgb(0xCF, 0xF5, 0xD8), Color::rgb(0xF5, 0xCF, 0xCF))
    }

    /// The flagship light theme: warm paper-white base, near-black ink.
    pub fn paper() -> Self {
        Theme::mono(
            "Paper",
            Color::rgb(0xFA, 0xFA, 0xF7),
            Color::rgb(0x0B, 0x0B, 0x0C),
            Appearance::Light,
        )
        .with_status(Color::rgb(0x1E, 0x4D, 0x2B), Color::rgb(0x6E, 0x1F, 0x1F))
    }

    /// A neutral graphite mid-dark theme — softer than Obsidian.
    pub fn graphite() -> Self {
        Theme::mono(
            "Graphite",
            Color::rgb(0x17, 0x18, 0x1A),
            Color::rgb(0xE7, 0xE8, 0xEA),
            Appearance::Dark,
        )
    }
}

impl Default for Theme {
    fn default() -> Self {
        Theme::obsidian()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_are_accessible() {
        // Primary ink over base should meet WCAG AAA for body text.
        assert!(Theme::obsidian().ink_contrast() >= 7.0);
        assert!(Theme::paper().ink_contrast() >= 7.0);
        assert!(Theme::graphite().ink_contrast() >= 7.0);
    }

    #[test]
    fn ramp_is_ordered_dark() {
        let t = Theme::obsidian();
        // Surfaces get progressively lighter from base in a dark theme.
        assert!(t.surface.relative_luminance() >= t.base.relative_luminance());
        assert!(t.surface_raised.relative_luminance() >= t.surface.relative_luminance());
        assert!(t.overlay.relative_luminance() >= t.surface_raised.relative_luminance());
        // Ink strengths decrease toward the base.
        assert!(t.ink.relative_luminance() > t.ink_muted.relative_luminance());
        assert!(t.ink_muted.relative_luminance() > t.ink_subtle.relative_luminance());
        assert!(t.ink_subtle.relative_luminance() > t.ink_faint.relative_luminance());
    }

    #[test]
    fn inverted_flips_appearance_and_stays_accessible() {
        let dark = Theme::obsidian();
        let light = dark.inverted();
        assert_eq!(light.appearance, Appearance::Light);
        assert!(light.ink_contrast() >= 7.0);
    }

    #[test]
    fn accent_ink_is_readable() {
        let t = Theme::obsidian().with_accent(Color::rgb(0x3B, 0x82, 0xF6));
        assert!(t.accent.contrast_ratio(&t.accent_ink) >= 3.0);
    }
}

//! # nyx-design
//!
//! The Nyx OS design system. Nyx is **monochrome by design and infinitely
//! customizable**: a complete, accessible palette is derived from two seed
//! colors, and every token — color role, type scale, spacing, radius, motion
//! curve, elevation — is data that a theme file can override.
//!
//! ```
//! use nyx_design::{DesignSystem, Theme};
//!
//! // The flagship dark theme.
//! let ds = DesignSystem::obsidian();
//! assert!(ds.theme.ink_contrast() >= 7.0); // WCAG AAA out of the box
//!
//! // Or load a fully custom theme from TOML.
//! let custom = DesignSystem::from_toml(r##"
//!     preset = "paper"
//!     accent = "#3B82F6"
//! "##).unwrap();
//! assert_eq!(custom.theme.name, "Paper");
//! ```

mod color;
mod config;
mod theme;
mod tokens;

pub use color::{Color, ColorError};
pub use config::{
    DesignSpec, LoadError, RadiiOverrides, SpacingOverrides, ThemeOverrides, TypographyOverrides,
};
pub use theme::{Appearance, Theme};
pub use tokens::{
    Easing, Elevation, FontStack, Motion, Radii, Shadow, Spacing, Typography, Weights,
};

/// The complete set of resolved design tokens the UI renders from.
#[derive(Clone, Debug, PartialEq)]
pub struct DesignSystem {
    pub theme: Theme,
    pub typography: Typography,
    pub spacing: Spacing,
    pub radii: Radii,
    pub motion: Motion,
    pub elevation: Elevation,
}

impl DesignSystem {
    /// Build a design system around a given [`Theme`], using default tokens
    /// and elevation appropriate to the theme's appearance.
    pub fn with_theme(theme: Theme) -> Self {
        let elevation = if theme.appearance.is_dark() {
            Elevation::for_dark()
        } else {
            Elevation::for_light()
        };
        DesignSystem {
            theme,
            typography: Typography::default(),
            spacing: Spacing::default(),
            radii: Radii::default(),
            motion: Motion::default(),
            elevation,
        }
    }

    /// The flagship dark experience.
    pub fn obsidian() -> Self {
        Self::with_theme(Theme::obsidian())
    }

    /// The flagship light experience.
    pub fn paper() -> Self {
        Self::with_theme(Theme::paper())
    }

    /// Softer mid-dark graphite.
    pub fn graphite() -> Self {
        Self::with_theme(Theme::graphite())
    }

    /// Parse and resolve a design system from a TOML theme document.
    pub fn from_toml(src: &str) -> Result<Self, LoadError> {
        Ok(DesignSpec::from_toml(src)?.resolve())
    }

    /// Convenience: a value `t` (0..=1) eased by the standard curve.
    pub fn ease(&self, t: f32) -> f32 {
        self.motion.standard.at(t)
    }
}

impl Default for DesignSystem {
    fn default() -> Self {
        Self::obsidian()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_build() {
        for ds in [
            DesignSystem::obsidian(),
            DesignSystem::paper(),
            DesignSystem::graphite(),
        ] {
            assert!(ds.theme.ink_contrast() >= 7.0);
            assert!(ds.typography.size(1) > ds.typography.size(0));
        }
    }

    #[test]
    fn from_toml_works() {
        let ds = DesignSystem::from_toml("preset = \"graphite\"").unwrap();
        assert_eq!(ds.theme.name, "Graphite");
    }
}

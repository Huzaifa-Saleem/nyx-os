//! Loading and overriding a [`DesignSystem`] from human-friendly TOML.
//!
//! A theme file picks one of the built-in presets (or a pair of seeds) and
//! then overrides any individual role or token it cares about. Everything is
//! optional, so a one-line file is valid and a fully-specified file is too.
//!
//! ```toml
//! preset = "obsidian"
//! accent = "#E8E8E3"
//!
//! [typography]
//! base_size = 15.5
//! scale_ratio = 1.22
//!
//! [theme]            # individual role overrides win over the preset
//! overlay = "#161618"
//! ```

use serde::{Deserialize, Serialize};

use crate::color::Color;
use crate::theme::{Appearance, Theme};
use crate::tokens::{Radii, Spacing, Typography};
use crate::DesignSystem;

/// Top-level theme document.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DesignSpec {
    /// A built-in preset name: `obsidian` | `paper` | `graphite`.
    pub preset: Option<String>,
    /// Seeds for an ad-hoc monochrome theme (used when `preset` is absent).
    pub base: Option<Color>,
    pub ink: Option<Color>,
    pub appearance: Option<Appearance>,
    pub name: Option<String>,
    /// A single accent color layered on top of the monochrome base.
    pub accent: Option<Color>,

    /// Per-role overrides applied last.
    pub theme: ThemeOverrides,
    pub typography: TypographyOverrides,
    pub spacing: SpacingOverrides,
    pub radii: RadiiOverrides,
}

/// Optional overrides for any semantic color role.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ThemeOverrides {
    pub base: Option<Color>,
    pub surface: Option<Color>,
    pub surface_raised: Option<Color>,
    pub overlay: Option<Color>,
    pub ink: Option<Color>,
    pub ink_muted: Option<Color>,
    pub ink_subtle: Option<Color>,
    pub ink_faint: Option<Color>,
    pub line: Option<Color>,
    pub line_strong: Option<Color>,
    pub accent: Option<Color>,
    pub accent_ink: Option<Color>,
    pub shadow: Option<Color>,
    pub glow: Option<Color>,
    pub scrim: Option<Color>,
    pub positive: Option<Color>,
    pub negative: Option<Color>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TypographyOverrides {
    pub base_size: Option<f32>,
    pub scale_ratio: Option<f32>,
    pub line_height: Option<f32>,
    pub tracking: Option<f32>,
    pub display: Option<Vec<String>>,
    pub text: Option<Vec<String>>,
    pub mono: Option<Vec<String>>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SpacingOverrides {
    pub unit: Option<f32>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RadiiOverrides {
    pub xs: Option<f32>,
    pub sm: Option<f32>,
    pub md: Option<f32>,
    pub lg: Option<f32>,
    pub xl: Option<f32>,
    pub pill: Option<f32>,
}

/// Error from loading a theme document.
#[derive(Debug)]
pub enum LoadError {
    Toml(toml::de::Error),
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LoadError::Toml(e) => write!(f, "invalid theme TOML: {e}"),
        }
    }
}

impl std::error::Error for LoadError {}

impl DesignSpec {
    /// Parse a [`DesignSpec`] from a TOML string.
    pub fn from_toml(src: &str) -> Result<Self, LoadError> {
        toml::from_str(src).map_err(LoadError::Toml)
    }

    /// Resolve the spec into a concrete [`DesignSystem`].
    pub fn resolve(&self) -> DesignSystem {
        // 1. Start from a preset or ad-hoc seeds.
        let mut theme = match self.preset.as_deref() {
            Some("paper") => Theme::paper(),
            Some("graphite") => Theme::graphite(),
            Some("obsidian") | None => {
                if self.preset.is_none() && (self.base.is_some() || self.ink.is_some()) {
                    let appearance = self.appearance.unwrap_or(Appearance::Dark);
                    let (def_base, def_ink) = match appearance {
                        Appearance::Dark => (Color::rgb(0x0A, 0x0A, 0x0B), Color::WHITE),
                        Appearance::Light => (Color::rgb(0xFA, 0xFA, 0xF7), Color::BLACK),
                    };
                    Theme::mono(
                        self.name.clone().unwrap_or_else(|| "Custom".into()),
                        self.base.unwrap_or(def_base),
                        self.ink.unwrap_or(def_ink),
                        appearance,
                    )
                } else {
                    Theme::obsidian()
                }
            }
            Some(other) => {
                // Unknown preset name: fall back to Obsidian but keep the name.
                let mut t = Theme::obsidian();
                t.name = other.to_string();
                t
            }
        };

        if let Some(name) = &self.name {
            theme.name = name.clone();
        }
        // 2. Apply a single accent if requested.
        if let Some(accent) = self.accent {
            theme = theme.with_accent(accent);
        }
        // 3. Apply explicit per-role overrides last.
        self.theme.apply(&mut theme);

        // Tokens.
        let mut elevation = if theme.appearance.is_dark() {
            crate::tokens::Elevation::for_dark()
        } else {
            crate::tokens::Elevation::for_light()
        };
        // Tint shadows toward the theme shadow color for cohesion.
        elevation.low.color = theme.shadow.with_alpha(elevation.low.color.a);
        elevation.medium.color = theme.shadow.with_alpha(elevation.medium.color.a);
        elevation.high.color = theme.shadow.with_alpha(elevation.high.color.a);
        elevation.overlay.color = theme.shadow.with_alpha(elevation.overlay.color.a);

        let mut ds = DesignSystem {
            theme,
            typography: Typography::default(),
            spacing: Spacing::default(),
            radii: Radii::default(),
            motion: Default::default(),
            elevation,
        };
        self.typography.apply(&mut ds.typography);
        self.spacing.apply(&mut ds.spacing);
        self.radii.apply(&mut ds.radii);
        ds
    }
}

impl ThemeOverrides {
    fn apply(&self, t: &mut Theme) {
        macro_rules! set {
            ($($f:ident),* $(,)?) => {$(
                if let Some(v) = self.$f { t.$f = v; }
            )*};
        }
        set!(
            base,
            surface,
            surface_raised,
            overlay,
            ink,
            ink_muted,
            ink_subtle,
            ink_faint,
            line,
            line_strong,
            accent,
            accent_ink,
            shadow,
            glow,
            scrim,
            positive,
            negative,
        );
    }
}

impl TypographyOverrides {
    fn apply(&self, t: &mut Typography) {
        if let Some(v) = self.base_size {
            t.base_size = v;
        }
        if let Some(v) = self.scale_ratio {
            t.scale_ratio = v;
        }
        if let Some(v) = self.line_height {
            t.line_height = v;
        }
        if let Some(v) = self.tracking {
            t.tracking = v;
        }
        if let Some(v) = &self.display {
            t.display = crate::tokens::FontStack::new(v.clone());
        }
        if let Some(v) = &self.text {
            t.text = crate::tokens::FontStack::new(v.clone());
        }
        if let Some(v) = &self.mono {
            t.mono = crate::tokens::FontStack::new(v.clone());
        }
    }
}

impl SpacingOverrides {
    fn apply(&self, s: &mut Spacing) {
        if let Some(v) = self.unit {
            s.unit = v;
        }
    }
}

impl RadiiOverrides {
    fn apply(&self, r: &mut Radii) {
        if let Some(v) = self.xs {
            r.xs = v;
        }
        if let Some(v) = self.sm {
            r.sm = v;
        }
        if let Some(v) = self.md {
            r.md = v;
        }
        if let Some(v) = self.lg {
            r.lg = v;
        }
        if let Some(v) = self.xl {
            r.xl = v;
        }
        if let Some(v) = self.pill {
            r.pill = v;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_doc_is_obsidian() {
        let ds = DesignSpec::from_toml("").unwrap().resolve();
        assert_eq!(ds.theme.name, "Obsidian");
    }

    #[test]
    fn preset_and_overrides() {
        let src = r##"
            preset = "paper"
            accent = "#3B82F6"
            name = "Studio Light"

            [typography]
            base_size = 16.0
            scale_ratio = 1.25

            [theme]
            overlay = "#EFEFEA"

            [radii]
            md = 14.0
        "##;
        let ds = DesignSpec::from_toml(src).unwrap().resolve();
        assert_eq!(ds.theme.name, "Studio Light");
        assert_eq!(ds.theme.appearance, Appearance::Light);
        assert_eq!(ds.theme.accent, Color::from_hex("#3B82F6").unwrap());
        assert_eq!(ds.theme.overlay, Color::from_hex("#EFEFEA").unwrap());
        assert_eq!(ds.typography.base_size, 16.0);
        assert_eq!(ds.radii.md, 14.0);
    }

    #[test]
    fn ad_hoc_seeds() {
        let src = r##"
            base = "#101014"
            ink = "#EDEDF2"
            appearance = "dark"
            name = "Midnight"
        "##;
        let ds = DesignSpec::from_toml(src).unwrap().resolve();
        assert_eq!(ds.theme.name, "Midnight");
        assert_eq!(ds.theme.base, Color::from_hex("#101014").unwrap());
        assert!(ds.theme.ink_contrast() >= 7.0);
    }

    #[test]
    fn unknown_field_is_rejected() {
        // deny_unknown_fields keeps theme files honest.
        assert!(DesignSpec::from_toml("nonsense = 1").is_err());
    }

    #[test]
    fn roundtrip_serialize() {
        let ds = DesignSpec {
            preset: Some("obsidian".into()),
            ..Default::default()
        };
        let s = toml::to_string(&ds).unwrap();
        let back = DesignSpec::from_toml(&s).unwrap();
        assert_eq!(back.preset.as_deref(), Some("obsidian"));
    }
}

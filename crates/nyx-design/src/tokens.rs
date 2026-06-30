//! Non-color design tokens: typography, spacing, radii, motion, elevation.
//!
//! Every token group is plain data so a theme file can override any field
//! and the renderer can read values directly. Sizes are in logical pixels
//! and durations in milliseconds unless noted.

use serde::{Deserialize, Serialize};

use crate::color::Color;

/// An ordered list of font family names, tried in order by the renderer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FontStack {
    pub families: Vec<String>,
}

impl FontStack {
    pub fn new<I, S>(families: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        FontStack {
            families: families.into_iter().map(Into::into).collect(),
        }
    }

    /// The preferred family name, if any.
    pub fn primary(&self) -> Option<&str> {
        self.families.first().map(String::as_str)
    }
}

/// Named font weights (CSS-style numeric weights).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Weights {
    pub light: u16,
    pub regular: u16,
    pub medium: u16,
    pub semibold: u16,
    pub bold: u16,
}

impl Default for Weights {
    fn default() -> Self {
        Weights {
            light: 300,
            regular: 400,
            medium: 500,
            semibold: 600,
            bold: 700,
        }
    }
}

/// Typography scale driven by a modular ratio so the whole UI rescales
/// coherently from a single `base_size`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Typography {
    pub display: FontStack,
    pub text: FontStack,
    pub mono: FontStack,
    pub base_size: f32,
    pub scale_ratio: f32,
    pub line_height: f32,
    /// Letter spacing in `em` (negative tightens).
    pub tracking: f32,
    pub weights: Weights,
}

impl Typography {
    /// Size at a modular-scale `step` relative to `base_size`
    /// (step 0 == base, +1 == one ratio up, -1 == one ratio down).
    pub fn size(&self, step: i32) -> f32 {
        self.base_size * self.scale_ratio.powi(step)
    }

    pub fn line_px(&self, step: i32) -> f32 {
        self.size(step) * self.line_height
    }
}

impl Default for Typography {
    fn default() -> Self {
        Typography {
            // Nyx ships with the host's grotesque/geometric sans as display
            // and the system UI sans as text; the renderer maps these to the
            // best available local font.
            display: FontStack::new([
                "SF Pro Display",
                "Inter",
                "Helvetica Neue",
                "Arial",
                "sans-serif",
            ]),
            text: FontStack::new([
                "SF Pro Text",
                "Inter",
                "Helvetica Neue",
                "Arial",
                "sans-serif",
            ]),
            mono: FontStack::new([
                "SF Mono",
                "JetBrains Mono",
                "Menlo",
                "Monaco",
                "monospace",
            ]),
            base_size: 15.0,
            scale_ratio: 1.2,
            line_height: 1.45,
            tracking: 0.0,
            weights: Weights::default(),
        }
    }
}

/// Spacing scale built from a single base `unit`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spacing {
    pub unit: f32,
}

impl Spacing {
    /// `n` base units in pixels.
    pub fn at(&self, n: f32) -> f32 {
        self.unit * n
    }
}

impl Default for Spacing {
    fn default() -> Self {
        Spacing { unit: 4.0 }
    }
}

/// Corner radius scale.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Radii {
    pub xs: f32,
    pub sm: f32,
    pub md: f32,
    pub lg: f32,
    pub xl: f32,
    /// Effectively a full pill / circle.
    pub pill: f32,
}

impl Default for Radii {
    fn default() -> Self {
        Radii {
            xs: 4.0,
            sm: 8.0,
            md: 12.0,
            lg: 18.0,
            xl: 28.0,
            pill: 9999.0,
        }
    }
}

/// A cubic Bézier easing curve with implied endpoints `P0=(0,0)` and
/// `P3=(1,1)`, matching the CSS `cubic-bezier(x1, y1, x2, y2)` model.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Easing {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
}

impl Easing {
    pub const fn new(x1: f32, y1: f32, x2: f32, y2: f32) -> Self {
        Easing { x1, y1, x2, y2 }
    }

    /// Standard "ease" (CSS default).
    pub const STANDARD: Easing = Easing::new(0.4, 0.0, 0.2, 1.0);
    /// Decelerate — enters fast, settles softly. Great for things appearing.
    pub const DECELERATE: Easing = Easing::new(0.0, 0.0, 0.2, 1.0);
    /// Accelerate — eases out, for things leaving.
    pub const ACCELERATE: Easing = Easing::new(0.4, 0.0, 1.0, 1.0);
    /// Emphasized, slightly overshooting feel for hero motion.
    pub const EMPHASIZED: Easing = Easing::new(0.2, 0.0, 0.0, 1.0);
    pub const LINEAR: Easing = Easing::new(0.0, 0.0, 1.0, 1.0);

    /// Evaluate eased output `y` for input progress `x` in `0.0..=1.0`.
    pub fn at(&self, x: f32) -> f32 {
        let x = x.clamp(0.0, 1.0);
        if x <= 0.0 {
            return 0.0;
        }
        if x >= 1.0 {
            return 1.0;
        }
        let t = self.solve_t_for_x(x);
        bezier(self.y1, self.y2, t)
    }

    /// Solve for the curve parameter `t` that produces the given `x`
    /// using Newton–Raphson with a bisection fallback.
    fn solve_t_for_x(&self, x: f32) -> f32 {
        let mut t = x; // good initial guess for monotone curves
        for _ in 0..8 {
            let fx = bezier(self.x1, self.x2, t) - x;
            if fx.abs() < 1e-6 {
                return t;
            }
            let d = bezier_derivative(self.x1, self.x2, t);
            if d.abs() < 1e-6 {
                break;
            }
            t -= fx / d;
        }
        // Bisection fallback keeps us correct for ill-conditioned curves.
        let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
        let mut t = x;
        for _ in 0..32 {
            let xe = bezier(self.x1, self.x2, t);
            if (xe - x).abs() < 1e-6 {
                break;
            }
            if xe < x {
                lo = t;
            } else {
                hi = t;
            }
            t = 0.5 * (lo + hi);
        }
        t
    }
}

/// Bézier component value for given control coordinates `c1`, `c2`
/// (endpoints fixed at 0 and 1) at parameter `t`.
fn bezier(c1: f32, c2: f32, t: f32) -> f32 {
    let u = 1.0 - t;
    // 3·u²·t·c1 + 3·u·t²·c2 + t³  (P0=0, P3=1)
    3.0 * u * u * t * c1 + 3.0 * u * t * t * c2 + t * t * t
}

fn bezier_derivative(c1: f32, c2: f32, t: f32) -> f32 {
    let u = 1.0 - t;
    3.0 * u * u * c1 + 6.0 * u * t * (c2 - c1) + 3.0 * t * t * (1.0 - c2)
}

/// Motion tokens: durations in ms plus the curve vocabulary.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Motion {
    pub instant: u32,
    pub fast: u32,
    pub base: u32,
    pub slow: u32,
    pub standard: Easing,
    pub decelerate: Easing,
    pub accelerate: Easing,
    pub emphasized: Easing,
}

impl Default for Motion {
    fn default() -> Self {
        Motion {
            instant: 80,
            fast: 140,
            base: 220,
            slow: 360,
            standard: Easing::STANDARD,
            decelerate: Easing::DECELERATE,
            accelerate: Easing::ACCELERATE,
            emphasized: Easing::EMPHASIZED,
        }
    }
}

/// A drop shadow / glow specification.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shadow {
    pub dx: f32,
    pub dy: f32,
    pub blur: f32,
    pub spread: f32,
    pub color: Color,
}

impl Shadow {
    pub const NONE: Shadow = Shadow {
        dx: 0.0,
        dy: 0.0,
        blur: 0.0,
        spread: 0.0,
        color: Color::TRANSPARENT,
    };
}

/// Elevation ramp from flush to floating overlay.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Elevation {
    pub low: Shadow,
    pub medium: Shadow,
    pub high: Shadow,
    pub overlay: Shadow,
}

impl Elevation {
    /// Elevation tuned for a dark surface (soft, mostly-black shadows).
    pub fn for_dark() -> Self {
        Elevation {
            low: Shadow {
                dx: 0.0,
                dy: 1.0,
                blur: 2.0,
                spread: 0.0,
                color: Color::rgba(0, 0, 0, 90),
            },
            medium: Shadow {
                dx: 0.0,
                dy: 6.0,
                blur: 18.0,
                spread: -2.0,
                color: Color::rgba(0, 0, 0, 120),
            },
            high: Shadow {
                dx: 0.0,
                dy: 16.0,
                blur: 40.0,
                spread: -6.0,
                color: Color::rgba(0, 0, 0, 150),
            },
            overlay: Shadow {
                dx: 0.0,
                dy: 28.0,
                blur: 70.0,
                spread: -10.0,
                color: Color::rgba(0, 0, 0, 175),
            },
        }
    }

    /// Elevation tuned for a light surface (lighter, cooler shadows).
    pub fn for_light() -> Self {
        Elevation {
            low: Shadow {
                dx: 0.0,
                dy: 1.0,
                blur: 2.0,
                spread: 0.0,
                color: Color::rgba(15, 15, 20, 28),
            },
            medium: Shadow {
                dx: 0.0,
                dy: 8.0,
                blur: 24.0,
                spread: -4.0,
                color: Color::rgba(15, 15, 20, 40),
            },
            high: Shadow {
                dx: 0.0,
                dy: 18.0,
                blur: 44.0,
                spread: -8.0,
                color: Color::rgba(15, 15, 20, 55),
            },
            overlay: Shadow {
                dx: 0.0,
                dy: 30.0,
                blur: 72.0,
                spread: -12.0,
                color: Color::rgba(15, 15, 20, 70),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typography_modular_scale() {
        let t = Typography::default();
        assert!((t.size(0) - t.base_size).abs() < 1e-4);
        assert!(t.size(1) > t.size(0));
        assert!(t.size(-1) < t.size(0));
    }

    #[test]
    fn easing_endpoints_and_monotonic() {
        let e = Easing::STANDARD;
        assert!(e.at(0.0).abs() < 1e-4);
        assert!((e.at(1.0) - 1.0).abs() < 1e-4);
        let mut prev = -1.0;
        for i in 0..=20 {
            let y = e.at(i as f32 / 20.0);
            assert!(y >= prev - 1e-3, "non-monotonic at {i}: {y} < {prev}");
            prev = y;
        }
    }

    #[test]
    fn linear_easing_is_identity() {
        let e = Easing::LINEAR;
        for i in 0..=10 {
            let x = i as f32 / 10.0;
            assert!((e.at(x) - x).abs() < 1e-3, "x={x} -> {}", e.at(x));
        }
    }

    #[test]
    fn spacing_scale() {
        let s = Spacing::default();
        assert_eq!(s.at(2.0), 8.0);
    }
}

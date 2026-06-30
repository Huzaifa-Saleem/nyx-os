//! Color primitive for Nyx OS.
//!
//! Colors are stored as straight (non-premultiplied) 8-bit sRGB + alpha.
//! The type is deliberately tiny and `Copy` so tokens can be passed around
//! freely. Serde (de)serializes a color as a hex string (`"#0A0A0B"` /
//! `"#0A0A0BFF"`), which keeps theme TOML human-friendly.

use std::fmt;

use serde::{de, Deserialize, Deserializer, Serialize, Serializer};

/// A straight-alpha sRGB color.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const TRANSPARENT: Color = Color::rgba(0, 0, 0, 0);
    pub const BLACK: Color = Color::rgb(0, 0, 0);
    pub const WHITE: Color = Color::rgb(255, 255, 255);

    #[inline]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Color { r, g, b, a: 255 }
    }

    #[inline]
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Color { r, g, b, a }
    }

    /// A pure gray at the given level (0 = black, 255 = white).
    #[inline]
    pub const fn gray(v: u8) -> Self {
        Color::rgb(v, v, v)
    }

    /// Parse `#RGB`, `#RGBA`, `#RRGGBB`, or `#RRGGBBAA` (the leading `#`
    /// is optional).
    pub fn from_hex(s: &str) -> Result<Color, ColorError> {
        let h = s.strip_prefix('#').unwrap_or(s).trim();
        let parse = |slice: &str| u8::from_str_radix(slice, 16);
        let dup = |c: char| -> Result<u8, ColorError> {
            let s: String = [c, c].iter().collect();
            parse(&s).map_err(|_| ColorError::Invalid)
        };
        match h.len() {
            3 => {
                let mut it = h.chars();
                Ok(Color::rgb(
                    dup(it.next().unwrap())?,
                    dup(it.next().unwrap())?,
                    dup(it.next().unwrap())?,
                ))
            }
            4 => {
                let mut it = h.chars();
                Ok(Color::rgba(
                    dup(it.next().unwrap())?,
                    dup(it.next().unwrap())?,
                    dup(it.next().unwrap())?,
                    dup(it.next().unwrap())?,
                ))
            }
            6 => Ok(Color::rgb(
                parse(&h[0..2]).map_err(|_| ColorError::Invalid)?,
                parse(&h[2..4]).map_err(|_| ColorError::Invalid)?,
                parse(&h[4..6]).map_err(|_| ColorError::Invalid)?,
            )),
            8 => Ok(Color::rgba(
                parse(&h[0..2]).map_err(|_| ColorError::Invalid)?,
                parse(&h[2..4]).map_err(|_| ColorError::Invalid)?,
                parse(&h[4..6]).map_err(|_| ColorError::Invalid)?,
                parse(&h[6..8]).map_err(|_| ColorError::Invalid)?,
            )),
            _ => Err(ColorError::Length(h.len())),
        }
    }

    /// `#RRGGBB` when opaque, `#RRGGBBAA` otherwise.
    pub fn to_hex(&self) -> String {
        if self.a == 255 {
            format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
        } else {
            format!("#{:02X}{:02X}{:02X}{:02X}", self.r, self.g, self.b, self.a)
        }
    }

    #[inline]
    pub const fn with_alpha(self, a: u8) -> Color {
        Color { a, ..self }
    }

    /// Set alpha from a `0.0..=1.0` fraction.
    #[inline]
    pub fn with_alpha_f(self, f: f32) -> Color {
        Color {
            a: (f.clamp(0.0, 1.0) * 255.0).round() as u8,
            ..self
        }
    }

    #[inline]
    pub fn alpha_f(&self) -> f32 {
        self.a as f32 / 255.0
    }

    /// Normalized straight-alpha components in `0.0..=1.0`.
    #[inline]
    pub fn to_f32(&self) -> [f32; 4] {
        [
            self.r as f32 / 255.0,
            self.g as f32 / 255.0,
            self.b as f32 / 255.0,
            self.a as f32 / 255.0,
        ]
    }

    /// Linear interpolation between two colors in straight sRGB space.
    /// `t = 0.0` yields `self`, `t = 1.0` yields `other`.
    pub fn mix(self, other: Color, t: f32) -> Color {
        let t = t.clamp(0.0, 1.0);
        let lerp = |a: u8, b: u8| -> u8 {
            (a as f32 + (b as f32 - a as f32) * t).round().clamp(0.0, 255.0) as u8
        };
        Color {
            r: lerp(self.r, other.r),
            g: lerp(self.g, other.g),
            b: lerp(self.b, other.b),
            a: lerp(self.a, other.a),
        }
    }

    #[inline]
    pub fn lighten(self, t: f32) -> Color {
        let a = self.a;
        self.mix(Color::WHITE, t).with_alpha(a)
    }

    #[inline]
    pub fn darken(self, t: f32) -> Color {
        let a = self.a;
        self.mix(Color::BLACK, t).with_alpha(a)
    }

    /// WCAG relative luminance in `0.0..=1.0`.
    pub fn relative_luminance(&self) -> f64 {
        fn lin(c: u8) -> f64 {
            let s = c as f64 / 255.0;
            if s <= 0.03928 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * lin(self.r) + 0.7152 * lin(self.g) + 0.0722 * lin(self.b)
    }

    /// WCAG contrast ratio (`1.0..=21.0`) against another color.
    pub fn contrast_ratio(&self, other: &Color) -> f64 {
        let a = self.relative_luminance();
        let b = other.relative_luminance();
        let (hi, lo) = if a >= b { (a, b) } else { (b, a) };
        (hi + 0.05) / (lo + 0.05)
    }

    /// Whether black or white text reads better on this background,
    /// returned as that ink color.
    pub fn best_ink(&self) -> Color {
        if self.contrast_ratio(&Color::BLACK) >= self.contrast_ratio(&Color::WHITE) {
            Color::BLACK
        } else {
            Color::WHITE
        }
    }

    /// Composite `self` (foreground) over `bg`, honoring `self`'s alpha.
    pub fn over(self, bg: Color) -> Color {
        let fa = self.alpha_f();
        let inv = 1.0 - fa;
        let blend = |f: u8, b: u8| ((f as f32 * fa) + (b as f32 * inv)).round() as u8;
        Color::rgb(
            blend(self.r, bg.r),
            blend(self.g, bg.g),
            blend(self.b, bg.b),
        )
    }
}

impl fmt::Debug for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Color({})", self.to_hex())
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

impl Serialize for Color {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_hex())
    }
}

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Color::from_hex(&s).map_err(de::Error::custom)
    }
}

/// Errors from [`Color::from_hex`].
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ColorError {
    Length(usize),
    Invalid,
}

impl fmt::Display for ColorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ColorError::Length(n) => {
                write!(f, "invalid hex color length {n}; expected 3, 4, 6 or 8 digits")
            }
            ColorError::Invalid => f.write_str("invalid hex color digits"),
        }
    }
}

impl fmt::Debug for ColorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl std::error::Error for ColorError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trip() {
        for s in ["#0A0A0B", "#FFFFFF", "#000000", "#12345678"] {
            let c = Color::from_hex(s).unwrap();
            assert_eq!(c.to_hex(), s);
        }
    }

    #[test]
    fn short_hex_expands() {
        assert_eq!(Color::from_hex("#fff").unwrap(), Color::WHITE);
        assert_eq!(Color::from_hex("0a0").unwrap(), Color::rgb(0, 0xAA, 0));
    }

    #[test]
    fn bad_hex_errors() {
        assert!(Color::from_hex("#xyz").is_err());
        assert!(Color::from_hex("#12345").is_err());
    }

    #[test]
    fn luminance_bounds() {
        assert!(Color::WHITE.relative_luminance() > 0.99);
        assert!(Color::BLACK.relative_luminance() < 0.01);
    }

    #[test]
    fn contrast_black_white_is_max() {
        let c = Color::WHITE.contrast_ratio(&Color::BLACK);
        assert!((c - 21.0).abs() < 0.01, "got {c}");
    }

    #[test]
    fn mix_midpoint() {
        let m = Color::BLACK.mix(Color::WHITE, 0.5);
        assert_eq!(m, Color::gray(128));
    }

    #[test]
    fn best_ink_picks_contrast() {
        assert_eq!(Color::gray(20).best_ink(), Color::WHITE);
        assert_eq!(Color::gray(240).best_ink(), Color::BLACK);
    }
}

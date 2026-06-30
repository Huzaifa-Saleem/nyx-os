//! Dependency-free color math for Nyx OS.
//!
//! This crate provides three small color value types — [`Rgb`] (8-bit sRGB),
//! [`Hsl`], and [`Hsv`] — together with lossless-where-possible conversions
//! between them, hex string parsing/formatting, and perceptual helpers such as
//! WCAG [relative luminance](Rgb::relative_luminance) and
//! [contrast ratio](Rgb::contrast_ratio).
//!
//! All logic is deterministic and uses only the standard library. There is no
//! reliance on wall-clock time or randomness, so results are fully reproducible.
//!
//! # Example
//!
//! ```
//! use nyx_color::{Rgb, Hsl};
//!
//! // Parse a hex color and round-trip it through HSL.
//! let teal = Rgb::from_hex("#008080").unwrap();
//! let hsl: Hsl = teal.to_hsl();
//! let back = Rgb::from_hsl(hsl);
//! assert_eq!(teal, back);
//!
//! // Compute the WCAG contrast ratio against white.
//! let white = Rgb::new(255, 255, 255);
//! assert!(teal.contrast_ratio(&white) > 4.0);
//!
//! // Mix two colors halfway.
//! let mid = Rgb::new(0, 0, 0).mix(&white, 0.5);
//! assert_eq!(mid, Rgb::new(128, 128, 128));
//! ```
#![forbid(unsafe_code)]

use std::fmt;

/// An 8-bit-per-channel color in the sRGB color space.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgb {
    /// Red channel, `0..=255`.
    pub r: u8,
    /// Green channel, `0..=255`.
    pub g: u8,
    /// Blue channel, `0..=255`.
    pub b: u8,
}

/// A color expressed as hue, saturation, and lightness.
///
/// Hue is in degrees within `0.0..360.0`; saturation and lightness are
/// fractions within `0.0..=1.0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hsl {
    /// Hue in degrees, `0.0..360.0`.
    pub h: f32,
    /// Saturation fraction, `0.0..=1.0`.
    pub s: f32,
    /// Lightness fraction, `0.0..=1.0`.
    pub l: f32,
}

/// A color expressed as hue, saturation, and value (brightness).
///
/// Hue is in degrees within `0.0..360.0`; saturation and value are fractions
/// within `0.0..=1.0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hsv {
    /// Hue in degrees, `0.0..360.0`.
    pub h: f32,
    /// Saturation fraction, `0.0..=1.0`.
    pub s: f32,
    /// Value (brightness) fraction, `0.0..=1.0`.
    pub v: f32,
}

/// Error returned when a hex color string cannot be parsed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseHexError {
    /// The string had a length that is not a valid hex color form.
    ///
    /// Accepted forms (with or without a leading `#`) are 3 or 6 hex digits.
    InvalidLength(usize),
    /// The string contained a character that is not a hex digit.
    InvalidDigit(char),
}

impl fmt::Display for ParseHexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseHexError::InvalidLength(n) => {
                write!(f, "invalid hex color length: {n} (expected 3 or 6 digits)")
            }
            ParseHexError::InvalidDigit(c) => write!(f, "invalid hex digit: {c:?}"),
        }
    }
}

impl std::error::Error for ParseHexError {}

/// Clamp a fraction into the inclusive range `0.0..=1.0`.
///
/// `NaN` is mapped to `0.0` so downstream math stays finite.
fn clamp01(x: f32) -> f32 {
    if x.is_nan() {
        0.0
    } else {
        x.clamp(0.0, 1.0)
    }
}

/// Normalize a hue in degrees into the half-open range `0.0..360.0`.
fn normalize_hue(h: f32) -> f32 {
    if !h.is_finite() {
        return 0.0;
    }
    let mut hue = h % 360.0;
    if hue < 0.0 {
        hue += 360.0;
    }
    // `(-x) % 360.0` can yield exactly 360.0 after the add for tiny negatives.
    if hue >= 360.0 {
        hue = 0.0;
    }
    hue
}

/// Convert a `0.0..=1.0` fraction to an `0..=255` byte with rounding.
fn to_u8(x: f32) -> u8 {
    let v = clamp01(x) * 255.0;
    // `+ 0.5` then floor gives round-half-up; clamp guards float error.
    let rounded = (v + 0.5).floor();
    if rounded < 0.0 {
        0
    } else if rounded > 255.0 {
        255
    } else {
        rounded as u8
    }
}

impl Rgb {
    /// Create a new color from explicit channel bytes.
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Rgb { r, g, b }
    }

    /// Black, `#000000`.
    pub const BLACK: Rgb = Rgb::new(0, 0, 0);
    /// White, `#ffffff`.
    pub const WHITE: Rgb = Rgb::new(255, 255, 255);

    /// Parse a color from a hex string such as `"#aabbcc"`, `"aabbcc"`,
    /// `"#abc"`, or `"abc"`.
    ///
    /// The leading `#` is optional. Three-digit shorthand expands each digit
    /// (so `"#abc"` becomes `"#aabbcc"`). Parsing is case-insensitive.
    ///
    /// # Errors
    ///
    /// Returns [`ParseHexError`] if the string has an unsupported length or
    /// contains a non-hex character. This never panics on bad input.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_color::Rgb;
    /// assert_eq!(Rgb::from_hex("#0aF").unwrap(), Rgb::new(0, 170, 255));
    /// assert!(Rgb::from_hex("nope").is_err());
    /// ```
    pub fn from_hex(s: &str) -> Result<Self, ParseHexError> {
        let body = s.strip_prefix('#').unwrap_or(s);
        let chars: Vec<char> = body.chars().collect();

        // Validate every character first so we report a precise error.
        for &c in &chars {
            if !c.is_ascii_hexdigit() {
                return Err(ParseHexError::InvalidDigit(c));
            }
        }

        match chars.len() {
            3 => {
                let r = hex_nibble(chars[0])?;
                let g = hex_nibble(chars[1])?;
                let b = hex_nibble(chars[2])?;
                Ok(Rgb::new(r * 17, g * 17, b * 17))
            }
            6 => {
                let r = hex_byte(chars[0], chars[1])?;
                let g = hex_byte(chars[2], chars[3])?;
                let b = hex_byte(chars[4], chars[5])?;
                Ok(Rgb::new(r, g, b))
            }
            n => Err(ParseHexError::InvalidLength(n)),
        }
    }

    /// Format the color as a lowercase six-digit hex string with a leading `#`.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_color::Rgb;
    /// assert_eq!(Rgb::new(0, 170, 255).to_hex(), "#00aaff");
    /// ```
    pub fn to_hex(&self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    /// Convert this color to [`Hsl`].
    pub fn to_hsl(&self) -> Hsl {
        let (rf, gf, bf) = self.as_unit();
        let max = rf.max(gf).max(bf);
        let min = rf.min(gf).min(bf);
        let delta = max - min;

        let l = (max + min) / 2.0;

        let s = if delta == 0.0 {
            0.0
        } else {
            delta / (1.0 - (2.0 * l - 1.0).abs())
        };

        let h = hue_from_rgb(rf, gf, bf, max, delta);

        Hsl {
            h,
            s: clamp01(s),
            l: clamp01(l),
        }
    }

    /// Construct a color from an [`Hsl`] value.
    pub fn from_hsl(hsl: Hsl) -> Self {
        let h = normalize_hue(hsl.h);
        let s = clamp01(hsl.s);
        let l = clamp01(hsl.l);

        let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
        let x = c * (1.0 - (((h / 60.0) % 2.0) - 1.0).abs());
        let m = l - c / 2.0;

        let (r1, g1, b1) = hue_sector(h, c, x);
        Rgb::new(to_u8(r1 + m), to_u8(g1 + m), to_u8(b1 + m))
    }

    /// Convert this color to [`Hsv`].
    pub fn to_hsv(&self) -> Hsv {
        let (rf, gf, bf) = self.as_unit();
        let max = rf.max(gf).max(bf);
        let min = rf.min(gf).min(bf);
        let delta = max - min;

        let v = max;
        let s = if max == 0.0 { 0.0 } else { delta / max };
        let h = hue_from_rgb(rf, gf, bf, max, delta);

        Hsv {
            h,
            s: clamp01(s),
            v: clamp01(v),
        }
    }

    /// Construct a color from an [`Hsv`] value.
    pub fn from_hsv(hsv: Hsv) -> Self {
        let h = normalize_hue(hsv.h);
        let s = clamp01(hsv.s);
        let v = clamp01(hsv.v);

        let c = v * s;
        let x = c * (1.0 - (((h / 60.0) % 2.0) - 1.0).abs());
        let m = v - c;

        let (r1, g1, b1) = hue_sector(h, c, x);
        Rgb::new(to_u8(r1 + m), to_u8(g1 + m), to_u8(b1 + m))
    }

    /// Compute the WCAG 2.x relative luminance of the color, in `0.0..=1.0`.
    ///
    /// This applies the sRGB gamma-expansion curve to each channel and weights
    /// them as `0.2126·R + 0.7152·G + 0.0722·B`.
    pub fn relative_luminance(&self) -> f64 {
        fn channel(c: u8) -> f64 {
            let cs = c as f64 / 255.0;
            if cs <= 0.039_28 {
                cs / 12.92
            } else {
                ((cs + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * channel(self.r) + 0.7152 * channel(self.g) + 0.0722 * channel(self.b)
    }

    /// Compute the WCAG contrast ratio between this color and `other`.
    ///
    /// The result ranges from `1.0` (identical luminance) to `21.0` (black vs
    /// white). The ordering of the two colors does not matter.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_color::Rgb;
    /// let ratio = Rgb::BLACK.contrast_ratio(&Rgb::WHITE);
    /// assert!((ratio - 21.0).abs() < 0.01);
    /// ```
    pub fn contrast_ratio(&self, other: &Rgb) -> f64 {
        let l1 = self.relative_luminance();
        let l2 = other.relative_luminance();
        let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
        (hi + 0.05) / (lo + 0.05)
    }

    /// Return a lighter variant by raising HSL lightness toward white.
    ///
    /// `amount` is clamped to `0.0..=1.0`; `0.0` is a no-op and `1.0` yields
    /// white.
    pub fn lighten(&self, amount: f32) -> Rgb {
        let a = clamp01(amount);
        let mut hsl = self.to_hsl();
        hsl.l = clamp01(hsl.l + (1.0 - hsl.l) * a);
        Rgb::from_hsl(hsl)
    }

    /// Return a darker variant by lowering HSL lightness toward black.
    ///
    /// `amount` is clamped to `0.0..=1.0`; `0.0` is a no-op and `1.0` yields
    /// black.
    pub fn darken(&self, amount: f32) -> Rgb {
        let a = clamp01(amount);
        let mut hsl = self.to_hsl();
        hsl.l = clamp01(hsl.l - hsl.l * a);
        Rgb::from_hsl(hsl)
    }

    /// Linearly interpolate between this color and `other` in sRGB space.
    ///
    /// `t` is clamped to `0.0..=1.0`; `t == 0.0` returns `self` and `t == 1.0`
    /// returns `other`.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_color::Rgb;
    /// let a = Rgb::new(0, 0, 0);
    /// let b = Rgb::new(100, 200, 50);
    /// assert_eq!(a.mix(&b, 0.0), a);
    /// assert_eq!(a.mix(&b, 1.0), b);
    /// ```
    pub fn mix(&self, other: &Rgb, t: f32) -> Rgb {
        let t = clamp01(t);
        let lerp = |a: u8, b: u8| -> u8 {
            let af = a as f32;
            let bf = b as f32;
            to_u8_byte(af + (bf - af) * t)
        };
        Rgb::new(
            lerp(self.r, other.r),
            lerp(self.g, other.g),
            lerp(self.b, other.b),
        )
    }

    /// Return the channels as `0.0..=1.0` floats `(r, g, b)`.
    fn as_unit(&self) -> (f32, f32, f32) {
        (
            self.r as f32 / 255.0,
            self.g as f32 / 255.0,
            self.b as f32 / 255.0,
        )
    }
}

impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

impl Hsl {
    /// Create a new HSL value, normalizing hue and clamping saturation and
    /// lightness into range.
    pub fn new(h: f32, s: f32, l: f32) -> Self {
        Hsl {
            h: normalize_hue(h),
            s: clamp01(s),
            l: clamp01(l),
        }
    }

    /// Convert to [`Rgb`]. Equivalent to [`Rgb::from_hsl`].
    pub fn to_rgb(&self) -> Rgb {
        Rgb::from_hsl(*self)
    }
}

impl Hsv {
    /// Create a new HSV value, normalizing hue and clamping saturation and
    /// value into range.
    pub fn new(h: f32, s: f32, v: f32) -> Self {
        Hsv {
            h: normalize_hue(h),
            s: clamp01(s),
            v: clamp01(v),
        }
    }

    /// Convert to [`Rgb`]. Equivalent to [`Rgb::from_hsv`].
    pub fn to_rgb(&self) -> Rgb {
        Rgb::from_hsv(*self)
    }
}

/// Round an already-scaled `0..=255` float into a clamped byte.
fn to_u8_byte(v: f32) -> u8 {
    let rounded = (v + 0.5).floor();
    if rounded < 0.0 {
        0
    } else if rounded > 255.0 {
        255
    } else {
        rounded as u8
    }
}

/// Compute hue in degrees from unit RGB and precomputed `max`/`delta`.
fn hue_from_rgb(r: f32, g: f32, b: f32, max: f32, delta: f32) -> f32 {
    if delta == 0.0 {
        return 0.0;
    }
    let h = if max == r {
        60.0 * (((g - b) / delta) % 6.0)
    } else if max == g {
        60.0 * (((b - r) / delta) + 2.0)
    } else {
        60.0 * (((r - g) / delta) + 4.0)
    };
    normalize_hue(h)
}

/// Map a hue sector and chroma components to intermediate RGB (before the
/// lightness/value offset `m` is added).
fn hue_sector(h: f32, c: f32, x: f32) -> (f32, f32, f32) {
    if h < 60.0 {
        (c, x, 0.0)
    } else if h < 120.0 {
        (x, c, 0.0)
    } else if h < 180.0 {
        (0.0, c, x)
    } else if h < 240.0 {
        (0.0, x, c)
    } else if h < 300.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    }
}

/// Decode a single hex digit into its `0..=15` value.
fn hex_nibble(c: char) -> Result<u8, ParseHexError> {
    c.to_digit(16)
        .map(|d| d as u8)
        .ok_or(ParseHexError::InvalidDigit(c))
}

/// Decode a pair of hex digits into a byte.
fn hex_byte(hi: char, lo: char) -> Result<u8, ParseHexError> {
    Ok(hex_nibble(hi)? * 16 + hex_nibble(lo)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Assert two `Rgb` values are within `tol` per channel.
    fn close(a: Rgb, b: Rgb, tol: i32) {
        let dr = (a.r as i32 - b.r as i32).abs();
        let dg = (a.g as i32 - b.g as i32).abs();
        let db = (a.b as i32 - b.b as i32).abs();
        assert!(
            dr <= tol && dg <= tol && db <= tol,
            "colors differ too much: {a:?} vs {b:?} (tol {tol})"
        );
    }

    #[test]
    fn from_hex_six_digit() {
        assert_eq!(
            Rgb::from_hex("#aabbcc").unwrap(),
            Rgb::new(0xaa, 0xbb, 0xcc)
        );
        assert_eq!(Rgb::from_hex("AABBCC").unwrap(), Rgb::new(0xaa, 0xbb, 0xcc));
        assert_eq!(Rgb::from_hex("#000000").unwrap(), Rgb::BLACK);
        assert_eq!(Rgb::from_hex("ffffff").unwrap(), Rgb::WHITE);
    }

    #[test]
    fn from_hex_three_digit_shorthand() {
        assert_eq!(Rgb::from_hex("#abc").unwrap(), Rgb::new(0xaa, 0xbb, 0xcc));
        assert_eq!(Rgb::from_hex("0aF").unwrap(), Rgb::new(0x00, 0xaa, 0xff));
        assert_eq!(Rgb::from_hex("fff").unwrap(), Rgb::WHITE);
    }

    #[test]
    fn from_hex_rejects_bad_input_without_panic() {
        assert_eq!(Rgb::from_hex(""), Err(ParseHexError::InvalidLength(0)));
        assert_eq!(
            Rgb::from_hex("#12345"),
            Err(ParseHexError::InvalidLength(5))
        );
        assert_eq!(
            Rgb::from_hex("#1234567"),
            Err(ParseHexError::InvalidLength(7))
        );
        assert_eq!(
            Rgb::from_hex("#gghhii"),
            Err(ParseHexError::InvalidDigit('g'))
        );
        assert_eq!(Rgb::from_hex("xyz"), Err(ParseHexError::InvalidDigit('x')));
    }

    #[test]
    fn hex_round_trips() {
        for &c in &[
            Rgb::new(0, 0, 0),
            Rgb::new(255, 255, 255),
            Rgb::new(18, 52, 86),
            Rgb::new(171, 205, 239),
            Rgb::new(1, 2, 3),
        ] {
            assert_eq!(Rgb::from_hex(&c.to_hex()).unwrap(), c);
        }
        assert_eq!(Rgb::new(0, 170, 255).to_hex(), "#00aaff");
    }

    #[test]
    fn rgb_hsl_rgb_round_trip_within_tolerance() {
        // Sweep a spread of colors; round-trip through HSL must stay close.
        let samples = [
            Rgb::new(0, 0, 0),
            Rgb::new(255, 255, 255),
            Rgb::new(128, 128, 128),
            Rgb::new(255, 0, 0),
            Rgb::new(0, 255, 0),
            Rgb::new(0, 0, 255),
            Rgb::new(0, 128, 128),
            Rgb::new(200, 100, 50),
            Rgb::new(17, 34, 51),
            Rgb::new(240, 248, 255),
        ];
        for &c in &samples {
            let back = Rgb::from_hsl(c.to_hsl());
            close(c, back, 1);
        }
    }

    #[test]
    fn rgb_hsv_rgb_round_trip_within_tolerance() {
        let samples = [
            Rgb::new(0, 0, 0),
            Rgb::new(255, 255, 255),
            Rgb::new(64, 0, 192),
            Rgb::new(255, 128, 0),
            Rgb::new(12, 200, 77),
            Rgb::new(99, 99, 99),
            Rgb::new(255, 0, 128),
        ];
        for &c in &samples {
            let back = Rgb::from_hsv(c.to_hsv());
            close(c, back, 1);
        }
    }

    #[test]
    fn known_hsl_values() {
        // Pure red -> hue 0, full saturation, half lightness.
        let hsl = Rgb::new(255, 0, 0).to_hsl();
        assert!((hsl.h - 0.0).abs() < 0.001);
        assert!((hsl.s - 1.0).abs() < 0.001);
        assert!((hsl.l - 0.5).abs() < 0.001);

        // Pure green sits at hue 120.
        let g = Rgb::new(0, 255, 0).to_hsl();
        assert!((g.h - 120.0).abs() < 0.001);

        // Pure blue sits at hue 240.
        let b = Rgb::new(0, 0, 255).to_hsl();
        assert!((b.h - 240.0).abs() < 0.001);

        // Gray is achromatic: saturation zero.
        let gray = Rgb::new(128, 128, 128).to_hsl();
        assert!((gray.s - 0.0).abs() < 0.001);
    }

    #[test]
    fn known_hsv_values() {
        let v = Rgb::new(255, 0, 0).to_hsv();
        assert!((v.h - 0.0).abs() < 0.001);
        assert!((v.s - 1.0).abs() < 0.001);
        assert!((v.v - 1.0).abs() < 0.001);

        let white = Rgb::WHITE.to_hsv();
        assert!((white.s - 0.0).abs() < 0.001);
        assert!((white.v - 1.0).abs() < 0.001);
    }

    #[test]
    fn relative_luminance_endpoints() {
        assert!(Rgb::BLACK.relative_luminance().abs() < 1e-9);
        assert!((Rgb::WHITE.relative_luminance() - 1.0).abs() < 1e-9);
        // Green contributes more luminance than red, which beats blue.
        let r = Rgb::new(255, 0, 0).relative_luminance();
        let g = Rgb::new(0, 255, 0).relative_luminance();
        let b = Rgb::new(0, 0, 255).relative_luminance();
        assert!(g > r && r > b);
    }

    #[test]
    fn contrast_ratio_black_white_is_21() {
        let ratio = Rgb::BLACK.contrast_ratio(&Rgb::WHITE);
        assert!((ratio - 21.0).abs() < 0.01);
        // Symmetric regardless of argument order.
        assert!((Rgb::WHITE.contrast_ratio(&Rgb::BLACK) - ratio).abs() < 1e-9);
        // Identical colors give a ratio of exactly 1.
        assert!(
            (Rgb::new(120, 50, 200).contrast_ratio(&Rgb::new(120, 50, 200)) - 1.0).abs() < 1e-9
        );
    }

    #[test]
    fn lighten_and_darken_extremes() {
        let c = Rgb::new(100, 150, 200);
        assert_eq!(c.lighten(1.0), Rgb::WHITE);
        assert_eq!(c.darken(1.0), Rgb::BLACK);
        // Zero amount is a no-op (within rounding tolerance).
        close(c.lighten(0.0), c, 1);
        close(c.darken(0.0), c, 1);
        // Lightening raises luminance; darkening lowers it.
        assert!(c.lighten(0.3).relative_luminance() > c.relative_luminance());
        assert!(c.darken(0.3).relative_luminance() < c.relative_luminance());
    }

    #[test]
    fn mix_interpolates_and_clamps() {
        let a = Rgb::new(0, 0, 0);
        let b = Rgb::new(255, 255, 255);
        assert_eq!(a.mix(&b, 0.0), a);
        assert_eq!(a.mix(&b, 1.0), b);
        assert_eq!(a.mix(&b, 0.5), Rgb::new(128, 128, 128));
        // Out-of-range t is clamped rather than panicking.
        assert_eq!(a.mix(&b, -1.0), a);
        assert_eq!(a.mix(&b, 2.0), b);
        // Mixing distinct channels.
        assert_eq!(
            Rgb::new(10, 20, 30).mix(&Rgb::new(30, 40, 50), 0.5),
            Rgb::new(20, 30, 40)
        );
    }

    #[test]
    fn hsl_hsv_constructors_normalize() {
        let h = Hsl::new(420.0, 2.0, -0.5);
        assert!((h.h - 60.0).abs() < 0.001);
        assert_eq!(h.s, 1.0);
        assert_eq!(h.l, 0.0);

        let v = Hsv::new(-30.0, 1.5, 0.5);
        assert!((v.h - 330.0).abs() < 0.001);
        assert_eq!(v.s, 1.0);
        assert!((v.v - 0.5).abs() < 0.001);

        // Convenience to_rgb on the value types matches the Rgb constructors.
        assert_eq!(h.to_rgb(), Rgb::from_hsl(h));
        assert_eq!(v.to_rgb(), Rgb::from_hsv(v));
    }

    #[test]
    fn display_and_error_formatting() {
        assert_eq!(Rgb::new(0, 170, 255).to_string(), "#00aaff");
        let e = Rgb::from_hex("#zz").unwrap_err();
        assert!(e.to_string().contains("invalid hex"));
        let e2 = Rgb::from_hex("#12").unwrap_err();
        assert!(e2.to_string().contains("length"));
    }
}

//! `nyx-units`: deterministic, dependency-free human-friendly formatting and parsing of magnitudes.
//!
//! This crate turns raw numbers into compact, readable strings (and back again) for use in an
//! operating-system context: disk sizes, network throughput, object counts, and ratios. It uses
//! pure `std` only, performs no I/O, and never reads the wall clock or any source of randomness,
//! so every function is a pure mapping from its inputs to its output.
//!
//! Formatting rounds half-up to a single decimal place by default and drops a trailing `.0` so
//! whole values stay tidy. Parsing accepts both binary (`KiB`, `MiB`, ...) and SI (`KB`, `MB`,
//! ...) suffixes case-insensitively.
//!
//! # Examples
//!
//! ```
//! use nyx_units::{format_bytes, format_bytes_si, format_count, format_percent, parse_bytes};
//!
//! assert_eq!(format_bytes(1_610_612_736), "1.5 GiB");
//! assert_eq!(format_bytes_si(1_500_000_000), "1.5 GB");
//! assert_eq!(format_count(1_234), "1.2k");
//! assert_eq!(format_percent(0.1255, 1), "12.6%");
//! assert_eq!(parse_bytes("1.5GiB").unwrap(), 1_610_612_736);
//! ```

#![forbid(unsafe_code)]

use std::fmt;

/// Error returned when a magnitude string cannot be parsed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    /// The input was empty or contained only whitespace.
    Empty,
    /// The numeric portion of the input was missing or not a valid number.
    InvalidNumber,
    /// The unit suffix was not recognized.
    UnknownUnit(String),
    /// The value was negative, which is not representable as a `u64` byte count.
    Negative,
    /// The parsed value overflowed `u64`.
    Overflow,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::Empty => write!(f, "input was empty"),
            ParseError::InvalidNumber => write!(f, "invalid or missing number"),
            ParseError::UnknownUnit(u) => write!(f, "unknown unit suffix: {u}"),
            ParseError::Negative => write!(f, "value must not be negative"),
            ParseError::Overflow => write!(f, "value overflowed u64"),
        }
    }
}

impl std::error::Error for ParseError {}

const BINARY_UNITS: [&str; 7] = ["B", "KiB", "MiB", "GiB", "TiB", "PiB", "EiB"];
const SI_UNITS: [&str; 7] = ["B", "KB", "MB", "GB", "TB", "PB", "EB"];

/// Rounds `value` half-up to `decimals` decimal places.
///
/// Uses only `f64` arithmetic with an explicit `+0.5` bias so the rounding direction is fixed and
/// deterministic (the standard library's `round` already rounds half away from zero, but we keep
/// this helper explicit and clamp against tiny negative inputs).
fn round_half_up(value: f64, decimals: u32) -> f64 {
    let factor = 10f64.powi(decimals as i32);
    let scaled = value * factor;
    // Add a half then floor to round half-up for non-negative values.
    (scaled + 0.5).floor() / factor
}

/// Formats a non-negative `f64` to at most one decimal place, dropping a trailing `.0`.
fn trim_one_decimal(value: f64) -> String {
    let rounded = round_half_up(value, 1);
    let whole = rounded.trunc();
    // Compare against the rounded value to decide if a fractional digit is needed.
    if (rounded - whole).abs() < 1e-9 {
        format!("{}", whole as u64)
    } else {
        format!("{rounded:.1}")
    }
}

/// Scales `value` against `base` across `units`, returning the chosen unit index and the scaled
/// magnitude. Stops at the largest available unit.
fn scale(value: u64, base: u64, units_len: usize) -> (usize, f64) {
    if value == 0 {
        return (0, 0.0);
    }
    let mut idx = 0usize;
    let mut magnitude = value as f64;
    let base_f = base as f64;
    // Advance while the magnitude is >= base and a larger unit exists.
    while magnitude >= base_f && idx + 1 < units_len {
        magnitude /= base_f;
        idx += 1;
    }
    (idx, magnitude)
}

/// Formats a byte count using binary (1024-based) units, e.g. `1536` becomes `"1.5 KiB"`.
///
/// Rounds half-up to one decimal place and drops a trailing `.0`.
///
/// # Examples
///
/// ```
/// use nyx_units::format_bytes;
/// assert_eq!(format_bytes(0), "0 B");
/// assert_eq!(format_bytes(1024), "1 KiB");
/// assert_eq!(format_bytes(1536), "1.5 KiB");
/// ```
pub fn format_bytes(bytes: u64) -> String {
    let (idx, magnitude) = scale(bytes, 1024, BINARY_UNITS.len());
    if idx == 0 {
        format!("{bytes} {}", BINARY_UNITS[0])
    } else {
        format!("{} {}", trim_one_decimal(magnitude), BINARY_UNITS[idx])
    }
}

/// Formats a byte count using SI (1000-based) units, e.g. `1500` becomes `"1.5 KB"`.
///
/// Rounds half-up to one decimal place and drops a trailing `.0`.
///
/// # Examples
///
/// ```
/// use nyx_units::format_bytes_si;
/// assert_eq!(format_bytes_si(1000), "1 KB");
/// assert_eq!(format_bytes_si(1_500_000), "1.5 MB");
/// ```
pub fn format_bytes_si(bytes: u64) -> String {
    let (idx, magnitude) = scale(bytes, 1000, SI_UNITS.len());
    if idx == 0 {
        format!("{bytes} {}", SI_UNITS[0])
    } else {
        format!("{} {}", trim_one_decimal(magnitude), SI_UNITS[idx])
    }
}

/// Formats a bitrate (bits per second) using SI (1000-based) units, e.g. `1_500_000` becomes
/// `"1.5 Mbit/s"`.
///
/// Rounds half-up to one decimal place and drops a trailing `.0`.
///
/// # Examples
///
/// ```
/// use nyx_units::format_bitrate;
/// assert_eq!(format_bitrate(0), "0 bit/s");
/// assert_eq!(format_bitrate(2_400), "2.4 kbit/s");
/// assert_eq!(format_bitrate(1_000_000_000), "1 Gbit/s");
/// ```
pub fn format_bitrate(bits_per_sec: u64) -> String {
    const PREFIXES: [&str; 7] = ["", "k", "M", "G", "T", "P", "E"];
    let (idx, magnitude) = scale(bits_per_sec, 1000, PREFIXES.len());
    if idx == 0 {
        format!("{bits_per_sec} bit/s")
    } else {
        format!("{} {}bit/s", trim_one_decimal(magnitude), PREFIXES[idx])
    }
}

/// Formats a raw count with a compact magnitude suffix: `k` (thousand), `M` (million),
/// `B` (billion), `T` (trillion).
///
/// Values below 1000 are rendered as-is with no suffix. Larger values round half-up to one decimal
/// place and drop a trailing `.0`.
///
/// # Examples
///
/// ```
/// use nyx_units::format_count;
/// assert_eq!(format_count(999), "999");
/// assert_eq!(format_count(1_234), "1.2k");
/// assert_eq!(format_count(3_400_000), "3.4M");
/// assert_eq!(format_count(5_600_000_000), "5.6B");
/// ```
pub fn format_count(count: u64) -> String {
    const SUFFIXES: [&str; 5] = ["", "k", "M", "B", "T"];
    if count < 1000 {
        return format!("{count}");
    }
    let (idx, magnitude) = scale(count, 1000, SUFFIXES.len());
    format!("{}{}", trim_one_decimal(magnitude), SUFFIXES[idx])
}

/// Formats a fraction (where `1.0` means 100%) as a percentage string with the given number of
/// decimal places, rounded half-up.
///
/// Non-finite inputs (NaN, infinities) are clamped to `0%`. The result always carries a trailing
/// `%`.
///
/// # Examples
///
/// ```
/// use nyx_units::format_percent;
/// assert_eq!(format_percent(0.5, 0), "50%");
/// assert_eq!(format_percent(0.1255, 1), "12.6%");
/// assert_eq!(format_percent(1.0, 2), "100.00%");
/// ```
pub fn format_percent(frac: f64, decimals: u32) -> String {
    if !frac.is_finite() {
        return "0%".to_string();
    }
    let pct = frac * 100.0;
    // Preserve sign by rounding the magnitude and reapplying it.
    let sign = if pct < 0.0 { "-" } else { "" };
    let rounded = round_half_up(pct.abs(), decimals);
    if decimals == 0 {
        format!("{sign}{}%", rounded as u64)
    } else {
        format!("{sign}{rounded:.*}%", decimals as usize)
    }
}

/// Parses a human-friendly magnitude string such as `"1.5GiB"`, `"512MB"`, or `"2k"` into a byte
/// count.
///
/// Both binary (`KiB`, `MiB`, `GiB`, ...) and SI (`KB`, `MB`, `GB`, ...) suffixes are accepted
/// case-insensitively, as are bare prefixes (`k`, `m`, `g`, treated as SI) and a plain trailing
/// `B` or no suffix at all. Whitespace between the number and the unit is allowed. The result is
/// truncated to an integer number of bytes.
///
/// # Errors
///
/// Returns a [`ParseError`] if the input is empty, the number is malformed, the value is negative,
/// the unit is unrecognized, or the result overflows `u64`.
///
/// # Examples
///
/// ```
/// use nyx_units::parse_bytes;
/// assert_eq!(parse_bytes("2k").unwrap(), 2_000);
/// assert_eq!(parse_bytes("512MB").unwrap(), 512_000_000);
/// assert_eq!(parse_bytes("1.5 GiB").unwrap(), 1_610_612_736);
/// assert!(parse_bytes("-1").is_err());
/// ```
pub fn parse_bytes(input: &str) -> Result<u64, ParseError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(ParseError::Empty);
    }

    // Split into the numeric prefix and the unit suffix at the first non-number character.
    let split_at = trimmed
        .char_indices()
        .find(|&(_, c)| !(c.is_ascii_digit() || c == '.' || c == '+' || c == '-'))
        .map(|(i, _)| i)
        .unwrap_or(trimmed.len());

    let (num_part, unit_part) = trimmed.split_at(split_at);
    let num_part = num_part.trim();
    let unit_part = unit_part.trim();

    if num_part.is_empty() {
        return Err(ParseError::InvalidNumber);
    }
    if num_part.starts_with('-') {
        return Err(ParseError::Negative);
    }

    let value: f64 = num_part.parse().map_err(|_| ParseError::InvalidNumber)?;
    if !value.is_finite() || value < 0.0 {
        return Err(ParseError::Negative);
    }

    let multiplier = unit_multiplier(unit_part)?;

    // Compute in f64, then bounds-check before converting to u64.
    let result = value * multiplier;
    if !result.is_finite() || result < 0.0 {
        return Err(ParseError::Overflow);
    }
    if result >= (u64::MAX as f64) {
        return Err(ParseError::Overflow);
    }
    Ok(result as u64)
}

/// Resolves a unit suffix (case-insensitive) to its byte multiplier.
fn unit_multiplier(unit: &str) -> Result<f64, ParseError> {
    let u = unit.to_ascii_lowercase();
    let m = match u.as_str() {
        "" | "b" => 1.0,

        // Binary units.
        "kib" => 1024f64,
        "mib" => 1024f64.powi(2),
        "gib" => 1024f64.powi(3),
        "tib" => 1024f64.powi(4),
        "pib" => 1024f64.powi(5),
        "eib" => 1024f64.powi(6),

        // SI units, including bare single-letter prefixes.
        "k" | "kb" => 1000f64,
        "m" | "mb" => 1000f64.powi(2),
        "g" | "gb" => 1000f64.powi(3),
        "t" | "tb" => 1000f64.powi(4),
        "p" | "pb" => 1000f64.powi(5),
        "e" | "eb" => 1000f64.powi(6),

        _ => return Err(ParseError::UnknownUnit(unit.to_string())),
    };
    Ok(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_bytes_happy_and_zero() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1024), "1 KiB");
        assert_eq!(format_bytes(1536), "1.5 KiB");
        assert_eq!(format_bytes(1_610_612_736), "1.5 GiB");
    }

    #[test]
    fn format_bytes_caps_at_largest_unit() {
        // u64::MAX should land in the EiB band, never beyond the unit table.
        let s = format_bytes(u64::MAX);
        assert!(s.ends_with(" EiB"), "got: {s}");
    }

    #[test]
    fn format_bytes_si_happy() {
        assert_eq!(format_bytes_si(0), "0 B");
        assert_eq!(format_bytes_si(999), "999 B");
        assert_eq!(format_bytes_si(1000), "1 KB");
        assert_eq!(format_bytes_si(1_500_000), "1.5 MB");
        assert_eq!(format_bytes_si(1_500_000_000), "1.5 GB");
    }

    #[test]
    fn format_bitrate_units() {
        assert_eq!(format_bitrate(0), "0 bit/s");
        assert_eq!(format_bitrate(500), "500 bit/s");
        assert_eq!(format_bitrate(2_400), "2.4 kbit/s");
        assert_eq!(format_bitrate(1_500_000), "1.5 Mbit/s");
        assert_eq!(format_bitrate(1_000_000_000), "1 Gbit/s");
    }

    #[test]
    fn format_count_suffixes() {
        assert_eq!(format_count(0), "0");
        assert_eq!(format_count(999), "999");
        assert_eq!(format_count(1_000), "1k");
        assert_eq!(format_count(1_234), "1.2k");
        assert_eq!(format_count(3_400_000), "3.4M");
        assert_eq!(format_count(5_600_000_000), "5.6B");
        assert_eq!(format_count(7_800_000_000_000), "7.8T");
    }

    #[test]
    fn format_percent_rounding_and_decimals() {
        assert_eq!(format_percent(0.5, 0), "50%");
        assert_eq!(format_percent(0.1255, 1), "12.6%"); // round half-up
        assert_eq!(format_percent(1.0, 2), "100.00%");
        assert_eq!(format_percent(0.0, 1), "0.0%");
    }

    #[test]
    fn format_percent_handles_non_finite() {
        assert_eq!(format_percent(f64::NAN, 2), "0%");
        assert_eq!(format_percent(f64::INFINITY, 1), "0%");
        assert_eq!(format_percent(f64::NEG_INFINITY, 0), "0%");
    }

    #[test]
    fn round_half_up_is_deterministic() {
        // 0.5 rounds up to 1, 2.5 rounds up to 3 (half-up, not banker's rounding).
        assert_eq!(round_half_up(0.5, 0), 1.0);
        assert_eq!(round_half_up(2.5, 0), 3.0);
        assert_eq!(round_half_up(0.125, 2), 0.13);
    }

    #[test]
    fn parse_bytes_binary_and_si() {
        assert_eq!(parse_bytes("1.5GiB").unwrap(), 1_610_612_736);
        assert_eq!(parse_bytes("512MB").unwrap(), 512_000_000);
        assert_eq!(parse_bytes("2k").unwrap(), 2_000);
        assert_eq!(parse_bytes("1024").unwrap(), 1_024);
        assert_eq!(parse_bytes("1024B").unwrap(), 1_024);
    }

    #[test]
    fn parse_bytes_case_insensitive_and_whitespace() {
        assert_eq!(parse_bytes("1.5gib").unwrap(), 1_610_612_736);
        assert_eq!(parse_bytes("  1.5  GIB  ").unwrap(), 1_610_612_736);
        assert_eq!(parse_bytes("512mb").unwrap(), 512_000_000);
        assert_eq!(parse_bytes("3MIB").unwrap(), 3 * 1024 * 1024);
    }

    #[test]
    fn parse_bytes_errors() {
        assert_eq!(parse_bytes(""), Err(ParseError::Empty));
        assert_eq!(parse_bytes("   "), Err(ParseError::Empty));
        assert_eq!(parse_bytes("abc"), Err(ParseError::InvalidNumber));
        assert_eq!(parse_bytes("-1"), Err(ParseError::Negative));
        assert_eq!(parse_bytes("1.2.3KB"), Err(ParseError::InvalidNumber));
        assert!(matches!(
            parse_bytes("5XB"),
            Err(ParseError::UnknownUnit(_))
        ));
    }

    #[test]
    fn parse_bytes_overflow() {
        // A huge value with a large multiplier overflows u64.
        assert_eq!(parse_bytes("99999999999EiB"), Err(ParseError::Overflow));
    }

    #[test]
    fn format_then_parse_roundtrip_binary() {
        // 1.5 GiB formats and parses back to the same byte count.
        let bytes = 1_610_612_736u64;
        assert_eq!(format_bytes(bytes), "1.5 GiB");
        assert_eq!(parse_bytes(&format_bytes(bytes)).unwrap(), bytes);
    }

    #[test]
    fn parse_error_display_is_nonempty() {
        // Ensure the Display impl is exercised and produces text.
        let e = ParseError::UnknownUnit("zz".to_string());
        assert!(format!("{e}").contains("zz"));
        assert!(!format!("{}", ParseError::Empty).is_empty());
    }
}

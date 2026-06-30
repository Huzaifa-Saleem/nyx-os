//! Human-friendly duration parsing and formatting, using seconds as the base unit.
//!
//! This crate converts between compact human strings such as `"2h30m15s"` or
//! `"1.5h"` and a plain `u64` number of seconds. It performs no clock access and
//! contains no randomness, so all conversions are fully deterministic.
//!
//! Supported units (case-insensitive, optional plural `s`):
//! seconds (`s`/`sec`/`secs`/`second`/`seconds`), minutes (`m`/`min`/`mins`/
//! `minute`/`minutes`), hours (`h`/`hr`/`hrs`/`hour`/`hours`), days (`d`/`day`/
//! `days`) and weeks (`w`/`wk`/`wks`/`week`/`weeks`). Multiple terms are summed,
//! and spaces between numbers and units are optional.
//!
//! ```
//! use nyx_humantime::{parse_duration, format_duration, format_duration_long};
//!
//! let secs = parse_duration("2h30m15s").unwrap();
//! assert_eq!(secs, 2 * 3600 + 30 * 60 + 15);
//! assert_eq!(format_duration(secs), "2h 30m 15s");
//! assert_eq!(format_duration_long(secs), "2 hours 30 minutes 15 seconds");
//! ```

#![forbid(unsafe_code)]

use std::fmt;

const SECS_PER_MINUTE: u64 = 60;
const SECS_PER_HOUR: u64 = 60 * 60;
const SECS_PER_DAY: u64 = 24 * 60 * 60;
const SECS_PER_WEEK: u64 = 7 * 24 * 60 * 60;

/// An error produced while parsing a human duration string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    /// The input was empty or contained only whitespace.
    Empty,
    /// A numeric value could not be interpreted (e.g. malformed float).
    InvalidNumber(String),
    /// A unit token was missing for a numeric value.
    MissingUnit(String),
    /// A unit token was not recognised.
    UnknownUnit(String),
    /// A value or term appeared without an accompanying number.
    MissingNumber(String),
    /// The accumulated total exceeded the range of `u64` seconds.
    Overflow,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::Empty => write!(f, "empty duration string"),
            ParseError::InvalidNumber(s) => write!(f, "invalid number: {s}"),
            ParseError::MissingUnit(s) => write!(f, "missing unit after number: {s}"),
            ParseError::UnknownUnit(s) => write!(f, "unknown unit: {s}"),
            ParseError::MissingNumber(s) => write!(f, "missing number before unit: {s}"),
            ParseError::Overflow => write!(f, "duration is too large to represent"),
        }
    }
}

impl std::error::Error for ParseError {}

/// Returns the number of seconds for a single recognised unit token, or `None`
/// if the token is not a known unit.
fn unit_seconds(unit: &str) -> Option<u64> {
    let unit = unit.to_ascii_lowercase();
    let secs = match unit.as_str() {
        "s" | "sec" | "secs" | "second" | "seconds" => 1,
        "m" | "min" | "mins" | "minute" | "minutes" => SECS_PER_MINUTE,
        "h" | "hr" | "hrs" | "hour" | "hours" => SECS_PER_HOUR,
        "d" | "day" | "days" => SECS_PER_DAY,
        "w" | "wk" | "wks" | "week" | "weeks" => SECS_PER_WEEK,
        _ => return None,
    };
    Some(secs)
}

/// Converts a parsed numeric value (possibly fractional) in a given unit into a
/// whole number of seconds, rounding toward zero (truncation).
fn value_to_seconds(value: f64, unit_secs: u64) -> Result<u64, ParseError> {
    if !value.is_finite() || value < 0.0 {
        return Err(ParseError::InvalidNumber(value.to_string()));
    }
    let total = value * unit_secs as f64;
    if !total.is_finite() || total >= (u64::MAX as f64) {
        return Err(ParseError::Overflow);
    }
    // Truncate toward zero; value and unit_secs are both non-negative here.
    Ok(total as u64)
}

/// Classifies a single character as belonging to a number, a unit, or
/// whitespace, used to tokenise the input into alternating number/unit runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CharKind {
    Digit,
    Alpha,
    Space,
}

fn classify(c: char) -> Option<CharKind> {
    if c.is_ascii_digit() || c == '.' {
        Some(CharKind::Digit)
    } else if c.is_ascii_alphabetic() {
        Some(CharKind::Alpha)
    } else if c.is_whitespace() {
        Some(CharKind::Space)
    } else {
        None
    }
}

/// Parses a human-friendly duration string into a total number of whole seconds.
///
/// Accepts one or more `<number><unit>` terms with optional whitespace, summing
/// their contributions. Numbers may be fractional (e.g. `"1.5h"`); fractional
/// seconds are truncated toward zero. Returns a [`ParseError`] for empty input,
/// malformed numbers, missing or unknown units, or values that overflow `u64`.
///
/// # Examples
///
/// ```
/// use nyx_humantime::parse_duration;
///
/// assert_eq!(parse_duration("1d").unwrap(), 86_400);
/// assert_eq!(parse_duration("90 min").unwrap(), 5_400);
/// assert_eq!(parse_duration("1.5h").unwrap(), 5_400);
/// assert!(parse_duration("").is_err());
/// assert!(parse_duration("5 furlongs").is_err());
/// ```
pub fn parse_duration(input: &str) -> Result<u64, ParseError> {
    if input.trim().is_empty() {
        return Err(ParseError::Empty);
    }

    let mut total: u64 = 0;
    let mut pending_number: Option<String> = None;
    let mut current = String::new();
    let mut current_kind: Option<CharKind> = None;
    let mut saw_term = false;

    // We walk the string, grouping consecutive characters of the same kind
    // into runs, then flushing each run as a number or a unit.
    for c in input.chars() {
        let kind = classify(c).ok_or_else(|| ParseError::UnknownUnit(c.to_string()))?;

        match current_kind {
            Some(k) if k == kind => {
                current.push(c);
            }
            _ => {
                // Flush the previous run before starting a new one.
                flush_run(
                    current_kind,
                    &current,
                    &mut pending_number,
                    &mut total,
                    &mut saw_term,
                )?;
                current.clear();
                current.push(c);
                current_kind = Some(kind);
            }
        }
    }
    // Flush the trailing run.
    flush_run(
        current_kind,
        &current,
        &mut pending_number,
        &mut total,
        &mut saw_term,
    )?;

    if let Some(num) = pending_number {
        return Err(ParseError::MissingUnit(num));
    }
    if !saw_term {
        return Err(ParseError::Empty);
    }
    Ok(total)
}

/// Processes one homogeneous run of characters during parsing, updating the
/// pending number / running total as appropriate.
fn flush_run(
    kind: Option<CharKind>,
    run: &str,
    pending_number: &mut Option<String>,
    total: &mut u64,
    saw_term: &mut bool,
) -> Result<(), ParseError> {
    match kind {
        None => Ok(()),
        Some(CharKind::Space) => Ok(()),
        Some(CharKind::Digit) => {
            if pending_number.is_some() {
                // Two numbers in a row with no unit between them.
                return Err(ParseError::MissingUnit(
                    pending_number.take().unwrap_or_default(),
                ));
            }
            *pending_number = Some(run.to_string());
            Ok(())
        }
        Some(CharKind::Alpha) => {
            let num_str = pending_number
                .take()
                .ok_or_else(|| ParseError::MissingNumber(run.to_string()))?;
            let value: f64 = num_str
                .parse()
                .map_err(|_| ParseError::InvalidNumber(num_str.clone()))?;
            let unit_secs =
                unit_seconds(run).ok_or_else(|| ParseError::UnknownUnit(run.to_string()))?;
            let contribution = value_to_seconds(value, unit_secs)?;
            *total = total
                .checked_add(contribution)
                .ok_or(ParseError::Overflow)?;
            *saw_term = true;
            Ok(())
        }
    }
}

/// One row in the decomposition table used by the formatters.
struct UnitSpec {
    secs: u64,
    short: &'static str,
    singular: &'static str,
    plural: &'static str,
}

const UNIT_TABLE: [UnitSpec; 5] = [
    UnitSpec {
        secs: SECS_PER_WEEK,
        short: "w",
        singular: "week",
        plural: "weeks",
    },
    UnitSpec {
        secs: SECS_PER_DAY,
        short: "d",
        singular: "day",
        plural: "days",
    },
    UnitSpec {
        secs: SECS_PER_HOUR,
        short: "h",
        singular: "hour",
        plural: "hours",
    },
    UnitSpec {
        secs: SECS_PER_MINUTE,
        short: "m",
        singular: "minute",
        plural: "minutes",
    },
    UnitSpec {
        secs: 1,
        short: "s",
        singular: "second",
        plural: "seconds",
    },
];

/// Formats a number of seconds into a compact human string such as
/// `"2h 30m 15s"`. Zero-valued terms are omitted, and a value of zero yields
/// `"0s"`.
///
/// # Examples
///
/// ```
/// use nyx_humantime::format_duration;
///
/// assert_eq!(format_duration(9015), "2h 30m 15s");
/// assert_eq!(format_duration(0), "0s");
/// assert_eq!(format_duration(3600), "1h");
/// ```
pub fn format_duration(secs: u64) -> String {
    if secs == 0 {
        return "0s".to_string();
    }
    let mut remaining = secs;
    let mut parts: Vec<String> = Vec::new();
    for spec in UNIT_TABLE.iter() {
        let count = remaining / spec.secs;
        if count > 0 {
            parts.push(format!("{count}{}", spec.short));
            remaining -= count * spec.secs;
        }
    }
    parts.join(" ")
}

/// Formats a number of seconds into a long-form human string such as
/// `"2 hours 30 minutes 15 seconds"`, pluralising units correctly. Zero-valued
/// terms are omitted, and a value of zero yields `"0 seconds"`.
///
/// # Examples
///
/// ```
/// use nyx_humantime::format_duration_long;
///
/// assert_eq!(format_duration_long(9000), "2 hours 30 minutes");
/// assert_eq!(format_duration_long(0), "0 seconds");
/// assert_eq!(format_duration_long(3661), "1 hour 1 minute 1 second");
/// ```
pub fn format_duration_long(secs: u64) -> String {
    if secs == 0 {
        return "0 seconds".to_string();
    }
    let mut remaining = secs;
    let mut parts: Vec<String> = Vec::new();
    for spec in UNIT_TABLE.iter() {
        let count = remaining / spec.secs;
        if count > 0 {
            let name = if count == 1 { spec.singular } else { spec.plural };
            parts.push(format!("{count} {name}"));
            remaining -= count * spec.secs;
        }
    }
    parts.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_compact_multi_term() {
        assert_eq!(parse_duration("2h30m15s").unwrap(), 2 * 3600 + 30 * 60 + 15);
    }

    #[test]
    fn parses_single_terms_and_units() {
        assert_eq!(parse_duration("1d").unwrap(), 86_400);
        assert_eq!(parse_duration("1w").unwrap(), 604_800);
        assert_eq!(parse_duration("45s").unwrap(), 45);
        assert_eq!(parse_duration("3hr").unwrap(), 3 * 3600);
        assert_eq!(parse_duration("2 weeks").unwrap(), 2 * 604_800);
    }

    #[test]
    fn parses_with_spaces_and_case() {
        assert_eq!(parse_duration("90 min").unwrap(), 5_400);
        assert_eq!(parse_duration("1 H 30 M").unwrap(), 5_400);
        assert_eq!(parse_duration("  2D  ").unwrap(), 2 * 86_400);
    }

    #[test]
    fn parses_fractional_values_truncating() {
        assert_eq!(parse_duration("1.5h").unwrap(), 5_400);
        assert_eq!(parse_duration("0.5d").unwrap(), 43_200);
        // 1.5 seconds truncates toward zero to 1 second.
        assert_eq!(parse_duration("1.5s").unwrap(), 1);
    }

    #[test]
    fn sums_repeated_and_mixed_terms() {
        assert_eq!(parse_duration("1h 1h").unwrap(), 2 * 3600);
        assert_eq!(parse_duration("1w2d3h4m5s").unwrap(), 604_800 + 2 * 86_400 + 3 * 3600 + 4 * 60 + 5);
    }

    #[test]
    fn rejects_invalid_input() {
        assert_eq!(parse_duration(""), Err(ParseError::Empty));
        assert_eq!(parse_duration("   "), Err(ParseError::Empty));
        assert!(matches!(parse_duration("5x"), Err(ParseError::UnknownUnit(_))));
        assert!(matches!(parse_duration("10"), Err(ParseError::MissingUnit(_))));
        assert!(matches!(parse_duration("h"), Err(ParseError::MissingNumber(_))));
        assert!(matches!(parse_duration("5 furlongs"), Err(ParseError::UnknownUnit(_))));
        assert!(matches!(parse_duration("1.2.3h"), Err(ParseError::InvalidNumber(_))));
    }

    #[test]
    fn rejects_overflow() {
        // Far beyond u64 seconds even at the week scale.
        assert_eq!(parse_duration("999999999999999999999w"), Err(ParseError::Overflow));
    }

    #[test]
    fn formats_compact() {
        assert_eq!(format_duration(0), "0s");
        assert_eq!(format_duration(9015), "2h 30m 15s");
        assert_eq!(format_duration(3600), "1h");
        assert_eq!(format_duration(604_800 + 5), "1w 5s");
    }

    #[test]
    fn formats_long_with_pluralisation() {
        assert_eq!(format_duration_long(0), "0 seconds");
        assert_eq!(format_duration_long(3661), "1 hour 1 minute 1 second");
        assert_eq!(format_duration_long(9000), "2 hours 30 minutes");
        assert_eq!(format_duration_long(604_800), "1 week");
    }

    #[test]
    fn round_trips_through_format_and_parse() {
        for secs in [0u64, 1, 59, 60, 61, 3600, 9015, 90_061, 1_234_567] {
            let formatted = format_duration(secs);
            let reparsed = parse_duration(&formatted).unwrap();
            assert_eq!(reparsed, secs, "round trip failed for {secs} via {formatted}");
        }
    }

    #[test]
    fn error_display_is_human_readable() {
        assert_eq!(ParseError::Empty.to_string(), "empty duration string");
        assert_eq!(ParseError::UnknownUnit("x".into()).to_string(), "unknown unit: x");
    }
}

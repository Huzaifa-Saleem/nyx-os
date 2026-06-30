//! `nyx-cron` is a tiny, dependency-free parser for the classic 5-field cron
//! expression syntax (`minute hour day-of-month month day-of-week`).
//!
//! It performs **no calendar math** and reads **no clock**: parsing an
//! expression yields a [`Cron`] whose [`Cron::matches`] method answers
//! "would this expression fire for these literal field values?" given the
//! field integers the caller supplies. This keeps the crate fully
//! deterministic and suitable for an OS scheduler that derives the calendar
//! fields elsewhere.
//!
//! Supported per-field syntax:
//! - `*` — every value in the field's range.
//! - `a` — a single value.
//! - `a-b` — an inclusive range.
//! - `a,b,c` — a list of any of the above.
//! - `*/n` — every `n`-th value across the whole range.
//! - `a-b/n` — every `n`-th value within a range.
//! - month names `jan`..`dec` and weekday names `sun`..`sat`
//!   (case-insensitive). For day-of-week both `0` and `7` mean Sunday.
//!
//! # Example
//!
//! ```
//! use nyx_cron::Cron;
//!
//! // Every 5 minutes, 09:00-17:59, Monday through Friday.
//! let cron = Cron::parse("*/5 9-17 * * 1-5").unwrap();
//!
//! // 09:05 on a Monday (dow = 1) matches.
//! assert!(cron.matches(5, 9, 15, 6, 1));
//! // 09:07 does not (minute not a multiple of 5).
//! assert!(!cron.matches(7, 9, 15, 6, 1));
//! // Sunday (dow = 0) is excluded.
//! assert!(!cron.matches(5, 9, 15, 6, 0));
//! ```

#![forbid(unsafe_code)]

use std::fmt;

/// Errors produced while parsing a cron expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CronError {
    /// The expression did not contain exactly five whitespace-separated fields.
    WrongFieldCount {
        /// Number of fields actually found.
        found: usize,
    },
    /// A field was empty (e.g. a trailing comma or a blank list element).
    EmptyField {
        /// Zero-based index of the offending field (0 = minute … 4 = dow).
        field: usize,
    },
    /// A token could not be parsed as a number or recognised name.
    InvalidToken {
        /// Zero-based index of the field containing the token.
        field: usize,
        /// The offending token text.
        token: String,
    },
    /// A step value (`*/n` or `a-b/n`) was missing, zero, or unparseable.
    InvalidStep {
        /// Zero-based index of the field containing the step.
        field: usize,
        /// The offending step text.
        token: String,
    },
    /// A numeric value or range bound fell outside the field's allowed range.
    OutOfRange {
        /// Zero-based index of the field.
        field: usize,
        /// The offending value.
        value: u32,
    },
    /// A range `a-b` had `a` greater than `b`.
    ReversedRange {
        /// Zero-based index of the field.
        field: usize,
        /// Lower bound supplied.
        start: u32,
        /// Upper bound supplied.
        end: u32,
    },
}

impl fmt::Display for CronError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CronError::WrongFieldCount { found } => {
                write!(f, "expected 5 fields, found {found}")
            }
            CronError::EmptyField { field } => {
                write!(f, "field {field} is empty")
            }
            CronError::InvalidToken { field, token } => {
                write!(f, "invalid token {token:?} in field {field}")
            }
            CronError::InvalidStep { field, token } => {
                write!(f, "invalid step {token:?} in field {field}")
            }
            CronError::OutOfRange { field, value } => {
                write!(f, "value {value} out of range in field {field}")
            }
            CronError::ReversedRange { field, start, end } => {
                write!(f, "reversed range {start}-{end} in field {field}")
            }
        }
    }
}

impl std::error::Error for CronError {}

/// Identifies one of the five cron fields, carrying its inclusive bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FieldKind {
    Minute,
    Hour,
    DayOfMonth,
    Month,
    DayOfWeek,
}

impl FieldKind {
    /// Zero-based positional index of the field within an expression.
    fn index(self) -> usize {
        match self {
            FieldKind::Minute => 0,
            FieldKind::Hour => 1,
            FieldKind::DayOfMonth => 2,
            FieldKind::Month => 3,
            FieldKind::DayOfWeek => 4,
        }
    }

    /// Inclusive `(min, max)` bounds accepted for the field.
    fn bounds(self) -> (u32, u32) {
        match self {
            FieldKind::Minute => (0, 59),
            FieldKind::Hour => (0, 23),
            FieldKind::DayOfMonth => (1, 31),
            FieldKind::Month => (1, 12),
            // Day-of-week accepts 0..=7; 7 is normalised to 0 (Sunday).
            FieldKind::DayOfWeek => (0, 7),
        }
    }
}

/// A single parsed cron field: the set of integer values it accepts.
#[derive(Debug, Clone, PartialEq, Eq)]
struct CronField {
    kind: FieldKind,
    /// Sorted, de-duplicated set of accepted values (already normalised).
    values: Vec<u32>,
}

impl CronField {
    /// Returns whether the supplied raw value is accepted by this field.
    fn matches(&self, value: u32) -> bool {
        let normalised = if self.kind == FieldKind::DayOfWeek && value == 7 {
            0
        } else {
            value
        };
        self.values.binary_search(&normalised).is_ok()
    }
}

/// A parsed 5-field cron expression.
///
/// Construct one with [`Cron::parse`], then query it with [`Cron::matches`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cron {
    minute: CronField,
    hour: CronField,
    day_of_month: CronField,
    month: CronField,
    day_of_week: CronField,
}

impl Cron {
    /// Parses a 5-field cron expression.
    ///
    /// Fields are separated by runs of ASCII whitespace. Returns a
    /// [`CronError`] describing the first problem encountered; it never
    /// panics on malformed input.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_cron::Cron;
    /// let cron = Cron::parse("0 0 1 jan *").unwrap();
    /// assert!(cron.matches(0, 0, 1, 1, 3));
    /// ```
    pub fn parse(expr: &str) -> Result<Cron, CronError> {
        let fields: Vec<&str> = expr.split_whitespace().collect();
        if fields.len() != 5 {
            return Err(CronError::WrongFieldCount {
                found: fields.len(),
            });
        }

        let minute = parse_field(fields[0], FieldKind::Minute)?;
        let hour = parse_field(fields[1], FieldKind::Hour)?;
        let day_of_month = parse_field(fields[2], FieldKind::DayOfMonth)?;
        let month = parse_field(fields[3], FieldKind::Month)?;
        let day_of_week = parse_field(fields[4], FieldKind::DayOfWeek)?;

        Ok(Cron {
            minute,
            hour,
            day_of_month,
            month,
            day_of_week,
        })
    }

    /// Returns whether this expression fires for the supplied literal field
    /// values.
    ///
    /// All five arguments are plain integers the caller derives elsewhere
    /// (the crate performs no calendar math). A day-of-week of `7` is treated
    /// as Sunday, matching the `0`/`7` equivalence used during parsing.
    ///
    /// Values outside a field's natural range simply fail to match that
    /// field; the call still returns `false` rather than panicking.
    pub fn matches(&self, minute: u32, hour: u32, dom: u32, month: u32, dow: u32) -> bool {
        self.minute.matches(minute)
            && self.hour.matches(hour)
            && self.day_of_month.matches(dom)
            && self.month.matches(month)
            && self.day_of_week.matches(dow)
    }
}

/// Parses one whole field (which may be a comma-separated list of parts).
fn parse_field(field: &str, kind: FieldKind) -> Result<CronField, CronError> {
    let idx = kind.index();
    if field.is_empty() {
        return Err(CronError::EmptyField { field: idx });
    }

    let mut values: Vec<u32> = Vec::new();
    for part in field.split(',') {
        if part.is_empty() {
            return Err(CronError::EmptyField { field: idx });
        }
        parse_part(part, kind, &mut values)?;
    }

    values.sort_unstable();
    values.dedup();
    Ok(CronField { kind, values })
}

/// Parses a single comma-delimited part and appends its values to `out`.
fn parse_part(part: &str, kind: FieldKind, out: &mut Vec<u32>) -> Result<(), CronError> {
    let idx = kind.index();
    let (min, max) = kind.bounds();

    // Split off an optional step suffix `/n`.
    let (range_spec, step) = match part.split_once('/') {
        Some((range_spec, step_str)) => {
            let step = step_str.parse::<u32>().ok().filter(|&s| s != 0).ok_or_else(|| {
                CronError::InvalidStep {
                    field: idx,
                    token: part.to_string(),
                }
            })?;
            (range_spec, Some(step))
        }
        None => (part, None),
    };

    // Determine the inclusive [start, end] this part spans.
    let (start, end) = if range_spec == "*" {
        (min, max)
    } else if let Some((a, b)) = range_spec.split_once('-') {
        let a = parse_value(a, kind)?;
        let b = parse_value(b, kind)?;
        if a > b {
            return Err(CronError::ReversedRange {
                field: idx,
                start: a,
                end: b,
            });
        }
        (a, b)
    } else {
        let v = parse_value(range_spec, kind)?;
        // A bare single value with a step (e.g. `5/15`) means "from 5 to max".
        if step.is_some() {
            (v, max)
        } else {
            (v, v)
        }
    };

    let step = step.unwrap_or(1);
    let mut v = start;
    while v <= end {
        push_value(v, kind, out);
        v += step;
    }
    Ok(())
}

/// Pushes one already-in-range value into `out`, normalising day-of-week 7.
fn push_value(value: u32, kind: FieldKind, out: &mut Vec<u32>) {
    let normalised = if kind == FieldKind::DayOfWeek && value == 7 {
        0
    } else {
        value
    };
    out.push(normalised);
}

/// Parses a single numeric-or-named token and validates it against the field.
fn parse_value(token: &str, kind: FieldKind) -> Result<u32, CronError> {
    let idx = kind.index();
    let (min, max) = kind.bounds();

    let value = match token.parse::<u32>() {
        Ok(n) => n,
        Err(_) => named_value(token, kind).ok_or_else(|| CronError::InvalidToken {
            field: idx,
            token: token.to_string(),
        })?,
    };

    if value < min || value > max {
        return Err(CronError::OutOfRange { field: idx, value });
    }
    Ok(value)
}

/// Resolves a month or weekday name to its numeric value (case-insensitive).
fn named_value(token: &str, kind: FieldKind) -> Option<u32> {
    let lower = token.to_ascii_lowercase();
    match kind {
        FieldKind::Month => match lower.as_str() {
            "jan" => Some(1),
            "feb" => Some(2),
            "mar" => Some(3),
            "apr" => Some(4),
            "may" => Some(5),
            "jun" => Some(6),
            "jul" => Some(7),
            "aug" => Some(8),
            "sep" => Some(9),
            "oct" => Some(10),
            "nov" => Some(11),
            "dec" => Some(12),
            _ => None,
        },
        FieldKind::DayOfWeek => match lower.as_str() {
            "sun" => Some(0),
            "mon" => Some(1),
            "tue" => Some(2),
            "wed" => Some(3),
            "thu" => Some(4),
            "fri" => Some(5),
            "sat" => Some(6),
            _ => None,
        },
        // Names are not accepted in numeric-only fields.
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wildcards_and_matches_everything() {
        let cron = Cron::parse("* * * * *").unwrap();
        assert!(cron.matches(0, 0, 1, 1, 0));
        assert!(cron.matches(59, 23, 31, 12, 6));
        // dow 7 normalises to Sunday and still matches under `*`.
        assert!(cron.matches(30, 12, 15, 6, 7));
    }

    #[test]
    fn step_and_range_business_hours() {
        let cron = Cron::parse("*/5 9-17 * * 1-5").unwrap();
        assert!(cron.matches(0, 9, 1, 1, 1));
        assert!(cron.matches(5, 17, 1, 1, 5));
        assert!(cron.matches(55, 13, 1, 1, 3));
        // minute not divisible by 5
        assert!(!cron.matches(7, 9, 1, 1, 1));
        // hour outside 9-17
        assert!(!cron.matches(0, 8, 1, 1, 1));
        // weekend
        assert!(!cron.matches(0, 9, 1, 1, 0));
        assert!(!cron.matches(0, 9, 1, 1, 6));
    }

    #[test]
    fn list_of_values() {
        let cron = Cron::parse("0,15,30,45 * * * *").unwrap();
        for m in [0, 15, 30, 45] {
            assert!(cron.matches(m, 0, 1, 1, 0));
        }
        for m in [1, 14, 31, 59] {
            assert!(!cron.matches(m, 0, 1, 1, 0));
        }
    }

    #[test]
    fn ranged_step_within_bounds() {
        // every 10th minute from 10 through 50: 10,20,30,40,50
        let cron = Cron::parse("10-50/10 * * * *").unwrap();
        for m in [10, 20, 30, 40, 50] {
            assert!(cron.matches(m, 0, 1, 1, 0));
        }
        for m in [0, 5, 15, 55] {
            assert!(!cron.matches(m, 0, 1, 1, 0));
        }
    }

    #[test]
    fn named_months_and_weekdays_case_insensitive() {
        let cron = Cron::parse("0 0 1 JAN-mar Mon,WED,fri").unwrap();
        assert!(cron.matches(0, 0, 1, 1, 1)); // jan, monday
        assert!(cron.matches(0, 0, 1, 3, 5)); // mar, friday
        assert!(!cron.matches(0, 0, 1, 4, 1)); // april excluded
        assert!(!cron.matches(0, 0, 1, 1, 2)); // tuesday excluded
    }

    #[test]
    fn sunday_zero_and_seven_are_equivalent() {
        let zero = Cron::parse("0 0 * * 0").unwrap();
        let seven = Cron::parse("0 0 * * 7").unwrap();
        assert!(zero.matches(0, 0, 1, 1, 0));
        assert!(zero.matches(0, 0, 1, 1, 7));
        assert!(seven.matches(0, 0, 1, 1, 0));
        assert!(seven.matches(0, 0, 1, 1, 7));
        assert!(!zero.matches(0, 0, 1, 1, 1));
        // The two expressions parse to identical structures.
        assert_eq!(zero, seven);
    }

    #[test]
    fn rejects_wrong_field_count() {
        assert_eq!(
            Cron::parse("* * * *"),
            Err(CronError::WrongFieldCount { found: 4 })
        );
        assert_eq!(
            Cron::parse("* * * * * *"),
            Err(CronError::WrongFieldCount { found: 6 })
        );
        assert_eq!(
            Cron::parse(""),
            Err(CronError::WrongFieldCount { found: 0 })
        );
    }

    #[test]
    fn rejects_out_of_range_values() {
        assert_eq!(
            Cron::parse("60 * * * *"),
            Err(CronError::OutOfRange { field: 0, value: 60 })
        );
        assert_eq!(
            Cron::parse("* 24 * * *"),
            Err(CronError::OutOfRange { field: 1, value: 24 })
        );
        assert_eq!(
            Cron::parse("* * 0 * *"),
            Err(CronError::OutOfRange { field: 2, value: 0 })
        );
        assert_eq!(
            Cron::parse("* * * 13 *"),
            Err(CronError::OutOfRange { field: 3, value: 13 })
        );
        assert_eq!(
            Cron::parse("* * * * 8"),
            Err(CronError::OutOfRange { field: 4, value: 8 })
        );
    }

    #[test]
    fn rejects_malformed_tokens_steps_and_ranges() {
        assert!(matches!(
            Cron::parse("abc * * * *"),
            Err(CronError::InvalidToken { field: 0, .. })
        ));
        assert!(matches!(
            Cron::parse("*/0 * * * *"),
            Err(CronError::InvalidStep { field: 0, .. })
        ));
        assert!(matches!(
            Cron::parse("*/x * * * *"),
            Err(CronError::InvalidStep { field: 0, .. })
        ));
        assert_eq!(
            Cron::parse("10-5 * * * *"),
            Err(CronError::ReversedRange {
                field: 0,
                start: 10,
                end: 5
            })
        );
        // Empty list element (trailing comma).
        assert_eq!(
            Cron::parse("1,,3 * * * *"),
            Err(CronError::EmptyField { field: 0 })
        );
        // Month names are not valid in the minute field.
        assert!(matches!(
            Cron::parse("jan * * * *"),
            Err(CronError::InvalidToken { field: 0, .. })
        ));
    }

    #[test]
    fn single_value_with_step_extends_to_max() {
        // `5/15` in minute means 5,20,35,50.
        let cron = Cron::parse("5/15 * * * *").unwrap();
        for m in [5, 20, 35, 50] {
            assert!(cron.matches(m, 0, 1, 1, 0));
        }
        assert!(!cron.matches(0, 0, 1, 1, 0));
        assert!(!cron.matches(10, 0, 1, 1, 0));
    }

    #[test]
    fn out_of_range_query_returns_false_without_panic() {
        let cron = Cron::parse("* * * * *").unwrap();
        // Caller-supplied junk far outside any field range: no panic, no match.
        assert!(!cron.matches(99, 99, 99, 99, 99));
    }

    #[test]
    fn error_display_is_human_readable() {
        let err = Cron::parse("60 * * * *").unwrap_err();
        let msg = format!("{err}");
        assert!(msg.contains("60"));
        assert!(msg.contains("field 0"));
    }
}

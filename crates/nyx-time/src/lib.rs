//! # nyx-time
//!
//! Deterministic time, duration, and civil-calendar utilities for Nyx OS.
//!
//! There is **no real clock** anywhere in this crate: every operation that
//! conceptually depends on "now" takes the current time as an explicit input
//! (`epoch_secs`, `now`, ...). This keeps all callers reproducible and easy to
//! test, which is a hard requirement across the whole OS.
//!
//! Features:
//! * [`Duration`] — a small, saturating duration type with `format_hms`
//!   (`"1h 02m 03s"`) and `format_compact` (`"1:02:03"`).
//! * [`format_clock`] / [`format_clock24`] — wall-clock strings from an epoch
//!   timestamp and a timezone offset.
//! * [`format_uptime`] — human uptime (`"3 days, 4:05"`).
//! * [`Date`] — Gregorian civil date conversion using the well-known
//!   days-from-civil / civil-from-days algorithm.
//! * [`weekday`] and name helpers for [`Weekday`] / [`Month`].
//! * [`Monotonic`] — a stopwatch driven by an explicit `tick(now)`.
//!
//! ```
//! use nyx_time::{Duration, Date, Weekday, format_clock, format_uptime};
//!
//! // Durations format cleanly.
//! let d = Duration::from_secs(3_723);
//! assert_eq!(d.format_hms(), "1h 02m 03s");
//! assert_eq!(d.format_compact(), "1:02:03");
//!
//! // 2021-01-01 was a Friday; 34_530 s past midnight is 09:35 (no tz offset).
//! let epoch = 1_609_459_200 + 34_530;
//! assert_eq!(Date::from_epoch_secs(epoch), Date::new(2021, 1, 1).unwrap());
//! assert_eq!(nyx_time::weekday(epoch), Weekday::Friday);
//! assert_eq!(format_clock(epoch, 0), "9:35");
//!
//! // Uptime is friendly.
//! assert_eq!(format_uptime(3 * 86_400 + 4 * 3_600 + 5 * 60), "3 days, 4:05");
//! ```

#![forbid(unsafe_code)]

mod calendar;
mod duration;
mod monotonic;

pub use calendar::{format_clock, format_clock24, weekday, Date, Month, Weekday};
pub use duration::{format_uptime, Duration};
pub use monotonic::Monotonic;

/// Number of seconds in a minute.
pub const SECS_PER_MIN: u64 = 60;
/// Number of seconds in an hour.
pub const SECS_PER_HOUR: u64 = 60 * SECS_PER_MIN;
/// Number of seconds in a day.
pub const SECS_PER_DAY: u64 = 24 * SECS_PER_HOUR;

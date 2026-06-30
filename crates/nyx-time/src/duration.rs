//! A small, saturating [`Duration`] type and uptime formatting.

use crate::{SECS_PER_DAY, SECS_PER_HOUR, SECS_PER_MIN};

/// A non-negative span of time stored as whole milliseconds.
///
/// Arithmetic saturates instead of panicking, so it is safe to feed runtime
/// data into it without risking an overflow abort.
///
/// ```
/// use nyx_time::Duration;
///
/// let a = Duration::from_secs(90);
/// let b = Duration::from_millis(500);
/// assert_eq!(a.checked_add(b).unwrap().as_millis(), 90_500);
/// assert_eq!(a.format_compact(), "0:01:30");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Duration {
    millis: u64,
}

impl Duration {
    /// The zero duration.
    pub const ZERO: Duration = Duration { millis: 0 };

    /// Creates a duration from whole milliseconds.
    pub const fn from_millis(millis: u64) -> Self {
        Duration { millis }
    }

    /// Creates a duration from whole seconds (saturating on overflow).
    pub const fn from_secs(secs: u64) -> Self {
        Duration {
            millis: secs.saturating_mul(1_000),
        }
    }

    /// Creates a duration from whole minutes (saturating on overflow).
    pub const fn from_mins(mins: u64) -> Self {
        Duration {
            millis: mins.saturating_mul(60_000),
        }
    }

    /// Creates a duration from whole hours (saturating on overflow).
    pub const fn from_hours(hours: u64) -> Self {
        Duration {
            millis: hours.saturating_mul(3_600_000),
        }
    }

    /// Total whole milliseconds.
    pub const fn as_millis(self) -> u64 {
        self.millis
    }

    /// Total whole seconds, truncating any sub-second remainder.
    pub const fn as_secs(self) -> u64 {
        self.millis / 1_000
    }

    /// The fractional millisecond part within the current second (`0..1000`).
    pub const fn subsec_millis(self) -> u32 {
        (self.millis % 1_000) as u32
    }

    /// Returns `true` if this is the zero duration.
    pub const fn is_zero(self) -> bool {
        self.millis == 0
    }

    /// Adds two durations, returning `None` on overflow.
    pub const fn checked_add(self, other: Duration) -> Option<Duration> {
        match self.millis.checked_add(other.millis) {
            Some(millis) => Some(Duration { millis }),
            None => None,
        }
    }

    /// Subtracts `other` from `self`, returning `None` if `other` is larger.
    pub const fn checked_sub(self, other: Duration) -> Option<Duration> {
        match self.millis.checked_sub(other.millis) {
            Some(millis) => Some(Duration { millis }),
            None => None,
        }
    }

    /// Adds two durations, saturating at the maximum representable value.
    pub const fn saturating_add(self, other: Duration) -> Duration {
        Duration {
            millis: self.millis.saturating_add(other.millis),
        }
    }

    /// Subtracts `other`, saturating at [`Duration::ZERO`].
    pub const fn saturating_sub(self, other: Duration) -> Duration {
        Duration {
            millis: self.millis.saturating_sub(other.millis),
        }
    }

    /// Formats as `"1h 02m 03s"`. Hours grow without bound; minutes and
    /// seconds are always two digits. Sub-second remainders are dropped.
    ///
    /// ```
    /// use nyx_time::Duration;
    /// assert_eq!(Duration::from_secs(3_723).format_hms(), "1h 02m 03s");
    /// assert_eq!(Duration::from_secs(45).format_hms(), "0h 00m 45s");
    /// ```
    pub fn format_hms(self) -> String {
        let (h, m, s) = self.hms_parts();
        format!("{}h {:02}m {:02}s", h, m, s)
    }

    /// Formats as `"1:02:03"` (`H:MM:SS`). Sub-second remainders are dropped.
    ///
    /// ```
    /// use nyx_time::Duration;
    /// assert_eq!(Duration::from_secs(3_723).format_compact(), "1:02:03");
    /// ```
    pub fn format_compact(self) -> String {
        let (h, m, s) = self.hms_parts();
        format!("{}:{:02}:{:02}", h, m, s)
    }

    /// Splits the whole-second part of this duration into `(hours, mins, secs)`.
    fn hms_parts(self) -> (u64, u64, u64) {
        let total = self.as_secs();
        let h = total / SECS_PER_HOUR;
        let m = (total % SECS_PER_HOUR) / SECS_PER_MIN;
        let s = total % SECS_PER_MIN;
        (h, m, s)
    }
}

/// Formats an uptime given in whole seconds as `"3 days, 4:05"`.
///
/// The day count is omitted when it is zero, and the word is pluralised
/// correctly. The time portion is always `H:MM`.
///
/// ```
/// use nyx_time::format_uptime;
/// assert_eq!(format_uptime(0), "0:00");
/// assert_eq!(format_uptime(65), "0:01");
/// assert_eq!(format_uptime(4 * 3_600 + 5 * 60), "4:05");
/// assert_eq!(format_uptime(86_400 + 65), "1 day, 0:01");
/// assert_eq!(format_uptime(3 * 86_400 + 4 * 3_600 + 5 * 60), "3 days, 4:05");
/// ```
pub fn format_uptime(secs: u64) -> String {
    let days = secs / SECS_PER_DAY;
    let rem = secs % SECS_PER_DAY;
    let hours = rem / SECS_PER_HOUR;
    let mins = (rem % SECS_PER_HOUR) / SECS_PER_MIN;

    if days == 0 {
        format!("{}:{:02}", hours, mins)
    } else if days == 1 {
        format!("1 day, {}:{:02}", hours, mins)
    } else {
        format!("{} days, {}:{:02}", days, hours, mins)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constructors_agree() {
        assert_eq!(Duration::from_secs(1), Duration::from_millis(1_000));
        assert_eq!(Duration::from_mins(1), Duration::from_secs(60));
        assert_eq!(Duration::from_hours(1), Duration::from_secs(3_600));
        assert_eq!(Duration::ZERO, Duration::default());
        assert!(Duration::ZERO.is_zero());
    }

    #[test]
    fn accessors() {
        let d = Duration::from_millis(90_500);
        assert_eq!(d.as_millis(), 90_500);
        assert_eq!(d.as_secs(), 90);
        assert_eq!(d.subsec_millis(), 500);
    }

    #[test]
    fn format_hms_examples() {
        assert_eq!(Duration::from_secs(3_723).format_hms(), "1h 02m 03s");
        assert_eq!(Duration::from_secs(0).format_hms(), "0h 00m 00s");
        assert_eq!(Duration::from_secs(45).format_hms(), "0h 00m 45s");
        // Many hours: not zero-padded.
        assert_eq!(Duration::from_hours(100).format_hms(), "100h 00m 00s");
    }

    #[test]
    fn format_compact_examples() {
        assert_eq!(Duration::from_secs(3_723).format_compact(), "1:02:03");
        assert_eq!(Duration::from_secs(0).format_compact(), "0:00:00");
        assert_eq!(Duration::from_secs(59).format_compact(), "0:00:59");
    }

    #[test]
    fn subsecond_is_dropped_in_formatting() {
        let d = Duration::from_millis(3_723_999);
        assert_eq!(d.format_compact(), "1:02:03");
        assert_eq!(d.format_hms(), "1h 02m 03s");
    }

    #[test]
    fn checked_arithmetic() {
        let a = Duration::from_secs(90);
        let b = Duration::from_millis(500);
        assert_eq!(a.checked_add(b), Some(Duration::from_millis(90_500)));
        assert_eq!(a.checked_sub(b), Some(Duration::from_millis(89_500)));
        // Underflow is reported, not panicked.
        assert_eq!(b.checked_sub(a), None);
        // Overflow is reported, not panicked.
        assert_eq!(Duration::from_millis(u64::MAX).checked_add(b), None);
    }

    #[test]
    fn saturating_arithmetic() {
        let max = Duration::from_millis(u64::MAX);
        assert_eq!(max.saturating_add(Duration::from_secs(1)), max);
        assert_eq!(
            Duration::ZERO.saturating_sub(Duration::from_secs(1)),
            Duration::ZERO
        );
        // from_secs itself saturates rather than overflowing.
        assert_eq!(Duration::from_secs(u64::MAX), max);
    }

    #[test]
    fn uptime_examples() {
        assert_eq!(format_uptime(0), "0:00");
        assert_eq!(format_uptime(65), "0:01");
        assert_eq!(format_uptime(4 * 3_600 + 5 * 60), "4:05");
        assert_eq!(format_uptime(86_400 + 65), "1 day, 0:01");
        assert_eq!(
            format_uptime(3 * 86_400 + 4 * 3_600 + 5 * 60),
            "3 days, 4:05"
        );
    }

    #[test]
    fn ordering() {
        assert!(Duration::from_secs(1) < Duration::from_secs(2));
        let mut v = [
            Duration::from_secs(3),
            Duration::from_secs(1),
            Duration::from_secs(2),
        ];
        v.sort();
        assert_eq!(
            v,
            [
                Duration::from_secs(1),
                Duration::from_secs(2),
                Duration::from_secs(3)
            ]
        );
    }
}

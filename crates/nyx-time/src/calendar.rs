//! Civil (Gregorian) calendar conversions and wall-clock formatting.
//!
//! The epoch-day <-> civil-date conversion uses Howard Hinnant's well-known
//! `days_from_civil` / `civil_from_days` algorithm, which is exact for the
//! whole range of `i64` and proleptic for dates before 1970.

use crate::{SECS_PER_DAY, SECS_PER_HOUR, SECS_PER_MIN};

/// A day of the week.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Weekday {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

impl Weekday {
    /// The full English name, e.g. `"Monday"`.
    pub const fn name(self) -> &'static str {
        match self {
            Weekday::Monday => "Monday",
            Weekday::Tuesday => "Tuesday",
            Weekday::Wednesday => "Wednesday",
            Weekday::Thursday => "Thursday",
            Weekday::Friday => "Friday",
            Weekday::Saturday => "Saturday",
            Weekday::Sunday => "Sunday",
        }
    }

    /// The three-letter English abbreviation, e.g. `"Mon"`.
    pub const fn short_name(self) -> &'static str {
        match self {
            Weekday::Monday => "Mon",
            Weekday::Tuesday => "Tue",
            Weekday::Wednesday => "Wed",
            Weekday::Thursday => "Thu",
            Weekday::Friday => "Fri",
            Weekday::Saturday => "Sat",
            Weekday::Sunday => "Sun",
        }
    }

    /// The ISO-8601 number for this weekday (Monday = 1 ... Sunday = 7).
    pub const fn iso_number(self) -> u8 {
        match self {
            Weekday::Monday => 1,
            Weekday::Tuesday => 2,
            Weekday::Wednesday => 3,
            Weekday::Thursday => 4,
            Weekday::Friday => 5,
            Weekday::Saturday => 6,
            Weekday::Sunday => 7,
        }
    }
}

/// A month of the (Gregorian) year.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Month {
    January,
    February,
    March,
    April,
    May,
    June,
    July,
    August,
    September,
    October,
    November,
    December,
}

impl Month {
    /// Builds a month from its 1-based number, returning `None` outside `1..=12`.
    pub const fn from_number(n: u8) -> Option<Month> {
        let m = match n {
            1 => Month::January,
            2 => Month::February,
            3 => Month::March,
            4 => Month::April,
            5 => Month::May,
            6 => Month::June,
            7 => Month::July,
            8 => Month::August,
            9 => Month::September,
            10 => Month::October,
            11 => Month::November,
            12 => Month::December,
            _ => return None,
        };
        Some(m)
    }

    /// The 1-based number for this month (January = 1 ... December = 12).
    pub const fn number(self) -> u8 {
        match self {
            Month::January => 1,
            Month::February => 2,
            Month::March => 3,
            Month::April => 4,
            Month::May => 5,
            Month::June => 6,
            Month::July => 7,
            Month::August => 8,
            Month::September => 9,
            Month::October => 10,
            Month::November => 11,
            Month::December => 12,
        }
    }

    /// The full English name, e.g. `"January"`.
    pub const fn name(self) -> &'static str {
        match self {
            Month::January => "January",
            Month::February => "February",
            Month::March => "March",
            Month::April => "April",
            Month::May => "May",
            Month::June => "June",
            Month::July => "July",
            Month::August => "August",
            Month::September => "September",
            Month::October => "October",
            Month::November => "November",
            Month::December => "December",
        }
    }

    /// The three-letter English abbreviation, e.g. `"Jan"`.
    pub const fn short_name(self) -> &'static str {
        // The abbreviation is always the first three bytes of the full name,
        // and every month name is ASCII, so this slice is always valid.
        let bytes = self.name().as_bytes();
        match std::str::from_utf8(bytes.split_at(3).0) {
            Ok(s) => s,
            // Unreachable for ASCII input, but we never panic on it.
            Err(_) => "???",
        }
    }
}

/// A civil (proleptic Gregorian) date.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    /// Proleptic Gregorian year (may be negative).
    pub year: i64,
    /// Month, `1..=12`.
    pub month: u8,
    /// Day of month, `1..=31` (clamped to the month's real length on input).
    pub day: u8,
}

impl Date {
    /// Builds a date, validating the month and day against the real calendar.
    ///
    /// Returns `None` for an out-of-range month or a day that does not exist
    /// in that month (accounting for leap years).
    ///
    /// ```
    /// use nyx_time::Date;
    /// assert!(Date::new(2020, 2, 29).is_some()); // leap year
    /// assert!(Date::new(2021, 2, 29).is_none());  // not a leap year
    /// assert!(Date::new(2021, 13, 1).is_none());  // bad month
    /// ```
    pub const fn new(year: i64, month: u8, day: u8) -> Option<Date> {
        if month < 1 || month > 12 || day < 1 {
            return None;
        }
        if day > days_in_month(year, month) {
            return None;
        }
        Some(Date { year, month, day })
    }

    /// The [`Month`] of this date.
    pub const fn month_enum(self) -> Option<Month> {
        Month::from_number(self.month)
    }

    /// Converts a count of days since the Unix epoch (1970-01-01) to a date.
    ///
    /// This is the `civil_from_days` algorithm and is exact for all `i64`.
    pub const fn from_epoch_days(z: i64) -> Date {
        // Shift the era so March is the first month of the year.
        let z = z + 719_468;
        let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
        let doe = z - era * 146_097; // [0, 146096]
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365; // [0, 399]
        let y = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
        let mp = (5 * doy + 2) / 153; // [0, 11], March-based
        let d = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
        let m = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
        let year = if m <= 2 { y + 1 } else { y };
        Date {
            year,
            month: m as u8,
            day: d as u8,
        }
    }

    /// Converts this date to a count of days since the Unix epoch.
    ///
    /// This is the `days_from_civil` algorithm.
    pub const fn to_epoch_days(self) -> i64 {
        let y = if self.month <= 2 {
            self.year - 1
        } else {
            self.year
        };
        let era = if y >= 0 { y } else { y - 399 } / 400;
        let yoe = y - era * 400; // [0, 399]
        let m = self.month as i64;
        let d = self.day as i64;
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1; // [0, 365]
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy; // [0, 146096]
        era * 146_097 + doe - 719_468
    }

    /// Converts a Unix timestamp (seconds, UTC) to its civil date.
    pub const fn from_epoch_secs(epoch_secs: i64) -> Date {
        Date::from_epoch_days(floor_div_day(epoch_secs))
    }
}

/// Returns `true` if `year` is a leap year in the proleptic Gregorian calendar.
pub const fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// Number of days in `month` (`1..=12`) of `year`. Returns `0` for a bad month.
pub const fn days_in_month(year: i64, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// Floor-divides a second count into an epoch-day index (works for negatives).
const fn floor_div_day(secs: i64) -> i64 {
    let day = SECS_PER_DAY as i64;
    if secs >= 0 {
        secs / day
    } else {
        // Round toward negative infinity for pre-epoch timestamps.
        -((day - 1 - secs) / day)
    }
}

/// Returns the weekday for a Unix timestamp (seconds, UTC).
///
/// ```
/// use nyx_time::{weekday, Weekday};
/// // 1970-01-01 was a Thursday.
/// assert_eq!(weekday(0), Weekday::Thursday);
/// ```
pub fn weekday(epoch_secs: i64) -> Weekday {
    weekday_from_days(floor_div_day(epoch_secs))
}

/// Returns the weekday for a given epoch-day index.
fn weekday_from_days(z: i64) -> Weekday {
    // 1970-01-01 (day 0) was a Thursday. Map to a Monday-based index.
    let idx = (z.rem_euclid(7) + 3) % 7; // 0 = Monday
    match idx {
        0 => Weekday::Monday,
        1 => Weekday::Tuesday,
        2 => Weekday::Wednesday,
        3 => Weekday::Thursday,
        4 => Weekday::Friday,
        5 => Weekday::Saturday,
        _ => Weekday::Sunday,
    }
}

/// Splits a local timestamp into `(hour24, minute, second)` of the day.
fn time_of_day(epoch_secs: i64, tz_offset_secs: i64) -> (u64, u64, u64) {
    let local = epoch_secs + tz_offset_secs;
    let secs_in_day = local.rem_euclid(SECS_PER_DAY as i64) as u64;
    let h = secs_in_day / SECS_PER_HOUR;
    let m = (secs_in_day % SECS_PER_HOUR) / SECS_PER_MIN;
    let s = secs_in_day % SECS_PER_MIN;
    (h, m, s)
}

/// Formats a 12-hour clock string like `"9:41"` (no leading zero on the hour,
/// no AM/PM marker), from an epoch timestamp and a timezone offset in seconds.
///
/// ```
/// use nyx_time::format_clock;
/// // 1970-01-01 09:41:00 UTC.
/// assert_eq!(format_clock(9 * 3_600 + 41 * 60, 0), "9:41");
/// // Midnight reads as 12:00 in 12-hour style.
/// assert_eq!(format_clock(0, 0), "12:00");
/// // 13:05 -> 1:05.
/// assert_eq!(format_clock(13 * 3_600 + 5 * 60, 0), "1:05");
/// ```
pub fn format_clock(epoch_secs: i64, tz_offset_secs: i64) -> String {
    let (h24, m, _s) = time_of_day(epoch_secs, tz_offset_secs);
    let h12 = match h24 % 12 {
        0 => 12,
        h => h,
    };
    format!("{}:{:02}", h12, m)
}

/// Formats a 24-hour clock string like `"09:41"` (zero-padded hour), from an
/// epoch timestamp and a timezone offset in seconds.
///
/// ```
/// use nyx_time::format_clock24;
/// assert_eq!(format_clock24(9 * 3_600 + 41 * 60, 0), "09:41");
/// assert_eq!(format_clock24(0, 0), "00:00");
/// assert_eq!(format_clock24(13 * 3_600 + 5 * 60, 0), "13:05");
/// ```
pub fn format_clock24(epoch_secs: i64, tz_offset_secs: i64) -> String {
    let (h24, m, _s) = time_of_day(epoch_secs, tz_offset_secs);
    format!("{:02}:{:02}", h24, m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_roundtrip_known_dates() {
        // 1970-01-01 is day 0.
        assert_eq!(Date::from_epoch_days(0), Date::new(1970, 1, 1).unwrap());
        assert_eq!(Date::new(1970, 1, 1).unwrap().to_epoch_days(), 0);

        // 2000-01-01 is day 10957.
        let y2k = Date::new(2000, 1, 1).unwrap();
        assert_eq!(y2k.to_epoch_days(), 10_957);
        assert_eq!(Date::from_epoch_days(10_957), y2k);

        // 2021-01-01 from the doc example.
        let d = Date::from_epoch_secs(1_609_459_200);
        assert_eq!(d, Date::new(2021, 1, 1).unwrap());
    }

    #[test]
    fn exhaustive_roundtrip_range() {
        // Every day across a wide span must round-trip exactly.
        for z in -200_000..200_000 {
            let date = Date::from_epoch_days(z);
            assert_eq!(date.to_epoch_days(), z, "failed at day {}", z);
            // The reconstructed date must validate.
            assert!(Date::new(date.year, date.month, date.day).is_some());
        }
    }

    #[test]
    fn pre_epoch_dates() {
        // 1969-12-31 is day -1.
        assert_eq!(Date::from_epoch_days(-1), Date::new(1969, 12, 31).unwrap());
        assert_eq!(Date::new(1969, 12, 31).unwrap().to_epoch_days(), -1);
        // A timestamp one second before the epoch is still 1969-12-31.
        assert_eq!(Date::from_epoch_secs(-1), Date::new(1969, 12, 31).unwrap());
    }

    #[test]
    fn date_validation() {
        assert!(Date::new(2020, 2, 29).is_some()); // leap day exists
        assert!(Date::new(2021, 2, 29).is_none()); // not in a common year
        assert!(Date::new(2021, 2, 28).is_some());
        assert!(Date::new(2021, 0, 1).is_none()); // month too small
        assert!(Date::new(2021, 13, 1).is_none()); // month too big
        assert!(Date::new(2021, 1, 0).is_none()); // day too small
        assert!(Date::new(2021, 4, 31).is_none()); // April has 30 days
        assert!(Date::new(2021, 4, 30).is_some());
    }

    #[test]
    fn leap_year_rules() {
        assert!(is_leap_year(2000)); // divisible by 400
        assert!(!is_leap_year(1900)); // divisible by 100, not 400
        assert!(is_leap_year(2024));
        assert!(!is_leap_year(2023));
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2023, 2), 28);
        assert_eq!(days_in_month(2023, 13), 0); // invalid month
    }

    #[test]
    fn weekday_known_values() {
        assert_eq!(weekday(0), Weekday::Thursday); // 1970-01-01
        assert_eq!(weekday(1_609_459_200), Weekday::Friday); // 2021-01-01
        assert_eq!(weekday(-1), Weekday::Wednesday); // 1969-12-31
        // A whole week later returns the same weekday.
        assert_eq!(weekday(7 * SECS_PER_DAY as i64), Weekday::Thursday);
    }

    #[test]
    fn weekday_metadata() {
        assert_eq!(Weekday::Monday.name(), "Monday");
        assert_eq!(Weekday::Sunday.short_name(), "Sun");
        assert_eq!(Weekday::Monday.iso_number(), 1);
        assert_eq!(Weekday::Sunday.iso_number(), 7);
    }

    #[test]
    fn month_metadata() {
        assert_eq!(Month::from_number(1), Some(Month::January));
        assert_eq!(Month::from_number(12), Some(Month::December));
        assert_eq!(Month::from_number(0), None);
        assert_eq!(Month::from_number(13), None);
        assert_eq!(Month::March.number(), 3);
        assert_eq!(Month::September.name(), "September");
        assert_eq!(Month::September.short_name(), "Sep");
        assert_eq!(Month::December.short_name(), "Dec");
        assert_eq!(Date::new(2021, 7, 4).unwrap().month_enum(), Some(Month::July));
    }

    #[test]
    fn clock_12_hour() {
        assert_eq!(format_clock(9 * 3_600 + 41 * 60, 0), "9:41");
        assert_eq!(format_clock(0, 0), "12:00"); // midnight
        assert_eq!(format_clock(12 * 3_600, 0), "12:00"); // noon
        assert_eq!(format_clock(13 * 3_600 + 5 * 60, 0), "1:05");
        assert_eq!(format_clock(23 * 3_600 + 59 * 60, 0), "11:59");
    }

    #[test]
    fn clock_24_hour() {
        assert_eq!(format_clock24(9 * 3_600 + 41 * 60, 0), "09:41");
        assert_eq!(format_clock24(0, 0), "00:00");
        assert_eq!(format_clock24(13 * 3_600 + 5 * 60, 0), "13:05");
        assert_eq!(format_clock24(23 * 3_600 + 59 * 60, 0), "23:59");
    }

    #[test]
    fn clock_with_timezone_offset() {
        // 00:30 UTC with a -1h offset wraps to the previous day's 23:30.
        let secs = 30 * 60;
        assert_eq!(format_clock24(secs, -3_600), "23:30");
        // +5:30 (India) applied to 04:00 UTC -> 09:30 local.
        let secs = 4 * 3_600;
        assert_eq!(format_clock24(secs, 5 * 3_600 + 30 * 60), "09:30");
        assert_eq!(format_clock(secs, 5 * 3_600 + 30 * 60), "9:30");
    }
}

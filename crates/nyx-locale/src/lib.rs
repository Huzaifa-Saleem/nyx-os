//! Locale and internationalization (i18n) basics for Nyx OS.
//!
//! This crate is pure `std`, deterministic, and free of external dependencies.
//! It provides:
//!
//! - [`Locale`]: a parsed `language[-REGION]` tag (e.g. `"en-US"`, `"fr"`, `"pt-BR"`).
//! - [`Locale::is_rtl`]: right-to-left script detection for common languages.
//! - [`NumberFormat`]: locale-aware integer/decimal grouping and separators.
//! - [`plural_category`]: a simple English-style plural classifier.
//!
//! # Example
//!
//! ```
//! use nyx_locale::{Locale, NumberFormat, Plural, plural_category};
//!
//! let loc = Locale::parse("pt-BR").unwrap();
//! assert_eq!(loc.to_string(), "pt-BR");
//! assert!(!loc.is_rtl());
//!
//! let fmt = NumberFormat::for_locale(&loc);
//! assert_eq!(fmt.format_int(1_234_567), "1.234.567");
//! assert_eq!(fmt.format_decimal(1234.5, 2), "1.234,50");
//!
//! assert_eq!(plural_category(1), Plural::One);
//! assert_eq!(plural_category(2), Plural::Other);
//! ```
#![forbid(unsafe_code)]

use std::fmt;

/// Error returned when a locale tag cannot be parsed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocaleError {
    /// The tag was empty or contained no language subtag.
    Empty,
    /// The language subtag was not 2-3 ASCII alphabetic characters.
    InvalidLanguage(String),
    /// The region subtag was not 2 ASCII alphabetic characters.
    InvalidRegion(String),
    /// The tag had more subtags than `language-REGION`.
    TooManySubtags(String),
}

impl fmt::Display for LocaleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LocaleError::Empty => write!(f, "locale tag is empty"),
            LocaleError::InvalidLanguage(s) => write!(f, "invalid language subtag: {s:?}"),
            LocaleError::InvalidRegion(s) => write!(f, "invalid region subtag: {s:?}"),
            LocaleError::TooManySubtags(s) => write!(f, "too many subtags in tag: {s:?}"),
        }
    }
}

impl std::error::Error for LocaleError {}

/// A parsed locale, consisting of a lowercase language subtag and an optional
/// uppercase region subtag.
///
/// Construct one with [`Locale::parse`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Locale {
    language: String,
    region: Option<String>,
}

impl Locale {
    /// Parses a BCP-47-style tag of the form `language` or `language-REGION`.
    ///
    /// The separator may be `-` or `_`. The language must be 2-3 ASCII letters
    /// and the region (if present) exactly 2 ASCII letters. Case is normalized:
    /// language is lowercased, region is uppercased.
    ///
    /// # Errors
    ///
    /// Returns a [`LocaleError`] if the tag is empty or malformed.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_locale::Locale;
    /// let loc = Locale::parse("EN-us").unwrap();
    /// assert_eq!(loc.language(), "en");
    /// assert_eq!(loc.region(), Some("US"));
    /// assert!(Locale::parse("english").is_err());
    /// ```
    pub fn parse(tag: &str) -> Result<Locale, LocaleError> {
        let trimmed = tag.trim();
        if trimmed.is_empty() {
            return Err(LocaleError::Empty);
        }

        let mut parts = trimmed.split(|c| c == '-' || c == '_');

        let lang = parts.next().ok_or(LocaleError::Empty)?;
        if lang.is_empty() {
            return Err(LocaleError::Empty);
        }
        if !(2..=3).contains(&lang.len()) || !lang.chars().all(|c| c.is_ascii_alphabetic()) {
            return Err(LocaleError::InvalidLanguage(lang.to_string()));
        }
        let language = lang.to_ascii_lowercase();

        let region = match parts.next() {
            None => None,
            Some(r) => {
                if r.len() != 2 || !r.chars().all(|c| c.is_ascii_alphabetic()) {
                    return Err(LocaleError::InvalidRegion(r.to_string()));
                }
                Some(r.to_ascii_uppercase())
            }
        };

        if parts.next().is_some() {
            return Err(LocaleError::TooManySubtags(trimmed.to_string()));
        }

        Ok(Locale { language, region })
    }

    /// Returns the lowercase language subtag (e.g. `"en"`).
    pub fn language(&self) -> &str {
        &self.language
    }

    /// Returns the uppercase region subtag, if present (e.g. `Some("US")`).
    pub fn region(&self) -> Option<&str> {
        self.region.as_deref()
    }

    /// Returns `true` if the language is written right-to-left.
    ///
    /// Covers Arabic (`ar`), Hebrew (`he`), Persian/Farsi (`fa`), and Urdu (`ur`).
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_locale::Locale;
    /// assert!(Locale::parse("ar").unwrap().is_rtl());
    /// assert!(!Locale::parse("en-US").unwrap().is_rtl());
    /// ```
    pub fn is_rtl(&self) -> bool {
        matches!(self.language.as_str(), "ar" | "he" | "fa" | "ur")
    }
}

impl fmt::Display for Locale {
    /// Formats the locale as `language` or `language-REGION` (e.g. `"en-US"`).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.region {
            Some(r) => write!(f, "{}-{}", self.language, r),
            None => write!(f, "{}", self.language),
        }
    }
}

/// Locale-aware number formatting using a decimal separator and a thousands
/// group separator.
///
/// Use [`NumberFormat::for_locale`] for sensible per-locale defaults, or build
/// one directly with [`NumberFormat::new`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NumberFormat {
    decimal_sep: char,
    group_sep: char,
}

impl NumberFormat {
    /// Creates a format with explicit decimal and group separators.
    pub fn new(decimal_sep: char, group_sep: char) -> NumberFormat {
        NumberFormat {
            decimal_sep,
            group_sep,
        }
    }

    /// Returns sensible defaults for the given locale.
    ///
    /// Most of continental Europe and Latin America use `,` as the decimal
    /// separator and `.` as the group separator; English-style locales use the
    /// reverse. This is a deliberately small, deterministic table.
    pub fn for_locale(locale: &Locale) -> NumberFormat {
        // Languages that conventionally use comma as decimal separator.
        let comma_decimal = matches!(
            locale.language(),
            "de" | "fr" | "es" | "it" | "nl" | "pt" | "ru" | "tr" | "pl" | "sv" | "da" | "fi"
        );
        if comma_decimal {
            NumberFormat::new(',', '.')
        } else {
            NumberFormat::new('.', ',')
        }
    }

    /// Returns the decimal separator character.
    pub fn decimal_sep(&self) -> char {
        self.decimal_sep
    }

    /// Returns the thousands group separator character.
    pub fn group_sep(&self) -> char {
        self.group_sep
    }

    /// Formats an integer, grouping the integer part into thousands.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_locale::NumberFormat;
    /// let fmt = NumberFormat::new('.', ',');
    /// assert_eq!(fmt.format_int(1234567), "1,234,567");
    /// assert_eq!(fmt.format_int(-1000), "-1,000");
    /// ```
    pub fn format_int(&self, value: i64) -> String {
        let negative = value < 0;
        // Use unsigned magnitude to handle i64::MIN without overflow.
        let magnitude = (value as i128).unsigned_abs();
        let digits = magnitude.to_string();
        let grouped = self.group_digits(&digits);
        if negative {
            format!("-{grouped}")
        } else {
            grouped
        }
    }

    /// Formats a floating-point value with a fixed number of decimal `places`,
    /// grouping the integer part into thousands.
    ///
    /// Non-finite inputs (`NaN`, infinities) are rendered as their plain debug
    /// string without grouping, so this never panics on bad input.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_locale::NumberFormat;
    /// let fmt = NumberFormat::new(',', '.');
    /// assert_eq!(fmt.format_decimal(1234.5, 2), "1.234,50");
    /// ```
    pub fn format_decimal(&self, value: f64, places: usize) -> String {
        if !value.is_finite() {
            return format!("{value}");
        }
        let negative = value.is_sign_negative() && value != 0.0;
        let abs = value.abs();
        // Render with the requested precision, then split into int/frac parts.
        let rendered = format!("{abs:.places$}");
        let (int_part, frac_part) = match rendered.split_once('.') {
            Some((i, f)) => (i, Some(f)),
            None => (rendered.as_str(), None),
        };
        let grouped_int = self.group_digits(int_part);

        let mut out = String::new();
        if negative {
            out.push('-');
        }
        out.push_str(&grouped_int);
        if let Some(frac) = frac_part {
            out.push(self.decimal_sep);
            out.push_str(frac);
        }
        out
    }

    /// Inserts the group separator into a string of ASCII digits, grouping by
    /// threes from the right.
    fn group_digits(&self, digits: &str) -> String {
        let len = digits.len();
        if len <= 3 {
            return digits.to_string();
        }
        let mut out = String::with_capacity(len + len / 3);
        let first = len % 3;
        let bytes = digits.as_bytes();
        let mut idx = 0;
        if first > 0 {
            out.push_str(&digits[..first]);
            idx = first;
        }
        while idx < len {
            if !out.is_empty() {
                out.push(self.group_sep);
            }
            // Each remaining chunk is exactly 3 digits.
            out.push(bytes[idx] as char);
            out.push(bytes[idx + 1] as char);
            out.push(bytes[idx + 2] as char);
            idx += 3;
        }
        out
    }
}

/// A plural category, English-style.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plural {
    /// Singular form, used for exactly `1`.
    One,
    /// All other counts (including `0`).
    Other,
}

/// Classifies a count into a [`Plural`] category using English rules.
///
/// English uses the singular form only for exactly `1` (`-1` and `0` are
/// `Other`).
///
/// # Example
///
/// ```
/// use nyx_locale::{plural_category, Plural};
/// assert_eq!(plural_category(1), Plural::One);
/// assert_eq!(plural_category(0), Plural::Other);
/// assert_eq!(plural_category(5), Plural::Other);
/// ```
pub fn plural_category(n: i64) -> Plural {
    if n == 1 {
        Plural::One
    } else {
        Plural::Other
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_language_and_region() {
        let loc = Locale::parse("en-US").unwrap();
        assert_eq!(loc.language(), "en");
        assert_eq!(loc.region(), Some("US"));
        assert_eq!(loc.to_string(), "en-US");
    }

    #[test]
    fn parse_language_only() {
        let loc = Locale::parse("fr").unwrap();
        assert_eq!(loc.language(), "fr");
        assert_eq!(loc.region(), None);
        assert_eq!(loc.to_string(), "fr");
    }

    #[test]
    fn parse_normalizes_case_and_separator() {
        let loc = Locale::parse("PT_br").unwrap();
        assert_eq!(loc.language(), "pt");
        assert_eq!(loc.region(), Some("BR"));
        assert_eq!(loc.to_string(), "pt-BR");
    }

    #[test]
    fn parse_three_letter_language() {
        let loc = Locale::parse("ast").unwrap();
        assert_eq!(loc.language(), "ast");
        assert_eq!(loc.region(), None);
    }

    #[test]
    fn parse_rejects_malformed_tags() {
        assert_eq!(Locale::parse(""), Err(LocaleError::Empty));
        assert_eq!(Locale::parse("   "), Err(LocaleError::Empty));
        assert_eq!(
            Locale::parse("english"),
            Err(LocaleError::InvalidLanguage("english".to_string()))
        );
        assert_eq!(
            Locale::parse("e"),
            Err(LocaleError::InvalidLanguage("e".to_string()))
        );
        assert_eq!(
            Locale::parse("en-USA"),
            Err(LocaleError::InvalidRegion("USA".to_string()))
        );
        assert_eq!(
            Locale::parse("en-1"),
            Err(LocaleError::InvalidRegion("1".to_string()))
        );
        assert_eq!(
            Locale::parse("en-US-extra"),
            Err(LocaleError::TooManySubtags("en-US-extra".to_string()))
        );
    }

    #[test]
    fn rtl_detection() {
        for lang in ["ar", "he", "fa", "ur"] {
            assert!(Locale::parse(lang).unwrap().is_rtl(), "{lang} should be rtl");
        }
        for lang in ["en", "fr", "pt", "de"] {
            assert!(
                !Locale::parse(lang).unwrap().is_rtl(),
                "{lang} should be ltr"
            );
        }
        // Region must not affect RTL detection.
        assert!(Locale::parse("ar-EG").unwrap().is_rtl());
    }

    #[test]
    fn number_format_defaults_per_locale() {
        let en = NumberFormat::for_locale(&Locale::parse("en-US").unwrap());
        assert_eq!(en.decimal_sep(), '.');
        assert_eq!(en.group_sep(), ',');

        let de = NumberFormat::for_locale(&Locale::parse("de-DE").unwrap());
        assert_eq!(de.decimal_sep(), ',');
        assert_eq!(de.group_sep(), '.');

        let br = NumberFormat::for_locale(&Locale::parse("pt-BR").unwrap());
        assert_eq!(br.decimal_sep(), ',');
        assert_eq!(br.group_sep(), '.');
    }

    #[test]
    fn format_int_grouping() {
        let en = NumberFormat::new('.', ',');
        assert_eq!(en.format_int(0), "0");
        assert_eq!(en.format_int(12), "12");
        assert_eq!(en.format_int(123), "123");
        assert_eq!(en.format_int(1234), "1,234");
        assert_eq!(en.format_int(1234567), "1,234,567");
        assert_eq!(en.format_int(-1000), "-1,000");

        let de = NumberFormat::new(',', '.');
        assert_eq!(de.format_int(1234567), "1.234.567");
    }

    #[test]
    fn format_int_extremes() {
        let en = NumberFormat::new('.', ',');
        // i64::MIN must not panic via overflow on negation.
        assert_eq!(en.format_int(i64::MIN), "-9,223,372,036,854,775,808");
        assert_eq!(en.format_int(i64::MAX), "9,223,372,036,854,775,807");
    }

    #[test]
    fn format_decimal_grouping_and_rounding() {
        let en = NumberFormat::new('.', ',');
        assert_eq!(en.format_decimal(1234.5, 2), "1,234.50");
        assert_eq!(en.format_decimal(0.0, 2), "0.00");
        assert_eq!(en.format_decimal(-12.345, 2), "-12.35");
        assert_eq!(en.format_decimal(999.999, 0), "1,000");

        let de = NumberFormat::new(',', '.');
        assert_eq!(de.format_decimal(1234.5, 2), "1.234,50");
    }

    #[test]
    fn format_decimal_non_finite_does_not_panic() {
        let en = NumberFormat::new('.', ',');
        assert_eq!(en.format_decimal(f64::NAN, 2), "NaN");
        assert_eq!(en.format_decimal(f64::INFINITY, 2), "inf");
        assert_eq!(en.format_decimal(f64::NEG_INFINITY, 2), "-inf");
    }

    #[test]
    fn plural_categories() {
        assert_eq!(plural_category(1), Plural::One);
        assert_eq!(plural_category(0), Plural::Other);
        assert_eq!(plural_category(2), Plural::Other);
        assert_eq!(plural_category(-1), Plural::Other);
        assert_eq!(plural_category(100), Plural::Other);
    }

    #[test]
    fn error_display_is_human_readable() {
        let e = Locale::parse("english").unwrap_err();
        assert!(e.to_string().contains("invalid language"));
    }
}

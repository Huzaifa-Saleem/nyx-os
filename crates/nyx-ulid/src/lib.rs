//! Deterministic ULID (Universally Unique Lexicographically Sortable Identifier).
//!
//! A ULID is a 128-bit identifier laid out as a 48-bit millisecond timestamp
//! followed by 80 bits of "randomness", encoded as a 26-character Crockford
//! Base32 string. This crate is **deterministic**: it never reads a wall clock
//! or random number generator. Instead the caller supplies the timestamp and
//! the 80-bit randomness (or a monotonic counter), so the same inputs always
//! produce the same ULID. That makes the type ideal for an operating-system
//! kernel where reproducibility and the absence of ambient I/O matter.
//!
//! ULIDs sort lexicographically the same way they sort chronologically: a ULID
//! with an earlier timestamp is always less than one with a later timestamp,
//! and the Crockford Base32 text preserves that ordering.
//!
//! # Example
//!
//! ```
//! use nyx_ulid::Ulid;
//!
//! // Build a ULID from an explicit timestamp and randomness.
//! let id = Ulid::from_parts(0x0000_0162_3257_8000, 0x0001_0203_0405_0607_0809);
//! let text = id.to_string();
//! assert_eq!(text.len(), 26);
//!
//! // Round-trips through Crockford Base32 (parsing is case-insensitive).
//! let parsed = Ulid::parse(&text).unwrap();
//! assert_eq!(parsed, id);
//! assert_eq!(parsed.timestamp_ms(), 0x0000_0162_3257_8000);
//! assert_eq!(Ulid::parse(&text.to_lowercase()).unwrap(), id);
//! ```
#![forbid(unsafe_code)]

use std::fmt;

/// Number of characters in the Crockford Base32 encoding of a ULID.
const ENCODED_LEN: usize = 26;

/// Largest representable 48-bit millisecond timestamp.
const MAX_TIMESTAMP_MS: u64 = (1 << 48) - 1;

/// Largest representable 80-bit randomness value.
const MAX_RANDOMNESS: u128 = (1 << 80) - 1;

/// Crockford Base32 alphabet (uppercase, excludes I, L, O and U).
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// A 128-bit ULID.
///
/// Internally this is a single [`u128`] whose most-significant 48 bits hold the
/// millisecond timestamp and whose least-significant 80 bits hold the
/// randomness component. Ordering on the integer matches both chronological and
/// lexicographic (Base32 text) ordering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Ulid(pub u128);

/// Errors that can occur while constructing or parsing a [`Ulid`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UlidError {
    /// The encoded string did not have exactly 26 characters.
    WrongLength {
        /// The actual length that was supplied.
        actual: usize,
    },
    /// A character was not part of the Crockford Base32 alphabet.
    InvalidChar {
        /// Zero-based index of the offending character.
        index: usize,
        /// The offending character.
        found: char,
    },
    /// The encoded value would not fit in 128 bits (timestamp overflow).
    Overflow,
    /// A supplied timestamp exceeded the 48-bit ULID range.
    TimestampOutOfRange {
        /// The timestamp value that was supplied.
        value: u64,
    },
    /// A supplied randomness value exceeded the 80-bit ULID range.
    RandomnessOutOfRange {
        /// The randomness value that was supplied.
        value: u128,
    },
}

impl fmt::Display for UlidError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UlidError::WrongLength { actual } => {
                write!(f, "expected {ENCODED_LEN} characters, found {actual}")
            }
            UlidError::InvalidChar { index, found } => {
                write!(f, "invalid Crockford Base32 character {found:?} at index {index}")
            }
            UlidError::Overflow => write!(f, "encoded value overflows 128 bits"),
            UlidError::TimestampOutOfRange { value } => {
                write!(f, "timestamp {value} exceeds the 48-bit ULID range")
            }
            UlidError::RandomnessOutOfRange { value } => {
                write!(f, "randomness {value} exceeds the 80-bit ULID range")
            }
        }
    }
}

impl std::error::Error for UlidError {}

/// Decode a single Crockford Base32 character to its 5-bit value.
///
/// Decoding is case-insensitive and accepts the ambiguity aliases defined by
/// Crockford: `I`/`L` map to `1` and `O` maps to `0`. Returns `None` for any
/// character outside the alphabet.
const fn decode_char(c: u8) -> Option<u8> {
    match c {
        b'0' | b'O' | b'o' => Some(0),
        b'1' | b'I' | b'i' | b'L' | b'l' => Some(1),
        b'2' => Some(2),
        b'3' => Some(3),
        b'4' => Some(4),
        b'5' => Some(5),
        b'6' => Some(6),
        b'7' => Some(7),
        b'8' => Some(8),
        b'9' => Some(9),
        b'A' | b'a' => Some(10),
        b'B' | b'b' => Some(11),
        b'C' | b'c' => Some(12),
        b'D' | b'd' => Some(13),
        b'E' | b'e' => Some(14),
        b'F' | b'f' => Some(15),
        b'G' | b'g' => Some(16),
        b'H' | b'h' => Some(17),
        b'J' | b'j' => Some(18),
        b'K' | b'k' => Some(19),
        b'M' | b'm' => Some(20),
        b'N' | b'n' => Some(21),
        b'P' | b'p' => Some(22),
        b'Q' | b'q' => Some(23),
        b'R' | b'r' => Some(24),
        b'S' | b's' => Some(25),
        b'T' | b't' => Some(26),
        b'V' | b'v' => Some(27),
        b'W' | b'w' => Some(28),
        b'X' | b'x' => Some(29),
        b'Y' | b'y' => Some(30),
        b'Z' | b'z' => Some(31),
        _ => None,
    }
}

impl Ulid {
    /// The minimum ULID (all zero bits).
    pub const MIN: Ulid = Ulid(0);

    /// The maximum ULID (all one bits).
    pub const MAX: Ulid = Ulid(u128::MAX);

    /// Build a ULID from a 48-bit `timestamp_ms` and an 80-bit `randomness`.
    ///
    /// Inputs are masked to their valid bit-widths, so callers can pass values
    /// that have unused high bits set without triggering a panic. Use
    /// [`Ulid::try_from_parts`] if you would rather reject out-of-range inputs.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_ulid::Ulid;
    /// let id = Ulid::from_parts(1, 0);
    /// assert_eq!(id.timestamp_ms(), 1);
    /// assert_eq!(id.randomness(), 0);
    /// ```
    pub const fn from_parts(timestamp_ms: u64, randomness: u128) -> Ulid {
        let ts = (timestamp_ms & MAX_TIMESTAMP_MS) as u128;
        let rand = randomness & MAX_RANDOMNESS;
        Ulid((ts << 80) | rand)
    }

    /// Build a ULID from explicit parts, rejecting out-of-range inputs.
    ///
    /// Returns [`UlidError::TimestampOutOfRange`] if `timestamp_ms` does not fit
    /// in 48 bits, or [`UlidError::RandomnessOutOfRange`] if `randomness` does
    /// not fit in 80 bits.
    pub const fn try_from_parts(timestamp_ms: u64, randomness: u128) -> Result<Ulid, UlidError> {
        if timestamp_ms > MAX_TIMESTAMP_MS {
            return Err(UlidError::TimestampOutOfRange { value: timestamp_ms });
        }
        if randomness > MAX_RANDOMNESS {
            return Err(UlidError::RandomnessOutOfRange { value: randomness });
        }
        Ok(Ulid::from_parts(timestamp_ms, randomness))
    }

    /// Build a ULID from a timestamp and a monotonic `counter`.
    ///
    /// This is a convenience wrapper over [`Ulid::from_parts`] for the common
    /// deterministic pattern of using a per-timestamp counter in place of
    /// randomness. The `counter` occupies the low bits of the 80-bit field, so
    /// two ULIDs sharing a timestamp sort by their counter value. The counter
    /// is masked into the 80-bit range.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_ulid::Ulid;
    /// let a = Ulid::from_datetime_and_counter(10, 0);
    /// let b = Ulid::from_datetime_and_counter(10, 1);
    /// assert!(a < b);
    /// ```
    pub const fn from_datetime_and_counter(timestamp_ms: u64, counter: u128) -> Ulid {
        Ulid::from_parts(timestamp_ms, counter)
    }

    /// Construct a ULID directly from its raw 128-bit integer value.
    pub const fn from_u128(value: u128) -> Ulid {
        Ulid(value)
    }

    /// Return the raw 128-bit integer value of this ULID.
    pub const fn as_u128(self) -> u128 {
        self.0
    }

    /// Return the 48-bit millisecond timestamp component.
    pub const fn timestamp_ms(self) -> u64 {
        (self.0 >> 80) as u64
    }

    /// Return the 80-bit randomness (or counter) component.
    pub const fn randomness(self) -> u128 {
        self.0 & MAX_RANDOMNESS
    }

    /// Encode this ULID as a 26-character uppercase Crockford Base32 string.
    ///
    /// The result is allocation-light and always exactly 26 ASCII characters.
    pub fn encode(self) -> String {
        let mut buf = [0u8; ENCODED_LEN];
        let mut value = self.0;
        // Fill from the least-significant character to the most-significant.
        let mut i = ENCODED_LEN;
        while i > 0 {
            i -= 1;
            let idx = (value & 0x1f) as usize;
            buf[i] = ALPHABET[idx];
            value >>= 5;
        }
        // 26 * 5 = 130 bits; the top two bits must be zero for a 128-bit value,
        // which they always are because `value` is a u128. All bytes are ASCII.
        String::from_utf8(buf.to_vec()).unwrap_or_default()
    }

    /// Parse a 26-character Crockford Base32 string into a ULID.
    ///
    /// Parsing is case-insensitive and accepts Crockford's ambiguity aliases
    /// (`I`/`L` as `1`, `O` as `0`). Returns a [`UlidError`] describing the
    /// first problem encountered; it never panics on malformed input.
    pub fn parse(text: &str) -> Result<Ulid, UlidError> {
        let bytes = text.as_bytes();
        if bytes.len() != ENCODED_LEN {
            return Err(UlidError::WrongLength { actual: text.chars().count() });
        }
        // The first character encodes 5 bits but only 3 of them are usable in a
        // 128-bit value (26 * 5 = 130 bits, leaving 2 overflow bits). Reject any
        // leading character whose value is >= 8.
        let mut value: u128 = 0;
        for (index, &b) in bytes.iter().enumerate() {
            let digit = match decode_char(b) {
                Some(d) => d,
                None => {
                    let found = text.chars().nth(index).unwrap_or('\u{fffd}');
                    return Err(UlidError::InvalidChar { index, found });
                }
            };
            if index == 0 && digit > 7 {
                return Err(UlidError::Overflow);
            }
            value = (value << 5) | digit as u128;
        }
        Ok(Ulid(value))
    }
}

impl fmt::Display for Ulid {
    /// Renders the ULID as its 26-character Crockford Base32 form.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.encode())
    }
}

impl std::str::FromStr for Ulid {
    type Err = UlidError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ulid::parse(s)
    }
}

impl From<u128> for Ulid {
    fn from(value: u128) -> Self {
        Ulid(value)
    }
}

impl From<Ulid> for u128 {
    fn from(value: Ulid) -> Self {
        value.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    #[test]
    fn from_parts_round_trips_components() {
        let id = Ulid::from_parts(MAX_TIMESTAMP_MS, MAX_RANDOMNESS);
        assert_eq!(id.timestamp_ms(), MAX_TIMESTAMP_MS);
        assert_eq!(id.randomness(), MAX_RANDOMNESS);
        assert_eq!(id, Ulid::MAX);
    }

    #[test]
    fn from_parts_masks_overflowing_inputs() {
        // High bits beyond the valid ranges are discarded, never panicking.
        let id = Ulid::from_parts(u64::MAX, u128::MAX);
        assert_eq!(id.timestamp_ms(), MAX_TIMESTAMP_MS);
        assert_eq!(id.randomness(), MAX_RANDOMNESS);
    }

    #[test]
    fn try_from_parts_rejects_out_of_range() {
        assert_eq!(
            Ulid::try_from_parts(1 << 48, 0),
            Err(UlidError::TimestampOutOfRange { value: 1 << 48 })
        );
        assert_eq!(
            Ulid::try_from_parts(0, 1 << 80),
            Err(UlidError::RandomnessOutOfRange { value: 1 << 80 })
        );
        assert!(Ulid::try_from_parts(MAX_TIMESTAMP_MS, MAX_RANDOMNESS).is_ok());
    }

    #[test]
    fn encoding_is_26_chars_and_round_trips() {
        let id = Ulid::from_parts(0x1234_5678_9ABC, 0x0102_0304_0506_0708_090A);
        let text = id.encode();
        assert_eq!(text.len(), ENCODED_LEN);
        assert!(text.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()));
        assert_eq!(Ulid::parse(&text).unwrap(), id);
    }

    #[test]
    fn known_vector_round_trip() {
        // Canonical ULID spec example: timestamp 1469918176385 ms.
        // 1469918176385 -> Base32 timestamp "01ARYZ6S41".
        // Zero randomness -> 16 trailing "0" characters.
        let id = Ulid::from_parts(1469918176385, 0);
        let expected = "01ARYZ6S410000000000000000";
        assert_eq!(id.encode(), expected);
        let parsed = Ulid::parse(expected).unwrap();
        assert_eq!(parsed, id);
        assert_eq!(parsed.timestamp_ms(), 1469918176385);
    }

    #[test]
    fn min_and_max_encode_as_expected() {
        assert_eq!(Ulid::MIN.encode(), "00000000000000000000000000");
        assert_eq!(Ulid::MAX.encode(), "7ZZZZZZZZZZZZZZZZZZZZZZZZZ");
        assert_eq!(Ulid::parse("00000000000000000000000000").unwrap(), Ulid::MIN);
        assert_eq!(Ulid::parse("7ZZZZZZZZZZZZZZZZZZZZZZZZZ").unwrap(), Ulid::MAX);
    }

    #[test]
    fn parse_is_case_insensitive_and_handles_aliases() {
        let id = Ulid::from_parts(1469918176385, 0);
        let upper = id.encode();
        let lower = upper.to_lowercase();
        assert_eq!(Ulid::parse(&lower).unwrap(), id);
        // Crockford aliases: 'O'->0, 'I'/'L'->1.
        let aliased = Ulid::parse("OOOOOOOOOOOOOOOOOOOOOOOOOO").unwrap();
        assert_eq!(aliased, Ulid::MIN);
        assert_eq!(Ulid::parse("0000000000000000000000000I").unwrap(), Ulid(1));
        assert_eq!(Ulid::parse("0000000000000000000000000L").unwrap(), Ulid(1));
    }

    #[test]
    fn parse_rejects_bad_input_without_panicking() {
        assert_eq!(Ulid::parse(""), Err(UlidError::WrongLength { actual: 0 }));
        assert_eq!(Ulid::parse("01ARYZ6S41"), Err(UlidError::WrongLength { actual: 10 }));
        // 'U' is not part of the Crockford alphabet.
        match Ulid::parse("0000000000000000000000000U") {
            Err(UlidError::InvalidChar { index, found }) => {
                assert_eq!(index, 25);
                assert_eq!(found, 'U');
            }
            other => panic!("expected InvalidChar, got {other:?}"),
        }
        // Leading char value >= 8 would overflow 128 bits.
        assert_eq!(Ulid::parse("80000000000000000000000000"), Err(UlidError::Overflow));
    }

    #[test]
    fn ordering_is_chronological_and_lexicographic() {
        let early = Ulid::from_parts(100, MAX_RANDOMNESS);
        let late = Ulid::from_parts(101, 0);
        assert!(early < late);
        // Lexicographic ordering of the text agrees with numeric ordering.
        assert!(early.encode() < late.encode());

        // Within the same timestamp, the counter determines the order.
        let a = Ulid::from_datetime_and_counter(50, 0);
        let b = Ulid::from_datetime_and_counter(50, 1);
        assert!(a < b);
        assert!(a.encode() < b.encode());

        let mut ids = vec![late, a, early, b];
        ids.sort();
        assert_eq!(ids, vec![a, b, early, late]);
    }

    #[test]
    fn from_str_and_conversions_work() {
        let id = Ulid::from_parts(7, 42);
        let text = id.to_string();
        assert_eq!(Ulid::from_str(&text).unwrap(), id);
        let raw: u128 = id.into();
        assert_eq!(Ulid::from(raw), id);
        assert_eq!(id.as_u128(), raw);
    }

    #[test]
    fn display_matches_encode() {
        let id = Ulid::from_parts(123456, 654321);
        assert_eq!(format!("{id}"), id.encode());
    }

    #[test]
    fn error_display_is_descriptive() {
        let e = UlidError::WrongLength { actual: 3 };
        assert!(e.to_string().contains("3"));
        let e = UlidError::InvalidChar { index: 1, found: 'U' };
        assert!(e.to_string().contains("'U'"));
    }
}

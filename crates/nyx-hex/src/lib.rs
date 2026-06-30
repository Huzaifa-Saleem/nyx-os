//! Strict, dependency-free hexadecimal encoding and decoding for Nyx OS.
//!
//! This crate provides a minimal, allocation-only hex codec built on pure `std`.
//! Encoding produces lowercase (or uppercase) ASCII hex; decoding is *strict*:
//! the input must have even length and contain only `[0-9a-fA-F]`. Any deviation
//! yields a descriptive [`HexError`] rather than a panic.
//!
//! # Example
//!
//! ```
//! use nyx_hex::{encode, encode_upper, decode};
//!
//! let bytes = [0xDE, 0xAD, 0xBE, 0xEF];
//! assert_eq!(encode(&bytes), "deadbeef");
//! assert_eq!(encode_upper(&bytes), "DEADBEEF");
//!
//! // Round-trip: decode accepts either case.
//! let decoded = decode("DeAdBeEf").unwrap();
//! assert_eq!(decoded, bytes);
//! ```

#![forbid(unsafe_code)]

use std::error::Error;
use std::fmt;

/// Errors that can occur while decoding a hexadecimal string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HexError {
    /// The input length was odd; hex strings must contain an even number of
    /// digits because every byte is encoded as exactly two characters.
    OddLength {
        /// The length of the offending input, in bytes.
        len: usize,
    },
    /// A character outside the `[0-9a-fA-F]` range was encountered.
    InvalidChar {
        /// The byte position (0-based) of the offending character.
        index: usize,
        /// The offending character.
        found: char,
    },
}

impl fmt::Display for HexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HexError::OddLength { len } => {
                write!(f, "hex input has odd length {len}; expected an even number of digits")
            }
            HexError::InvalidChar { index, found } => {
                write!(f, "invalid hex character {found:?} at index {index}")
            }
        }
    }
}

impl Error for HexError {}

const LOWER: &[u8; 16] = b"0123456789abcdef";
const UPPER: &[u8; 16] = b"0123456789ABCDEF";

/// Encodes a byte slice as a lowercase hexadecimal string.
///
/// The output is always exactly `2 * data.len()` ASCII characters.
///
/// # Example
///
/// ```
/// assert_eq!(nyx_hex::encode(&[0x0f, 0xa0]), "0fa0");
/// assert_eq!(nyx_hex::encode(&[]), "");
/// ```
pub fn encode(data: &[u8]) -> String {
    encode_with(data, LOWER)
}

/// Encodes a byte slice as an uppercase hexadecimal string.
///
/// The output is always exactly `2 * data.len()` ASCII characters.
///
/// # Example
///
/// ```
/// assert_eq!(nyx_hex::encode_upper(&[0x0f, 0xa0]), "0FA0");
/// ```
pub fn encode_upper(data: &[u8]) -> String {
    encode_with(data, UPPER)
}

fn encode_with(data: &[u8], alphabet: &[u8; 16]) -> String {
    let mut out = Vec::with_capacity(data.len() * 2);
    for &byte in data {
        out.push(alphabet[(byte >> 4) as usize]);
        out.push(alphabet[(byte & 0x0f) as usize]);
    }
    // Safe: every pushed byte comes from an ASCII alphabet, so `out` is valid UTF-8.
    String::from_utf8(out).unwrap_or_default()
}

/// Converts a single hex digit to its 4-bit value, or `None` if invalid.
fn digit_value(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

/// Decodes a hexadecimal string into bytes.
///
/// Decoding is strict: the input must have even length and contain only
/// characters in `[0-9a-fA-F]`. Whitespace and any other character are
/// rejected. Both lower- and uppercase digits are accepted.
///
/// # Errors
///
/// Returns [`HexError::OddLength`] if the input length is odd, or
/// [`HexError::InvalidChar`] if a non-hex character is found.
///
/// # Example
///
/// ```
/// use nyx_hex::{decode, HexError};
///
/// assert_eq!(decode("00ff").unwrap(), vec![0x00, 0xff]);
/// assert_eq!(decode("abc"), Err(HexError::OddLength { len: 3 }));
/// ```
pub fn decode(s: &str) -> Result<Vec<u8>, HexError> {
    let bytes = s.as_bytes();
    if !bytes.len().is_multiple_of(2) {
        return Err(HexError::OddLength { len: bytes.len() });
    }

    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.chunks_exact(2) {
        let hi = digit_value(pair[0]);
        let lo = digit_value(pair[1]);
        match (hi, lo) {
            (Some(h), Some(l)) => out.push((h << 4) | l),
            (None, _) => {
                // Compute the absolute index of the bad high nibble.
                let index = out.len() * 2;
                return Err(HexError::InvalidChar {
                    index,
                    found: pair[0] as char,
                });
            }
            (Some(_), None) => {
                let index = out.len() * 2 + 1;
                return Err(HexError::InvalidChar {
                    index,
                    found: pair[1] as char,
                });
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_lowercase_basic() {
        assert_eq!(encode(&[0xde, 0xad, 0xbe, 0xef]), "deadbeef");
        assert_eq!(encode(&[0x00, 0x01, 0x0f, 0xff]), "00010fff");
    }

    #[test]
    fn encode_uppercase_basic() {
        assert_eq!(encode_upper(&[0xde, 0xad, 0xbe, 0xef]), "DEADBEEF");
        assert_eq!(encode_upper(&[0xab, 0xcd]), "ABCD");
    }

    #[test]
    fn encode_empty_is_empty() {
        assert_eq!(encode(&[]), "");
        assert_eq!(encode_upper(&[]), "");
    }

    #[test]
    fn decode_basic_both_cases() {
        assert_eq!(decode("00010fff").unwrap(), vec![0x00, 0x01, 0x0f, 0xff]);
        // Mixed case should decode identically.
        assert_eq!(decode("DeAdBeEf").unwrap(), vec![0xde, 0xad, 0xbe, 0xef]);
    }

    #[test]
    fn decode_empty_is_empty() {
        assert_eq!(decode("").unwrap(), Vec::<u8>::new());
    }

    #[test]
    fn decode_odd_length_errors() {
        assert_eq!(decode("f"), Err(HexError::OddLength { len: 1 }));
        assert_eq!(decode("abc"), Err(HexError::OddLength { len: 3 }));
    }

    #[test]
    fn decode_invalid_char_errors() {
        // 'g' is not a hex digit; it is at index 2 (high nibble of byte 1).
        assert_eq!(
            decode("00g0"),
            Err(HexError::InvalidChar { index: 2, found: 'g' })
        );
        // Invalid low nibble at index 1.
        assert_eq!(
            decode("0z"),
            Err(HexError::InvalidChar { index: 1, found: 'z' })
        );
    }

    #[test]
    fn decode_rejects_whitespace() {
        // Strict decoder: whitespace is a normal invalid char, not stripped.
        assert_eq!(
            decode("de ad"),
            Err(HexError::OddLength { len: 5 })
        );
        assert_eq!(
            decode("de  "),
            Err(HexError::InvalidChar { index: 2, found: ' ' })
        );
    }

    #[test]
    fn round_trip_all_bytes() {
        let all: Vec<u8> = (0u16..=255).map(|b| b as u8).collect();
        let lower = encode(&all);
        let upper = encode_upper(&all);
        assert_eq!(decode(&lower).unwrap(), all);
        assert_eq!(decode(&upper).unwrap(), all);
        assert_eq!(lower.len(), 512);
    }

    #[test]
    fn error_display_is_descriptive() {
        let odd = HexError::OddLength { len: 3 };
        assert!(odd.to_string().contains("odd length 3"));
        let bad = HexError::InvalidChar { index: 2, found: 'g' };
        let msg = bad.to_string();
        assert!(msg.contains("index 2"));
        assert!(msg.contains('g'));
    }
}

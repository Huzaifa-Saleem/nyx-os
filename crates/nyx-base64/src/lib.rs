//! # nyx-base64
//!
//! A small, dependency-free Base64 codec for Nyx OS.
//!
//! Provides both the standard alphabet (RFC 4648 §4, with `=` padding) and the
//! URL- and filename-safe alphabet (RFC 4648 §5, emitted without padding).
//! Encoding is allocation-only and never fails; decoding is fallible and
//! rejects invalid characters, invalid lengths, and malformed padding without
//! ever panicking on runtime data.
//!
//! All logic is deterministic: no clocks, no randomness, no global state.
//!
//! ```
//! use nyx_base64::{encode, decode, encode_url, decode_url};
//!
//! // Standard alphabet, round-trips with padding.
//! assert_eq!(encode(b"Man"), "TWFu");
//! assert_eq!(decode("TWFu").unwrap(), b"Man");
//!
//! // URL-safe alphabet, no padding.
//! assert_eq!(encode_url(b"\xff\xff\xff"), "____");
//! assert_eq!(decode_url("____").unwrap(), vec![0xff, 0xff, 0xff]);
//! ```

#![forbid(unsafe_code)]

use std::fmt;

/// Standard Base64 alphabet (RFC 4648 §4).
const STANDARD: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// URL- and filename-safe Base64 alphabet (RFC 4648 §5).
const URL_SAFE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// The padding character used by the standard encoding.
const PAD: u8 = b'=';

/// Errors that can occur while decoding Base64 input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Base64Error {
    /// A byte that is not part of the active alphabet (and is not valid
    /// padding) was encountered at the given index.
    InvalidByte {
        /// Index into the input string where the bad byte was found.
        index: usize,
        /// The offending byte value.
        byte: u8,
    },
    /// The input has a length that cannot represent a valid Base64 group.
    ///
    /// For padded input this means the length is not a multiple of four; for
    /// unpadded input it means the trailing group held a single character,
    /// which never encodes any bytes.
    InvalidLength {
        /// The number of significant (non-padding) characters seen.
        len: usize,
    },
    /// A padding character appeared somewhere other than the valid tail of the
    /// final quantum.
    InvalidPadding {
        /// Index into the input string where the bad padding was found.
        index: usize,
    },
}

impl fmt::Display for Base64Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Base64Error::InvalidByte { index, byte } => {
                write!(f, "invalid base64 byte {:#04x} at index {}", byte, index)
            }
            Base64Error::InvalidLength { len } => {
                write!(f, "invalid base64 input length: {} significant characters", len)
            }
            Base64Error::InvalidPadding { index } => {
                write!(f, "invalid base64 padding at index {}", index)
            }
        }
    }
}

impl std::error::Error for Base64Error {}

/// Encodes bytes using the standard alphabet with `=` padding.
///
/// ```
/// assert_eq!(nyx_base64::encode(b"fo"), "Zm8=");
/// assert_eq!(nyx_base64::encode(b""), "");
/// ```
pub fn encode(input: &[u8]) -> String {
    encode_with(input, STANDARD, true)
}

/// Encodes bytes using the URL- and filename-safe alphabet, without padding.
///
/// ```
/// assert_eq!(nyx_base64::encode_url(b"fo"), "Zm8");
/// ```
pub fn encode_url(input: &[u8]) -> String {
    encode_with(input, URL_SAFE, false)
}

/// Decodes a standard-alphabet string. Padding is accepted but not required;
/// when present it must be well-formed.
///
/// ```
/// assert_eq!(nyx_base64::decode("TWFu").unwrap(), b"Man");
/// ```
pub fn decode(input: &str) -> Result<Vec<u8>, Base64Error> {
    decode_with(input, false)
}

/// Decodes a URL-safe-alphabet string. Padding is accepted but not required;
/// when present it must be well-formed.
///
/// ```
/// assert_eq!(nyx_base64::decode_url("Zm8").unwrap(), b"fo");
/// ```
pub fn decode_url(input: &str) -> Result<Vec<u8>, Base64Error> {
    decode_with(input, true)
}

/// Shared encoder. `pad` controls whether trailing `=` characters are emitted.
fn encode_with(input: &[u8], alphabet: &[u8; 64], pad: bool) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);

    let mut chunks = input.chunks_exact(3);
    for chunk in &mut chunks {
        let n = (chunk[0] as u32) << 16 | (chunk[1] as u32) << 8 | (chunk[2] as u32);
        out.push(alphabet[(n >> 18 & 0x3f) as usize] as char);
        out.push(alphabet[(n >> 12 & 0x3f) as usize] as char);
        out.push(alphabet[(n >> 6 & 0x3f) as usize] as char);
        out.push(alphabet[(n & 0x3f) as usize] as char);
    }

    let rem = chunks.remainder();
    match rem.len() {
        1 => {
            let n = (rem[0] as u32) << 16;
            out.push(alphabet[(n >> 18 & 0x3f) as usize] as char);
            out.push(alphabet[(n >> 12 & 0x3f) as usize] as char);
            if pad {
                out.push(PAD as char);
                out.push(PAD as char);
            }
        }
        2 => {
            let n = (rem[0] as u32) << 16 | (rem[1] as u32) << 8;
            out.push(alphabet[(n >> 18 & 0x3f) as usize] as char);
            out.push(alphabet[(n >> 12 & 0x3f) as usize] as char);
            out.push(alphabet[(n >> 6 & 0x3f) as usize] as char);
            if pad {
                out.push(PAD as char);
            }
        }
        _ => {}
    }

    out
}

/// Maps an alphabet byte to its 6-bit value, or `None` if it is not a member
/// of the requested alphabet.
fn value_of(byte: u8, url_safe: bool) -> Option<u8> {
    match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'+' if !url_safe => Some(62),
        b'/' if !url_safe => Some(63),
        b'-' if url_safe => Some(62),
        b'_' if url_safe => Some(63),
        _ => None,
    }
}

/// Shared decoder. Accepts optional, well-formed trailing padding regardless of
/// whether the chosen alphabet normally emits it.
fn decode_with(input: &str, url_safe: bool) -> Result<Vec<u8>, Base64Error> {
    let bytes = input.as_bytes();

    // Split off any trailing run of '=' and validate it. Padding may only
    // appear at the very end, and there may be at most two padding bytes.
    let mut sig_len = bytes.len();
    while sig_len > 0 && bytes[sig_len - 1] == PAD {
        sig_len -= 1;
    }

    // Any '=' before the trailing run is misplaced padding.
    if let Some(index) = bytes[..sig_len].iter().position(|&b| b == PAD) {
        return Err(Base64Error::InvalidPadding { index });
    }

    let pad_count = bytes.len() - sig_len;
    if pad_count > 2 {
        return Err(Base64Error::InvalidPadding { index: sig_len });
    }

    // A trailing group of exactly one significant character is impossible: it
    // carries fewer than 8 bits and cannot encode a byte.
    if sig_len % 4 == 1 {
        return Err(Base64Error::InvalidLength { len: sig_len });
    }

    // If padding is present, the total length must complete to a multiple of
    // four and the padding count must match the final group's shortfall.
    if pad_count > 0 {
        let group_rem = sig_len % 4;
        let expected_pad = if group_rem == 0 { 0 } else { 4 - group_rem };
        if expected_pad != pad_count {
            return Err(Base64Error::InvalidPadding { index: sig_len });
        }
    }

    let mut out = Vec::with_capacity(sig_len / 4 * 3 + 2);
    let mut acc: u32 = 0;
    let mut bits: u32 = 0;

    for (index, &byte) in bytes[..sig_len].iter().enumerate() {
        let value = match value_of(byte, url_safe) {
            Some(v) => v as u32,
            None => return Err(Base64Error::InvalidByte { index, byte }),
        };
        acc = acc << 6 | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits & 0xff) as u8);
        }
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc_test_vectors_standard() {
        assert_eq!(encode(b""), "");
        assert_eq!(encode(b"f"), "Zg==");
        assert_eq!(encode(b"fo"), "Zm8=");
        assert_eq!(encode(b"foo"), "Zm9v");
        assert_eq!(encode(b"foob"), "Zm9vYg==");
        assert_eq!(encode(b"fooba"), "Zm9vYmE=");
        assert_eq!(encode(b"foobar"), "Zm9vYmFy");
        assert_eq!(encode(b"Man"), "TWFu");
    }

    #[test]
    fn rfc_test_vectors_decode() {
        assert_eq!(decode("").unwrap(), b"");
        assert_eq!(decode("Zg==").unwrap(), b"f");
        assert_eq!(decode("Zm8=").unwrap(), b"fo");
        assert_eq!(decode("Zm9v").unwrap(), b"foo");
        assert_eq!(decode("Zm9vYg==").unwrap(), b"foob");
        assert_eq!(decode("Zm9vYmE=").unwrap(), b"fooba");
        assert_eq!(decode("Zm9vYmFy").unwrap(), b"foobar");
        assert_eq!(decode("TWFu").unwrap(), b"Man");
    }

    #[test]
    fn url_safe_alphabet_and_no_padding() {
        // 0xfb produces '+' / '/' positions that differ from URL-safe.
        let data = [0xfb, 0xff, 0xbf];
        assert_eq!(encode(&data), "+/+/");
        assert_eq!(encode_url(&data), "-_-_");
        // No padding emitted in URL-safe mode.
        assert_eq!(encode_url(b"f"), "Zg");
        assert_eq!(encode_url(b"fo"), "Zm8");
        assert_eq!(encode_url(b"foob"), "Zm9vYg");
    }

    #[test]
    fn round_trip_all_byte_values() {
        let data: Vec<u8> = (0..=255u8).collect();
        assert_eq!(decode(&encode(&data)).unwrap(), data);
        assert_eq!(decode_url(&encode_url(&data)).unwrap(), data);
    }

    #[test]
    fn decode_accepts_unpadded_standard() {
        // Standard decoder tolerates missing padding.
        assert_eq!(decode("Zg").unwrap(), b"f");
        assert_eq!(decode("Zm8").unwrap(), b"fo");
        // URL decoder tolerates present padding.
        assert_eq!(decode_url("Zg==").unwrap(), b"f");
    }

    #[test]
    fn rejects_invalid_characters() {
        // '*' is in neither alphabet.
        match decode("Zm*v") {
            Err(Base64Error::InvalidByte { index, byte }) => {
                assert_eq!(index, 2);
                assert_eq!(byte, b'*');
            }
            other => panic!("expected InvalidByte, got {:?}", other),
        }
        // URL-safe characters are invalid in the standard alphabet.
        assert!(matches!(decode("-_-_"), Err(Base64Error::InvalidByte { .. })));
        // Standard-only characters are invalid in the URL-safe alphabet.
        assert!(matches!(decode_url("+/+/"), Err(Base64Error::InvalidByte { .. })));
    }

    #[test]
    fn rejects_invalid_length() {
        // A lone trailing significant character cannot exist.
        assert_eq!(decode("Zm9vY"), Err(Base64Error::InvalidLength { len: 5 }));
        assert_eq!(decode_url("A"), Err(Base64Error::InvalidLength { len: 1 }));
    }

    #[test]
    fn rejects_malformed_padding() {
        // Padding in the middle.
        assert_eq!(decode("Zm=v"), Err(Base64Error::InvalidPadding { index: 2 }));
        // Too much padding.
        assert!(matches!(decode("Zg==="), Err(Base64Error::InvalidPadding { .. })));
        // Wrong amount of padding for the group size.
        assert!(matches!(decode("Zm8=="), Err(Base64Error::InvalidPadding { .. })));
        assert!(matches!(decode("Zg="), Err(Base64Error::InvalidPadding { .. })));
    }

    #[test]
    fn error_display_is_informative() {
        let e = Base64Error::InvalidByte { index: 2, byte: b'*' };
        assert!(e.to_string().contains("index 2"));
        let e = Base64Error::InvalidLength { len: 5 };
        assert!(e.to_string().contains('5'));
        let e = Base64Error::InvalidPadding { index: 3 };
        assert!(e.to_string().contains("padding"));
    }

    #[test]
    fn empty_and_single_group_edges() {
        assert_eq!(encode_url(b""), "");
        assert_eq!(decode_url("").unwrap(), b"");
        // Single full group decodes to three bytes.
        assert_eq!(decode("////").unwrap(), vec![0xff, 0xff, 0xff]);
        assert_eq!(decode_url("____").unwrap(), vec![0xff, 0xff, 0xff]);
    }
}

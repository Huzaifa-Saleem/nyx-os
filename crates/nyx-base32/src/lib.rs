//! Strict, dependency-free RFC 4648 Base32 encoding and decoding for Nyx OS.
//!
//! This crate implements the standard Base32 alphabet (`A`-`Z` followed by
//! `2`-`7`) exactly as specified in [RFC 4648]. Encoding groups the input into
//! 40-bit blocks (5 bytes) that map to 8 output characters, padding the final
//! partial block with `=` so the output length is always a multiple of 8.
//!
//! Decoding is permissive about *form* but strict about *correctness*: it is
//! case-insensitive, it accepts input with or without trailing `=` padding, and
//! it ignores ASCII whitespace between symbols. It rejects any character that is
//! not part of the alphabet, any structurally impossible symbol count, and any
//! block whose trailing bits are not zero (which would otherwise allow multiple
//! encodings of the same byte string). All failures return a descriptive
//! [`Base32Error`] instead of panicking.
//!
//! [RFC 4648]: https://datatracker.ietf.org/doc/html/rfc4648
//!
//! # Example
//!
//! ```
//! use nyx_base32::{encode, encode_unpadded, decode};
//!
//! assert_eq!(encode(b"foobar"), "MZXW6YTBOI======");
//! assert_eq!(encode_unpadded(b"foobar"), "MZXW6YTBOI");
//!
//! // Decoding is case-insensitive and tolerates missing padding.
//! assert_eq!(decode("mzxw6ytboi").unwrap(), b"foobar");
//! assert_eq!(decode("MZXW6YTBOI======").unwrap(), b"foobar");
//! ```

#![forbid(unsafe_code)]

use std::error::Error;
use std::fmt;

/// The standard RFC 4648 Base32 alphabet.
const ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

/// The padding character used to round encoded output up to a block boundary.
const PAD: u8 = b'=';

/// Errors that can occur while decoding a Base32 string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Base32Error {
    /// A character outside the Base32 alphabet (and not padding/whitespace) was
    /// encountered.
    InvalidChar {
        /// The byte position (0-based) of the offending character in the input.
        index: usize,
        /// The offending character.
        ch: char,
    },
    /// The number of significant (non-padding) symbols cannot correspond to any
    /// valid Base32 encoding. Within a final 8-symbol block, only 2, 4, 5, 7,
    /// or 8 significant symbols are meaningful.
    InvalidLength {
        /// The count of significant symbols in the offending final block.
        symbols: usize,
    },
    /// Padding (`=`) appeared somewhere other than the end of the input.
    MisplacedPadding {
        /// The byte position (0-based) of the misplaced padding character.
        index: usize,
    },
    /// The trailing bits of a partial block were non-zero. A canonical encoding
    /// always leaves these bits zero, so this indicates corrupted or
    /// non-canonical input.
    NonZeroTrailingBits,
}

impl fmt::Display for Base32Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Base32Error::InvalidChar { index, ch } => {
                write!(f, "invalid base32 character {:?} at index {}", ch, index)
            }
            Base32Error::InvalidLength { symbols } => {
                write!(f, "invalid base32 symbol count {} in final block", symbols)
            }
            Base32Error::MisplacedPadding { index } => {
                write!(f, "misplaced base32 padding at index {}", index)
            }
            Base32Error::NonZeroTrailingBits => {
                write!(f, "non-canonical base32 input: trailing bits were non-zero")
            }
        }
    }
}

impl Error for Base32Error {}

/// Encodes `input` as a padded RFC 4648 Base32 string.
///
/// The result length is always a multiple of 8; partial final blocks are
/// completed with `=` padding.
///
/// # Example
///
/// ```
/// assert_eq!(nyx_base32::encode(b"foo"), "MZXW6===");
/// ```
pub fn encode(input: &[u8]) -> String {
    encode_inner(input, true)
}

/// Encodes `input` as a Base32 string with no trailing `=` padding.
///
/// This is otherwise identical to [`encode`]; it simply omits the padding
/// characters, which is convenient for contexts (such as identifiers) where
/// `=` is undesirable. The output of this function round-trips through
/// [`decode`].
///
/// # Example
///
/// ```
/// assert_eq!(nyx_base32::encode_unpadded(b"foo"), "MZXW6");
/// ```
pub fn encode_unpadded(input: &[u8]) -> String {
    encode_inner(input, false)
}

/// Shared encoder used by both [`encode`] and [`encode_unpadded`].
fn encode_inner(input: &[u8], pad: bool) -> String {
    if input.is_empty() {
        return String::new();
    }

    // Each 5-byte chunk maps to 8 output characters.
    let full_blocks = input.len() / 5;
    let mut out = Vec::with_capacity((full_blocks + 1) * 8);

    for chunk in input.chunks(5) {
        // Pack up to 5 bytes into a single 40-bit accumulator, big-endian.
        let mut buf = [0u8; 5];
        buf[..chunk.len()].copy_from_slice(chunk);
        let acc: u64 = ((buf[0] as u64) << 32)
            | ((buf[1] as u64) << 24)
            | ((buf[2] as u64) << 16)
            | ((buf[3] as u64) << 8)
            | (buf[4] as u64);

        // Number of output symbols that carry real data for this chunk length.
        let significant = match chunk.len() {
            1 => 2,
            2 => 4,
            3 => 5,
            4 => 7,
            _ => 8,
        };

        for i in 0..8 {
            if i < significant {
                let shift = 35 - i * 5;
                let idx = ((acc >> shift) & 0x1f) as usize;
                out.push(ALPHABET[idx]);
            } else if pad {
                out.push(PAD);
            }
        }
    }

    // Every byte pushed is a printable ASCII character from the alphabet or '='.
    String::from_utf8(out).unwrap_or_default()
}

/// Decodes a Base32 string into the original bytes.
///
/// Decoding is case-insensitive, tolerates input with or without trailing `=`
/// padding, and ignores ASCII whitespace between symbols. It rejects:
///
/// * characters outside the Base32 alphabet (see [`Base32Error::InvalidChar`]),
/// * padding that does not sit at the end (see [`Base32Error::MisplacedPadding`]),
/// * symbol counts that no valid encoding could produce
///   (see [`Base32Error::InvalidLength`]), and
/// * non-canonical trailing bits (see [`Base32Error::NonZeroTrailingBits`]).
///
/// # Example
///
/// ```
/// assert_eq!(nyx_base32::decode("MZXW6===").unwrap(), b"foo");
/// assert_eq!(nyx_base32::decode("mzxw6").unwrap(), b"foo");
/// ```
pub fn decode(input: &str) -> Result<Vec<u8>, Base32Error> {
    // Collect significant 5-bit values, tracking original indices for errors.
    // Padding and ASCII whitespace are skipped here; padding placement and the
    // final symbol count are validated afterwards.
    let bytes = input.as_bytes();
    let mut values: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut seen_padding = false;

    for (index, &b) in bytes.iter().enumerate() {
        if b == PAD {
            // Once padding starts, only padding/whitespace may follow.
            seen_padding = true;
            continue;
        }
        if b.is_ascii_whitespace() {
            continue;
        }
        if seen_padding {
            return Err(Base32Error::MisplacedPadding { index });
        }
        match decode_symbol(b) {
            Some(v) => values.push(v),
            None => {
                return Err(Base32Error::InvalidChar {
                    index,
                    ch: b as char,
                })
            }
        }
    }

    if values.is_empty() {
        return Ok(Vec::new());
    }

    // Decode 8-symbol blocks into 5-byte groups. The final block may be short.
    let mut out = Vec::with_capacity(values.len() * 5 / 8);
    for block in values.chunks(8) {
        decode_block(block, &mut out)?;
    }
    Ok(out)
}

/// Decodes one block of 1..=8 Base32 symbols into 0..=5 output bytes.
fn decode_block(block: &[u8], out: &mut Vec<u8>) -> Result<(), Base32Error> {
    let symbols = block.len();
    // The number of whole bytes a given count of significant symbols yields.
    // Counts of 1, 3, and 6 are impossible (a fractional/illegal split).
    let nbytes = match symbols {
        8 => 5,
        7 => 4,
        5 => 3,
        4 => 2,
        2 => 1,
        _ => return Err(Base32Error::InvalidLength { symbols }),
    };

    // Pack the (up to) 8 symbols into a 40-bit big-endian accumulator.
    let mut acc: u64 = 0;
    for (i, &v) in block.iter().enumerate() {
        acc |= (v as u64) << (35 - i * 5);
    }

    // Any bits below the bytes we emit must be zero in a canonical encoding.
    let used_bits = nbytes * 8;
    let trailing = 40 - used_bits;
    if trailing > 0 && (acc & ((1u64 << trailing) - 1)) != 0 {
        return Err(Base32Error::NonZeroTrailingBits);
    }

    for i in 0..nbytes {
        let shift = 32 - i * 8;
        out.push(((acc >> shift) & 0xff) as u8);
    }
    Ok(())
}

/// Maps a single ASCII byte to its 5-bit Base32 value, case-insensitively.
///
/// Returns `None` for any byte outside the alphabet.
fn decode_symbol(b: u8) -> Option<u8> {
    match b {
        b'A'..=b'Z' => Some(b - b'A'),
        b'a'..=b'z' => Some(b - b'a'),
        b'2'..=b'7' => Some(b - b'2' + 26),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The canonical RFC 4648 Section 10 test vectors.
    const VECTORS: &[(&[u8], &str)] = &[
        (b"", ""),
        (b"f", "MY======"),
        (b"fo", "MZXQ===="),
        (b"foo", "MZXW6==="),
        (b"foob", "MZXW6YQ="),
        (b"fooba", "MZXW6YTB"),
        (b"foobar", "MZXW6YTBOI======"),
    ];

    #[test]
    fn encodes_rfc4648_vectors() {
        for (input, expected) in VECTORS {
            assert_eq!(&encode(input), expected, "encode({:?})", input);
        }
    }

    #[test]
    fn decodes_rfc4648_vectors() {
        for (expected, encoded) in VECTORS {
            assert_eq!(&decode(encoded).unwrap(), expected, "decode({:?})", encoded);
        }
    }

    #[test]
    fn encode_unpadded_strips_equals() {
        assert_eq!(encode_unpadded(b""), "");
        assert_eq!(encode_unpadded(b"f"), "MY");
        assert_eq!(encode_unpadded(b"fo"), "MZXQ");
        assert_eq!(encode_unpadded(b"foo"), "MZXW6");
        assert_eq!(encode_unpadded(b"foobar"), "MZXW6YTBOI");
    }

    #[test]
    fn round_trips_arbitrary_lengths() {
        // Cover every residue class modulo 5 (block boundaries) and beyond.
        for len in 0..40usize {
            let data: Vec<u8> = (0..len).map(|i| (i as u8).wrapping_mul(37)).collect();
            let padded = encode(&data);
            let unpadded = encode_unpadded(&data);
            assert_eq!(decode(&padded).unwrap(), data, "padded len {}", len);
            assert_eq!(decode(&unpadded).unwrap(), data, "unpadded len {}", len);
        }
    }

    #[test]
    fn decode_is_case_insensitive() {
        assert_eq!(decode("mzxw6ytboi").unwrap(), b"foobar");
        assert_eq!(decode("MzXw6YtBoI").unwrap(), b"foobar");
        assert_eq!(decode("MZXW6YTBOI").unwrap(), b"foobar");
    }

    #[test]
    fn decode_tolerates_missing_and_present_padding() {
        assert_eq!(decode("MY======").unwrap(), b"f");
        assert_eq!(decode("MY").unwrap(), b"f");
        assert_eq!(decode("MZXW6===").unwrap(), b"foo");
        assert_eq!(decode("MZXW6").unwrap(), b"foo");
    }

    #[test]
    fn decode_ignores_whitespace() {
        assert_eq!(decode("MZXW 6YTB OI==\n==  ==").unwrap(), b"foobar");
        assert_eq!(decode("  MY  ").unwrap(), b"f");
    }

    #[test]
    fn decode_rejects_invalid_chars() {
        // '0', '1', '8', '9' are not in the Base32 alphabet.
        match decode("MZX0") {
            Err(Base32Error::InvalidChar { index, ch }) => {
                assert_eq!(index, 3);
                assert_eq!(ch, '0');
            }
            other => panic!("expected InvalidChar, got {:?}", other),
        }
        assert!(matches!(
            decode("!"),
            Err(Base32Error::InvalidChar { index: 0, ch: '!' })
        ));
    }

    #[test]
    fn decode_rejects_misplaced_padding() {
        match decode("MY==A===") {
            Err(Base32Error::MisplacedPadding { index }) => assert_eq!(index, 4),
            other => panic!("expected MisplacedPadding, got {:?}", other),
        }
    }

    #[test]
    fn decode_rejects_impossible_symbol_counts() {
        // A single trailing symbol can never be a valid block.
        assert_eq!(
            decode("MZXW6YTBO"),
            Err(Base32Error::InvalidLength { symbols: 1 })
        );
        // Three trailing symbols are also impossible.
        assert_eq!(
            decode("MZX"),
            Err(Base32Error::InvalidLength { symbols: 3 })
        );
    }

    #[test]
    fn decode_rejects_non_canonical_trailing_bits() {
        // "MY======" decodes 'f'; the canonical second symbol is 'Y' (24).
        // Replacing it with 'Z' (25) sets a trailing bit that must be zero.
        assert_eq!(decode("MZ======"), Err(Base32Error::NonZeroTrailingBits));
    }

    #[test]
    fn empty_input_round_trips() {
        assert_eq!(encode(b""), "");
        assert_eq!(encode_unpadded(b""), "");
        assert_eq!(decode("").unwrap(), Vec::<u8>::new());
        assert_eq!(decode("====").unwrap(), Vec::<u8>::new());
    }

    #[test]
    fn handles_full_byte_range() {
        let all: Vec<u8> = (0..=255u8).collect();
        let encoded = encode(&all);
        assert_eq!(decode(&encoded).unwrap(), all);
    }

    #[test]
    fn error_display_is_descriptive() {
        let e = Base32Error::InvalidChar { index: 2, ch: '0' };
        assert!(e.to_string().contains("index 2"));
        let e = Base32Error::NonZeroTrailingBits;
        assert!(e.to_string().contains("non-canonical"));
    }
}

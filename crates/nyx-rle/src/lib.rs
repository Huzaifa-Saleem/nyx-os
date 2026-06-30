//! Byte-oriented run-length encoding (RLE) for Nyx OS.
//!
//! This crate implements a small, well-defined run-length encoding scheme over
//! arbitrary byte slices. The output is a sequence of *packets*, each introduced
//! by a single **control byte**:
//!
//! - If the high bit (`0x80`) is set, the packet is a **run**: the low 7 bits
//!   hold a count `1..=127`, and the next single byte is repeated `count` times.
//! - If the high bit is clear, the packet is a **literal**: the value is a count
//!   `1..=127`, and the next `count` bytes are copied verbatim.
//!
//! A control byte of `0x00` (a literal of length zero) is never produced by the
//! encoder and is rejected by the decoder, keeping the format unambiguous.
//!
//! The scheme round-trips *any* input and never expands it by more than roughly
//! one byte per 127 input bytes (a literal run carries one control byte per 127
//! data bytes), so worst-case growth is bounded and small.
//!
//! All logic is pure and deterministic: it depends only on its inputs, performs
//! no I/O, and uses no clocks or randomness.
//!
//! # Example
//!
//! ```
//! use nyx_rle::{encode, decode};
//!
//! let data = b"aaaaabbbcxyz";
//! let packed = encode(data);
//! let restored = decode(&packed).expect("valid encoding round-trips");
//! assert_eq!(restored, data);
//! ```

#![forbid(unsafe_code)]

use std::error::Error;
use std::fmt;

/// The largest count that fits in the 7-bit count field of a control byte.
const MAX_COUNT: usize = 127;

/// Bit flag in a control byte marking the packet as a repeated run.
const RUN_FLAG: u8 = 0x80;

/// Mask extracting the 7-bit count from a control byte.
const COUNT_MASK: u8 = 0x7f;

/// Errors that can occur while decoding a run-length-encoded byte stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RleError {
    /// A control byte declared a literal or run of length zero, which the
    /// encoder never emits and the format forbids. The field is the byte
    /// offset of the offending control byte.
    ZeroLengthPacket { offset: usize },
    /// The stream ended before a packet's declared payload was fully present.
    /// `offset` is where the truncated packet began, `expected` is the number
    /// of payload bytes required, and `available` is how many remained.
    UnexpectedEof {
        offset: usize,
        expected: usize,
        available: usize,
    },
}

impl fmt::Display for RleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RleError::ZeroLengthPacket { offset } => {
                write!(f, "zero-length packet at offset {offset}")
            }
            RleError::UnexpectedEof {
                offset,
                expected,
                available,
            } => write!(
                f,
                "unexpected end of input for packet at offset {offset}: \
                 expected {expected} payload byte(s), found {available}"
            ),
        }
    }
}

impl Error for RleError {}

/// Encodes a byte slice using run-length encoding.
///
/// Maximal runs of an identical byte (length `2..=127`, or longer split across
/// multiple packets) become compact run packets; everything else is emitted as
/// literal packets. The result always decodes back to the original input.
///
/// An empty input produces an empty output.
///
/// # Example
///
/// ```
/// use nyx_rle::{encode, decode};
///
/// let v = encode(&[7, 7, 7, 7]);
/// assert_eq!(decode(&v).unwrap(), vec![7, 7, 7, 7]);
/// ```
pub fn encode(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0;
    let len = input.len();

    while i < len {
        let byte = input[i];

        // Measure the length of the run of identical bytes starting at `i`.
        let mut run_len = 1;
        while i + run_len < len && input[i + run_len] == byte && run_len < MAX_COUNT {
            run_len += 1;
        }

        if run_len >= 2 {
            // Worthwhile to encode as a run packet.
            out.push(RUN_FLAG | (run_len as u8));
            out.push(byte);
            i += run_len;
        } else {
            // Accumulate a literal span: consume single bytes until we reach a
            // point where a run of >= 2 begins, or we hit the literal cap.
            let lit_start = i;
            let mut lit_len = 0;
            while i < len && lit_len < MAX_COUNT {
                // Look ahead: if the byte at `i` begins a run of >= 2 identical
                // bytes, stop the literal so the run can be encoded compactly.
                if i + 1 < len && input[i + 1] == input[i] {
                    break;
                }
                i += 1;
                lit_len += 1;
            }

            out.push(lit_len as u8);
            out.extend_from_slice(&input[lit_start..lit_start + lit_len]);
        }
    }

    out
}

/// Decodes a run-length-encoded byte stream produced by [`encode`].
///
/// Returns the reconstructed bytes, or an [`RleError`] if the stream is
/// malformed (a zero-length packet or a truncated payload).
///
/// An empty input decodes to an empty output.
///
/// # Example
///
/// ```
/// use nyx_rle::{decode, RleError};
///
/// // A run packet (0x80 | 3) repeating 0xAB three times.
/// assert_eq!(decode(&[0x83, 0xAB]).unwrap(), vec![0xAB, 0xAB, 0xAB]);
///
/// // A control byte of 0 is invalid.
/// assert_eq!(decode(&[0x00]), Err(RleError::ZeroLengthPacket { offset: 0 }));
/// ```
pub fn decode(input: &[u8]) -> Result<Vec<u8>, RleError> {
    let mut out = Vec::new();
    let mut i = 0;
    let len = input.len();

    while i < len {
        let control = input[i];
        let offset = i;
        let count = (control & COUNT_MASK) as usize;
        i += 1;

        if count == 0 {
            return Err(RleError::ZeroLengthPacket { offset });
        }

        if control & RUN_FLAG != 0 {
            // Run packet: one payload byte repeated `count` times.
            let available = len - i;
            if available < 1 {
                return Err(RleError::UnexpectedEof {
                    offset,
                    expected: 1,
                    available,
                });
            }
            let value = input[i];
            i += 1;
            out.resize(out.len() + count, value);
        } else {
            // Literal packet: `count` payload bytes copied verbatim.
            let available = len - i;
            if available < count {
                return Err(RleError::UnexpectedEof {
                    offset,
                    expected: count,
                    available,
                });
            }
            out.extend_from_slice(&input[i..i + count]);
            i += count;
        }
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Helper: assert that `data` survives an encode/decode round trip.
    fn assert_round_trip(data: &[u8]) {
        let encoded = encode(data);
        let decoded = decode(&encoded).expect("round trip should decode");
        assert_eq!(decoded, data, "round trip mismatch for {data:?}");
    }

    #[test]
    fn round_trip_empty() {
        assert_eq!(encode(&[]), Vec::<u8>::new());
        assert_round_trip(&[]);
    }

    #[test]
    fn round_trip_all_same() {
        assert_round_trip(&[9u8; 1]);
        assert_round_trip(&[9u8; 2]);
        assert_round_trip(&[42u8; 300]);
    }

    #[test]
    fn round_trip_all_distinct() {
        let data: Vec<u8> = (0..=255u8).collect();
        assert_round_trip(&data);
    }

    #[test]
    fn round_trip_mixed() {
        let data = b"aaaaabbbcxyz\0\0\0\0qqqqqqqqq";
        assert_round_trip(data);
    }

    #[test]
    fn round_trip_single_byte() {
        for b in [0u8, 1, 127, 128, 255] {
            assert_round_trip(&[b]);
        }
    }

    #[test]
    fn run_is_compact() {
        // 200 identical bytes should compress well below the input length.
        let data = vec![7u8; 200];
        let encoded = encode(&data);
        assert!(
            encoded.len() < data.len(),
            "expected compression, got {} bytes from {}",
            encoded.len(),
            data.len()
        );
        // 200 = 127 + 73 -> two run packets of 2 bytes each.
        assert_eq!(encoded, vec![0xFF, 7, 0x80 | 73, 7]);
    }

    #[test]
    fn run_split_at_max_count() {
        // A run longer than 127 must be split into multiple run packets.
        let data = vec![5u8; 130];
        let encoded = encode(&data);
        assert_eq!(encoded, vec![0xFF, 5, 0x80 | 3, 5]);
        assert_round_trip(&data);
    }

    #[test]
    fn literal_does_not_expand_much() {
        // 127 distinct bytes -> one control byte + 127 data bytes.
        let data: Vec<u8> = (0..127u8).collect();
        let encoded = encode(&data);
        assert_eq!(encoded.len(), data.len() + 1);
        assert_eq!(encoded[0], 127);
        assert_round_trip(&data);
    }

    #[test]
    fn literal_splits_beyond_max_count() {
        // 250 distinct-ish bytes (strictly increasing, no runs) need two
        // literal packets: 127 + 123, each with its own control byte.
        let data: Vec<u8> = (0..250u8).collect();
        let encoded = encode(&data);
        assert_eq!(encoded[0], 127);
        assert_eq!(encoded[128], 123);
        assert_round_trip(&data);
    }

    #[test]
    fn decode_known_vectors() {
        // Literal of length 3.
        assert_eq!(decode(&[3, 1, 2, 3]).unwrap(), vec![1, 2, 3]);
        // Run of length 4.
        assert_eq!(decode(&[0x80 | 4, 9]).unwrap(), vec![9, 9, 9, 9]);
        // Two packets back to back.
        assert_eq!(
            decode(&[0x80 | 2, 0xAA, 2, 1, 2]).unwrap(),
            vec![0xAA, 0xAA, 1, 2]
        );
    }

    #[test]
    fn decode_rejects_zero_length_packet() {
        assert_eq!(
            decode(&[0x00]),
            Err(RleError::ZeroLengthPacket { offset: 0 })
        );
        // Also when the zero appears after a valid packet.
        assert_eq!(
            decode(&[2, 1, 2, 0x00]),
            Err(RleError::ZeroLengthPacket { offset: 3 })
        );
    }

    #[test]
    fn decode_rejects_truncated_run() {
        // Run packet promises a payload byte that is missing.
        assert_eq!(
            decode(&[0x80 | 3]),
            Err(RleError::UnexpectedEof {
                offset: 0,
                expected: 1,
                available: 0,
            })
        );
    }

    #[test]
    fn decode_rejects_truncated_literal() {
        // Literal packet promises 5 bytes but only 2 follow.
        assert_eq!(
            decode(&[5, 1, 2]),
            Err(RleError::UnexpectedEof {
                offset: 0,
                expected: 5,
                available: 2,
            })
        );
    }

    #[test]
    fn error_display_is_informative() {
        let e = RleError::ZeroLengthPacket { offset: 4 };
        assert!(e.to_string().contains("offset 4"));
        let e = RleError::UnexpectedEof {
            offset: 0,
            expected: 5,
            available: 2,
        };
        let s = e.to_string();
        assert!(s.contains("expected 5"));
        assert!(s.contains('2'));
    }

    #[test]
    fn alternating_pattern_round_trips() {
        // Alternating bytes form no runs of >= 2; pure literals.
        let data: Vec<u8> = (0..400).map(|n| (n % 2) as u8).collect();
        assert_round_trip(&data);
    }

    #[test]
    fn expansion_bound_holds() {
        // Worst case (no runs) must never exceed input + ceil(len/127) bytes.
        for len in [1usize, 126, 127, 128, 254, 1000] {
            let data: Vec<u8> = (0..len).map(|n| (n % 251) as u8).collect();
            let encoded = encode(&data);
            let max_overhead = len.div_ceil(MAX_COUNT);
            assert!(
                encoded.len() <= len + max_overhead,
                "len {len}: encoded {} exceeds bound {}",
                encoded.len(),
                len + max_overhead
            );
            assert_round_trip(&data);
        }
    }
}

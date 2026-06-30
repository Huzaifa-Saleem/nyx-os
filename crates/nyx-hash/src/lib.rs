//! `nyx-hash` — a tiny, dependency-free collection of hash functions for Nyx OS.
//!
//! This crate offers a handful of fast non-cryptographic hashes
//! ([`crc32`], [`fnv1a32`], [`fnv1a64`], [`djb2`]) and one correct cryptographic
//! hash, [`SHA-256`](sha256). Everything is implemented in pure `std` with **zero
//! external dependencies**, is fully deterministic, and never panics on runtime
//! input.
//!
//! The SHA-256 implementation also exposes a streaming [`Sha256`] type so large
//! inputs can be hashed incrementally via [`Sha256::update`] / [`Sha256::finalize`].
//!
//! # Example
//!
//! ```
//! use nyx_hash::{crc32, fnv1a64, sha256_hex};
//!
//! // Non-cryptographic checksums.
//! assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
//! assert_eq!(fnv1a64(b""), 0xCBF2_9CE4_8422_2325);
//!
//! // Cryptographic digest, rendered as lowercase hex.
//! assert_eq!(
//!     sha256_hex(b"abc"),
//!     "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
//! );
//! ```

#![forbid(unsafe_code)]

// ---------------------------------------------------------------------------
// CRC-32 (IEEE 802.3 / zlib polynomial, reflected)
// ---------------------------------------------------------------------------

/// Computes the IEEE CRC-32 checksum of `data`.
///
/// This uses the reflected polynomial `0xEDB88320` (the same variant used by
/// zlib, gzip and PNG). The lookup table is generated on first use and cached.
///
/// # Example
///
/// ```
/// assert_eq!(nyx_hash::crc32(b"123456789"), 0xCBF4_3926);
/// assert_eq!(nyx_hash::crc32(b""), 0);
/// ```
pub fn crc32(data: &[u8]) -> u32 {
    let table = crc32_table();
    let mut crc: u32 = 0xFFFF_FFFF;
    for &byte in data {
        let idx = ((crc ^ byte as u32) & 0xFF) as usize;
        crc = (crc >> 8) ^ table[idx];
    }
    crc ^ 0xFFFF_FFFF
}

/// Builds the 256-entry CRC-32 lookup table for the reflected `0xEDB88320`
/// polynomial. Computed once and memoized for the lifetime of the process.
fn crc32_table() -> &'static [u32; 256] {
    use std::sync::OnceLock;
    static TABLE: OnceLock<[u32; 256]> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = [0u32; 256];
        let mut i = 0usize;
        while i < 256 {
            let mut crc = i as u32;
            let mut j = 0;
            while j < 8 {
                if crc & 1 == 1 {
                    crc = (crc >> 1) ^ 0xEDB8_8320;
                } else {
                    crc >>= 1;
                }
                j += 1;
            }
            table[i] = crc;
            i += 1;
        }
        table
    })
}

// ---------------------------------------------------------------------------
// FNV-1a (32 / 64 bit)
// ---------------------------------------------------------------------------

const FNV32_OFFSET: u32 = 0x811C_9DC5;
const FNV32_PRIME: u32 = 0x0100_0193;
const FNV64_OFFSET: u64 = 0xCBF2_9CE4_8422_2325;
const FNV64_PRIME: u64 = 0x0000_0100_0000_01B3;

/// Computes the 32-bit FNV-1a hash of `data`.
///
/// # Example
///
/// ```
/// assert_eq!(nyx_hash::fnv1a32(b""), 0x811C_9DC5);
/// ```
pub fn fnv1a32(data: &[u8]) -> u32 {
    let mut hash = FNV32_OFFSET;
    for &byte in data {
        hash ^= byte as u32;
        hash = hash.wrapping_mul(FNV32_PRIME);
    }
    hash
}

/// Computes the 64-bit FNV-1a hash of `data`.
///
/// # Example
///
/// ```
/// assert_eq!(nyx_hash::fnv1a64(b""), 0xCBF2_9CE4_8422_2325);
/// ```
pub fn fnv1a64(data: &[u8]) -> u64 {
    let mut hash = FNV64_OFFSET;
    for &byte in data {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(FNV64_PRIME);
    }
    hash
}

// ---------------------------------------------------------------------------
// DJB2
// ---------------------------------------------------------------------------

/// Computes the DJB2 hash of `data` (Dan Bernstein's `hash * 33 + c`).
///
/// The classic seed `5381` is used and arithmetic wraps on overflow.
///
/// # Example
///
/// ```
/// // Empty input returns the seed unchanged.
/// assert_eq!(nyx_hash::djb2(b""), 5381);
/// ```
pub fn djb2(data: &[u8]) -> u64 {
    let mut hash: u64 = 5381;
    for &byte in data {
        // hash * 33 + byte, computed as (hash << 5) + hash + byte.
        hash = (hash << 5)
            .wrapping_add(hash)
            .wrapping_add(byte as u64);
    }
    hash
}

// ---------------------------------------------------------------------------
// SHA-256 (FIPS 180-4)
// ---------------------------------------------------------------------------

/// SHA-256 round constants (first 32 bits of the fractional parts of the cube
/// roots of the first 64 primes).
const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// SHA-256 initial hash values (first 32 bits of the fractional parts of the
/// square roots of the first 8 primes).
const SHA256_H0: [u32; 8] = [
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
];

/// A streaming SHA-256 hasher (FIPS 180-4).
///
/// Feed data with [`Sha256::update`] (any number of times) and obtain the
/// 32-byte digest with [`Sha256::finalize`]. For one-shot hashing prefer the
/// free [`sha256`] / [`sha256_hex`] helpers.
///
/// # Example
///
/// ```
/// use nyx_hash::Sha256;
///
/// let mut hasher = Sha256::new();
/// hasher.update(b"ab");
/// hasher.update(b"c");
/// assert_eq!(hasher.finalize(), nyx_hash::sha256(b"abc"));
/// ```
#[derive(Clone)]
pub struct Sha256 {
    /// Running intermediate hash state (eight 32-bit words).
    state: [u32; 8],
    /// Pending bytes not yet absorbed into a full 64-byte block.
    buffer: [u8; 64],
    /// Number of valid bytes currently in `buffer`.
    buffer_len: usize,
    /// Total number of message bytes processed so far.
    total_len: u64,
}

impl Default for Sha256 {
    fn default() -> Self {
        Self::new()
    }
}

impl Sha256 {
    /// Creates a fresh hasher initialized with the SHA-256 IV.
    pub fn new() -> Self {
        Sha256 {
            state: SHA256_H0,
            buffer: [0u8; 64],
            buffer_len: 0,
            total_len: 0,
        }
    }

    /// Absorbs `data` into the running digest. May be called repeatedly.
    pub fn update(&mut self, data: &[u8]) {
        self.total_len = self.total_len.wrapping_add(data.len() as u64);
        let mut data = data;

        // Top up a partially filled buffer first.
        if self.buffer_len > 0 {
            let need = 64 - self.buffer_len;
            let take = need.min(data.len());
            self.buffer[self.buffer_len..self.buffer_len + take]
                .copy_from_slice(&data[..take]);
            self.buffer_len += take;
            data = &data[take..];
            if self.buffer_len == 64 {
                let block = self.buffer;
                compress(&mut self.state, &block);
                self.buffer_len = 0;
            }
        }

        // Process as many full 64-byte blocks straight from `data`.
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            compress(&mut self.state, &block);
            data = &data[64..];
        }

        // Stash the remaining tail.
        if !data.is_empty() {
            self.buffer[..data.len()].copy_from_slice(data);
            self.buffer_len = data.len();
        }
    }

    /// Consumes the hasher, applies the length padding, and returns the
    /// final 32-byte digest.
    pub fn finalize(mut self) -> [u8; 32] {
        // Message length in bits, captured before padding is appended.
        let bit_len = self.total_len.wrapping_mul(8);

        // Append the mandatory 0x80 byte, then zero-pad so the final block
        // leaves room for the 64-bit length.
        let mut pad = [0u8; 72];
        pad[0] = 0x80;
        // After 0x80, we need the message length (mod 64) to reach 56.
        let rem = (self.total_len % 64) as usize;
        let pad_len = if rem < 56 { 56 - rem } else { 120 - rem };
        self.update(&pad[..pad_len]);

        // Append the 64-bit big-endian bit length.
        self.update(&bit_len.to_be_bytes());

        debug_assert_eq!(self.buffer_len, 0);

        // Serialize the state as big-endian bytes.
        let mut out = [0u8; 32];
        for (i, word) in self.state.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
        }
        out
    }
}

/// Processes one 512-bit message block, updating `state` in place.
fn compress(state: &mut [u32; 8], block: &[u8; 64]) {
    // Prepare the message schedule.
    let mut w = [0u32; 64];
    for i in 0..16 {
        w[i] = u32::from_be_bytes([
            block[i * 4],
            block[i * 4 + 1],
            block[i * 4 + 2],
            block[i * 4 + 3],
        ]);
    }
    for i in 16..64 {
        let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
        let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16]
            .wrapping_add(s0)
            .wrapping_add(w[i - 7])
            .wrapping_add(s1);
    }

    let mut a = state[0];
    let mut b = state[1];
    let mut c = state[2];
    let mut d = state[3];
    let mut e = state[4];
    let mut f = state[5];
    let mut g = state[6];
    let mut h = state[7];

    for i in 0..64 {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ ((!e) & g);
        let temp1 = h
            .wrapping_add(s1)
            .wrapping_add(ch)
            .wrapping_add(SHA256_K[i])
            .wrapping_add(w[i]);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let temp2 = s0.wrapping_add(maj);

        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(temp1);
        d = c;
        c = b;
        b = a;
        a = temp1.wrapping_add(temp2);
    }

    state[0] = state[0].wrapping_add(a);
    state[1] = state[1].wrapping_add(b);
    state[2] = state[2].wrapping_add(c);
    state[3] = state[3].wrapping_add(d);
    state[4] = state[4].wrapping_add(e);
    state[5] = state[5].wrapping_add(f);
    state[6] = state[6].wrapping_add(g);
    state[7] = state[7].wrapping_add(h);
}

/// Computes the SHA-256 digest of `data` and returns the raw 32 bytes.
///
/// # Example
///
/// ```
/// let digest = nyx_hash::sha256(b"");
/// assert_eq!(digest[0], 0xe3);
/// assert_eq!(digest[31], 0x55);
/// ```
pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hasher.finalize()
}

/// Computes the SHA-256 digest of `data` and returns it as a 64-character
/// lowercase hexadecimal string.
///
/// # Example
///
/// ```
/// assert_eq!(
///     nyx_hash::sha256_hex(b"abc"),
///     "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
/// );
/// ```
pub fn sha256_hex(data: &[u8]) -> String {
    to_hex(&sha256(data))
}

/// Renders a byte slice as a lowercase hex string.
fn to_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0F) as usize] as char);
    }
    out
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc32_known_vectors() {
        // "123456789" is the canonical CRC check value.
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b""), 0x0000_0000);
        assert_eq!(crc32(b"The quick brown fox jumps over the lazy dog"), 0x414F_A339);
    }

    #[test]
    fn crc32_is_deterministic() {
        let data = b"nyx-os deterministic check";
        assert_eq!(crc32(data), crc32(data));
    }

    #[test]
    fn fnv1a32_known_vectors() {
        assert_eq!(fnv1a32(b""), 0x811C_9DC5);
        assert_eq!(fnv1a32(b"a"), 0xE40C_292C);
        assert_eq!(fnv1a32(b"foobar"), 0xBF9C_F968);
    }

    #[test]
    fn fnv1a64_known_vectors() {
        assert_eq!(fnv1a64(b""), 0xCBF2_9CE4_8422_2325);
        assert_eq!(fnv1a64(b"a"), 0xAF63_DC4C_8601_EC8C);
        assert_eq!(fnv1a64(b"foobar"), 0x8594_4171_F739_67E8);
    }

    #[test]
    fn djb2_basic() {
        assert_eq!(djb2(b""), 5381);
        // hash("a") = 5381 * 33 + 97 = 177670.
        assert_eq!(djb2(b"a"), 177_670);
        // Distinct inputs should (here) produce distinct outputs.
        assert_ne!(djb2(b"hello"), djb2(b"world"));
    }

    #[test]
    fn sha256_empty_vector() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn sha256_abc_vector() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn sha256_nist_56_byte_vector() {
        // The classic 56-character NIST multi-block test vector.
        let msg = b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
        assert_eq!(msg.len(), 56);
        assert_eq!(
            sha256_hex(msg),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn sha256_long_input_multiblock() {
        // One million 'a' characters -> well-known NIST long vector.
        let data = vec![b'a'; 1_000_000];
        assert_eq!(
            sha256_hex(&data),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
    }

    #[test]
    fn sha256_streaming_matches_oneshot() {
        let full = b"The quick brown fox jumps over the lazy dog";
        let oneshot = sha256(full);

        // Feed it in awkward chunk sizes that cross block boundaries.
        let mut hasher = Sha256::new();
        for chunk in full.chunks(7) {
            hasher.update(chunk);
        }
        assert_eq!(hasher.finalize(), oneshot);

        // And byte-by-byte.
        let mut hasher = Sha256::new();
        for &byte in full.iter() {
            hasher.update(&[byte]);
        }
        assert_eq!(hasher.finalize(), oneshot);
    }

    #[test]
    fn sha256_default_equals_new() {
        let mut a = Sha256::new();
        let mut b = Sha256::default();
        a.update(b"xyz");
        b.update(b"xyz");
        assert_eq!(a.finalize(), b.finalize());
    }

    #[test]
    fn sha256_hex_is_64_lowercase_chars() {
        let hex = sha256_hex(b"anything");
        assert_eq!(hex.len(), 64);
        assert!(hex.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()));
    }

    #[test]
    fn exactly_one_block_boundary() {
        // 55, 56 and 64 byte inputs exercise the padding edge cases.
        for len in [55usize, 56, 63, 64, 65] {
            let data = vec![0x5Au8; len];
            // Streaming and one-shot must agree at every boundary.
            let mut hasher = Sha256::new();
            hasher.update(&data);
            assert_eq!(hasher.finalize(), sha256(&data));
        }
    }
}

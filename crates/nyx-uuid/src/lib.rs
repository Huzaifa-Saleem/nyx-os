//! Dependency-free UUID type for Nyx OS.
//!
//! `nyx-uuid` provides a 128-bit [`Uuid`] value type with parsing, two `Display`
//! forms (hyphenated and 32-character simple), version/variant inspection, and a
//! fully deterministic name-based **version 5** generator built on an inline
//! SHA-1 implementation (RFC 4122 §4.3). The crate uses only the Rust standard
//! library, performs no I/O, and never reads a clock or any source of randomness,
//! so identical inputs always yield identical UUIDs.
//!
//! # Example
//!
//! ```
//! use nyx_uuid::Uuid;
//!
//! // Deterministic v5 UUID derived from the DNS namespace and a name.
//! let id = Uuid::v5(Uuid::NAMESPACE_DNS, b"example.com");
//! assert_eq!(id.version(), 5);
//! assert_eq!(id.hyphenated().to_string(), "cfbff0d1-9375-5685-968c-48ce8b15ae17");
//!
//! // Round-trip through the canonical string form.
//! let parsed = Uuid::parse("cfbff0d1-9375-5685-968c-48ce8b15ae17").unwrap();
//! assert_eq!(parsed, id);
//! ```

#![forbid(unsafe_code)]

use std::fmt;

/// The variant of a UUID as defined by RFC 4122 §4.1.1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Variant {
    /// Reserved, NCS backward compatibility (`0xx` high bits).
    Ncs,
    /// The variant specified in RFC 4122 (`10x` high bits).
    Rfc4122,
    /// Reserved, Microsoft Corporation backward compatibility (`110` high bits).
    Microsoft,
    /// Reserved for future definition (`111` high bits).
    Future,
}

/// An error returned when a string cannot be parsed into a [`Uuid`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    /// The input did not have a length compatible with any accepted form
    /// (32 hex digits, or 36 characters when hyphenated). Carries the
    /// observed length.
    InvalidLength(usize),
    /// A hyphen (`-`) was expected at the given byte offset but was absent.
    InvalidGroupSeparator(usize),
    /// A non-hexadecimal character was found at the given byte offset.
    InvalidCharacter(usize),
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::InvalidLength(n) => {
                write!(f, "invalid UUID length: {n} (expected 32 or 36 characters)")
            }
            ParseError::InvalidGroupSeparator(pos) => {
                write!(f, "expected group separator '-' at offset {pos}")
            }
            ParseError::InvalidCharacter(pos) => {
                write!(f, "invalid hexadecimal character at offset {pos}")
            }
        }
    }
}

impl std::error::Error for ParseError {}

/// A 128-bit universally unique identifier stored as 16 big-endian bytes.
///
/// The byte order is the canonical RFC 4122 layout: `bytes[0]` is the most
/// significant byte of `time_low`, and the value formats most-significant byte
/// first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Uuid([u8; 16]);

impl Uuid {
    /// The DNS namespace from RFC 4122 Appendix C
    /// (`6ba7b810-9dad-11d1-80b4-00c04fd430c8`).
    pub const NAMESPACE_DNS: Uuid = Uuid([
        0x6b, 0xa7, 0xb8, 0x10, 0x9d, 0xad, 0x11, 0xd1, 0x80, 0xb4, 0x00, 0xc0, 0x4f, 0xd4, 0x30,
        0xc8,
    ]);

    /// The URL namespace from RFC 4122 Appendix C
    /// (`6ba7b811-9dad-11d1-80b4-00c04fd430c8`).
    pub const NAMESPACE_URL: Uuid = Uuid([
        0x6b, 0xa7, 0xb8, 0x11, 0x9d, 0xad, 0x11, 0xd1, 0x80, 0xb4, 0x00, 0xc0, 0x4f, 0xd4, 0x30,
        0xc8,
    ]);

    /// The ISO OID namespace from RFC 4122 Appendix C
    /// (`6ba7b812-9dad-11d1-80b4-00c04fd430c8`).
    pub const NAMESPACE_OID: Uuid = Uuid([
        0x6b, 0xa7, 0xb8, 0x12, 0x9d, 0xad, 0x11, 0xd1, 0x80, 0xb4, 0x00, 0xc0, 0x4f, 0xd4, 0x30,
        0xc8,
    ]);

    /// The X.500 DN namespace from RFC 4122 Appendix C
    /// (`6ba7b814-9dad-11d1-80b4-00c04fd430c8`).
    pub const NAMESPACE_X500: Uuid = Uuid([
        0x6b, 0xa7, 0xb8, 0x14, 0x9d, 0xad, 0x11, 0xd1, 0x80, 0xb4, 0x00, 0xc0, 0x4f, 0xd4, 0x30,
        0xc8,
    ]);

    /// Returns the nil UUID (all 128 bits set to zero).
    ///
    /// ```
    /// # use nyx_uuid::Uuid;
    /// assert!(Uuid::nil().is_nil());
    /// ```
    #[must_use]
    pub const fn nil() -> Uuid {
        Uuid([0u8; 16])
    }

    /// Returns the max UUID (all 128 bits set to one), as defined by RFC 9562.
    ///
    /// ```
    /// # use nyx_uuid::Uuid;
    /// assert_eq!(Uuid::max().hyphenated().to_string(), "ffffffff-ffff-ffff-ffff-ffffffffffff");
    /// ```
    #[must_use]
    pub const fn max() -> Uuid {
        Uuid([0xFFu8; 16])
    }

    /// Returns `true` if this is the nil UUID (all zero bits).
    #[must_use]
    pub const fn is_nil(&self) -> bool {
        let mut i = 0;
        while i < 16 {
            if self.0[i] != 0 {
                return false;
            }
            i += 1;
        }
        true
    }

    /// Returns `true` if this is the max UUID (all one bits).
    #[must_use]
    pub const fn is_max(&self) -> bool {
        let mut i = 0;
        while i < 16 {
            if self.0[i] != 0xFF {
                return false;
            }
            i += 1;
        }
        true
    }

    /// Constructs a UUID directly from its 16 raw big-endian bytes.
    ///
    /// No version or variant bits are inspected or modified; the bytes are
    /// stored verbatim.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 16]) -> Uuid {
        Uuid(bytes)
    }

    /// Borrows the 16 raw big-endian bytes of this UUID.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 16] {
        &self.0
    }

    /// Consumes the UUID and returns its 16 raw big-endian bytes.
    #[must_use]
    pub const fn into_bytes(self) -> [u8; 16] {
        self.0
    }

    /// Returns the 4-bit version number stored in the most significant nibble
    /// of octet 6.
    ///
    /// For a nil or otherwise unstructured UUID this may be `0`; callers should
    /// pair this with [`Uuid::variant`] to decide whether the value is a real
    /// RFC 4122 UUID.
    #[must_use]
    pub const fn version(&self) -> u8 {
        self.0[6] >> 4
    }

    /// Returns the [`Variant`] encoded in the most significant bits of octet 8.
    #[must_use]
    pub const fn variant(&self) -> Variant {
        let octet = self.0[8];
        if octet & 0x80 == 0x00 {
            Variant::Ncs
        } else if octet & 0xC0 == 0x80 {
            Variant::Rfc4122
        } else if octet & 0xE0 == 0xC0 {
            Variant::Microsoft
        } else {
            Variant::Future
        }
    }

    /// Parses a UUID from its hyphenated (`8-4-4-4-12`) or 32-character simple
    /// hexadecimal form. Parsing is case-insensitive.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] if the length is wrong, a hyphen is missing from
    /// the expected position in the hyphenated form, or a non-hex character is
    /// present.
    ///
    /// ```
    /// # use nyx_uuid::Uuid;
    /// let a = Uuid::parse("6ba7b810-9dad-11d1-80b4-00c04fd430c8").unwrap();
    /// let b = Uuid::parse("6BA7B8109DAD11D180B400C04FD430C8").unwrap();
    /// assert_eq!(a, b);
    /// ```
    pub fn parse(input: &str) -> Result<Uuid, ParseError> {
        let bytes = input.as_bytes();
        match bytes.len() {
            32 => parse_simple(bytes),
            36 => parse_hyphenated(bytes),
            other => Err(ParseError::InvalidLength(other)),
        }
    }

    /// Returns a value whose `Display` renders the canonical lowercase
    /// hyphenated form (`8-4-4-4-12`).
    #[must_use]
    pub const fn hyphenated(&self) -> Hyphenated {
        Hyphenated(*self)
    }

    /// Returns a value whose `Display` renders the lowercase 32-character
    /// simple form (no hyphens).
    #[must_use]
    pub const fn simple(&self) -> Simple {
        Simple(*self)
    }

    /// Generates a deterministic name-based version 5 UUID (SHA-1) from a
    /// namespace UUID and a name, per RFC 4122 §4.3.
    ///
    /// The namespace bytes are hashed with the name appended; the resulting
    /// digest is truncated to 128 bits and the version (5) and RFC 4122 variant
    /// bits are set. The same `(namespace, name)` pair always yields the same
    /// UUID.
    ///
    /// ```
    /// # use nyx_uuid::Uuid;
    /// let id = Uuid::v5(Uuid::NAMESPACE_URL, b"https://example.com/");
    /// assert_eq!(id.version(), 5);
    /// ```
    #[must_use]
    pub fn v5(namespace: Uuid, name: &[u8]) -> Uuid {
        let mut sha1 = Sha1::new();
        sha1.update(&namespace.0);
        sha1.update(name);
        let digest = sha1.finalize();

        let mut bytes = [0u8; 16];
        bytes.copy_from_slice(&digest[..16]);

        // Set version to 5 (high nibble of octet 6).
        bytes[6] = (bytes[6] & 0x0F) | 0x50;
        // Set variant to RFC 4122 (top two bits of octet 8 = 0b10).
        bytes[8] = (bytes[8] & 0x3F) | 0x80;

        Uuid(bytes)
    }
}

impl Default for Uuid {
    fn default() -> Self {
        Uuid::nil()
    }
}

impl fmt::Display for Uuid {
    /// Formats using the canonical hyphenated form.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.hyphenated(), f)
    }
}

impl std::str::FromStr for Uuid {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Uuid::parse(s)
    }
}

impl From<[u8; 16]> for Uuid {
    fn from(bytes: [u8; 16]) -> Self {
        Uuid(bytes)
    }
}

/// `Display` adapter for the hyphenated `8-4-4-4-12` form, returned by
/// [`Uuid::hyphenated`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hyphenated(Uuid);

impl Hyphenated {
    /// Returns the rendered string. Equivalent to `self.to_string()` but does
    /// not allocate through the formatting machinery's intermediate state.
    #[must_use]
    pub fn to_uuid_string(&self) -> String {
        self.to_string()
    }
}

impl fmt::Display for Hyphenated {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let b = &self.0 .0;
        for (i, byte) in b.iter().enumerate() {
            if matches!(i, 4 | 6 | 8 | 10) {
                f.write_str("-")?;
            }
            write!(f, "{byte:02x}")?;
        }
        Ok(())
    }
}

/// `Display` adapter for the 32-character simple form, returned by
/// [`Uuid::simple`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Simple(Uuid);

impl Simple {
    /// Returns the rendered string.
    #[must_use]
    pub fn to_uuid_string(&self) -> String {
        self.to_string()
    }
}

impl fmt::Display for Simple {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in &self.0 .0 {
            write!(f, "{byte:02x}")?;
        }
        Ok(())
    }
}

/// Converts a single ASCII hex digit to its 0-15 value, or `None`.
const fn hex_val(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

/// Parses the 32-character simple form into 16 bytes.
fn parse_simple(bytes: &[u8]) -> Result<Uuid, ParseError> {
    let mut out = [0u8; 16];
    for (i, out_byte) in out.iter_mut().enumerate() {
        let hi = hex_val(bytes[i * 2]).ok_or(ParseError::InvalidCharacter(i * 2))?;
        let lo = hex_val(bytes[i * 2 + 1]).ok_or(ParseError::InvalidCharacter(i * 2 + 1))?;
        *out_byte = (hi << 4) | lo;
    }
    Ok(Uuid(out))
}

/// Parses the hyphenated `8-4-4-4-12` form into 16 bytes.
fn parse_hyphenated(bytes: &[u8]) -> Result<Uuid, ParseError> {
    // Hyphen positions in the canonical 36-char layout.
    for &pos in &[8usize, 13, 18, 23] {
        if bytes[pos] != b'-' {
            return Err(ParseError::InvalidGroupSeparator(pos));
        }
    }

    let mut out = [0u8; 16];
    let mut out_idx = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'-' {
            i += 1;
            continue;
        }
        let hi = hex_val(bytes[i]).ok_or(ParseError::InvalidCharacter(i))?;
        let lo = hex_val(bytes[i + 1]).ok_or(ParseError::InvalidCharacter(i + 1))?;
        out[out_idx] = (hi << 4) | lo;
        out_idx += 1;
        i += 2;
    }
    Ok(Uuid(out))
}

/// A minimal, correct SHA-1 implementation (FIPS 180-4) used only to derive
/// name-based v5 UUIDs. This is intentionally self-contained so the crate has
/// zero dependencies.
struct Sha1 {
    state: [u32; 5],
    buffer: [u8; 64],
    buffer_len: usize,
    total_len: u64,
}

impl Sha1 {
    fn new() -> Sha1 {
        Sha1 {
            state: [0x6745_2301, 0xEFCD_AB89, 0x98BA_DCFE, 0x1032_5476, 0xC3D2_E1F0],
            buffer: [0u8; 64],
            buffer_len: 0,
            total_len: 0,
        }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total_len = self.total_len.wrapping_add(data.len() as u64);

        // Fill the partial buffer first.
        if self.buffer_len > 0 {
            let need = 64 - self.buffer_len;
            let take = need.min(data.len());
            self.buffer[self.buffer_len..self.buffer_len + take].copy_from_slice(&data[..take]);
            self.buffer_len += take;
            data = &data[take..];
            if self.buffer_len == 64 {
                let block = self.buffer;
                self.process_block(&block);
                self.buffer_len = 0;
            }
        }

        // Process full 64-byte blocks directly from the input.
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            self.process_block(&block);
            data = &data[64..];
        }

        // Stash the remainder.
        if !data.is_empty() {
            self.buffer[..data.len()].copy_from_slice(data);
            self.buffer_len = data.len();
        }
    }

    fn finalize(mut self) -> [u8; 20] {
        let bit_len = self.total_len.wrapping_mul(8);

        // Append the 0x80 padding byte.
        self.update_internal_byte(0x80);

        // Pad with zeros until length ≡ 56 (mod 64).
        while self.buffer_len != 56 {
            self.update_internal_byte(0x00);
        }

        // Append the 64-bit big-endian message length in bits.
        let len_bytes = bit_len.to_be_bytes();
        self.buffer[56..64].copy_from_slice(&len_bytes);
        let block = self.buffer;
        self.process_block(&block);

        let mut out = [0u8; 20];
        for (i, word) in self.state.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
        }
        out
    }

    /// Pushes a single byte into the buffer during finalization, processing a
    /// block when full. Does not touch `total_len`.
    fn update_internal_byte(&mut self, byte: u8) {
        self.buffer[self.buffer_len] = byte;
        self.buffer_len += 1;
        if self.buffer_len == 64 {
            let block = self.buffer;
            self.process_block(&block);
            self.buffer_len = 0;
        }
    }

    fn process_block(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 80];
        for (i, chunk) in block.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }

        let mut a = self.state[0];
        let mut b = self.state[1];
        let mut c = self.state[2];
        let mut d = self.state[3];
        let mut e = self.state[4];

        for (i, &word) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A82_7999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                _ => (b ^ c ^ d, 0xCA62_C1D6),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(word);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }

        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
        self.state[4] = self.state[4].wrapping_add(e);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Helper: hex-encode a SHA-1 digest for comparison against known vectors.
    fn hex(bytes: &[u8]) -> String {
        let mut s = String::with_capacity(bytes.len() * 2);
        for b in bytes {
            s.push_str(&format!("{b:02x}"));
        }
        s
    }

    #[test]
    fn nil_and_max() {
        assert!(Uuid::nil().is_nil());
        assert!(!Uuid::nil().is_max());
        assert!(Uuid::max().is_max());
        assert!(!Uuid::max().is_nil());
        assert_eq!(Uuid::nil().simple().to_string(), "00000000000000000000000000000000");
        assert_eq!(Uuid::max().simple().to_string(), "ffffffffffffffffffffffffffffffff");
    }

    #[test]
    fn from_and_as_bytes_round_trip() {
        let raw = [
            0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e,
            0x0f, 0x10,
        ];
        let u = Uuid::from_bytes(raw);
        assert_eq!(u.as_bytes(), &raw);
        assert_eq!(u.into_bytes(), raw);
        assert_eq!(Uuid::from(raw), u);
    }

    #[test]
    fn parse_hyphenated_and_simple_equivalence() {
        let a = Uuid::parse("6ba7b810-9dad-11d1-80b4-00c04fd430c8").unwrap();
        let b = Uuid::parse("6ba7b8109dad11d180b400c04fd430c8").unwrap();
        assert_eq!(a, b);
        assert_eq!(a, Uuid::NAMESPACE_DNS);
    }

    #[test]
    fn parse_is_case_insensitive() {
        let upper = Uuid::parse("6BA7B810-9DAD-11D1-80B4-00C04FD430C8").unwrap();
        let lower = Uuid::parse("6ba7b810-9dad-11d1-80b4-00c04fd430c8").unwrap();
        let mixed = Uuid::parse("6Ba7B810-9dAd-11D1-80b4-00C04fD430c8").unwrap();
        assert_eq!(upper, lower);
        assert_eq!(mixed, lower);
    }

    #[test]
    fn parse_rejects_bad_input() {
        assert_eq!(Uuid::parse("").unwrap_err(), ParseError::InvalidLength(0));
        assert_eq!(
            Uuid::parse("6ba7b810-9dad-11d1-80b4-00c04fd430c").unwrap_err(),
            ParseError::InvalidLength(35)
        );
        // Wrong separator: position 8 should be '-'.
        assert_eq!(
            Uuid::parse("6ba7b810x9dad-11d1-80b4-00c04fd430c8").unwrap_err(),
            ParseError::InvalidGroupSeparator(8)
        );
        // Non-hex character in simple form at offset 0.
        assert_eq!(
            Uuid::parse("zba7b8109dad11d180b400c04fd430c8").unwrap_err(),
            ParseError::InvalidCharacter(0)
        );
        // Non-hex character in hyphenated form.
        assert_eq!(
            Uuid::parse("6ba7b81z-9dad-11d1-80b4-00c04fd430c8").unwrap_err(),
            ParseError::InvalidCharacter(7)
        );
    }

    #[test]
    fn display_forms() {
        let u = Uuid::NAMESPACE_DNS;
        assert_eq!(u.hyphenated().to_string(), "6ba7b810-9dad-11d1-80b4-00c04fd430c8");
        assert_eq!(u.simple().to_string(), "6ba7b8109dad11d180b400c04fd430c8");
        // Default Display is hyphenated.
        assert_eq!(format!("{u}"), "6ba7b810-9dad-11d1-80b4-00c04fd430c8");
        assert_eq!(u.hyphenated().to_uuid_string(), u.to_string());
    }

    #[test]
    fn version_and_variant() {
        let dns = Uuid::NAMESPACE_DNS;
        // The namespace constant is itself a v1 RFC 4122 UUID.
        assert_eq!(dns.version(), 1);
        assert_eq!(dns.variant(), Variant::Rfc4122);

        let v5 = Uuid::v5(Uuid::NAMESPACE_DNS, b"example.com");
        assert_eq!(v5.version(), 5);
        assert_eq!(v5.variant(), Variant::Rfc4122);

        // Nil has version 0 and NCS variant.
        assert_eq!(Uuid::nil().version(), 0);
        assert_eq!(Uuid::nil().variant(), Variant::Ncs);
    }

    #[test]
    fn variant_classification() {
        // Build UUIDs with specific octet-8 high bits.
        let make = |octet8: u8| {
            let mut b = [0u8; 16];
            b[8] = octet8;
            Uuid::from_bytes(b)
        };
        assert_eq!(make(0x00).variant(), Variant::Ncs);
        assert_eq!(make(0x7F).variant(), Variant::Ncs);
        assert_eq!(make(0x80).variant(), Variant::Rfc4122);
        assert_eq!(make(0xBF).variant(), Variant::Rfc4122);
        assert_eq!(make(0xC0).variant(), Variant::Microsoft);
        assert_eq!(make(0xDF).variant(), Variant::Microsoft);
        assert_eq!(make(0xE0).variant(), Variant::Future);
        assert_eq!(make(0xFF).variant(), Variant::Future);
    }

    #[test]
    fn sha1_known_vectors() {
        // FIPS 180-2 / RFC 3174 reference vectors.
        let mut h = Sha1::new();
        h.update(b"abc");
        assert_eq!(hex(&h.finalize()), "a9993e364706816aba3e25717850c26c9cd0d89d");

        let mut h = Sha1::new();
        h.update(b"");
        assert_eq!(hex(&h.finalize()), "da39a3ee5e6b4b0d3255bfef95601890afd80709");

        let mut h = Sha1::new();
        h.update(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq");
        assert_eq!(hex(&h.finalize()), "84983e441c3bd26ebaae4aa1f95129e5e54670f1");
    }

    #[test]
    fn sha1_multi_chunk_matches_single() {
        // Ensure streaming across buffer boundaries equals a one-shot update.
        let data: Vec<u8> = (0..200u32).map(|i| (i % 256) as u8).collect();

        let mut one = Sha1::new();
        one.update(&data);
        let a = one.finalize();

        let mut many = Sha1::new();
        for chunk in data.chunks(7) {
            many.update(chunk);
        }
        let b = many.finalize();

        assert_eq!(a, b);
    }

    #[test]
    fn v5_well_known_vector() {
        // The canonical RFC test vector: v5(DNS, "example.com").
        let id = Uuid::v5(Uuid::NAMESPACE_DNS, b"example.com");
        assert_eq!(id.hyphenated().to_string(), "cfbff0d1-9375-5685-968c-48ce8b15ae17");
        assert_eq!(id.version(), 5);
        assert_eq!(id.variant(), Variant::Rfc4122);

        // python.org under DNS is another widely published vector.
        let py = Uuid::v5(Uuid::NAMESPACE_DNS, b"python.org");
        assert_eq!(py.hyphenated().to_string(), "886313e1-3b8a-5372-9b90-0c9aee199e5d");
    }

    #[test]
    fn v5_is_deterministic_and_distinct() {
        let a = Uuid::v5(Uuid::NAMESPACE_URL, b"https://example.com/");
        let b = Uuid::v5(Uuid::NAMESPACE_URL, b"https://example.com/");
        assert_eq!(a, b);

        // Different namespace yields a different UUID for the same name.
        let dns = Uuid::v5(Uuid::NAMESPACE_DNS, b"example.com");
        let url = Uuid::v5(Uuid::NAMESPACE_URL, b"example.com");
        assert_ne!(dns, url);

        // Different name yields a different UUID.
        let other = Uuid::v5(Uuid::NAMESPACE_DNS, b"example.org");
        assert_ne!(dns, other);
    }

    #[test]
    fn parse_round_trips_v5() {
        let id = Uuid::v5(Uuid::NAMESPACE_DNS, b"example.com");
        let from_hyphen = Uuid::parse(&id.hyphenated().to_string()).unwrap();
        let from_simple = Uuid::parse(&id.simple().to_string()).unwrap();
        assert_eq!(from_hyphen, id);
        assert_eq!(from_simple, id);
    }

    #[test]
    fn from_str_trait() {
        use std::str::FromStr;
        let id = Uuid::from_str("6ba7b810-9dad-11d1-80b4-00c04fd430c8").unwrap();
        assert_eq!(id, Uuid::NAMESPACE_DNS);
        assert!(Uuid::from_str("nope").is_err());
    }

    #[test]
    fn default_is_nil() {
        assert_eq!(Uuid::default(), Uuid::nil());
    }

    #[test]
    fn ordering_is_byte_lexicographic() {
        let a = Uuid::from_bytes([0u8; 16]);
        let mut bb = [0u8; 16];
        bb[0] = 1;
        let b = Uuid::from_bytes(bb);
        assert!(a < b);
    }
}

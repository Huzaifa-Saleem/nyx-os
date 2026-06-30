//! A simple IPv4 address value type.

use crate::error::ParseError;
use std::fmt;
use std::str::FromStr;

/// An IPv4 address, stored as four octets in network (big-endian) order.
///
/// This is a self-contained re-implementation rather than a re-export of
/// [`std::net::Ipv4Addr`], so the OS can evolve it independently.
///
/// # Examples
///
/// ```
/// use nyx_net::Ipv4Addr;
///
/// let ip: Ipv4Addr = "192.168.0.1".parse().unwrap();
/// assert_eq!(ip.octets(), [192, 168, 0, 1]);
/// assert_eq!(ip.to_string(), "192.168.0.1");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Ipv4Addr {
    octets: [u8; 4],
}

impl Ipv4Addr {
    /// The unspecified address `0.0.0.0`.
    pub const UNSPECIFIED: Ipv4Addr = Ipv4Addr { octets: [0, 0, 0, 0] };
    /// The loopback address `127.0.0.1`.
    pub const LOCALHOST: Ipv4Addr = Ipv4Addr { octets: [127, 0, 0, 1] };
    /// The limited broadcast address `255.255.255.255`.
    pub const BROADCAST: Ipv4Addr = Ipv4Addr { octets: [255, 255, 255, 255] };

    /// Creates an address from four octets, `a.b.c.d`.
    pub const fn new(a: u8, b: u8, c: u8, d: u8) -> Self {
        Ipv4Addr { octets: [a, b, c, d] }
    }

    /// Creates an address from a 32-bit integer in host byte order.
    pub const fn from_u32(value: u32) -> Self {
        Ipv4Addr { octets: value.to_be_bytes() }
    }

    /// Returns the address as a 32-bit integer in host byte order.
    pub const fn to_u32(self) -> u32 {
        u32::from_be_bytes(self.octets)
    }

    /// Returns the four octets of the address.
    pub const fn octets(self) -> [u8; 4] {
        self.octets
    }

    /// Returns `true` for the unspecified address `0.0.0.0`.
    pub const fn is_unspecified(self) -> bool {
        self.to_u32() == 0
    }

    /// Returns `true` for loopback addresses in `127.0.0.0/8`.
    pub const fn is_loopback(self) -> bool {
        self.octets[0] == 127
    }

    /// Returns `true` for private addresses (RFC 1918):
    /// `10.0.0.0/8`, `172.16.0.0/12`, and `192.168.0.0/16`.
    pub const fn is_private(self) -> bool {
        let [a, b, _, _] = self.octets;
        a == 10
            || (a == 172 && b >= 16 && b <= 31)
            || (a == 192 && b == 168)
    }
}

impl fmt::Display for Ipv4Addr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [a, b, c, d] = self.octets;
        write!(f, "{a}.{b}.{c}.{d}")
    }
}

impl FromStr for Ipv4Addr {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s.is_empty() {
            return Err(ParseError::Empty);
        }
        let mut octets = [0u8; 4];
        let mut count = 0usize;
        for part in s.split('.') {
            if count >= 4 {
                return Err(ParseError::WrongFieldCount { expected: 4, found: count + 1 });
            }
            // Reject empty fields and leading-`+`/whitespace that u8::from_str
            // would otherwise tolerate or that imply malformed dotted input.
            if part.is_empty() {
                return Err(ParseError::InvalidNumber);
            }
            if !part.bytes().all(|b| b.is_ascii_digit()) {
                return Err(ParseError::InvalidCharacter);
            }
            octets[count] = part.parse::<u8>().map_err(|_| ParseError::InvalidNumber)?;
            count += 1;
        }
        if count != 4 {
            return Err(ParseError::WrongFieldCount { expected: 4, found: count });
        }
        Ok(Ipv4Addr { octets })
    }
}

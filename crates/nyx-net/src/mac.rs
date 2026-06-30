//! A 48-bit MAC (Ethernet) hardware address value type.

use crate::error::ParseError;
use std::fmt;
use std::str::FromStr;

/// A 48-bit MAC address, stored as six octets.
///
/// Parses the canonical colon-separated lowercase/uppercase hex form
/// `"aa:bb:cc:dd:ee:ff"`. Display always emits lowercase, colon-separated,
/// two-digit groups.
///
/// # Examples
///
/// ```
/// use nyx_net::MacAddr;
///
/// let mac: MacAddr = "AA:bb:CC:dd:EE:ff".parse().unwrap();
/// assert_eq!(mac.octets(), [0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff]);
/// assert_eq!(mac.to_string(), "aa:bb:cc:dd:ee:ff");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MacAddr {
    octets: [u8; 6],
}

impl MacAddr {
    /// The all-zero address `00:00:00:00:00:00`.
    pub const ZERO: MacAddr = MacAddr { octets: [0; 6] };
    /// The broadcast address `ff:ff:ff:ff:ff:ff`.
    pub const BROADCAST: MacAddr = MacAddr { octets: [0xff; 6] };

    /// Creates a MAC address from six octets.
    pub const fn new(octets: [u8; 6]) -> Self {
        MacAddr { octets }
    }

    /// Returns the six octets of the address.
    pub const fn octets(self) -> [u8; 6] {
        self.octets
    }

    /// Returns `true` for the broadcast address `ff:ff:ff:ff:ff:ff`.
    pub const fn is_broadcast(self) -> bool {
        matches!(self.octets, [0xff, 0xff, 0xff, 0xff, 0xff, 0xff])
    }

    /// Returns `true` if the group (multicast) bit of the first octet is set.
    pub const fn is_multicast(self) -> bool {
        self.octets[0] & 0x01 != 0
    }

    /// Returns `true` if the locally-administered bit of the first octet is set.
    pub const fn is_local(self) -> bool {
        self.octets[0] & 0x02 != 0
    }
}

impl fmt::Display for MacAddr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [a, b, c, d, e, g] = self.octets;
        write!(f, "{a:02x}:{b:02x}:{c:02x}:{d:02x}:{e:02x}:{g:02x}")
    }
}

impl FromStr for MacAddr {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s.is_empty() {
            return Err(ParseError::Empty);
        }
        let mut octets = [0u8; 6];
        let mut count = 0usize;
        for part in s.split(':') {
            if count >= 6 {
                return Err(ParseError::WrongFieldCount { expected: 6, found: count + 1 });
            }
            if part.len() != 2 || !part.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(ParseError::InvalidCharacter);
            }
            octets[count] = u8::from_str_radix(part, 16).map_err(|_| ParseError::InvalidNumber)?;
            count += 1;
        }
        if count != 6 {
            return Err(ParseError::WrongFieldCount { expected: 6, found: count });
        }
        Ok(MacAddr { octets })
    }
}

//! An IPv4 CIDR block (`addr/prefix`) with containment and range helpers.

use crate::error::ParseError;
use crate::ipv4::Ipv4Addr;
use std::fmt;
use std::str::FromStr;

/// The maximum prefix length for an IPv4 CIDR block.
const IPV4_BITS: u8 = 32;

/// An IPv4 CIDR block: a base address paired with a prefix length.
///
/// Parses the form `"10.0.0.0/24"`. The stored `addr` is kept exactly as
/// supplied (it is not auto-masked); use [`Cidr::network`] to obtain the
/// canonical network address.
///
/// # Examples
///
/// ```
/// use nyx_net::{Cidr, Ipv4Addr};
///
/// let net: Cidr = "10.0.0.0/24".parse().unwrap();
/// assert!(net.contains(&"10.0.0.42".parse().unwrap()));
/// assert!(!net.contains(&"10.0.1.0".parse().unwrap()));
/// assert_eq!(net.network(), Ipv4Addr::new(10, 0, 0, 0));
/// assert_eq!(net.broadcast(), Ipv4Addr::new(10, 0, 0, 255));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Cidr {
    /// The base address as written.
    pub addr: Ipv4Addr,
    /// The network prefix length, `0..=32`.
    pub prefix: u8,
}

impl Cidr {
    /// Creates a CIDR block, validating the prefix length.
    ///
    /// Returns [`ParseError::PrefixTooLong`] if `prefix > 32`.
    pub fn new(addr: Ipv4Addr, prefix: u8) -> Result<Self, ParseError> {
        if prefix > IPV4_BITS {
            return Err(ParseError::PrefixTooLong { prefix, max: IPV4_BITS });
        }
        Ok(Cidr { addr, prefix })
    }

    /// Returns the 32-bit netmask implied by the prefix length.
    ///
    /// A prefix of `0` yields `0.0.0.0`; a prefix of `32` yields all ones.
    pub const fn netmask_u32(self) -> u32 {
        if self.prefix == 0 {
            0
        } else {
            // Safe because prefix is validated to be 1..=32 here.
            u32::MAX << (IPV4_BITS - self.prefix)
        }
    }

    /// Returns the netmask as an [`Ipv4Addr`] (e.g. `255.255.255.0` for /24).
    pub const fn netmask(self) -> Ipv4Addr {
        Ipv4Addr::from_u32(self.netmask_u32())
    }

    /// Returns the canonical network address (the base address masked).
    pub const fn network(self) -> Ipv4Addr {
        Ipv4Addr::from_u32(self.addr.to_u32() & self.netmask_u32())
    }

    /// Returns the broadcast address (network with all host bits set).
    pub const fn broadcast(self) -> Ipv4Addr {
        Ipv4Addr::from_u32(self.network().to_u32() | !self.netmask_u32())
    }

    /// Returns the number of addresses contained in the block,
    /// including the network and broadcast addresses.
    pub const fn host_count(self) -> u64 {
        1u64 << (IPV4_BITS - self.prefix)
    }

    /// Returns `true` if `ip` falls within this block.
    pub const fn contains(self, ip: &Ipv4Addr) -> bool {
        let mask = self.netmask_u32();
        (ip.to_u32() & mask) == (self.addr.to_u32() & mask)
    }
}

impl fmt::Display for Cidr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.addr, self.prefix)
    }
}

impl FromStr for Cidr {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s.is_empty() {
            return Err(ParseError::Empty);
        }
        let (addr_str, prefix_str) = s.split_once('/').ok_or(ParseError::Malformed)?;
        let addr = addr_str.parse::<Ipv4Addr>()?;
        if prefix_str.is_empty() || !prefix_str.bytes().all(|b| b.is_ascii_digit()) {
            return Err(ParseError::InvalidNumber);
        }
        let prefix = prefix_str.parse::<u8>().map_err(|_| ParseError::InvalidNumber)?;
        Cidr::new(addr, prefix)
    }
}

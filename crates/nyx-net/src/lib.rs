//! Deterministic networking value types and parsing for **Nyx OS**.
//!
//! This crate provides plain, dependency-free value types for working with
//! network addresses without performing any I/O — there are no sockets, no
//! DNS, no clocks, and no randomness. Everything is a pure function of its
//! inputs, which makes it trivial to test and reason about inside the OS.
//!
//! What's included:
//! - [`Ipv4Addr`] and [`Ipv6Addr`]: self-contained IP address types with
//!   parsing and `Display` (these are *not* re-exports of `std::net`).
//! - [`MacAddr`]: a 48-bit Ethernet hardware address.
//! - [`Cidr`]: an IPv4 CIDR block with [`Cidr::contains`], [`Cidr::network`],
//!   and [`Cidr::broadcast`].
//! - [`Interface`] and [`IpAddr`]: a described network interface.
//! - [`ConnectivityState`]: a coarse offline/local/online status.
//! - [`ParseError`]: the error returned by every fallible parse.
//!
//! All parsing is fallible and never panics on malformed input.
//!
//! # Example
//!
//! ```
//! use nyx_net::{Cidr, Ipv4Addr, MacAddr, ConnectivityState};
//!
//! // Parse a CIDR block and test membership.
//! let lan: Cidr = "192.168.1.0/24".parse().unwrap();
//! let host: Ipv4Addr = "192.168.1.50".parse().unwrap();
//! assert!(lan.contains(&host));
//! assert_eq!(lan.network(), Ipv4Addr::new(192, 168, 1, 0));
//! assert_eq!(lan.broadcast(), Ipv4Addr::new(192, 168, 1, 255));
//!
//! // Parse a MAC address; Display normalises to lowercase.
//! let mac: MacAddr = "DE:AD:BE:EF:00:01".parse().unwrap();
//! assert_eq!(mac.to_string(), "de:ad:be:ef:00:01");
//!
//! // Malformed input is reported, never panicked.
//! assert!("999.0.0.1".parse::<Ipv4Addr>().is_err());
//!
//! assert!(ConnectivityState::Online.is_connected());
//! ```

mod cidr;
mod error;
mod iface;
mod ipv4;
mod ipv6;
mod mac;

pub use cidr::Cidr;
pub use error::ParseError;
pub use iface::{ConnectivityState, Interface, IpAddr};
pub use ipv4::Ipv4Addr;
pub use ipv6::Ipv6Addr;
pub use mac::MacAddr;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipv4_parse_and_display_roundtrip() {
        let ip: Ipv4Addr = "192.168.0.1".parse().unwrap();
        assert_eq!(ip.octets(), [192, 168, 0, 1]);
        assert_eq!(ip.to_string(), "192.168.0.1");
        assert_eq!(ip.to_u32(), 0xC0A80001);
        assert_eq!(Ipv4Addr::from_u32(0xC0A80001), ip);
    }

    #[test]
    fn ipv4_classification() {
        assert!(Ipv4Addr::LOCALHOST.is_loopback());
        assert!("10.1.2.3".parse::<Ipv4Addr>().unwrap().is_private());
        assert!("172.16.0.1".parse::<Ipv4Addr>().unwrap().is_private());
        assert!("192.168.5.5".parse::<Ipv4Addr>().unwrap().is_private());
        assert!(!"8.8.8.8".parse::<Ipv4Addr>().unwrap().is_private());
        assert!(Ipv4Addr::UNSPECIFIED.is_unspecified());
    }

    #[test]
    fn ipv4_rejects_malformed() {
        // Out of range octet.
        assert_eq!("256.0.0.1".parse::<Ipv4Addr>(), Err(ParseError::InvalidNumber));
        // Too few fields.
        assert_eq!(
            "1.2.3".parse::<Ipv4Addr>(),
            Err(ParseError::WrongFieldCount { expected: 4, found: 3 })
        );
        // Too many fields.
        assert!("1.2.3.4.5".parse::<Ipv4Addr>().is_err());
        // Empty string and empty field.
        assert_eq!("".parse::<Ipv4Addr>(), Err(ParseError::Empty));
        assert_eq!("1..3.4".parse::<Ipv4Addr>(), Err(ParseError::InvalidNumber));
        // Non-digit characters.
        assert_eq!("1.2.x.4".parse::<Ipv4Addr>(), Err(ParseError::InvalidCharacter));
    }

    #[test]
    fn ipv6_parse_compress_and_display() {
        let ip: Ipv6Addr = "2001:db8::1".parse().unwrap();
        assert_eq!(
            ip.segments(),
            [0x2001, 0x0db8, 0, 0, 0, 0, 0, 1]
        );
        // Display re-compresses the longest zero run.
        assert_eq!(ip.to_string(), "2001:db8::1");

        // Loopback and unspecified shorthand.
        assert_eq!("::1".parse::<Ipv6Addr>().unwrap(), Ipv6Addr::LOCALHOST);
        assert_eq!("::".parse::<Ipv6Addr>().unwrap(), Ipv6Addr::UNSPECIFIED);
        assert_eq!(Ipv6Addr::UNSPECIFIED.to_string(), "::");
        assert_eq!(Ipv6Addr::LOCALHOST.to_string(), "::1");

        // Full, uncompressed form round-trips.
        let full: Ipv6Addr = "2001:db8:0:0:0:0:2:1".parse().unwrap();
        assert_eq!(full.to_string(), "2001:db8::2:1");
    }

    #[test]
    fn ipv6_rejects_malformed() {
        // Two compression markers.
        assert_eq!("1::2::3".parse::<Ipv6Addr>(), Err(ParseError::Malformed));
        // Segment too long / invalid hex.
        assert_eq!("2001:db8::zzzz".parse::<Ipv6Addr>(), Err(ParseError::InvalidCharacter));
        assert_eq!("12345::1".parse::<Ipv6Addr>(), Err(ParseError::InvalidCharacter));
        // Not enough segments without compression.
        assert!("2001:db8:1".parse::<Ipv6Addr>().is_err());
        // Empty.
        assert_eq!("".parse::<Ipv6Addr>(), Err(ParseError::Empty));
    }

    #[test]
    fn mac_parse_display_and_flags() {
        let mac: MacAddr = "AA:bb:CC:dd:EE:ff".parse().unwrap();
        assert_eq!(mac.octets(), [0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff]);
        assert_eq!(mac.to_string(), "aa:bb:cc:dd:ee:ff");
        assert!(!mac.is_multicast()); // 0xaa: low bit (0x01) is clear
        assert!(mac.is_local()); // 0xaa: bit 0x02 is set
        assert!(MacAddr::BROADCAST.is_broadcast());
        assert!(MacAddr::BROADCAST.is_multicast()); // 0xff: low bit set
        assert!(!MacAddr::ZERO.is_multicast());
        assert!(!MacAddr::ZERO.is_local());

        // Errors: wrong width, bad chars, wrong count.
        assert_eq!("aa:bb:cc:dd:ee".parse::<MacAddr>(), Err(ParseError::WrongFieldCount { expected: 6, found: 5 }));
        assert_eq!("aa:bb:cc:dd:ee:fff".parse::<MacAddr>(), Err(ParseError::InvalidCharacter));
        assert_eq!("aa:bb:cc:dd:ee:gg".parse::<MacAddr>(), Err(ParseError::InvalidCharacter));
        assert_eq!("".parse::<MacAddr>(), Err(ParseError::Empty));
    }

    #[test]
    fn cidr_contains_network_broadcast() {
        let net: Cidr = "10.0.0.0/24".parse().unwrap();
        assert_eq!(net.prefix, 24);
        assert_eq!(net.network(), Ipv4Addr::new(10, 0, 0, 0));
        assert_eq!(net.broadcast(), Ipv4Addr::new(10, 0, 0, 255));
        assert_eq!(net.netmask(), Ipv4Addr::new(255, 255, 255, 0));
        assert_eq!(net.host_count(), 256);
        assert!(net.contains(&"10.0.0.1".parse().unwrap()));
        assert!(net.contains(&"10.0.0.255".parse().unwrap()));
        assert!(!net.contains(&"10.0.1.0".parse().unwrap()));

        // Non-canonical base address is masked by network().
        let off: Cidr = "10.0.0.130/25".parse().unwrap();
        assert_eq!(off.network(), Ipv4Addr::new(10, 0, 0, 128));
        assert_eq!(off.broadcast(), Ipv4Addr::new(10, 0, 0, 255));

        // /0 covers everything; /32 covers exactly one host.
        let all: Cidr = "0.0.0.0/0".parse().unwrap();
        assert!(all.contains(&"203.0.113.7".parse().unwrap()));
        let one: Cidr = "1.2.3.4/32".parse().unwrap();
        assert!(one.contains(&"1.2.3.4".parse().unwrap()));
        assert!(!one.contains(&"1.2.3.5".parse().unwrap()));
    }

    #[test]
    fn cidr_rejects_malformed() {
        // Missing slash.
        assert_eq!("10.0.0.0".parse::<Cidr>(), Err(ParseError::Malformed));
        // Prefix too long.
        assert_eq!(
            "10.0.0.0/33".parse::<Cidr>(),
            Err(ParseError::PrefixTooLong { prefix: 33, max: 32 })
        );
        // Non-numeric / empty prefix.
        assert_eq!("10.0.0.0/x".parse::<Cidr>(), Err(ParseError::InvalidNumber));
        assert_eq!("10.0.0.0/".parse::<Cidr>(), Err(ParseError::InvalidNumber));
        // Bad address part propagates.
        assert!("10.0.0.999/24".parse::<Cidr>().is_err());
        // Direct constructor validation.
        assert!(Cidr::new(Ipv4Addr::UNSPECIFIED, 40).is_err());
    }

    #[test]
    fn interface_lifecycle_and_addrs() {
        let mut eth = Interface::new("eth0");
        assert_eq!(eth.name, "eth0");
        assert!(!eth.up);
        assert!(!eth.has_routable_addr());

        eth.bring_up();
        assert!(eth.up);

        // Adding addresses, dedup, and routability.
        assert!(eth.add_addr(Ipv4Addr::LOCALHOST));
        assert!(!eth.has_routable_addr()); // only loopback so far
        assert!(eth.add_addr(Ipv4Addr::new(192, 168, 1, 10)));
        assert!(!eth.add_addr(Ipv4Addr::new(192, 168, 1, 10))); // duplicate
        assert_eq!(eth.addrs.len(), 2);
        assert!(eth.has_routable_addr());

        // Mixed-family storage works.
        assert!(eth.add_addr(Ipv6Addr::LOCALHOST));
        assert_eq!(eth.addrs.len(), 3);
        assert!(eth.addrs.iter().any(IpAddr::is_ipv6));

        eth.bring_down();
        assert!(!eth.has_routable_addr());
    }

    #[test]
    fn connectivity_state_ordering_and_display() {
        assert!(ConnectivityState::Offline < ConnectivityState::Local);
        assert!(ConnectivityState::Local < ConnectivityState::Online);
        assert!(!ConnectivityState::Offline.is_connected());
        assert!(ConnectivityState::Local.is_connected());
        assert!(ConnectivityState::Online.is_connected());
        assert_eq!(ConnectivityState::default(), ConnectivityState::Offline);
        assert_eq!(ConnectivityState::Online.to_string(), "online");
        assert_eq!(ConnectivityState::Offline.to_string(), "offline");
    }

    #[test]
    fn ip_addr_display_and_conversions() {
        let v4: IpAddr = Ipv4Addr::new(127, 0, 0, 1).into();
        let v6: IpAddr = Ipv6Addr::LOCALHOST.into();
        assert_eq!(v4.to_string(), "127.0.0.1");
        assert_eq!(v6.to_string(), "::1");
        assert!(v4.is_ipv4() && v4.is_loopback());
        assert!(v6.is_ipv6() && v6.is_loopback());
    }

    #[test]
    fn parse_error_display_is_descriptive() {
        assert_eq!(ParseError::Empty.to_string(), "empty input");
        assert_eq!(
            ParseError::WrongFieldCount { expected: 4, found: 3 }.to_string(),
            "wrong field count: expected 4, found 3"
        );
        assert_eq!(
            ParseError::PrefixTooLong { prefix: 33, max: 32 }.to_string(),
            "prefix /33 exceeds maximum /32"
        );
    }
}

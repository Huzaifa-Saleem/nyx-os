//! Network interface description and connectivity state.

use crate::ipv4::Ipv4Addr;
use crate::ipv6::Ipv6Addr;
use std::fmt;

/// An IP address of either family, suitable for storing in an interface's
/// address list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IpAddr {
    /// An IPv4 address.
    V4(Ipv4Addr),
    /// An IPv6 address.
    V6(Ipv6Addr),
}

impl IpAddr {
    /// Returns `true` if this is an IPv4 address.
    pub const fn is_ipv4(&self) -> bool {
        matches!(self, IpAddr::V4(_))
    }

    /// Returns `true` if this is an IPv6 address.
    pub const fn is_ipv6(&self) -> bool {
        matches!(self, IpAddr::V6(_))
    }

    /// Returns `true` if the address is a loopback address for its family.
    pub fn is_loopback(&self) -> bool {
        match self {
            IpAddr::V4(a) => a.is_loopback(),
            IpAddr::V6(a) => a.is_loopback(),
        }
    }
}

impl From<Ipv4Addr> for IpAddr {
    fn from(value: Ipv4Addr) -> Self {
        IpAddr::V4(value)
    }
}

impl From<Ipv6Addr> for IpAddr {
    fn from(value: Ipv6Addr) -> Self {
        IpAddr::V6(value)
    }
}

impl fmt::Display for IpAddr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            IpAddr::V4(a) => write!(f, "{a}"),
            IpAddr::V6(a) => write!(f, "{a}"),
        }
    }
}

/// A network interface: a name, an administrative up/down flag, and the set of
/// IP addresses assigned to it.
///
/// This is a plain value type; it performs no I/O and opens no sockets.
///
/// # Examples
///
/// ```
/// use nyx_net::{Interface, Ipv4Addr};
///
/// let mut eth = Interface::new("eth0");
/// assert!(!eth.up);
/// eth.bring_up();
/// eth.add_addr(Ipv4Addr::LOCALHOST);
/// assert!(eth.up);
/// assert_eq!(eth.addrs.len(), 1);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Interface {
    /// The interface name, e.g. `"eth0"` or `"lo"`.
    pub name: String,
    /// Whether the interface is administratively up.
    pub up: bool,
    /// The IP addresses assigned to the interface.
    pub addrs: Vec<IpAddr>,
}

impl Interface {
    /// Creates a new, administratively-down interface with no addresses.
    pub fn new(name: impl Into<String>) -> Self {
        Interface {
            name: name.into(),
            up: false,
            addrs: Vec::new(),
        }
    }

    /// Marks the interface as administratively up.
    pub fn bring_up(&mut self) {
        self.up = true;
    }

    /// Marks the interface as administratively down.
    pub fn bring_down(&mut self) {
        self.up = false;
    }

    /// Adds an address to the interface if it is not already present.
    ///
    /// Returns `true` if the address was newly added, `false` if it was a
    /// duplicate.
    pub fn add_addr(&mut self, addr: impl Into<IpAddr>) -> bool {
        let addr = addr.into();
        if self.addrs.contains(&addr) {
            false
        } else {
            self.addrs.push(addr);
            true
        }
    }

    /// Returns `true` if the interface has at least one non-loopback address
    /// and is administratively up.
    pub fn has_routable_addr(&self) -> bool {
        self.up && self.addrs.iter().any(|a| !a.is_loopback())
    }
}

/// A coarse description of an interface's or system's connectivity.
///
/// Ordered from least to most connected so the variants can be compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ConnectivityState {
    /// No usable network connectivity.
    Offline,
    /// Link-local / LAN connectivity only (no internet).
    Local,
    /// Full connectivity, including the wider internet.
    Online,
}

impl ConnectivityState {
    /// Returns `true` if any connectivity (local or online) is available.
    pub const fn is_connected(self) -> bool {
        !matches!(self, ConnectivityState::Offline)
    }
}

impl Default for ConnectivityState {
    fn default() -> Self {
        ConnectivityState::Offline
    }
}

impl fmt::Display for ConnectivityState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            ConnectivityState::Offline => "offline",
            ConnectivityState::Local => "local",
            ConnectivityState::Online => "online",
        };
        f.write_str(s)
    }
}

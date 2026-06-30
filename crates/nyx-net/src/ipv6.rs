//! A simple IPv6 address value type with `::` compression support.

use crate::error::ParseError;
use std::fmt;
use std::str::FromStr;

/// An IPv6 address, stored as eight 16-bit segments in network order.
///
/// This is a self-contained re-implementation rather than a re-export of
/// [`std::net::Ipv6Addr`]. Parsing supports the `::` zero-run compression
/// shorthand. Mixed `::ffff:1.2.3.4` IPv4-in-IPv6 notation is intentionally
/// not supported to keep the parser small and unambiguous.
///
/// # Examples
///
/// ```
/// use nyx_net::Ipv6Addr;
///
/// let ip: Ipv6Addr = "2001:db8::1".parse().unwrap();
/// assert_eq!(ip.segments()[0], 0x2001);
/// assert_eq!(ip.to_string(), "2001:db8::1");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Ipv6Addr {
    segments: [u16; 8],
}

impl Ipv6Addr {
    /// The unspecified address `::`.
    pub const UNSPECIFIED: Ipv6Addr = Ipv6Addr { segments: [0; 8] };
    /// The loopback address `::1`.
    pub const LOCALHOST: Ipv6Addr = Ipv6Addr { segments: [0, 0, 0, 0, 0, 0, 0, 1] };

    /// Creates an address from eight 16-bit segments.
    pub const fn new(segments: [u16; 8]) -> Self {
        Ipv6Addr { segments }
    }

    /// Returns the eight 16-bit segments of the address.
    pub const fn segments(self) -> [u16; 8] {
        self.segments
    }

    /// Returns `true` for the unspecified address `::`.
    pub fn is_unspecified(self) -> bool {
        self.segments == [0; 8]
    }

    /// Returns `true` for the loopback address `::1`.
    pub fn is_loopback(self) -> bool {
        self.segments == [0, 0, 0, 0, 0, 0, 0, 1]
    }

    /// Finds the longest run of consecutive zero segments (length >= 2),
    /// returning `(start, len)`. Used to choose where to place `::` on Display.
    fn longest_zero_run(&self) -> Option<(usize, usize)> {
        let mut best: Option<(usize, usize)> = None;
        let mut cur_start = 0usize;
        let mut cur_len = 0usize;
        for (i, &seg) in self.segments.iter().enumerate() {
            if seg == 0 {
                if cur_len == 0 {
                    cur_start = i;
                }
                cur_len += 1;
                let better = match best {
                    Some((_, bl)) => cur_len > bl,
                    None => true,
                };
                if better {
                    best = Some((cur_start, cur_len));
                }
            } else {
                cur_len = 0;
            }
        }
        best.filter(|&(_, len)| len >= 2)
    }
}

impl fmt::Display for Ipv6Addr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.longest_zero_run() {
            Some((start, len)) => {
                let end = start + len;
                for (i, &seg) in self.segments[..start].iter().enumerate() {
                    if i > 0 {
                        write!(f, ":")?;
                    }
                    write!(f, "{seg:x}")?;
                }
                write!(f, "::")?;
                for (i, &seg) in self.segments[end..].iter().enumerate() {
                    if i > 0 {
                        write!(f, ":")?;
                    }
                    write!(f, "{seg:x}")?;
                }
                Ok(())
            }
            None => {
                for (i, &seg) in self.segments.iter().enumerate() {
                    if i > 0 {
                        write!(f, ":")?;
                    }
                    write!(f, "{seg:x}")?;
                }
                Ok(())
            }
        }
    }
}

/// Parses a colon-separated list of hex segments (no `::`) into a vector.
fn parse_segment_list(s: &str) -> Result<Vec<u16>, ParseError> {
    if s.is_empty() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for part in s.split(':') {
        if part.is_empty() {
            // An empty field here means a stray colon, e.g. "1::2:" handled
            // by the caller, or "1:::2"; treat as malformed.
            return Err(ParseError::Malformed);
        }
        if part.len() > 4 || !part.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(ParseError::InvalidCharacter);
        }
        let value = u16::from_str_radix(part, 16).map_err(|_| ParseError::InvalidNumber)?;
        out.push(value);
    }
    Ok(out)
}

impl FromStr for Ipv6Addr {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s.is_empty() {
            return Err(ParseError::Empty);
        }

        // Split on the "::" compression marker. There may be at most one.
        let parts: Vec<&str> = s.split("::").collect();
        match parts.as_slice() {
            // No "::" present: a full eight-segment address.
            [whole] => {
                let segs = parse_segment_list(whole)?;
                if segs.len() != 8 {
                    return Err(ParseError::WrongFieldCount {
                        expected: 8,
                        found: segs.len(),
                    });
                }
                let mut segments = [0u16; 8];
                segments.copy_from_slice(&segs);
                Ok(Ipv6Addr { segments })
            }
            // Exactly one "::": expand the elided zero run.
            [head, tail] => {
                let head_segs = parse_segment_list(head)?;
                let tail_segs = parse_segment_list(tail)?;
                let total = head_segs.len() + tail_segs.len();
                if total > 7 {
                    // "::" must stand in for at least one zero segment.
                    return Err(ParseError::WrongFieldCount {
                        expected: 8,
                        found: total,
                    });
                }
                let mut segments = [0u16; 8];
                segments[..head_segs.len()].copy_from_slice(&head_segs);
                let tail_start = 8 - tail_segs.len();
                segments[tail_start..].copy_from_slice(&tail_segs);
                Ok(Ipv6Addr { segments })
            }
            // Two or more "::": malformed (e.g. "1:::2" or "::1::2").
            _ => Err(ParseError::Malformed),
        }
    }
}

//! Error type shared by all parsing operations in this crate.

use std::fmt;

/// Errors produced when parsing networking value types from text.
///
/// All parsing in `nyx-net` is fallible and never panics on bad input; a
/// [`ParseError`] is returned instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    /// The input was empty when a value was required.
    Empty,
    /// The input did not have the expected number of components
    /// (e.g. an IPv4 address needs exactly four octets).
    WrongFieldCount {
        /// Number of components that were expected.
        expected: usize,
        /// Number of components that were actually found.
        found: usize,
    },
    /// A numeric component could not be parsed or was out of range.
    InvalidNumber,
    /// A component contained characters that are not valid for the format.
    InvalidCharacter,
    /// A CIDR prefix length was larger than the address width allows.
    PrefixTooLong {
        /// The prefix length that was requested.
        prefix: u8,
        /// The maximum prefix length for the address family.
        max: u8,
    },
    /// The overall structure of the input was malformed
    /// (e.g. missing `/` in a CIDR, or too many `::` in IPv6).
    Malformed,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::Empty => write!(f, "empty input"),
            ParseError::WrongFieldCount { expected, found } => {
                write!(f, "wrong field count: expected {expected}, found {found}")
            }
            ParseError::InvalidNumber => write!(f, "invalid or out-of-range number"),
            ParseError::InvalidCharacter => write!(f, "invalid character in input"),
            ParseError::PrefixTooLong { prefix, max } => {
                write!(f, "prefix /{prefix} exceeds maximum /{max}")
            }
            ParseError::Malformed => write!(f, "malformed input"),
        }
    }
}

impl std::error::Error for ParseError {}

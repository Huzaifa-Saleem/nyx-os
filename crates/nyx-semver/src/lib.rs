//! Deterministic, `std`-only Semantic Versioning ([SemVer 2.0.0]) support for Nyx OS.
//!
//! This crate provides:
//!
//! * [`Version`] — a parsed semantic version with `major.minor.patch`, an optional
//!   pre-release identifier, and optional build metadata. Ordering follows
//!   SemVer §11 (numeric core first, then pre-release precedence; build metadata
//!   is ignored when comparing).
//! * [`Req`] — a version requirement supporting the comparator operators
//!   `^`, `~`, `>=`, `>`, `<`, `<=`, `=`, and the wildcard `*` (or a bare version).
//!
//! Everything is deterministic: no clocks, no randomness. Parsing is fallible and
//! never panics on malformed input — it returns [`ParseError`] instead.
//!
//! [SemVer 2.0.0]: https://semver.org/
//!
//! # Examples
//!
//! ```
//! use nyx_semver::{Version, Req};
//!
//! // Parse and compare versions.
//! let v = Version::parse("1.2.3-rc.1+build.5").unwrap();
//! assert_eq!(v.major, 1);
//! assert_eq!(v.pre.as_deref(), Some("rc.1"));
//! assert_eq!(v.build.as_deref(), Some("build.5"));
//!
//! // A pre-release sorts below its release.
//! assert!(Version::parse("1.2.3-rc.1").unwrap() < Version::parse("1.2.3").unwrap());
//!
//! // Requirement matching.
//! let req = Req::parse("^1.2.3").unwrap();
//! assert!(req.matches(&Version::parse("1.5.0").unwrap()));
//! assert!(!req.matches(&Version::parse("2.0.0").unwrap()));
//! ```

#![forbid(unsafe_code)]

use std::cmp::Ordering;
use std::fmt;

/// An error produced when parsing a [`Version`] or [`Req`] from a string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    /// The input was empty (or whitespace only) where a value was required.
    Empty,
    /// A numeric component (major/minor/patch) was missing.
    MissingField,
    /// A numeric component contained a non-digit, had a leading zero, or
    /// overflowed [`u64`].
    InvalidNumber,
    /// A pre-release or build identifier was empty or contained an illegal
    /// character (only `[0-9A-Za-z-]` are allowed).
    InvalidIdentifier,
    /// A requirement used an operator or syntax that is not recognized.
    InvalidRequirement,
    /// The input contained trailing characters that could not be parsed.
    TrailingCharacters,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let msg = match self {
            ParseError::Empty => "empty input",
            ParseError::MissingField => "missing version field",
            ParseError::InvalidNumber => "invalid numeric component",
            ParseError::InvalidIdentifier => "invalid pre-release or build identifier",
            ParseError::InvalidRequirement => "invalid version requirement",
            ParseError::TrailingCharacters => "unexpected trailing characters",
        };
        f.write_str(msg)
    }
}

impl std::error::Error for ParseError {}

/// A semantic version: `major.minor.patch` with optional pre-release and build
/// metadata.
///
/// # Ordering
///
/// Comparison follows SemVer §11:
///
/// 1. `major`, `minor`, `patch` are compared numerically.
/// 2. A version *with* a pre-release is **lower** than the same version without
///    one (`1.0.0-alpha < 1.0.0`).
/// 3. Pre-release precedence compares dot-separated identifiers left to right:
///    purely numeric identifiers compare numerically and rank below alphanumeric
///    ones; a larger set of identifiers (all earlier ones equal) ranks higher.
/// 4. Build metadata is **ignored** for ordering and equality of precedence
///    (but it is retained and printed by [`Display`](fmt::Display)).
///
/// Note: `PartialEq`/`Eq` are derived and therefore *do* consider build metadata
/// (two values are equal only if their build strings match too). Use
/// [`Version::cmp_precedence`] for SemVer precedence which ignores build.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Version {
    /// Major version. Incremented for incompatible API changes.
    pub major: u64,
    /// Minor version. Incremented for backwards-compatible feature additions.
    pub minor: u64,
    /// Patch version. Incremented for backwards-compatible bug fixes.
    pub patch: u64,
    /// Optional pre-release identifier, e.g. `Some("rc.1")` for `1.0.0-rc.1`.
    pub pre: Option<String>,
    /// Optional build metadata, e.g. `Some("build.5")` for `1.0.0+build.5`.
    pub build: Option<String>,
}

impl Version {
    /// Creates a new version with no pre-release or build metadata.
    pub fn new(major: u64, minor: u64, patch: u64) -> Self {
        Version {
            major,
            minor,
            patch,
            pre: None,
            build: None,
        }
    }

    /// Parses a version string such as `"1.2.3"`, `"1.2.3-rc.1"`, or
    /// `"1.2.3-rc.1+build.5"`.
    ///
    /// Surrounding ASCII whitespace is ignored. Numeric components must not have
    /// leading zeros (except the value `0` itself). Pre-release numeric
    /// identifiers also reject leading zeros, per the spec.
    ///
    /// # Errors
    ///
    /// Returns a [`ParseError`] describing why the input is not a valid version.
    pub fn parse(input: &str) -> Result<Self, ParseError> {
        let s = input.trim();
        if s.is_empty() {
            return Err(ParseError::Empty);
        }

        // Split off build metadata (everything after the first '+').
        let (core_and_pre, build) = match s.split_once('+') {
            Some((head, tail)) => (head, Some(tail)),
            None => (s, None),
        };

        // Split off pre-release (everything after the first '-').
        let (core, pre) = match core_and_pre.split_once('-') {
            Some((head, tail)) => (head, Some(tail)),
            None => (core_and_pre, None),
        };

        let mut fields = core.split('.');
        let major = parse_numeric_field(fields.next())?;
        let minor = parse_numeric_field(fields.next())?;
        let patch = parse_numeric_field(fields.next())?;
        if fields.next().is_some() {
            return Err(ParseError::TrailingCharacters);
        }

        let pre = match pre {
            Some(p) => Some(validate_pre_release(p)?),
            None => None,
        };
        let build = match build {
            Some(b) => Some(validate_build(b)?),
            None => None,
        };

        Ok(Version {
            major,
            minor,
            patch,
            pre,
            build,
        })
    }

    /// Compares two versions by SemVer **precedence**, ignoring build metadata.
    ///
    /// This is what [`Ord`] uses. It is exposed separately because the derived
    /// [`PartialEq`]/[`Eq`] consider build metadata while precedence does not.
    pub fn cmp_precedence(&self, other: &Self) -> Ordering {
        self.major
            .cmp(&other.major)
            .then_with(|| self.minor.cmp(&other.minor))
            .then_with(|| self.patch.cmp(&other.patch))
            .then_with(|| cmp_pre_release(self.pre.as_deref(), other.pre.as_deref()))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if let Some(pre) = &self.pre {
            write!(f, "-{pre}")?;
        }
        if let Some(build) = &self.build {
            write!(f, "+{build}")?;
        }
        Ok(())
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        self.cmp_precedence(other)
    }
}

/// Parses a single numeric `major`/`minor`/`patch` field.
fn parse_numeric_field(field: Option<&str>) -> Result<u64, ParseError> {
    let field = field.ok_or(ParseError::MissingField)?;
    parse_numeric(field)
}

/// Parses a non-negative integer with no leading zeros (except `"0"`).
fn parse_numeric(s: &str) -> Result<u64, ParseError> {
    if s.is_empty() {
        return Err(ParseError::MissingField);
    }
    if !s.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ParseError::InvalidNumber);
    }
    if s.len() > 1 && s.starts_with('0') {
        return Err(ParseError::InvalidNumber);
    }
    s.parse::<u64>().map_err(|_| ParseError::InvalidNumber)
}

/// Returns `true` if every byte is in the SemVer identifier set `[0-9A-Za-z-]`.
fn is_valid_identifier_chars(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// Validates a pre-release string (dot-separated identifiers). Numeric
/// identifiers must not have leading zeros.
fn validate_pre_release(s: &str) -> Result<String, ParseError> {
    for ident in s.split('.') {
        if !is_valid_identifier_chars(ident) {
            return Err(ParseError::InvalidIdentifier);
        }
        // Numeric identifiers may not contain leading zeros.
        if ident.bytes().all(|b| b.is_ascii_digit()) && ident.len() > 1 && ident.starts_with('0') {
            return Err(ParseError::InvalidIdentifier);
        }
    }
    Ok(s.to_string())
}

/// Validates a build-metadata string (dot-separated identifiers). Leading zeros
/// are permitted in build identifiers.
fn validate_build(s: &str) -> Result<String, ParseError> {
    for ident in s.split('.') {
        if !is_valid_identifier_chars(ident) {
            return Err(ParseError::InvalidIdentifier);
        }
    }
    Ok(s.to_string())
}

/// Compares pre-release fields per SemVer §11.3/§11.4.
///
/// Absence of a pre-release ranks **higher** (the release is greater than its
/// pre-releases).
fn cmp_pre_release(a: Option<&str>, b: Option<&str>) -> Ordering {
    match (a, b) {
        (None, None) => Ordering::Equal,
        // No pre-release > has pre-release.
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(a), Some(b)) => cmp_identifiers(a, b),
    }
}

/// Compares two non-empty pre-release strings by dotted-identifier precedence.
fn cmp_identifiers(a: &str, b: &str) -> Ordering {
    let mut ai = a.split('.');
    let mut bi = b.split('.');
    loop {
        match (ai.next(), bi.next()) {
            (None, None) => return Ordering::Equal,
            // A larger set of pre-release fields (all preceding equal) is greater.
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) => {
                let ord = cmp_single_identifier(x, y);
                if ord != Ordering::Equal {
                    return ord;
                }
            }
        }
    }
}

/// Compares a single pre-release identifier.
///
/// Numeric identifiers compare numerically and always rank *lower* than
/// alphanumeric identifiers.
fn cmp_single_identifier(a: &str, b: &str) -> Ordering {
    let a_num = a.bytes().all(|c| c.is_ascii_digit());
    let b_num = b.bytes().all(|c| c.is_ascii_digit());
    match (a_num, b_num) {
        (true, true) => {
            // Both numeric: compare as integers. Inputs were validated, but be
            // defensive — fall back to length/lexical on the (impossible) parse
            // failure rather than panicking.
            match (a.parse::<u64>(), b.parse::<u64>()) {
                (Ok(x), Ok(y)) => x.cmp(&y),
                _ => a.len().cmp(&b.len()).then_with(|| a.cmp(b)),
            }
        }
        // Numeric identifiers have lower precedence than alphanumeric.
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        (false, false) => a.cmp(b),
    }
}

/// A comparison operator used inside a [`Req`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    /// `=` — exactly this version.
    Exact,
    /// `>` — strictly greater.
    Greater,
    /// `>=` — greater or equal.
    GreaterEq,
    /// `<` — strictly less.
    Less,
    /// `<=` — less or equal.
    LessEq,
    /// `^` — compatible-with: same left-most non-zero component.
    Caret,
    /// `~` — approximately: allows patch-level (or minor, if no minor given)
    /// changes.
    Tilde,
    /// `*` or bare wildcard — matches any version.
    Wildcard,
}

/// A version requirement that can test whether a [`Version`] satisfies it.
///
/// Supported syntaxes (leading/trailing whitespace allowed):
///
/// | Syntax     | Meaning                                                        |
/// |------------|----------------------------------------------------------------|
/// | `*`        | any version                                                    |
/// | `1.2.3`    | exactly `1.2.3` (bare version is treated as `=`)               |
/// | `=1.2.3`   | exactly `1.2.3`                                                 |
/// | `>1.2.3`   | greater than `1.2.3`                                            |
/// | `>=1.2.3`  | greater than or equal to `1.2.3`                               |
/// | `<1.2.3`   | less than `1.2.3`                                               |
/// | `<=1.2.3`  | less than or equal to `1.2.3`                                  |
/// | `^1.2.3`   | `>=1.2.3, <2.0.0` (compatible release)                         |
/// | `~1.2.3`   | `>=1.2.3, <1.3.0` (approximately equivalent)                   |
///
/// Pre-release versions only satisfy a requirement when the requirement's own
/// bound carries a pre-release for the same `major.minor.patch`, matching the
/// common Cargo-style behavior.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Req {
    op: Op,
    /// The reference version. Unused (and a default) for [`Op::Wildcard`].
    version: Version,
}

impl Req {
    /// Returns a requirement that matches any version (`*`).
    pub fn any() -> Self {
        Req {
            op: Op::Wildcard,
            version: Version::new(0, 0, 0),
        }
    }

    /// Parses a requirement string such as `"^1.2.3"`, `">=1.0.0"`, `"*"`, or a
    /// bare `"1.2.3"`.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError::InvalidRequirement`] for unknown operators and
    /// other [`ParseError`] variants for a malformed version part.
    pub fn parse(input: &str) -> Result<Self, ParseError> {
        let s = input.trim();
        if s.is_empty() {
            return Err(ParseError::Empty);
        }

        if s == "*" {
            return Ok(Req::any());
        }

        // Determine the operator and the remaining version text.
        let (op, rest) = if let Some(rest) = s.strip_prefix(">=") {
            (Op::GreaterEq, rest)
        } else if let Some(rest) = s.strip_prefix("<=") {
            (Op::LessEq, rest)
        } else if let Some(rest) = s.strip_prefix('>') {
            (Op::Greater, rest)
        } else if let Some(rest) = s.strip_prefix('<') {
            (Op::Less, rest)
        } else if let Some(rest) = s.strip_prefix('^') {
            (Op::Caret, rest)
        } else if let Some(rest) = s.strip_prefix('~') {
            (Op::Tilde, rest)
        } else if let Some(rest) = s.strip_prefix('=') {
            (Op::Exact, rest)
        } else if s.starts_with(|c: char| c.is_ascii_digit()) {
            // Bare version: treat as an exact match.
            (Op::Exact, s)
        } else {
            return Err(ParseError::InvalidRequirement);
        };

        let rest = rest.trim();
        // A version must follow the operator; anything else (e.g. "~>1.2.3",
        // a doubled operator) is a malformed requirement, not a bad number.
        if !rest.starts_with(|c: char| c.is_ascii_digit()) {
            return Err(ParseError::InvalidRequirement);
        }
        let version = Version::parse(rest)?;
        Ok(Req { op, version })
    }

    /// Returns `true` if `v` satisfies this requirement.
    pub fn matches(&self, v: &Version) -> bool {
        match self.op {
            Op::Wildcard => true,
            Op::Exact => v.cmp_precedence(&self.version) == Ordering::Equal,
            Op::Greater => self.pre_ok(v) && v.cmp_precedence(&self.version) == Ordering::Greater,
            Op::GreaterEq => self.pre_ok(v) && v.cmp_precedence(&self.version) != Ordering::Less,
            Op::Less => self.pre_ok(v) && v.cmp_precedence(&self.version) == Ordering::Less,
            Op::LessEq => self.pre_ok(v) && v.cmp_precedence(&self.version) != Ordering::Greater,
            Op::Caret => self.matches_caret(v),
            Op::Tilde => self.matches_tilde(v),
        }
    }

    /// For range operators, a pre-release version is only allowed to satisfy the
    /// requirement when the bound itself is a pre-release of the same
    /// `major.minor.patch` core. This mirrors Cargo's behavior and prevents a
    /// surprising `1.0.0-alpha` from satisfying `<1.0.0`.
    fn pre_ok(&self, v: &Version) -> bool {
        if v.pre.is_none() {
            return true;
        }
        self.version.pre.is_some()
            && v.major == self.version.major
            && v.minor == self.version.minor
            && v.patch == self.version.patch
    }

    /// Upper-bound (exclusive) for a caret requirement.
    fn matches_caret(&self, v: &Version) -> bool {
        let lower = &self.version;
        if v.cmp_precedence(lower) == Ordering::Less {
            return false;
        }
        if !self.pre_ok(v) {
            return false;
        }
        let upper = if lower.major > 0 {
            Version::new(lower.major + 1, 0, 0)
        } else if lower.minor > 0 {
            Version::new(0, lower.minor + 1, 0)
        } else {
            Version::new(0, 0, lower.patch + 1)
        };
        // Compare against the upper bound by core only (upper has no pre).
        v.cmp_precedence(&upper) == Ordering::Less
    }

    /// Upper-bound (exclusive) for a tilde requirement.
    fn matches_tilde(&self, v: &Version) -> bool {
        let lower = &self.version;
        if v.cmp_precedence(lower) == Ordering::Less {
            return false;
        }
        if !self.pre_ok(v) {
            return false;
        }
        // `~1.2.3` => >=1.2.3, <1.3.0. We always have all three fields parsed,
        // so the upper bound bumps the minor.
        let upper = Version::new(lower.major, lower.minor + 1, 0);
        v.cmp_precedence(&upper) == Ordering::Less
    }
}

impl fmt::Display for Req {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.op {
            Op::Wildcard => f.write_str("*"),
            Op::Exact => write!(f, "={}", self.version),
            Op::Greater => write!(f, ">{}", self.version),
            Op::GreaterEq => write!(f, ">={}", self.version),
            Op::Less => write!(f, "<{}", self.version),
            Op::LessEq => write!(f, "<={}", self.version),
            Op::Caret => write!(f, "^{}", self.version),
            Op::Tilde => write!(f, "~{}", self.version),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_full_version() {
        let v = Version::parse("1.2.3-rc.1+build.5").unwrap();
        assert_eq!(v.major, 1);
        assert_eq!(v.minor, 2);
        assert_eq!(v.patch, 3);
        assert_eq!(v.pre.as_deref(), Some("rc.1"));
        assert_eq!(v.build.as_deref(), Some("build.5"));
    }

    #[test]
    fn parses_core_only_and_trims_whitespace() {
        let v = Version::parse("  10.0.0  ").unwrap();
        assert_eq!(v, Version::new(10, 0, 0));
        assert_eq!(v.pre, None);
        assert_eq!(v.build, None);
    }

    #[test]
    fn display_round_trips() {
        for s in ["1.2.3", "1.2.3-rc.1", "1.2.3+build.5", "0.0.0-alpha.1+x.7"] {
            let v = Version::parse(s).unwrap();
            assert_eq!(v.to_string(), s, "display mismatch for {s}");
        }
    }

    #[test]
    fn rejects_bad_input_without_panicking() {
        assert_eq!(Version::parse(""), Err(ParseError::Empty));
        assert_eq!(Version::parse("   "), Err(ParseError::Empty));
        assert_eq!(Version::parse("1.2"), Err(ParseError::MissingField));
        assert_eq!(Version::parse("1.2.3.4"), Err(ParseError::TrailingCharacters));
        assert_eq!(Version::parse("01.2.3"), Err(ParseError::InvalidNumber));
        assert_eq!(Version::parse("1.x.3"), Err(ParseError::InvalidNumber));
        // Leading-zero numeric pre-release identifier is illegal.
        assert_eq!(
            Version::parse("1.2.3-01"),
            Err(ParseError::InvalidIdentifier)
        );
        // Empty pre-release identifier.
        assert_eq!(
            Version::parse("1.2.3-rc..1"),
            Err(ParseError::InvalidIdentifier)
        );
        // Illegal character in build.
        assert_eq!(
            Version::parse("1.2.3+bu!ld"),
            Err(ParseError::InvalidIdentifier)
        );
    }

    #[test]
    fn core_numeric_ordering() {
        let mut vs = [
            Version::parse("1.0.0").unwrap(),
            Version::parse("2.0.0").unwrap(),
            Version::parse("2.1.0").unwrap(),
            Version::parse("2.1.1").unwrap(),
        ];
        vs.sort();
        let rendered: Vec<String> = vs.iter().map(|v| v.to_string()).collect();
        assert_eq!(rendered, ["1.0.0", "2.0.0", "2.1.0", "2.1.1"]);
    }

    #[test]
    fn pre_release_is_lower_than_release() {
        assert!(Version::parse("1.0.0-alpha").unwrap() < Version::parse("1.0.0").unwrap());
        assert!(Version::parse("1.0.0").unwrap() > Version::parse("1.0.0-rc.99").unwrap());
    }

    #[test]
    fn semver_spec_precedence_chain() {
        // From SemVer §11.4:
        // 1.0.0-alpha < 1.0.0-alpha.1 < 1.0.0-alpha.beta < 1.0.0-beta
        //   < 1.0.0-beta.2 < 1.0.0-beta.11 < 1.0.0-rc.1 < 1.0.0
        let ordered = [
            "1.0.0-alpha",
            "1.0.0-alpha.1",
            "1.0.0-alpha.beta",
            "1.0.0-beta",
            "1.0.0-beta.2",
            "1.0.0-beta.11",
            "1.0.0-rc.1",
            "1.0.0",
        ];
        for pair in ordered.windows(2) {
            let a = Version::parse(pair[0]).unwrap();
            let b = Version::parse(pair[1]).unwrap();
            assert!(a < b, "{} should be < {}", pair[0], pair[1]);
            assert!(b > a, "{} should be > {}", pair[1], pair[0]);
        }
    }

    #[test]
    fn numeric_identifier_lower_than_alphanumeric() {
        // §11.4.3: numeric identifiers always have lower precedence.
        assert!(
            Version::parse("1.0.0-1").unwrap() < Version::parse("1.0.0-alpha").unwrap()
        );
        // §11.4.1: numeric identifiers compare numerically (11 > 2).
        assert!(
            Version::parse("1.0.0-2").unwrap() < Version::parse("1.0.0-11").unwrap()
        );
    }

    #[test]
    fn build_metadata_ignored_in_precedence() {
        let a = Version::parse("1.0.0+build.1").unwrap();
        let b = Version::parse("1.0.0+build.999").unwrap();
        // Equal precedence even though build strings differ.
        assert_eq!(a.cmp_precedence(&b), Ordering::Equal);
        assert_eq!(a.cmp(&b), Ordering::Equal);
        // Derived PartialEq still distinguishes them.
        assert_ne!(a, b);
    }

    #[test]
    fn caret_requirement() {
        let req = Req::parse("^1.2.3").unwrap();
        assert!(req.matches(&Version::parse("1.2.3").unwrap()));
        assert!(req.matches(&Version::parse("1.5.0").unwrap()));
        assert!(req.matches(&Version::parse("1.99.99").unwrap()));
        assert!(!req.matches(&Version::parse("1.2.2").unwrap()));
        assert!(!req.matches(&Version::parse("2.0.0").unwrap()));

        // Caret with leading-zero major pins the minor.
        let req0 = Req::parse("^0.2.3").unwrap();
        assert!(req0.matches(&Version::parse("0.2.9").unwrap()));
        assert!(!req0.matches(&Version::parse("0.3.0").unwrap()));

        // Caret with 0.0.x pins the patch exactly.
        let req00 = Req::parse("^0.0.3").unwrap();
        assert!(req00.matches(&Version::parse("0.0.3").unwrap()));
        assert!(!req00.matches(&Version::parse("0.0.4").unwrap()));
    }

    #[test]
    fn tilde_requirement() {
        let req = Req::parse("~1.2.3").unwrap();
        assert!(req.matches(&Version::parse("1.2.3").unwrap()));
        assert!(req.matches(&Version::parse("1.2.99").unwrap()));
        assert!(!req.matches(&Version::parse("1.3.0").unwrap()));
        assert!(!req.matches(&Version::parse("1.2.2").unwrap()));
    }

    #[test]
    fn comparator_and_wildcard_requirements() {
        let v = Version::parse("1.2.3").unwrap();

        assert!(Req::parse(">=1.2.3").unwrap().matches(&v));
        assert!(Req::parse(">1.2.2").unwrap().matches(&v));
        assert!(!Req::parse(">1.2.3").unwrap().matches(&v));
        assert!(Req::parse("<2.0.0").unwrap().matches(&v));
        assert!(!Req::parse("<1.2.3").unwrap().matches(&v));
        assert!(Req::parse("<=1.2.3").unwrap().matches(&v));

        // Exact, bare and `=` are equivalent.
        assert!(Req::parse("=1.2.3").unwrap().matches(&v));
        assert!(Req::parse("1.2.3").unwrap().matches(&v));
        assert!(!Req::parse("1.2.4").unwrap().matches(&v));

        // Wildcard matches anything.
        assert!(Req::parse("*").unwrap().matches(&v));
        assert!(Req::parse("*").unwrap().matches(&Version::parse("9.9.9").unwrap()));
    }

    #[test]
    fn pre_release_matching_rules() {
        // A pre-release only satisfies a bound that also carries a pre-release
        // on the same core.
        let req = Req::parse(">=1.2.3-rc.1").unwrap();
        assert!(req.matches(&Version::parse("1.2.3-rc.2").unwrap()));
        assert!(req.matches(&Version::parse("1.2.3").unwrap()));

        // An unrelated pre-release does NOT satisfy a non-pre bound.
        let req2 = Req::parse(">=1.2.3").unwrap();
        assert!(!req2.matches(&Version::parse("1.3.0-alpha").unwrap()));
        assert!(req2.matches(&Version::parse("1.3.0").unwrap()));

        // Caret excludes unrelated pre-releases.
        let caret = Req::parse("^1.2.3").unwrap();
        assert!(!caret.matches(&Version::parse("1.5.0-beta").unwrap()));
        assert!(caret.matches(&Version::parse("1.5.0").unwrap()));
    }

    #[test]
    fn requirement_parse_errors() {
        assert_eq!(Req::parse(""), Err(ParseError::Empty));
        assert_eq!(Req::parse("~>1.2.3"), Err(ParseError::InvalidRequirement));
        assert_eq!(Req::parse("foo"), Err(ParseError::InvalidRequirement));
        // Operator present but version malformed.
        assert_eq!(Req::parse(">=1.2"), Err(ParseError::MissingField));
    }

    #[test]
    fn requirement_display_round_trips() {
        for s in ["*", "=1.2.3", ">1.0.0", ">=1.0.0", "<2.0.0", "<=2.0.0", "^1.2.3", "~1.2.3"] {
            let req = Req::parse(s).unwrap();
            assert_eq!(req.to_string(), s, "req display mismatch for {s}");
        }
    }

    #[test]
    fn error_display_is_human_readable() {
        assert_eq!(ParseError::Empty.to_string(), "empty input");
        assert_eq!(
            ParseError::InvalidRequirement.to_string(),
            "invalid version requirement"
        );
    }
}

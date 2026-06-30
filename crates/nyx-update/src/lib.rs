//! A deterministic, network-free software-update model for Nyx OS.
//!
//! This crate models update channels, semantic-ish versions, releases, and an
//! [`Updater`] that decides whether a newer release is available on the active
//! [`Channel`]. All logic is pure: there is no wall-clock, no randomness, and no
//! network. Time and identity are never consulted — decisions depend only on the
//! versions and channels supplied as inputs.
//!
//! # Example
//!
//! ```
//! use nyx_update::{Channel, Release, Updater, Version};
//!
//! let catalog = vec![
//!     Release::new(Version::new(1, 2, 0), Channel::Stable, "stable bugfixes"),
//!     Release::new(Version::new(1, 3, 0), Channel::Beta, "beta features"),
//! ];
//!
//! let mut updater = Updater::new(Version::new(1, 2, 0), Channel::Stable, catalog);
//! assert!(!updater.is_update_available());
//!
//! // Switching to the Beta channel exposes a newer release.
//! updater.set_channel(Channel::Beta);
//! let next = updater.available().unwrap();
//! assert_eq!(next.version, Version::new(1, 3, 0));
//! ```

#![forbid(unsafe_code)]

use std::cmp::Ordering;
use std::fmt;

/// A release distribution channel, ordered from most to least stable.
///
/// The ordering (`Stable < Beta < Nightly`) reflects increasing risk, not
/// preference. The [`Updater`] only ever considers releases whose channel
/// matches the active channel exactly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Channel {
    /// The stable channel: thoroughly tested, lowest risk.
    Stable,
    /// The beta channel: preview features, moderate risk.
    Beta,
    /// The nightly channel: bleeding edge, highest risk.
    Nightly,
}

impl Channel {
    /// Returns the lowercase canonical name of the channel.
    ///
    /// ```
    /// use nyx_update::Channel;
    /// assert_eq!(Channel::Beta.as_str(), "beta");
    /// ```
    pub fn as_str(&self) -> &'static str {
        match self {
            Channel::Stable => "stable",
            Channel::Beta => "beta",
            Channel::Nightly => "nightly",
        }
    }

    /// Parses a channel from its canonical name (case-insensitive).
    ///
    /// Returns [`None`] if the name does not match a known channel.
    ///
    /// ```
    /// use nyx_update::Channel;
    /// assert_eq!(Channel::parse("Nightly"), Some(Channel::Nightly));
    /// assert_eq!(Channel::parse("dev"), None);
    /// ```
    pub fn parse(name: &str) -> Option<Channel> {
        match name.trim().to_ascii_lowercase().as_str() {
            "stable" => Some(Channel::Stable),
            "beta" => Some(Channel::Beta),
            "nightly" => Some(Channel::Nightly),
            _ => None,
        }
    }
}

impl fmt::Display for Channel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Errors that can occur while parsing a [`Version`] from text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VersionParseError {
    /// The input did not have exactly three dot-separated components.
    WrongComponentCount {
        /// The number of components actually found.
        found: usize,
    },
    /// A component was empty or contained non-digit characters.
    InvalidComponent {
        /// The zero-based index of the offending component (0=major, 1=minor, 2=patch).
        index: usize,
    },
}

impl fmt::Display for VersionParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VersionParseError::WrongComponentCount { found } => write!(
                f,
                "expected 3 dot-separated components, found {found}"
            ),
            VersionParseError::InvalidComponent { index } => {
                write!(f, "component {index} is not a valid non-negative integer")
            }
        }
    }
}

impl std::error::Error for VersionParseError {}

/// A simple `major.minor.patch` version number.
///
/// Ordering is lexicographic over `(major, minor, patch)`, matching the usual
/// intuition that `1.2.0 < 1.10.0 < 2.0.0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Version {
    /// The major version component.
    pub major: u64,
    /// The minor version component.
    pub minor: u64,
    /// The patch version component.
    pub patch: u64,
}

impl Version {
    /// Creates a new version from its three components.
    ///
    /// ```
    /// use nyx_update::Version;
    /// let v = Version::new(1, 4, 2);
    /// assert_eq!(v.major, 1);
    /// ```
    pub fn new(major: u64, minor: u64, patch: u64) -> Version {
        Version {
            major,
            minor,
            patch,
        }
    }

    /// Parses a version of the form `"major.minor.patch"`.
    ///
    /// Each component must be a non-negative base-10 integer with no sign,
    /// whitespace, or extra characters. Returns a [`VersionParseError`] on any
    /// malformed input rather than panicking.
    ///
    /// ```
    /// use nyx_update::Version;
    /// assert_eq!(Version::parse("2.0.5"), Ok(Version::new(2, 0, 5)));
    /// assert!(Version::parse("2.0").is_err());
    /// assert!(Version::parse("2.0.x").is_err());
    /// ```
    pub fn parse(s: &str) -> Result<Version, VersionParseError> {
        let parts: Vec<&str> = s.split('.').collect();
        if parts.len() != 3 {
            return Err(VersionParseError::WrongComponentCount { found: parts.len() });
        }
        let mut nums = [0u64; 3];
        for (index, part) in parts.iter().enumerate() {
            // Reject empty, signed, or whitespace-padded components: u64::from_str
            // already rejects '+', '-', whitespace, and non-digit characters.
            let value = part
                .parse::<u64>()
                .map_err(|_| VersionParseError::InvalidComponent { index })?;
            nums[index] = value;
        }
        Ok(Version::new(nums[0], nums[1], nums[2]))
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch).cmp(&(other.major, other.minor, other.patch))
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// A published release: a version on a channel, with human-readable notes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// The version this release ships.
    pub version: Version,
    /// The channel this release was published on.
    pub channel: Channel,
    /// Free-form release notes.
    pub notes: String,
}

impl Release {
    /// Creates a new release. The `notes` accepts anything convertible to a
    /// [`String`].
    ///
    /// ```
    /// use nyx_update::{Channel, Release, Version};
    /// let r = Release::new(Version::new(1, 0, 0), Channel::Stable, "initial");
    /// assert_eq!(r.channel, Channel::Stable);
    /// ```
    pub fn new(version: Version, channel: Channel, notes: impl Into<String>) -> Release {
        Release {
            version,
            channel,
            notes: notes.into(),
        }
    }
}

/// Tracks the installed version and active channel against a catalog of
/// releases, and decides whether an update is available.
///
/// An update is "available" when the catalog contains a release on the active
/// channel whose version is strictly newer than the current version. Releases
/// on other channels are ignored. The decision is fully deterministic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Updater {
    current: Version,
    channel: Channel,
    catalog: Vec<Release>,
}

impl Updater {
    /// Creates an updater with the given current version, active channel, and
    /// catalog of available releases.
    pub fn new(current: Version, channel: Channel, catalog: Vec<Release>) -> Updater {
        Updater {
            current,
            channel,
            catalog,
        }
    }

    /// Returns the currently installed version.
    pub fn current(&self) -> Version {
        self.current
    }

    /// Returns the active channel.
    pub fn channel(&self) -> Channel {
        self.channel
    }

    /// Returns the full catalog of releases known to this updater.
    pub fn catalog(&self) -> &[Release] {
        &self.catalog
    }

    /// Switches the active channel. Future queries consider only releases on the
    /// newly selected channel.
    ///
    /// ```
    /// use nyx_update::{Channel, Updater, Version};
    /// let mut u = Updater::new(Version::new(1, 0, 0), Channel::Stable, vec![]);
    /// u.set_channel(Channel::Nightly);
    /// assert_eq!(u.channel(), Channel::Nightly);
    /// ```
    pub fn set_channel(&mut self, channel: Channel) {
        self.channel = channel;
    }

    /// Returns the newest release on the active channel that is strictly newer
    /// than the current version, or [`None`] if no such release exists.
    ///
    /// When several catalog entries share the highest version, the first such
    /// entry in catalog order is returned, keeping the result deterministic.
    pub fn available(&self) -> Option<&Release> {
        let mut best: Option<&Release> = None;
        for release in &self.catalog {
            if release.channel != self.channel || release.version <= self.current {
                continue;
            }
            match best {
                Some(current_best) if current_best.version >= release.version => {}
                _ => best = Some(release),
            }
        }
        best
    }

    /// Returns `true` if [`available`](Self::available) would yield a release.
    pub fn is_update_available(&self) -> bool {
        self.available().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_catalog() -> Vec<Release> {
        vec![
            Release::new(Version::new(1, 0, 0), Channel::Stable, "1.0 stable"),
            Release::new(Version::new(1, 1, 0), Channel::Stable, "1.1 stable"),
            Release::new(Version::new(1, 2, 0), Channel::Beta, "1.2 beta"),
            Release::new(Version::new(2, 0, 0), Channel::Nightly, "2.0 nightly"),
        ]
    }

    #[test]
    fn version_parse_valid() {
        assert_eq!(Version::parse("1.2.3"), Ok(Version::new(1, 2, 3)));
        assert_eq!(Version::parse("0.0.0"), Ok(Version::new(0, 0, 0)));
        assert_eq!(
            Version::parse("10.20.30"),
            Ok(Version::new(10, 20, 30))
        );
    }

    #[test]
    fn version_parse_rejects_bad_input_without_panicking() {
        assert_eq!(
            Version::parse("1.2"),
            Err(VersionParseError::WrongComponentCount { found: 2 })
        );
        assert_eq!(
            Version::parse("1.2.3.4"),
            Err(VersionParseError::WrongComponentCount { found: 4 })
        );
        assert_eq!(
            Version::parse("1.x.3"),
            Err(VersionParseError::InvalidComponent { index: 1 })
        );
        assert_eq!(
            Version::parse("1..3"),
            Err(VersionParseError::InvalidComponent { index: 1 })
        );
        // Signs and whitespace are not valid components.
        assert!(Version::parse("-1.0.0").is_err());
        assert!(Version::parse("1. 0.0").is_err());
    }

    #[test]
    fn version_ordering_is_component_wise() {
        assert!(Version::new(1, 2, 0) < Version::new(1, 10, 0));
        assert!(Version::new(1, 10, 0) < Version::new(2, 0, 0));
        assert!(Version::new(1, 0, 1) > Version::new(1, 0, 0));
        assert_eq!(Version::new(1, 0, 0), Version::new(1, 0, 0));
    }

    #[test]
    fn version_roundtrips_through_display() {
        let v = Version::new(3, 14, 159);
        assert_eq!(v.to_string(), "3.14.159");
        assert_eq!(Version::parse(&v.to_string()), Ok(v));
    }

    #[test]
    fn channel_parse_and_display() {
        assert_eq!(Channel::parse("stable"), Some(Channel::Stable));
        assert_eq!(Channel::parse("  BETA "), Some(Channel::Beta));
        assert_eq!(Channel::parse("nightly"), Some(Channel::Nightly));
        assert_eq!(Channel::parse("alpha"), None);
        assert_eq!(Channel::Nightly.to_string(), "nightly");
    }

    #[test]
    fn channel_ordering_reflects_risk() {
        assert!(Channel::Stable < Channel::Beta);
        assert!(Channel::Beta < Channel::Nightly);
    }

    #[test]
    fn no_update_when_current_is_newest_on_channel() {
        let updater = Updater::new(Version::new(1, 1, 0), Channel::Stable, sample_catalog());
        assert!(!updater.is_update_available());
        assert_eq!(updater.available(), None);
    }

    #[test]
    fn finds_newest_strictly_newer_release_on_channel() {
        let updater = Updater::new(Version::new(1, 0, 0), Channel::Stable, sample_catalog());
        let release = updater.available().expect("an update should be available");
        assert_eq!(release.version, Version::new(1, 1, 0));
        assert!(updater.is_update_available());
    }

    #[test]
    fn switching_channel_changes_available_release() {
        let mut updater =
            Updater::new(Version::new(1, 1, 0), Channel::Stable, sample_catalog());
        // Nothing newer on stable.
        assert_eq!(updater.available(), None);

        updater.set_channel(Channel::Beta);
        assert_eq!(updater.available().unwrap().version, Version::new(1, 2, 0));

        updater.set_channel(Channel::Nightly);
        assert_eq!(updater.available().unwrap().version, Version::new(2, 0, 0));
        assert_eq!(updater.channel(), Channel::Nightly);
    }

    #[test]
    fn ignores_releases_on_other_channels() {
        // Current is 1.1.0 stable; the only newer entries are on beta/nightly.
        let updater = Updater::new(Version::new(1, 1, 0), Channel::Stable, sample_catalog());
        assert!(!updater.is_update_available());
    }

    #[test]
    fn empty_catalog_yields_no_update() {
        let updater = Updater::new(Version::new(0, 1, 0), Channel::Stable, vec![]);
        assert_eq!(updater.available(), None);
        assert!(!updater.is_update_available());
    }

    #[test]
    fn duplicate_top_version_returns_first_in_catalog_order() {
        let catalog = vec![
            Release::new(Version::new(2, 0, 0), Channel::Stable, "first 2.0"),
            Release::new(Version::new(2, 0, 0), Channel::Stable, "second 2.0"),
        ];
        let updater = Updater::new(Version::new(1, 0, 0), Channel::Stable, catalog);
        let release = updater.available().unwrap();
        assert_eq!(release.notes, "first 2.0");
    }

    #[test]
    fn available_is_deterministic_across_calls() {
        let updater = Updater::new(Version::new(1, 0, 0), Channel::Stable, sample_catalog());
        let first = updater.available().cloned();
        let second = updater.available().cloned();
        assert_eq!(first, second);
    }
}

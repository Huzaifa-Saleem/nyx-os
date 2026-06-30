//! The `.nyx` package manifest.
//!
//! A Nyx app ships a manifest that declares who it is, what kind of binary it
//! carries, and — the security-critical part — exactly which capabilities it
//! requests, each with a human reason. The manifest is the contract the
//! [permission broker](nyx_core::PermissionBroker) enforces: an app gets the
//! authority it declared and nothing more.
//!
//! ```toml
//! [package]
//! id = "io.nyx.notes"
//! name = "Nyx Notes"
//! version = "1.0.0"
//!
//! [binary]
//! format = "native"        # native | windows | macos
//! entry = "bin/notes"
//!
//! [[capabilities]]
//! scope = "files"
//! access = "read_write"
//! selector = "~/Documents/Notes"
//! reason = "Store and edit your notes"
//!
//! [[capabilities]]
//! scope = "network"
//! access = "send"
//! reason = "Sync notes between devices"
//! ```

use serde::Deserialize;

use nyx_core::{Access, Capability, Scope, Subject};

/// Error from loading a manifest.
#[derive(Debug)]
pub enum PkgError {
    Toml(toml::de::Error),
}

impl std::fmt::Display for PkgError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PkgError::Toml(e) => write!(f, "invalid manifest: {e}"),
        }
    }
}

impl std::error::Error for PkgError {}

/// The kind of executable a package carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BinaryFormat {
    /// A native Nyx binary.
    Native,
    /// A Windows PE — run via Prism.
    Windows,
    /// A macOS Mach-O — run via Mirage.
    Macos,
}

/// Identity of the package.
#[derive(Clone, Debug, Deserialize)]
pub struct PackageInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub authors: Vec<String>,
}

/// The carried binary.
#[derive(Clone, Debug, Deserialize)]
pub struct BinarySpec {
    pub format: BinaryFormat,
    #[serde(default)]
    pub entry: String,
}

/// A single declared capability plus the reason shown to the user.
#[derive(Clone, Debug, Deserialize)]
pub struct CapabilityRequest {
    pub scope: Scope,
    pub access: Access,
    /// Restrict to a single named instance (path, mailbox, …). Absent = all.
    #[serde(default)]
    pub selector: Option<String>,
    #[serde(default)]
    pub reason: String,
}

impl CapabilityRequest {
    /// The concrete [`Capability`] this request maps to.
    pub fn capability(&self) -> Capability {
        match &self.selector {
            Some(name) => Capability::named(self.scope, self.access, name.clone()),
            None => Capability::new(self.scope, self.access),
        }
    }
}

/// A parsed `.nyx` manifest.
#[derive(Clone, Debug, Deserialize)]
pub struct Manifest {
    pub package: PackageInfo,
    pub binary: BinarySpec,
    #[serde(default)]
    pub capabilities: Vec<CapabilityRequest>,
}

impl Manifest {
    pub fn from_toml(src: &str) -> Result<Manifest, PkgError> {
        toml::from_str(src).map_err(PkgError::Toml)
    }

    /// The principal this package runs as.
    pub fn subject(&self) -> Subject {
        Subject::app(self.package.id.clone())
    }

    /// Every declared capability paired with its reason.
    pub fn requested(&self) -> impl Iterator<Item = (Capability, &str)> {
        self.capabilities
            .iter()
            .map(|c| (c.capability(), c.reason.as_str()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRC: &str = r#"
        [package]
        id = "io.nyx.notes"
        name = "Nyx Notes"
        version = "1.0.0"
        authors = ["Nyx"]

        [binary]
        format = "native"
        entry = "bin/notes"

        [[capabilities]]
        scope = "files"
        access = "read_write"
        selector = "~/Documents/Notes"
        reason = "Store your notes"

        [[capabilities]]
        scope = "network"
        access = "send"
        reason = "Sync"
    "#;

    #[test]
    fn parses_manifest() {
        let m = Manifest::from_toml(SRC).unwrap();
        assert_eq!(m.package.id, "io.nyx.notes");
        assert_eq!(m.binary.format, BinaryFormat::Native);
        assert_eq!(m.capabilities.len(), 2);
        assert_eq!(m.subject().id, "io.nyx.notes");
    }

    #[test]
    fn capability_conversion() {
        let m = Manifest::from_toml(SRC).unwrap();
        let caps: Vec<_> = m.requested().collect();
        // Files cap is scoped to a named selector.
        assert_eq!(caps[0].0, Capability::named(Scope::Files, Access::ReadWrite, "~/Documents/Notes"));
        // Network cap is broad.
        assert_eq!(caps[1].0, Capability::new(Scope::Network, Access::Send));
        assert_eq!(caps[1].1, "Sync");
    }

    #[test]
    fn rejects_unknown_scope() {
        let bad = r#"
            [package]
            id = "x"
            name = "x"
            version = "1"
            [binary]
            format = "native"
            [[capabilities]]
            scope = "telepathy"
            access = "read"
        "#;
        assert!(Manifest::from_toml(bad).is_err());
    }
}

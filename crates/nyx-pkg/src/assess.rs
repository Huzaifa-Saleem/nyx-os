//! Install-time assessment: turn a manifest into the consent prompts the OS
//! must show, and judge whether the carried binary can actually run.

use nyx_compat::{parse, parse_macho, ApiCoverage, Mirage, Prism};
use nyx_core::{Capability, Decision, Duration, PermissionBroker, Subject};

use crate::manifest::{BinaryFormat, Manifest};

/// One capability the installer will ask the user about.
#[derive(Clone, Debug)]
pub struct InstallPrompt {
    pub capability: Capability,
    pub reason: String,
    /// True if a standing grant already covers this (no prompt needed).
    pub already_granted: bool,
}

/// The plan the OS would present when installing a package.
#[derive(Clone, Debug)]
pub struct InstallReport {
    pub subject: Subject,
    pub prompts: Vec<InstallPrompt>,
}

impl InstallReport {
    /// How many capabilities still require the user's consent.
    pub fn needs_consent(&self) -> usize {
        self.prompts.iter().filter(|p| !p.already_granted).count()
    }
}

/// Evaluate each declared capability against the broker's current state,
/// producing the install consent plan (without mutating anything).
pub fn plan_install(manifest: &Manifest, broker: &PermissionBroker) -> InstallReport {
    let subject = manifest.subject();
    let prompts = manifest
        .capabilities
        .iter()
        .map(|c| {
            let capability = c.capability();
            let already_granted =
                matches!(broker.evaluate(&subject, &capability), Decision::Allow);
            InstallPrompt {
                capability,
                reason: c.reason.clone(),
                already_granted,
            }
        })
        .collect();
    InstallReport { subject, prompts }
}

/// Grant every declared capability (the user accepted the install prompt).
pub fn approve_all(manifest: &Manifest, broker: &mut PermissionBroker, duration: Duration) {
    let subject = manifest.subject();
    for c in &manifest.capabilities {
        broker.grant(&subject, c.capability(), duration);
    }
}

/// The verdict on whether a package's binary can run on Nyx today.
#[derive(Clone, Debug)]
pub enum CompatVerdict {
    /// A native Nyx binary — runs directly.
    Native,
    /// A Windows PE assessed against Prism.
    Windows(ApiCoverage),
    /// A macOS Mach-O assessed against Mirage.
    Macos(ApiCoverage),
    /// The binary could not be parsed.
    ParseError(String),
}

impl CompatVerdict {
    pub fn is_runnable(&self) -> bool {
        match self {
            CompatVerdict::Native => true,
            CompatVerdict::Windows(c) | CompatVerdict::Macos(c) => c.is_runnable(),
            CompatVerdict::ParseError(_) => false,
        }
    }
}

/// Assess a package's carried binary according to its declared format.
pub fn assess_binary(format: BinaryFormat, bytes: &[u8]) -> CompatVerdict {
    match format {
        BinaryFormat::Native => CompatVerdict::Native,
        BinaryFormat::Windows => match parse(bytes) {
            Ok(pe) => CompatVerdict::Windows(Prism::new().assess(&pe)),
            Err(e) => CompatVerdict::ParseError(e.to_string()),
        },
        BinaryFormat::Macos => match parse_macho(bytes) {
            Ok(mo) => CompatVerdict::Macos(Mirage::new().assess(&mo)),
            Err(e) => CompatVerdict::ParseError(e.to_string()),
        },
    }
}

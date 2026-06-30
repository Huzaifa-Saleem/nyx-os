//! # nyx-pkg — the `.nyx` package format
//!
//! A `.nyx` package is an app plus a **manifest** that declares its identity,
//! the kind of binary it carries (native, Windows, or macOS), and the exact
//! capabilities it requests — each with a human reason. This crate parses that
//! manifest and closes the loop between **packaging**, the
//! [permission broker](nyx_core), and the
//! [compatibility layers](nyx_compat):
//!
//! - [`plan_install`] turns the manifest's declared capabilities into the
//!   consent prompts the installer must show.
//! - [`assess_binary`] judges whether the carried binary can actually run
//!   today, routing PE images through Prism and Mach-O images through Mirage.
//!
//! ```
//! use nyx_pkg::Manifest;
//!
//! let m = Manifest::from_toml(r#"
//!     [package]
//!     id = "io.nyx.notes"
//!     name = "Nyx Notes"
//!     version = "1.0.0"
//!
//!     [binary]
//!     format = "native"
//!     entry = "bin/notes"
//!
//!     [[capabilities]]
//!     scope = "files"
//!     access = "read_write"
//!     reason = "Store your notes"
//! "#).unwrap();
//!
//! assert_eq!(m.package.name, "Nyx Notes");
//! assert_eq!(m.capabilities.len(), 1);
//! for (capability, reason) in m.requested() {
//!     println!("requests {capability} — {reason}");
//! }
//! ```

mod assess;
mod manifest;

pub use assess::{
    approve_all, assess_binary, plan_install, CompatVerdict, InstallPrompt, InstallReport,
};
pub use manifest::{
    BinaryFormat, BinarySpec, CapabilityRequest, Manifest, PackageInfo, PkgError,
};

#[cfg(test)]
mod tests {
    use super::*;
    use nyx_core::{Duration, PermissionBroker};

    const MANIFEST: &str = r#"
        [package]
        id = "io.nyx.notes"
        name = "Nyx Notes"
        version = "1.0.0"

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
        reason = "Sync between devices"
    "#;

    #[test]
    fn install_consent_flow() {
        let m = Manifest::from_toml(MANIFEST).unwrap();
        let mut broker = PermissionBroker::new();

        // Before install: both capabilities need consent.
        let plan = plan_install(&m, &broker);
        assert_eq!(plan.prompts.len(), 2);
        assert_eq!(plan.needs_consent(), 2);

        // The user accepts; we grant everything for the session.
        approve_all(&m, &mut broker, Duration::Always);

        // After install: nothing left to prompt.
        let plan2 = plan_install(&m, &broker);
        assert_eq!(plan2.needs_consent(), 0);
    }

    #[test]
    fn native_binary_is_runnable() {
        let v = assess_binary(BinaryFormat::Native, &[]);
        assert!(matches!(v, CompatVerdict::Native));
        assert!(v.is_runnable());
    }

    #[test]
    fn windows_garbage_is_parse_error() {
        let v = assess_binary(BinaryFormat::Windows, b"definitely not a PE file");
        assert!(matches!(v, CompatVerdict::ParseError(_)));
        assert!(!v.is_runnable());
    }

    #[test]
    fn macos_binary_assessed_via_mirage() {
        let v = assess_binary(BinaryFormat::Macos, &tiny_macho());
        match v {
            CompatVerdict::Macos(cov) => {
                assert_eq!(cov.total, 1); // only libSystem linked
                assert!(cov.is_runnable());
            }
            other => panic!("expected Macos verdict, got {other:?}"),
        }
    }

    // A minimal arm64 Mach-O executable linking only libSystem.
    fn tiny_macho() -> Vec<u8> {
        fn pu32(v: &mut Vec<u8>, x: u32) {
            v.extend_from_slice(&x.to_le_bytes());
        }
        fn pu64(v: &mut Vec<u8>, x: u64) {
            v.extend_from_slice(&x.to_le_bytes());
        }
        let mut name = b"/usr/lib/libSystem.B.dylib".to_vec();
        name.push(0);
        let mut total = 24 + name.len();
        while total % 8 != 0 {
            name.push(0);
            total += 1;
        }
        let mut cmds = Vec::new();
        pu32(&mut cmds, 0x0C); // LC_LOAD_DYLIB
        pu32(&mut cmds, total as u32);
        pu32(&mut cmds, 24);
        pu32(&mut cmds, 0);
        pu32(&mut cmds, 0);
        pu32(&mut cmds, 0);
        cmds.extend_from_slice(&name);
        pu32(&mut cmds, 0x8000_0028); // LC_MAIN
        pu32(&mut cmds, 24);
        pu64(&mut cmds, 0x3000);
        pu64(&mut cmds, 0);

        let mut b = Vec::new();
        b.extend_from_slice(&[0xCF, 0xFA, 0xED, 0xFE]);
        pu32(&mut b, 0x0100_000C); // arm64
        pu32(&mut b, 0);
        pu32(&mut b, 2); // executable
        pu32(&mut b, 2); // ncmds
        pu32(&mut b, cmds.len() as u32);
        pu32(&mut b, 0);
        pu32(&mut b, 0);
        b.extend_from_slice(&cmds);
        b
    }
}

//! The macOS framework surface model — **Mirage**, the sibling of [`Prism`].
//!
//! Running a macOS binary means standing in for the dylibs and frameworks it
//! links. This scores a parsed [`MachoImage`]'s linked libraries against what
//! Mirage provides, and reports whether the program could run. macOS is the
//! harder target (the Cocoa/AppKit surface is enormous and the Objective-C
//! runtime is intricate), which the default statuses reflect honestly.
//!
//! [`Prism`]: crate::Prism

use crate::macho::{short_name, MachoImage};
use crate::surface::{ApiCoverage, SupportStatus};

/// The Mirage compatibility layer's known framework surface.
pub struct Mirage;

impl Mirage {
    pub fn new() -> Self {
        Mirage
    }

    /// Support status for a single framework/dylib (by its short name, e.g.
    /// `AppKit`, `libSystem`).
    pub fn status(&self, framework: &str) -> SupportStatus {
        use SupportStatus::*;
        match framework {
            // Core C/C++ runtime + system call shim.
            "libSystem" | "libc++" | "libc++abi" | "libcompiler_rt" => Implemented,
            // Objective-C runtime and the lower CoreFoundation layer: partial.
            "libobjc" | "CoreFoundation" | "Foundation" | "Security" | "libresolv" => Stub,
            // Everything graphical/special is roadmap.
            _ => Unsupported,
        }
    }

    /// Assess an image's linked libraries.
    pub fn assess(&self, image: &MachoImage) -> ApiCoverage {
        let mut cov = ApiCoverage::default();
        for path in &image.dylibs {
            cov.total += 1;
            let name = short_name(path);
            match self.status(&name) {
                SupportStatus::Implemented => cov.implemented += 1,
                SupportStatus::Stub => {
                    cov.stub += 1;
                    cov.gaps.push(format!("{name} (stub)"));
                }
                SupportStatus::Unsupported => {
                    cov.unsupported += 1;
                    cov.gaps.push(format!("{name} (unsupported)"));
                }
            }
        }
        cov
    }
}

impl Default for Mirage {
    fn default() -> Self {
        Mirage::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::macho::{CpuType, FileType, MachoImage};

    fn image_with(dylibs: &[&str]) -> MachoImage {
        MachoImage {
            is_64: true,
            is_fat: false,
            cpu_type: CpuType::Arm64,
            file_type: FileType::Executable,
            ncmds: dylibs.len() as u32,
            dylibs: dylibs.iter().map(|s| s.to_string()).collect(),
            entry_offset: Some(0x3000),
        }
    }

    #[test]
    fn cli_tool_linking_only_libsystem_runs() {
        let img = image_with(&["/usr/lib/libSystem.B.dylib"]);
        let cov = Mirage::new().assess(&img);
        assert_eq!(cov.total, 1);
        assert_eq!(cov.implemented, 1);
        assert!(cov.is_runnable());
    }

    #[test]
    fn cocoa_app_is_blocked() {
        let img = image_with(&[
            "/usr/lib/libSystem.B.dylib",
            "/System/Library/Frameworks/Foundation.framework/Foundation",
            "/System/Library/Frameworks/AppKit.framework/AppKit",
        ]);
        let cov = Mirage::new().assess(&img);
        assert_eq!(cov.implemented, 1); // libSystem
        assert_eq!(cov.stub, 1); // Foundation
        assert_eq!(cov.unsupported, 1); // AppKit
        assert!(!cov.is_runnable());
    }
}

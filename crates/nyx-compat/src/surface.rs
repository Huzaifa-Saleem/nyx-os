//! The Win32 API surface model.
//!
//! Running a Windows binary means providing the functions it imports. This
//! module models how much of that surface **Prism** covers today, so that for
//! any given `.exe` we can answer "can we run this, and if not, what's
//! missing?" — turning a parsed import list into a concrete compatibility
//! verdict.
//!
//! The table here is a representative seed, not the real (enormous) Win32
//! surface; it exists to make the assessment pipeline real and testable.

use crate::pe::{ImportedSymbol, PeImage};

/// How well Prism supports a given API.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SupportStatus {
    /// Fully implemented.
    Implemented,
    /// Present but a partial/no-op stub.
    Stub,
    /// Not provided yet.
    Unsupported,
}

/// The result of assessing an image against the Prism surface.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ApiCoverage {
    pub total: usize,
    pub implemented: usize,
    pub stub: usize,
    pub unsupported: usize,
    /// `DLL!symbol` for everything not yet implemented (stub or unsupported).
    pub gaps: Vec<String>,
}

impl ApiCoverage {
    /// Fraction of imported symbols Prism fully implements (`0.0..=1.0`).
    pub fn implemented_ratio(&self) -> f32 {
        if self.total == 0 {
            1.0
        } else {
            self.implemented as f32 / self.total as f32
        }
    }

    /// Whether the image could run today: nothing it imports is unsupported.
    /// (Stubs are tolerated — they exist and return plausibly.)
    pub fn is_runnable(&self) -> bool {
        self.unsupported == 0
    }
}

/// The Prism compatibility layer's known API surface.
pub struct Prism;

impl Prism {
    pub fn new() -> Self {
        Prism
    }

    /// Support status for a single `dll!function`.
    pub fn status(&self, dll: &str, func: &str) -> SupportStatus {
        let dll = dll.to_ascii_lowercase();
        use SupportStatus::*;
        match (dll.as_str(), func) {
            ("kernel32.dll", f) => match f {
                "ExitProcess" | "GetStdHandle" | "WriteFile" | "ReadFile" | "GetProcAddress"
                | "GetModuleHandleW" | "GetModuleHandleA" | "VirtualAlloc" | "VirtualFree"
                | "GetLastError" | "SetLastError" | "CloseHandle" | "HeapAlloc" | "HeapFree"
                | "GetCurrentProcess" | "GetCommandLineA" => Implemented,
                "CreateFileW" | "CreateFileA" | "LoadLibraryW" | "LoadLibraryA"
                | "GetCommandLineW" | "GetEnvironmentStringsW" => Stub,
                _ => Unsupported,
            },
            ("msvcrt.dll" | "ucrtbase.dll" | "api-ms-win-crt-stdio-l1-1-0.dll", f) => match f {
                "printf" | "fprintf" | "puts" | "malloc" | "free" | "memcpy" | "memset"
                | "strlen" | "strcmp" | "exit" => Implemented,
                _ => Stub,
            },
            ("user32.dll", f) => match f {
                "MessageBoxW" | "MessageBoxA" => Stub,
                _ => Unsupported, // GUI surface is roadmap
            },
            _ => Unsupported,
        }
    }

    /// Assess an entire image: count implemented / stub / unsupported imports
    /// and collect the gaps.
    pub fn assess(&self, image: &PeImage) -> ApiCoverage {
        let mut cov = ApiCoverage::default();
        for lib in &image.imports {
            for sym in &lib.functions {
                cov.total += 1;
                let status = match sym {
                    ImportedSymbol::Named(name) => self.status(&lib.name, name),
                    // Ordinal-only imports can't be name-resolved yet.
                    ImportedSymbol::Ordinal(_) => SupportStatus::Unsupported,
                };
                match status {
                    SupportStatus::Implemented => cov.implemented += 1,
                    SupportStatus::Stub => {
                        cov.stub += 1;
                        cov.gaps.push(format!("{}!{} (stub)", lib.name, sym));
                    }
                    SupportStatus::Unsupported => {
                        cov.unsupported += 1;
                        cov.gaps.push(format!("{}!{} (unsupported)", lib.name, sym));
                    }
                }
            }
        }
        cov
    }
}

impl Default for Prism {
    fn default() -> Self {
        Prism::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pe::{ImportedLibrary, ImportedSymbol, Machine, PeImage, Subsystem};

    fn image_with(imports: Vec<ImportedLibrary>) -> PeImage {
        PeImage {
            machine: Machine::Amd64,
            is_pe32_plus: true,
            entry_point: 0x1000,
            image_base: 0x1_4000_0000,
            subsystem: Subsystem::WindowsConsole,
            characteristics: 0x0002,
            sections: vec![],
            imports,
        }
    }

    #[test]
    fn console_app_is_runnable() {
        let img = image_with(vec![ImportedLibrary {
            name: "KERNEL32.dll".into(),
            functions: vec![
                ImportedSymbol::Named("ExitProcess".into()),
                ImportedSymbol::Named("GetStdHandle".into()),
                ImportedSymbol::Named("WriteFile".into()),
            ],
        }]);
        let cov = Prism::new().assess(&img);
        assert_eq!(cov.total, 3);
        assert_eq!(cov.implemented, 3);
        assert!(cov.is_runnable());
        assert_eq!(cov.implemented_ratio(), 1.0);
    }

    #[test]
    fn gui_app_has_gaps() {
        let img = image_with(vec![ImportedLibrary {
            name: "USER32.dll".into(),
            functions: vec![
                ImportedSymbol::Named("CreateWindowExW".into()),
                ImportedSymbol::Named("MessageBoxW".into()),
            ],
        }]);
        let cov = Prism::new().assess(&img);
        assert_eq!(cov.unsupported, 1); // CreateWindowExW
        assert_eq!(cov.stub, 1); // MessageBoxW
        assert!(!cov.is_runnable());
        assert_eq!(cov.gaps.len(), 2);
    }
}

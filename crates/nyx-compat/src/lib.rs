//! # nyx-compat — Prism (Windows) + Mirage (macOS) app compatibility
//!
//! The first stones of the layers that let Nyx run foreign apps. Running a
//! foreign binary starts with *understanding* it, so this crate ships
//! bounds-checked parsers for both executable formats — [`parse`] for Windows
//! PE/COFF images and [`parse_macho`] for macOS Mach-O images — and two surface
//! models, [`Prism`] (Win32) and [`Mirage`] (macOS frameworks), that score an
//! image's imports/links against what Nyx provides, answering "could we run
//! this, and what's missing?".
//!
//! ```
//! use nyx_compat::{parse, PeError};
//!
//! // Parsing is fallible and never panics on bad input.
//! assert!(matches!(parse(&[]), Err(PeError::Truncated)));
//! assert!(matches!(parse(b"not an exe at all"), Err(PeError::BadDosMagic(_))));
//! ```
//!
//! The actual loader, dynamic linker, and a real Win32 implementation are
//! roadmap; this is the analysis front-end they build on.

mod macho;
mod mirage;
mod pe;
mod surface;

pub use macho::{parse as parse_macho, CpuType, FileType, MachoError, MachoImage};
pub use mirage::Mirage;
pub use pe::{
    parse, ImportedLibrary, ImportedSymbol, Machine, PeError, PeImage, Section, Subsystem,
};
pub use surface::{ApiCoverage, Prism, SupportStatus};

#[cfg(test)]
mod tests {
    use super::*;

    // -- a synthetic but structurally-valid PE32+ console executable that
    //    imports KERNEL32.dll!{ExitProcess, GetStdHandle} -------------------

    fn w16(b: &mut [u8], o: usize, v: u16) {
        b[o..o + 2].copy_from_slice(&v.to_le_bytes());
    }
    fn w32(b: &mut [u8], o: usize, v: u32) {
        b[o..o + 4].copy_from_slice(&v.to_le_bytes());
    }
    fn w64(b: &mut [u8], o: usize, v: u64) {
        b[o..o + 8].copy_from_slice(&v.to_le_bytes());
    }
    fn wb(b: &mut [u8], o: usize, s: &[u8]) {
        b[o..o + s.len()].copy_from_slice(s);
    }

    fn build_test_pe() -> Vec<u8> {
        let mut b = vec![0u8; 0x400];
        wb(&mut b, 0, b"MZ");
        w32(&mut b, 0x3C, 0x80); // e_lfanew
        wb(&mut b, 0x80, b"PE\0\0");

        // COFF header.
        w16(&mut b, 0x84, 0x8664); // Machine = AMD64
        w16(&mut b, 0x86, 1); // NumberOfSections
        w16(&mut b, 0x94, 0xF0); // SizeOfOptionalHeader
        w16(&mut b, 0x96, 0x0022); // Characteristics: EXECUTABLE_IMAGE | LARGE_ADDRESS_AWARE

        // Optional header (PE32+).
        let opt = 0x98;
        w16(&mut b, opt, 0x020B); // PE32+ magic
        w32(&mut b, opt + 16, 0x1000); // AddressOfEntryPoint
        w32(&mut b, opt + 20, 0x1000); // BaseOfCode
        w64(&mut b, opt + 24, 0x1_4000_0000); // ImageBase
        w32(&mut b, opt + 32, 0x1000); // SectionAlignment
        w32(&mut b, opt + 36, 0x200); // FileAlignment
        w32(&mut b, opt + 56, 0x2000); // SizeOfImage
        w32(&mut b, opt + 60, 0x200); // SizeOfHeaders
        w16(&mut b, opt + 68, 3); // Subsystem = Console
        w32(&mut b, opt + 108, 16); // NumberOfRvaAndSizes
        let datadirs = opt + 112;
        w32(&mut b, datadirs + 8, 0x1000); // Import dir RVA
        w32(&mut b, datadirs + 12, 40); // Import dir size

        // Section header (.text), RVA 0x1000 mapped to file 0x200.
        let sec = 0x188;
        wb(&mut b, sec, b".text");
        w32(&mut b, sec + 8, 0x200); // VirtualSize
        w32(&mut b, sec + 12, 0x1000); // VirtualAddress
        w32(&mut b, sec + 16, 0x200); // SizeOfRawData
        w32(&mut b, sec + 20, 0x200); // PointerToRawData
        w32(&mut b, sec + 36, 0x6000_0020); // CODE | EXECUTE | READ

        // Import descriptors at file 0x200 (RVA 0x1000).
        w32(&mut b, 0x200, 0x1028); // OriginalFirstThunk -> ILT
        w32(&mut b, 0x20C, 0x1040); // Name -> "KERNEL32.dll"
        w32(&mut b, 0x210, 0x1028); // FirstThunk
        // (descriptor #1 left zero = terminator)

        // Import Lookup Table at file 0x228 (RVA 0x1028).
        w64(&mut b, 0x228, 0x1050); // -> IMAGE_IMPORT_BY_NAME ExitProcess
        w64(&mut b, 0x230, 0x1060); // -> IMAGE_IMPORT_BY_NAME GetStdHandle
        // (third thunk left zero = terminator)

        wb(&mut b, 0x240, b"KERNEL32.dll\0"); // RVA 0x1040
        wb(&mut b, 0x252, b"ExitProcess\0"); // hint at 0x250, name at 0x252 (RVA 0x1050)
        wb(&mut b, 0x262, b"GetStdHandle\0"); // hint at 0x260, name at 0x262 (RVA 0x1060)
        b
    }

    #[test]
    fn parses_headers() {
        let pe = parse(&build_test_pe()).unwrap();
        assert_eq!(pe.machine, Machine::Amd64);
        assert!(pe.is_pe32_plus);
        assert_eq!(pe.entry_point, 0x1000);
        assert_eq!(pe.image_base, 0x1_4000_0000);
        assert_eq!(pe.subsystem, Subsystem::WindowsConsole);
        assert!(pe.is_executable());
        assert!(!pe.is_dll());
        assert_eq!(pe.sections.len(), 1);
        assert_eq!(pe.sections[0].name, ".text");
        assert_eq!(pe.sections[0].virtual_address, 0x1000);
    }

    #[test]
    fn parses_imports() {
        let pe = parse(&build_test_pe()).unwrap();
        assert_eq!(pe.imports.len(), 1);
        assert_eq!(pe.imports[0].name, "KERNEL32.dll");
        let names: Vec<String> = pe.imports[0].functions.iter().map(|f| f.to_string()).collect();
        assert_eq!(names, vec!["ExitProcess", "GetStdHandle"]);
        assert_eq!(pe.imported_symbol_count(), 2);
    }

    #[test]
    fn prism_finds_console_app_runnable() {
        let pe = parse(&build_test_pe()).unwrap();
        let cov = Prism::new().assess(&pe);
        assert_eq!(cov.total, 2);
        assert_eq!(cov.implemented, 2);
        assert!(cov.is_runnable());
    }

    #[test]
    fn rejects_non_pe() {
        assert!(matches!(parse(b"MZ but no PE header here..."), Err(PeError::Truncated) | Err(PeError::BadPeSignature(_))));
        assert!(matches!(parse(b"\x00\x00"), Err(PeError::BadDosMagic(_))));
    }

    #[test]
    fn rejects_bad_pe_signature() {
        let mut b = build_test_pe();
        b[0x80] = b'X'; // corrupt the "PE\0\0" signature
        assert!(matches!(parse(&b), Err(PeError::BadPeSignature(_))));
    }
}

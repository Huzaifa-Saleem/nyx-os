//! A read-only Mach-O parser — the first step of **Mirage**, the macOS
//! app-compatibility layer (the sibling of Prism's PE work).
//!
//! macOS programs are Mach-O images (often *universal* / "fat" binaries that
//! bundle several architectures). Understanding one means reading its header
//! and walking its **load commands** — in particular the `LC_LOAD_DYLIB`
//! commands, which name every dynamic library and framework the program links
//! against. That list is precisely the surface Mirage must provide.
//!
//! Like the PE parser, this is bounds-checked and panic-free.

use std::fmt;

/// Errors from [`parse`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MachoError {
    Truncated,
    BadMagic([u8; 4]),
    EmptyFatBinary,
}

impl fmt::Display for MachoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MachoError::Truncated => write!(f, "input ended unexpectedly"),
            MachoError::BadMagic(m) => write!(f, "not a Mach-O: bad magic {m:02x?}"),
            MachoError::EmptyFatBinary => write!(f, "fat binary declares no architectures"),
        }
    }
}

impl std::error::Error for MachoError {}

/// CPU architecture (a subset of the Mach-O `cputype` constants).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CpuType {
    X86,
    X86_64,
    Arm,
    Arm64,
    Other(u32),
}

impl CpuType {
    const ABI64: u32 = 0x0100_0000;
    fn from_u32(v: u32) -> CpuType {
        match v {
            7 => CpuType::X86,
            x if x == 7 | Self::ABI64 => CpuType::X86_64,
            12 => CpuType::Arm,
            x if x == 12 | Self::ABI64 => CpuType::Arm64,
            other => CpuType::Other(other),
        }
    }
    pub fn label(self) -> String {
        match self {
            CpuType::X86 => "x86".into(),
            CpuType::X86_64 => "x86-64".into(),
            CpuType::Arm => "ARM".into(),
            CpuType::Arm64 => "ARM64 (Apple Silicon)".into(),
            CpuType::Other(v) => format!("unknown ({v:#x})"),
        }
    }
}

/// What kind of Mach-O image this is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileType {
    Object,
    Executable,
    Dylib,
    Bundle,
    Other(u32),
}

impl FileType {
    fn from_u32(v: u32) -> FileType {
        match v {
            1 => FileType::Object,
            2 => FileType::Executable,
            6 => FileType::Dylib,
            8 => FileType::Bundle,
            other => FileType::Other(other),
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            FileType::Object => "object",
            FileType::Executable => "executable",
            FileType::Dylib => "dynamic library",
            FileType::Bundle => "bundle",
            FileType::Other(_) => "other",
        }
    }
}

/// A parsed (thin) Mach-O image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MachoImage {
    pub is_64: bool,
    pub is_fat: bool,
    pub cpu_type: CpuType,
    pub file_type: FileType,
    pub ncmds: u32,
    /// Linked dynamic libraries / frameworks (from `LC_LOAD_DYLIB`-family).
    pub dylibs: Vec<String>,
    /// Entry point file offset from `LC_MAIN`, if present.
    pub entry_offset: Option<u64>,
}

// Load command constants.
const LC_REQ_DYLD: u32 = 0x8000_0000;
const LC_LOAD_DYLIB: u32 = 0x0C;
const LC_LOAD_WEAK_DYLIB: u32 = 0x18 | LC_REQ_DYLD;
const LC_REEXPORT_DYLIB: u32 = 0x1F | LC_REQ_DYLD;
const LC_LOAD_UPWARD_DYLIB: u32 = 0x23 | LC_REQ_DYLD;
const LC_MAIN: u32 = 0x28 | LC_REQ_DYLD;

fn rd_u32(b: &[u8], o: usize, le: bool) -> Result<u32, MachoError> {
    let s = b.get(o..o + 4).ok_or(MachoError::Truncated)?;
    let a = [s[0], s[1], s[2], s[3]];
    Ok(if le { u32::from_le_bytes(a) } else { u32::from_be_bytes(a) })
}

fn rd_u64(b: &[u8], o: usize, le: bool) -> Result<u64, MachoError> {
    let s = b.get(o..o + 8).ok_or(MachoError::Truncated)?;
    let a = [s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]];
    Ok(if le { u64::from_le_bytes(a) } else { u64::from_be_bytes(a) })
}

fn cstr(b: &[u8], o: usize) -> Result<String, MachoError> {
    let s = b.get(o..).ok_or(MachoError::Truncated)?;
    let end = s.iter().position(|&c| c == 0).unwrap_or(s.len());
    Ok(String::from_utf8_lossy(&s[..end]).into_owned())
}

/// Parse a Mach-O image. Universal ("fat") binaries are recognized and the
/// first architecture slice is parsed (with `is_fat` set).
pub fn parse(buf: &[u8]) -> Result<MachoImage, MachoError> {
    let first = buf.get(0..4).ok_or(MachoError::Truncated)?;
    match [first[0], first[1], first[2], first[3]] {
        // FAT_MAGIC (big-endian on disk): a universal binary.
        [0xCA, 0xFE, 0xBA, 0xBE] => {
            let nfat = rd_u32(buf, 4, false)?;
            if nfat == 0 {
                return Err(MachoError::EmptyFatBinary);
            }
            // First fat_arch: cputype(0) cpusubtype(4) offset(8) … at header+8.
            let offset = rd_u32(buf, 8 + 8, false)? as usize;
            let mut img = parse_thin(buf, offset)?;
            img.is_fat = true;
            Ok(img)
        }
        _ => parse_thin(buf, 0),
    }
}

fn parse_thin(buf: &[u8], base: usize) -> Result<MachoImage, MachoError> {
    let magic = buf.get(base..base + 4).ok_or(MachoError::Truncated)?;
    let (is_64, le) = match [magic[0], magic[1], magic[2], magic[3]] {
        [0xCF, 0xFA, 0xED, 0xFE] => (true, true),   // MH_MAGIC_64, little-endian
        [0xCE, 0xFA, 0xED, 0xFE] => (false, true),  // MH_MAGIC, little-endian
        [0xFE, 0xED, 0xFA, 0xCF] => (true, false),  // MH_MAGIC_64, big-endian
        [0xFE, 0xED, 0xFA, 0xCE] => (false, false), // MH_MAGIC, big-endian
        other => return Err(MachoError::BadMagic(other)),
    };

    let cpu_type = CpuType::from_u32(rd_u32(buf, base + 4, le)?);
    let file_type = FileType::from_u32(rd_u32(buf, base + 12, le)?);
    let ncmds = rd_u32(buf, base + 16, le)?;
    let header_size = if is_64 { 32 } else { 28 };

    let mut dylibs = Vec::new();
    let mut entry_offset = None;
    let mut off = base + header_size;
    for _ in 0..ncmds {
        let cmd = rd_u32(buf, off, le)?;
        let cmdsize = rd_u32(buf, off + 4, le)? as usize;
        if cmdsize < 8 {
            break; // malformed; stop rather than loop forever
        }
        match cmd {
            LC_LOAD_DYLIB | LC_LOAD_WEAK_DYLIB | LC_REEXPORT_DYLIB | LC_LOAD_UPWARD_DYLIB => {
                let name_off = rd_u32(buf, off + 8, le)? as usize;
                if let Ok(name) = cstr(buf, off + name_off) {
                    dylibs.push(name);
                }
            }
            LC_MAIN => {
                entry_offset = Some(rd_u64(buf, off + 8, le)?);
            }
            _ => {}
        }
        off += cmdsize;
    }

    Ok(MachoImage {
        is_64,
        is_fat: false,
        cpu_type,
        file_type,
        ncmds,
        dylibs,
        entry_offset,
    })
}

/// Extract a short, human-friendly name from a dylib path:
/// `.../AppKit.framework/.../AppKit` → `AppKit`; `/usr/lib/libSystem.B.dylib`
/// → `libSystem`.
pub fn short_name(path: &str) -> String {
    if let Some(idx) = path.find(".framework") {
        let before = &path[..idx];
        return before.rsplit('/').next().unwrap_or(before).to_string();
    }
    let file = path.rsplit('/').next().unwrap_or(path);
    // Strip a leading "lib" and everything from the first '.' onward.
    let stem = file.split('.').next().unwrap_or(file);
    stem.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push_u32(v: &mut Vec<u8>, x: u32) {
        v.extend_from_slice(&x.to_le_bytes());
    }
    fn push_u64(v: &mut Vec<u8>, x: u64) {
        v.extend_from_slice(&x.to_le_bytes());
    }

    fn load_dylib_cmd(path: &str) -> Vec<u8> {
        let mut name = path.as_bytes().to_vec();
        name.push(0);
        let mut total = 24 + name.len();
        while total % 8 != 0 {
            name.push(0);
            total += 1;
        }
        let mut c = Vec::new();
        push_u32(&mut c, LC_LOAD_DYLIB);
        push_u32(&mut c, total as u32);
        push_u32(&mut c, 24); // name offset, just past the dylib struct
        push_u32(&mut c, 0); // timestamp
        push_u32(&mut c, 0); // current_version
        push_u32(&mut c, 0); // compat_version
        c.extend_from_slice(&name);
        c
    }

    fn build_macho() -> Vec<u8> {
        let mut cmds = Vec::new();
        cmds.extend(load_dylib_cmd("/usr/lib/libSystem.B.dylib"));
        cmds.extend(load_dylib_cmd("/System/Library/Frameworks/AppKit.framework/AppKit"));
        // LC_MAIN
        push_u32(&mut cmds, LC_MAIN);
        push_u32(&mut cmds, 24);
        push_u64(&mut cmds, 0x3000); // entryoff
        push_u64(&mut cmds, 0); // stacksize

        let mut b = Vec::new();
        b.extend_from_slice(&[0xCF, 0xFA, 0xED, 0xFE]); // MH_MAGIC_64 LE
        push_u32(&mut b, 0x0100_000C); // cputype arm64
        push_u32(&mut b, 0); // cpusubtype
        push_u32(&mut b, 2); // filetype executable
        push_u32(&mut b, 3); // ncmds
        push_u32(&mut b, cmds.len() as u32); // sizeofcmds
        push_u32(&mut b, 0); // flags
        push_u32(&mut b, 0); // reserved
        b.extend_from_slice(&cmds);
        b
    }

    #[test]
    fn parses_thin_arm64_executable() {
        let m = parse(&build_macho()).unwrap();
        assert!(m.is_64);
        assert!(!m.is_fat);
        assert_eq!(m.cpu_type, CpuType::Arm64);
        assert_eq!(m.file_type, FileType::Executable);
        assert_eq!(m.ncmds, 3);
        assert_eq!(m.entry_offset, Some(0x3000));
        assert_eq!(
            m.dylibs,
            vec![
                "/usr/lib/libSystem.B.dylib".to_string(),
                "/System/Library/Frameworks/AppKit.framework/AppKit".to_string(),
            ]
        );
    }

    #[test]
    fn parses_fat_binary_first_slice() {
        let thin = build_macho();
        let slice_off = 0x1000usize;
        let mut b = vec![0u8; slice_off + thin.len()];
        // fat_header (big-endian)
        b[0..4].copy_from_slice(&[0xCA, 0xFE, 0xBA, 0xBE]);
        b[4..8].copy_from_slice(&1u32.to_be_bytes()); // nfat_arch
        // fat_arch[0]
        b[8..12].copy_from_slice(&0x0100_000Cu32.to_be_bytes()); // cputype
        b[12..16].copy_from_slice(&0u32.to_be_bytes()); // cpusubtype
        b[16..20].copy_from_slice(&(slice_off as u32).to_be_bytes()); // offset
        b[20..24].copy_from_slice(&(thin.len() as u32).to_be_bytes()); // size
        b[24..28].copy_from_slice(&12u32.to_be_bytes()); // align
        b[slice_off..slice_off + thin.len()].copy_from_slice(&thin);

        let m = parse(&b).unwrap();
        assert!(m.is_fat);
        assert_eq!(m.cpu_type, CpuType::Arm64);
        assert_eq!(m.dylibs.len(), 2);
    }

    #[test]
    fn rejects_non_macho() {
        assert!(matches!(parse(b"not macho!!"), Err(MachoError::BadMagic(_))));
        assert!(matches!(parse(&[0u8; 2]), Err(MachoError::Truncated)));
    }

    #[test]
    fn short_name_extraction() {
        assert_eq!(short_name("/usr/lib/libSystem.B.dylib"), "libSystem");
        assert_eq!(
            short_name("/System/Library/Frameworks/AppKit.framework/Versions/C/AppKit"),
            "AppKit"
        );
    }
}

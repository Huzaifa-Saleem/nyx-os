//! A read-only PE/COFF parser — the first step of **Prism**, the Windows
//! app-compatibility layer.
//!
//! Before Nyx can *run* a Windows program it must *understand* its executable:
//! which machine it targets, where it starts, and — crucially — which Win32
//! APIs it imports, because that import list is exactly the surface Prism has
//! to provide. This module parses all of that. It is deliberately allocation-
//! light, bounds-checked, and panic-free: every read goes through fallible
//! helpers, so malformed input yields a [`PeError`], never a crash.

use std::fmt;

/// `MZ` — the DOS header magic.
const DOS_MAGIC: u16 = 0x5A4D;
/// `PE\0\0` — the NT signature.
const PE_SIGNATURE: u32 = 0x0000_4550;
const OPT_MAGIC_PE32: u16 = 0x010B;
const OPT_MAGIC_PE32_PLUS: u16 = 0x020B;

/// Errors from [`parse`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PeError {
    Truncated,
    BadDosMagic(u16),
    BadPeSignature(u32),
    BadOptionalMagic(u16),
    UnresolvedRva(u32),
}

impl fmt::Display for PeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PeError::Truncated => write!(f, "input ended unexpectedly"),
            PeError::BadDosMagic(m) => write!(f, "not a PE: bad DOS magic {m:#06x}"),
            PeError::BadPeSignature(s) => write!(f, "bad PE signature {s:#010x}"),
            PeError::BadOptionalMagic(m) => write!(f, "unknown optional-header magic {m:#06x}"),
            PeError::UnresolvedRva(r) => write!(f, "RVA {r:#x} is outside every section"),
        }
    }
}

impl std::error::Error for PeError {}

/// Target machine (a subset of the COFF machine constants).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Machine {
    I386,
    Amd64,
    Arm64,
    Other(u16),
}

impl Machine {
    fn from_u16(v: u16) -> Machine {
        match v {
            0x014C => Machine::I386,
            0x8664 => Machine::Amd64,
            0xAA64 => Machine::Arm64,
            other => Machine::Other(other),
        }
    }

    pub fn label(self) -> String {
        match self {
            Machine::I386 => "x86 (i386)".into(),
            Machine::Amd64 => "x86-64 (AMD64)".into(),
            Machine::Arm64 => "ARM64".into(),
            Machine::Other(v) => format!("unknown ({v:#06x})"),
        }
    }
}

/// Windows subsystem the image targets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Subsystem {
    Native,
    WindowsGui,
    WindowsConsole,
    Other(u16),
}

impl Subsystem {
    fn from_u16(v: u16) -> Subsystem {
        match v {
            1 => Subsystem::Native,
            2 => Subsystem::WindowsGui,
            3 => Subsystem::WindowsConsole,
            other => Subsystem::Other(other),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Subsystem::Native => "Native",
            Subsystem::WindowsGui => "Windows GUI",
            Subsystem::WindowsConsole => "Windows Console",
            Subsystem::Other(_) => "Other",
        }
    }
}

/// A section header (the parts Prism cares about).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub name: String,
    pub virtual_address: u32,
    pub virtual_size: u32,
    pub pointer_to_raw_data: u32,
    pub size_of_raw_data: u32,
    pub characteristics: u32,
}

/// A symbol imported from a DLL: by name, or by ordinal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImportedSymbol {
    Named(String),
    Ordinal(u16),
}

impl fmt::Display for ImportedSymbol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ImportedSymbol::Named(n) => f.write_str(n),
            ImportedSymbol::Ordinal(o) => write!(f, "#{o}"),
        }
    }
}

/// One imported DLL and the symbols pulled from it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportedLibrary {
    pub name: String,
    pub functions: Vec<ImportedSymbol>,
}

/// A parsed PE image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PeImage {
    pub machine: Machine,
    pub is_pe32_plus: bool,
    pub entry_point: u32,
    pub image_base: u64,
    pub subsystem: Subsystem,
    pub characteristics: u16,
    pub sections: Vec<Section>,
    pub imports: Vec<ImportedLibrary>,
}

impl PeImage {
    /// `IMAGE_FILE_DLL` — the image is a dynamic library, not an executable.
    pub fn is_dll(&self) -> bool {
        self.characteristics & 0x2000 != 0
    }

    /// `IMAGE_FILE_EXECUTABLE_IMAGE`.
    pub fn is_executable(&self) -> bool {
        self.characteristics & 0x0002 != 0
    }

    /// Total number of imported symbols across every library.
    pub fn imported_symbol_count(&self) -> usize {
        self.imports.iter().map(|l| l.functions.len()).sum()
    }
}

// -- little-endian readers (bounds-checked) ------------------------------

fn u16le(b: &[u8], o: usize) -> Result<u16, PeError> {
    b.get(o..o + 2)
        .map(|s| u16::from_le_bytes([s[0], s[1]]))
        .ok_or(PeError::Truncated)
}

fn u32le(b: &[u8], o: usize) -> Result<u32, PeError> {
    b.get(o..o + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
        .ok_or(PeError::Truncated)
}

fn u64le(b: &[u8], o: usize) -> Result<u64, PeError> {
    b.get(o..o + 8)
        .map(|s| {
            u64::from_le_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]])
        })
        .ok_or(PeError::Truncated)
}

/// Read a NUL-terminated ASCII string starting at `o`.
fn cstr(b: &[u8], o: usize) -> Result<String, PeError> {
    let s = b.get(o..).ok_or(PeError::Truncated)?;
    let end = s.iter().position(|&c| c == 0).unwrap_or(s.len());
    Ok(String::from_utf8_lossy(&s[..end]).into_owned())
}

/// Map a relative virtual address to a file offset using the section table.
fn rva_to_offset(sections: &[Section], rva: u32) -> Option<usize> {
    for s in sections {
        let span = s.virtual_size.max(s.size_of_raw_data);
        if rva >= s.virtual_address && rva < s.virtual_address.saturating_add(span) {
            return Some((s.pointer_to_raw_data + (rva - s.virtual_address)) as usize);
        }
    }
    None
}

/// Parse a PE/COFF image from raw bytes.
pub fn parse(buf: &[u8]) -> Result<PeImage, PeError> {
    let dos = u16le(buf, 0)?;
    if dos != DOS_MAGIC {
        return Err(PeError::BadDosMagic(dos));
    }
    let e_lfanew = u32le(buf, 0x3C)? as usize;

    let sig = u32le(buf, e_lfanew)?;
    if sig != PE_SIGNATURE {
        return Err(PeError::BadPeSignature(sig));
    }

    // COFF file header.
    let coff = e_lfanew + 4;
    let machine = Machine::from_u16(u16le(buf, coff)?);
    let num_sections = u16le(buf, coff + 2)? as usize;
    let size_opt_header = u16le(buf, coff + 16)? as usize;
    let characteristics = u16le(buf, coff + 18)?;

    // Optional header.
    let opt = coff + 20;
    let opt_magic = u16le(buf, opt)?;
    let is_pe32_plus = match opt_magic {
        OPT_MAGIC_PE32 => false,
        OPT_MAGIC_PE32_PLUS => true,
        other => return Err(PeError::BadOptionalMagic(other)),
    };
    let entry_point = u32le(buf, opt + 16)?;
    let image_base = if is_pe32_plus {
        u64le(buf, opt + 24)?
    } else {
        u32le(buf, opt + 28)? as u64
    };
    let subsystem = Subsystem::from_u16(u16le(buf, opt + 68)?);
    let (num_dirs_off, datadirs_off) = if is_pe32_plus {
        (opt + 108, opt + 112)
    } else {
        (opt + 92, opt + 96)
    };
    let num_rva_and_sizes = u32le(buf, num_dirs_off)?;
    // Data directory index 1 is the import table.
    let (import_rva, _import_size) = if num_rva_and_sizes > 1 {
        (u32le(buf, datadirs_off + 8)?, u32le(buf, datadirs_off + 12)?)
    } else {
        (0, 0)
    };

    // Section table follows the optional header.
    let sec_table = opt + size_opt_header;
    let mut sections = Vec::with_capacity(num_sections);
    for i in 0..num_sections {
        let s = sec_table + i * 40;
        let raw_name = buf.get(s..s + 8).ok_or(PeError::Truncated)?;
        let end = raw_name.iter().position(|&c| c == 0).unwrap_or(8);
        sections.push(Section {
            name: String::from_utf8_lossy(&raw_name[..end]).into_owned(),
            virtual_size: u32le(buf, s + 8)?,
            virtual_address: u32le(buf, s + 12)?,
            size_of_raw_data: u32le(buf, s + 16)?,
            pointer_to_raw_data: u32le(buf, s + 20)?,
            characteristics: u32le(buf, s + 36)?,
        });
    }

    let imports = if import_rva != 0 {
        parse_imports(buf, &sections, import_rva, is_pe32_plus)?
    } else {
        Vec::new()
    };

    Ok(PeImage {
        machine,
        is_pe32_plus,
        entry_point,
        image_base,
        subsystem,
        characteristics,
        sections,
        imports,
    })
}

fn parse_imports(
    buf: &[u8],
    sections: &[Section],
    import_rva: u32,
    is_pe32_plus: bool,
) -> Result<Vec<ImportedLibrary>, PeError> {
    let mut out = Vec::new();
    let base = rva_to_offset(sections, import_rva).ok_or(PeError::UnresolvedRva(import_rva))?;
    let mut i = 0usize;
    loop {
        let desc = base + i * 20;
        let original_first_thunk = u32le(buf, desc)?;
        let name_rva = u32le(buf, desc + 12)?;
        let first_thunk = u32le(buf, desc + 16)?;
        // The descriptor array is terminated by an all-zero entry.
        if original_first_thunk == 0 && name_rva == 0 && first_thunk == 0 {
            break;
        }
        let name = rva_to_offset(sections, name_rva)
            .map(|o| cstr(buf, o))
            .transpose()?
            .unwrap_or_default();
        let thunk_rva = if original_first_thunk != 0 {
            original_first_thunk
        } else {
            first_thunk
        };
        let functions = parse_thunks(buf, sections, thunk_rva, is_pe32_plus)?;
        out.push(ImportedLibrary { name, functions });

        i += 1;
        if i > 4096 {
            break; // defensive bound against a malformed, unterminated table
        }
    }
    Ok(out)
}

fn parse_thunks(
    buf: &[u8],
    sections: &[Section],
    thunk_rva: u32,
    is_pe32_plus: bool,
) -> Result<Vec<ImportedSymbol>, PeError> {
    let mut funcs = Vec::new();
    let base = match rva_to_offset(sections, thunk_rva) {
        Some(o) => o,
        None => return Ok(funcs), // no resolvable thunk array; skip names
    };
    let (stride, ordinal_flag) = if is_pe32_plus {
        (8usize, 1u64 << 63)
    } else {
        (4usize, 1u64 << 31)
    };
    let mut j = 0usize;
    loop {
        let off = base + j * stride;
        let val = if is_pe32_plus {
            u64le(buf, off)?
        } else {
            u32le(buf, off)? as u64
        };
        if val == 0 {
            break; // null thunk terminates the list
        }
        if val & ordinal_flag != 0 {
            funcs.push(ImportedSymbol::Ordinal((val & 0xFFFF) as u16));
        } else {
            let ibn_rva = (val & 0x7FFF_FFFF) as u32;
            if let Some(o) = rva_to_offset(sections, ibn_rva) {
                // IMAGE_IMPORT_BY_NAME: u16 hint, then the NUL-terminated name.
                funcs.push(ImportedSymbol::Named(cstr(buf, o + 2)?));
            }
        }
        j += 1;
        if j > 8192 {
            break;
        }
    }
    Ok(funcs)
}

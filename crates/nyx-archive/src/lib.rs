//! A read-only TAR (ustar) archive reader that operates purely on an in-memory
//! byte slice.
//!
//! `nyx-archive` parses the classic 512-byte ustar header format. It performs
//! no I/O and no decompression: the caller supplies the raw archive bytes and
//! the reader produces a list of [`TarEntry`] values plus borrowed views into
//! each file's contents. Parsing is fully deterministic and never panics on
//! malformed input — every fallible operation returns a [`TarError`].
//!
//! The reader validates octal numeric fields and the header checksum, detects
//! truncated archives, and stops at the two consecutive zero blocks that mark
//! the end of an archive.
//!
//! # Example
//!
//! ```
//! use nyx_archive::{EntryKind, TarReader};
//!
//! // Build a minimal one-file ustar archive in memory.
//! let mut bytes = vec![0u8; 512 * 4];
//! let contents = b"hello tar";
//!
//! // name
//! bytes[..5].copy_from_slice(b"hi.txt"[..5].as_ref());
//! bytes[5] = b't';
//! // mode (octal, NUL-terminated)
//! bytes[100..107].copy_from_slice(b"0000644");
//! // size (octal, NUL-terminated): 9 == 0o11
//! bytes[124..135].copy_from_slice(b"00000000011");
//! // typeflag '0' == regular file
//! bytes[156] = b'0';
//! // ustar magic
//! bytes[257..263].copy_from_slice(b"ustar\0");
//! // file data lives in the block after the header
//! bytes[512..512 + contents.len()].copy_from_slice(contents);
//!
//! // Compute and write the header checksum.
//! let checksum = nyx_archive::compute_checksum(&bytes[..512]);
//! let chk = format!("{:06o}\0 ", checksum);
//! bytes[148..156].copy_from_slice(chk.as_bytes());
//!
//! let reader = TarReader::new(&bytes);
//! let entries = reader.entries().unwrap();
//! assert_eq!(entries.len(), 1);
//! assert_eq!(entries[0].name, "hi.txt");
//! assert_eq!(entries[0].size, 9);
//! assert_eq!(entries[0].mode, 0o644);
//! assert_eq!(entries[0].kind, EntryKind::File);
//! assert_eq!(reader.entry_data(&entries[0]).unwrap(), contents);
//! ```
#![forbid(unsafe_code)]

use std::fmt;

/// Size in bytes of a single ustar block.
pub const BLOCK_SIZE: usize = 512;

/// The kind of filesystem object an entry describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    /// A regular file (typeflag `'0'` or NUL).
    File,
    /// A directory (typeflag `'5'`).
    Dir,
    /// A symbolic link (typeflag `'2'`).
    Symlink,
    /// Any other entry type (hard links, devices, FIFOs, etc.).
    Other,
}

/// A single parsed archive entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TarEntry {
    /// The entry name (path within the archive).
    pub name: String,
    /// The size of the entry's data in bytes.
    pub size: u64,
    /// The Unix permission bits parsed from the octal `mode` field.
    pub mode: u32,
    /// The classified entry kind.
    pub kind: EntryKind,
    /// Byte offset of the entry's data within the source slice.
    ///
    /// For non-file entries this still points just past the header, but the
    /// associated data length ([`TarEntry::size`]) is typically zero.
    data_offset: usize,
}

impl TarEntry {
    /// Returns the byte offset of this entry's data within the source slice.
    pub fn data_offset(&self) -> usize {
        self.data_offset
    }
}

/// Errors that can occur while parsing a ustar archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TarError {
    /// The archive ended in the middle of a header or its data.
    Truncated {
        /// The byte offset at which the truncation was detected.
        offset: usize,
    },
    /// An octal numeric field could not be parsed.
    InvalidOctal {
        /// The name of the field that failed to parse.
        field: &'static str,
        /// The offset of the header in which the field appears.
        offset: usize,
    },
    /// A non-UTF-8 byte sequence appeared in the entry name.
    InvalidName {
        /// The offset of the header containing the bad name.
        offset: usize,
    },
    /// The stored header checksum did not match the computed value.
    ChecksumMismatch {
        /// The offset of the header whose checksum failed.
        offset: usize,
        /// The checksum value stored in the header.
        stored: u32,
        /// The checksum value computed from the header bytes.
        computed: u32,
    },
}

impl fmt::Display for TarError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TarError::Truncated { offset } => {
                write!(f, "archive truncated at offset {offset}")
            }
            TarError::InvalidOctal { field, offset } => {
                write!(f, "invalid octal in field `{field}` at header offset {offset}")
            }
            TarError::InvalidName { offset } => {
                write!(f, "non-UTF-8 entry name at header offset {offset}")
            }
            TarError::ChecksumMismatch {
                offset,
                stored,
                computed,
            } => write!(
                f,
                "checksum mismatch at header offset {offset}: stored {stored}, computed {computed}"
            ),
        }
    }
}

impl std::error::Error for TarError {}

/// Computes the ustar header checksum over a 512-byte block.
///
/// The checksum is the unsigned sum of all header bytes with the 8-byte
/// checksum field (offsets 148..156) treated as ASCII spaces. Blocks shorter
/// than [`BLOCK_SIZE`] are summed only over the bytes that are present.
pub fn compute_checksum(block: &[u8]) -> u32 {
    let mut sum: u32 = 0;
    for (i, &b) in block.iter().enumerate().take(BLOCK_SIZE) {
        if (148..156).contains(&i) {
            sum += u32::from(b' ');
        } else {
            sum += u32::from(b);
        }
    }
    sum
}

/// A read-only reader over an in-memory ustar archive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TarReader<'a> {
    bytes: &'a [u8],
}

impl<'a> TarReader<'a> {
    /// Creates a reader borrowing the given archive bytes.
    pub fn new(bytes: &'a [u8]) -> Self {
        TarReader { bytes }
    }

    /// Returns the underlying archive bytes.
    pub fn bytes(&self) -> &'a [u8] {
        self.bytes
    }

    /// Parses all entries in the archive.
    ///
    /// Parsing stops at the first pair of consecutive all-zero blocks (the
    /// standard end-of-archive marker) or at the end of the byte slice.
    ///
    /// # Errors
    ///
    /// Returns a [`TarError`] if a header is truncated, contains an invalid
    /// octal field, has a non-UTF-8 name, or fails its checksum.
    pub fn entries(&self) -> Result<Vec<TarEntry>, TarError> {
        let mut out = Vec::new();
        let mut offset = 0usize;

        loop {
            // Need a full header block to continue.
            if offset >= self.bytes.len() {
                break;
            }
            if offset + BLOCK_SIZE > self.bytes.len() {
                return Err(TarError::Truncated { offset });
            }

            let block = &self.bytes[offset..offset + BLOCK_SIZE];

            if is_zero_block(block) {
                // One zero block; check the next for the end marker.
                let next = offset + BLOCK_SIZE;
                if next + BLOCK_SIZE <= self.bytes.len()
                    && is_zero_block(&self.bytes[next..next + BLOCK_SIZE])
                {
                    break;
                }
                // A single trailing zero block (or one followed by EOF) also
                // terminates the archive cleanly.
                break;
            }

            let entry = parse_header(block, offset)?;
            let data_offset = offset + BLOCK_SIZE;

            // Advance past the header plus the data blocks (rounded up).
            let data_blocks = blocks_for(entry.size);
            let data_bytes = data_blocks * BLOCK_SIZE;

            // Ensure the declared data actually fits in the slice.
            if data_offset + entry.size as usize > self.bytes.len() {
                return Err(TarError::Truncated { offset: data_offset });
            }

            offset = data_offset + data_bytes;
            out.push(entry);
        }

        Ok(out)
    }

    /// Returns a borrowed view of an entry's file data.
    ///
    /// Returns `None` if the entry's declared data range falls outside the
    /// source slice (which should not happen for entries produced by
    /// [`TarReader::entries`] on the same reader).
    pub fn entry_data(&self, entry: &TarEntry) -> Option<&'a [u8]> {
        let start = entry.data_offset;
        let end = start.checked_add(entry.size as usize)?;
        self.bytes.get(start..end)
    }
}

/// Returns the number of 512-byte blocks required to hold `size` bytes.
fn blocks_for(size: u64) -> usize {
    // Round up to the next block; size 0 occupies 0 blocks.
    (size as usize).div_ceil(BLOCK_SIZE)
}

/// Returns `true` if every byte in the block is zero.
fn is_zero_block(block: &[u8]) -> bool {
    block.iter().all(|&b| b == 0)
}

/// Parses a single 512-byte ustar header into a [`TarEntry`].
fn parse_header(block: &[u8], offset: usize) -> Result<TarEntry, TarError> {
    // Verify the checksum first; a bad checksum means we cannot trust anything.
    let stored = parse_octal(&block[148..156], "checksum", offset)?;
    let computed = compute_checksum(block);
    if stored != u64::from(computed) {
        return Err(TarError::ChecksumMismatch {
            offset,
            stored: stored as u32,
            computed,
        });
    }

    let name = parse_name(block, offset)?;
    let mode = parse_octal(&block[100..108], "mode", offset)? as u32;
    let size = parse_octal(&block[124..136], "size", offset)?;
    let kind = classify(block[156]);

    Ok(TarEntry {
        name,
        size,
        mode,
        kind,
        data_offset: offset + BLOCK_SIZE,
    })
}

/// Parses the (optionally prefixed) entry name from a header block.
fn parse_name(block: &[u8], offset: usize) -> Result<String, TarError> {
    let name = read_str(&block[0..100]);
    let prefix = read_str(&block[345..500]);

    let combined = if prefix.is_empty() {
        name.to_vec()
    } else {
        let mut v = prefix.to_vec();
        v.push(b'/');
        v.extend_from_slice(name);
        v
    };

    String::from_utf8(combined).map_err(|_| TarError::InvalidName { offset })
}

/// Returns the bytes of a NUL-terminated field, trimming at the first NUL.
fn read_str(field: &[u8]) -> &[u8] {
    let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
    &field[..end]
}

/// Classifies a typeflag byte into an [`EntryKind`].
fn classify(typeflag: u8) -> EntryKind {
    match typeflag {
        b'0' | 0 => EntryKind::File,
        b'5' => EntryKind::Dir,
        b'2' => EntryKind::Symlink,
        _ => EntryKind::Other,
    }
}

/// Parses an octal numeric field, tolerating leading/trailing spaces and NULs.
fn parse_octal(field: &[u8], name: &'static str, offset: usize) -> Result<u64, TarError> {
    // Octal numeric fields are ASCII digits, optionally surrounded by spaces
    // and terminated by a NUL and/or a space.
    let mut value: u64 = 0;
    let mut saw_digit = false;

    // Trim surrounding whitespace and NULs.
    let start = field
        .iter()
        .position(|&b| b != b' ' && b != 0)
        .unwrap_or(field.len());
    let trimmed = &field[start..];

    for &b in trimmed {
        if b == 0 || b == b' ' {
            // Padding terminates the number.
            break;
        }
        if !(b'0'..=b'7').contains(&b) {
            return Err(TarError::InvalidOctal { field: name, offset });
        }
        value = value
            .checked_mul(8)
            .and_then(|v| v.checked_add(u64::from(b - b'0')))
            .ok_or(TarError::InvalidOctal { field: name, offset })?;
        saw_digit = true;
    }

    if !saw_digit {
        // An all-blank field is conventionally treated as zero.
        return Ok(0);
    }

    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a single ustar header block for the given parameters and writes a
    /// correct checksum.
    fn make_header(name: &str, size: u64, mode: u32, typeflag: u8) -> Vec<u8> {
        let mut b = vec![0u8; BLOCK_SIZE];
        let nb = name.as_bytes();
        let n = nb.len().min(100);
        b[..n].copy_from_slice(&nb[..n]);

        let mode_str = format!("{:07o}\0", mode & 0o7_777_777);
        b[100..100 + mode_str.len().min(8)]
            .copy_from_slice(&mode_str.as_bytes()[..mode_str.len().min(8)]);

        let size_str = format!("{:011o}\0", size);
        b[124..124 + size_str.len().min(12)]
            .copy_from_slice(&size_str.as_bytes()[..size_str.len().min(12)]);

        b[156] = typeflag;
        b[257..263].copy_from_slice(b"ustar\0");

        let checksum = compute_checksum(&b);
        let chk = format!("{:06o}\0 ", checksum);
        b[148..156].copy_from_slice(chk.as_bytes());
        b
    }

    /// Appends `data` padded to a whole number of blocks.
    fn push_data(out: &mut Vec<u8>, data: &[u8]) {
        out.extend_from_slice(data);
        let rem = data.len() % BLOCK_SIZE;
        if rem != 0 {
            out.extend(std::iter::repeat_n(0u8, BLOCK_SIZE - rem));
        }
    }

    fn end_blocks(out: &mut Vec<u8>) {
        out.extend(std::iter::repeat_n(0u8, BLOCK_SIZE * 2));
    }

    #[test]
    fn parses_single_file() {
        let mut arc = Vec::new();
        arc.extend(make_header("a.txt", 5, 0o644, b'0'));
        push_data(&mut arc, b"hello");
        end_blocks(&mut arc);

        let reader = TarReader::new(&arc);
        let entries = reader.entries().unwrap();
        assert_eq!(entries.len(), 1);
        let e = &entries[0];
        assert_eq!(e.name, "a.txt");
        assert_eq!(e.size, 5);
        assert_eq!(e.mode, 0o644);
        assert_eq!(e.kind, EntryKind::File);
        assert_eq!(reader.entry_data(e).unwrap(), b"hello");
    }

    #[test]
    fn parses_multiple_entries_with_correct_data() {
        let mut arc = Vec::new();
        arc.extend(make_header("one", 3, 0o600, b'0'));
        push_data(&mut arc, b"abc");
        arc.extend(make_header("two", 11, 0o644, b'0'));
        push_data(&mut arc, b"hello world");
        end_blocks(&mut arc);

        let reader = TarReader::new(&arc);
        let entries = reader.entries().unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(reader.entry_data(&entries[0]).unwrap(), b"abc");
        assert_eq!(reader.entry_data(&entries[1]).unwrap(), b"hello world");
    }

    #[test]
    fn classifies_entry_kinds() {
        let mut arc = Vec::new();
        arc.extend(make_header("dir/", 0, 0o755, b'5'));
        arc.extend(make_header("link", 0, 0o777, b'2'));
        arc.extend(make_header("fifo", 0, 0o644, b'6'));
        arc.extend(make_header("file", 0, 0o644, b'0'));
        end_blocks(&mut arc);

        let reader = TarReader::new(&arc);
        let entries = reader.entries().unwrap();
        assert_eq!(entries[0].kind, EntryKind::Dir);
        assert_eq!(entries[1].kind, EntryKind::Symlink);
        assert_eq!(entries[2].kind, EntryKind::Other);
        assert_eq!(entries[3].kind, EntryKind::File);
    }

    #[test]
    fn empty_archive_yields_no_entries() {
        let mut arc = Vec::new();
        end_blocks(&mut arc);
        let reader = TarReader::new(&arc);
        assert_eq!(reader.entries().unwrap().len(), 0);
    }

    #[test]
    fn handles_long_name_prefix() {
        let mut b = make_header("file.txt", 4, 0o644, b'0');
        // Put a directory prefix into the ustar prefix field (345..500).
        let prefix = b"some/long/path";
        b[345..345 + prefix.len()].copy_from_slice(prefix);
        // Recompute checksum since we modified the block.
        let checksum = compute_checksum(&b);
        let chk = format!("{:06o}\0 ", checksum);
        b[148..156].copy_from_slice(chk.as_bytes());

        let mut arc = b;
        push_data(&mut arc, b"data");
        end_blocks(&mut arc);

        let reader = TarReader::new(&arc);
        let entries = reader.entries().unwrap();
        assert_eq!(entries[0].name, "some/long/path/file.txt");
    }

    #[test]
    fn detects_checksum_mismatch() {
        let mut arc = make_header("x", 0, 0o644, b'0');
        // Corrupt the name without fixing the checksum.
        arc[0] = b'y';
        end_blocks(&mut arc);

        let reader = TarReader::new(&arc);
        match reader.entries() {
            Err(TarError::ChecksumMismatch { offset, .. }) => assert_eq!(offset, 0),
            other => panic!("expected checksum mismatch, got {other:?}"),
        }
    }

    #[test]
    fn detects_truncated_header() {
        // A partial (non-zero) header block.
        let mut arc = make_header("x", 0, 0o644, b'0');
        arc.truncate(300);
        let reader = TarReader::new(&arc);
        match reader.entries() {
            Err(TarError::Truncated { offset }) => assert_eq!(offset, 0),
            other => panic!("expected truncation, got {other:?}"),
        }
    }

    #[test]
    fn detects_truncated_data() {
        let mut arc = Vec::new();
        arc.extend(make_header("big", 1000, 0o644, b'0'));
        // Only provide part of the declared data.
        arc.extend(std::iter::repeat_n(b'z', 100));
        let reader = TarReader::new(&arc);
        match reader.entries() {
            Err(TarError::Truncated { .. }) => {}
            other => panic!("expected truncation, got {other:?}"),
        }
    }

    #[test]
    fn detects_invalid_octal_size() {
        let mut b = make_header("x", 0, 0o644, b'0');
        // Inject a non-octal digit into the size field.
        b[124] = b'9';
        // Recompute checksum so we reach the octal-parsing stage.
        let checksum = compute_checksum(&b);
        let chk = format!("{:06o}\0 ", checksum);
        b[148..156].copy_from_slice(chk.as_bytes());

        let mut arc = b;
        end_blocks(&mut arc);
        let reader = TarReader::new(&arc);
        match reader.entries() {
            Err(TarError::InvalidOctal { field, .. }) => assert_eq!(field, "size"),
            other => panic!("expected invalid octal, got {other:?}"),
        }
    }

    #[test]
    fn parse_octal_trims_padding() {
        assert_eq!(parse_octal(b"0000644\0", "mode", 0).unwrap(), 0o644);
        assert_eq!(parse_octal(b"  644 ", "mode", 0).unwrap(), 0o644);
        assert_eq!(parse_octal(b"       ", "mode", 0).unwrap(), 0);
        assert_eq!(parse_octal(b"00000000011", "size", 0).unwrap(), 9);
    }

    #[test]
    fn blocks_for_rounds_up() {
        assert_eq!(blocks_for(0), 0);
        assert_eq!(blocks_for(1), 1);
        assert_eq!(blocks_for(512), 1);
        assert_eq!(blocks_for(513), 2);
    }

    #[test]
    fn entry_data_zero_size_file() {
        let mut arc = Vec::new();
        arc.extend(make_header("empty", 0, 0o644, b'0'));
        end_blocks(&mut arc);
        let reader = TarReader::new(&arc);
        let entries = reader.entries().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(reader.entry_data(&entries[0]).unwrap(), b"");
    }

    #[test]
    fn error_display_is_nonempty() {
        let e = TarError::Truncated { offset: 42 };
        assert!(e.to_string().contains("42"));
    }
}

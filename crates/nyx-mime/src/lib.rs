//! # nyx-mime
//!
//! Deterministic MIME type guessing for the Nyx OS.
//!
//! This crate maps file extensions and paths to their canonical MIME types and
//! can additionally sniff a handful of well-known binary signatures ("magic
//! bytes"). It is pure `std`, has zero dependencies, performs no I/O, and uses
//! no clocks or randomness — every result is a deterministic function of its
//! inputs.
//!
//! ## Example
//!
//! ```
//! use nyx_mime::{from_extension, from_path, guess_from_magic};
//!
//! // Look up by extension (case-insensitive).
//! assert_eq!(from_extension("HTML"), Some("text/html"));
//! assert_eq!(from_extension("unknown"), None);
//!
//! // Look up by path, with a safe fallback.
//! assert_eq!(from_path("/etc/index.css"), "text/css");
//! assert_eq!(from_path("/etc/no_extension"), "application/octet-stream");
//!
//! // Sniff a PNG header.
//! let png = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
//! assert_eq!(guess_from_magic(&png), Some("image/png"));
//! ```

#![forbid(unsafe_code)]

/// The fallback MIME type returned when nothing more specific is known.
pub const OCTET_STREAM: &str = "application/octet-stream";

/// Maps a file extension to a MIME type.
///
/// The lookup is case-insensitive and ignores a single leading dot, so
/// `"PNG"`, `"png"` and `".png"` all resolve identically. Returns `None` when
/// the extension is empty or unrecognized.
///
/// # Examples
///
/// ```
/// use nyx_mime::from_extension;
///
/// assert_eq!(from_extension("json"), Some("application/json"));
/// assert_eq!(from_extension(".JPG"), Some("image/jpeg"));
/// assert_eq!(from_extension(""), None);
/// assert_eq!(from_extension("nope"), None);
/// ```
pub fn from_extension(ext: &str) -> Option<&'static str> {
    // Strip a single leading dot if present, then lowercase for matching.
    let trimmed = ext.strip_prefix('.').unwrap_or(ext);
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    let mime = match lower.as_str() {
        // Text / documents
        "txt" | "text" => "text/plain",
        "html" | "htm" => "text/html",
        "css" => "text/css",
        "csv" => "text/csv",
        "md" | "markdown" => "text/markdown",
        "xml" => "application/xml",
        "rs" => "text/x-rust",
        "toml" => "application/toml",
        "yaml" | "yml" => "application/yaml",
        "ics" => "text/calendar",

        // Scripting / data
        "js" | "mjs" | "cjs" => "text/javascript",
        "json" => "application/json",
        "wasm" => "application/wasm",

        // Images
        "png" => "image/png",
        "jpg" | "jpeg" | "jpe" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "tif" | "tiff" => "image/tiff",
        "avif" => "image/avif",

        // Documents / archives
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        "gz" | "gzip" => "application/gzip",
        "tar" => "application/x-tar",
        "bz2" => "application/x-bzip2",
        "xz" => "application/x-xz",
        "7z" => "application/x-7z-compressed",

        // Audio
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" | "oga" => "audio/ogg",
        "flac" => "audio/flac",
        "aac" => "audio/aac",

        // Video
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "avi" => "video/x-msvideo",

        // Fonts
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "woff" => "font/woff",
        "woff2" => "font/woff2",

        _ => return None,
    };
    Some(mime)
}

/// Guesses a MIME type from a path string, falling back to
/// [`OCTET_STREAM`](crate::OCTET_STREAM) when the extension is missing or
/// unknown.
///
/// The final path component is examined and the text after its last `.` is
/// treated as the extension. A leading-dot file name such as `".bashrc"` is
/// treated as having no extension (and so yields the fallback).
///
/// # Examples
///
/// ```
/// use nyx_mime::from_path;
///
/// assert_eq!(from_path("a/b/c.png"), "image/png");
/// assert_eq!(from_path("archive.tar.gz"), "application/gzip");
/// assert_eq!(from_path("README"), "application/octet-stream");
/// assert_eq!(from_path(".gitignore"), "application/octet-stream");
/// ```
pub fn from_path(path: &str) -> &'static str {
    extension_of(path)
        .and_then(from_extension)
        .unwrap_or(OCTET_STREAM)
}

/// Extracts the extension (without the dot) from the last component of a path.
///
/// Returns `None` when there is no extension, when the file name is empty, or
/// when the only dot is the leading character of a dotfile (e.g. `.bashrc`).
fn extension_of(path: &str) -> Option<&str> {
    // Take the final path component, handling both Unix and Windows separators.
    let name = path
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(path);
    let dot = name.rfind('.')?;
    // A leading dot at index 0 means a dotfile with no extension.
    if dot == 0 {
        return None;
    }
    let ext = &name[dot + 1..];
    if ext.is_empty() {
        None
    } else {
        Some(ext)
    }
}

/// Sniffs a MIME type from the leading "magic" bytes of a buffer.
///
/// Recognizes a small set of common signatures: PNG, JPEG, GIF, PDF, ZIP and
/// GZIP. Returns `None` when no signature matches or the buffer is too short.
/// Note that ZIP-based container formats (such as some office documents) also
/// match the ZIP signature.
///
/// # Examples
///
/// ```
/// use nyx_mime::guess_from_magic;
///
/// assert_eq!(guess_from_magic(b"GIF89a...."), Some("image/gif"));
/// assert_eq!(guess_from_magic(b"%PDF-1.7"), Some("application/pdf"));
/// assert_eq!(guess_from_magic(b""), None);
/// assert_eq!(guess_from_magic(b"plain text"), None);
/// ```
pub fn guess_from_magic(bytes: &[u8]) -> Option<&'static str> {
    // PNG: 89 50 4E 47 0D 0A 1A 0A
    if bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some("image/png");
    }
    // JPEG: FF D8 FF
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("image/jpeg");
    }
    // GIF: "GIF87a" or "GIF89a"
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some("image/gif");
    }
    // PDF: "%PDF-"
    if bytes.starts_with(b"%PDF-") {
        return Some("application/pdf");
    }
    // GZIP: 1F 8B
    if bytes.starts_with(&[0x1F, 0x8B]) {
        return Some("application/gzip");
    }
    // ZIP: "PK\x03\x04" (local file header) — checked after GZIP. Also accepts
    // the empty-archive ("PK\x05\x06") and spanned ("PK\x07\x08") markers.
    if bytes.starts_with(b"PK\x03\x04")
        || bytes.starts_with(b"PK\x05\x06")
        || bytes.starts_with(b"PK\x07\x08")
    {
        return Some("application/zip");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_happy_path() {
        assert_eq!(from_extension("txt"), Some("text/plain"));
        assert_eq!(from_extension("html"), Some("text/html"));
        assert_eq!(from_extension("css"), Some("text/css"));
        assert_eq!(from_extension("js"), Some("text/javascript"));
        assert_eq!(from_extension("json"), Some("application/json"));
        assert_eq!(from_extension("png"), Some("image/png"));
        assert_eq!(from_extension("pdf"), Some("application/pdf"));
        assert_eq!(from_extension("wasm"), Some("application/wasm"));
        assert_eq!(from_extension("woff2"), Some("font/woff2"));
        assert_eq!(from_extension("rs"), Some("text/x-rust"));
        assert_eq!(from_extension("toml"), Some("application/toml"));
        assert_eq!(from_extension("md"), Some("text/markdown"));
    }

    #[test]
    fn extension_is_case_insensitive() {
        assert_eq!(from_extension("PNG"), Some("image/png"));
        assert_eq!(from_extension("Html"), Some("text/html"));
        assert_eq!(from_extension("JsOn"), Some("application/json"));
        assert_eq!(from_extension("WEBP"), Some("image/webp"));
    }

    #[test]
    fn extension_strips_leading_dot() {
        assert_eq!(from_extension(".png"), Some("image/png"));
        assert_eq!(from_extension(".JPG"), Some("image/jpeg"));
        assert_eq!(from_extension(".tar"), Some("application/x-tar"));
    }

    #[test]
    fn jpeg_aliases_map_together() {
        assert_eq!(from_extension("jpg"), Some("image/jpeg"));
        assert_eq!(from_extension("jpeg"), Some("image/jpeg"));
        assert_eq!(from_extension("jpe"), Some("image/jpeg"));
    }

    #[test]
    fn extension_unknown_and_empty() {
        assert_eq!(from_extension("totallybogus"), None);
        assert_eq!(from_extension(""), None);
        assert_eq!(from_extension("."), None);
    }

    #[test]
    fn path_happy_and_nested() {
        assert_eq!(from_path("a/b/c.png"), "image/png");
        assert_eq!(from_path("/var/www/index.html"), "text/html");
        assert_eq!(from_path("C:\\Users\\x\\style.css"), "text/css");
    }

    #[test]
    fn path_multi_dot_uses_last_segment() {
        assert_eq!(from_path("archive.tar.gz"), "application/gzip");
        assert_eq!(from_path("backup.2024.zip"), "application/zip");
    }

    #[test]
    fn path_fallbacks() {
        assert_eq!(from_path("README"), OCTET_STREAM);
        assert_eq!(from_path("noext."), OCTET_STREAM);
        assert_eq!(from_path(".gitignore"), OCTET_STREAM);
        assert_eq!(from_path("dir.with.dots/file"), OCTET_STREAM);
        assert_eq!(from_path("weird.xyzqq"), OCTET_STREAM);
    }

    #[test]
    fn magic_recognizes_known_signatures() {
        let png = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00];
        assert_eq!(guess_from_magic(&png), Some("image/png"));

        let jpeg = [0xFF, 0xD8, 0xFF, 0xE0, 0x00];
        assert_eq!(guess_from_magic(&jpeg), Some("image/jpeg"));

        assert_eq!(guess_from_magic(b"GIF87a more"), Some("image/gif"));
        assert_eq!(guess_from_magic(b"GIF89a more"), Some("image/gif"));
        assert_eq!(guess_from_magic(b"%PDF-1.4 ..."), Some("application/pdf"));

        let gz = [0x1F, 0x8B, 0x08, 0x00];
        assert_eq!(guess_from_magic(&gz), Some("application/gzip"));

        assert_eq!(guess_from_magic(b"PK\x03\x04rest"), Some("application/zip"));
        assert_eq!(guess_from_magic(b"PK\x05\x06"), Some("application/zip"));
    }

    #[test]
    fn magic_rejects_unknown_and_short() {
        assert_eq!(guess_from_magic(b""), None);
        assert_eq!(guess_from_magic(b"hello world"), None);
        // Too short to be a full PNG signature.
        assert_eq!(guess_from_magic(&[0x89, 0x50]), None);
        // Single byte that prefixes GZIP but is incomplete.
        assert_eq!(guess_from_magic(&[0x1F]), None);
    }

    #[test]
    fn fallback_constant_value() {
        assert_eq!(OCTET_STREAM, "application/octet-stream");
        assert_eq!(from_path(""), OCTET_STREAM);
    }
}

//! Deterministic URL/file slugify utilities, pure `std`, zero dependencies.
//!
//! This crate turns arbitrary text into clean, lowercase, ASCII "slugs" suitable
//! for URLs and file names. Common Latin-1 accented characters are transliterated
//! to their closest ASCII equivalents (e.g. `à -> a`, `é -> e`, `ñ -> n`, `ü -> u`,
//! `ß -> ss`). Any run of non-alphanumeric characters is collapsed into a single
//! separator, and leading/trailing separators are trimmed.
//!
//! All functions are pure and deterministic: identical input always yields
//! identical output, with no reliance on wall-clock time or randomness.
//!
//! # Example
//!
//! ```
//! use nyx_slug::{slugify, slugify_with, is_slug};
//!
//! assert_eq!(slugify("  Crème Brûlée!! "), "creme-brulee");
//! assert_eq!(slugify_with("Hello, World", '_'), "hello_world");
//! assert!(is_slug("creme-brulee"));
//! assert!(!is_slug("Not A Slug"));
//! ```
#![forbid(unsafe_code)]

/// The default separator used by [`slugify`] and [`is_slug`].
pub const DEFAULT_SEPARATOR: char = '-';

/// Transliterate a single `char` to an ASCII replacement string.
///
/// Returns `Some` with a (possibly multi-character) ASCII replacement for
/// known accented Latin-1 (and a few common Latin Extended-A) characters,
/// or `None` if no transliteration is defined for `c`.
///
/// The replacement is always lowercase ASCII, since slugs are lowercased.
fn transliterate(c: char) -> Option<&'static str> {
    let s = match c {
        // a
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' => "a",
        'æ' | 'Æ' => "ae",
        // c
        'ç' | 'Ç' => "c",
        // d
        'ð' | 'Ð' => "d",
        // e
        'è' | 'é' | 'ê' | 'ë' | 'È' | 'É' | 'Ê' | 'Ë' => "e",
        // i
        'ì' | 'í' | 'î' | 'ï' | 'Ì' | 'Í' | 'Î' | 'Ï' => "i",
        // n
        'ñ' | 'Ñ' => "n",
        // o
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ø' => "o",
        'œ' | 'Œ' => "oe",
        // u
        'ù' | 'ú' | 'û' | 'ü' | 'Ù' | 'Ú' | 'Û' | 'Ü' => "u",
        // y
        'ý' | 'ÿ' | 'Ý' => "y",
        // sharp s
        'ß' => "ss",
        // thorn
        'þ' | 'Þ' => "th",
        _ => return None,
    };
    Some(s)
}

/// Convert `s` into a slug using `separator` to join word groups.
///
/// The process is:
/// 1. Lowercase ASCII letters and transliterate known accented characters.
/// 2. Keep ASCII alphanumeric characters as-is.
/// 3. Replace every run of other characters with a single `separator`.
/// 4. Trim leading and trailing separators and collapse repeats.
///
/// Empty input or input consisting solely of symbols yields an empty `String`.
///
/// If `separator` is itself an ASCII alphanumeric character, it is still used
/// verbatim as the joining character (this is allowed but produces slugs that
/// will not satisfy [`is_slug`]).
///
/// # Examples
///
/// ```
/// use nyx_slug::slugify_with;
///
/// assert_eq!(slugify_with("Hello, World!", '_'), "hello_world");
/// assert_eq!(slugify_with("@@@", '-'), "");
/// ```
pub fn slugify_with(s: &str, separator: char) -> String {
    let mut out = String::with_capacity(s.len());
    // Whether a separator is queued to be written before the next real char.
    let mut want_separator = false;
    // Whether we have emitted any real content yet (controls leading trim).
    let mut started = false;

    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() {
            if started && want_separator {
                out.push(separator);
            }
            out.push(ch.to_ascii_lowercase());
            started = true;
            want_separator = false;
        } else if let Some(rep) = transliterate(ch) {
            if started && want_separator {
                out.push(separator);
            }
            out.push_str(rep);
            started = true;
            want_separator = false;
        } else if started {
            // Mark that a boundary occurred; only materialized if more content
            // follows, which trims trailing separators automatically.
            want_separator = true;
        }
    }

    out
}

/// Convert `s` into a slug using the [`DEFAULT_SEPARATOR`] (`-`).
///
/// Equivalent to `slugify_with(s, '-')`.
///
/// # Examples
///
/// ```
/// use nyx_slug::slugify;
///
/// assert_eq!(slugify("Naïve Café"), "naive-cafe");
/// assert_eq!(slugify("straße"), "strasse");
/// assert_eq!(slugify("  ---  "), "");
/// ```
pub fn slugify(s: &str) -> String {
    slugify_with(s, DEFAULT_SEPARATOR)
}

/// Return `true` if `s` is already a valid canonical slug.
///
/// A valid slug is non-empty, contains only lowercase ASCII letters, digits,
/// and the [`DEFAULT_SEPARATOR`], has no leading or trailing separator, and
/// no two consecutive separators. The empty string is not a valid slug.
///
/// This is exactly the set of strings that are fixed points of [`slugify`]:
/// `is_slug(s)` is `true` iff `slugify(s) == s` and `s` is non-empty.
///
/// # Examples
///
/// ```
/// use nyx_slug::is_slug;
///
/// assert!(is_slug("hello-world"));
/// assert!(is_slug("abc123"));
/// assert!(!is_slug(""));
/// assert!(!is_slug("-hello"));
/// assert!(!is_slug("hello--world"));
/// assert!(!is_slug("Hello"));
/// ```
pub fn is_slug(s: &str) -> bool {
    if s.is_empty() {
        return false;
    }
    let bytes = s.as_bytes();
    // No leading or trailing separator.
    if bytes[0] == DEFAULT_SEPARATOR as u8 || bytes[bytes.len() - 1] == DEFAULT_SEPARATOR as u8 {
        return false;
    }
    let mut prev_sep = false;
    for &b in bytes {
        if b == DEFAULT_SEPARATOR as u8 {
            // No consecutive separators.
            if prev_sep {
                return false;
            }
            prev_sep = true;
        } else if b.is_ascii_lowercase() || b.is_ascii_digit() {
            prev_sep = false;
        } else {
            // Any other byte (uppercase, symbol, non-ASCII) is invalid.
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic_lowercase_and_spaces() {
        assert_eq!(slugify("Hello World"), "hello-world");
        assert_eq!(slugify("UPPER case"), "upper-case");
    }

    #[test]
    fn trims_and_collapses_separators() {
        assert_eq!(slugify("  leading and trailing  "), "leading-and-trailing");
        assert_eq!(slugify("a---b___c   d"), "a-b-c-d");
        assert_eq!(slugify("...dots...everywhere..."), "dots-everywhere");
    }

    #[test]
    fn transliterates_accents() {
        assert_eq!(slugify("Crème Brûlée"), "creme-brulee");
        assert_eq!(slugify("Naïve Café"), "naive-cafe");
        assert_eq!(slugify("piñata"), "pinata");
        assert_eq!(slugify("über"), "uber");
    }

    #[test]
    fn transliterates_multichar_replacements() {
        assert_eq!(slugify("straße"), "strasse");
        assert_eq!(slugify("Æther"), "aether");
        assert_eq!(slugify("cœur"), "coeur");
        assert_eq!(slugify("Þor"), "thor");
    }

    #[test]
    fn empty_and_all_symbol_input() {
        assert_eq!(slugify(""), "");
        assert_eq!(slugify("!!!"), "");
        assert_eq!(slugify("   "), "");
        assert_eq!(slugify("---"), "");
        assert_eq!(slugify("@#$%^&*()"), "");
    }

    #[test]
    fn alphanumeric_is_preserved() {
        assert_eq!(slugify("Route 66 to v2.0"), "route-66-to-v2-0");
        assert_eq!(slugify("abc123"), "abc123");
    }

    #[test]
    fn slugify_with_custom_separator() {
        assert_eq!(slugify_with("Hello, World!", '_'), "hello_world");
        assert_eq!(slugify_with("a b c", '.'), "a.b.c");
        assert_eq!(slugify_with("  spaced  out  ", '_'), "spaced_out");
        assert_eq!(slugify_with("", '_'), "");
    }

    #[test]
    fn is_slug_validation() {
        assert!(is_slug("hello-world"));
        assert!(is_slug("abc"));
        assert!(is_slug("a1-b2-c3"));
        assert!(!is_slug(""));
        assert!(!is_slug("-leading"));
        assert!(!is_slug("trailing-"));
        assert!(!is_slug("double--dash"));
        assert!(!is_slug("Has Space"));
        assert!(!is_slug("UpperCase"));
        assert!(!is_slug("under_score"));
        assert!(!is_slug("café"));
    }

    #[test]
    fn slugify_output_is_always_a_valid_slug_or_empty() {
        let inputs = [
            "Hello, World!",
            "  ÀÉÎ Ünïcödé  ",
            "straße ßß",
            "---a---",
            "MiXeD 123 Stuff!!",
            "",
            "###",
        ];
        for input in inputs {
            let out = slugify(input);
            assert!(
                out.is_empty() || is_slug(&out),
                "slugify({input:?}) = {out:?} is neither empty nor a valid slug"
            );
        }
    }

    #[test]
    fn slugify_is_idempotent() {
        let inputs = ["Hello World", "Crème Brûlée", "a---b", "!!!", ""];
        for input in inputs {
            let once = slugify(input);
            let twice = slugify(&once);
            assert_eq!(once, twice, "slugify not idempotent for {input:?}");
        }
    }

    #[test]
    fn deterministic_repeated_calls() {
        let input = "Déjà Vu — Round 2!";
        let a = slugify(input);
        let b = slugify(input);
        assert_eq!(a, b);
        assert_eq!(a, "deja-vu-round-2");
    }
}

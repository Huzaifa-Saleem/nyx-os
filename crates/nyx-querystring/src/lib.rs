//! `nyx-querystring` — deterministic parsing and building of
//! `application/x-www-form-urlencoded` query strings using pure `std`.
//!
//! The encoding rules follow the WHATWG form-urlencoded conventions used by
//! HTML forms and URL query strings:
//!
//! - Pairs are separated by `&`; keys and values are separated by `=`.
//! - `+` decodes to a space (and a space encodes to `+`).
//! - `%XX` is a percent-encoded byte. Malformed sequences (e.g. a trailing
//!   `%` or `%G1`) are left literal rather than causing an error.
//! - Bare keys (no `=`) and empty values are supported.
//!
//! All functions are deterministic: identical input always yields identical
//! output, with no reliance on clocks, randomness, or global state.
//!
//! # Examples
//!
//! ```
//! use nyx_querystring::{build, get, parse};
//!
//! let qs = build(&[("name", "Ada Lovelace"), ("lang", "rust")]);
//! assert_eq!(qs, "name=Ada+Lovelace&lang=rust");
//!
//! let pairs = parse(&qs);
//! assert_eq!(pairs[0], ("name".to_string(), "Ada Lovelace".to_string()));
//!
//! assert_eq!(get(&qs, "lang"), Some("rust".to_string()));
//! assert_eq!(get(&qs, "missing"), None);
//! ```

#![forbid(unsafe_code)]

/// Parses an `application/x-www-form-urlencoded` query string into an ordered
/// list of decoded `(key, value)` pairs.
///
/// Leading `?` is ignored if present. Empty segments (e.g. produced by a
/// trailing or doubled `&`) are skipped. A segment with no `=` is treated as a
/// bare key with an empty value. Percent-decoding is applied to both keys and
/// values, and `+` is decoded to a space. Malformed percent sequences are left
/// literal.
///
/// # Examples
///
/// ```
/// use nyx_querystring::parse;
///
/// let pairs = parse("a=1&b=&c");
/// assert_eq!(
///     pairs,
///     vec![
///         ("a".to_string(), "1".to_string()),
///         ("b".to_string(), String::new()),
///         ("c".to_string(), String::new()),
///     ]
/// );
/// ```
pub fn parse(qs: &str) -> Vec<(String, String)> {
    let qs = qs.strip_prefix('?').unwrap_or(qs);
    let mut out = Vec::new();
    for segment in qs.split('&') {
        if segment.is_empty() {
            continue;
        }
        let (raw_key, raw_val) = match segment.split_once('=') {
            Some((k, v)) => (k, v),
            None => (segment, ""),
        };
        out.push((decode(raw_key), decode(raw_val)));
    }
    out
}

/// Builds an `application/x-www-form-urlencoded` query string from a slice of
/// `(key, value)` pairs.
///
/// Keys and values are percent-encoded (spaces become `+`), pairs are joined
/// with `&`, and each pair is rendered as `key=value`. The output preserves the
/// order of the input.
///
/// # Examples
///
/// ```
/// use nyx_querystring::build;
///
/// assert_eq!(build(&[("q", "a b"), ("x", "1")]), "q=a+b&x=1");
/// assert_eq!(build(&[]), "");
/// ```
pub fn build(pairs: &[(&str, &str)]) -> String {
    let mut out = String::new();
    for (i, (key, val)) in pairs.iter().enumerate() {
        if i > 0 {
            out.push('&');
        }
        encode_into(&mut out, key);
        out.push('=');
        encode_into(&mut out, val);
    }
    out
}

/// Returns the decoded value of the first pair whose decoded key equals `key`.
///
/// Returns `None` if no key matches. This mirrors the semantics of looking up a
/// single query parameter where only the first occurrence is significant.
///
/// # Examples
///
/// ```
/// use nyx_querystring::get;
///
/// assert_eq!(get("a=1&a=2", "a"), Some("1".to_string()));
/// assert_eq!(get("a=1", "b"), None);
/// ```
pub fn get(qs: &str, key: &str) -> Option<String> {
    parse(qs)
        .into_iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v)
}

/// Decodes a single form-urlencoded component: `+` becomes a space and `%XX`
/// becomes the corresponding byte. Malformed percent sequences are preserved
/// literally. The resulting bytes are interpreted as UTF-8; any invalid
/// sequences are replaced with the Unicode replacement character so the
/// function never panics.
fn decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' => {
                // Need two following hex digits to form a valid byte.
                match (hex_val(bytes.get(i + 1)), hex_val(bytes.get(i + 2))) {
                    (Some(hi), Some(lo)) => {
                        out.push(hi * 16 + lo);
                        i += 3;
                    }
                    // Malformed: keep the '%' literal and advance by one.
                    _ => {
                        out.push(b'%');
                        i += 1;
                    }
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Returns the numeric value (0-15) of an ASCII hex digit, or `None` for any
/// non-hex byte or missing byte.
fn hex_val(byte: Option<&u8>) -> Option<u8> {
    match byte {
        Some(b @ b'0'..=b'9') => Some(b - b'0'),
        Some(b @ b'a'..=b'f') => Some(b - b'a' + 10),
        Some(b @ b'A'..=b'F') => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Percent-encodes `input` into `out`. Unreserved characters
/// (`A-Z a-z 0-9 - _ . ~`) are passed through verbatim, a space becomes `+`,
/// and every other byte is written as `%XX` with uppercase hex digits.
fn encode_into(out: &mut String, input: &str) {
    for &byte in input.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            b' ' => out.push('+'),
            _ => {
                out.push('%');
                out.push(hex_digit(byte >> 4));
                out.push(hex_digit(byte & 0x0F));
            }
        }
    }
}

/// Maps a nibble (0-15) to its uppercase ASCII hex digit.
fn hex_digit(nibble: u8) -> char {
    match nibble {
        0..=9 => (b'0' + nibble) as char,
        _ => (b'A' + (nibble - 10)) as char,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_basic_pairs() {
        let pairs = parse("a=1&b=2");
        assert_eq!(
            pairs,
            vec![
                ("a".to_string(), "1".to_string()),
                ("b".to_string(), "2".to_string()),
            ]
        );
    }

    #[test]
    fn parse_bare_key_and_empty_value() {
        let pairs = parse("flag&empty=&x=9");
        assert_eq!(
            pairs,
            vec![
                ("flag".to_string(), String::new()),
                ("empty".to_string(), String::new()),
                ("x".to_string(), "9".to_string()),
            ]
        );
    }

    #[test]
    fn parse_plus_and_percent_decoding() {
        let pairs = parse("q=a+b&name=Ada%20Lovelace");
        assert_eq!(
            pairs,
            vec![
                ("q".to_string(), "a b".to_string()),
                ("name".to_string(), "Ada Lovelace".to_string()),
            ]
        );
    }

    #[test]
    fn parse_decodes_keys_too() {
        let pairs = parse("a%20b=c");
        assert_eq!(pairs, vec![("a b".to_string(), "c".to_string())]);
    }

    #[test]
    fn parse_skips_empty_segments_and_leading_question_mark() {
        let pairs = parse("?&a=1&&b=2&");
        assert_eq!(
            pairs,
            vec![
                ("a".to_string(), "1".to_string()),
                ("b".to_string(), "2".to_string()),
            ]
        );
    }

    #[test]
    fn parse_malformed_percent_left_literal() {
        // Trailing '%', a '%' with one digit, and invalid hex are all literal.
        let pairs = parse("a=100%&b=%2&c=%G1&d=%4");
        assert_eq!(
            pairs,
            vec![
                ("a".to_string(), "100%".to_string()),
                ("b".to_string(), "%2".to_string()),
                ("c".to_string(), "%G1".to_string()),
                ("d".to_string(), "%4".to_string()),
            ]
        );
    }

    #[test]
    fn parse_only_first_equals_splits() {
        let pairs = parse("eq=a=b=c");
        assert_eq!(pairs, vec![("eq".to_string(), "a=b=c".to_string())]);
    }

    #[test]
    fn parse_empty_input() {
        assert!(parse("").is_empty());
        assert!(parse("?").is_empty());
        assert!(parse("&&").is_empty());
    }

    #[test]
    fn build_encodes_and_joins() {
        assert_eq!(build(&[("q", "a b"), ("x", "1")]), "q=a+b&x=1");
        assert_eq!(build(&[]), "");
        assert_eq!(build(&[("k", "")]), "k=");
    }

    #[test]
    fn build_percent_encodes_reserved() {
        // '&', '=', '/', and '%' must be escaped; unreserved chars pass through.
        assert_eq!(
            build(&[("a&b=c", "x/y%z")]),
            "a%26b%3Dc=x%2Fy%25z"
        );
        assert_eq!(build(&[("safe-._~", "OK1")]), "safe-._~=OK1");
    }

    #[test]
    fn build_encodes_non_ascii_utf8() {
        // 'é' is U+00E9 -> UTF-8 bytes 0xC3 0xA9.
        assert_eq!(build(&[("c", "é")]), "c=%C3%A9");
    }

    #[test]
    fn round_trip_preserves_values() {
        let original = [
            ("name", "Ada Lovelace"),
            ("note", "100% sure & done"),
            ("path", "/usr/bin"),
            ("unicode", "café ☕"),
        ];
        let built = build(&original);
        let parsed = parse(&built);
        let parsed_refs: Vec<(&str, &str)> = parsed
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        assert_eq!(parsed_refs, original.to_vec());
    }

    #[test]
    fn get_returns_first_match_or_none() {
        assert_eq!(get("a=1&a=2&b=3", "a"), Some("1".to_string()));
        assert_eq!(get("a=1&b=3", "b"), Some("3".to_string()));
        assert_eq!(get("a=1", "missing"), None);
        assert_eq!(get("flag&x=9", "flag"), Some(String::new()));
    }

    #[test]
    fn get_matches_on_decoded_key() {
        assert_eq!(get("a%20b=yes", "a b"), Some("yes".to_string()));
    }

    #[test]
    fn determinism_repeated_calls_match() {
        let qs = "z=9&a=1&m=spaces+here%21";
        assert_eq!(parse(qs), parse(qs));
        let pairs = [("a", "1 2"), ("b", "x&y")];
        assert_eq!(build(&pairs), build(&pairs));
    }
}

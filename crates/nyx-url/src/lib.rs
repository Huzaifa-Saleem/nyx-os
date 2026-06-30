//! `nyx-url` is a small, pure-`std` URL parser with no external dependencies.
//!
//! It splits a URL into its components (scheme, userinfo, host, port, path,
//! query and fragment), reassembles them via [`Display`], and provides
//! convenience helpers such as [`Url::origin`] and [`Url::query_pairs`]. It
//! also exposes standalone [`percent_encode`] and [`percent_decode`]
//! functions. All parsing is deterministic and never panics on malformed
//! input — errors are reported through [`UrlError`].
//!
//! ```
//! use nyx_url::Url;
//!
//! let url = Url::parse("https://user:pw@example.com:8080/a/b?x=1&y=2#frag").unwrap();
//! assert_eq!(url.scheme, "https");
//! assert_eq!(url.host, "example.com");
//! assert_eq!(url.port, Some(8080));
//! assert_eq!(url.origin(), "https://example.com:8080");
//! assert_eq!(url.query_pairs(), vec![
//!     ("x".to_string(), "1".to_string()),
//!     ("y".to_string(), "2".to_string()),
//! ]);
//! assert_eq!(url.to_string(), "https://user:pw@example.com:8080/a/b?x=1&y=2#frag");
//! ```

#![forbid(unsafe_code)]

use std::fmt;

/// Errors that can occur while parsing or decoding a URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UrlError {
    /// The input did not contain a `scheme:` prefix.
    MissingScheme,
    /// The scheme contained characters outside `[A-Za-z0-9+.-]` or did not
    /// start with a letter.
    InvalidScheme(String),
    /// The authority required a host but none was present.
    MissingHost,
    /// The port was non-numeric or out of the `0..=65535` range.
    InvalidPort(String),
    /// A percent-escape (`%XX`) was malformed or truncated.
    InvalidPercentEncoding(String),
    /// Decoded bytes were not valid UTF-8.
    InvalidUtf8,
}

impl fmt::Display for UrlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UrlError::MissingScheme => write!(f, "missing scheme"),
            UrlError::InvalidScheme(s) => write!(f, "invalid scheme: {s}"),
            UrlError::MissingHost => write!(f, "missing host"),
            UrlError::InvalidPort(s) => write!(f, "invalid port: {s}"),
            UrlError::InvalidPercentEncoding(s) => {
                write!(f, "invalid percent-encoding: {s}")
            }
            UrlError::InvalidUtf8 => write!(f, "decoded bytes are not valid UTF-8"),
        }
    }
}

impl std::error::Error for UrlError {}

/// A parsed URL broken into its constituent components.
///
/// Components that are absent from the source are represented by empty strings
/// (for `username`, `password`, `host` and `path`) or `None` (for `port`,
/// `query` and `fragment`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Url {
    /// The scheme, lowercased (e.g. `"https"`).
    pub scheme: String,
    /// The userinfo username, or `""` if absent.
    pub username: String,
    /// The userinfo password, or `""` if absent.
    pub password: String,
    /// The host, or `""` if the URL has no authority.
    pub host: String,
    /// The port, if explicitly specified.
    pub port: Option<u16>,
    /// The path, or `""` if absent.
    pub path: String,
    /// The query string (without the leading `?`), if present.
    pub query: Option<String>,
    /// The fragment (without the leading `#`), if present.
    pub fragment: Option<String>,
}

impl Url {
    /// Parses a URL string into a [`Url`].
    ///
    /// The scheme is required and validated. If an authority (`//...`) is
    /// present, the host, optional userinfo and optional port are extracted;
    /// the port is validated to be a `u16`. Missing components are tolerated.
    ///
    /// # Errors
    ///
    /// Returns a [`UrlError`] if the scheme is missing or invalid, the port is
    /// invalid, or (when an authority marker is present) the host is empty.
    ///
    /// ```
    /// use nyx_url::Url;
    /// let u = Url::parse("ftp://host/dir/file.txt").unwrap();
    /// assert_eq!(u.scheme, "ftp");
    /// assert_eq!(u.path, "/dir/file.txt");
    /// ```
    pub fn parse(input: &str) -> Result<Url, UrlError> {
        // 1. Split off the scheme.
        let colon = input.find(':').ok_or(UrlError::MissingScheme)?;
        let scheme_raw = &input[..colon];
        let scheme = validate_scheme(scheme_raw)?;
        let mut rest = &input[colon + 1..];

        let mut url = Url {
            scheme,
            ..Url::default()
        };

        // 2. Optional authority component, introduced by "//".
        if let Some(after) = rest.strip_prefix("//") {
            // Authority ends at the first '/', '?' or '#'.
            let auth_end = after.find(['/', '?', '#']).unwrap_or(after.len());
            let authority = &after[..auth_end];
            parse_authority(authority, &mut url)?;
            rest = &after[auth_end..];
        }

        // 3. Split the remainder into path, query and fragment.
        // Fragment first (everything after the first '#').
        let (before_fragment, fragment) = match rest.find('#') {
            Some(i) => (&rest[..i], Some(rest[i + 1..].to_string())),
            None => (rest, None),
        };
        url.fragment = fragment;

        // Query (everything after the first '?').
        let (path, query) = match before_fragment.find('?') {
            Some(i) => (
                &before_fragment[..i],
                Some(before_fragment[i + 1..].to_string()),
            ),
            None => (before_fragment, None),
        };
        url.path = path.to_string();
        url.query = query;

        Ok(url)
    }

    /// Returns the origin of the URL: `scheme://host[:port]`.
    ///
    /// If the URL has no host, only the scheme (with the trailing `://`) is
    /// returned.
    ///
    /// ```
    /// use nyx_url::Url;
    /// let u = Url::parse("https://example.com:443/x").unwrap();
    /// assert_eq!(u.origin(), "https://example.com:443");
    /// ```
    pub fn origin(&self) -> String {
        match self.port {
            Some(p) => format!("{}://{}:{}", self.scheme, self.host, p),
            None => format!("{}://{}", self.scheme, self.host),
        }
    }

    /// Returns the `key=value` pairs of the query string.
    ///
    /// Keys and values are percent-decoded; a `+` is treated as a space. A
    /// component that fails to decode is left in its raw, encoded form rather
    /// than producing an error. Pairs without `=` yield an empty value.
    ///
    /// ```
    /// use nyx_url::Url;
    /// let u = Url::parse("http://h/?a=1&b=hello%20world&c").unwrap();
    /// assert_eq!(u.query_pairs(), vec![
    ///     ("a".to_string(), "1".to_string()),
    ///     ("b".to_string(), "hello world".to_string()),
    ///     ("c".to_string(), String::new()),
    /// ]);
    /// ```
    pub fn query_pairs(&self) -> Vec<(String, String)> {
        let mut pairs = Vec::new();
        let query = match &self.query {
            Some(q) => q,
            None => return pairs,
        };
        for segment in query.split('&') {
            if segment.is_empty() {
                continue;
            }
            let (raw_key, raw_val) = match segment.find('=') {
                Some(i) => (&segment[..i], &segment[i + 1..]),
                None => (segment, ""),
            };
            let key = decode_form_component(raw_key);
            let val = decode_form_component(raw_val);
            pairs.push((key, val));
        }
        pairs
    }
}

impl fmt::Display for Url {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:", self.scheme)?;
        // An authority is present whenever there is a host or userinfo.
        let has_authority = !self.host.is_empty()
            || !self.username.is_empty()
            || !self.password.is_empty();
        if has_authority {
            write!(f, "//")?;
            if !self.username.is_empty() || !self.password.is_empty() {
                write!(f, "{}", self.username)?;
                if !self.password.is_empty() {
                    write!(f, ":{}", self.password)?;
                }
                write!(f, "@")?;
            }
            write!(f, "{}", self.host)?;
            if let Some(port) = self.port {
                write!(f, ":{port}")?;
            }
        }
        write!(f, "{}", self.path)?;
        if let Some(q) = &self.query {
            write!(f, "?{q}")?;
        }
        if let Some(fragment) = &self.fragment {
            write!(f, "#{fragment}")?;
        }
        Ok(())
    }
}

/// Validates a scheme and returns it lowercased.
///
/// A scheme must be non-empty, start with an ASCII letter, and otherwise
/// contain only ASCII letters, digits, `+`, `-` or `.`.
fn validate_scheme(scheme: &str) -> Result<String, UrlError> {
    let mut chars = scheme.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() => {}
        _ => return Err(UrlError::InvalidScheme(scheme.to_string())),
    }
    for c in chars {
        if !(c.is_ascii_alphanumeric() || c == '+' || c == '-' || c == '.') {
            return Err(UrlError::InvalidScheme(scheme.to_string()));
        }
    }
    Ok(scheme.to_ascii_lowercase())
}

/// Parses the authority component `[userinfo@]host[:port]` into `url`.
fn parse_authority(authority: &str, url: &mut Url) -> Result<(), UrlError> {
    // Split userinfo from host on the last '@' so that any '@' inside the
    // userinfo (encoded or otherwise) is handled gracefully.
    let host_part = match authority.rfind('@') {
        Some(i) => {
            let userinfo = &authority[..i];
            match userinfo.find(':') {
                Some(j) => {
                    url.username = userinfo[..j].to_string();
                    url.password = userinfo[j + 1..].to_string();
                }
                None => {
                    url.username = userinfo.to_string();
                }
            }
            &authority[i + 1..]
        }
        None => authority,
    };

    // Split host from port. To allow bracketed IPv6 hosts like `[::1]:80`,
    // only treat a ':' after a closing bracket (or with no brackets) as a
    // port separator.
    let (host, port_str) = split_host_port(host_part);

    if host.is_empty() {
        return Err(UrlError::MissingHost);
    }
    url.host = host.to_string();

    if let Some(p) = port_str {
        if p.is_empty() {
            // An empty port (e.g. "host:") is treated as "no port".
            url.port = None;
        } else {
            let parsed = p
                .parse::<u16>()
                .map_err(|_| UrlError::InvalidPort(p.to_string()))?;
            url.port = Some(parsed);
        }
    }

    Ok(())
}

/// Splits `host[:port]`, accounting for bracketed IPv6 literals.
fn split_host_port(input: &str) -> (&str, Option<&str>) {
    if let Some(close) = input.rfind(']') {
        // Bracketed host; a port may follow the closing bracket.
        let after = &input[close + 1..];
        if let Some(rest) = after.strip_prefix(':') {
            return (&input[..=close], Some(rest));
        }
        return (input, None);
    }
    match input.rfind(':') {
        Some(i) => (&input[..i], Some(&input[i + 1..])),
        None => (input, None),
    }
}

/// Decodes an `application/x-www-form-urlencoded` component, turning `+` into a
/// space and resolving `%XX` escapes. On decode failure the raw input is
/// returned unchanged.
fn decode_form_component(s: &str) -> String {
    let with_spaces = s.replace('+', " ");
    match percent_decode(&with_spaces) {
        Ok(decoded) => decoded,
        Err(_) => with_spaces,
    }
}

/// Percent-encodes `s`, leaving unreserved characters and any byte present in
/// `safe` untouched.
///
/// Unreserved characters (`A-Z a-z 0-9 - _ . ~`) are always passed through.
/// Every other byte is emitted as `%XX` unless its corresponding character
/// appears in `safe`.
///
/// ```
/// use nyx_url::percent_encode;
/// assert_eq!(percent_encode("a b/c", ""), "a%20b%2Fc");
/// assert_eq!(percent_encode("a b/c", "/"), "a%20b/c");
/// ```
pub fn percent_encode(s: &str, safe: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for &b in s.as_bytes() {
        if is_unreserved(b) || safe.as_bytes().contains(&b) {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(hex_digit(b >> 4));
            out.push(hex_digit(b & 0x0F));
        }
    }
    out
}

/// Percent-decodes `s`, resolving every `%XX` escape into the corresponding
/// byte and interpreting the result as UTF-8.
///
/// # Errors
///
/// Returns [`UrlError::InvalidPercentEncoding`] if a `%` is not followed by two
/// hexadecimal digits, or [`UrlError::InvalidUtf8`] if the decoded bytes are
/// not valid UTF-8.
///
/// ```
/// use nyx_url::percent_decode;
/// assert_eq!(percent_decode("a%20b").unwrap(), "a b");
/// ```
pub fn percent_decode(s: &str) -> Result<String, UrlError> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'%' {
            if i + 2 >= bytes.len() {
                return Err(UrlError::InvalidPercentEncoding(s[i..].to_string()));
            }
            let hi = hex_value(bytes[i + 1])
                .ok_or_else(|| UrlError::InvalidPercentEncoding(s[i..i + 3].to_string()))?;
            let lo = hex_value(bytes[i + 2])
                .ok_or_else(|| UrlError::InvalidPercentEncoding(s[i..i + 3].to_string()))?;
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(b);
            i += 1;
        }
    }
    String::from_utf8(out).map_err(|_| UrlError::InvalidUtf8)
}

/// Returns `true` for RFC 3986 unreserved characters.
fn is_unreserved(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~')
}

/// Maps a 4-bit nibble to its uppercase hex digit.
fn hex_digit(n: u8) -> char {
    match n {
        0..=9 => (b'0' + n) as char,
        _ => (b'A' + (n - 10)) as char,
    }
}

/// Maps a hex ASCII byte to its numeric value, or `None` if not hex.
fn hex_value(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_full_url() {
        let u = Url::parse("https://user:pw@host:8080/a/b?x=1#frag").unwrap();
        assert_eq!(u.scheme, "https");
        assert_eq!(u.username, "user");
        assert_eq!(u.password, "pw");
        assert_eq!(u.host, "host");
        assert_eq!(u.port, Some(8080));
        assert_eq!(u.path, "/a/b");
        assert_eq!(u.query.as_deref(), Some("x=1"));
        assert_eq!(u.fragment.as_deref(), Some("frag"));
    }

    #[test]
    fn tolerates_missing_components() {
        let u = Url::parse("http://example.com").unwrap();
        assert_eq!(u.scheme, "http");
        assert_eq!(u.username, "");
        assert_eq!(u.password, "");
        assert_eq!(u.host, "example.com");
        assert_eq!(u.port, None);
        assert_eq!(u.path, "");
        assert_eq!(u.query, None);
        assert_eq!(u.fragment, None);
    }

    #[test]
    fn scheme_is_lowercased_and_no_authority_paths_work() {
        let u = Url::parse("MAILTO:alice@example.com").unwrap();
        assert_eq!(u.scheme, "mailto");
        assert_eq!(u.host, "");
        // Without "//" the remainder is the path.
        assert_eq!(u.path, "alice@example.com");
    }

    #[test]
    fn missing_scheme_is_error() {
        assert_eq!(Url::parse("example.com/path"), Err(UrlError::MissingScheme));
    }

    #[test]
    fn invalid_scheme_is_error() {
        // Leading digit is invalid.
        assert!(matches!(
            Url::parse("1http://h/"),
            Err(UrlError::InvalidScheme(_))
        ));
        // Illegal character in scheme.
        assert!(matches!(
            Url::parse("ht!tp://h/"),
            Err(UrlError::InvalidScheme(_))
        ));
    }

    #[test]
    fn invalid_and_missing_port() {
        assert!(matches!(
            Url::parse("http://h:99999/"),
            Err(UrlError::InvalidPort(_))
        ));
        assert!(matches!(
            Url::parse("http://h:abc/"),
            Err(UrlError::InvalidPort(_))
        ));
        // Empty authority -> missing host.
        assert_eq!(Url::parse("http:///path"), Err(UrlError::MissingHost));
        // Trailing colon with no port is tolerated.
        let u = Url::parse("http://h:/path").unwrap();
        assert_eq!(u.port, None);
        assert_eq!(u.host, "h");
    }

    #[test]
    fn ipv6_host_with_port() {
        let u = Url::parse("http://[::1]:8080/p").unwrap();
        assert_eq!(u.host, "[::1]");
        assert_eq!(u.port, Some(8080));
        assert_eq!(u.path, "/p");

        let u2 = Url::parse("http://[2001:db8::1]/").unwrap();
        assert_eq!(u2.host, "[2001:db8::1]");
        assert_eq!(u2.port, None);
    }

    #[test]
    fn origin_with_and_without_port() {
        let u = Url::parse("https://example.com:8080/x?y#z").unwrap();
        assert_eq!(u.origin(), "https://example.com:8080");
        let u2 = Url::parse("https://example.com/x").unwrap();
        assert_eq!(u2.origin(), "https://example.com");
    }

    #[test]
    fn query_pairs_decode_and_handle_edge_cases() {
        let u = Url::parse("http://h/?a=1&b=hello%20world&c&d=&e=a+b").unwrap();
        assert_eq!(
            u.query_pairs(),
            vec![
                ("a".to_string(), "1".to_string()),
                ("b".to_string(), "hello world".to_string()),
                ("c".to_string(), String::new()),
                ("d".to_string(), String::new()),
                ("e".to_string(), "a b".to_string()),
            ]
        );
        // No query at all.
        let u2 = Url::parse("http://h/").unwrap();
        assert!(u2.query_pairs().is_empty());
    }

    #[test]
    fn display_roundtrips() {
        let cases = [
            "https://user:pw@host:8080/a/b?x=1#frag",
            "http://example.com",
            "http://example.com/path",
            "https://example.com:443/x?y#z",
            "http://[::1]:8080/p",
            "mailto:alice@example.com",
        ];
        for c in cases {
            let u = Url::parse(c).unwrap();
            assert_eq!(u.to_string(), c, "roundtrip failed for {c}");
        }
    }

    #[test]
    fn username_only_userinfo_roundtrips() {
        let u = Url::parse("ftp://anon@host/pub").unwrap();
        assert_eq!(u.username, "anon");
        assert_eq!(u.password, "");
        assert_eq!(u.to_string(), "ftp://anon@host/pub");
    }

    #[test]
    fn percent_encode_respects_safe_set() {
        assert_eq!(percent_encode("a b/c", ""), "a%20b%2Fc");
        assert_eq!(percent_encode("a b/c", "/"), "a%20b/c");
        // Unreserved characters are never encoded.
        assert_eq!(percent_encode("A-Z_a.z~0", ""), "A-Z_a.z~0");
        // Multi-byte UTF-8 is encoded per byte, uppercase hex.
        assert_eq!(percent_encode("é", ""), "%C3%A9");
    }

    #[test]
    fn percent_decode_roundtrips_and_validates() {
        assert_eq!(percent_decode("a%20b%2Fc").unwrap(), "a b/c");
        assert_eq!(percent_decode("%C3%A9").unwrap(), "é");
        // Lowercase hex also decodes.
        assert_eq!(percent_decode("%c3%a9").unwrap(), "é");
        // Truncated escape.
        assert!(matches!(
            percent_decode("ab%4"),
            Err(UrlError::InvalidPercentEncoding(_))
        ));
        // Non-hex escape.
        assert!(matches!(
            percent_decode("ab%zz"),
            Err(UrlError::InvalidPercentEncoding(_))
        ));
        // Invalid UTF-8 (0xFF is not valid on its own).
        assert_eq!(percent_decode("%FF"), Err(UrlError::InvalidUtf8));
    }

    #[test]
    fn encode_decode_roundtrip() {
        let original = "name=Ælfred & co/ #1";
        let encoded = percent_encode(original, "");
        let decoded = percent_decode(&encoded).unwrap();
        assert_eq!(decoded, original);
    }

    #[test]
    fn error_display_is_human_readable() {
        assert_eq!(UrlError::MissingScheme.to_string(), "missing scheme");
        assert_eq!(
            UrlError::InvalidPort("x".into()).to_string(),
            "invalid port: x"
        );
    }
}

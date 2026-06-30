//! A deterministic, pure-`std` environment-variable model for Nyx OS.
//!
//! This crate provides an insertion-ordered [`Env`] map plus helpers for
//! shell-style variable expansion and `PATH`-style string manipulation. It
//! performs **no** real environment access, uses no clocks or randomness, and
//! never panics on runtime data — making its behaviour fully reproducible.
//!
//! # Example
//!
//! ```
//! use nyx_env::Env;
//!
//! let mut env = Env::new();
//! env.set("USER", "ada");
//! env.set("HOME", "/home/ada");
//!
//! // `$VAR` and `${VAR}` are expanded; `$$` becomes a literal '$'.
//! assert_eq!(env.expand("hi $USER, home=${HOME} cost=$$5"), "hi ada, home=/home/ada cost=$5");
//!
//! // Unknown variables expand to the empty string.
//! assert_eq!(env.expand("x=$MISSING."), "x=.");
//!
//! // PATH helpers split/join on ':' and drop empty segments.
//! assert_eq!(nyx_env::path_split("/bin::/usr/bin:"), vec!["/bin".to_string(), "/usr/bin".to_string()]);
//! assert_eq!(nyx_env::path_join(&["/bin".to_string(), "/usr/bin".to_string()]), "/bin:/usr/bin");
//! ```

#![forbid(unsafe_code)]

/// The separator character used by [`path_split`] and [`path_join`].
pub const PATH_SEPARATOR: char = ':';

/// An insertion-ordered map of environment variable names to values.
///
/// Insertion order is preserved for iteration, so serialising and rendering an
/// `Env` is deterministic. Setting an existing key updates its value in place
/// without changing its position.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Env {
    entries: Vec<(String, String)>,
}

impl Env {
    /// Creates a new, empty environment.
    pub fn new() -> Self {
        Env {
            entries: Vec::new(),
        }
    }

    /// Returns the index of `key` within the entry list, if present.
    fn position(&self, key: &str) -> Option<usize> {
        self.entries.iter().position(|(k, _)| k == key)
    }

    /// Returns the value bound to `key`, or `None` if the key is unset.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.position(key).map(|i| self.entries[i].1.as_str())
    }

    /// Sets `key` to `value`.
    ///
    /// If `key` already exists, its value is replaced and its position in the
    /// insertion order is preserved. Otherwise it is appended. Returns the
    /// previous value, if any.
    pub fn set(&mut self, key: impl Into<String>, value: impl Into<String>) -> Option<String> {
        let key = key.into();
        let value = value.into();
        match self.position(&key) {
            Some(i) => Some(std::mem::replace(&mut self.entries[i].1, value)),
            None => {
                self.entries.push((key, value));
                None
            }
        }
    }

    /// Removes `key` from the environment, returning its value if it was set.
    ///
    /// Remaining entries keep their relative insertion order.
    pub fn unset(&mut self, key: &str) -> Option<String> {
        self.position(key).map(|i| self.entries.remove(i).1)
    }

    /// Returns `true` if `key` is currently set.
    pub fn contains(&self, key: &str) -> bool {
        self.position(key).is_some()
    }

    /// Returns the number of variables currently set.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` if no variables are set.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Iterates over `(name, value)` pairs in insertion order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.entries
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
    }

    /// Expands `$VAR`, `${VAR}`, and `$$` references in `input`.
    ///
    /// Rules:
    /// - `$$` produces a literal `$`.
    /// - `$NAME` expands the longest run of valid identifier characters
    ///   (ASCII letters, digits, and `_`, where the first character is a
    ///   letter or `_`).
    /// - `${NAME}` expands the braced name; an unterminated or empty brace is
    ///   left verbatim.
    /// - Unknown variables expand to the empty string.
    /// - A lone `$` not starting a valid reference is left verbatim.
    ///
    /// This never panics and allocates a single output `String`.
    pub fn expand(&self, input: &str) -> String {
        let mut out = String::with_capacity(input.len());
        let bytes = input.as_bytes();
        let mut i = 0;

        while i < bytes.len() {
            if bytes[i] != b'$' {
                // Copy a UTF-8 character starting at `i` (may be multi-byte).
                let start = i;
                i += 1;
                while i < bytes.len() && (bytes[i] & 0xC0) == 0x80 {
                    i += 1;
                }
                out.push_str(&input[start..i]);
                continue;
            }

            // We are at a '$'. Look at the next byte.
            let next = bytes.get(i + 1).copied();
            match next {
                Some(b'$') => {
                    out.push('$');
                    i += 2;
                }
                Some(b'{') => {
                    // Find the closing brace.
                    if let Some(close_rel) = input[i + 2..].find('}') {
                        let name = &input[i + 2..i + 2 + close_rel];
                        if !name.is_empty() {
                            if let Some(val) = self.get(name) {
                                out.push_str(val);
                            }
                            i = i + 2 + close_rel + 1;
                        } else {
                            // `${}` is left verbatim.
                            out.push_str("${}");
                            i += 3;
                        }
                    } else {
                        // No closing brace: leave the rest verbatim.
                        out.push_str(&input[i..]);
                        i = bytes.len();
                    }
                }
                Some(c) if is_ident_start(c) => {
                    let name_start = i + 1;
                    let mut j = name_start + 1;
                    while j < bytes.len() && is_ident_continue(bytes[j]) {
                        j += 1;
                    }
                    let name = &input[name_start..j];
                    if let Some(val) = self.get(name) {
                        out.push_str(val);
                    }
                    i = j;
                }
                _ => {
                    // Lone '$' (end of string, or followed by a non-name char).
                    out.push('$');
                    i += 1;
                }
            }
        }

        out
    }
}

/// Returns `true` if `b` may start a bare identifier (`$NAME`).
fn is_ident_start(b: u8) -> bool {
    b == b'_' || b.is_ascii_alphabetic()
}

/// Returns `true` if `b` may continue a bare identifier (`$NAME`).
fn is_ident_continue(b: u8) -> bool {
    b == b'_' || b.is_ascii_alphanumeric()
}

/// Splits a `PATH`-style value on [`PATH_SEPARATOR`], dropping empty segments.
///
/// Empty segments (from leading, trailing, or doubled separators) are removed,
/// matching the conventional "empty means nothing" interpretation rather than
/// "empty means current directory".
///
/// # Example
///
/// ```
/// assert_eq!(
///     nyx_env::path_split(":/bin::/usr/bin:"),
///     vec!["/bin".to_string(), "/usr/bin".to_string()]
/// );
/// ```
pub fn path_split(value: &str) -> Vec<String> {
    value
        .split(PATH_SEPARATOR)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .collect()
}

/// Joins path segments with [`PATH_SEPARATOR`], skipping empty segments.
///
/// `path_join(&path_split(v))` is idempotent and normalises away empty
/// segments.
///
/// # Example
///
/// ```
/// let parts = vec!["/bin".to_string(), String::new(), "/usr/bin".to_string()];
/// assert_eq!(nyx_env::path_join(&parts), "/bin:/usr/bin");
/// ```
pub fn path_join(parts: &[String]) -> String {
    let mut out = String::new();
    for part in parts.iter().filter(|p| !p.is_empty()) {
        if !out.is_empty() {
            out.push(PATH_SEPARATOR);
        }
        out.push_str(part);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_get_contains_and_len() {
        let mut env = Env::new();
        assert!(env.is_empty());
        assert_eq!(env.get("A"), None);
        assert!(!env.contains("A"));

        assert_eq!(env.set("A", "1"), None);
        assert_eq!(env.set("B", "2"), None);
        assert_eq!(env.get("A"), Some("1"));
        assert!(env.contains("B"));
        assert_eq!(env.len(), 2);
        assert!(!env.is_empty());
    }

    #[test]
    fn set_existing_updates_in_place_and_returns_old() {
        let mut env = Env::new();
        env.set("A", "1");
        env.set("B", "2");
        assert_eq!(env.set("A", "9"), Some("1".to_string()));
        assert_eq!(env.get("A"), Some("9"));
        assert_eq!(env.len(), 2);
        // Order is preserved: A still before B.
        let order: Vec<&str> = env.iter().map(|(k, _)| k).collect();
        assert_eq!(order, vec!["A", "B"]);
    }

    #[test]
    fn unset_removes_and_preserves_order() {
        let mut env = Env::new();
        env.set("A", "1");
        env.set("B", "2");
        env.set("C", "3");
        assert_eq!(env.unset("B"), Some("2".to_string()));
        assert_eq!(env.unset("B"), None);
        assert!(!env.contains("B"));
        let order: Vec<&str> = env.iter().map(|(k, _)| k).collect();
        assert_eq!(order, vec!["A", "C"]);
    }

    #[test]
    fn iter_is_insertion_ordered() {
        let mut env = Env::new();
        env.set("Z", "1");
        env.set("A", "2");
        env.set("M", "3");
        let pairs: Vec<(&str, &str)> = env.iter().collect();
        assert_eq!(pairs, vec![("Z", "1"), ("A", "2"), ("M", "3")]);
    }

    #[test]
    fn expand_bare_and_braced() {
        let mut env = Env::new();
        env.set("USER", "ada");
        env.set("HOME", "/home/ada");
        assert_eq!(env.expand("$USER"), "ada");
        assert_eq!(env.expand("${HOME}/bin"), "/home/ada/bin");
        assert_eq!(env.expand("u=$USER h=${HOME}"), "u=ada h=/home/ada");
    }

    #[test]
    fn expand_unknown_is_empty() {
        let env = Env::new();
        assert_eq!(env.expand("[$MISSING]"), "[]");
        assert_eq!(env.expand("[${MISSING}]"), "[]");
    }

    #[test]
    fn expand_dollar_dollar_is_literal() {
        let mut env = Env::new();
        env.set("X", "5");
        assert_eq!(env.expand("$$"), "$");
        assert_eq!(env.expand("cost=$$$X"), "cost=$5");
        assert_eq!(env.expand("$$$$"), "$$");
    }

    #[test]
    fn expand_edge_cases_are_verbatim() {
        let mut env = Env::new();
        env.set("A", "x");
        // Lone trailing '$'.
        assert_eq!(env.expand("end$"), "end$");
        // '$' before a non-identifier char.
        assert_eq!(env.expand("$ a"), "$ a");
        assert_eq!(env.expand("$1"), "$1");
        // Unterminated brace.
        assert_eq!(env.expand("${A"), "${A");
        // Empty brace.
        assert_eq!(env.expand("${}"), "${}");
        // Name boundary stops at non-identifier.
        assert_eq!(env.expand("$A-tail"), "x-tail");
    }

    #[test]
    fn expand_preserves_non_ascii() {
        let mut env = Env::new();
        env.set("NAME", "ünïcöde");
        assert_eq!(env.expand("héllo $NAME 日本"), "héllo ünïcöde 日本");
    }

    #[test]
    fn path_split_drops_empties() {
        assert_eq!(path_split(""), Vec::<String>::new());
        assert_eq!(path_split(":"), Vec::<String>::new());
        assert_eq!(
            path_split(":/bin::/usr/bin:"),
            vec!["/bin".to_string(), "/usr/bin".to_string()]
        );
        assert_eq!(path_split("/only"), vec!["/only".to_string()]);
    }

    #[test]
    fn path_join_skips_empty_and_roundtrips() {
        let parts = vec![
            "/bin".to_string(),
            String::new(),
            "/usr/bin".to_string(),
        ];
        assert_eq!(path_join(&parts), "/bin:/usr/bin");
        assert_eq!(path_join(&[]), "");

        let original = ":/a::/b:";
        let normalized = path_join(&path_split(original));
        assert_eq!(normalized, "/a:/b");
        // Idempotent.
        assert_eq!(path_join(&path_split(&normalized)), "/a:/b");
    }

    #[test]
    fn env_derives_and_default() {
        let mut a = Env::new();
        a.set("K", "V");
        let b = a.clone();
        assert_eq!(a, b);
        assert_eq!(Env::default(), Env::new());
    }
}

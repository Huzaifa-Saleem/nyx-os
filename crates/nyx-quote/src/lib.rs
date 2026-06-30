//! Deterministic POSIX shell quoting and escaping, pure `std`, zero dependencies.
//!
//! This crate is the inverse of a shell tokenizer: it takes raw strings and
//! produces text that a POSIX-compatible shell (`sh`, `bash`, `dash`, ...) will
//! pass through to a program as a single, literal argument.
//!
//! Two quoting styles are provided:
//!
//! * [`quote`] uses single-quote form. Inside single quotes the shell treats
//!   every character literally, so the only character that needs special
//!   handling is the single quote itself, which is emitted as the classic
//!   `'\''` sequence (close quote, escaped quote, reopen quote). If the input
//!   is already a "safe" word made only of `[A-Za-z0-9_./:=@%+-]`, it is
//!   returned unchanged. The empty string becomes `''`.
//! * [`quote_double`] uses double-quote form, escaping only the four
//!   characters that remain special inside double quotes: `"`, `\`, `$` and
//!   `` ` ``.
//!
//! [`join`] quotes a list of arguments with [`quote`] and joins them with
//! single spaces, producing a runnable command fragment. [`needs_quoting`]
//! reports whether a string would have to be quoted at all.
//!
//! All functions are pure and deterministic: identical input always yields
//! identical output, with no reliance on wall-clock time, randomness, or any
//! ambient state.
//!
//! # Example
//!
//! ```
//! use nyx_quote::{quote, quote_double, join, needs_quoting};
//!
//! // Safe words pass through untouched.
//! assert_eq!(quote("file.txt"), "file.txt");
//!
//! // Anything else gets single-quoted; the empty string is `''`.
//! assert_eq!(quote("a b"), "'a b'");
//! assert_eq!(quote(""), "''");
//!
//! // Embedded single quotes use the `'\''` trick.
//! assert_eq!(quote("it's"), "'it'\\''s'");
//!
//! // Double-quote form escapes only " \ $ and backtick.
//! assert_eq!(quote_double("a\"b$c"), "\"a\\\"b\\$c\"");
//!
//! // Join builds a full command line.
//! assert_eq!(join(&["echo", "hello world"]), "echo 'hello world'");
//!
//! assert!(needs_quoting("a b"));
//! assert!(!needs_quoting("plain"));
//! ```
#![forbid(unsafe_code)]

/// Returns `true` if `c` may appear in an unquoted "safe" shell word.
///
/// The safe set is `[A-Za-z0-9_./:=@%+-]`. These characters carry no special
/// meaning to a POSIX shell when used to form a bare word, so a string made
/// entirely of them needs no quoting.
fn is_safe_char(c: char) -> bool {
    matches!(c,
        'A'..='Z'
        | 'a'..='z'
        | '0'..='9'
        | '_' | '.' | '/' | ':' | '=' | '@' | '%' | '+' | '-')
}

/// Reports whether `s` would require quoting to survive POSIX shell word
/// splitting and expansion as a single literal argument.
///
/// A string needs quoting if it is empty, or if it contains any character
/// outside the safe set `[A-Za-z0-9_./:=@%+-]`.
///
/// # Examples
///
/// ```
/// use nyx_quote::needs_quoting;
///
/// assert!(needs_quoting(""));        // empty must become ''
/// assert!(needs_quoting("a b"));     // space
/// assert!(needs_quoting("$HOME"));   // expansion char
/// assert!(!needs_quoting("a-b_c.d"));
/// ```
pub fn needs_quoting(s: &str) -> bool {
    if s.is_empty() {
        return true;
    }
    !s.chars().all(is_safe_char)
}

/// Quotes `s` for safe use as a single POSIX shell argument using single-quote
/// form.
///
/// If `s` is a non-empty "safe" word (only `[A-Za-z0-9_./:=@%+-]`), it is
/// returned unchanged. Otherwise the result is wrapped in single quotes; any
/// embedded single quote is rendered as the four-character sequence `'\''`.
/// The empty string becomes `''`.
///
/// # Examples
///
/// ```
/// use nyx_quote::quote;
///
/// assert_eq!(quote("plain"), "plain");
/// assert_eq!(quote(""), "''");
/// assert_eq!(quote("a b"), "'a b'");
/// assert_eq!(quote("it's"), "'it'\\''s'");
/// ```
pub fn quote(s: &str) -> String {
    if !needs_quoting(s) {
        return s.to_string();
    }

    // Worst case: every char is a single quote expanding to 4 chars, plus the
    // surrounding pair.
    let mut out = String::with_capacity(s.len() + 2);
    out.push('\'');
    for c in s.chars() {
        if c == '\'' {
            // Close quote, escaped literal quote, reopen quote.
            out.push_str("'\\''");
        } else {
            out.push(c);
        }
    }
    out.push('\'');
    out
}

/// Quotes `s` for safe use as a single POSIX shell argument using double-quote
/// form.
///
/// The result is always wrapped in double quotes. Inside double quotes the
/// shell still interprets four characters specially, so each is backslash
/// escaped: `"` (quote), `\` (backslash), `$` (expansion) and `` ` ``
/// (command substitution). All other characters, including spaces, are emitted
/// literally. The empty string becomes `""`.
///
/// Note that single-quote form ([`quote`]) is generally preferable because it
/// is fully literal; double-quote form is useful when the surrounding context
/// requires it.
///
/// # Examples
///
/// ```
/// use nyx_quote::quote_double;
///
/// assert_eq!(quote_double("plain"), "\"plain\"");
/// assert_eq!(quote_double(""), "\"\"");
/// assert_eq!(quote_double("a b"), "\"a b\"");
/// assert_eq!(quote_double("$x `y` \"z\" \\w"), "\"\\$x \\`y\\` \\\"z\\\" \\\\w\"");
/// ```
pub fn quote_double(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' | '\\' | '$' | '`' => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Quotes each argument with [`quote`] and joins the results with single
/// spaces, producing a command-line fragment that splits back into exactly
/// `args`.
///
/// An empty slice yields an empty string.
///
/// # Examples
///
/// ```
/// use nyx_quote::join;
///
/// assert_eq!(join(&["echo", "hello world"]), "echo 'hello world'");
/// assert_eq!(join(&["rm", "-rf", "a b/c"]), "rm -rf 'a b/c'");
/// assert_eq!(join(&[]), "");
/// ```
pub fn join(args: &[&str]) -> String {
    let mut out = String::new();
    for (i, a) in args.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        out.push_str(&quote(a));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_words_pass_through() {
        for w in [
            "plain",
            "file.txt",
            "a-b_c.d",
            "/usr/local/bin",
            "KEY=value",
            "user@host",
            "100%",
            "+1-2:3",
            "ABCdef012",
        ] {
            assert!(!needs_quoting(w), "{w:?} should be safe");
            assert_eq!(quote(w), w, "{w:?} should pass through");
        }
    }

    #[test]
    fn empty_becomes_quoted() {
        assert!(needs_quoting(""));
        assert_eq!(quote(""), "''");
        assert_eq!(quote_double(""), "\"\"");
    }

    #[test]
    fn spaces_are_single_quoted() {
        assert_eq!(quote("a b"), "'a b'");
        assert_eq!(quote("hello world"), "'hello world'");
        assert_eq!(quote(" leading"), "' leading'");
    }

    #[test]
    fn embedded_single_quote_escaping() {
        assert_eq!(quote("it's"), "'it'\\''s'");
        assert_eq!(quote("'"), "''\\'''");
        assert_eq!(quote("a'b'c"), "'a'\\''b'\\''c'");
    }

    #[test]
    fn special_chars_force_quoting() {
        for s in ["$HOME", "a&b", "a|b", "a;b", "a>b", "a<b", "a*b", "a?b", "#c", "(x)", "a\nb", "a\tb"] {
            assert!(needs_quoting(s), "{s:?} should need quoting");
            // Single-quote form keeps everything literal: round-trips by
            // construction (no inner single quote here).
            assert_eq!(quote(s), format!("'{s}'"));
        }
    }

    #[test]
    fn double_quote_escapes_only_four() {
        assert_eq!(quote_double("plain"), "\"plain\"");
        assert_eq!(quote_double("a b"), "\"a b\"");
        assert_eq!(quote_double("a\"b"), "\"a\\\"b\"");
        assert_eq!(quote_double("a\\b"), "\"a\\\\b\"");
        assert_eq!(quote_double("a$b"), "\"a\\$b\"");
        assert_eq!(quote_double("a`b"), "\"a\\`b\"");
        // Single quotes and spaces are NOT escaped in double-quote form.
        assert_eq!(quote_double("it's a test"), "\"it's a test\"");
    }

    #[test]
    fn join_quotes_and_spaces() {
        assert_eq!(join(&["echo", "hello world"]), "echo 'hello world'");
        assert_eq!(join(&["rm", "-rf", "a b/c"]), "rm -rf 'a b/c'");
        assert_eq!(join(&["git", "commit", "-m", "it's done"]), "git commit -m 'it'\\''s done'");
        assert_eq!(join(&[]), "");
        assert_eq!(join(&["solo"]), "solo");
        // Empty argument is preserved as ''.
        assert_eq!(join(&["a", "", "b"]), "a '' b");
    }

    #[test]
    fn unicode_is_handled() {
        // Non-ASCII is outside the safe set, so it is quoted but preserved.
        assert!(needs_quoting("café"));
        assert_eq!(quote("café"), "'café'");
        assert_eq!(quote_double("café"), "\"café\"");
        assert_eq!(quote("héllo wörld"), "'héllo wörld'");
    }

    #[test]
    fn needs_quoting_boundaries() {
        assert!(!needs_quoting("a"));
        assert!(!needs_quoting("Z9_"));
        assert!(needs_quoting(""));
        assert!(needs_quoting(" "));
        assert!(needs_quoting("a b"));
        assert!(needs_quoting("~user")); // tilde is not in the safe set
        assert!(needs_quoting("a,b")); // comma is not safe
    }

    #[test]
    fn quote_is_idempotent_on_safe_words() {
        let w = "already.safe-word";
        assert_eq!(quote(w), w);
        assert_eq!(quote(&quote(w)), w);
    }
}

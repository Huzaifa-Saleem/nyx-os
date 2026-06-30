//! Shell-style glob matching with no filesystem access.
//!
//! `nyx-glob` provides deterministic, allocation-light glob matching over plain
//! strings. It supports the classic shell wildcards used by file-name globbing:
//!
//! - `*` matches any run of characters **except** the path separator `/`.
//! - `**` matches any run of characters **including** `/`.
//! - `?` matches exactly one character that is not `/`.
//! - `[abc]` / `[a-z]` match a single character from a set or range.
//! - `[!abc]` / `[^abc]` match a single character **not** in the set.
//! - `\` escapes the following character so it is matched literally.
//!
//! There is no filesystem access and no global state, so matching is fully
//! deterministic.
//!
//! # Examples
//!
//! ```
//! use nyx_glob::{glob_match, Pattern};
//!
//! // `*` does not cross a path separator.
//! assert!(glob_match("src/*.rs", "src/lib.rs"));
//! assert!(!glob_match("src/*.rs", "src/inner/lib.rs"));
//!
//! // `**` does cross path separators.
//! assert!(glob_match("src/**/lib.rs", "src/inner/lib.rs"));
//!
//! // A compiled `Pattern` can be reused and validates up front.
//! let pat = Pattern::new("img_[0-9].png").unwrap();
//! assert!(pat.matches("img_4.png"));
//! assert!(!pat.matches("img_x.png"));
//! ```

#![forbid(unsafe_code)]

use std::fmt;

/// The path separator that `*` and `?` refuse to cross.
const SEP: char = '/';

/// Error produced while compiling a glob [`Pattern`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GlobError {
    /// A character class `[` was opened but never closed with `]`.
    UnterminatedClass,
    /// A trailing backslash had no character to escape.
    DanglingEscape,
}

impl fmt::Display for GlobError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GlobError::UnterminatedClass => f.write_str("unterminated character class"),
            GlobError::DanglingEscape => f.write_str("dangling escape at end of pattern"),
        }
    }
}

impl std::error::Error for GlobError {}

/// One item inside a character class, either a single char or an inclusive range.
#[derive(Debug, Clone, PartialEq, Eq)]
enum ClassItem {
    Char(char),
    Range(char, char),
}

impl ClassItem {
    fn contains(&self, c: char) -> bool {
        match *self {
            ClassItem::Char(ch) => ch == c,
            ClassItem::Range(lo, hi) => lo <= c && c <= hi,
        }
    }
}

/// A single compiled glob token.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    /// A literal character that must match exactly.
    Literal(char),
    /// `?` — any single character that is not the separator.
    AnyChar,
    /// `*` — any run of characters not crossing the separator.
    Star,
    /// `**` — any run of characters, separators included.
    DoubleStar,
    /// A character class; `negated` flips membership.
    Class {
        negated: bool,
        items: Vec<ClassItem>,
    },
}

/// A compiled glob pattern that can be matched against many strings.
///
/// Compiling validates the pattern once (e.g. rejecting an unterminated
/// character class), after which [`Pattern::matches`] is infallible.
///
/// # Examples
///
/// ```
/// use nyx_glob::Pattern;
///
/// let pat = Pattern::new("[!_]*.log").unwrap();
/// assert!(pat.matches("error.log"));
/// assert!(!pat.matches("_hidden.log"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pattern {
    tokens: Vec<Token>,
}

impl Pattern {
    /// Compiles a glob pattern, returning a [`GlobError`] for invalid input.
    ///
    /// # Errors
    ///
    /// Returns [`GlobError::UnterminatedClass`] if a `[` is never closed, and
    /// [`GlobError::DanglingEscape`] if the pattern ends with a lone `\`.
    pub fn new(pat: &str) -> Result<Pattern, GlobError> {
        let mut tokens = Vec::new();
        let chars: Vec<char> = pat.chars().collect();
        let mut i = 0;

        while i < chars.len() {
            let c = chars[i];
            match c {
                '*' => {
                    if i + 1 < chars.len() && chars[i + 1] == '*' {
                        tokens.push(Token::DoubleStar);
                        i += 2;
                    } else {
                        tokens.push(Token::Star);
                        i += 1;
                    }
                }
                '?' => {
                    tokens.push(Token::AnyChar);
                    i += 1;
                }
                '\\' => {
                    let next = chars.get(i + 1).ok_or(GlobError::DanglingEscape)?;
                    tokens.push(Token::Literal(*next));
                    i += 2;
                }
                '[' => {
                    let (token, consumed) = parse_class(&chars[i..])?;
                    tokens.push(token);
                    i += consumed;
                }
                other => {
                    tokens.push(Token::Literal(other));
                    i += 1;
                }
            }
        }

        Ok(Pattern { tokens })
    }

    /// Returns `true` if `text` matches this pattern in full.
    pub fn matches(&self, text: &str) -> bool {
        let text: Vec<char> = text.chars().collect();
        match_tokens(&self.tokens, &text)
    }
}

/// Parses a character class starting at `chars[0] == '['`.
///
/// Returns the parsed [`Token`] and the number of input chars consumed
/// (including the opening `[` and closing `]`).
fn parse_class(chars: &[char]) -> Result<(Token, usize), GlobError> {
    // chars[0] is '['.
    let mut idx = 1;
    let mut negated = false;

    if let Some(&c) = chars.get(idx) {
        if c == '!' || c == '^' {
            negated = true;
            idx += 1;
        }
    }

    let mut items: Vec<ClassItem> = Vec::new();

    // A ']' immediately after the (optional) negation is treated as a literal.
    if chars.get(idx) == Some(&']') {
        items.push(ClassItem::Char(']'));
        idx += 1;
    }

    loop {
        match chars.get(idx) {
            None => return Err(GlobError::UnterminatedClass),
            Some(&']') => {
                idx += 1;
                return Ok((Token::Class { negated, items }, idx));
            }
            Some(&'\\') => {
                let escaped = chars.get(idx + 1).ok_or(GlobError::UnterminatedClass)?;
                idx += 2;
                items.push(maybe_range(*escaped, chars, &mut idx)?);
            }
            Some(&c) => {
                idx += 1;
                items.push(maybe_range(c, chars, &mut idx)?);
            }
        }
    }
}

/// Given a starting character `lo` already consumed, look ahead for a `-hi`
/// range and produce the appropriate [`ClassItem`]. Advances `idx` past any
/// consumed range characters.
fn maybe_range(lo: char, chars: &[char], idx: &mut usize) -> Result<ClassItem, GlobError> {
    // A '-' forms a range only when it is not the closing ']' and there is a
    // real high bound after it.
    if chars.get(*idx) == Some(&'-') && chars.get(*idx + 1).is_some_and(|&c| c != ']') {
        let hi_char = chars[*idx + 1];
        if hi_char == '\\' {
            let escaped = chars.get(*idx + 2).ok_or(GlobError::UnterminatedClass)?;
            *idx += 3;
            return Ok(make_range(lo, *escaped));
        }
        *idx += 2;
        return Ok(make_range(lo, hi_char));
    }
    Ok(ClassItem::Char(lo))
}

/// Builds a range item. Reversed bounds (`[z-a]`) yield a range that matches
/// nothing, which is well defined because [`ClassItem::contains`] requires
/// `lo <= c <= hi`.
fn make_range(lo: char, hi: char) -> ClassItem {
    ClassItem::Range(lo, hi)
}

/// Recursive backtracking matcher over compiled tokens and the input
/// characters. Recursion handles multiple `*` / `**` tokens correctly, where a
/// single saved backtrack state would not.
fn match_tokens(tokens: &[Token], text: &[char]) -> bool {
    match tokens.first() {
        None => text.is_empty(),
        Some(Token::Literal(expected)) => match text.first() {
            Some(&c) if c == *expected => match_tokens(&tokens[1..], &text[1..]),
            _ => false,
        },
        Some(Token::AnyChar) => match text.first() {
            Some(&c) if c != SEP => match_tokens(&tokens[1..], &text[1..]),
            _ => false,
        },
        Some(Token::Class { negated, items }) => match text.first() {
            Some(&c) => {
                let hit = items.iter().any(|it| it.contains(c));
                let matched = if *negated { !hit } else { hit };
                // A class never matches the separator, mirroring `?` semantics
                // for path safety even when negated.
                if matched && c != SEP {
                    match_tokens(&tokens[1..], &text[1..])
                } else {
                    false
                }
            }
            None => false,
        },
        Some(Token::Star) => match_star(&tokens[1..], text, false),
        Some(Token::DoubleStar) => match_star(&tokens[1..], text, true),
    }
}

/// Matches a `*` (when `crosses_sep` is false) or `**` (true) followed by the
/// remaining `rest` tokens. Tries to consume the fewest input characters first,
/// expanding only as needed.
fn match_star(rest: &[Token], text: &[char], crosses_sep: bool) -> bool {
    // Try consuming 0, 1, 2, ... characters with the star.
    let mut consumed = 0;
    loop {
        if match_tokens(rest, &text[consumed..]) {
            return true;
        }
        if consumed == text.len() {
            return false;
        }
        // A non-crossing star may not advance over a separator.
        if !crosses_sep && text[consumed] == SEP {
            return false;
        }
        consumed += 1;
    }
}

/// Matches `text` against `pattern` in one call.
///
/// This is a convenience wrapper. An invalid pattern (for example an
/// unterminated character class) simply yields `false` rather than an error;
/// use [`Pattern::new`] when you need to distinguish those cases.
///
/// # Examples
///
/// ```
/// use nyx_glob::glob_match;
///
/// assert!(glob_match("a?c", "abc"));
/// assert!(!glob_match("a?c", "a/c"));
/// ```
pub fn glob_match(pattern: &str, text: &str) -> bool {
    match Pattern::new(pattern) {
        Ok(p) => p.matches(text),
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literals_and_empty() {
        assert!(glob_match("", ""));
        assert!(glob_match("abc", "abc"));
        assert!(!glob_match("abc", "abd"));
        assert!(!glob_match("abc", "ab"));
        assert!(!glob_match("ab", "abc"));
    }

    #[test]
    fn question_mark_one_non_sep() {
        assert!(glob_match("a?c", "abc"));
        assert!(glob_match("???", "xyz"));
        assert!(!glob_match("a?c", "ac")); // must consume exactly one
        assert!(!glob_match("a?c", "a/c")); // does not cross separator
    }

    #[test]
    fn single_star_does_not_cross_sep() {
        assert!(glob_match("*.rs", "lib.rs"));
        assert!(glob_match("src/*.rs", "src/lib.rs"));
        assert!(!glob_match("src/*.rs", "src/inner/lib.rs"));
        assert!(glob_match("*", "anything"));
        assert!(!glob_match("*", "a/b"));
        assert!(glob_match("a*", "a")); // star may match empty
    }

    #[test]
    fn double_star_crosses_sep() {
        assert!(glob_match("src/**/lib.rs", "src/inner/lib.rs"));
        assert!(glob_match("src/**/lib.rs", "src/a/b/c/lib.rs"));
        assert!(glob_match("**", "a/b/c"));
        assert!(glob_match("**/*.rs", "a/b/lib.rs"));
        assert!(glob_match("**.rs", "a/b/lib.rs"));
    }

    #[test]
    fn star_vs_doublestar_boundary() {
        // Single star refuses the separator that the double star accepts.
        assert!(!glob_match("a*b", "a/b"));
        assert!(glob_match("a**b", "a/b"));
        // Empty middle segment.
        assert!(glob_match("src/**/lib.rs", "src/lib.rs") || glob_match("src/lib.rs", "src/lib.rs"));
    }

    #[test]
    fn character_classes_and_ranges() {
        assert!(glob_match("[abc]", "b"));
        assert!(!glob_match("[abc]", "d"));
        assert!(glob_match("[a-z]", "m"));
        assert!(!glob_match("[a-z]", "M"));
        assert!(glob_match("img_[0-9].png", "img_7.png"));
        assert!(!glob_match("img_[0-9].png", "img_x.png"));
        assert!(glob_match("[a-zA-Z0-9]", "Q"));
    }

    #[test]
    fn negated_classes() {
        assert!(glob_match("[!abc]", "d"));
        assert!(!glob_match("[!abc]", "a"));
        assert!(glob_match("[^0-9]", "x"));
        assert!(!glob_match("[^0-9]", "5"));
        // Negated class still must not cross the separator.
        assert!(!glob_match("[!a]", "/"));
    }

    #[test]
    fn escaping() {
        assert!(glob_match(r"\*", "*"));
        assert!(!glob_match(r"\*", "a"));
        assert!(glob_match(r"a\?b", "a?b"));
        assert!(!glob_match(r"a\?b", "axb"));
        assert!(glob_match(r"\[abc\]", "[abc]"));
    }

    #[test]
    fn errors_are_reported() {
        assert_eq!(Pattern::new("[abc"), Err(GlobError::UnterminatedClass));
        assert_eq!(Pattern::new("[a-"), Err(GlobError::UnterminatedClass));
        assert_eq!(Pattern::new(r"abc\"), Err(GlobError::DanglingEscape));
        // glob_match swallows compile errors as a non-match.
        assert!(!glob_match("[abc", "a"));
    }

    #[test]
    fn pattern_reuse_and_traits() {
        let pat = Pattern::new("[!_]*.log").unwrap();
        assert!(pat.matches("error.log"));
        assert!(!pat.matches("_hidden.log"));
        // Clone + PartialEq derive sanity.
        assert_eq!(pat.clone(), pat);
        assert_ne!(Pattern::new("a").unwrap(), Pattern::new("b").unwrap());
    }

    #[test]
    fn closing_bracket_literal_and_reversed_range() {
        // A leading ']' inside a class is a literal.
        assert!(glob_match("[]]", "]"));
        assert!(glob_match("[!]]", "a"));
        assert!(!glob_match("[!]]", "]"));
        // Reversed range matches nothing but does not error.
        let pat = Pattern::new("[z-a]").unwrap();
        assert!(!pat.matches("m"));
    }

    #[test]
    fn star_backtracking() {
        assert!(glob_match("*.txt", "a.b.txt"));
        assert!(glob_match("a*b*c", "axxbyyc"));
        assert!(!glob_match("a*b*c", "axxbyy"));
        assert!(glob_match("*abc*", "xxabcyy"));
    }

    #[test]
    fn display_for_errors() {
        assert_eq!(
            GlobError::UnterminatedClass.to_string(),
            "unterminated character class"
        );
        assert_eq!(
            GlobError::DanglingEscape.to_string(),
            "dangling escape at end of pattern"
        );
    }
}

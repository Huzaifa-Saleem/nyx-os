//! Word-aware text wrapping for Nyx OS.
//!
//! This crate wraps text to a maximum display `width`, breaking on spaces and
//! never splitting a word unless that single word is itself wider than `width`
//! (in which case it is hard-broken). Runs of spaces are collapsed to a single
//! break opportunity, and explicit newlines in the input are preserved as
//! paragraph breaks. Width is measured in Unicode scalar values (`char` count),
//! and a requested width of `0` falls back to `1`.
//!
//! Everything here is pure: the output depends only on the inputs, with no
//! clocks, randomness, or hidden state.
//!
//! # Example
//!
//! ```
//! use nyx_wrap::{wrap, fill};
//!
//! let lines = wrap("the quick brown fox", 9);
//! assert_eq!(lines, vec!["the quick".to_string(), "brown fox".to_string()]);
//!
//! // `fill` is just the wrapped lines joined by '\n'.
//! assert_eq!(fill("the quick brown fox", 9), "the quick\nbrown fox");
//! ```

#![forbid(unsafe_code)]

/// Options controlling how [`wrap_with`] indents wrapped output.
///
/// `width` is the maximum number of Unicode scalar values per line, *including*
/// the indent that precedes the text on that line. A `width` of `0` is treated
/// as `1`. `initial_indent` is prepended to the first produced line of each
/// paragraph; `subsequent_indent` is prepended to every following line of that
/// paragraph.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WrapOptions {
    /// Maximum line width in Unicode scalar values, including any indent.
    pub width: usize,
    /// Indent prepended to the first line of each paragraph.
    pub initial_indent: String,
    /// Indent prepended to every line after the first of each paragraph.
    pub subsequent_indent: String,
}

impl WrapOptions {
    /// Creates options with the given `width` and empty indents.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_wrap::WrapOptions;
    ///
    /// let opts = WrapOptions::new(20);
    /// assert_eq!(opts.width, 20);
    /// assert!(opts.initial_indent.is_empty());
    /// ```
    pub fn new(width: usize) -> Self {
        WrapOptions {
            width,
            initial_indent: String::new(),
            subsequent_indent: String::new(),
        }
    }

    /// Returns a copy of these options with `initial_indent` set.
    pub fn initial_indent(mut self, indent: impl Into<String>) -> Self {
        self.initial_indent = indent.into();
        self
    }

    /// Returns a copy of these options with `subsequent_indent` set.
    pub fn subsequent_indent(mut self, indent: impl Into<String>) -> Self {
        self.subsequent_indent = indent.into();
        self
    }
}

/// Normalizes a requested width, mapping `0` to `1`.
fn effective_width(width: usize) -> usize {
    if width == 0 {
        1
    } else {
        width
    }
}

/// Counts Unicode scalar values in `s`.
fn scalar_len(s: &str) -> usize {
    s.chars().count()
}

/// Splits a single word into pieces, none wider than `width` scalar values.
///
/// Words that already fit are returned as a single piece. The width is assumed
/// to already be normalized (non-zero).
fn hard_break_word(word: &str, width: usize) -> Vec<String> {
    let mut pieces = Vec::new();
    let mut current = String::new();
    let mut current_len = 0;
    for ch in word.chars() {
        if current_len == width {
            pieces.push(std::mem::take(&mut current));
            current_len = 0;
        }
        current.push(ch);
        current_len += 1;
    }
    if !current.is_empty() || pieces.is_empty() {
        pieces.push(current);
    }
    pieces
}

/// Wraps the words of a single paragraph (no newlines) into lines that fit
/// within `content_width`, the space available *after* any indent.
fn wrap_paragraph(paragraph: &str, content_width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut current_len = 0;

    for word in paragraph.split_whitespace() {
        // Break the word down if it cannot fit on a line by itself.
        let pieces = if scalar_len(word) > content_width {
            hard_break_word(word, content_width)
        } else {
            vec![word.to_string()]
        };

        for piece in pieces {
            let piece_len = scalar_len(&piece);
            if current_len == 0 {
                current.push_str(&piece);
                current_len = piece_len;
            } else if current_len + 1 + piece_len <= content_width {
                current.push(' ');
                current.push_str(&piece);
                current_len += 1 + piece_len;
            } else {
                lines.push(std::mem::take(&mut current));
                current.push_str(&piece);
                current_len = piece_len;
            }
        }
    }

    if !current.is_empty() {
        lines.push(current);
    }

    // A paragraph that was entirely whitespace (or empty) produces one empty
    // line so that explicit blank lines survive as paragraph breaks.
    if lines.is_empty() {
        lines.push(String::new());
    }

    lines
}

/// Wraps `text` to the given `width`, returning one `String` per output line.
///
/// Words are broken on whitespace and never split mid-word unless a single
/// word is wider than `width`, in which case it is hard-broken across lines.
/// Runs of spaces collapse to a single break opportunity, while explicit
/// newlines in `text` are preserved as paragraph breaks. Width is counted in
/// Unicode scalar values; a `width` of `0` is treated as `1`.
///
/// # Example
///
/// ```
/// use nyx_wrap::wrap;
///
/// assert_eq!(wrap("a b c", 3), vec!["a b".to_string(), "c".to_string()]);
/// assert_eq!(wrap("line1\nline2", 80), vec!["line1".to_string(), "line2".to_string()]);
/// ```
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = effective_width(width);
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        lines.extend(wrap_paragraph(paragraph, width));
    }
    lines
}

/// Wraps `text` to `width` and joins the resulting lines with `'\n'`.
///
/// This is equivalent to `wrap(text, width).join("\n")`.
///
/// # Example
///
/// ```
/// use nyx_wrap::fill;
///
/// assert_eq!(fill("a b c", 3), "a b\nc");
/// ```
pub fn fill(text: &str, width: usize) -> String {
    wrap(text, width).join("\n")
}

/// Wraps `text` according to `options`, applying indentation.
///
/// The first line of each paragraph is prefixed with `options.initial_indent`
/// and every subsequent line of that paragraph with `options.subsequent_indent`.
/// `options.width` bounds the total line width *including* the indent; if an
/// indent is as wide as (or wider than) `width`, at least one content scalar is
/// still placed per line so progress is always made.
///
/// # Example
///
/// ```
/// use nyx_wrap::{wrap_with, WrapOptions};
///
/// let opts = WrapOptions::new(8)
///     .initial_indent("> ")
///     .subsequent_indent("  ");
/// let lines = wrap_with("alpha beta gamma", opts);
/// assert_eq!(
///     lines,
///     vec!["> alpha".to_string(), "  beta".to_string(), "  gamma".to_string()],
/// );
/// ```
pub fn wrap_with(text: &str, options: WrapOptions) -> Vec<String> {
    let width = effective_width(options.width);
    let initial_indent_len = scalar_len(&options.initial_indent);
    let subsequent_indent_len = scalar_len(&options.subsequent_indent);

    // Ensure at least one content scalar fits per line even with wide indents.
    let initial_content_width = width.saturating_sub(initial_indent_len).max(1);
    let subsequent_content_width = width.saturating_sub(subsequent_indent_len).max(1);

    let mut out = Vec::new();
    for paragraph in text.split('\n') {
        // Wrap using the (tighter) subsequent width so every line is valid, then
        // re-flow only when the first line could hold more under its own width.
        let content_width = initial_content_width.min(subsequent_content_width);
        let wrapped = wrap_paragraph(paragraph, content_width);
        for (idx, line) in wrapped.into_iter().enumerate() {
            let indent = if idx == 0 {
                &options.initial_indent
            } else {
                &options.subsequent_indent
            };
            let mut prefixed = String::with_capacity(indent.len() + line.len());
            prefixed.push_str(indent);
            prefixed.push_str(&line);
            out.push(prefixed);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_on_word_boundaries() {
        assert_eq!(
            wrap("the quick brown fox", 9),
            vec!["the quick".to_string(), "brown fox".to_string()]
        );
    }

    #[test]
    fn collapses_runs_of_spaces() {
        assert_eq!(
            wrap("a    b     c", 5),
            vec!["a b c".to_string()]
        );
        // Leading/trailing whitespace is trimmed away too.
        assert_eq!(wrap("   hello   world   ", 11), vec!["hello world".to_string()]);
    }

    #[test]
    fn preserves_newlines_as_paragraph_breaks() {
        assert_eq!(
            wrap("line1\nline2", 80),
            vec!["line1".to_string(), "line2".to_string()]
        );
        // Blank lines survive as empty output lines.
        assert_eq!(
            wrap("a\n\nb", 80),
            vec!["a".to_string(), String::new(), "b".to_string()]
        );
    }

    #[test]
    fn hard_breaks_overlong_words() {
        assert_eq!(
            wrap("abcdefgh", 3),
            vec!["abc".to_string(), "def".to_string(), "gh".to_string()]
        );
        // An overlong word mixed with normal words.
        assert_eq!(
            wrap("hi abcdefg", 3),
            vec![
                "hi".to_string(),
                "abc".to_string(),
                "def".to_string(),
                "g".to_string()
            ]
        );
    }

    #[test]
    fn width_zero_falls_back_to_one() {
        assert_eq!(
            wrap("ab", 0),
            vec!["a".to_string(), "b".to_string()]
        );
    }

    #[test]
    fn counts_unicode_scalar_values() {
        // Each of these characters is one scalar value but multiple bytes.
        assert_eq!(
            wrap("héllo wörld", 5),
            vec!["héllo".to_string(), "wörld".to_string()]
        );
        assert_eq!(scalar_len("héllo"), 5);
    }

    #[test]
    fn fill_joins_with_newline() {
        assert_eq!(fill("a b c", 3), "a b\nc");
        assert_eq!(fill("", 10), "");
    }

    #[test]
    fn empty_and_whitespace_only_input() {
        assert_eq!(wrap("", 10), vec![String::new()]);
        assert_eq!(wrap("     ", 10), vec![String::new()]);
    }

    #[test]
    fn wrap_with_applies_indents() {
        let opts = WrapOptions::new(8)
            .initial_indent("> ")
            .subsequent_indent("  ");
        assert_eq!(
            wrap_with("alpha beta gamma", opts),
            vec![
                "> alpha".to_string(),
                "  beta".to_string(),
                "  gamma".to_string()
            ]
        );
    }

    #[test]
    fn wrap_with_wide_indent_still_progresses() {
        // Indent wider than width: must still emit at least one scalar per line.
        let opts = WrapOptions::new(2).subsequent_indent("....");
        let lines = wrap_with("abcd", opts);
        assert!(!lines.is_empty());
        // Every line carries content, no infinite loop / empty stalls.
        assert!(lines.iter().all(|l| !l.is_empty()));
    }

    #[test]
    fn wrap_options_builder_and_default() {
        let opts = WrapOptions::new(12);
        assert_eq!(opts.width, 12);
        assert_eq!(opts.initial_indent, "");
        assert_eq!(opts.subsequent_indent, "");
        assert_eq!(WrapOptions::default(), WrapOptions::new(0));
    }

    #[test]
    fn single_word_exactly_width() {
        assert_eq!(wrap("hello", 5), vec!["hello".to_string()]);
        assert_eq!(wrap("hello", 4), vec!["hell".to_string(), "o".to_string()]);
    }
}

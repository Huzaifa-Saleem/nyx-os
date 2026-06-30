//! A deterministic text buffer ("rope"-like) for editors in Nyx OS.
//!
//! [`Rope`] stores editable text as a flat sequence of Unicode scalar values
//! (`char`s). All addressing is by character index, never by byte offset, so a
//! multi-byte character such as `é` or `🦀` counts as exactly one position. This
//! keeps editor cursor arithmetic simple and free of any UTF-8 boundary hazards.
//!
//! The implementation is intentionally simple: a `Vec<char>` plus cached line
//! boundaries. It is fully deterministic — no wall-clock time, no randomness,
//! and no hashing influences any result. Every operation that can be given an
//! out-of-range index returns a [`Result`] or [`Option`] instead of panicking.
//!
//! Lines are delimited by `'\n'`. The text always has at least one line; a
//! trailing newline introduces a final empty line. Returned line strings never
//! include the terminating newline.
//!
//! # Example
//!
//! ```
//! use nyx_rope::Rope;
//!
//! let mut rope = Rope::from_str("hello world");
//! assert_eq!(rope.len_chars(), 11);
//!
//! rope.insert(5, ",").unwrap();
//! assert_eq!(rope.to_string(), "hello, world");
//!
//! rope.delete(0..7).unwrap();
//! assert_eq!(rope.to_string(), "world");
//!
//! assert_eq!(rope.char_at(0), Some('w'));
//! assert_eq!(rope.slice(1..4), Some("orl".to_string()));
//!
//! // Out-of-range access never panics.
//! assert_eq!(rope.char_at(99), None);
//! assert!(rope.insert(99, "x").is_err());
//! ```

#![forbid(unsafe_code)]

use std::fmt;
use std::ops::Range;

/// An error returned by fallible [`Rope`] mutations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RopeError {
    /// A character index lay outside the valid range `0..=len_chars`.
    IndexOutOfBounds {
        /// The index that was requested.
        index: usize,
        /// The buffer length in characters at the time of the request.
        len: usize,
    },
    /// A range was malformed (its start exceeded its end) or extended past the
    /// end of the buffer.
    InvalidRange {
        /// The inclusive start of the offending range.
        start: usize,
        /// The exclusive end of the offending range.
        end: usize,
        /// The buffer length in characters at the time of the request.
        len: usize,
    },
}

impl fmt::Display for RopeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RopeError::IndexOutOfBounds { index, len } => {
                write!(f, "char index {index} out of bounds (len {len})")
            }
            RopeError::InvalidRange { start, end, len } => {
                write!(f, "invalid range {start}..{end} (len {len})")
            }
        }
    }
}

impl std::error::Error for RopeError {}

/// A chunk-free, character-indexed editable text buffer.
///
/// Internally the text is a `Vec<char>`. This makes every index operation
/// O(1) and every insert/delete O(n) in the number of characters, which is more
/// than adequate for editor-sized documents while remaining trivially correct
/// and deterministic.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Rope {
    chars: Vec<char>,
}

impl Rope {
    /// Creates a new, empty rope.
    ///
    /// An empty rope still reports one (empty) line.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_rope::Rope;
    /// let rope = Rope::new();
    /// assert_eq!(rope.len_chars(), 0);
    /// assert_eq!(rope.len_lines(), 1);
    /// ```
    pub fn new() -> Self {
        Rope { chars: Vec::new() }
    }

    /// Builds a rope from a string slice.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_rope::Rope;
    /// let rope = Rope::from_str("café");
    /// // Four scalar values, even though "café" is five UTF-8 bytes.
    /// assert_eq!(rope.len_chars(), 4);
    /// ```
    // This constructor is named `from_str` by design (it is infallible and
    // returns `Self`, not `Result`), so it intentionally does not implement the
    // `std::str::FromStr` trait.
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(text: &str) -> Self {
        Rope {
            chars: text.chars().collect(),
        }
    }

    /// Returns the number of Unicode scalar values in the buffer.
    pub fn len_chars(&self) -> usize {
        self.chars.len()
    }

    /// Returns `true` if the buffer contains no characters.
    pub fn is_empty(&self) -> bool {
        self.chars.is_empty()
    }

    /// Returns the number of lines, counting `'\n'` as a line terminator.
    ///
    /// The result is always at least 1. A trailing newline yields a final empty
    /// line, so `"a\n"` has two lines (`"a"` and `""`).
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_rope::Rope;
    /// assert_eq!(Rope::from_str("a\nb\nc").len_lines(), 3);
    /// assert_eq!(Rope::from_str("a\n").len_lines(), 2);
    /// assert_eq!(Rope::from_str("").len_lines(), 1);
    /// ```
    pub fn len_lines(&self) -> usize {
        1 + self.chars.iter().filter(|&&c| c == '\n').count()
    }

    /// Returns the character at `index`, or `None` if `index` is out of range.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_rope::Rope;
    /// let rope = Rope::from_str("xyz");
    /// assert_eq!(rope.char_at(1), Some('y'));
    /// assert_eq!(rope.char_at(3), None);
    /// ```
    pub fn char_at(&self, index: usize) -> Option<char> {
        self.chars.get(index).copied()
    }

    /// Inserts `text` so that its first character lands at `char_idx`.
    ///
    /// Inserting at `len_chars` appends. Returns
    /// [`RopeError::IndexOutOfBounds`] if `char_idx > len_chars`. Inserting an
    /// empty string is a no-op success.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_rope::Rope;
    /// let mut rope = Rope::from_str("ac");
    /// rope.insert(1, "b").unwrap();
    /// assert_eq!(rope.to_string(), "abc");
    /// ```
    pub fn insert(&mut self, char_idx: usize, text: &str) -> Result<(), RopeError> {
        let len = self.chars.len();
        if char_idx > len {
            return Err(RopeError::IndexOutOfBounds {
                index: char_idx,
                len,
            });
        }
        // splice keeps the operation a single contiguous shift.
        self.chars.splice(char_idx..char_idx, text.chars());
        Ok(())
    }

    /// Deletes the characters in `range` (a half-open `start..end`).
    ///
    /// Returns [`RopeError::InvalidRange`] if `start > end` or `end >
    /// len_chars`. An empty range (`start == end`) within bounds is a no-op
    /// success.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_rope::Rope;
    /// let mut rope = Rope::from_str("hello");
    /// rope.delete(1..4).unwrap();
    /// assert_eq!(rope.to_string(), "ho");
    /// ```
    pub fn delete(&mut self, range: Range<usize>) -> Result<(), RopeError> {
        let len = self.chars.len();
        if range.start > range.end || range.end > len {
            return Err(RopeError::InvalidRange {
                start: range.start,
                end: range.end,
                len,
            });
        }
        self.chars.drain(range);
        Ok(())
    }

    /// Returns line `n` (zero-based) as an owned `String`, without its trailing
    /// newline, or `None` if `n >= len_lines`.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_rope::Rope;
    /// let rope = Rope::from_str("first\nsecond");
    /// assert_eq!(rope.line(0), Some("first".to_string()));
    /// assert_eq!(rope.line(1), Some("second".to_string()));
    /// assert_eq!(rope.line(2), None);
    /// ```
    pub fn line(&self, n: usize) -> Option<String> {
        // Walk to the start of line `n`, then collect until the next newline.
        let mut line_no = 0usize;
        for (i, &c) in self.chars.iter().enumerate() {
            if line_no == n {
                return Some(self.collect_line_from(i));
            }
            if c == '\n' {
                line_no += 1;
            }
        }
        // The loop ends without entering line `n` only when `n` is the final
        // (possibly empty) line that follows the last newline, or `n` is out of
        // range entirely.
        if line_no == n {
            Some(self.collect_line_from(self.chars.len()))
        } else {
            None
        }
    }

    /// Collects characters from `start` up to (but excluding) the next `'\n'`.
    fn collect_line_from(&self, start: usize) -> String {
        let mut out = String::new();
        for &c in &self.chars[start..] {
            if c == '\n' {
                break;
            }
            out.push(c);
        }
        out
    }

    /// Returns the characters in `range` as an owned `String`, or `None` if the
    /// range is malformed or extends past the end of the buffer.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_rope::Rope;
    /// let rope = Rope::from_str("hello");
    /// assert_eq!(rope.slice(1..4), Some("ell".to_string()));
    /// assert_eq!(rope.slice(0..0), Some(String::new()));
    /// assert_eq!(rope.slice(2..99), None);
    /// ```
    pub fn slice(&self, range: Range<usize>) -> Option<String> {
        if range.start > range.end || range.end > self.chars.len() {
            return None;
        }
        Some(self.chars[range].iter().collect())
    }

    /// Returns an iterator over the buffer's characters in order.
    pub fn chars(&self) -> impl Iterator<Item = char> + '_ {
        self.chars.iter().copied()
    }
}

impl fmt::Display for Rope {
    /// Renders the full buffer contents. This is what
    /// [`Rope::to_string`](std::string::ToString::to_string) produces.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for &c in &self.chars {
            f.write_str(c.encode_utf8(&mut [0u8; 4]))?;
        }
        Ok(())
    }
}

impl From<&str> for Rope {
    fn from(text: &str) -> Self {
        Rope::from_str(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_str_and_to_string_roundtrip() {
        let text = "line one\nline two\nαβγ 🦀";
        let rope = Rope::from_str(text);
        assert_eq!(rope.to_string(), text);
    }

    #[test]
    fn len_chars_counts_scalars_not_bytes() {
        // "café" is 5 bytes but 4 scalar values; "🦀" is 4 bytes, 1 scalar.
        assert_eq!(Rope::from_str("café").len_chars(), 4);
        assert_eq!(Rope::from_str("🦀").len_chars(), 1);
        assert_eq!(Rope::new().len_chars(), 0);
    }

    #[test]
    fn len_lines_handles_trailing_and_empty() {
        assert_eq!(Rope::from_str("").len_lines(), 1);
        assert_eq!(Rope::from_str("abc").len_lines(), 1);
        assert_eq!(Rope::from_str("a\nb\nc").len_lines(), 3);
        assert_eq!(Rope::from_str("a\n").len_lines(), 2);
        assert_eq!(Rope::from_str("\n\n").len_lines(), 3);
    }

    #[test]
    fn insert_in_middle_at_start_and_append() {
        let mut rope = Rope::from_str("ac");
        rope.insert(1, "b").unwrap();
        assert_eq!(rope.to_string(), "abc");
        rope.insert(0, ">>").unwrap();
        assert_eq!(rope.to_string(), ">>abc");
        let end = rope.len_chars();
        rope.insert(end, "<<").unwrap();
        assert_eq!(rope.to_string(), ">>abc<<");
    }

    #[test]
    fn insert_empty_is_noop_and_out_of_range_errors() {
        let mut rope = Rope::from_str("hi");
        rope.insert(2, "").unwrap();
        assert_eq!(rope.to_string(), "hi");
        let err = rope.insert(3, "x").unwrap_err();
        assert_eq!(err, RopeError::IndexOutOfBounds { index: 3, len: 2 });
        // Buffer is unchanged after a failed insert.
        assert_eq!(rope.to_string(), "hi");
    }

    #[test]
    fn delete_range_and_validation() {
        let mut rope = Rope::from_str("hello");
        rope.delete(1..4).unwrap();
        assert_eq!(rope.to_string(), "ho");

        // Empty in-bounds range is a no-op.
        rope.delete(1..1).unwrap();
        assert_eq!(rope.to_string(), "ho");

        // start > end.
        assert_eq!(
            rope.delete(2..1).unwrap_err(),
            RopeError::InvalidRange { start: 2, end: 1, len: 2 }
        );
        // end past the buffer.
        assert_eq!(
            rope.delete(0..99).unwrap_err(),
            RopeError::InvalidRange { start: 0, end: 99, len: 2 }
        );
        // Buffer unchanged after failures.
        assert_eq!(rope.to_string(), "ho");
    }

    #[test]
    fn char_at_bounds() {
        let rope = Rope::from_str("xé🦀");
        assert_eq!(rope.char_at(0), Some('x'));
        assert_eq!(rope.char_at(1), Some('é'));
        assert_eq!(rope.char_at(2), Some('🦀'));
        assert_eq!(rope.char_at(3), None);
    }

    #[test]
    fn line_access() {
        let rope = Rope::from_str("first\nsecond\nthird");
        assert_eq!(rope.line(0), Some("first".to_string()));
        assert_eq!(rope.line(1), Some("second".to_string()));
        assert_eq!(rope.line(2), Some("third".to_string()));
        assert_eq!(rope.line(3), None);
    }

    #[test]
    fn line_with_trailing_newline_has_empty_last_line() {
        let rope = Rope::from_str("a\n");
        assert_eq!(rope.len_lines(), 2);
        assert_eq!(rope.line(0), Some("a".to_string()));
        assert_eq!(rope.line(1), Some(String::new()));
        assert_eq!(rope.line(2), None);
    }

    #[test]
    fn empty_rope_line_zero_is_empty() {
        let rope = Rope::new();
        assert_eq!(rope.line(0), Some(String::new()));
        assert_eq!(rope.line(1), None);
    }

    #[test]
    fn slice_and_validation() {
        let rope = Rope::from_str("hello");
        assert_eq!(rope.slice(1..4), Some("ell".to_string()));
        assert_eq!(rope.slice(0..5), Some("hello".to_string()));
        assert_eq!(rope.slice(2..2), Some(String::new()));
        assert_eq!(rope.slice(3..2), None);
        assert_eq!(rope.slice(0..6), None);
    }

    #[test]
    fn edits_keep_lines_consistent() {
        let mut rope = Rope::from_str("ab");
        rope.insert(1, "\nX\n").unwrap();
        // "a\nX\nb"
        assert_eq!(rope.to_string(), "a\nX\nb");
        assert_eq!(rope.len_lines(), 3);
        assert_eq!(rope.line(1), Some("X".to_string()));
        rope.delete(1..4).unwrap();
        assert_eq!(rope.to_string(), "ab");
        assert_eq!(rope.len_lines(), 1);
    }

    #[test]
    fn multibyte_insert_and_delete_by_scalar_index() {
        let mut rope = Rope::from_str("a🦀b");
        // Insert before the crab.
        rope.insert(1, "é").unwrap();
        assert_eq!(rope.to_string(), "aé🦀b");
        assert_eq!(rope.char_at(2), Some('🦀'));
        // Delete the crab (single scalar at index 2).
        rope.delete(2..3).unwrap();
        assert_eq!(rope.to_string(), "aéb");
    }

    #[test]
    fn deterministic_repeated_construction() {
        let a = Rope::from_str("nyx\nos");
        let b = Rope::from_str("nyx\nos");
        assert_eq!(a, b);
        assert_eq!(a.to_string(), b.to_string());
        assert_eq!(a.len_lines(), b.len_lines());
    }

    #[test]
    fn from_trait_and_chars_iter() {
        let rope: Rope = "abc".into();
        let collected: String = rope.chars().collect();
        assert_eq!(collected, "abc");
        assert!(!rope.is_empty());
        assert!(Rope::new().is_empty());
    }

    #[test]
    fn error_display_messages() {
        let e1 = RopeError::IndexOutOfBounds { index: 5, len: 2 };
        assert_eq!(e1.to_string(), "char index 5 out of bounds (len 2)");
        let e2 = RopeError::InvalidRange { start: 3, end: 1, len: 4 };
        assert_eq!(e2.to_string(), "invalid range 3..1 (len 4)");
    }
}

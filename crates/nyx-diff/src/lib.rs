//! # nyx-diff
//!
//! A small, dependency-free line-based diff for Nyx OS.
//!
//! [`diff`] compares two texts line by line and returns a sequence of [`Hunk`]s
//! (`Equal`, `Insert`, `Delete`) derived from a longest-common-subsequence (LCS)
//! of the lines. [`unified`] renders the same comparison as a unified-diff-style
//! string with `@@` hunk headers and `+`/`-`/space line prefixes.
//!
//! All logic is deterministic: no clocks, no randomness, no global state. Empty
//! inputs and identical inputs are handled gracefully (identical inputs yield
//! only [`Hunk::Equal`] entries and an empty unified diff).
//!
//! ```
//! use nyx_diff::{diff, unified, Hunk};
//!
//! let old = "a\nb\nc\n";
//! let new = "a\nx\nc\n";
//!
//! // Line-level edit script.
//! assert_eq!(
//!     diff(old, new),
//!     vec![
//!         Hunk::Equal("a".to_string()),
//!         Hunk::Delete("b".to_string()),
//!         Hunk::Insert("x".to_string()),
//!         Hunk::Equal("c".to_string()),
//!     ],
//! );
//!
//! // Unified-diff rendering with one line of context.
//! let u = unified(old, new, 1);
//! assert!(u.starts_with("@@ -1,3 +1,3 @@\n"));
//! assert!(u.contains("-b\n"));
//! assert!(u.contains("+x\n"));
//! ```

#![forbid(unsafe_code)]

use std::fmt::Write as _;

/// A single element of a line-based edit script.
///
/// Each variant carries one line of text (without its trailing newline).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hunk {
    /// A line present unchanged in both the old and new text.
    Equal(String),
    /// A line present only in the new text.
    Insert(String),
    /// A line present only in the old text.
    Delete(String),
}

/// Splits `text` into its constituent lines for diffing.
///
/// Lines are separated by `\n`; a trailing `\r` is stripped so that
/// CRLF-terminated input compares cleanly against LF-terminated input. An empty
/// string produces no lines. A trailing newline does not produce a trailing
/// empty line (so `"a\n"` is a single line `"a"`).
fn split_lines(text: &str) -> Vec<&str> {
    if text.is_empty() {
        return Vec::new();
    }
    let mut lines: Vec<&str> = Vec::new();
    for line in text.split('\n') {
        lines.push(line.strip_suffix('\r').unwrap_or(line));
    }
    // `split('\n')` yields a trailing empty element for text ending in '\n';
    // drop it so a trailing newline is not treated as an extra empty line.
    if text.ends_with('\n') {
        lines.pop();
    }
    lines
}

/// Computes the LCS table for two line slices.
///
/// Returns a `(a.len() + 1) x (b.len() + 1)` matrix where `table[i][j]` is the
/// length of the longest common subsequence of `a[..i]` and `b[..j]`.
fn lcs_table(a: &[&str], b: &[&str]) -> Vec<Vec<usize>> {
    let rows = a.len() + 1;
    let cols = b.len() + 1;
    let mut table = vec![vec![0usize; cols]; rows];
    for i in 1..rows {
        for j in 1..cols {
            table[i][j] = if a[i - 1] == b[j - 1] {
                table[i - 1][j - 1] + 1
            } else {
                table[i - 1][j].max(table[i][j - 1])
            };
        }
    }
    table
}

/// Computes a deterministic line-based diff of `old` against `new`.
///
/// The result is an edit script of [`Hunk`]s in document order, built from an
/// LCS of the lines. When lines differ at a position, deletions are emitted
/// before insertions. Identical inputs yield only [`Hunk::Equal`] entries; two
/// empty inputs yield an empty vector.
///
/// # Examples
///
/// ```
/// use nyx_diff::{diff, Hunk};
///
/// assert_eq!(diff("", ""), vec![]);
/// assert_eq!(
///     diff("a\n", "a\nb\n"),
///     vec![Hunk::Equal("a".to_string()), Hunk::Insert("b".to_string())],
/// );
/// ```
pub fn diff(old: &str, new: &str) -> Vec<Hunk> {
    let a = split_lines(old);
    let b = split_lines(new);
    let table = lcs_table(&a, &b);

    // Walk the table from the bottom-right to recover the edit script, then
    // reverse it into document order.
    let mut out: Vec<Hunk> = Vec::new();
    let mut i = a.len();
    let mut j = b.len();
    while i > 0 || j > 0 {
        if i > 0 && j > 0 && a[i - 1] == b[j - 1] {
            out.push(Hunk::Equal(a[i - 1].to_string()));
            i -= 1;
            j -= 1;
        } else if j > 0 && (i == 0 || table[i][j - 1] >= table[i - 1][j]) {
            out.push(Hunk::Insert(b[j - 1].to_string()));
            j -= 1;
        } else {
            // i > 0 here.
            out.push(Hunk::Delete(a[i - 1].to_string()));
            i -= 1;
        }
    }
    out.reverse();
    out
}

/// One contiguous group of changes plus surrounding context, used internally
/// to render unified-diff hunk headers.
struct Group {
    old_start: usize,
    old_len: usize,
    new_start: usize,
    new_len: usize,
    lines: Vec<String>,
}

/// Renders a unified-diff-style string comparing `old` to `new`.
///
/// `context` is the number of unchanged lines shown around each change. Output
/// uses `@@ -oldStart,oldLen +newStart,newLen @@` headers (1-based line
/// numbers) and prefixes each body line with `-` (deleted), `+` (inserted), or
/// a single space (context). Identical inputs (no changes) produce an empty
/// string.
///
/// # Examples
///
/// ```
/// use nyx_diff::unified;
///
/// assert_eq!(unified("same\n", "same\n", 3), "");
/// let u = unified("a\nb\n", "a\nc\n", 1);
/// assert!(u.contains("-b\n"));
/// assert!(u.contains("+c\n"));
/// ```
pub fn unified(old: &str, new: &str, context: usize) -> String {
    let hunks = diff(old, new);

    // Annotate each hunk with whether it is a change, then group changes that
    // are within `2 * context` of each other so their context windows merge.
    let mut groups: Vec<Group> = Vec::new();
    let mut idx = 0usize;
    // Precompute the 1-based (old_line, new_line) at the start of each hunk.
    let mut positions: Vec<(usize, usize)> = Vec::with_capacity(hunks.len());
    {
        let mut ol = 1usize;
        let mut nl = 1usize;
        for h in &hunks {
            positions.push((ol, nl));
            match h {
                Hunk::Equal(_) => {
                    ol += 1;
                    nl += 1;
                }
                Hunk::Delete(_) => ol += 1,
                Hunk::Insert(_) => nl += 1,
            }
        }
    }

    while idx < hunks.len() {
        // Find the next change.
        if matches!(hunks[idx], Hunk::Equal(_)) {
            idx += 1;
            continue;
        }
        // Start of this group's body: back up `context` equal lines.
        let mut start = idx;
        let mut ctx_back = 0usize;
        while start > 0 && ctx_back < context && matches!(hunks[start - 1], Hunk::Equal(_)) {
            start -= 1;
            ctx_back += 1;
        }
        // Extend forward, absorbing changes and up to `context` trailing equals,
        // merging adjacent changes whose gaps of equals are <= 2 * context.
        let mut end = idx; // exclusive once finalized
        let mut k = idx;
        while k < hunks.len() {
            if matches!(hunks[k], Hunk::Equal(_)) {
                // Count run of equals.
                let run_start = k;
                while k < hunks.len() && matches!(hunks[k], Hunk::Equal(_)) {
                    k += 1;
                }
                let run = k - run_start;
                let more_changes = k < hunks.len();
                if more_changes && run <= 2 * context {
                    // Bridge: keep all equals as context, continue group.
                    end = k;
                } else {
                    // Trailing context: keep up to `context` equals, stop.
                    end = run_start + run.min(context);
                    break;
                }
            } else {
                k += 1;
                end = k;
            }
        }

        // Build the group body and compute its header spans.
        let (mut o_start, mut n_start) = positions[start];
        let mut o_len = 0usize;
        let mut n_len = 0usize;
        let mut lines: Vec<String> = Vec::new();
        for h in &hunks[start..end] {
            match h {
                Hunk::Equal(s) => {
                    o_len += 1;
                    n_len += 1;
                    lines.push(format!(" {s}"));
                }
                Hunk::Delete(s) => {
                    o_len += 1;
                    lines.push(format!("-{s}"));
                }
                Hunk::Insert(s) => {
                    n_len += 1;
                    lines.push(format!("+{s}"));
                }
            }
        }
        // For zero-length sides, unified diff conventionally uses start-1.
        if o_len == 0 {
            o_start = o_start.saturating_sub(1);
        }
        if n_len == 0 {
            n_start = n_start.saturating_sub(1);
        }
        groups.push(Group {
            old_start: o_start,
            old_len: o_len,
            new_start: n_start,
            new_len: n_len,
            lines,
        });
        idx = end;
    }

    let mut out = String::new();
    for g in &groups {
        let _ = writeln!(
            out,
            "@@ -{},{} +{},{} @@",
            g.old_start, g.old_len, g.new_start, g.new_len
        );
        for line in &g.lines {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_inputs_produce_no_hunks_and_empty_unified() {
        assert_eq!(diff("", ""), vec![]);
        assert_eq!(unified("", "", 3), "");
    }

    #[test]
    fn identical_inputs_are_all_equal_and_empty_unified() {
        let text = "alpha\nbeta\ngamma\n";
        assert_eq!(
            diff(text, text),
            vec![
                Hunk::Equal("alpha".to_string()),
                Hunk::Equal("beta".to_string()),
                Hunk::Equal("gamma".to_string()),
            ],
        );
        assert_eq!(unified(text, text, 3), "");
    }

    #[test]
    fn pure_insertion_into_empty() {
        assert_eq!(
            diff("", "x\ny\n"),
            vec![
                Hunk::Insert("x".to_string()),
                Hunk::Insert("y".to_string()),
            ],
        );
    }

    #[test]
    fn pure_deletion_to_empty() {
        assert_eq!(
            diff("x\ny\n", ""),
            vec![
                Hunk::Delete("x".to_string()),
                Hunk::Delete("y".to_string()),
            ],
        );
    }

    #[test]
    fn replacement_emits_delete_before_insert() {
        assert_eq!(
            diff("a\nb\nc\n", "a\nx\nc\n"),
            vec![
                Hunk::Equal("a".to_string()),
                Hunk::Delete("b".to_string()),
                Hunk::Insert("x".to_string()),
                Hunk::Equal("c".to_string()),
            ],
        );
    }

    #[test]
    fn reconstructs_new_from_diff() {
        // Applying inserts+equals (ignoring deletes) must rebuild `new`.
        let old = "one\ntwo\nthree\nfour\n";
        let new = "one\nTWO\nthree\nfive\nfour\n";
        let rebuilt: Vec<String> = diff(old, new)
            .into_iter()
            .filter_map(|h| match h {
                Hunk::Equal(s) | Hunk::Insert(s) => Some(s),
                Hunk::Delete(_) => None,
            })
            .collect();
        let expected: Vec<String> = new
            .lines()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(rebuilt, expected);
    }

    #[test]
    fn reconstructs_old_from_diff() {
        // Applying deletes+equals (ignoring inserts) must rebuild `old`.
        let old = "one\ntwo\nthree\nfour\n";
        let new = "one\nTWO\nthree\nfive\nfour\n";
        let rebuilt: Vec<String> = diff(old, new)
            .into_iter()
            .filter_map(|h| match h {
                Hunk::Equal(s) | Hunk::Delete(s) => Some(s),
                Hunk::Insert(_) => None,
            })
            .collect();
        let expected: Vec<String> = old.lines().map(|s| s.to_string()).collect();
        assert_eq!(rebuilt, expected);
    }

    #[test]
    fn unified_header_and_prefixes() {
        let old = "a\nb\nc\n";
        let new = "a\nx\nc\n";
        let u = unified(old, new, 1);
        assert_eq!(u, "@@ -1,3 +1,3 @@\n a\n-b\n+x\n c\n");
    }

    #[test]
    fn unified_pure_insertion_uses_zero_length_old_side() {
        let u = unified("", "hi\n", 3);
        // Old side has no lines: start is 0, length 0.
        assert_eq!(u, "@@ -0,0 +1,1 @@\n+hi\n");
    }

    #[test]
    fn unified_respects_context_window() {
        let old = "1\n2\n3\n4\n5\n6\n7\n";
        let new = "1\n2\n3\nX\n5\n6\n7\n";
        let u = unified(old, new, 1);
        // Only the line before/after the change is shown as context.
        assert_eq!(u, "@@ -3,3 +3,3 @@\n 3\n-4\n+X\n 5\n");
    }

    #[test]
    fn unified_separate_groups_when_changes_far_apart() {
        let old = "1\n2\n3\n4\n5\n6\n7\n8\n9\n";
        let new = "X\n2\n3\n4\n5\n6\n7\n8\nY\n";
        let u = unified(old, new, 1);
        // Two distinct hunks because the gap of equals exceeds 2 * context.
        let header_count = u.matches("@@ ").count();
        assert_eq!(header_count, 2);
        assert!(u.contains("-1\n"));
        assert!(u.contains("+X\n"));
        assert!(u.contains("-9\n"));
        assert!(u.contains("+Y\n"));
    }

    #[test]
    fn crlf_and_lf_lines_compare_equal() {
        // CRLF vs LF should be treated as equal lines (trailing \r stripped).
        assert_eq!(
            diff("a\r\nb\r\n", "a\nb\n"),
            vec![
                Hunk::Equal("a".to_string()),
                Hunk::Equal("b".to_string()),
            ],
        );
    }

    #[test]
    fn missing_trailing_newline_is_one_line() {
        // "a" (no newline) and "a\n" are both a single line "a".
        assert_eq!(diff("a", "a"), vec![Hunk::Equal("a".to_string())]);
        assert_eq!(diff("a", "a\n"), vec![Hunk::Equal("a".to_string())]);
    }

    #[test]
    fn determinism_repeated_calls_match() {
        let old = "p\nq\nr\ns\n";
        let new = "p\nQ\nr\nS\nt\n";
        let first = diff(old, new);
        let second = diff(old, new);
        assert_eq!(first, second);
        assert_eq!(unified(old, new, 2), unified(old, new, 2));
    }
}

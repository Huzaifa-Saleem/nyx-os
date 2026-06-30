//! Unicode-aware edit-distance and fuzzy matching utilities for Nyx OS.
//!
//! This crate computes string similarity using the Levenshtein distance
//! (optionally the transposition-aware Damerau-Levenshtein variant) over
//! Unicode scalar values (`char`s), not raw bytes. It also provides small
//! helpers for ranking candidates against a query: [`ratio`], [`closest`],
//! and [`suggestions`].
//!
//! All functions are pure and deterministic: they take their inputs
//! explicitly and never consult the clock or a random source.
//!
//! # Example
//!
//! ```
//! use nyx_levenshtein::{distance, ratio, closest, suggestions};
//!
//! assert_eq!(distance("kitten", "sitting"), 3);
//! assert!((ratio("kitten", "kitten") - 1.0).abs() < f64::EPSILON);
//!
//! let cmds = ["reboot", "shutdown", "reload", "render"];
//! assert_eq!(closest("reboot", &cmds), Some("reboot"));
//!
//! // Candidates within edit distance 2, nearest first.
//! assert_eq!(suggestions("relod", &cmds, 2), vec!["reload"]);
//! ```

#![forbid(unsafe_code)]

/// Returns the Levenshtein edit distance between `a` and `b`.
///
/// The distance is the minimum number of single-character insertions,
/// deletions, or substitutions needed to turn `a` into `b`. Characters are
/// compared as Unicode scalar values, so multi-byte characters count as one.
///
/// Runs in `O(n * m)` time using the classic two-row dynamic-programming
/// optimization, so memory is `O(min(n, m))`.
///
/// # Examples
///
/// ```
/// use nyx_levenshtein::distance;
///
/// assert_eq!(distance("flaw", "lawn"), 2);
/// assert_eq!(distance("", "abc"), 3);
/// assert_eq!(distance("café", "cafe"), 1);
/// ```
pub fn distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    distance_chars(&a, &b)
}

/// Core Levenshtein computation over slices of `char`.
///
/// Kept private; callers go through [`distance`]. We always iterate the
/// shorter sequence in the inner dimension to keep the rows minimal.
fn distance_chars(a: &[char], b: &[char]) -> usize {
    // Ensure `b` is the shorter side so the row buffers stay small.
    let (a, b) = if a.len() < b.len() { (b, a) } else { (a, b) };

    if b.is_empty() {
        return a.len();
    }

    // `prev[j]` is the distance for a[0..i] vs b[0..j].
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut curr: Vec<usize> = vec![0; b.len() + 1];

    for (i, &ca) in a.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &cb) in b.iter().enumerate() {
            let cost = if ca == cb { 0 } else { 1 };
            let deletion = prev[j + 1] + 1;
            let insertion = curr[j] + 1;
            let substitution = prev[j] + cost;
            curr[j + 1] = deletion.min(insertion).min(substitution);
        }
        std::mem::swap(&mut prev, &mut curr);
    }

    prev[b.len()]
}

/// Returns the optimal-string-alignment (Damerau-Levenshtein) distance.
///
/// This extends [`distance`] with a transposition operation, so swapping two
/// adjacent characters costs `1` instead of `2`. It uses the restricted
/// (optimal string alignment) formulation, which does not allow a substring
/// to be edited more than once.
///
/// # Examples
///
/// ```
/// use nyx_levenshtein::{damerau, distance};
///
/// // A single adjacent transposition.
/// assert_eq!(damerau("ab", "ba"), 1);
/// assert_eq!(distance("ab", "ba"), 2);
/// ```
pub fn damerau(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();

    let n = a.len();
    let m = b.len();
    if n == 0 {
        return m;
    }
    if m == 0 {
        return n;
    }

    // Full matrix is needed to look back two rows/columns for transpositions.
    let mut d = vec![vec![0usize; m + 1]; n + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for j in 0..=m {
        d[0][j] = j;
    }

    for i in 1..=n {
        for j in 1..=m {
            let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            let mut best = (d[i - 1][j] + 1)
                .min(d[i][j - 1] + 1)
                .min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(d[i - 2][j - 2] + 1);
            }
            d[i][j] = best;
        }
    }

    d[n][m]
}

/// Returns a normalized similarity ratio in `0.0..=1.0`.
///
/// Defined as `1.0 - distance(a, b) / max_len`, where `max_len` is the larger
/// of the two character counts. Two empty strings are defined to be identical
/// and return `1.0`.
///
/// # Examples
///
/// ```
/// use nyx_levenshtein::ratio;
///
/// assert!((ratio("", "") - 1.0).abs() < f64::EPSILON);
/// assert!((ratio("abc", "abc") - 1.0).abs() < f64::EPSILON);
/// assert!((ratio("abc", "xyz") - 0.0).abs() < f64::EPSILON);
/// ```
pub fn ratio(a: &str, b: &str) -> f64 {
    let len_a = a.chars().count();
    let len_b = b.chars().count();
    let max_len = len_a.max(len_b);
    if max_len == 0 {
        return 1.0;
    }
    let dist = distance(a, b);
    1.0 - (dist as f64) / (max_len as f64)
}

/// Returns the candidate with the smallest edit distance to `query`.
///
/// Ties are broken by position, returning the first such candidate. Returns
/// `None` only when `candidates` is empty.
///
/// # Examples
///
/// ```
/// use nyx_levenshtein::closest;
///
/// let words = ["apple", "apply", "ample"];
/// assert_eq!(closest("appls", &words), Some("apple"));
/// assert_eq!(closest("x", &[]), None);
/// ```
pub fn closest<'a>(query: &str, candidates: &'a [&str]) -> Option<&'a str> {
    candidates
        .iter()
        .map(|&c| (distance(query, c), c))
        // `min_by_key` keeps the first element on ties, which is what we want.
        .min_by_key(|&(d, _)| d)
        .map(|(_, c)| c)
}

/// Returns candidates within `max_distance` of `query`, nearest first.
///
/// Candidates whose edit distance to `query` exceeds `max_distance` are
/// excluded. The result is sorted ascending by distance; candidates with equal
/// distance keep their original relative order (the sort is stable).
///
/// # Examples
///
/// ```
/// use nyx_levenshtein::suggestions;
///
/// let words = ["stop", "store", "status", "start"];
/// // "stop" is distance 1; the rest are farther, so only "stop" is within 1.
/// assert_eq!(suggestions("sto", &words, 1), vec!["stop"]);
/// assert!(suggestions("zzzzzz", &words, 1).is_empty());
/// ```
pub fn suggestions<'a>(query: &str, candidates: &'a [&str], max_distance: usize) -> Vec<&'a str> {
    let mut scored: Vec<(usize, &'a str)> = candidates
        .iter()
        .map(|&c| (distance(query, c), c))
        .filter(|&(d, _)| d <= max_distance)
        .collect();
    // Stable sort preserves input order among equal-distance candidates.
    scored.sort_by_key(|&(d, _)| d);
    scored.into_iter().map(|(_, c)| c).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distance_basic_cases() {
        assert_eq!(distance("kitten", "sitting"), 3);
        assert_eq!(distance("flaw", "lawn"), 2);
        assert_eq!(distance("gumbo", "gambol"), 2);
        assert_eq!(distance("book", "back"), 2);
    }

    #[test]
    fn distance_edge_cases() {
        assert_eq!(distance("", ""), 0);
        assert_eq!(distance("", "abc"), 3);
        assert_eq!(distance("abc", ""), 3);
        assert_eq!(distance("same", "same"), 0);
    }

    #[test]
    fn distance_is_symmetric() {
        assert_eq!(distance("sunday", "saturday"), distance("saturday", "sunday"));
        assert_eq!(distance("abc", "xyzw"), distance("xyzw", "abc"));
    }

    #[test]
    fn distance_handles_unicode_scalars() {
        // "café" vs "cafe": single substitution of one scalar.
        assert_eq!(distance("café", "cafe"), 1);
        // Each emoji counts as a single character, not its byte length.
        assert_eq!(distance("a😀b", "ab"), 1);
        assert_eq!(distance("日本語", "日本"), 1);
    }

    #[test]
    fn damerau_counts_transposition_as_one() {
        assert_eq!(damerau("ab", "ba"), 1);
        // One transposition (te->et) turns "teh" into "the".
        assert_eq!(damerau("teh", "the"), 1);
        assert_eq!(distance("teh", "the"), 2);
        // Damerau is never larger than plain Levenshtein.
        assert!(damerau("ca", "abc") <= distance("ca", "abc"));
        // Without a transposition, damerau matches plain Levenshtein.
        assert_eq!(damerau("kitten", "sitting"), distance("kitten", "sitting"));
    }

    #[test]
    fn damerau_edge_cases() {
        assert_eq!(damerau("", ""), 0);
        assert_eq!(damerau("", "abc"), 3);
        assert_eq!(damerau("abc", ""), 3);
        assert_eq!(damerau("equal", "equal"), 0);
    }

    #[test]
    fn ratio_bounds_and_values() {
        assert!((ratio("", "") - 1.0).abs() < f64::EPSILON);
        assert!((ratio("abc", "abc") - 1.0).abs() < f64::EPSILON);
        assert!((ratio("abc", "xyz") - 0.0).abs() < f64::EPSILON);
        let r = ratio("kitten", "sitting");
        assert!(r > 0.0 && r < 1.0);
        // 1 - 3/7
        assert!((r - (1.0 - 3.0 / 7.0)).abs() < 1e-12);
    }

    #[test]
    fn closest_picks_minimum_and_breaks_ties_by_first() {
        let words = ["apple", "apply", "ample"];
        assert_eq!(closest("appls", &words), Some("apple"));

        // Both "ab" and "cd" are distance 1 from "ad"; first one wins.
        let tie = ["ab", "cd"];
        assert_eq!(closest("ad", &tie), Some("ab"));

        let empty: [&str; 0] = [];
        assert_eq!(closest("x", &empty), None);
    }

    #[test]
    fn suggestions_filters_and_sorts_by_distance() {
        let words = ["reboot", "reload", "render", "shutdown"];
        let got = suggestions("relod", &words, 2);
        assert_eq!(got, vec!["reload"]);

        // Wider threshold returns more, ordered by ascending distance.
        let got = suggestions("reboo", &words, 3);
        assert_eq!(got.first(), Some(&"reboot"));
        assert!(got.iter().all(|w| distance("reboo", w) <= 3));
    }

    #[test]
    fn suggestions_stable_on_ties_and_empty_when_none_match() {
        // "ax" and "bx" are both distance 1 from "xx"; preserve input order.
        let words = ["ax", "bx", "zzzz"];
        assert_eq!(suggestions("xx", &words, 1), vec!["ax", "bx"]);
        assert!(suggestions("xx", &words, 0).is_empty());
    }
}

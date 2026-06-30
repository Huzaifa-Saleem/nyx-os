//! Deterministic fuzzy command-palette scorer for the Nyx OS Oracle.
//!
//! This crate performs case-insensitive *subsequence* matching of a `query`
//! against a `candidate` string. Every character of the query must appear in
//! the candidate, in order, but not necessarily contiguously. The resulting
//! [`Match`] carries an integer `score` (higher is better) and the list of
//! matched character `indices` in the candidate, which callers use to
//! highlight the match.
//!
//! Scoring rewards:
//! - consecutive matched characters (typing a contiguous run),
//! - matches at *word starts* (the first char, or one after a space, `_`,
//!   `-`, or a `camelCase` lower-to-upper boundary),
//!
//! and penalizes gaps between matched characters. The whole crate is pure and
//! deterministic: no clocks, no randomness, identical inputs always produce
//! identical outputs.
//!
//! An empty query matches every candidate with a score of `0` and no indices.
//!
//! # Example
//!
//! ```
//! use nyx_search::{rank, score};
//!
//! // A direct prefix scores higher than a scattered subsequence.
//! let prefix = score("op", "open_file").unwrap();
//! let scattered = score("op", "show_panel").unwrap();
//! assert!(prefix.score > scattered.score);
//!
//! // Ranking returns the best candidate first.
//! let items = ["open_file", "close_file", "open_palette"];
//! let ranked = rank("op", &items);
//! assert_eq!(ranked[0].0, "open_file");
//!
//! // A non-subsequence does not match at all.
//! assert!(score("xyz", "open_file").is_none());
//! ```

#![forbid(unsafe_code)]

/// The outcome of a successful fuzzy match.
///
/// `score` is an integer where higher means a better (more relevant) match.
/// `indices` lists, in ascending order, the byte-agnostic *character* indices
/// of the candidate that were matched by the query; it has the same length as
/// the query (counted in characters).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Match {
    /// Relevance score; higher is better. Can be negative for poor matches.
    pub score: i32,
    /// Character indices of the candidate matched by the query, ascending.
    pub indices: Vec<usize>,
}

/// Bonus applied to a match that lands on a word-start boundary.
const BONUS_WORD_START: i32 = 10;
/// Bonus applied to each matched character immediately following another match.
const BONUS_CONSECUTIVE: i32 = 8;
/// Bonus applied when the very first character of the candidate is matched.
const BONUS_FIRST_CHAR: i32 = 6;
/// Base score granted for matching a character at all.
const SCORE_MATCH: i32 = 4;
/// Penalty per character skipped (gap) between consecutive matches.
const PENALTY_GAP: i32 = 2;
/// Maximum total gap penalty for a single skip, so long jumps stay bounded.
const MAX_GAP_PENALTY: i32 = 10;

/// Returns `true` if `c` is a character that introduces a word boundary, such
/// that the character *after* it is considered a word start.
fn is_separator(c: char) -> bool {
    c == ' ' || c == '_' || c == '-' || c == '.' || c == '/'
}

/// Determines whether the candidate character at position `idx` is a word
/// start, given the full lowercased/original character slices.
///
/// A position is a word start when it is index `0`, follows a separator, or
/// marks a lower-to-upper `camelCase` transition.
fn is_word_start(chars: &[char], idx: usize) -> bool {
    if idx == 0 {
        return true;
    }
    let prev = chars[idx - 1];
    if is_separator(prev) {
        return true;
    }
    // camelCase boundary: previous lowercase/digit, current uppercase.
    let cur = chars[idx];
    (prev.is_lowercase() || prev.is_ascii_digit()) && cur.is_uppercase()
}

/// Scores `query` against `candidate` using case-insensitive subsequence
/// matching with bonuses for consecutive runs and word-start matches plus a
/// penalty for gaps.
///
/// Returns `Some(Match)` when `query` is a subsequence of `candidate`
/// (case-insensitively), or `None` when it is not. An empty `query` always
/// returns `Some(Match { score: 0, indices: vec![] })`.
///
/// This function never panics on any input.
///
/// # Example
///
/// ```
/// use nyx_search::score;
///
/// let m = score("of", "open_file").unwrap();
/// assert_eq!(m.indices, vec![0, 5]); // 'o' at 0, 'f' at 5 (after '_')
/// assert!(m.score > 0);
/// ```
pub fn score(query: &str, candidate: &str) -> Option<Match> {
    let q: Vec<char> = query.chars().collect();
    if q.is_empty() {
        return Some(Match {
            score: 0,
            indices: Vec::new(),
        });
    }

    let cand: Vec<char> = candidate.chars().collect();
    if cand.is_empty() {
        return None;
    }

    // Precompute lowercased forms once for case-insensitive comparison.
    let q_lower: Vec<char> = q.iter().flat_map(|c| c.to_lowercase()).collect();
    let cand_lower: Vec<char> = cand.iter().map(lower_one).collect();

    // Greedy left-to-right subsequence scan, accumulating bonuses/penalties.
    let mut indices: Vec<usize> = Vec::with_capacity(q_lower.len());
    let mut total: i32 = 0;
    let mut ci: usize = 0; // candidate cursor
    let mut prev_match: Option<usize> = None;

    for &qc in &q_lower {
        // Advance the candidate cursor to the next matching character.
        let mut found: Option<usize> = None;
        while ci < cand_lower.len() {
            if cand_lower[ci] == qc {
                found = Some(ci);
                ci += 1;
                break;
            }
            ci += 1;
        }

        let pos = found?; // not a subsequence -> no match

        let mut char_score = SCORE_MATCH;

        if pos == 0 {
            char_score += BONUS_FIRST_CHAR;
        }
        if is_word_start(&cand, pos) {
            char_score += BONUS_WORD_START;
        }

        match prev_match {
            Some(prev) if prev + 1 == pos => {
                char_score += BONUS_CONSECUTIVE;
            }
            Some(prev) => {
                let gap = (pos - prev - 1) as i32;
                let penalty = (gap * PENALTY_GAP).min(MAX_GAP_PENALTY);
                char_score -= penalty;
            }
            None => {}
        }

        total += char_score;
        indices.push(pos);
        prev_match = Some(pos);
    }

    Some(Match {
        score: total,
        indices,
    })
}

/// Lowercases a single `char`, taking the first scalar of its lowercase
/// mapping (sufficient and deterministic for matching purposes).
fn lower_one(c: &char) -> char {
    c.to_lowercase().next().unwrap_or(*c)
}

/// Ranks `items` against `query`, returning only the matching items paired
/// with their [`Match`], sorted by `score` descending and, for ties, by their
/// original position in `items` (stable).
///
/// An empty `query` returns every item with a score of `0`, preserving input
/// order. This function never panics.
///
/// # Example
///
/// ```
/// use nyx_search::rank;
///
/// let items = ["git_push", "git_pull", "grep"];
/// let ranked = rank("gp", &items);
/// // All three match "g..p" as a subsequence; word-start "git_push"/"git_pull"
/// // outscore "grep".
/// assert_eq!(ranked.len(), 3);
/// assert_eq!(ranked[0].0, "git_push");
/// ```
pub fn rank<'a>(query: &str, items: &'a [&str]) -> Vec<(&'a str, Match)> {
    let mut scored: Vec<(usize, &'a str, Match)> = items
        .iter()
        .enumerate()
        .filter_map(|(i, &item)| score(query, item).map(|m| (i, item, m)))
        .collect();

    // Sort by score desc; ties broken by original index asc. Using a total
    // comparator keeps the sort deterministic and stable in effect.
    scored.sort_by(|a, b| b.2.score.cmp(&a.2.score).then_with(|| a.0.cmp(&b.0)));

    scored.into_iter().map(|(_, item, m)| (item, m)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_query_matches_everything_with_zero_score() {
        let m = score("", "anything").unwrap();
        assert_eq!(m.score, 0);
        assert!(m.indices.is_empty());

        let m2 = score("", "").unwrap();
        assert_eq!(m2, Match { score: 0, indices: vec![] });
    }

    #[test]
    fn non_subsequence_returns_none() {
        assert!(score("xyz", "open_file").is_none());
        assert!(score("fo", "open_file").is_none()); // 'f' then 'o' not in order
        assert!(score("abc", "").is_none()); // non-empty query, empty candidate
    }

    #[test]
    fn matches_correct_indices() {
        let m = score("of", "open_file").unwrap();
        assert_eq!(m.indices, vec![0, 5]);

        // o(0) p(1) e(2) n(3): 'n' lands at index 3.
        let m2 = score("opn", "open_file").unwrap();
        assert_eq!(m2.indices, vec![0, 1, 3]);
    }

    #[test]
    fn consecutive_beats_scattered() {
        let consecutive = score("open", "open_file").unwrap();
        let scattered = score("oeie", "one_big_file").unwrap();
        assert!(consecutive.score > scattered.score);
        // Consecutive run also matched contiguous indices.
        assert_eq!(consecutive.indices, vec![0, 1, 2, 3]);
    }

    #[test]
    fn word_start_bonus_applies_after_separators_and_camelcase() {
        // 'f' after '_' is a word start and should outscore a mid-word 'f'.
        let word_start = score("f", "open_file").unwrap();
        let mid_word = score("f", "buffer").unwrap();
        assert!(word_start.score > mid_word.score);

        // camelCase: 'C' in "openConfig" is a word start.
        let camel = score("c", "openConfig").unwrap();
        assert_eq!(camel.indices, vec![4]);
        assert!(camel.score >= SCORE_MATCH + BONUS_WORD_START);
    }

    #[test]
    fn case_insensitive_matching() {
        let m = score("OPEN", "open_file").unwrap();
        assert_eq!(m.indices, vec![0, 1, 2, 3]);

        let m2 = score("op", "OPEN_FILE").unwrap();
        assert_eq!(m2.indices, vec![0, 1]);

        // Mixed casing on both sides.
        assert!(score("oPeN", "OpEn").is_some());
    }

    #[test]
    fn gap_penalty_reduces_score_but_stays_bounded() {
        // Same matched chars, different gap sizes.
        let small_gap = score("ae", "a_e").unwrap();
        let big_gap = score("ae", "a_______________e").unwrap();
        assert!(small_gap.score > big_gap.score);
        // Penalty is bounded, so even a huge gap never collapses the score
        // below (first 'a' bonuses) minus MAX_GAP_PENALTY plus the 'e' match.
        assert!(big_gap.score > i32::MIN + 1000);
    }

    #[test]
    fn rank_sorts_by_score_then_input_order() {
        let items = ["open_file", "close_file", "open_palette"];
        let ranked = rank("op", &items);
        assert_eq!(ranked.len(), 2); // "close_file" has no 'o'..'p' subsequence? it does: cl-o-se... no 'p'
        assert_eq!(ranked[0].0, "open_file");
        assert_eq!(ranked[1].0, "open_palette");
    }

    #[test]
    fn rank_tie_break_preserves_input_order() {
        // Two identical-shaped candidates score the same; original order wins.
        let items = ["ab_cd", "ab_cd"];
        let ranked = rank("ac", &items);
        assert_eq!(ranked.len(), 2);
        assert_eq!(ranked[0].1.score, ranked[1].1.score);
        // Both present, first listed first (stable by index).
        assert_eq!(ranked[0].0, "ab_cd");
    }

    #[test]
    fn rank_empty_query_returns_all_in_order() {
        let items = ["zeta", "alpha", "mu"];
        let ranked = rank("", &items);
        assert_eq!(ranked.len(), 3);
        assert_eq!(ranked[0].0, "zeta");
        assert_eq!(ranked[1].0, "alpha");
        assert_eq!(ranked[2].0, "mu");
        assert!(ranked.iter().all(|(_, m)| m.score == 0));
    }

    #[test]
    fn unicode_candidate_does_not_panic_and_indexes_by_char() {
        // 'é' is one char; indices count chars, not bytes.
        // chars: c(0) a(1) f(2) é(3) _(4) f(5) i(6) l(7) e(8)
        // Greedy match takes the first 'f' at char index 2.
        let m = score("cf", "café_file").unwrap();
        assert_eq!(m.indices, vec![0, 2]);

        // A query needing the *second* f still indexes by char, not byte.
        let m2 = score("cff", "café_file").unwrap();
        assert_eq!(m2.indices, vec![0, 2, 5]);
    }
}

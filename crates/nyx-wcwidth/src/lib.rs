//! Terminal display width of text using East-Asian Width rules.
//!
//! This crate computes how many terminal cells a `char` or `&str` occupies when
//! rendered in a fixed-width (monospace) terminal. It follows the conventions
//! popularised by the classic `wcwidth`/`wcswidth` functions and the Unicode
//! East-Asian Width property:
//!
//! * **0** for zero-width characters: combining marks and explicit zero-width
//!   code points.
//! * **-1** for control characters (other than the handled exceptions below),
//!   signalling "not printable".
//! * **2** for wide / fullwidth characters such as CJK ideographs, Hangul
//!   syllables, Hiragana/Katakana, fullwidth forms and wide punctuation.
//! * **1** for everything else.
//!
//! [`str_width`] sums per-character widths, treating any negative (control)
//! width as `0`, and [`truncate`] / [`truncate_owned`] cut a string on a
//! display-width boundary so the visible result never exceeds a budget.
//!
//! The logic is pure and deterministic: it depends only on its inputs and uses
//! no clocks, randomness or external state.
//!
//! # Example
//!
//! ```
//! use nyx_wcwidth::{char_width, str_width, truncate};
//!
//! // ASCII is one cell, CJK is two, combining marks are zero.
//! assert_eq!(char_width('A'), 1);
//! assert_eq!(char_width('世'), 2);
//! assert_eq!(char_width('\u{0301}'), 0); // combining acute accent
//!
//! // "héllo" with a combining accent still measures 5 cells.
//! assert_eq!(str_width("he\u{0301}llo"), 5);
//!
//! // Truncation respects wide characters: "世" is 2 cells, so a budget of 3
//! // keeps "世" plus one ASCII cell.
//! assert_eq!(truncate("世界", 3), "世");
//! ```

#![forbid(unsafe_code)]
#![deny(missing_docs)]

/// Display width of a single character, in terminal cells.
///
/// Returns:
/// * `0` for combining marks and zero-width code points,
/// * `-1` for control characters other than the handled exceptions,
/// * `2` for wide / fullwidth characters,
/// * `1` otherwise.
///
/// The NUL character (`'\0'`) is treated as width `0` (it is conventionally a
/// no-op terminator rather than a visible control glyph); all other C0/C1
/// control characters and the DEL character yield `-1`.
///
/// # Examples
///
/// ```
/// use nyx_wcwidth::char_width;
///
/// assert_eq!(char_width('a'), 1);
/// assert_eq!(char_width('한'), 2);   // Hangul syllable
/// assert_eq!(char_width('\u{200B}'), 0); // zero-width space
/// assert_eq!(char_width('\t'), -1);  // control character
/// assert_eq!(char_width('\0'), 0);   // NUL is treated as zero-width
/// ```
pub fn char_width(c: char) -> i32 {
    let cp = c as u32;

    // NUL is conventionally a string terminator; treat as zero-width.
    if cp == 0 {
        return 0;
    }

    // C0 control characters (excluding NUL handled above), DEL, and C1
    // control characters are not printable.
    if cp < 0x20 || (0x7F..0xA0).contains(&cp) {
        return -1;
    }

    // Zero-width and combining marks.
    if in_table(cp, ZERO_WIDTH) {
        return 0;
    }

    // Wide / fullwidth ranges.
    if in_table(cp, WIDE) {
        return 2;
    }

    1
}

/// Total display width of a string, in terminal cells.
///
/// Each character is measured with [`char_width`]; control characters (those
/// with a negative width) contribute `0` rather than reducing the total, so the
/// result is always a clean cell count.
///
/// # Examples
///
/// ```
/// use nyx_wcwidth::str_width;
///
/// assert_eq!(str_width("hello"), 5);
/// assert_eq!(str_width("日本語"), 6);          // 3 wide chars
/// assert_eq!(str_width("a\tb"), 2);            // tab counts as 0
/// assert_eq!(str_width(""), 0);
/// ```
pub fn str_width(s: &str) -> usize {
    let mut total = 0usize;
    for c in s.chars() {
        let w = char_width(c);
        if w > 0 {
            total += w as usize;
        }
    }
    total
}

/// Borrow the longest prefix of `s` whose display width does not exceed
/// `max_width`.
///
/// The returned slice always ends on a `char` boundary, and a wide character is
/// only included if it fits entirely within the budget (it is never split into
/// half a cell). If the whole string fits, the whole string is returned.
///
/// # Examples
///
/// ```
/// use nyx_wcwidth::truncate;
///
/// assert_eq!(truncate("hello", 3), "hel");
/// assert_eq!(truncate("hello", 10), "hello");
/// assert_eq!(truncate("世界", 3), "世");   // second wide char would overflow
/// assert_eq!(truncate("世界", 0), "");
/// ```
pub fn truncate(s: &str, max_width: usize) -> &str {
    let mut used = 0usize;
    let mut end = 0usize;
    for (idx, c) in s.char_indices() {
        let w = char_width(c);
        let add = if w > 0 { w as usize } else { 0 };
        if used + add > max_width {
            break;
        }
        used += add;
        end = idx + c.len_utf8();
    }
    &s[..end]
}

/// Owned variant of [`truncate`]: returns the fitting prefix as a new `String`.
///
/// # Examples
///
/// ```
/// use nyx_wcwidth::truncate_owned;
///
/// assert_eq!(truncate_owned("hello", 3), "hel".to_string());
/// assert_eq!(truncate_owned("日本語", 4), "日本".to_string());
/// ```
pub fn truncate_owned(s: &str, max_width: usize) -> String {
    truncate(s, max_width).to_string()
}

/// Returns `true` if `cp` falls inside one of the sorted, non-overlapping
/// inclusive ranges in `table`, using binary search.
fn in_table(cp: u32, table: &[(u32, u32)]) -> bool {
    let mut lo = 0usize;
    let mut hi = table.len();
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let (start, end) = table[mid];
        if cp < start {
            hi = mid;
        } else if cp > end {
            lo = mid + 1;
        } else {
            return true;
        }
    }
    false
}

/// Inclusive ranges of zero-width code points: combining marks (general
/// categories Mn/Me) plus a handful of explicit zero-width format characters.
/// Sorted ascending and non-overlapping for binary search.
const ZERO_WIDTH: &[(u32, u32)] = &[
    (0x0300, 0x036F), // Combining Diacritical Marks
    (0x0483, 0x0489), // Cyrillic combining marks
    (0x0591, 0x05BD), // Hebrew combining marks
    (0x05BF, 0x05BF),
    (0x05C1, 0x05C2),
    (0x05C4, 0x05C5),
    (0x05C7, 0x05C7),
    (0x0610, 0x061A), // Arabic combining marks
    (0x064B, 0x065F),
    (0x0670, 0x0670),
    (0x06D6, 0x06DC),
    (0x06DF, 0x06E4),
    (0x06E7, 0x06E8),
    (0x06EA, 0x06ED),
    (0x0711, 0x0711), // Syriac
    (0x0730, 0x074A),
    (0x07A6, 0x07B0), // Thaana
    (0x07EB, 0x07F3), // NKo
    (0x0816, 0x0819), // Samaritan
    (0x081B, 0x0823),
    (0x0825, 0x0827),
    (0x0829, 0x082D),
    (0x0859, 0x085B), // Mandaic
    (0x0900, 0x0902), // Devanagari combining
    (0x093A, 0x093A),
    (0x093C, 0x093C),
    (0x0941, 0x0948),
    (0x094D, 0x094D),
    (0x0951, 0x0957),
    (0x0962, 0x0963),
    (0x0E31, 0x0E31), // Thai
    (0x0E34, 0x0E3A),
    (0x0E47, 0x0E4E),
    (0x0EB1, 0x0EB1), // Lao
    (0x0EB4, 0x0EB9),
    (0x0EBB, 0x0EBC),
    (0x0EC8, 0x0ECD),
    (0x1AB0, 0x1AFF), // Combining Diacritical Marks Extended
    (0x1DC0, 0x1DFF), // Combining Diacritical Marks Supplement
    (0x200B, 0x200F), // zero-width space, ZWNJ, ZWJ, LRM, RLM
    (0x202A, 0x202E), // bidi embedding/override controls
    (0x2060, 0x2064), // word joiner and invisible operators
    (0x20D0, 0x20FF), // Combining Diacritical Marks for Symbols
    (0xFE00, 0xFE0F), // variation selectors
    (0xFE20, 0xFE2F), // Combining Half Marks
    (0xFEFF, 0xFEFF), // zero-width no-break space (BOM)
    (0x1D165, 0x1D169), // Musical symbol combining marks
    (0x1D16D, 0x1D172),
    (0x1D17B, 0x1D182),
    (0x1D185, 0x1D18B),
    (0x1D1AA, 0x1D1AD),
    (0xE0100, 0xE01EF), // variation selectors supplement
];

/// Inclusive ranges of wide / fullwidth code points (East-Asian Width "W" and
/// "F"). Covers CJK ideographs, Hangul, Kana, fullwidth forms and wide
/// punctuation. Sorted ascending and non-overlapping for binary search.
const WIDE: &[(u32, u32)] = &[
    (0x1100, 0x115F), // Hangul Jamo (leading consonants)
    (0x231A, 0x231B), // watch / hourglass
    (0x2329, 0x232A), // angle brackets
    (0x23E9, 0x23EC), // media control symbols
    (0x23F0, 0x23F0),
    (0x23F3, 0x23F3),
    (0x25FD, 0x25FE),
    (0x2614, 0x2615),
    (0x2648, 0x2653), // zodiac
    (0x267F, 0x267F),
    (0x2693, 0x2693),
    (0x26A1, 0x26A1),
    (0x26AA, 0x26AB),
    (0x26BD, 0x26BE),
    (0x26C4, 0x26C5),
    (0x26CE, 0x26CE),
    (0x26D4, 0x26D4),
    (0x26EA, 0x26EA),
    (0x26F2, 0x26F3),
    (0x26F5, 0x26F5),
    (0x26FA, 0x26FA),
    (0x26FD, 0x26FD),
    (0x2705, 0x2705),
    (0x270A, 0x270B),
    (0x2728, 0x2728),
    (0x274C, 0x274C),
    (0x274E, 0x274E),
    (0x2753, 0x2755),
    (0x2757, 0x2757),
    (0x2795, 0x2797),
    (0x27B0, 0x27B0),
    (0x27BF, 0x27BF),
    (0x2B1B, 0x2B1C),
    (0x2B50, 0x2B50),
    (0x2B55, 0x2B55),
    (0x2E80, 0x2E99), // CJK Radicals Supplement
    (0x2E9B, 0x2EF3),
    (0x2F00, 0x2FD5), // Kangxi Radicals
    (0x2FF0, 0x2FFB), // Ideographic Description Characters
    (0x3000, 0x303E), // CJK Symbols and Punctuation (incl. ideographic space)
    (0x3041, 0x3096), // Hiragana
    (0x3099, 0x30FF), // combining sound marks + Katakana
    (0x3105, 0x312F), // Bopomofo
    (0x3131, 0x318E), // Hangul Compatibility Jamo
    (0x3190, 0x31E3), // Kanbun, Bopomofo Extended
    (0x31F0, 0x321E), // Katakana Phonetic Extensions, enclosed CJK
    (0x3220, 0x3247),
    (0x3250, 0x4DBF), // enclosed CJK + CJK Ext A
    (0x4E00, 0x9FFF), // CJK Unified Ideographs
    (0xA000, 0xA4CF), // Yi Syllables / Radicals
    (0xA960, 0xA97F), // Hangul Jamo Extended-A
    (0xAC00, 0xD7A3), // Hangul Syllables
    (0xF900, 0xFAFF), // CJK Compatibility Ideographs
    (0xFE10, 0xFE19), // Vertical forms
    (0xFE30, 0xFE52), // CJK Compatibility Forms / small form variants
    (0xFE54, 0xFE66),
    (0xFE68, 0xFE6B),
    (0xFF01, 0xFF60), // Fullwidth Forms
    (0xFFE0, 0xFFE6), // Fullwidth signs
    (0x16FE0, 0x16FE4), // Tangut/Khitan markers
    (0x17000, 0x18AFF), // Tangut, Nushu, Khitan
    (0x1B000, 0x1B2FF), // Kana supplement / extended
    (0x1F004, 0x1F004), // mahjong red dragon
    (0x1F0CF, 0x1F0CF), // playing card black joker
    (0x1F18E, 0x1F18E),
    (0x1F191, 0x1F19A),
    (0x1F200, 0x1F202),
    (0x1F210, 0x1F23B),
    (0x1F240, 0x1F248),
    (0x1F250, 0x1F251),
    (0x1F300, 0x1F320), // emoji (Misc Symbols and Pictographs)
    (0x1F32D, 0x1F335),
    (0x1F337, 0x1F37C),
    (0x1F37E, 0x1F393),
    (0x1F3A0, 0x1F3CA),
    (0x1F3CF, 0x1F3D3),
    (0x1F3E0, 0x1F3F0),
    (0x1F3F4, 0x1F3F4),
    (0x1F3F8, 0x1F43E),
    (0x1F440, 0x1F440),
    (0x1F442, 0x1F4FC),
    (0x1F4FF, 0x1F53D),
    (0x1F54B, 0x1F54E),
    (0x1F550, 0x1F567),
    (0x1F57A, 0x1F57A),
    (0x1F595, 0x1F596),
    (0x1F5A4, 0x1F5A4),
    (0x1F5FB, 0x1F64F), // emoticons
    (0x1F680, 0x1F6C5), // transport and map symbols
    (0x1F6CC, 0x1F6CC),
    (0x1F6D0, 0x1F6D2),
    (0x1F6EB, 0x1F6EC),
    (0x1F6F4, 0x1F6F9),
    (0x1F910, 0x1F93E), // supplemental symbols and pictographs
    (0x1F940, 0x1F970),
    (0x1F973, 0x1F976),
    (0x1F97A, 0x1F97A),
    (0x1F97C, 0x1F9A2),
    (0x1F9B0, 0x1F9B9),
    (0x1F9C0, 0x1F9C2),
    (0x1F9D0, 0x1F9FF),
    (0x20000, 0x2FFFD), // CJK Unified Ideographs Extension B..F
    (0x30000, 0x3FFFD),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_is_single_width() {
        assert_eq!(char_width('A'), 1);
        assert_eq!(char_width('z'), 1);
        assert_eq!(char_width('0'), 1);
        assert_eq!(char_width(' '), 1);
        assert_eq!(char_width('~'), 1);
    }

    #[test]
    fn control_chars_are_negative() {
        assert_eq!(char_width('\t'), -1);
        assert_eq!(char_width('\n'), -1);
        assert_eq!(char_width('\r'), -1);
        assert_eq!(char_width('\u{7F}'), -1); // DEL
        assert_eq!(char_width('\u{85}'), -1); // C1 control (NEL)
    }

    #[test]
    fn nul_is_zero_width() {
        assert_eq!(char_width('\0'), 0);
    }

    #[test]
    fn wide_cjk_and_friends() {
        assert_eq!(char_width('世'), 2); // CJK Unified
        assert_eq!(char_width('界'), 2);
        assert_eq!(char_width('한'), 2); // Hangul syllable
        assert_eq!(char_width('あ'), 2); // Hiragana
        assert_eq!(char_width('ア'), 2); // Katakana
        assert_eq!(char_width('！'), 2); // fullwidth exclamation
        assert_eq!(char_width('　'), 2); // ideographic space
        assert_eq!(char_width('、'), 2); // wide punctuation (ideographic comma)
    }

    #[test]
    fn wide_supplementary_plane() {
        assert_eq!(char_width('\u{20000}'), 2); // CJK Ext B
        assert_eq!(char_width('😀'), 2); // emoji (U+1F600)
    }

    #[test]
    fn combining_and_zero_width_are_zero() {
        assert_eq!(char_width('\u{0301}'), 0); // combining acute
        assert_eq!(char_width('\u{200B}'), 0); // zero-width space
        assert_eq!(char_width('\u{FEFF}'), 0); // BOM
        assert_eq!(char_width('\u{0E31}'), 0); // Thai combining vowel
        assert_eq!(char_width('\u{E0100}'), 0); // variation selector supplement
    }

    #[test]
    fn narrow_non_ascii_is_single_width() {
        assert_eq!(char_width('é'), 1); // precomposed Latin
        assert_eq!(char_width('Ω'), 1); // Greek
        assert_eq!(char_width('Я'), 1); // Cyrillic
    }

    #[test]
    fn str_width_sums_correctly() {
        assert_eq!(str_width(""), 0);
        assert_eq!(str_width("hello"), 5);
        assert_eq!(str_width("日本語"), 6);
        assert_eq!(str_width("a世b"), 4);
    }

    #[test]
    fn str_width_treats_controls_and_combining_as_zero() {
        assert_eq!(str_width("a\tb"), 2); // tab counts as 0
        assert_eq!(str_width("e\u{0301}"), 1); // base + combining accent
        assert_eq!(str_width("\u{200B}\u{200B}"), 0);
    }

    #[test]
    fn truncate_ascii_boundary() {
        assert_eq!(truncate("hello", 3), "hel");
        assert_eq!(truncate("hello", 0), "");
        assert_eq!(truncate("hello", 5), "hello");
        assert_eq!(truncate("hello", 100), "hello");
    }

    #[test]
    fn truncate_does_not_split_wide_chars() {
        // "世" is 2 cells; a budget of 3 keeps one wide char only.
        assert_eq!(truncate("世界", 3), "世");
        assert_eq!(truncate("世界", 4), "世界");
        assert_eq!(truncate("世界", 1), ""); // can't fit half of a wide char
        assert_eq!(truncate("a世b", 1), "a");
        assert_eq!(truncate("a世b", 3), "a世");
    }

    #[test]
    fn truncate_keeps_trailing_zero_width() {
        // Combining marks have width 0 and should be retained when the base fits.
        assert_eq!(truncate("e\u{0301}llo", 1), "e\u{0301}");
        assert_eq!(str_width(truncate("e\u{0301}llo", 1)), 1);
    }

    #[test]
    fn truncate_owned_matches_borrowed() {
        assert_eq!(truncate_owned("日本語", 4), "日本".to_string());
        assert_eq!(truncate_owned("hello", 3), "hel".to_string());
        assert_eq!(truncate_owned("", 5), String::new());
    }

    #[test]
    fn truncate_never_exceeds_budget() {
        let samples = ["hello world", "日本語のテスト", "a世b界c", "😀😀😀", ""];
        for s in samples {
            for budget in 0..12 {
                let t = truncate(s, budget);
                assert!(str_width(t) <= budget, "{:?} budget {}", t, budget);
                // The result is always a valid prefix.
                assert!(s.starts_with(t));
            }
        }
    }

    #[test]
    fn binary_search_table_is_sorted_and_disjoint() {
        for table in [ZERO_WIDTH, WIDE] {
            for w in table.windows(2) {
                assert!(w[0].0 <= w[0].1, "range start>end: {:?}", w[0]);
                assert!(w[0].1 < w[1].0, "tables must be sorted & disjoint: {:?}", w);
            }
        }
    }
}

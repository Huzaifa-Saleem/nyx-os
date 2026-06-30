//! `nyx-ansi` — a tiny, dependency-free builder for ANSI escape sequences.
//!
//! This crate complements a terminal renderer by *producing* the escape
//! strings used to colour and style text, move the cursor, and clear regions
//! of the screen. It also provides [`strip`] to remove ANSI sequences from a
//! string. Everything is pure: no wall-clock, no randomness, no I/O.
//!
//! # Example
//!
//! ```
//! use nyx_ansi::{Style, Color};
//!
//! // Build a bold red-on-black label and paint some text with it.
//! let style = Style::new().fg(Color::Red).bg(Color::Black).bold();
//! let painted = style.paint("ERROR");
//!
//! // The painted text is wrapped in an SGR sequence and a reset.
//! assert!(painted.starts_with("\u{1b}["));
//! assert!(painted.ends_with("\u{1b}[0m"));
//! assert!(painted.contains("ERROR"));
//!
//! // Stripping the sequences recovers the original text.
//! assert_eq!(nyx_ansi::strip(&painted), "ERROR");
//! ```
#![forbid(unsafe_code)]

use std::fmt::Write as _;

/// The escape character (`ESC`, `0x1b`) that begins every ANSI sequence.
pub const ESC: char = '\u{1b}';

/// A colour usable as a foreground or background.
///
/// Covers the 16 standard ANSI colours (8 normal + 8 bright), 24-bit
/// truecolour via [`Color::Rgb`], and the 256-colour palette via
/// [`Color::Indexed`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Color {
    /// ANSI colour 0.
    Black,
    /// ANSI colour 1.
    Red,
    /// ANSI colour 2.
    Green,
    /// ANSI colour 3.
    Yellow,
    /// ANSI colour 4.
    Blue,
    /// ANSI colour 5.
    Magenta,
    /// ANSI colour 6.
    Cyan,
    /// ANSI colour 7.
    White,
    /// ANSI colour 8 (bright black / grey).
    BrightBlack,
    /// ANSI colour 9.
    BrightRed,
    /// ANSI colour 10.
    BrightGreen,
    /// ANSI colour 11.
    BrightYellow,
    /// ANSI colour 12.
    BrightBlue,
    /// ANSI colour 13.
    BrightMagenta,
    /// ANSI colour 14.
    BrightCyan,
    /// ANSI colour 15.
    BrightWhite,
    /// 24-bit truecolour with explicit red, green and blue channels.
    Rgb(u8, u8, u8),
    /// A colour from the 256-colour palette, by index.
    Indexed(u8),
}

impl Color {
    /// Appends the SGR parameters for this colour as a foreground to `out`.
    ///
    /// For the 16 base colours this is a single parameter (`30`–`37`,
    /// `90`–`97`). For [`Color::Rgb`] and [`Color::Indexed`] it expands to
    /// the extended `38;...` form.
    fn write_fg(self, out: &mut String) {
        match self {
            Color::Black => out.push_str("30"),
            Color::Red => out.push_str("31"),
            Color::Green => out.push_str("32"),
            Color::Yellow => out.push_str("33"),
            Color::Blue => out.push_str("34"),
            Color::Magenta => out.push_str("35"),
            Color::Cyan => out.push_str("36"),
            Color::White => out.push_str("37"),
            Color::BrightBlack => out.push_str("90"),
            Color::BrightRed => out.push_str("91"),
            Color::BrightGreen => out.push_str("92"),
            Color::BrightYellow => out.push_str("93"),
            Color::BrightBlue => out.push_str("94"),
            Color::BrightMagenta => out.push_str("95"),
            Color::BrightCyan => out.push_str("96"),
            Color::BrightWhite => out.push_str("97"),
            Color::Rgb(r, g, b) => {
                // `write!` to a String is infallible; ignore the Result.
                let _ = write!(out, "38;2;{r};{g};{b}");
            }
            Color::Indexed(i) => {
                let _ = write!(out, "38;5;{i}");
            }
        }
    }

    /// Appends the SGR parameters for this colour as a background to `out`.
    ///
    /// Backgrounds use `40`–`47`, `100`–`107`, or the extended `48;...` form.
    fn write_bg(self, out: &mut String) {
        match self {
            Color::Black => out.push_str("40"),
            Color::Red => out.push_str("41"),
            Color::Green => out.push_str("42"),
            Color::Yellow => out.push_str("43"),
            Color::Blue => out.push_str("44"),
            Color::Magenta => out.push_str("45"),
            Color::Cyan => out.push_str("46"),
            Color::White => out.push_str("47"),
            Color::BrightBlack => out.push_str("100"),
            Color::BrightRed => out.push_str("101"),
            Color::BrightGreen => out.push_str("102"),
            Color::BrightYellow => out.push_str("103"),
            Color::BrightBlue => out.push_str("104"),
            Color::BrightMagenta => out.push_str("105"),
            Color::BrightCyan => out.push_str("106"),
            Color::BrightWhite => out.push_str("107"),
            Color::Rgb(r, g, b) => {
                let _ = write!(out, "48;2;{r};{g};{b}");
            }
            Color::Indexed(i) => {
                let _ = write!(out, "48;5;{i}");
            }
        }
    }
}

/// A text style built from a foreground/background colour and a set of
/// attributes (bold, underline, etc.).
///
/// `Style` is an immutable builder: each method returns a new `Style`, so
/// calls chain cleanly. Use [`Style::paint`] to wrap text, or
/// [`Style::sgr`] to obtain the raw escape sequence.
///
/// # Example
///
/// ```
/// use nyx_ansi::{Style, Color};
///
/// let s = Style::new().fg(Color::Green).underline();
/// assert_eq!(s.paint("ok"), "\u{1b}[4;32mok\u{1b}[0m");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Style {
    fg: Option<Color>,
    bg: Option<Color>,
    bold: bool,
    dim: bool,
    italic: bool,
    underline: bool,
    reverse: bool,
}

impl Style {
    /// Creates an empty style with no colours and no attributes.
    pub const fn new() -> Self {
        Style {
            fg: None,
            bg: None,
            bold: false,
            dim: false,
            italic: false,
            underline: false,
            reverse: false,
        }
    }

    /// Sets the foreground colour.
    pub const fn fg(mut self, color: Color) -> Self {
        self.fg = Some(color);
        self
    }

    /// Sets the background colour.
    pub const fn bg(mut self, color: Color) -> Self {
        self.bg = Some(color);
        self
    }

    /// Enables the bold attribute (SGR `1`).
    pub const fn bold(mut self) -> Self {
        self.bold = true;
        self
    }

    /// Enables the dim / faint attribute (SGR `2`).
    pub const fn dim(mut self) -> Self {
        self.dim = true;
        self
    }

    /// Enables the italic attribute (SGR `3`).
    pub const fn italic(mut self) -> Self {
        self.italic = true;
        self
    }

    /// Enables the underline attribute (SGR `4`).
    pub const fn underline(mut self) -> Self {
        self.underline = true;
        self
    }

    /// Enables the reverse-video attribute (SGR `7`).
    pub const fn reverse(mut self) -> Self {
        self.reverse = true;
        self
    }

    /// Returns `true` if this style has no colours and no attributes set,
    /// in which case it would produce no visible effect.
    pub const fn is_empty(&self) -> bool {
        self.fg.is_none()
            && self.bg.is_none()
            && !self.bold
            && !self.dim
            && !self.italic
            && !self.underline
            && !self.reverse
    }

    /// Returns the SGR (Select Graphic Rendition) escape sequence for this
    /// style, e.g. `"\u{1b}[1;31m"`.
    ///
    /// An empty style yields an empty string (no sequence is emitted).
    /// Attribute parameters are written in a stable order so the output is
    /// deterministic.
    pub fn sgr(&self) -> String {
        if self.is_empty() {
            return String::new();
        }

        let mut params: Vec<String> = Vec::new();
        if self.bold {
            params.push("1".to_string());
        }
        if self.dim {
            params.push("2".to_string());
        }
        if self.italic {
            params.push("3".to_string());
        }
        if self.underline {
            params.push("4".to_string());
        }
        if self.reverse {
            params.push("7".to_string());
        }
        if let Some(c) = self.fg {
            let mut p = String::new();
            c.write_fg(&mut p);
            params.push(p);
        }
        if let Some(c) = self.bg {
            let mut p = String::new();
            c.write_bg(&mut p);
            params.push(p);
        }

        format!("{ESC}[{}m", params.join(";"))
    }

    /// Wraps `text` in this style's SGR sequence followed by a reset.
    ///
    /// If the style is empty, `text` is returned unchanged (no escapes are
    /// added). Otherwise the result is `<sgr><text><reset>`.
    pub fn paint(&self, text: &str) -> String {
        if self.is_empty() {
            return text.to_string();
        }
        format!("{}{text}{}", self.sgr(), reset())
    }
}

/// Returns the SGR reset sequence (`"\u{1b}[0m"`), which clears all
/// attributes and colours.
pub fn reset() -> String {
    format!("{ESC}[0m")
}

/// Returns the escape sequence that moves the cursor to `row`, `col`.
///
/// Coordinates are 1-based, matching the ANSI/VT100 convention (the
/// top-left cell is `(1, 1)`). A `0` is treated by terminals as `1`.
///
/// ```
/// assert_eq!(nyx_ansi::move_to(3, 5), "\u{1b}[3;5H");
/// ```
pub fn move_to(row: u16, col: u16) -> String {
    format!("{ESC}[{row};{col}H")
}

/// Returns the escape sequence that clears the entire screen
/// (`ESC [ 2 J`). It does not move the cursor.
pub fn clear_screen() -> String {
    format!("{ESC}[2J")
}

/// Returns the escape sequence that clears the entire current line
/// (`ESC [ 2 K`). It does not move the cursor.
pub fn clear_line() -> String {
    format!("{ESC}[2K")
}

/// Removes ANSI escape sequences from `s`, returning the plain text.
///
/// This recognises CSI sequences (`ESC [` … final byte in `@`–`~`) and the
/// common two-byte escapes (`ESC` followed by a single byte). A lone or
/// unterminated `ESC` at the end of the string is dropped.
///
/// ```
/// let styled = "\u{1b}[1;31mhi\u{1b}[0m";
/// assert_eq!(nyx_ansi::strip(styled), "hi");
/// ```
pub fn strip(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();

    while let Some(c) = chars.next() {
        if c != ESC {
            out.push(c);
            continue;
        }

        // We hit ESC. Look at what follows to decide the sequence kind.
        match chars.peek() {
            Some('[') => {
                // CSI sequence: consume '[', then parameter/intermediate
                // bytes, until a final byte in the range '@'..='~'.
                chars.next();
                for fc in chars.by_ref() {
                    if ('\u{40}'..='\u{7e}').contains(&fc) {
                        break;
                    }
                }
            }
            Some(']') => {
                // OSC sequence: terminated by BEL (0x07) or ST (ESC \).
                chars.next();
                while let Some(&fc) = chars.peek() {
                    if fc == '\u{07}' {
                        chars.next();
                        break;
                    }
                    if fc == ESC {
                        chars.next();
                        // An ST is ESC '\'; consume the backslash if present.
                        if chars.peek() == Some(&'\\') {
                            chars.next();
                        }
                        break;
                    }
                    chars.next();
                }
            }
            Some(_) => {
                // Generic two-byte escape: drop ESC and the following byte.
                chars.next();
            }
            None => {
                // Trailing lone ESC: drop it.
            }
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_style_paints_unchanged() {
        let s = Style::new();
        assert!(s.is_empty());
        assert_eq!(s.sgr(), "");
        assert_eq!(s.paint("plain"), "plain");
    }

    #[test]
    fn single_fg_color() {
        let s = Style::new().fg(Color::Red);
        assert_eq!(s.sgr(), "\u{1b}[31m");
        assert_eq!(s.paint("x"), "\u{1b}[31mx\u{1b}[0m");
    }

    #[test]
    fn bright_and_background_colors() {
        let s = Style::new().fg(Color::BrightCyan).bg(Color::Black);
        assert_eq!(s.sgr(), "\u{1b}[96;40m");
    }

    #[test]
    fn attribute_order_is_stable() {
        // Attributes always come out bold;dim;italic;underline;reverse then
        // fg then bg, regardless of the order they were set.
        let s = Style::new()
            .reverse()
            .underline()
            .italic()
            .dim()
            .bold()
            .bg(Color::Blue)
            .fg(Color::Yellow);
        assert_eq!(s.sgr(), "\u{1b}[1;2;3;4;7;33;44m");
    }

    #[test]
    fn rgb_and_indexed_colors() {
        let fg = Style::new().fg(Color::Rgb(10, 20, 30));
        assert_eq!(fg.sgr(), "\u{1b}[38;2;10;20;30m");

        let bg = Style::new().bg(Color::Indexed(200));
        assert_eq!(bg.sgr(), "\u{1b}[48;5;200m");
    }

    #[test]
    fn cursor_and_clear_helpers() {
        assert_eq!(move_to(1, 1), "\u{1b}[1;1H");
        assert_eq!(move_to(12, 80), "\u{1b}[12;80H");
        assert_eq!(clear_screen(), "\u{1b}[2J");
        assert_eq!(clear_line(), "\u{1b}[2K");
        assert_eq!(reset(), "\u{1b}[0m");
    }

    #[test]
    fn strip_removes_sgr_sequences() {
        let styled = Style::new()
            .fg(Color::Green)
            .bold()
            .paint("hello world");
        assert_eq!(strip(&styled), "hello world");
    }

    #[test]
    fn strip_handles_cursor_and_clear_and_truecolor() {
        let mut buf = String::new();
        buf.push_str(&move_to(2, 3));
        buf.push_str(&clear_line());
        buf.push_str(&Style::new().fg(Color::Rgb(1, 2, 3)).paint("A"));
        buf.push_str(&clear_screen());
        buf.push('B');
        assert_eq!(strip(&buf), "AB");
    }

    #[test]
    fn strip_drops_trailing_and_lone_escapes() {
        assert_eq!(strip("ab\u{1b}"), "ab");
        assert_eq!(strip("\u{1b}[31m"), "");
        // Generic two-byte escape (ESC c = reset terminal) is dropped.
        assert_eq!(strip("x\u{1b}cy"), "xy");
    }

    #[test]
    fn strip_handles_osc_sequences() {
        // OSC: set window title, terminated by BEL.
        let osc = "\u{1b}]0;title\u{07}body";
        assert_eq!(strip(osc), "body");
        // OSC terminated by ST (ESC \).
        let osc_st = "\u{1b}]0;t\u{1b}\\rest";
        assert_eq!(strip(osc_st), "rest");
    }

    #[test]
    fn strip_leaves_plain_text_untouched() {
        let plain = "no escapes here 123 []{}";
        assert_eq!(strip(plain), plain);
    }

    #[test]
    fn style_is_clone_eq_and_debug() {
        let a = Style::new().fg(Color::Red).bold();
        let b = a;
        assert_eq!(a, b);
        assert_ne!(a, Style::new());
        // Debug formatting should not panic and should mention the type.
        let dbg = format!("{a:?}");
        assert!(dbg.contains("Style"));
    }
}

//! Minimal terminal / ANSI model for Nyx OS — the core of a terminal emulator.
//!
//! This crate is dependency-free, pure, and deterministic: feeding the same
//! bytes always produces the same grid. There is no wall-clock access and no
//! randomness anywhere in the library logic.
//!
//! The pieces fit together like this:
//!
//! - [`Color`] — the 16 ANSI named colors plus [`Color::Default`].
//! - [`CellStyle`] — foreground/background color plus `bold`, `underline`, and
//!   `reverse` attributes.
//! - [`Cell`] — a single character together with its [`CellStyle`].
//! - [`Grid`] — a fixed `rows × cols` matrix of [`Cell`]s with a cursor.
//! - [`Parser`] — feeds a `&str`/byte stream into a [`Grid`], interpreting a
//!   useful subset of ANSI/CSI: printable text with line wrap, `\n`, `\r`,
//!   `\t`, backspace, SGR styling, cursor motion, and erase commands. Unknown
//!   sequences are ignored gracefully and never panic.
//!
//! # Example
//!
//! ```
//! use nyx_term::{Color, Parser};
//!
//! // A 3-row, 10-column terminal.
//! let mut parser = Parser::new(3, 10);
//!
//! // Print bold red "Hi", then move to row 2 and print "ok".
//! parser.feed_str("\x1b[1;31mHi\x1b[0m\r\nok");
//!
//! let grid = parser.grid();
//! assert_eq!(grid.line_text(0).trim_end(), "Hi");
//! assert_eq!(grid.line_text(1).trim_end(), "ok");
//!
//! // The 'H' kept its bold red style; the SGR reset cleared it before "ok".
//! let h = grid.cell(0, 0).unwrap();
//! assert_eq!(h.ch, 'H');
//! assert!(h.style.bold);
//! assert_eq!(h.style.fg, Color::Red);
//! ```

#![forbid(unsafe_code)]

/// One of the sixteen ANSI named colors, or the terminal's default.
///
/// The eight "bright" variants correspond to the SGR codes produced when the
/// bold attribute is combined with the basic palette by many terminals; here
/// they are modelled as distinct colors so callers can render them faithfully.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Color {
    /// The terminal default foreground/background color.
    #[default]
    Default,
    /// ANSI black (SGR 30 / 40).
    Black,
    /// ANSI red (SGR 31 / 41).
    Red,
    /// ANSI green (SGR 32 / 42).
    Green,
    /// ANSI yellow (SGR 33 / 43).
    Yellow,
    /// ANSI blue (SGR 34 / 44).
    Blue,
    /// ANSI magenta (SGR 35 / 45).
    Magenta,
    /// ANSI cyan (SGR 36 / 46).
    Cyan,
    /// ANSI white / light gray (SGR 37 / 47).
    White,
    /// Bright black / dark gray (SGR 90 / 100).
    BrightBlack,
    /// Bright red (SGR 91 / 101).
    BrightRed,
    /// Bright green (SGR 92 / 102).
    BrightGreen,
    /// Bright yellow (SGR 93 / 103).
    BrightYellow,
    /// Bright blue (SGR 94 / 104).
    BrightBlue,
    /// Bright magenta (SGR 95 / 105).
    BrightMagenta,
    /// Bright cyan (SGR 96 / 106).
    BrightCyan,
    /// Bright white (SGR 97 / 107).
    BrightWhite,
}

impl Color {
    /// Map an SGR foreground code (`30`–`37` or `90`–`97`) to a [`Color`].
    ///
    /// Returns `None` if the code is not a foreground color code.
    fn from_fg_code(code: u16) -> Option<Color> {
        match code {
            30 => Some(Color::Black),
            31 => Some(Color::Red),
            32 => Some(Color::Green),
            33 => Some(Color::Yellow),
            34 => Some(Color::Blue),
            35 => Some(Color::Magenta),
            36 => Some(Color::Cyan),
            37 => Some(Color::White),
            90 => Some(Color::BrightBlack),
            91 => Some(Color::BrightRed),
            92 => Some(Color::BrightGreen),
            93 => Some(Color::BrightYellow),
            94 => Some(Color::BrightBlue),
            95 => Some(Color::BrightMagenta),
            96 => Some(Color::BrightCyan),
            97 => Some(Color::BrightWhite),
            _ => None,
        }
    }

    /// Map an SGR background code (`40`–`47` or `100`–`107`) to a [`Color`].
    ///
    /// Returns `None` if the code is not a background color code.
    fn from_bg_code(code: u16) -> Option<Color> {
        match code {
            40..=47 => Color::from_fg_code(code - 10),
            100..=107 => Color::from_fg_code(code - 10),
            _ => None,
        }
    }
}

/// The visual style applied to a [`Cell`]: colors plus boolean attributes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CellStyle {
    /// Foreground (text) color.
    pub fg: Color,
    /// Background color.
    pub bg: Color,
    /// Whether the bold/bright attribute is set.
    pub bold: bool,
    /// Whether the underline attribute is set.
    pub underline: bool,
    /// Whether foreground and background should be swapped when rendered.
    pub reverse: bool,
}

impl CellStyle {
    /// Create the default style: default colors, no attributes.
    pub fn new() -> Self {
        CellStyle {
            fg: Color::Default,
            bg: Color::Default,
            bold: false,
            underline: false,
            reverse: false,
        }
    }
}

impl Default for CellStyle {
    fn default() -> Self {
        CellStyle::new()
    }
}

/// A single grid position: a character and the style it is drawn with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    /// The character displayed in this cell (`' '` for an empty cell).
    pub ch: char,
    /// The style applied to this cell.
    pub style: CellStyle,
}

impl Cell {
    /// Create a cell holding `ch` with `style`.
    pub fn new(ch: char, style: CellStyle) -> Self {
        Cell { ch, style }
    }

    /// Create an empty cell: a space with the given `style`.
    pub fn blank(style: CellStyle) -> Self {
        Cell { ch: ' ', style }
    }
}

impl Default for Cell {
    fn default() -> Self {
        Cell::blank(CellStyle::new())
    }
}

/// A `rows × cols` matrix of [`Cell`]s together with a cursor position.
///
/// The cursor uses zero-based `(row, col)` coordinates. The column may equal
/// `cols` momentarily (the "pending wrap" position) after writing into the last
/// column; the next printable character wraps to the next line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grid {
    rows: usize,
    cols: usize,
    cells: Vec<Cell>,
    cursor_row: usize,
    cursor_col: usize,
}

impl Grid {
    /// Create a `rows × cols` grid of blank cells with the cursor at the origin.
    ///
    /// `rows` and `cols` are clamped to a minimum of `1` so the grid is always
    /// usable and indexing never has a zero dimension.
    pub fn new(rows: usize, cols: usize) -> Self {
        let rows = rows.max(1);
        let cols = cols.max(1);
        Grid {
            rows,
            cols,
            cells: vec![Cell::default(); rows * cols],
            cursor_row: 0,
            cursor_col: 0,
        }
    }

    /// Number of rows in the grid.
    pub fn rows(&self) -> usize {
        self.rows
    }

    /// Number of columns in the grid.
    pub fn cols(&self) -> usize {
        self.cols
    }

    /// The current cursor position as `(row, col)`.
    pub fn cursor(&self) -> (usize, usize) {
        (self.cursor_row, self.cursor_col)
    }

    /// Borrow the cell at `(row, col)`, or `None` if out of bounds.
    pub fn cell(&self, row: usize, col: usize) -> Option<&Cell> {
        self.index(row, col).map(|i| &self.cells[i])
    }

    /// Return the text of `row` (all cell characters), or an empty string if
    /// `row` is out of bounds. Trailing blanks are preserved; callers may
    /// `trim_end` if desired.
    pub fn line_text(&self, row: usize) -> String {
        if row >= self.rows {
            return String::new();
        }
        let start = row * self.cols;
        self.cells[start..start + self.cols]
            .iter()
            .map(|c| c.ch)
            .collect()
    }

    /// Compute the flat index for `(row, col)`, or `None` if out of bounds.
    fn index(&self, row: usize, col: usize) -> Option<usize> {
        if row < self.rows && col < self.cols {
            Some(row * self.cols + col)
        } else {
            None
        }
    }

    /// Set the cell at `(row, col)`. Out-of-bounds writes are ignored.
    fn set(&mut self, row: usize, col: usize, cell: Cell) {
        if let Some(i) = self.index(row, col) {
            self.cells[i] = cell;
        }
    }

    /// Move the cursor to `(row, col)`, clamping each coordinate into range.
    ///
    /// `row` is clamped to `0..rows` and `col` to `0..cols`.
    pub fn set_cursor(&mut self, row: usize, col: usize) {
        self.cursor_row = row.min(self.rows - 1);
        self.cursor_col = col.min(self.cols - 1);
    }

    /// Scroll the whole grid up by one line, discarding the top row and adding
    /// a blank row at the bottom (filled with `style`).
    fn scroll_up(&mut self, style: CellStyle) {
        self.cells.drain(0..self.cols);
        self.cells
            .extend(std::iter::repeat_n(Cell::blank(style), self.cols));
    }

    /// Erase the entire screen, filling every cell with a blank of `style`.
    fn erase_screen(&mut self, style: CellStyle) {
        for cell in self.cells.iter_mut() {
            *cell = Cell::blank(style);
        }
    }

    /// Erase from the cursor (inclusive) to the end of its line.
    fn erase_line_to_end(&mut self, style: CellStyle) {
        let row = self.cursor_row;
        let from = self.cursor_col.min(self.cols);
        for col in from..self.cols {
            self.set(row, col, Cell::blank(style));
        }
    }
}

/// Internal state machine phases for [`Parser`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// Normal ground state: bytes are printable text or simple controls.
    Ground,
    /// Just saw `ESC`; awaiting the next byte.
    Escape,
    /// Inside a CSI sequence (`ESC[`); accumulating parameters.
    Csi,
}

/// An incremental ANSI parser that renders a byte/character stream into a
/// [`Grid`].
///
/// The parser is fully deterministic and stateful across calls, so a long
/// stream may be split arbitrarily across [`Parser::feed_str`] /
/// [`Parser::feed_bytes`] / [`Parser::feed_char`] calls (even mid-escape-
/// sequence) and produce the same result.
///
/// Multi-byte UTF-8 inside the printable stream is handled by [`feed_str`] and
/// [`feed_char`]; [`feed_bytes`] treats each byte as a single Latin-1-style
/// `char`, which is the right behaviour for control characters and ASCII.
///
/// [`feed_str`]: Parser::feed_str
/// [`feed_char`]: Parser::feed_char
/// [`feed_bytes`]: Parser::feed_bytes
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parser {
    grid: Grid,
    style: CellStyle,
    state: State,
    /// Accumulated CSI parameter bytes (digits and `;`), without the final
    /// command byte.
    params: String,
}

impl Parser {
    /// Create a parser backed by a fresh `rows × cols` [`Grid`] in the default
    /// style and ground state.
    pub fn new(rows: usize, cols: usize) -> Self {
        Parser {
            grid: Grid::new(rows, cols),
            style: CellStyle::new(),
            state: State::Ground,
            params: String::new(),
        }
    }

    /// Borrow the underlying grid for inspection.
    pub fn grid(&self) -> &Grid {
        &self.grid
    }

    /// The current active style (applied to subsequently printed characters).
    pub fn style(&self) -> CellStyle {
        self.style
    }

    /// Feed a UTF-8 string slice into the parser.
    pub fn feed_str(&mut self, s: &str) {
        for ch in s.chars() {
            self.feed_char(ch);
        }
    }

    /// Feed raw bytes into the parser, treating each byte as a `char`.
    ///
    /// This is appropriate for control bytes and ASCII; for multi-byte UTF-8
    /// text use [`Parser::feed_str`].
    pub fn feed_bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.feed_char(b as char);
        }
    }

    /// Feed a single character into the parser, advancing its state machine.
    pub fn feed_char(&mut self, ch: char) {
        match self.state {
            State::Ground => self.feed_ground(ch),
            State::Escape => self.feed_escape(ch),
            State::Csi => self.feed_csi(ch),
        }
    }

    /// Handle a character in the ground state.
    fn feed_ground(&mut self, ch: char) {
        match ch {
            '\x1b' => {
                self.state = State::Escape;
            }
            '\n' => self.line_feed(),
            '\r' => {
                self.grid.cursor_col = 0;
            }
            '\t' => self.tab(),
            '\x08' => self.backspace(),
            // Other C0 control characters are ignored.
            c if (c as u32) < 0x20 => {}
            c => self.print(c),
        }
    }

    /// Handle the byte immediately following `ESC`.
    fn feed_escape(&mut self, ch: char) {
        match ch {
            '[' => {
                self.params.clear();
                self.state = State::Csi;
            }
            // Any other escape (e.g. `ESC c`, charset selection) is ignored;
            // we return to ground without consuming further bytes specially.
            _ => {
                self.state = State::Ground;
            }
        }
    }

    /// Handle a byte inside a CSI (`ESC[`) sequence.
    fn feed_csi(&mut self, ch: char) {
        match ch {
            // Parameter bytes: digits, separator, and private markers we keep
            // but ultimately ignore.
            '0'..='9' | ';' | '?' | ':' => {
                self.params.push(ch);
            }
            // A final byte in the `@`..`~` range terminates the sequence.
            '\x40'..='\x7e' => {
                self.dispatch_csi(ch);
                self.params.clear();
                self.state = State::Ground;
            }
            // Anything else aborts the sequence gracefully.
            _ => {
                self.params.clear();
                self.state = State::Ground;
            }
        }
    }

    /// Parse the accumulated CSI parameters into a vector of numbers.
    ///
    /// Empty parameters become `default`. Private-marker prefixes (`?`) and
    /// sub-parameters (`:`) are stripped so the numeric command logic stays
    /// simple; unparsable groups also fall back to `default`.
    fn csi_params(&self, default: u16) -> Vec<u16> {
        let cleaned = self.params.replace('?', "");
        if cleaned.is_empty() {
            return vec![default];
        }
        cleaned
            .split(';')
            .map(|part| {
                let head = part.split(':').next().unwrap_or("");
                if head.is_empty() {
                    default
                } else {
                    head.parse::<u16>().unwrap_or(default)
                }
            })
            .collect()
    }

    /// Dispatch a complete CSI sequence by its final command byte.
    fn dispatch_csi(&mut self, command: char) {
        match command {
            'm' => self.apply_sgr(),
            'H' | 'f' => self.cursor_position(),
            'A' => self.cursor_up(),
            'B' => self.cursor_down(),
            'C' => self.cursor_forward(),
            'D' => self.cursor_back(),
            'J' => self.erase_display(),
            'K' => self.erase_line(),
            // Unknown commands are ignored.
            _ => {}
        }
    }

    /// Apply an SGR (`ESC[...m`) sequence to the active style.
    fn apply_sgr(&mut self) {
        let codes = self.csi_params(0);
        for code in codes {
            match code {
                0 => self.style = CellStyle::new(),
                1 => self.style.bold = true,
                4 => self.style.underline = true,
                7 => self.style.reverse = true,
                22 => self.style.bold = false,
                24 => self.style.underline = false,
                27 => self.style.reverse = false,
                39 => self.style.fg = Color::Default,
                49 => self.style.bg = Color::Default,
                _ => {
                    if let Some(c) = Color::from_fg_code(code) {
                        self.style.fg = c;
                    } else if let Some(c) = Color::from_bg_code(code) {
                        self.style.bg = c;
                    }
                    // Unknown SGR codes are ignored.
                }
            }
        }
    }

    /// Handle `CUP` (`ESC[r;cH`): move cursor to a 1-based row/column.
    fn cursor_position(&mut self) {
        let p = self.csi_params(1);
        let row = p.first().copied().unwrap_or(1).max(1) as usize - 1;
        let col = p.get(1).copied().unwrap_or(1).max(1) as usize - 1;
        self.grid.set_cursor(row, col);
    }

    /// Number of cells to move for a cursor-motion command (default `1`).
    fn motion_count(&self) -> usize {
        self.csi_params(1).first().copied().unwrap_or(1).max(1) as usize
    }

    /// Handle `CUU` (`ESC[nA`): move the cursor up `n` rows (clamped).
    fn cursor_up(&mut self) {
        let n = self.motion_count();
        let row = self.grid.cursor_row.saturating_sub(n);
        self.grid.cursor_row = row;
    }

    /// Handle `CUD` (`ESC[nB`): move the cursor down `n` rows (clamped).
    fn cursor_down(&mut self) {
        let n = self.motion_count();
        let row = (self.grid.cursor_row + n).min(self.grid.rows - 1);
        self.grid.cursor_row = row;
    }

    /// Handle `CUF` (`ESC[nC`): move the cursor forward `n` columns (clamped).
    fn cursor_forward(&mut self) {
        let n = self.motion_count();
        let col = (self.grid.cursor_col + n).min(self.grid.cols - 1);
        self.grid.cursor_col = col;
    }

    /// Handle `CUB` (`ESC[nD`): move the cursor back `n` columns (clamped).
    fn cursor_back(&mut self) {
        let n = self.motion_count();
        let col = self.grid.cursor_col.saturating_sub(n);
        self.grid.cursor_col = col;
    }

    /// Handle `ED` (`ESC[2J` and friends): erase parts of the display.
    ///
    /// Only mode `2` (whole screen) is given a full implementation; modes `0`
    /// and `1` clear from/to the cursor across the affected lines. Any mode at
    /// least clears something sensible and never panics.
    fn erase_display(&mut self) {
        let mode = self.csi_params(0).first().copied().unwrap_or(0);
        match mode {
            2 | 3 => self.grid.erase_screen(self.style),
            1 => {
                // Erase from start of screen to cursor (inclusive).
                let (cr, cc) = self.grid.cursor();
                for row in 0..=cr {
                    let last = if row == cr { cc } else { self.grid.cols - 1 };
                    for col in 0..=last.min(self.grid.cols - 1) {
                        self.grid.set(row, col, Cell::blank(self.style));
                    }
                }
            }
            // Mode 0 (default): erase from cursor to end of screen.
            _ => {
                self.grid.erase_line_to_end(self.style);
                let cr = self.grid.cursor_row;
                for row in (cr + 1)..self.grid.rows {
                    for col in 0..self.grid.cols {
                        self.grid.set(row, col, Cell::blank(self.style));
                    }
                }
            }
        }
    }

    /// Handle `EL` (`ESC[K`): erase within the cursor's line.
    fn erase_line(&mut self) {
        let mode = self.csi_params(0).first().copied().unwrap_or(0);
        let row = self.grid.cursor_row;
        match mode {
            1 => {
                for col in 0..=self.grid.cursor_col.min(self.grid.cols - 1) {
                    self.grid.set(row, col, Cell::blank(self.style));
                }
            }
            2 => {
                for col in 0..self.grid.cols {
                    self.grid.set(row, col, Cell::blank(self.style));
                }
            }
            // Mode 0 (default): cursor to end of line.
            _ => self.grid.erase_line_to_end(self.style),
        }
    }

    /// Print a single visible character at the cursor and advance, wrapping to
    /// the next line (scrolling if necessary) when the line is full.
    fn print(&mut self, ch: char) {
        // Resolve a pending wrap: if the cursor sits just past the last column,
        // move to the start of the next line first.
        if self.grid.cursor_col >= self.grid.cols {
            self.grid.cursor_col = 0;
            self.line_feed();
        }
        let (row, col) = (self.grid.cursor_row, self.grid.cursor_col);
        self.grid.set(row, col, Cell::new(ch, self.style));
        self.grid.cursor_col += 1;
        // Defer the actual wrap until the next character (pending-wrap model).
    }

    /// Move the cursor down one line, scrolling the grid when at the bottom.
    fn line_feed(&mut self) {
        if self.grid.cursor_row + 1 >= self.grid.rows {
            self.grid.scroll_up(self.style);
            // Cursor stays on the (now-blank) last row.
            self.grid.cursor_row = self.grid.rows - 1;
        } else {
            self.grid.cursor_row += 1;
        }
    }

    /// Advance the cursor to the next tab stop (every 8 columns), clamped to the
    /// last column.
    fn tab(&mut self) {
        let next = ((self.grid.cursor_col / 8) + 1) * 8;
        self.grid.cursor_col = next.min(self.grid.cols - 1);
    }

    /// Move the cursor back one column, stopping at column zero.
    fn backspace(&mut self) {
        self.grid.cursor_col = self.grid.cursor_col.saturating_sub(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn print_advances_cursor_and_stores_chars() {
        let mut p = Parser::new(2, 10);
        p.feed_str("abc");
        assert_eq!(p.grid().cell(0, 0).unwrap().ch, 'a');
        assert_eq!(p.grid().cell(0, 1).unwrap().ch, 'b');
        assert_eq!(p.grid().cell(0, 2).unwrap().ch, 'c');
        assert_eq!(p.grid().cursor(), (0, 3));
        assert_eq!(p.grid().line_text(0), "abc       ");
    }

    #[test]
    fn newline_and_carriage_return() {
        let mut p = Parser::new(3, 8);
        p.feed_str("hi\r\nyo");
        assert_eq!(p.grid().line_text(0).trim_end(), "hi");
        assert_eq!(p.grid().line_text(1).trim_end(), "yo");
        assert_eq!(p.grid().cursor(), (1, 2));
    }

    #[test]
    fn line_wrap_moves_to_next_row() {
        let mut p = Parser::new(2, 3);
        // Three chars fill row 0, fourth wraps to row 1.
        p.feed_str("abcd");
        assert_eq!(p.grid().line_text(0), "abc");
        assert_eq!(p.grid().cell(1, 0).unwrap().ch, 'd');
        assert_eq!(p.grid().cursor(), (1, 1));
    }

    #[test]
    fn wrap_at_bottom_scrolls() {
        let mut p = Parser::new(2, 2);
        // Fill row 0 ("ab"), row 1 ("cd"), then "e" must scroll.
        p.feed_str("abcde");
        // After scroll, old row 1 becomes row 0.
        assert_eq!(p.grid().line_text(0), "cd");
        assert_eq!(p.grid().cell(1, 0).unwrap().ch, 'e');
    }

    #[test]
    fn tab_and_backspace() {
        let mut p = Parser::new(1, 20);
        p.feed_str("a\tb");
        // 'a' at col 0, tab to col 8, 'b' at col 8.
        assert_eq!(p.grid().cell(0, 0).unwrap().ch, 'a');
        assert_eq!(p.grid().cell(0, 8).unwrap().ch, 'b');
        assert_eq!(p.grid().cursor(), (0, 9));

        let mut p2 = Parser::new(1, 10);
        p2.feed_str("xy\x08z");
        // Backspace moves over 'y'; 'z' overwrites it.
        assert_eq!(p2.grid().cell(0, 1).unwrap().ch, 'z');
        assert_eq!(p2.grid().cursor(), (0, 2));
    }

    #[test]
    fn sgr_sets_and_resets_style() {
        let mut p = Parser::new(1, 10);
        p.feed_str("\x1b[1;4;7;31;42mX\x1b[0mY");
        let x = p.grid().cell(0, 0).unwrap();
        assert!(x.style.bold);
        assert!(x.style.underline);
        assert!(x.style.reverse);
        assert_eq!(x.style.fg, Color::Red);
        assert_eq!(x.style.bg, Color::Green);
        let y = p.grid().cell(0, 1).unwrap();
        assert_eq!(y.style, CellStyle::new());
    }

    #[test]
    fn bright_colors_and_individual_resets() {
        let mut p = Parser::new(1, 10);
        p.feed_str("\x1b[91;102mA");
        let a = p.grid().cell(0, 0).unwrap();
        assert_eq!(a.style.fg, Color::BrightRed);
        assert_eq!(a.style.bg, Color::BrightGreen);
        // Reset just fg and bg individually.
        p.feed_str("\x1b[39;49mB");
        let b = p.grid().cell(0, 1).unwrap();
        assert_eq!(b.style.fg, Color::Default);
        assert_eq!(b.style.bg, Color::Default);
    }

    #[test]
    fn cursor_position_is_one_based() {
        let mut p = Parser::new(5, 5);
        p.feed_str("\x1b[3;4HX");
        // Row 3, col 4 (1-based) => (2, 3) zero-based.
        assert_eq!(p.grid().cell(2, 3).unwrap().ch, 'X');
        assert_eq!(p.grid().cursor(), (2, 4));
        // Bare CUP homes the cursor.
        p.feed_str("\x1b[H");
        assert_eq!(p.grid().cursor(), (0, 0));
    }

    #[test]
    fn relative_cursor_moves_clamp() {
        let mut p = Parser::new(4, 4);
        p.feed_str("\x1b[2;2H"); // -> (1,1)
        p.feed_str("\x1b[1A"); // up   -> (0,1)
        assert_eq!(p.grid().cursor(), (0, 1));
        p.feed_str("\x1b[5B"); // down clamps -> (3,1)
        assert_eq!(p.grid().cursor(), (3, 1));
        p.feed_str("\x1b[2C"); // forward -> (3,3)
        assert_eq!(p.grid().cursor(), (3, 3));
        p.feed_str("\x1b[9D"); // back clamps -> (3,0)
        assert_eq!(p.grid().cursor(), (3, 0));
    }

    #[test]
    fn erase_display_clears_screen() {
        let mut p = Parser::new(2, 3);
        p.feed_str("abcdef");
        p.feed_str("\x1b[2J");
        assert_eq!(p.grid().line_text(0), "   ");
        assert_eq!(p.grid().line_text(1), "   ");
    }

    #[test]
    fn erase_line_to_end_default_mode() {
        let mut p = Parser::new(1, 6);
        p.feed_str("abcdef");
        // Unknown CSI 'G' command is ignored gracefully (no print, no panic).
        p.feed_str("\x1b[3G");
        // Reposition cursor to col 4 (1-based) via CUP and erase to end of line.
        p.feed_str("\x1b[1;4H\x1b[K");
        assert_eq!(p.grid().line_text(0), "abc   ");
    }

    #[test]
    fn erase_line_whole_and_to_start() {
        let mut p = Parser::new(1, 6);
        p.feed_str("abcdef");
        p.feed_str("\x1b[1;3H\x1b[1K"); // erase start..=col2
        assert_eq!(p.grid().line_text(0), "   def");

        let mut p2 = Parser::new(1, 6);
        p2.feed_str("abcdef\x1b[2K");
        assert_eq!(p2.grid().line_text(0), "      ");
    }

    #[test]
    fn unknown_and_malformed_sequences_are_ignored() {
        let mut p = Parser::new(1, 10);
        // Unknown final byte, private mode, truncated escape, lone ESC letter.
        p.feed_str("\x1b[?25l");
        p.feed_str("\x1b[99mZ"); // unknown SGR code, still prints 'Z'
        p.feed_str("\x1bQwX"); // ESC Q ignored, then 'w','X' print normally
        let line = p.grid().line_text(0);
        assert!(line.starts_with("ZwX"));
        // No panic occurred and the parser is back in ground state.
        assert_eq!(p.style(), CellStyle::new());
    }

    #[test]
    fn split_escape_sequence_across_feeds() {
        let mut p = Parser::new(1, 5);
        // Feed an SGR sequence one byte at a time.
        for ch in "\x1b[1m".chars() {
            p.feed_char(ch);
        }
        p.feed_str("Q");
        assert!(p.grid().cell(0, 0).unwrap().style.bold);
        assert_eq!(p.grid().cell(0, 0).unwrap().ch, 'Q');
    }

    #[test]
    fn feed_bytes_handles_controls() {
        let mut p = Parser::new(2, 4);
        p.feed_bytes(b"ab\r\ncd");
        assert_eq!(p.grid().line_text(0).trim_end(), "ab");
        assert_eq!(p.grid().line_text(1).trim_end(), "cd");
    }

    #[test]
    fn out_of_bounds_access_is_safe() {
        let p = Parser::new(2, 2);
        assert!(p.grid().cell(5, 5).is_none());
        assert!(p.grid().cell(0, 9).is_none());
        assert_eq!(p.grid().line_text(99), "");
    }

    #[test]
    fn zero_dimensions_are_clamped() {
        let g = Grid::new(0, 0);
        assert_eq!(g.rows(), 1);
        assert_eq!(g.cols(), 1);
        assert!(g.cell(0, 0).is_some());
    }

    #[test]
    fn color_code_mapping() {
        assert_eq!(Color::from_fg_code(34), Some(Color::Blue));
        assert_eq!(Color::from_bg_code(45), Some(Color::Magenta));
        assert_eq!(Color::from_bg_code(101), Some(Color::BrightRed));
        assert_eq!(Color::from_fg_code(50), None);
        assert_eq!(Color::default(), Color::Default);
    }
}

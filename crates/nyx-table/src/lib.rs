#![forbid(unsafe_code)]
//! Deterministic Unicode box-drawing table formatter for Nyx OS.
//!
//! This crate renders tabular data into a box-drawing table using the
//! `┌─┬─┐ │ ├─┼─┤ └─┴─┘` set of characters. Column widths are sized to the
//! widest cell (header or body), cells are padded and aligned per column, rows
//! with unequal lengths are normalized (missing cells become empty, extra cells
//! widen the table), and each cell is measured by character count.
//!
//! The renderer is pure and deterministic: identical input always produces
//! identical output, with no reliance on wall-clock time or randomness.
//!
//! # Example
//!
//! ```
//! use nyx_table::{Align, Table};
//!
//! let mut table = Table::new(vec!["Name".to_string(), "Score".to_string()]);
//! table.row(vec!["Ada".to_string(), "42".to_string()]);
//! table.set_align(1, Align::Right).unwrap();
//!
//! let out = table.render();
//! assert!(out.contains("Name"));
//! assert!(out.starts_with('┌'));
//! ```

/// Horizontal alignment of a column's contents within its padded width.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Align {
    /// Pad on the right; content hugs the left edge.
    #[default]
    Left,
    /// Pad on the left; content hugs the right edge.
    Right,
    /// Split padding evenly, with any extra space on the right.
    Center,
}

/// Error returned when configuring a [`Table`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TableError {
    /// The requested column index is outside the table's column range.
    ColumnOutOfBounds {
        /// The index that was requested.
        index: usize,
        /// The number of columns the table currently has.
        columns: usize,
    },
}

impl std::fmt::Display for TableError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TableError::ColumnOutOfBounds { index, columns } => write!(
                f,
                "column index {index} out of bounds for table with {columns} column(s)"
            ),
        }
    }
}

impl std::error::Error for TableError {}

/// A grid of string cells rendered as a box-drawing table.
///
/// Construct with [`Table::new`], append rows with [`Table::row`], optionally
/// override per-column alignment with [`Table::set_align`], and produce the
/// formatted string with [`Table::render`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    headers: Vec<String>,
    rows: Vec<Vec<String>>,
    aligns: Vec<Align>,
}

impl Table {
    /// Creates a new table with the given header cells.
    ///
    /// The number of headers establishes the initial column count; rows that
    /// are shorter or longer are normalized at render time. All columns start
    /// left-aligned.
    pub fn new(headers: Vec<String>) -> Self {
        let aligns = vec![Align::Left; headers.len()];
        Table {
            headers,
            rows: Vec::new(),
            aligns,
        }
    }

    /// Appends a row of cells to the table.
    ///
    /// Rows may have a different length than the header: missing trailing cells
    /// are treated as empty, and extra cells extend the table to a wider column
    /// count (new columns default to [`Align::Left`]).
    pub fn row(&mut self, cells: Vec<String>) {
        if cells.len() > self.aligns.len() {
            self.aligns.resize(cells.len(), Align::Left);
        }
        self.rows.push(cells);
    }

    /// Sets the horizontal alignment for a single column.
    ///
    /// # Errors
    ///
    /// Returns [`TableError::ColumnOutOfBounds`] if `col` is not a valid column
    /// index for the table's current width.
    pub fn set_align(&mut self, col: usize, align: Align) -> Result<(), TableError> {
        let columns = self.column_count();
        if col >= columns {
            return Err(TableError::ColumnOutOfBounds {
                index: col,
                columns,
            });
        }
        // `aligns` may be narrower than `column_count` if headers were empty but
        // rows are wider; grow it to the full width before indexing.
        if col >= self.aligns.len() {
            self.aligns.resize(columns, Align::Left);
        }
        self.aligns[col] = align;
        Ok(())
    }

    /// Returns the number of columns the table will render.
    ///
    /// This is the maximum of the header length and every row's length.
    pub fn column_count(&self) -> usize {
        let mut count = self.headers.len();
        for row in &self.rows {
            if row.len() > count {
                count = row.len();
            }
        }
        count
    }

    /// Returns the number of body rows (excluding the header).
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// Returns `true` if the table has no body rows.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Renders the table to a box-drawing string.
    ///
    /// The output always ends with a trailing newline. If the table has no
    /// columns at all (empty headers and no rows), an empty string is returned.
    pub fn render(&self) -> String {
        let columns = self.column_count();
        if columns == 0 {
            return String::new();
        }

        let widths = self.column_widths(columns);
        let mut out = String::new();

        // Top border: ┌───┬───┐
        push_border(&mut out, &widths, '┌', '┬', '┐');

        // Header row.
        push_row(&mut out, &self.headers, &widths, &self.aligns, columns);

        // Separator between header and body: ├───┼───┤
        push_border(&mut out, &widths, '├', '┼', '┤');

        // Body rows.
        for row in &self.rows {
            push_row(&mut out, row, &widths, &self.aligns, columns);
        }

        // Bottom border: └───┴───┘
        push_border(&mut out, &widths, '└', '┴', '┘');

        out
    }

    /// Computes the rendered width of each column (widest cell, by char count).
    fn column_widths(&self, columns: usize) -> Vec<usize> {
        let mut widths = vec![0usize; columns];
        for (i, header) in self.headers.iter().enumerate() {
            let w = char_len(header);
            if w > widths[i] {
                widths[i] = w;
            }
        }
        for row in &self.rows {
            for (i, cell) in row.iter().enumerate() {
                let w = char_len(cell);
                if w > widths[i] {
                    widths[i] = w;
                }
            }
        }
        widths
    }
}

/// Returns the character count of the first logical line of `s`.
///
/// Cells are treated as single-line: any content at or after the first newline
/// is ignored so that an embedded `\n` cannot corrupt the table layout.
fn char_len(s: &str) -> usize {
    first_line(s).chars().count()
}

/// Returns the slice of `s` up to (but not including) the first `\n` or `\r`.
fn first_line(s: &str) -> &str {
    match s.find(['\n', '\r']) {
        Some(idx) => &s[..idx],
        None => s,
    }
}

/// Writes a horizontal border line using the given corner/junction glyphs.
fn push_border(out: &mut String, widths: &[usize], left: char, mid: char, right: char) {
    out.push(left);
    for (i, &w) in widths.iter().enumerate() {
        if i > 0 {
            out.push(mid);
        }
        // One unit of padding on each side, plus the column width.
        for _ in 0..(w + 2) {
            out.push('─');
        }
    }
    out.push(right);
    out.push('\n');
}

/// Writes a single data line, padding each cell to its column width.
fn push_row(out: &mut String, cells: &[String], widths: &[usize], aligns: &[Align], columns: usize) {
    out.push('│');
    for col in 0..columns {
        let raw = cells.get(col).map(String::as_str).unwrap_or("");
        let content = first_line(raw);
        let align = aligns.get(col).copied().unwrap_or(Align::Left);
        let width = widths[col];
        out.push(' ');
        write_aligned(out, content, width, align);
        out.push(' ');
        out.push('│');
    }
    out.push('\n');
}

/// Writes `content` padded to `width` characters according to `align`.
fn write_aligned(out: &mut String, content: &str, width: usize, align: Align) {
    let len = content.chars().count();
    let pad = width.saturating_sub(len);
    match align {
        Align::Left => {
            out.push_str(content);
            push_spaces(out, pad);
        }
        Align::Right => {
            push_spaces(out, pad);
            out.push_str(content);
        }
        Align::Center => {
            let left = pad / 2;
            let right = pad - left;
            push_spaces(out, left);
            out.push_str(content);
            push_spaces(out, right);
        }
    }
}

/// Appends `n` space characters to `out`.
fn push_spaces(out: &mut String, n: usize) {
    for _ in 0..n {
        out.push(' ');
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(s: &str) -> Vec<&str> {
        s.lines().collect()
    }

    #[test]
    fn renders_basic_table_structure() {
        let mut t = Table::new(vec!["A".to_string(), "B".to_string()]);
        t.row(vec!["1".to_string(), "2".to_string()]);
        let out = t.render();
        let rows = lines(&out);
        assert_eq!(rows.len(), 5, "top, header, sep, one body, bottom");
        assert!(rows[0].starts_with('┌') && rows[0].ends_with('┐'));
        assert!(rows[0].contains('┬'));
        assert!(rows[2].starts_with('├') && rows[2].contains('┼') && rows[2].ends_with('┤'));
        assert!(rows[4].starts_with('└') && rows[4].contains('┴') && rows[4].ends_with('┘'));
        assert!(out.ends_with('\n'));
    }

    #[test]
    fn column_width_sizes_to_widest_cell() {
        let mut t = Table::new(vec!["id".to_string()]);
        t.row(vec!["short".to_string()]);
        t.row(vec!["a-much-longer-cell".to_string()]);
        let out = t.render();
        // widest cell is 18 chars -> inner width 18 + 2 padding spaces = 20 dashes.
        let top = out.lines().next().unwrap();
        let dashes = top.chars().filter(|&c| c == '─').count();
        assert_eq!(dashes, 20);
        // Every rendered line must have identical character length.
        let widths: Vec<usize> = out.lines().map(|l| l.chars().count()).collect();
        assert!(widths.windows(2).all(|w| w[0] == w[1]));
    }

    #[test]
    fn left_alignment_pads_on_right() {
        let mut t = Table::new(vec!["h".to_string()]);
        t.row(vec!["x".to_string()]);
        t.row(vec!["wide".to_string()]);
        let out = t.render();
        // Header "h" left aligned in width 4: "│ h    │"
        assert!(out.contains("│ h    │"));
    }

    #[test]
    fn right_alignment_pads_on_left() {
        let mut t = Table::new(vec!["n".to_string()]);
        t.row(vec!["5".to_string()]);
        t.row(vec!["1000".to_string()]);
        t.set_align(0, Align::Right).unwrap();
        let out = t.render();
        // "5" right aligned in width 4: "│    5 │"
        assert!(out.contains("│    5 │"), "got:\n{out}");
    }

    #[test]
    fn center_alignment_balances_padding() {
        let mut t = Table::new(vec!["c".to_string()]);
        t.row(vec!["x".to_string()]);
        t.row(vec!["12345".to_string()]); // width 5
        t.set_align(0, Align::Center).unwrap();
        let out = t.render();
        // "x" centered in width 5: pad 4 -> 2 left, 2 right: "│   x   │"
        assert!(out.contains("│   x   │"), "got:\n{out}");
    }

    #[test]
    fn unequal_row_lengths_are_normalized() {
        let mut t = Table::new(vec!["A".to_string(), "B".to_string()]);
        t.row(vec!["only-one".to_string()]); // missing second cell
        t.row(vec![
            "p".to_string(),
            "q".to_string(),
            "r".to_string(),
        ]); // extra third cell
        assert_eq!(t.column_count(), 3);
        let out = t.render();
        // Every line same width, three column separators present.
        let header = out.lines().nth(1).unwrap();
        // count interior │ (excluding the two edges) = 2 for 3 columns.
        let bars = header.chars().filter(|&c| c == '│').count();
        assert_eq!(bars, 4); // 2 edges + 2 interior
        let widths: Vec<usize> = out.lines().map(|l| l.chars().count()).collect();
        assert!(widths.windows(2).all(|w| w[0] == w[1]));
    }

    #[test]
    fn missing_cells_render_as_empty() {
        let mut t = Table::new(vec!["A".to_string(), "B".to_string()]);
        t.row(vec!["x".to_string()]);
        let out = t.render();
        // Second column for the body row is empty but still padded: "│       │"
        // width of column B is 1 (header "B"), so empty cell -> " " + " " + " ".
        let body = out.lines().nth(3).unwrap();
        assert!(body.contains("x") && body.ends_with('│'));
        // The body row must be exactly as wide as the header row.
        let header = out.lines().nth(1).unwrap();
        assert_eq!(body.chars().count(), header.chars().count());
    }

    #[test]
    fn multiline_cells_are_truncated_to_first_line() {
        let mut t = Table::new(vec!["h".to_string()]);
        t.row(vec!["line1\nline2-much-longer".to_string()]);
        let out = t.render();
        // Only "line1" should influence width (5 chars), not the longer line2.
        assert!(out.contains("line1"));
        assert!(!out.contains("line2"));
        let top = out.lines().next().unwrap();
        let dashes = top.chars().filter(|&c| c == '─').count();
        assert_eq!(dashes, 5 + 2);
    }

    #[test]
    fn set_align_out_of_bounds_errors() {
        let mut t = Table::new(vec!["a".to_string(), "b".to_string()]);
        let err = t.set_align(5, Align::Right).unwrap_err();
        assert_eq!(
            err,
            TableError::ColumnOutOfBounds {
                index: 5,
                columns: 2
            }
        );
        // Display impl is non-empty and mentions the index.
        assert!(err.to_string().contains('5'));
    }

    #[test]
    fn empty_table_renders_empty_string() {
        let t = Table::new(vec![]);
        assert_eq!(t.render(), "");
        assert!(t.is_empty());
        assert_eq!(t.len(), 0);
        assert_eq!(t.column_count(), 0);
    }

    #[test]
    fn render_is_deterministic() {
        let mut a = Table::new(vec!["x".to_string(), "y".to_string()]);
        a.row(vec!["1".to_string(), "22".to_string()]);
        a.set_align(1, Align::Center).unwrap();
        let b = a.clone();
        assert_eq!(a.render(), b.render());
        assert_eq!(a, b);
    }

    #[test]
    fn align_default_is_left() {
        assert_eq!(Align::default(), Align::Left);
    }

    #[test]
    fn set_align_grows_to_widest_row() {
        // Headers shorter than rows: aligns vector starts narrow, but a column
        // index valid against the full width must be settable.
        let mut t = Table::new(vec!["only".to_string()]);
        t.row(vec!["a".to_string(), "b".to_string(), "c".to_string()]);
        assert_eq!(t.column_count(), 3);
        t.set_align(2, Align::Right).unwrap();
        let out = t.render();
        assert!(out.contains("│ c │") || out.contains(" c "));
    }
}

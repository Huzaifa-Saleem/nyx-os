//! `nyx-csv` is a tiny, dependency-free CSV parser and writer following the
//! conventions of [RFC 4180](https://www.rfc-editor.org/rfc/rfc4180).
//!
//! The parser honours quoted fields (with `""` as an escaped double quote),
//! embedded commas and newlines inside quotes, and both `CRLF` and `LF` line
//! endings. The writer quotes only the fields that require it. A configurable
//! delimiter is supported through [`parse_with`] and [`write_with`].
//!
//! All parsing is deterministic and never panics on malformed input: an
//! unterminated quote (or a stray quote inside an unquoted field) yields a
//! [`CsvError`] instead.
//!
//! # Example
//!
//! ```
//! use nyx_csv::{parse, write};
//!
//! let input = "name,note\r\n\"Ada, L.\",\"says \"\"hi\"\"\"\n";
//! let rows = parse(input).unwrap();
//! assert_eq!(rows, vec![
//!     vec!["name".to_string(), "note".to_string()],
//!     vec!["Ada, L.".to_string(), "says \"hi\"".to_string()],
//! ]);
//!
//! // Round-trip: writing the parsed rows re-quotes the special fields.
//! let out = write(&rows);
//! assert_eq!(out, "name,note\r\n\"Ada, L.\",\"says \"\"hi\"\"\"\r\n");
//! ```
#![forbid(unsafe_code)]

use std::fmt;

/// The default field delimiter (a comma).
pub const DEFAULT_DELIMITER: char = ',';

/// An error produced while parsing CSV input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CsvError {
    /// A quoted field was opened but never closed before end of input.
    ///
    /// The contained value is the 1-based line number where the quote opened.
    UnterminatedQuote { line: usize },
    /// A double quote appeared inside an unquoted field, which is not allowed.
    ///
    /// The contained values are the 1-based `line` and `column` of the quote.
    UnexpectedQuote { line: usize, column: usize },
    /// The configured delimiter is not a valid CSV delimiter.
    ///
    /// Quotes, carriage returns and newlines cannot be used as delimiters.
    InvalidDelimiter { delimiter: char },
}

impl fmt::Display for CsvError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CsvError::UnterminatedQuote { line } => {
                write!(f, "unterminated quoted field starting on line {line}")
            }
            CsvError::UnexpectedQuote { line, column } => {
                write!(
                    f,
                    "unexpected quote in unquoted field at line {line}, column {column}"
                )
            }
            CsvError::InvalidDelimiter { delimiter } => {
                write!(f, "invalid delimiter {delimiter:?}")
            }
        }
    }
}

impl std::error::Error for CsvError {}

const QUOTE: char = '"';
const CR: char = '\r';
const LF: char = '\n';

/// Returns `true` when `delim` may be used as a field delimiter.
fn is_valid_delimiter(delim: char) -> bool {
    delim != QUOTE && delim != CR && delim != LF
}

/// Parses `input` as CSV using the [`DEFAULT_DELIMITER`].
///
/// Each returned inner `Vec` is one record; each `String` is one field.
///
/// # Errors
///
/// Returns [`CsvError::UnterminatedQuote`] or [`CsvError::UnexpectedQuote`] for
/// malformed input.
///
/// # Example
///
/// ```
/// use nyx_csv::parse;
/// let rows = parse("a,b\n1,2").unwrap();
/// assert_eq!(rows, vec![
///     vec!["a".to_string(), "b".to_string()],
///     vec!["1".to_string(), "2".to_string()],
/// ]);
/// ```
pub fn parse(input: &str) -> Result<Vec<Vec<String>>, CsvError> {
    parse_with(input, DEFAULT_DELIMITER)
}

/// Parses `input` as CSV using the given `delim` as the field delimiter.
///
/// An empty input string yields an empty `Vec` (no records). A trailing line
/// terminator does not produce an extra empty record.
///
/// # Errors
///
/// Returns [`CsvError::InvalidDelimiter`] if `delim` is a quote, carriage
/// return or newline, and the parse errors described on [`parse`] otherwise.
///
/// # Example
///
/// ```
/// use nyx_csv::parse_with;
/// let rows = parse_with("a;b;c", ';').unwrap();
/// assert_eq!(rows, vec![vec!["a".to_string(), "b".to_string(), "c".to_string()]]);
/// ```
pub fn parse_with(input: &str, delim: char) -> Result<Vec<Vec<String>>, CsvError> {
    if !is_valid_delimiter(delim) {
        return Err(CsvError::InvalidDelimiter { delimiter: delim });
    }

    let mut records: Vec<Vec<String>> = Vec::new();
    let mut record: Vec<String> = Vec::new();
    let mut field = String::new();
    // Tracks whether the current record has seen any content at all, so we can
    // distinguish a genuine empty trailing line from a real record.
    let mut record_started = false;

    let mut line = 1usize; // 1-based line of the cursor
    let mut column = 1usize; // 1-based column of the cursor

    let mut chars = input.chars().peekable();

    // State machine over the characters.
    'outer: while let Some(c) = chars.next() {
        if c == QUOTE {
            // A quote may only open a field; it must appear at the start of the
            // field. A quote in the middle of unquoted content is malformed.
            if !field.is_empty() {
                return Err(CsvError::UnexpectedQuote { line, column });
            }
            // Begin a quoted field.
            record_started = true;
            let quote_open_line = line;
            column += 1;

            loop {
                match chars.next() {
                    None => {
                        return Err(CsvError::UnterminatedQuote {
                            line: quote_open_line,
                        });
                    }
                    Some(QUOTE) => {
                        column += 1;
                        // A doubled quote is an escaped literal quote.
                        if chars.peek() == Some(&QUOTE) {
                            chars.next();
                            column += 1;
                            field.push(QUOTE);
                        } else {
                            // End of the quoted section.
                            break;
                        }
                    }
                    Some(LF) => {
                        field.push(LF);
                        line += 1;
                        column = 1;
                    }
                    Some(CR) => {
                        // Normalise CRLF inside quotes to a single LF, but keep
                        // a lone CR as-is.
                        if chars.peek() == Some(&LF) {
                            chars.next();
                            field.push(LF);
                            line += 1;
                            column = 1;
                        } else {
                            field.push(CR);
                            column += 1;
                        }
                    }
                    Some(other) => {
                        field.push(other);
                        column += 1;
                    }
                }
            }
            continue 'outer;
        }

        if c == delim {
            record.push(std::mem::take(&mut field));
            record_started = true;
            column += 1;
            continue;
        }

        if c == CR || c == LF {
            // End of record. Consume an optional LF following a CR.
            if c == CR && chars.peek() == Some(&LF) {
                chars.next();
            }
            record.push(std::mem::take(&mut field));
            records.push(std::mem::take(&mut record));
            record_started = false;
            line += 1;
            column = 1;
            continue;
        }

        field.push(c);
        record_started = true;
        column += 1;
    }

    // Flush any final field/record that was not terminated by a line ending.
    if record_started || !field.is_empty() || !record.is_empty() {
        record.push(field);
        records.push(record);
    }

    Ok(records)
}

/// Returns `true` if `field` must be quoted when written with `delim`.
fn needs_quoting(field: &str, delim: char) -> bool {
    field
        .chars()
        .any(|c| c == delim || c == QUOTE || c == CR || c == LF)
}

/// Escapes a single field, quoting it if necessary for the given `delim`.
fn escape_field(field: &str, delim: char) -> String {
    if needs_quoting(field, delim) {
        let mut out = String::with_capacity(field.len() + 2);
        out.push(QUOTE);
        for c in field.chars() {
            if c == QUOTE {
                out.push(QUOTE);
            }
            out.push(c);
        }
        out.push(QUOTE);
        out
    } else {
        field.to_string()
    }
}

/// Serialises a single record into a CSV line using the [`DEFAULT_DELIMITER`].
///
/// The returned string does **not** include a trailing line terminator, so the
/// caller controls how records are joined. Fields containing the delimiter, a
/// quote, or a newline are quoted automatically.
///
/// # Example
///
/// ```
/// use nyx_csv::write_record;
/// assert_eq!(write_record(&["a", "b,c"]), "a,\"b,c\"");
/// ```
pub fn write_record(fields: &[&str]) -> String {
    write_record_with(fields, DEFAULT_DELIMITER)
}

/// Serialises a single record into a CSV line using the given `delim`.
///
/// Returns the unmodified joined fields if `delim` is invalid (a quote, CR or
/// LF); such a delimiter cannot be round-tripped, so this is a best-effort
/// fallback that never panics.
///
/// # Example
///
/// ```
/// use nyx_csv::write_record_with;
/// assert_eq!(write_record_with(&["a", "b;c"], ';'), "a;\"b;c\"");
/// ```
pub fn write_record_with(fields: &[&str], delim: char) -> String {
    let delim = if is_valid_delimiter(delim) {
        delim
    } else {
        DEFAULT_DELIMITER
    };
    let mut out = String::new();
    for (i, field) in fields.iter().enumerate() {
        if i > 0 {
            out.push(delim);
        }
        out.push_str(&escape_field(field, delim));
    }
    out
}

/// Serialises `rows` into a CSV document using the [`DEFAULT_DELIMITER`].
///
/// Records are separated by `CRLF` (per RFC 4180), and the document ends with a
/// trailing `CRLF`.
///
/// # Example
///
/// ```
/// use nyx_csv::write;
/// let rows = vec![vec!["a".to_string(), "b".to_string()]];
/// assert_eq!(write(&rows), "a,b\r\n");
/// ```
pub fn write(rows: &[Vec<String>]) -> String {
    write_with(rows, DEFAULT_DELIMITER)
}

/// Serialises `rows` into a CSV document using the given `delim`.
///
/// Like [`write`], records are `CRLF`-terminated. An invalid `delim` falls back
/// to the [`DEFAULT_DELIMITER`] so the call never panics.
///
/// # Example
///
/// ```
/// use nyx_csv::write_with;
/// let rows = vec![vec!["a".to_string(), "b".to_string()]];
/// assert_eq!(write_with(&rows, ';'), "a;b\r\n");
/// ```
pub fn write_with(rows: &[Vec<String>], delim: char) -> String {
    let mut out = String::new();
    for row in rows {
        let refs: Vec<&str> = row.iter().map(String::as_str).collect();
        out.push_str(&write_record_with(&refs, delim));
        out.push(CR);
        out.push(LF);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_simple_rows() {
        let rows = parse("a,b,c\n1,2,3").unwrap();
        assert_eq!(
            rows,
            vec![
                vec!["a".to_string(), "b".to_string(), "c".to_string()],
                vec!["1".to_string(), "2".to_string(), "3".to_string()],
            ]
        );
    }

    #[test]
    fn handles_crlf_and_trailing_newline() {
        let rows = parse("a,b\r\n1,2\r\n").unwrap();
        assert_eq!(
            rows,
            vec![
                vec!["a".to_string(), "b".to_string()],
                vec!["1".to_string(), "2".to_string()],
            ]
        );
        // No extra empty trailing record.
        assert_eq!(rows.len(), 2);
    }

    #[test]
    fn quoted_fields_with_commas_quotes_and_newlines() {
        let input = "\"a,b\",\"c\"\"d\",\"e\nf\"";
        let rows = parse(input).unwrap();
        assert_eq!(
            rows,
            vec![vec![
                "a,b".to_string(),
                "c\"d".to_string(),
                "e\nf".to_string(),
            ]]
        );
    }

    #[test]
    fn quoted_field_normalises_crlf_to_lf() {
        let rows = parse("\"line1\r\nline2\"").unwrap();
        assert_eq!(rows, vec![vec!["line1\nline2".to_string()]]);
    }

    #[test]
    fn empty_input_yields_no_records() {
        assert_eq!(parse("").unwrap(), Vec::<Vec<String>>::new());
    }

    #[test]
    fn preserves_empty_fields() {
        let rows = parse("a,,c\n,,").unwrap();
        assert_eq!(
            rows,
            vec![
                vec!["a".to_string(), "".to_string(), "c".to_string()],
                vec!["".to_string(), "".to_string(), "".to_string()],
            ]
        );
    }

    #[test]
    fn unterminated_quote_is_an_error() {
        let err = parse("a,\"unterminated").unwrap_err();
        assert_eq!(err, CsvError::UnterminatedQuote { line: 1 });
    }

    #[test]
    fn unterminated_quote_reports_open_line() {
        let err = parse("a,b\nc,\"open\nstill open").unwrap_err();
        assert_eq!(err, CsvError::UnterminatedQuote { line: 2 });
    }

    #[test]
    fn quote_in_middle_of_unquoted_field_is_an_error() {
        let err = parse("ab\"c").unwrap_err();
        assert_eq!(err, CsvError::UnexpectedQuote { line: 1, column: 3 });
    }

    #[test]
    fn custom_delimiter_round_trips() {
        let rows = parse_with("a;b;c", ';').unwrap();
        assert_eq!(
            rows,
            vec![vec!["a".to_string(), "b".to_string(), "c".to_string()]]
        );
        let out = write_with(&rows, ';');
        assert_eq!(out, "a;b;c\r\n");
    }

    #[test]
    fn invalid_delimiter_is_rejected_on_parse() {
        assert_eq!(
            parse_with("a,b", '"'),
            Err(CsvError::InvalidDelimiter { delimiter: '"' })
        );
        assert_eq!(
            parse_with("a,b", '\n'),
            Err(CsvError::InvalidDelimiter { delimiter: '\n' })
        );
    }

    #[test]
    fn write_record_quotes_only_when_needed() {
        assert_eq!(write_record(&["plain", "a,b", "say \"hi\""]), "plain,\"a,b\",\"say \"\"hi\"\"\"");
        assert_eq!(write_record(&["x", "y"]), "x,y");
        assert_eq!(write_record(&["with\nnewline"]), "\"with\nnewline\"");
    }

    #[test]
    fn write_terminates_records_with_crlf() {
        let rows = vec![
            vec!["a".to_string(), "b".to_string()],
            vec!["c".to_string(), "d".to_string()],
        ];
        assert_eq!(write(&rows), "a,b\r\nc,d\r\n");
    }

    #[test]
    fn full_round_trip_with_special_characters() {
        let original = vec![
            vec!["name".to_string(), "note".to_string()],
            vec!["Ada, L.".to_string(), "says \"hi\"\nbye".to_string()],
        ];
        let serialized = write(&original);
        let reparsed = parse(&serialized).unwrap();
        assert_eq!(reparsed, original);
    }

    #[test]
    fn invalid_delimiter_falls_back_when_writing() {
        // A quote delimiter cannot be used; writer falls back to a comma.
        assert_eq!(write_record_with(&["a", "b"], '"'), "a,b");
    }
}

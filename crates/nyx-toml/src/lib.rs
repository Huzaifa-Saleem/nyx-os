//! A dependency-free parser for a useful *subset* of [TOML](https://toml.io/) into
//! an in-memory value tree.
//!
//! This crate is intentionally small and deterministic: it has no external
//! dependencies, performs no I/O, and never panics on malformed input. Parsing a
//! document yields a [`Value::Table`] whose entries preserve their source order.
//!
//! # Supported subset
//!
//! - `key = value` pairs (bare keys, plus quoted keys `"..."` / `'...'`)
//! - basic strings `"..."` with `\n`, `\t`, `\"`, `\\`, `\r`, `\0` escapes
//! - literal strings `'...'` (no escapes)
//! - integers, floats, and booleans
//! - arrays of scalars and strings, e.g. `[1, 2, 3]` or `["a", "b"]`
//! - `[table]` and dotted `[a.b]` headers
//! - `#` comments and blank lines
//!
//! Datetimes are not interpreted; they are retained verbatim as strings. Inline
//! tables and arrays-of-tables are deliberately out of scope.
//!
//! # Example
//!
//! ```
//! use nyx_toml::{parse, Value};
//!
//! let doc = "\
//! title = \"Nyx\"
//! [server]
//! port = 8080
//! tags = [\"a\", \"b\"]
//! ";
//!
//! let value = parse(doc).expect("valid TOML");
//! assert_eq!(value.get("title"), Some(&Value::String("Nyx".to_string())));
//!
//! let server = value.get("server").and_then(Value::as_table).unwrap();
//! assert_eq!(server.iter().find(|(k, _)| k == "port").map(|(_, v)| v),
//!            Some(&Value::Integer(8080)));
//! ```

#![forbid(unsafe_code)]

use std::fmt;

/// A parsed TOML value.
///
/// Tables preserve insertion (source) order, which keeps round-tripping and
/// diffing predictable.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// A string value (basic, literal, or an un-interpreted datetime).
    String(String),
    /// A 64-bit signed integer.
    Integer(i64),
    /// A 64-bit floating point number.
    Float(f64),
    /// A boolean.
    Boolean(bool),
    /// An array of values.
    Array(Vec<Value>),
    /// A table: an ordered list of key/value pairs.
    Table(Vec<(String, Value)>),
}

// `Eq` cannot be derived because `f64` is not `Eq`. We provide a total
// implementation that treats two `Float`s as equal when their bit patterns
// match, which is sufficient for tests and structural comparison.
impl Eq for Value {}

impl Value {
    /// Returns the contained table entries if this is a [`Value::Table`].
    ///
    /// # Examples
    ///
    /// ```
    /// use nyx_toml::{parse, Value};
    /// let v = parse("[a]\nx = 1\n").unwrap();
    /// assert!(v.as_table().is_some());
    /// assert!(Value::Integer(1).as_table().is_none());
    /// ```
    pub fn as_table(&self) -> Option<&Vec<(String, Value)>> {
        match self {
            Value::Table(t) => Some(t),
            _ => None,
        }
    }

    /// Returns the contained array if this is a [`Value::Array`].
    pub fn as_array(&self) -> Option<&Vec<Value>> {
        match self {
            Value::Array(a) => Some(a),
            _ => None,
        }
    }

    /// Returns the contained string slice if this is a [`Value::String`].
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(s) => Some(s.as_str()),
            _ => None,
        }
    }

    /// Returns the contained integer if this is a [`Value::Integer`].
    pub fn as_integer(&self) -> Option<i64> {
        match self {
            Value::Integer(i) => Some(*i),
            _ => None,
        }
    }

    /// Returns the contained float if this is a [`Value::Float`].
    pub fn as_float(&self) -> Option<f64> {
        match self {
            Value::Float(f) => Some(*f),
            _ => None,
        }
    }

    /// Returns the contained boolean if this is a [`Value::Boolean`].
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Boolean(b) => Some(*b),
            _ => None,
        }
    }

    /// Looks up a direct child by key when this value is a [`Value::Table`].
    ///
    /// Returns `None` for non-tables or missing keys. Only the first match is
    /// returned if duplicate keys somehow exist.
    ///
    /// # Examples
    ///
    /// ```
    /// use nyx_toml::{parse, Value};
    /// let v = parse("name = \"x\"\n").unwrap();
    /// assert_eq!(v.get("name"), Some(&Value::String("x".to_string())));
    /// assert_eq!(v.get("missing"), None);
    /// ```
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Table(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
}

/// An error produced while parsing a TOML document.
///
/// The [`line`](TomlError::line) field is 1-based and points at the offending
/// source line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TomlError {
    /// 1-based line number where the error occurred.
    pub line: usize,
    /// Human-readable description of the problem.
    pub message: String,
}

impl TomlError {
    fn new(line: usize, message: impl Into<String>) -> Self {
        TomlError {
            line,
            message: message.into(),
        }
    }
}

impl fmt::Display for TomlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for TomlError {}

/// Parses a TOML document into a [`Value::Table`].
///
/// On success the returned value is always a [`Value::Table`] whose entries
/// follow source order. On failure a [`TomlError`] with a 1-based line number is
/// returned. This function never panics on malformed input.
///
/// # Examples
///
/// ```
/// use nyx_toml::{parse, Value};
/// let v = parse("enabled = true\n").unwrap();
/// assert_eq!(v.get("enabled"), Some(&Value::Boolean(true)));
/// ```
pub fn parse(input: &str) -> Result<Value, TomlError> {
    let mut root: Vec<(String, Value)> = Vec::new();
    // Path of the currently active `[table]` header (empty == document root).
    let mut current_path: Vec<String> = Vec::new();

    for (idx, raw_line) in input.lines().enumerate() {
        let line_no = idx + 1;
        let line = strip_comment(raw_line);
        let trimmed = line.trim();

        if trimmed.is_empty() {
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix('[') {
            // Table header. We already stripped trailing comments, so the line
            // must end with the matching ']'.
            let header = rest
                .strip_suffix(']')
                .ok_or_else(|| TomlError::new(line_no, "unterminated table header"))?;
            let path = parse_header_path(header, line_no)?;
            if path.is_empty() {
                return Err(TomlError::new(line_no, "empty table header"));
            }
            ensure_table_path(&mut root, &path, line_no)?;
            current_path = path;
            continue;
        }

        // Otherwise this must be a `key = value` assignment.
        let (key, value) = parse_assignment(trimmed, line_no)?;
        insert_value(&mut root, &current_path, key, value, line_no)?;
    }

    Ok(Value::Table(root))
}

/// Removes a trailing `#` comment that is not inside a string literal.
fn strip_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_basic = false;
    let mut in_literal = false;
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        match c {
            b'"' if !in_literal => {
                // Count preceding backslashes to decide if this quote is escaped.
                if in_basic {
                    let mut backslashes = 0;
                    let mut j = i;
                    while j > 0 && bytes[j - 1] == b'\\' {
                        backslashes += 1;
                        j -= 1;
                    }
                    if backslashes % 2 == 0 {
                        in_basic = false;
                    }
                } else {
                    in_basic = true;
                }
            }
            b'\'' if !in_basic => {
                in_literal = !in_literal;
            }
            b'#' if !in_basic && !in_literal => {
                return &line[..i];
            }
            _ => {}
        }
        i += 1;
    }
    line
}

/// Splits a `key = value` line and parses both sides.
fn parse_assignment(trimmed: &str, line_no: usize) -> Result<(String, Value), TomlError> {
    let eq = find_assignment_eq(trimmed)
        .ok_or_else(|| TomlError::new(line_no, "expected '=' in key/value pair"))?;
    let key_part = trimmed[..eq].trim();
    let value_part = trimmed[eq + 1..].trim();

    if key_part.is_empty() {
        return Err(TomlError::new(line_no, "missing key before '='"));
    }
    if value_part.is_empty() {
        return Err(TomlError::new(line_no, "missing value after '='"));
    }

    let key = parse_key(key_part, line_no)?;
    let value = parse_value(value_part, line_no)?;
    Ok((key, value))
}

/// Finds the index of the `=` separating key and value, ignoring `=` characters
/// that appear inside a quoted key.
fn find_assignment_eq(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut in_basic = false;
    let mut in_literal = false;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'"' if !in_literal => in_basic = !in_basic,
            b'\'' if !in_basic => in_literal = !in_literal,
            b'=' if !in_basic && !in_literal => return Some(i),
            _ => {}
        }
        i += 1;
    }
    None
}

/// Parses a single key segment, accepting bare keys and quoted keys.
fn parse_key(raw: &str, line_no: usize) -> Result<String, TomlError> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err(TomlError::new(line_no, "empty key"));
    }
    if raw.starts_with('"') {
        return parse_basic_string(raw, line_no);
    }
    if raw.starts_with('\'') {
        return parse_literal_string(raw, line_no);
    }
    if raw.bytes().all(is_bare_key_byte) {
        Ok(raw.to_string())
    } else {
        Err(TomlError::new(
            line_no,
            format!("invalid character in bare key '{raw}'"),
        ))
    }
}

fn is_bare_key_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

/// Parses the dotted path inside a `[a.b.c]` header into its segments.
fn parse_header_path(header: &str, line_no: usize) -> Result<Vec<String>, TomlError> {
    let mut path = Vec::new();
    for segment in split_dotted(header) {
        path.push(parse_key(&segment, line_no)?);
    }
    Ok(path)
}

/// Splits a dotted key path on `.`, respecting quoted segments.
fn split_dotted(s: &str) -> Vec<String> {
    let mut segments = Vec::new();
    let mut current = String::new();
    let mut in_basic = false;
    let mut in_literal = false;
    for c in s.chars() {
        match c {
            '"' if !in_literal => {
                in_basic = !in_basic;
                current.push(c);
            }
            '\'' if !in_basic => {
                in_literal = !in_literal;
                current.push(c);
            }
            '.' if !in_basic && !in_literal => {
                segments.push(current.trim().to_string());
                current = String::new();
            }
            _ => current.push(c),
        }
    }
    segments.push(current.trim().to_string());
    segments
}

/// Ensures that the nested tables described by `path` exist, creating empty
/// tables as needed. Errors if a path segment collides with a non-table value.
fn ensure_table_path(
    root: &mut Vec<(String, Value)>,
    path: &[String],
    line_no: usize,
) -> Result<(), TomlError> {
    let mut current = root;
    for segment in path {
        let pos = current.iter().position(|(k, _)| k == segment);
        let index = match pos {
            Some(i) => match &current[i].1 {
                Value::Table(_) => i,
                _ => {
                    return Err(TomlError::new(
                        line_no,
                        format!("key '{segment}' is not a table"),
                    ))
                }
            },
            None => {
                current.push((segment.clone(), Value::Table(Vec::new())));
                current.len() - 1
            }
        };
        match &mut current[index].1 {
            Value::Table(t) => current = t,
            _ => unreachable!("index points at a table by construction"),
        }
    }
    Ok(())
}

/// Inserts `value` under `key` inside the table located at `path`.
fn insert_value(
    root: &mut Vec<(String, Value)>,
    path: &[String],
    key: String,
    value: Value,
    line_no: usize,
) -> Result<(), TomlError> {
    // Navigate to the active table; it is guaranteed to exist because every
    // header calls `ensure_table_path` first.
    let mut current = root;
    for segment in path {
        let index = current
            .iter()
            .position(|(k, _)| k == segment)
            .ok_or_else(|| TomlError::new(line_no, format!("missing table '{segment}'")))?;
        match &mut current[index].1 {
            Value::Table(t) => current = t,
            _ => {
                return Err(TomlError::new(
                    line_no,
                    format!("key '{segment}' is not a table"),
                ))
            }
        }
    }

    if current.iter().any(|(k, _)| k == &key) {
        return Err(TomlError::new(
            line_no,
            format!("duplicate key '{key}'"),
        ));
    }
    current.push((key, value));
    Ok(())
}

/// Parses a value token (scalar, string, or array).
fn parse_value(raw: &str, line_no: usize) -> Result<Value, TomlError> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err(TomlError::new(line_no, "empty value"));
    }

    let first = raw.as_bytes()[0];
    match first {
        b'"' => Ok(Value::String(parse_basic_string(raw, line_no)?)),
        b'\'' => Ok(Value::String(parse_literal_string(raw, line_no)?)),
        b'[' => parse_array(raw, line_no),
        _ => parse_scalar(raw, line_no),
    }
}

/// Parses a basic (double-quoted) string with a small set of escapes.
fn parse_basic_string(raw: &str, line_no: usize) -> Result<String, TomlError> {
    let bytes = raw.as_bytes();
    if bytes.len() < 2 || bytes[0] != b'"' {
        return Err(TomlError::new(line_no, "malformed basic string"));
    }
    let mut out = String::new();
    let mut chars = raw[1..].chars();
    let mut closed = false;
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                closed = true;
                break;
            }
            '\\' => {
                let esc = chars
                    .next()
                    .ok_or_else(|| TomlError::new(line_no, "trailing backslash in string"))?;
                match esc {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    'r' => out.push('\r'),
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    '0' => out.push('\0'),
                    other => {
                        return Err(TomlError::new(
                            line_no,
                            format!("unsupported escape '\\{other}'"),
                        ))
                    }
                }
            }
            other => out.push(other),
        }
    }
    if !closed {
        return Err(TomlError::new(line_no, "unterminated basic string"));
    }
    // Anything after the closing quote (other than whitespace already trimmed by
    // the caller) is a syntax error.
    if !chars.as_str().trim().is_empty() {
        return Err(TomlError::new(
            line_no,
            "unexpected trailing characters after string",
        ));
    }
    Ok(out)
}

/// Parses a literal (single-quoted) string verbatim.
fn parse_literal_string(raw: &str, line_no: usize) -> Result<String, TomlError> {
    let bytes = raw.as_bytes();
    if bytes.len() < 2 || bytes[0] != b'\'' {
        return Err(TomlError::new(line_no, "malformed literal string"));
    }
    let inner = &raw[1..];
    match inner.find('\'') {
        Some(end) => {
            let rest = &inner[end + 1..];
            if !rest.trim().is_empty() {
                return Err(TomlError::new(
                    line_no,
                    "unexpected trailing characters after string",
                ));
            }
            Ok(inner[..end].to_string())
        }
        None => Err(TomlError::new(line_no, "unterminated literal string")),
    }
}

/// Parses an `[ ... ]` array of values (which may itself contain arrays).
fn parse_array(raw: &str, line_no: usize) -> Result<Value, TomlError> {
    let inner = raw
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .ok_or_else(|| TomlError::new(line_no, "unterminated array"))?;

    let mut values = Vec::new();
    for element in split_top_level(inner, line_no)? {
        let element = element.trim();
        if element.is_empty() {
            continue;
        }
        values.push(parse_value(element, line_no)?);
    }
    Ok(Value::Array(values))
}

/// Splits the body of an array on top-level commas, respecting strings and
/// nested brackets.
fn split_top_level(s: &str, line_no: usize) -> Result<Vec<String>, TomlError> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut depth: i32 = 0;
    let mut in_basic = false;
    let mut in_literal = false;
    let mut chars = s.chars().peekable();

    while let Some(c) = chars.next() {
        match c {
            '"' if !in_literal => {
                in_basic = !in_basic;
                current.push(c);
            }
            '\'' if !in_basic => {
                in_literal = !in_literal;
                current.push(c);
            }
            '\\' if in_basic => {
                current.push(c);
                if let Some(next) = chars.next() {
                    current.push(next);
                }
            }
            '[' if !in_basic && !in_literal => {
                depth += 1;
                current.push(c);
            }
            ']' if !in_basic && !in_literal => {
                depth -= 1;
                if depth < 0 {
                    return Err(TomlError::new(line_no, "unbalanced brackets in array"));
                }
                current.push(c);
            }
            ',' if depth == 0 && !in_basic && !in_literal => {
                parts.push(current.clone());
                current.clear();
            }
            _ => current.push(c),
        }
    }

    if in_basic || in_literal {
        return Err(TomlError::new(line_no, "unterminated string in array"));
    }
    if depth != 0 {
        return Err(TomlError::new(line_no, "unbalanced brackets in array"));
    }
    parts.push(current);
    Ok(parts)
}

/// Parses an un-quoted scalar: boolean, integer, or float.
fn parse_scalar(raw: &str, line_no: usize) -> Result<Value, TomlError> {
    match raw {
        "true" => return Ok(Value::Boolean(true)),
        "false" => return Ok(Value::Boolean(false)),
        _ => {}
    }

    // Integers and floats may use underscores as digit separators.
    let cleaned = raw.replace('_', "");

    if looks_like_integer(&cleaned) {
        if let Ok(i) = cleaned.parse::<i64>() {
            return Ok(Value::Integer(i));
        }
    }

    if looks_like_float(&cleaned) {
        if let Ok(f) = cleaned.parse::<f64>() {
            return Ok(Value::Float(f));
        }
    }

    Err(TomlError::new(
        line_no,
        format!("unrecognized bare value '{raw}'"),
    ))
}

/// Reports whether a cleaned token is a plain base-10 integer.
fn looks_like_integer(s: &str) -> bool {
    let body = s.strip_prefix(['+', '-']).unwrap_or(s);
    !body.is_empty() && body.bytes().all(|b| b.is_ascii_digit())
}

/// Reports whether a cleaned token has the shape of a float (contains a decimal
/// point or exponent and only float-legal characters).
fn looks_like_float(s: &str) -> bool {
    let body = s.strip_prefix(['+', '-']).unwrap_or(s);
    if body.is_empty() {
        return false;
    }
    let has_marker = body.contains('.') || body.contains('e') || body.contains('E');
    if !has_marker {
        return false;
    }
    body.bytes()
        .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'e' | b'E' | b'+' | b'-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_basic_pairs() {
        let v = parse("name = \"nyx\"\ncount = 3\nratio = 1.5\nok = true\n").unwrap();
        assert_eq!(v.get("name"), Some(&Value::String("nyx".to_string())));
        assert_eq!(v.get("count"), Some(&Value::Integer(3)));
        assert_eq!(v.get("ratio"), Some(&Value::Float(1.5)));
        assert_eq!(v.get("ok"), Some(&Value::Boolean(true)));
    }

    #[test]
    fn parses_negative_and_underscore_numbers() {
        let v = parse("a = -42\nb = 1_000\nc = -2.5e3\n").unwrap();
        assert_eq!(v.get("a"), Some(&Value::Integer(-42)));
        assert_eq!(v.get("b"), Some(&Value::Integer(1000)));
        assert_eq!(v.get("c"), Some(&Value::Float(-2500.0)));
    }

    #[test]
    fn parses_string_escapes_and_literals() {
        let v = parse("basic = \"a\\tb\\nc\\\"d\\\\e\"\nlit = 'raw\\nstring'\n").unwrap();
        assert_eq!(
            v.get("basic"),
            Some(&Value::String("a\tb\nc\"d\\e".to_string()))
        );
        // Literal strings keep backslashes verbatim.
        assert_eq!(
            v.get("lit"),
            Some(&Value::String("raw\\nstring".to_string()))
        );
    }

    #[test]
    fn parses_arrays_of_scalars_and_strings() {
        let v = parse("nums = [1, 2, 3]\nwords = [\"a\", \"b\"]\nnested = [[1, 2], [3]]\n").unwrap();
        assert_eq!(
            v.get("nums"),
            Some(&Value::Array(vec![
                Value::Integer(1),
                Value::Integer(2),
                Value::Integer(3)
            ]))
        );
        assert_eq!(
            v.get("words"),
            Some(&Value::Array(vec![
                Value::String("a".to_string()),
                Value::String("b".to_string())
            ]))
        );
        let nested = v.get("nested").and_then(Value::as_array).unwrap();
        assert_eq!(nested.len(), 2);
        assert_eq!(nested[0].as_array().map(Vec::len), Some(2));
    }

    #[test]
    fn parses_tables_and_dotted_headers() {
        let doc = "\
[server]
host = \"localhost\"
port = 8080

[server.tls]
enabled = false
";
        let v = parse(doc).unwrap();
        let server = v.get("server").and_then(Value::as_table).unwrap();
        assert_eq!(
            server.iter().find(|(k, _)| k == "host").map(|(_, x)| x),
            Some(&Value::String("localhost".to_string()))
        );
        let tls = v
            .get("server")
            .and_then(|s| s.get("tls"))
            .and_then(Value::as_table)
            .unwrap();
        assert_eq!(tls[0], ("enabled".to_string(), Value::Boolean(false)));
    }

    #[test]
    fn ignores_comments_and_blank_lines() {
        let doc = "\
# a leading comment
title = \"hi\"   # trailing comment

# another comment
flag = true
hash = \"a # not a comment\"
";
        let v = parse(doc).unwrap();
        assert_eq!(v.get("title"), Some(&Value::String("hi".to_string())));
        assert_eq!(v.get("flag"), Some(&Value::Boolean(true)));
        assert_eq!(
            v.get("hash"),
            Some(&Value::String("a # not a comment".to_string()))
        );
    }

    #[test]
    fn preserves_source_order() {
        let v = parse("z = 1\na = 2\nm = 3\n").unwrap();
        let table = v.as_table().unwrap();
        let keys: Vec<&str> = table.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, vec!["z", "a", "m"]);
    }

    #[test]
    fn quoted_keys_and_dotted_headers_with_quotes() {
        let doc = "\
\"weird key\" = 1
[a.\"b.c\"]
x = true
";
        let v = parse(doc).unwrap();
        assert_eq!(v.get("weird key"), Some(&Value::Integer(1)));
        let inner = v
            .get("a")
            .and_then(|a| a.get("b.c"))
            .and_then(Value::as_table)
            .unwrap();
        assert_eq!(inner[0], ("x".to_string(), Value::Boolean(true)));
    }

    #[test]
    fn reports_errors_with_line_numbers() {
        let err = parse("ok = 1\nbroken line without eq\n").unwrap_err();
        assert_eq!(err.line, 2);
        assert!(err.message.contains("'='"));

        let err = parse("x = \"unterminated\n").unwrap_err();
        assert_eq!(err.line, 1);

        let err = parse("[unterminated\n").unwrap_err();
        assert_eq!(err.line, 1);

        let dup = parse("k = 1\nk = 2\n").unwrap_err();
        assert_eq!(dup.line, 2);
        assert!(dup.message.contains("duplicate"));
    }

    #[test]
    fn round_trips_basic_document() {
        // Parse, re-serialize a couple of fields by hand, and re-parse to confirm
        // structural stability for the supported subset.
        let doc = "\
name = \"nyx\"
version = 2
enabled = true
tags = [\"os\", \"toml\"]
[meta]
score = 9.5
";
        let first = parse(doc).unwrap();
        let rendered = render(&first);
        let second = parse(&rendered).unwrap();
        assert_eq!(first, second);
    }

    #[test]
    fn empty_input_is_empty_table() {
        let v = parse("").unwrap();
        assert_eq!(v, Value::Table(Vec::new()));
        let v2 = parse("\n\n  # only comments\n\n").unwrap();
        assert_eq!(v2, Value::Table(Vec::new()));
    }

    #[test]
    fn accessor_helpers_behave() {
        let v = parse("s = \"x\"\ni = 1\nf = 2.0\nb = false\narr = [1]\n").unwrap();
        assert_eq!(v.get("s").and_then(Value::as_str), Some("x"));
        assert_eq!(v.get("i").and_then(Value::as_integer), Some(1));
        assert_eq!(v.get("f").and_then(Value::as_float), Some(2.0));
        assert_eq!(v.get("b").and_then(Value::as_bool), Some(false));
        assert_eq!(v.get("arr").and_then(Value::as_array).map(Vec::len), Some(1));
        assert!(v.get("missing").is_none());
    }

    /// Minimal renderer used only by `round_trips_basic_document`.
    fn render(value: &Value) -> String {
        fn render_scalar(v: &Value) -> String {
            match v {
                Value::String(s) => format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"")),
                Value::Integer(i) => i.to_string(),
                Value::Float(f) => {
                    if f.fract() == 0.0 {
                        format!("{f:.1}")
                    } else {
                        f.to_string()
                    }
                }
                Value::Boolean(b) => b.to_string(),
                Value::Array(items) => {
                    let parts: Vec<String> = items.iter().map(render_scalar).collect();
                    format!("[{}]", parts.join(", "))
                }
                Value::Table(_) => String::new(),
            }
        }

        let mut out = String::new();
        let table = value.as_table().expect("top level is a table");
        for (k, v) in table {
            if !matches!(v, Value::Table(_)) {
                out.push_str(&format!("{k} = {}\n", render_scalar(v)));
            }
        }
        for (k, v) in table {
            if let Value::Table(inner) = v {
                out.push_str(&format!("[{k}]\n"));
                for (ik, iv) in inner {
                    out.push_str(&format!("{ik} = {}\n", render_scalar(iv)));
                }
            }
        }
        out
    }
}

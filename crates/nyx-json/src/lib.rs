//! A tiny, dependency-free JSON parser and serializer for Nyx OS.
//!
//! This crate provides a single [`Value`] type modelling the JSON data model,
//! a [`parse`] function that turns a `&str` into a [`Value`] (rejecting trailing
//! garbage with a positioned [`JsonError`]), and serializers
//! ([`Value::to_string`] and [`Value::to_string_pretty`]) that emit valid JSON.
//!
//! The library is fully deterministic: it contains no wall-clock access, no
//! randomness, and never panics on malformed runtime input.
//!
//! # Example
//!
//! ```
//! use nyx_json::{parse, Value};
//!
//! let value = parse(r#"{ "name": "nyx", "ok": true, "ids": [1, 2, 3] }"#).unwrap();
//! assert_eq!(value.get("name"), Some(&Value::String("nyx".to_string())));
//!
//! // Round-trip back to compact JSON.
//! let text = value.to_string();
//! let reparsed = parse(&text).unwrap();
//! assert_eq!(value, reparsed);
//! ```

#![forbid(unsafe_code)]

use std::fmt;

/// A parsed JSON value.
///
/// Objects preserve insertion order by storing key/value pairs in a `Vec`,
/// which keeps serialization deterministic and avoids pulling in a map
/// dependency.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// The JSON `null` literal.
    Null,
    /// A JSON boolean (`true` / `false`).
    Bool(bool),
    /// A JSON number, stored as an `f64`.
    Number(f64),
    /// A JSON string (already unescaped).
    String(String),
    /// A JSON array.
    Array(Vec<Value>),
    /// A JSON object, preserving key order.
    Object(Vec<(String, Value)>),
}

impl Eq for Value {}

impl Value {
    /// Returns the value associated with `key` if this is an object containing
    /// that key, otherwise `None`.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_json::{parse, Value};
    /// let v = parse(r#"{"a": 1}"#).unwrap();
    /// assert_eq!(v.get("a"), Some(&Value::Number(1.0)));
    /// assert_eq!(v.get("missing"), None);
    /// ```
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Object(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// Returns the element at `index` if this is an array with that index.
    pub fn index(&self, index: usize) -> Option<&Value> {
        match self {
            Value::Array(items) => items.get(index),
            _ => None,
        }
    }

    /// Serializes this value to compact JSON.
    #[allow(clippy::inherent_to_string_shadow_display)]
    pub fn to_string(&self) -> String {
        let mut out = String::new();
        self.write_compact(&mut out);
        out
    }

    /// Serializes this value to pretty-printed JSON using `indent` spaces per
    /// nesting level.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_json::parse;
    /// let v = parse(r#"{"a":[1]}"#).unwrap();
    /// let pretty = v.to_string_pretty(2);
    /// assert_eq!(pretty, "{\n  \"a\": [\n    1\n  ]\n}");
    /// ```
    pub fn to_string_pretty(&self, indent: usize) -> String {
        let mut out = String::new();
        self.write_pretty(&mut out, indent, 0);
        out
    }

    fn write_compact(&self, out: &mut String) {
        match self {
            Value::Null => out.push_str("null"),
            Value::Bool(true) => out.push_str("true"),
            Value::Bool(false) => out.push_str("false"),
            Value::Number(n) => out.push_str(&format_number(*n)),
            Value::String(s) => write_escaped_string(out, s),
            Value::Array(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    item.write_compact(out);
                }
                out.push(']');
            }
            Value::Object(entries) => {
                out.push('{');
                for (i, (k, v)) in entries.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    write_escaped_string(out, k);
                    out.push(':');
                    v.write_compact(out);
                }
                out.push('}');
            }
        }
    }

    fn write_pretty(&self, out: &mut String, indent: usize, level: usize) {
        match self {
            Value::Array(items) if !items.is_empty() => {
                out.push('[');
                out.push('\n');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                        out.push('\n');
                    }
                    push_indent(out, indent, level + 1);
                    item.write_pretty(out, indent, level + 1);
                }
                out.push('\n');
                push_indent(out, indent, level);
                out.push(']');
            }
            Value::Object(entries) if !entries.is_empty() => {
                out.push('{');
                out.push('\n');
                for (i, (k, v)) in entries.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                        out.push('\n');
                    }
                    push_indent(out, indent, level + 1);
                    write_escaped_string(out, k);
                    out.push_str(": ");
                    v.write_pretty(out, indent, level + 1);
                }
                out.push('\n');
                push_indent(out, indent, level);
                out.push('}');
            }
            // Empty containers and scalars render the same as compact.
            _ => self.write_compact(out),
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = String::new();
        self.write_compact(&mut out);
        f.write_str(&out)
    }
}

fn push_indent(out: &mut String, indent: usize, level: usize) {
    for _ in 0..(indent * level) {
        out.push(' ');
    }
}

/// Formats an `f64` as JSON. Non-finite values (NaN/Infinity) are not valid
/// JSON, so they are emitted as `null` to keep output well-formed.
fn format_number(n: f64) -> String {
    if !n.is_finite() {
        return "null".to_string();
    }
    if n == n.trunc() && n.abs() < 1e16 {
        // Render integral values without a trailing ".0".
        format!("{}", n as i64)
    } else {
        format!("{}", n)
    }
}

fn write_escaped_string(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// The kind of error produced while parsing JSON.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorKind {
    /// Input ended before a complete value was parsed.
    UnexpectedEof,
    /// A character was encountered that is not valid at this position.
    UnexpectedChar(char),
    /// Valid JSON was parsed but extra, non-whitespace input followed it.
    TrailingGarbage,
    /// A string escape sequence (`\x` / `\uXXXX`) was malformed.
    InvalidEscape,
    /// A number literal could not be parsed as an `f64`.
    InvalidNumber,
    /// A `\uXXXX` surrogate pair was malformed or incomplete.
    InvalidUnicode,
    /// A control character appeared unescaped inside a string.
    ControlCharInString,
    /// Maximum nesting depth was exceeded (guards against stack overflow).
    DepthExceeded,
}

/// An error produced by [`parse`], carrying the byte position at which the
/// problem was detected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonError {
    /// What went wrong.
    pub kind: ErrorKind,
    /// The 0-based byte offset into the input where the error was detected.
    pub position: usize,
}

impl JsonError {
    fn new(kind: ErrorKind, position: usize) -> Self {
        JsonError { kind, position }
    }
}

impl fmt::Display for JsonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            ErrorKind::UnexpectedEof => {
                write!(f, "unexpected end of input at byte {}", self.position)
            }
            ErrorKind::UnexpectedChar(c) => {
                write!(f, "unexpected character {:?} at byte {}", c, self.position)
            }
            ErrorKind::TrailingGarbage => {
                write!(f, "trailing characters after value at byte {}", self.position)
            }
            ErrorKind::InvalidEscape => {
                write!(f, "invalid escape sequence at byte {}", self.position)
            }
            ErrorKind::InvalidNumber => {
                write!(f, "invalid number at byte {}", self.position)
            }
            ErrorKind::InvalidUnicode => {
                write!(f, "invalid unicode escape at byte {}", self.position)
            }
            ErrorKind::ControlCharInString => {
                write!(f, "unescaped control character in string at byte {}", self.position)
            }
            ErrorKind::DepthExceeded => {
                write!(f, "maximum nesting depth exceeded at byte {}", self.position)
            }
        }
    }
}

impl std::error::Error for JsonError {}

/// Maximum nesting depth allowed by [`parse`]. This bounds recursion so that
/// adversarial deeply-nested input cannot overflow the stack.
const MAX_DEPTH: usize = 128;

/// Parses a complete JSON document from `input`.
///
/// Surrounding whitespace is allowed. Any non-whitespace content after the
/// top-level value is rejected with [`ErrorKind::TrailingGarbage`].
///
/// # Example
///
/// ```
/// use nyx_json::{parse, Value};
/// assert_eq!(parse("  true ").unwrap(), Value::Bool(true));
/// assert!(parse("true false").is_err());
/// ```
pub fn parse(input: &str) -> Result<Value, JsonError> {
    let mut parser = Parser::new(input);
    parser.skip_whitespace();
    let value = parser.parse_value(0)?;
    parser.skip_whitespace();
    if parser.pos < parser.bytes.len() {
        return Err(JsonError::new(ErrorKind::TrailingGarbage, parser.pos));
    }
    Ok(value)
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(input: &'a str) -> Self {
        Parser {
            bytes: input.as_bytes(),
            pos: 0,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn skip_whitespace(&mut self) {
        while let Some(b) = self.peek() {
            match b {
                b' ' | b'\t' | b'\n' | b'\r' => self.pos += 1,
                _ => break,
            }
        }
    }

    fn parse_value(&mut self, depth: usize) -> Result<Value, JsonError> {
        if depth >= MAX_DEPTH {
            return Err(JsonError::new(ErrorKind::DepthExceeded, self.pos));
        }
        match self.peek() {
            None => Err(JsonError::new(ErrorKind::UnexpectedEof, self.pos)),
            Some(b'{') => self.parse_object(depth),
            Some(b'[') => self.parse_array(depth),
            Some(b'"') => Ok(Value::String(self.parse_string()?)),
            Some(b't') => self.parse_literal("true", Value::Bool(true)),
            Some(b'f') => self.parse_literal("false", Value::Bool(false)),
            Some(b'n') => self.parse_literal("null", Value::Null),
            Some(b'-') | Some(b'0'..=b'9') => self.parse_number(),
            Some(other) => Err(JsonError::new(
                ErrorKind::UnexpectedChar(other as char),
                self.pos,
            )),
        }
    }

    fn parse_literal(&mut self, literal: &str, value: Value) -> Result<Value, JsonError> {
        let lit = literal.as_bytes();
        let end = self.pos + lit.len();
        if end <= self.bytes.len() && &self.bytes[self.pos..end] == lit {
            self.pos = end;
            Ok(value)
        } else {
            // Report the first character that diverges (or EOF).
            for (i, &expected) in lit.iter().enumerate() {
                match self.bytes.get(self.pos + i) {
                    None => return Err(JsonError::new(ErrorKind::UnexpectedEof, self.pos + i)),
                    Some(&actual) if actual != expected => {
                        return Err(JsonError::new(
                            ErrorKind::UnexpectedChar(actual as char),
                            self.pos + i,
                        ));
                    }
                    _ => {}
                }
            }
            Err(JsonError::new(ErrorKind::UnexpectedEof, self.pos))
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<Value, JsonError> {
        // Consume '{'.
        self.pos += 1;
        let mut entries: Vec<(String, Value)> = Vec::new();
        self.skip_whitespace();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(Value::Object(entries));
        }
        loop {
            self.skip_whitespace();
            match self.peek() {
                Some(b'"') => {}
                None => return Err(JsonError::new(ErrorKind::UnexpectedEof, self.pos)),
                Some(other) => {
                    return Err(JsonError::new(
                        ErrorKind::UnexpectedChar(other as char),
                        self.pos,
                    ))
                }
            }
            let key = self.parse_string()?;
            self.skip_whitespace();
            match self.peek() {
                Some(b':') => self.pos += 1,
                None => return Err(JsonError::new(ErrorKind::UnexpectedEof, self.pos)),
                Some(other) => {
                    return Err(JsonError::new(
                        ErrorKind::UnexpectedChar(other as char),
                        self.pos,
                    ))
                }
            }
            self.skip_whitespace();
            let value = self.parse_value(depth + 1)?;
            entries.push((key, value));
            self.skip_whitespace();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                    continue;
                }
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(Value::Object(entries));
                }
                None => return Err(JsonError::new(ErrorKind::UnexpectedEof, self.pos)),
                Some(other) => {
                    return Err(JsonError::new(
                        ErrorKind::UnexpectedChar(other as char),
                        self.pos,
                    ))
                }
            }
        }
    }

    fn parse_array(&mut self, depth: usize) -> Result<Value, JsonError> {
        // Consume '['.
        self.pos += 1;
        let mut items: Vec<Value> = Vec::new();
        self.skip_whitespace();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(Value::Array(items));
        }
        loop {
            self.skip_whitespace();
            let value = self.parse_value(depth + 1)?;
            items.push(value);
            self.skip_whitespace();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                    continue;
                }
                Some(b']') => {
                    self.pos += 1;
                    return Ok(Value::Array(items));
                }
                None => return Err(JsonError::new(ErrorKind::UnexpectedEof, self.pos)),
                Some(other) => {
                    return Err(JsonError::new(
                        ErrorKind::UnexpectedChar(other as char),
                        self.pos,
                    ))
                }
            }
        }
    }

    fn parse_string(&mut self) -> Result<String, JsonError> {
        // Consume opening '"'.
        self.pos += 1;
        let mut result = String::new();
        loop {
            let start = self.pos;
            let b = match self.peek() {
                Some(b) => b,
                None => return Err(JsonError::new(ErrorKind::UnexpectedEof, self.pos)),
            };
            match b {
                b'"' => {
                    self.pos += 1;
                    return Ok(result);
                }
                b'\\' => {
                    self.pos += 1;
                    self.parse_escape(&mut result, start)?;
                }
                0x00..=0x1F => {
                    return Err(JsonError::new(ErrorKind::ControlCharInString, self.pos));
                }
                _ => {
                    // Decode a single UTF-8 scalar starting at this byte.
                    let ch = self.next_utf8_char()?;
                    result.push(ch);
                }
            }
        }
    }

    /// Decodes one UTF-8 encoded character at `self.pos`, advancing past it.
    fn next_utf8_char(&mut self) -> Result<char, JsonError> {
        let remaining = &self.bytes[self.pos..];
        // The parser only ever holds a valid &str, so this slice is valid
        // UTF-8; find the char by re-slicing through std::str.
        let s = match std::str::from_utf8(remaining) {
            Ok(s) => s,
            Err(_) => {
                return Err(JsonError::new(ErrorKind::UnexpectedChar('\u{fffd}'), self.pos));
            }
        };
        match s.chars().next() {
            Some(ch) => {
                self.pos += ch.len_utf8();
                Ok(ch)
            }
            None => Err(JsonError::new(ErrorKind::UnexpectedEof, self.pos)),
        }
    }

    fn parse_escape(&mut self, out: &mut String, escape_start: usize) -> Result<(), JsonError> {
        let b = match self.peek() {
            Some(b) => b,
            None => return Err(JsonError::new(ErrorKind::UnexpectedEof, self.pos)),
        };
        match b {
            b'"' => {
                out.push('"');
                self.pos += 1;
            }
            b'\\' => {
                out.push('\\');
                self.pos += 1;
            }
            b'/' => {
                out.push('/');
                self.pos += 1;
            }
            b'b' => {
                out.push('\u{08}');
                self.pos += 1;
            }
            b'f' => {
                out.push('\u{0c}');
                self.pos += 1;
            }
            b'n' => {
                out.push('\n');
                self.pos += 1;
            }
            b'r' => {
                out.push('\r');
                self.pos += 1;
            }
            b't' => {
                out.push('\t');
                self.pos += 1;
            }
            b'u' => {
                self.pos += 1;
                self.parse_unicode_escape(out, escape_start)?;
            }
            _ => {
                return Err(JsonError::new(ErrorKind::InvalidEscape, escape_start));
            }
        }
        Ok(())
    }

    fn parse_unicode_escape(&mut self, out: &mut String, escape_start: usize) -> Result<(), JsonError> {
        let first = self.read_hex4(escape_start)?;
        if (0xD800..=0xDBFF).contains(&first) {
            // High surrogate: must be followed by \uXXXX low surrogate.
            if self.peek() != Some(b'\\') {
                return Err(JsonError::new(ErrorKind::InvalidUnicode, self.pos));
            }
            self.pos += 1;
            if self.peek() != Some(b'u') {
                return Err(JsonError::new(ErrorKind::InvalidUnicode, self.pos));
            }
            self.pos += 1;
            let second = self.read_hex4(escape_start)?;
            if !(0xDC00..=0xDFFF).contains(&second) {
                return Err(JsonError::new(ErrorKind::InvalidUnicode, escape_start));
            }
            let combined =
                0x10000 + (((first - 0xD800) as u32) << 10) + (second - 0xDC00) as u32;
            match char::from_u32(combined) {
                Some(ch) => out.push(ch),
                None => return Err(JsonError::new(ErrorKind::InvalidUnicode, escape_start)),
            }
        } else if (0xDC00..=0xDFFF).contains(&first) {
            // Unpaired low surrogate.
            return Err(JsonError::new(ErrorKind::InvalidUnicode, escape_start));
        } else {
            match char::from_u32(first as u32) {
                Some(ch) => out.push(ch),
                None => return Err(JsonError::new(ErrorKind::InvalidUnicode, escape_start)),
            }
        }
        Ok(())
    }

    fn read_hex4(&mut self, escape_start: usize) -> Result<u16, JsonError> {
        let mut value: u16 = 0;
        for _ in 0..4 {
            let b = match self.peek() {
                Some(b) => b,
                None => return Err(JsonError::new(ErrorKind::InvalidUnicode, self.pos)),
            };
            let digit = match b {
                b'0'..=b'9' => (b - b'0') as u16,
                b'a'..=b'f' => (b - b'a' + 10) as u16,
                b'A'..=b'F' => (b - b'A' + 10) as u16,
                _ => return Err(JsonError::new(ErrorKind::InvalidUnicode, escape_start)),
            };
            value = value * 16 + digit;
            self.pos += 1;
        }
        Ok(value)
    }

    fn parse_number(&mut self) -> Result<Value, JsonError> {
        let start = self.pos;

        if self.peek() == Some(b'-') {
            self.pos += 1;
        }

        // Integer part: either a single 0 or [1-9][0-9]*.
        match self.peek() {
            Some(b'0') => {
                self.pos += 1;
            }
            Some(b'1'..=b'9') => {
                self.pos += 1;
                self.consume_digits();
            }
            _ => return Err(JsonError::new(ErrorKind::InvalidNumber, start)),
        }

        // Fractional part.
        if self.peek() == Some(b'.') {
            self.pos += 1;
            match self.peek() {
                Some(b'0'..=b'9') => self.consume_digits(),
                _ => return Err(JsonError::new(ErrorKind::InvalidNumber, start)),
            }
        }

        // Exponent part.
        if matches!(self.peek(), Some(b'e') | Some(b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+') | Some(b'-')) {
                self.pos += 1;
            }
            match self.peek() {
                Some(b'0'..=b'9') => self.consume_digits(),
                _ => return Err(JsonError::new(ErrorKind::InvalidNumber, start)),
            }
        }

        let slice = &self.bytes[start..self.pos];
        // The slice is composed solely of ASCII number characters.
        let text = match std::str::from_utf8(slice) {
            Ok(t) => t,
            Err(_) => return Err(JsonError::new(ErrorKind::InvalidNumber, start)),
        };
        match text.parse::<f64>() {
            Ok(n) => Ok(Value::Number(n)),
            Err(_) => Err(JsonError::new(ErrorKind::InvalidNumber, start)),
        }
    }

    fn consume_digits(&mut self) {
        while let Some(b'0'..=b'9') = self.peek() {
            self.pos += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_primitives() {
        assert_eq!(parse("null").unwrap(), Value::Null);
        assert_eq!(parse("true").unwrap(), Value::Bool(true));
        assert_eq!(parse("false").unwrap(), Value::Bool(false));
        assert_eq!(parse("  42 ").unwrap(), Value::Number(42.0));
        assert_eq!(parse("\"hi\"").unwrap(), Value::String("hi".to_string()));
    }

    #[test]
    fn parse_numbers_variants() {
        assert_eq!(parse("0").unwrap(), Value::Number(0.0));
        assert_eq!(parse("-0").unwrap(), Value::Number(0.0));
        assert_eq!(parse("123").unwrap(), Value::Number(123.0));
        assert_eq!(parse("-17").unwrap(), Value::Number(-17.0));
        assert_eq!(parse("3.14").unwrap(), Value::Number(3.14));
        assert_eq!(parse("1e3").unwrap(), Value::Number(1000.0));
        assert_eq!(parse("2.5E-2").unwrap(), Value::Number(0.025));
        assert_eq!(parse("1.0e+2").unwrap(), Value::Number(100.0));
    }

    #[test]
    fn parse_invalid_numbers_error() {
        // Leading zeros, bare signs, trailing dots, and missing exponents
        // must all be rejected as invalid JSON.
        assert!(matches!(
            parse("01").unwrap_err().kind,
            ErrorKind::TrailingGarbage
        ));
        assert!(parse("-").is_err());
        assert!(parse("1.").is_err());
        assert!(parse(".5").is_err());
        assert!(parse("1e").is_err());
        assert!(parse("+1").is_err());
    }

    #[test]
    fn parse_string_escapes() {
        let v = parse(r#""line\nbreak\ttab\"quote\\slash""#).unwrap();
        assert_eq!(
            v,
            Value::String("line\nbreak\ttab\"quote\\slash".to_string())
        );
    }

    #[test]
    fn parse_unicode_escapes() {
        // Basic BMP escape.
        assert_eq!(parse(r#""A""#).unwrap(), Value::String("A".to_string()));
        // Surrogate pair for U+1F600 (grinning face emoji).
        assert_eq!(
            parse(r#""😀""#).unwrap(),
            Value::String("\u{1F600}".to_string())
        );
        // Unpaired high surrogate is an error.
        assert!(matches!(
            parse(r#""\uD83D""#).unwrap_err().kind,
            ErrorKind::InvalidUnicode
        ));
        // Bad hex digit.
        assert!(matches!(
            parse(r#""\u00ZZ""#).unwrap_err().kind,
            ErrorKind::InvalidUnicode
        ));
    }

    #[test]
    fn parse_nested_structures() {
        let input = r#"
            {
                "name": "nyx",
                "version": 1,
                "tags": ["os", "tiny", null],
                "meta": { "stable": false, "score": 9.5 }
            }
        "#;
        let v = parse(input).unwrap();
        assert_eq!(v.get("name"), Some(&Value::String("nyx".to_string())));
        assert_eq!(v.get("version"), Some(&Value::Number(1.0)));
        let tags = v.get("tags").unwrap();
        assert_eq!(tags.index(0), Some(&Value::String("os".to_string())));
        assert_eq!(tags.index(2), Some(&Value::Null));
        let meta = v.get("meta").unwrap();
        assert_eq!(meta.get("stable"), Some(&Value::Bool(false)));
        assert_eq!(meta.get("score"), Some(&Value::Number(9.5)));
    }

    #[test]
    fn parse_empty_containers() {
        assert_eq!(parse("[]").unwrap(), Value::Array(vec![]));
        assert_eq!(parse("{}").unwrap(), Value::Object(vec![]));
        assert_eq!(parse("  [ ]  ").unwrap(), Value::Array(vec![]));
    }

    #[test]
    fn trailing_garbage_is_rejected() {
        let err = parse("true false").unwrap_err();
        assert_eq!(err.kind, ErrorKind::TrailingGarbage);
        assert_eq!(err.position, 5);

        let err2 = parse("[1,2]x").unwrap_err();
        assert_eq!(err2.kind, ErrorKind::TrailingGarbage);
        assert_eq!(err2.position, 5);
    }

    #[test]
    fn structural_errors_report_position() {
        // Missing closing bracket -> EOF.
        assert!(matches!(
            parse("[1, 2").unwrap_err().kind,
            ErrorKind::UnexpectedEof
        ));
        // Missing colon in object.
        assert!(matches!(
            parse(r#"{"a" 1}"#).unwrap_err().kind,
            ErrorKind::UnexpectedChar(_)
        ));
        // Trailing comma.
        assert!(parse("[1,]").is_err());
        // Empty input.
        assert!(matches!(
            parse("   ").unwrap_err().kind,
            ErrorKind::UnexpectedEof
        ));
    }

    #[test]
    fn unescaped_control_char_in_string_errors() {
        // A raw newline (0x0A) inside a string literal is invalid.
        let input = "\"bad\nstring\"";
        assert!(matches!(
            parse(input).unwrap_err().kind,
            ErrorKind::ControlCharInString
        ));
    }

    #[test]
    fn serialize_compact() {
        let v = parse(r#"{"a":1,"b":[true,null,"x"]}"#).unwrap();
        assert_eq!(v.to_string(), r#"{"a":1,"b":[true,null,"x"]}"#);
        // Display impl matches to_string.
        assert_eq!(format!("{}", v), r#"{"a":1,"b":[true,null,"x"]}"#);
    }

    #[test]
    fn serialize_escapes_strings() {
        let v = Value::String("a\"b\\c\nd\te".to_string());
        assert_eq!(v.to_string(), r#""a\"b\\c\nd\te""#);
    }

    #[test]
    fn serialize_pretty() {
        let v = parse(r#"{"a":[1,2],"b":{}}"#).unwrap();
        let pretty = v.to_string_pretty(2);
        let expected = "{\n  \"a\": [\n    1,\n    2\n  ],\n  \"b\": {}\n}";
        assert_eq!(pretty, expected);
    }

    #[test]
    fn number_formatting_round_trips() {
        // Integral floats serialize without ".0".
        assert_eq!(Value::Number(5.0).to_string(), "5");
        assert_eq!(Value::Number(-12.0).to_string(), "-12");
        assert_eq!(Value::Number(0.5).to_string(), "0.5");
        // Non-finite values fall back to null to stay valid JSON.
        assert_eq!(Value::Number(f64::NAN).to_string(), "null");
        assert_eq!(Value::Number(f64::INFINITY).to_string(), "null");
    }

    #[test]
    fn round_trip_nested() {
        let input = r#"{"users":[{"id":1,"name":"a\nb","active":true},{"id":2,"tags":["x","y"],"score":3.5}],"count":2,"note":null}"#;
        let value = parse(input).unwrap();
        let serialized = value.to_string();
        let reparsed = parse(&serialized).unwrap();
        assert_eq!(value, reparsed);
        // Pretty output must also round-trip back to the same value.
        let pretty = value.to_string_pretty(4);
        let reparsed_pretty = parse(&pretty).unwrap();
        assert_eq!(value, reparsed_pretty);
    }

    #[test]
    fn deep_nesting_is_bounded() {
        // Build input nested past MAX_DEPTH; parsing must error, not overflow.
        let depth = MAX_DEPTH + 50;
        let mut input = String::new();
        for _ in 0..depth {
            input.push('[');
        }
        for _ in 0..depth {
            input.push(']');
        }
        assert!(matches!(
            parse(&input).unwrap_err().kind,
            ErrorKind::DepthExceeded
        ));
    }

    #[test]
    fn get_and_index_on_wrong_types() {
        let n = Value::Number(1.0);
        assert_eq!(n.get("x"), None);
        assert_eq!(n.index(0), None);
        let arr = Value::Array(vec![Value::Bool(true)]);
        assert_eq!(arr.index(0), Some(&Value::Bool(true)));
        assert_eq!(arr.index(5), None);
    }

    #[test]
    fn error_display_is_readable() {
        let err = parse("true x").unwrap_err();
        let text = format!("{}", err);
        assert!(text.contains("trailing"));
        assert!(text.contains('5'));
    }
}

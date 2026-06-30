#![forbid(unsafe_code)]
//! `nyx-ini` is a small, deterministic INI configuration parser and serializer
//! built on pure `std` with zero external dependencies.
//!
//! An [`Ini`] document is an ordered collection of [`Section`]s, each holding an
//! ordered list of key/value string pairs. Parsing supports `[section]` headers,
//! `key = value` entries (whitespace trimmed, values may themselves contain `=`),
//! `;` and `#` comments, blank lines, and keys that appear before any section
//! header (these land in the default section named `""`).
//!
//! Parsing is fallible: malformed lines (for example a non-comment line lacking a
//! `=`, or an empty section header) are reported as an [`IniError`] rather than
//! causing a panic.
//!
//! # Examples
//!
//! ```
//! use nyx_ini::Ini;
//!
//! let text = "\
//! ; a comment
//! root_key = root_value
//!
//! [server]
//! host = localhost
//! port = 8080
//! url = http://localhost:8080/?a=1
//! ";
//!
//! let mut ini = Ini::parse(text).expect("valid ini");
//!
//! assert_eq!(ini.get("", "root_key"), Some("root_value"));
//! assert_eq!(ini.get("server", "host"), Some("localhost"));
//! // Values may contain '='.
//! assert_eq!(ini.get("server", "url"), Some("http://localhost:8080/?a=1"));
//!
//! // Mutate and read back.
//! ini.set("server", "port", "9090");
//! assert_eq!(ini.get("server", "port"), Some("9090"));
//!
//! // Round-trips back to text.
//! let rendered = ini.to_string();
//! let reparsed = Ini::parse(&rendered).expect("round trip");
//! assert_eq!(reparsed.get("server", "port"), Some("9090"));
//! ```

use std::fmt;

/// The name of the default section that holds keys appearing before any
/// `[section]` header.
pub const DEFAULT_SECTION: &str = "";

/// An error produced while parsing INI text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IniError {
    /// A non-comment, non-blank line did not contain a `=` separator.
    ///
    /// The first field is the 1-based line number; the second is the offending
    /// line's content (trimmed).
    MissingEquals(usize, String),
    /// A section header was malformed (for example `[]` or `[unterminated`).
    ///
    /// The first field is the 1-based line number; the second is the offending
    /// line's content (trimmed).
    MalformedSection(usize, String),
    /// A `key = value` line had an empty key (for example `= value`).
    ///
    /// The first field is the 1-based line number; the second is the offending
    /// line's content (trimmed).
    EmptyKey(usize, String),
}

impl fmt::Display for IniError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            IniError::MissingEquals(line, content) => {
                write!(f, "line {line}: missing '=' separator in `{content}`")
            }
            IniError::MalformedSection(line, content) => {
                write!(f, "line {line}: malformed section header `{content}`")
            }
            IniError::EmptyKey(line, content) => {
                write!(f, "line {line}: empty key in `{content}`")
            }
        }
    }
}

impl std::error::Error for IniError {}

/// A single named section containing an ordered list of key/value pairs.
///
/// Keys preserve insertion order. Setting an existing key updates its value in
/// place rather than appending a duplicate.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Section {
    name: String,
    entries: Vec<(String, String)>,
}

impl Section {
    /// Creates a new, empty section with the given name.
    pub fn new(name: impl Into<String>) -> Self {
        Section {
            name: name.into(),
            entries: Vec::new(),
        }
    }

    /// Returns the section's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns the value for `key`, if present.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    /// Sets `key` to `value`, updating in place if it already exists, otherwise
    /// appending it. Returns the previous value, if any.
    pub fn set(&mut self, key: impl Into<String>, value: impl Into<String>) -> Option<String> {
        let key = key.into();
        let value = value.into();
        if let Some(slot) = self.entries.iter_mut().find(|(k, _)| *k == key) {
            Some(std::mem::replace(&mut slot.1, value))
        } else {
            self.entries.push((key, value));
            None
        }
    }

    /// Removes `key`, returning its value if it was present.
    pub fn remove(&mut self, key: &str) -> Option<String> {
        if let Some(pos) = self.entries.iter().position(|(k, _)| k == key) {
            Some(self.entries.remove(pos).1)
        } else {
            None
        }
    }

    /// Returns the number of key/value pairs in the section.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` if the section has no key/value pairs.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns an iterator over the section's `(key, value)` pairs in insertion
    /// order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.entries.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }
}

/// An ordered INI document made of [`Section`]s.
///
/// Sections preserve insertion order. The default section (name `""`) is created
/// lazily the first time a top-level key is written or parsed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Ini {
    sections: Vec<Section>,
}

impl Ini {
    /// Creates a new, empty document.
    pub fn new() -> Self {
        Ini {
            sections: Vec::new(),
        }
    }

    /// Parses INI text into an [`Ini`] document.
    ///
    /// # Errors
    ///
    /// Returns an [`IniError`] if a line cannot be interpreted: a malformed
    /// section header, a `key = value` line with no `=`, or one with an empty
    /// key.
    pub fn parse(input: &str) -> Result<Ini, IniError> {
        let mut ini = Ini::new();
        // Tracks the section that subsequent keys belong to. `None` means we
        // have not yet seen any content destined for a section, so top-level
        // keys go to the default section.
        let mut current = String::from(DEFAULT_SECTION);

        for (idx, raw_line) in input.lines().enumerate() {
            let line_no = idx + 1;
            let line = raw_line.trim();

            if line.is_empty() {
                continue;
            }

            // Comments: a line whose first non-whitespace char is ';' or '#'.
            if line.starts_with(';') || line.starts_with('#') {
                continue;
            }

            if line.starts_with('[') {
                if !line.ends_with(']') || line.len() < 3 {
                    return Err(IniError::MalformedSection(line_no, line.to_string()));
                }
                let name = line[1..line.len() - 1].trim();
                if name.is_empty() {
                    return Err(IniError::MalformedSection(line_no, line.to_string()));
                }
                current = name.to_string();
                // Ensure the section exists even if it has no entries.
                ini.ensure_section(&current);
                continue;
            }

            // A normal `key = value` entry. Split on the first '=' so values may
            // contain additional '=' characters.
            let eq = line.find('=').ok_or_else(|| {
                IniError::MissingEquals(line_no, line.to_string())
            })?;
            let key = line[..eq].trim();
            let value = line[eq + 1..].trim();
            if key.is_empty() {
                return Err(IniError::EmptyKey(line_no, line.to_string()));
            }
            ini.set(&current, key, value);
        }

        Ok(ini)
    }

    /// Returns the value for `key` within `section`, if both exist.
    pub fn get(&self, section: &str, key: &str) -> Option<&str> {
        self.section(section).and_then(|s| s.get(key))
    }

    /// Sets `key` to `value` within `section`, creating the section if needed.
    /// Returns the previous value, if any.
    pub fn set(
        &mut self,
        section: &str,
        key: impl Into<String>,
        value: impl Into<String>,
    ) -> Option<String> {
        let sec = self.ensure_section(section);
        sec.set(key, value)
    }

    /// Returns a reference to the named section, if it exists.
    pub fn section(&self, name: &str) -> Option<&Section> {
        self.sections.iter().find(|s| s.name == name)
    }

    /// Returns a mutable reference to the named section, if it exists.
    pub fn section_mut(&mut self, name: &str) -> Option<&mut Section> {
        self.sections.iter_mut().find(|s| s.name == name)
    }

    /// Returns an iterator over all sections in insertion order.
    pub fn sections(&self) -> impl Iterator<Item = &Section> {
        self.sections.iter()
    }

    /// Returns the number of sections in the document.
    pub fn len(&self) -> usize {
        self.sections.len()
    }

    /// Returns `true` if the document has no sections.
    pub fn is_empty(&self) -> bool {
        self.sections.is_empty()
    }

    /// Removes the named section, returning it if it was present.
    pub fn remove_section(&mut self, name: &str) -> Option<Section> {
        if let Some(pos) = self.sections.iter().position(|s| s.name == name) {
            Some(self.sections.remove(pos))
        } else {
            None
        }
    }

    /// Returns the named section, inserting an empty one if it does not exist.
    fn ensure_section(&mut self, name: &str) -> &mut Section {
        if let Some(pos) = self.sections.iter().position(|s| s.name == name) {
            &mut self.sections[pos]
        } else {
            self.sections.push(Section::new(name));
            self.sections
                .last_mut()
                .expect("section was just pushed")
        }
    }
}

impl fmt::Display for Ini {
    /// Renders the document back to INI text.
    ///
    /// The default section's entries (if any) are emitted first without a
    /// header. Each subsequent section is preceded by a blank line and a
    /// `[name]` header.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut first_block = true;

        for section in &self.sections {
            let is_default = section.name == DEFAULT_SECTION;

            // Skip an empty default section entirely so round-tripping does not
            // introduce noise.
            if is_default && section.is_empty() {
                continue;
            }

            if !first_block {
                writeln!(f)?;
            }
            first_block = false;

            if !is_default {
                writeln!(f, "[{}]", section.name)?;
            }

            for (key, value) in section.iter() {
                writeln!(f, "{key} = {value}")?;
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sections_and_keys() {
        let text = "[a]\nx = 1\ny = 2\n[b]\nz = 3\n";
        let ini = Ini::parse(text).unwrap();
        assert_eq!(ini.get("a", "x"), Some("1"));
        assert_eq!(ini.get("a", "y"), Some("2"));
        assert_eq!(ini.get("b", "z"), Some("3"));
        assert_eq!(ini.len(), 2);
    }

    #[test]
    fn keys_before_section_go_to_default() {
        let text = "top = hello\n[s]\nk = v\n";
        let ini = Ini::parse(text).unwrap();
        assert_eq!(ini.get(DEFAULT_SECTION, "top"), Some("hello"));
        assert_eq!(ini.get("", "top"), Some("hello"));
        assert_eq!(ini.get("s", "k"), Some("v"));
    }

    #[test]
    fn trims_whitespace_around_keys_and_values() {
        let text = "[s]\n   key   =    spaced value   \n";
        let ini = Ini::parse(text).unwrap();
        assert_eq!(ini.get("s", "key"), Some("spaced value"));
    }

    #[test]
    fn values_may_contain_equals() {
        let text = "[s]\nurl = http://h/?a=1&b=2\n";
        let ini = Ini::parse(text).unwrap();
        assert_eq!(ini.get("s", "url"), Some("http://h/?a=1&b=2"));
    }

    #[test]
    fn comments_and_blank_lines_are_ignored() {
        let text = "; comment\n# another\n\n[s]\n\n; inline-ish\nk = v\n";
        let ini = Ini::parse(text).unwrap();
        assert_eq!(ini.len(), 1);
        assert_eq!(ini.get("s", "k"), Some("v"));
    }

    #[test]
    fn missing_equals_is_an_error() {
        let text = "[s]\nbroken line\n";
        let err = Ini::parse(text).unwrap_err();
        assert_eq!(
            err,
            IniError::MissingEquals(2, "broken line".to_string())
        );
    }

    #[test]
    fn empty_key_is_an_error() {
        let text = "[s]\n= value\n";
        let err = Ini::parse(text).unwrap_err();
        assert_eq!(err, IniError::EmptyKey(2, "= value".to_string()));
    }

    #[test]
    fn malformed_section_headers_are_errors() {
        assert_eq!(
            Ini::parse("[]\n").unwrap_err(),
            IniError::MalformedSection(1, "[]".to_string())
        );
        assert_eq!(
            Ini::parse("[unterminated\n").unwrap_err(),
            IniError::MalformedSection(1, "[unterminated".to_string())
        );
        assert_eq!(
            Ini::parse("[   ]\n").unwrap_err(),
            IniError::MalformedSection(1, "[   ]".to_string())
        );
    }

    #[test]
    fn set_updates_in_place_and_preserves_order() {
        let mut ini = Ini::new();
        ini.set("s", "a", "1");
        ini.set("s", "b", "2");
        let prev = ini.set("s", "a", "10");
        assert_eq!(prev, Some("1".to_string()));
        let sec = ini.section("s").unwrap();
        let collected: Vec<(&str, &str)> = sec.iter().collect();
        assert_eq!(collected, vec![("a", "10"), ("b", "2")]);
    }

    #[test]
    fn round_trips_through_to_string() {
        let text = "root = r\n\n[server]\nhost = localhost\nport = 8080\n";
        let ini = Ini::parse(text).unwrap();
        let rendered = ini.to_string();
        let reparsed = Ini::parse(&rendered).unwrap();
        assert_eq!(ini, reparsed);
        assert_eq!(reparsed.get("", "root"), Some("r"));
        assert_eq!(reparsed.get("server", "host"), Some("localhost"));
    }

    #[test]
    fn to_string_emits_default_section_without_header() {
        let mut ini = Ini::new();
        ini.set("", "top", "1");
        ini.set("s", "k", "v");
        let rendered = ini.to_string();
        assert_eq!(rendered, "top = 1\n\n[s]\nk = v\n");
    }

    #[test]
    fn empty_section_header_is_preserved() {
        let text = "[empty]\n[s]\nk = v\n";
        let ini = Ini::parse(text).unwrap();
        assert!(ini.section("empty").is_some());
        assert_eq!(ini.section("empty").unwrap().len(), 0);
    }

    #[test]
    fn remove_section_and_key() {
        let mut ini = Ini::parse("[s]\na = 1\nb = 2\n").unwrap();
        let removed = ini.section_mut("s").unwrap().remove("a");
        assert_eq!(removed, Some("1".to_string()));
        assert_eq!(ini.get("s", "a"), None);
        let sec = ini.remove_section("s").unwrap();
        assert_eq!(sec.name(), "s");
        assert!(ini.section("s").is_none());
    }

    #[test]
    fn display_error_messages_are_informative() {
        let err = IniError::MissingEquals(7, "oops".to_string());
        let msg = err.to_string();
        assert!(msg.contains("line 7"));
        assert!(msg.contains("oops"));
    }
}

//! Keyboard shortcut model for Nyx OS.
//!
//! This crate provides a small, dependency-free vocabulary for describing and
//! parsing keyboard shortcuts:
//!
//! - [`Key`] — a named non-text key ([`Key::Enter`], [`Key::Esc`], arrows,
//!   function keys) or a printable [`Key::Char`].
//! - [`Mods`] — a bitflag-like set of modifier keys (cmd, ctrl, alt, shift)
//!   with a builder API and [`Mods::union`].
//! - [`Chord`] — a [`Mods`] combined with a [`Key`], the unit of a shortcut.
//! - [`parse_chord`] — parse a human string such as `"Cmd+Shift+K"` into a
//!   [`Chord`], accepting symbol aliases (`⌘⌥⌃⇧`) and synonyms
//!   (`Super`/`Win` => cmd).
//! - [`Keymap`] — a registry mapping chords to string actions, with conflict
//!   detection.
//!
//! Everything is pure: parsing and lookup are deterministic and never read the
//! wall clock, randomness, or any global state.
//!
//! # Example
//!
//! ```
//! use nyx_keymap::{parse_chord, Keymap};
//!
//! // Parse a shortcut from a string (case-insensitive, symbol aliases allowed).
//! let chord = parse_chord("Cmd+Shift+K").unwrap();
//! assert_eq!(chord.display(), "⌘⇧K");
//!
//! // Register it in a keymap and look the action back up.
//! let mut km = Keymap::new();
//! km.bind(chord.clone(), "command_palette").unwrap();
//! assert_eq!(km.lookup(&chord), Some("command_palette"));
//!
//! // Binding a different chord to the same string action is fine...
//! assert!(km.bind(parse_chord("⌘P").unwrap(), "command_palette").is_ok());
//! // ...but re-binding an occupied chord is reported as a conflict.
//! assert!(km.bind(chord, "other").is_err());
//! ```

use std::collections::BTreeMap;
use std::fmt;

/// A named, non-text key or a printable character key.
///
/// Text input is represented with [`Key::Char`]; everything else is a named
/// variant. [`Key::F`] carries a 1-based function-key number (e.g. `F(1)` is
/// `F1`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Key {
    /// The Enter / Return key.
    Enter,
    /// The Escape key.
    Esc,
    /// The Tab key.
    Tab,
    /// The Spacebar.
    Space,
    /// The Backspace key.
    Backspace,
    /// The Delete (forward-delete) key.
    Delete,
    /// The Up arrow.
    Up,
    /// The Down arrow.
    Down,
    /// The Left arrow.
    Left,
    /// The Right arrow.
    Right,
    /// A function key, 1-based (`F(1)` == `F1`).
    F(u8),
    /// A printable character key, stored lower-cased for case-insensitive
    /// matching. Construct via [`Key::char`] to get normalization.
    Char(char),
}

impl Key {
    /// Build a [`Key::Char`] from `c`, normalizing it to lower case so that
    /// `K` and `k` compare and hash the same.
    ///
    /// # Example
    /// ```
    /// use nyx_keymap::Key;
    /// assert_eq!(Key::char('K'), Key::Char('k'));
    /// ```
    pub fn char(c: char) -> Key {
        // `to_lowercase` can yield multiple chars; for single-char keys we keep
        // the original when that happens (rare; e.g. some uppercase letters).
        let mut it = c.to_lowercase();
        match (it.next(), it.next()) {
            (Some(lc), None) => Key::Char(lc),
            _ => Key::Char(c),
        }
    }

    /// Render this key as it should appear in a chord display string.
    fn display_token(&self) -> String {
        match self {
            Key::Enter => "↵".to_string(),
            Key::Esc => "⎋".to_string(),
            Key::Tab => "⇥".to_string(),
            Key::Space => "Space".to_string(),
            Key::Backspace => "⌫".to_string(),
            Key::Delete => "⌦".to_string(),
            Key::Up => "↑".to_string(),
            Key::Down => "↓".to_string(),
            Key::Left => "←".to_string(),
            Key::Right => "→".to_string(),
            Key::F(n) => format!("F{n}"),
            Key::Char(c) => c.to_uppercase().to_string(),
        }
    }

    /// Parse a single key token (already trimmed, non-empty) into a [`Key`].
    fn parse_token(tok: &str) -> Result<Key, ParseError> {
        // Function keys: "F1".."F24" (case-insensitive on the 'F').
        if let Some(rest) = tok
            .strip_prefix('F')
            .or_else(|| tok.strip_prefix('f'))
        {
            if !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()) {
                if let Ok(n) = rest.parse::<u8>() {
                    if (1..=24).contains(&n) {
                        return Ok(Key::F(n));
                    }
                }
                return Err(ParseError::BadFunctionKey(tok.to_string()));
            }
        }

        // Named keys (case-insensitive), accepting common synonyms and symbols.
        let lowered = tok.to_lowercase();
        let named = match lowered.as_str() {
            "enter" | "return" | "↵" | "⏎" => Some(Key::Enter),
            "esc" | "escape" | "⎋" => Some(Key::Esc),
            "tab" | "⇥" => Some(Key::Tab),
            "space" | "spc" | "spacebar" => Some(Key::Space),
            "backspace" | "bksp" | "bs" | "⌫" => Some(Key::Backspace),
            "delete" | "del" | "⌦" => Some(Key::Delete),
            "up" | "↑" => Some(Key::Up),
            "down" | "↓" => Some(Key::Down),
            "left" | "←" => Some(Key::Left),
            "right" | "→" => Some(Key::Right),
            _ => None,
        };
        if let Some(k) = named {
            return Ok(k);
        }

        // Single printable character.
        let mut chars = tok.chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) => Ok(Key::char(c)),
            _ => Err(ParseError::UnknownKey(tok.to_string())),
        }
    }
}

/// A bitflag-like set of modifier keys.
///
/// `Mods` is a small value type wrapping a 4-bit field. Build instances with
/// [`Mods::none`] and the fluent `with_*` / `*` helpers, or combine two sets
/// with [`Mods::union`].
///
/// # Example
/// ```
/// use nyx_keymap::Mods;
/// let m = Mods::none().cmd().shift();
/// assert!(m.has_cmd() && m.has_shift());
/// assert!(!m.has_ctrl());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Mods {
    bits: u8,
}

impl Mods {
    const CMD: u8 = 0b0001;
    const CTRL: u8 = 0b0010;
    const ALT: u8 = 0b0100;
    const SHIFT: u8 = 0b1000;

    /// The empty modifier set.
    pub const fn none() -> Mods {
        Mods { bits: 0 }
    }

    /// Return a copy with the Command (Super/Win/⌘) modifier set.
    pub const fn cmd(self) -> Mods {
        Mods { bits: self.bits | Self::CMD }
    }

    /// Return a copy with the Control (⌃) modifier set.
    pub const fn ctrl(self) -> Mods {
        Mods { bits: self.bits | Self::CTRL }
    }

    /// Return a copy with the Alt / Option (⌥) modifier set.
    pub const fn alt(self) -> Mods {
        Mods { bits: self.bits | Self::ALT }
    }

    /// Return a copy with the Shift (⇧) modifier set.
    pub const fn shift(self) -> Mods {
        Mods { bits: self.bits | Self::SHIFT }
    }

    /// Whether the Command modifier is set.
    pub const fn has_cmd(self) -> bool {
        self.bits & Self::CMD != 0
    }

    /// Whether the Control modifier is set.
    pub const fn has_ctrl(self) -> bool {
        self.bits & Self::CTRL != 0
    }

    /// Whether the Alt / Option modifier is set.
    pub const fn has_alt(self) -> bool {
        self.bits & Self::ALT != 0
    }

    /// Whether the Shift modifier is set.
    pub const fn has_shift(self) -> bool {
        self.bits & Self::SHIFT != 0
    }

    /// Whether no modifiers are set.
    pub const fn is_empty(self) -> bool {
        self.bits == 0
    }

    /// The set-union of `self` and `other`: a modifier is present in the result
    /// if it is present in either operand.
    ///
    /// # Example
    /// ```
    /// use nyx_keymap::Mods;
    /// let a = Mods::none().cmd();
    /// let b = Mods::none().shift();
    /// assert_eq!(a.union(b), Mods::none().cmd().shift());
    /// ```
    pub const fn union(self, other: Mods) -> Mods {
        Mods { bits: self.bits | other.bits }
    }

    /// Render the modifiers in canonical symbol order (`⌘⌃⌥⇧`), so that
    /// e.g. Command+Shift renders as `⌘⇧`.
    fn display_prefix(self) -> String {
        let mut s = String::new();
        if self.has_cmd() {
            s.push('⌘');
        }
        if self.has_ctrl() {
            s.push('⌃');
        }
        if self.has_alt() {
            s.push('⌥');
        }
        if self.has_shift() {
            s.push('⇧');
        }
        s
    }

    /// Try to interpret a single token as a modifier name, returning the
    /// corresponding single-modifier [`Mods`] or `None` if it is not a
    /// recognized modifier.
    fn parse_token(tok: &str) -> Option<Mods> {
        let lowered = tok.to_lowercase();
        match lowered.as_str() {
            "cmd" | "command" | "super" | "win" | "windows" | "meta" | "⌘" => {
                Some(Mods::none().cmd())
            }
            "ctrl" | "control" | "ctl" | "⌃" => Some(Mods::none().ctrl()),
            "alt" | "opt" | "option" | "⌥" => Some(Mods::none().alt()),
            "shift" | "⇧" => Some(Mods::none().shift()),
            _ => None,
        }
    }
}

/// A keyboard chord: a set of [`Mods`] held together with a final [`Key`].
///
/// # Example
/// ```
/// use nyx_keymap::{Chord, Key, Mods};
/// let c = Chord::new(Mods::none().cmd(), Key::char('s'));
/// assert_eq!(c.display(), "⌘S");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Chord {
    /// The modifiers held during the chord.
    pub mods: Mods,
    /// The triggering key.
    pub key: Key,
}

impl Chord {
    /// Construct a chord from modifiers and a key.
    pub fn new(mods: Mods, key: Key) -> Chord {
        Chord { mods, key }
    }

    /// Render the chord as a compact display string, e.g. `"⌘⇧K"`.
    ///
    /// Modifiers are emitted in canonical order (`⌃⌥⇧⌘`) followed by the key.
    ///
    /// # Example
    /// ```
    /// use nyx_keymap::parse_chord;
    /// assert_eq!(parse_chord("ctrl+alt+Del").unwrap().display(), "⌃⌥⌦");
    /// assert_eq!(parse_chord("Cmd+Shift+K").unwrap().display(), "⌘⇧K");
    /// ```
    pub fn display(&self) -> String {
        let mut s = self.mods.display_prefix();
        s.push_str(&self.key.display_token());
        s
    }
}

impl fmt::Display for Chord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.display())
    }
}

/// An error produced while parsing a chord string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    /// The input was empty or contained only separators / whitespace.
    Empty,
    /// A token looked like a function key (`F...`) but had an out-of-range or
    /// malformed number.
    BadFunctionKey(String),
    /// A token was neither a known modifier nor a recognizable key.
    UnknownKey(String),
    /// The input had no final key (e.g. only modifiers like `"Cmd+Shift"`).
    MissingKey,
    /// More than one non-modifier key token was present (e.g. `"Cmd+A+B"`).
    MultipleKeys,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::Empty => write!(f, "empty chord string"),
            ParseError::BadFunctionKey(t) => write!(f, "invalid function key: {t}"),
            ParseError::UnknownKey(t) => write!(f, "unknown key token: {t}"),
            ParseError::MissingKey => write!(f, "chord has modifiers but no key"),
            ParseError::MultipleKeys => write!(f, "chord has more than one non-modifier key"),
        }
    }
}

impl std::error::Error for ParseError {}

/// Parse a chord from a human-written string such as `"Cmd+Shift+K"`.
///
/// Rules:
/// - Tokens are separated by `+`. Surrounding whitespace is ignored.
/// - Modifier names are case-insensitive and accept symbol aliases
///   (`⌘ ⌥ ⌃ ⇧`) and synonyms (`Super`/`Win`/`Meta` => cmd,
///   `Option`/`Opt` => alt, `Control`/`Ctl` => ctrl).
/// - Exactly one non-modifier key token must be present and must come last in
///   spirit (order of modifiers does not matter).
/// - A bare `"+"` is treated as the literal `+` key when it is the sole key
///   token (so `"Cmd++"` binds Command-plus).
///
/// # Errors
/// Returns a [`ParseError`] for empty input, an unknown token, a missing key,
/// multiple keys, or a malformed function key.
///
/// # Example
/// ```
/// use nyx_keymap::{parse_chord, Key, Mods};
/// let c = parse_chord("⌘⇧k").unwrap();
/// assert_eq!(c.mods, Mods::none().cmd().shift());
/// assert_eq!(c.key, Key::Char('k'));
/// ```
pub fn parse_chord(input: &str) -> Result<Chord, ParseError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(ParseError::Empty);
    }

    // Split on '+', but allow a trailing literal '+' key. We do this by walking
    // the characters and treating a '+' as a separator unless it is the final
    // meaningful token (so "Cmd++" => Cmd + '+').
    let raw_tokens = split_plus(trimmed);
    if raw_tokens.is_empty() {
        return Err(ParseError::Empty);
    }

    let mut mods = Mods::none();
    let mut key: Option<Key> = None;

    for tok in raw_tokens {
        let mut tok = tok.trim();
        if tok.is_empty() {
            // Skip stray empty tokens produced by surrounding whitespace.
            continue;
        }

        // Peel any leading modifier *symbols* that are written without a '+'
        // separator, e.g. "⌘⇧K" or "⌘s". Each of ⌘⌥⌃⇧ is one char.
        while let Some(first) = tok.chars().next() {
            let sym = match first {
                '⌘' | '⌥' | '⌃' | '⇧' => first,
                _ => break,
            };
            if let Some(m) = Mods::parse_token(&sym.to_string()) {
                mods = mods.union(m);
            }
            tok = &tok[sym.len_utf8()..];
        }
        if tok.is_empty() {
            continue;
        }

        if let Some(m) = Mods::parse_token(tok) {
            mods = mods.union(m);
            continue;
        }

        let parsed = Key::parse_token(tok)?;
        if key.is_some() {
            return Err(ParseError::MultipleKeys);
        }
        key = Some(parsed);
    }

    match key {
        Some(k) => Ok(Chord::new(mods, k)),
        None => Err(ParseError::MissingKey),
    }
}

/// Split a chord string on `+`, while preserving a literal `+` that appears as
/// a key (so `"Cmd++"` yields `["Cmd", "+"]` and `"+"` yields `["+"]`).
fn split_plus(s: &str) -> Vec<String> {
    let chars: Vec<char> = s.chars().collect();
    let mut tokens: Vec<String> = Vec::new();
    let mut cur = String::new();

    for (i, &c) in chars.iter().enumerate() {
        if c == '+' {
            // A '+' that is immediately followed by end-of-string (ignoring
            // nothing) and where the current token is empty means a literal '+'
            // key, e.g. the second '+' in "Cmd++".
            let is_trailing_literal = cur.is_empty() && i == chars.len() - 1;
            if is_trailing_literal {
                cur.push('+');
            } else {
                tokens.push(std::mem::take(&mut cur));
            }
        } else {
            cur.push(c);
        }
    }
    tokens.push(cur);
    tokens.into_iter().filter(|t| !t.is_empty()).collect()
}

/// A registry mapping [`Chord`]s to string action identifiers.
///
/// Each chord maps to at most one action. [`Keymap::bind`] refuses to overwrite
/// an existing binding, surfacing the clash via [`BindError`] so callers can do
/// conflict detection up front.
///
/// # Example
/// ```
/// use nyx_keymap::{parse_chord, Keymap};
/// let mut km = Keymap::new();
/// km.bind(parse_chord("Cmd+S").unwrap(), "save").unwrap();
/// assert_eq!(km.lookup(&parse_chord("⌘s").unwrap()), Some("save"));
/// assert_eq!(km.len(), 1);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Keymap {
    bindings: BTreeMap<Chord, String>,
}

/// The error returned when a [`Keymap::bind`] would overwrite an existing
/// binding for the same chord.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BindError {
    /// The chord that is already bound.
    pub chord: Chord,
    /// The action currently bound to [`BindError::chord`].
    pub existing: String,
}

impl fmt::Display for BindError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "chord {} is already bound to action {:?}",
            self.chord.display(),
            self.existing
        )
    }
}

impl std::error::Error for BindError {}

impl Keymap {
    /// Create an empty keymap.
    pub fn new() -> Keymap {
        Keymap { bindings: BTreeMap::new() }
    }

    /// Bind `chord` to `action`.
    ///
    /// # Errors
    /// Returns a [`BindError`] if `chord` is already bound (conflict
    /// detection). Re-binding the *same* chord to the *same* action is also a
    /// conflict and is rejected; use [`Keymap::rebind`] to overwrite
    /// intentionally.
    pub fn bind(
        &mut self,
        chord: Chord,
        action: impl Into<String>,
    ) -> Result<(), BindError> {
        if let Some(existing) = self.bindings.get(&chord) {
            return Err(BindError {
                chord,
                existing: existing.clone(),
            });
        }
        self.bindings.insert(chord, action.into());
        Ok(())
    }

    /// Bind `chord` to `action`, overwriting any existing binding.
    ///
    /// Returns the previously bound action, if any.
    pub fn rebind(&mut self, chord: Chord, action: impl Into<String>) -> Option<String> {
        self.bindings.insert(chord, action.into())
    }

    /// Look up the action bound to `chord`, if any.
    pub fn lookup(&self, chord: &Chord) -> Option<&str> {
        self.bindings.get(chord).map(|s| s.as_str())
    }

    /// Remove the binding for `chord`, returning the action that was bound.
    pub fn unbind(&mut self, chord: &Chord) -> Option<String> {
        self.bindings.remove(chord)
    }

    /// Whether `chord` already has a binding.
    pub fn contains(&self, chord: &Chord) -> bool {
        self.bindings.contains_key(chord)
    }

    /// The number of bindings.
    pub fn len(&self) -> usize {
        self.bindings.len()
    }

    /// Whether the keymap has no bindings.
    pub fn is_empty(&self) -> bool {
        self.bindings.is_empty()
    }

    /// Iterate over all `(chord, action)` pairs in a deterministic
    /// (chord-sorted) order.
    pub fn iter(&self) -> impl Iterator<Item = (&Chord, &str)> {
        self.bindings.iter().map(|(c, a)| (c, a.as_str()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_basic_modifier_and_key() {
        let c = parse_chord("Cmd+Shift+K").unwrap();
        assert_eq!(c.mods, Mods::none().cmd().shift());
        assert_eq!(c.key, Key::Char('k'));
        assert_eq!(c.display(), "⌘⇧K");
    }

    #[test]
    fn parse_is_case_insensitive_and_order_independent() {
        let a = parse_chord("cmd+shift+k").unwrap();
        let b = parse_chord("SHIFT+CMD+K").unwrap();
        assert_eq!(a, b);
        // Uppercase and lowercase letter keys normalize the same.
        assert_eq!(parse_chord("Cmd+K").unwrap(), parse_chord("cmd+k").unwrap());
    }

    #[test]
    fn parse_symbol_aliases_and_synonyms() {
        // Symbol modifiers.
        assert_eq!(
            parse_chord("⌘⇧K").unwrap(),
            Chord::new(Mods::none().cmd().shift(), Key::Char('k')),
        );
        // Super / Win / Meta all map to cmd.
        let target = Mods::none().cmd();
        assert_eq!(parse_chord("Super+A").unwrap().mods, target);
        assert_eq!(parse_chord("Win+A").unwrap().mods, target);
        assert_eq!(parse_chord("Meta+A").unwrap().mods, target);
        // Option => alt, Control => ctrl.
        assert_eq!(parse_chord("Option+A").unwrap().mods, Mods::none().alt());
        assert_eq!(parse_chord("Control+A").unwrap().mods, Mods::none().ctrl());
    }

    #[test]
    fn parse_named_keys_and_function_keys() {
        assert_eq!(parse_chord("Esc").unwrap().key, Key::Esc);
        assert_eq!(parse_chord("Enter").unwrap().key, Key::Enter);
        assert_eq!(parse_chord("Return").unwrap().key, Key::Enter);
        assert_eq!(parse_chord("Cmd+Up").unwrap().key, Key::Up);
        assert_eq!(parse_chord("F5").unwrap().key, Key::F(5));
        assert_eq!(parse_chord("Cmd+F12").unwrap().key, Key::F(12));
        // Named-key symbols.
        assert_eq!(parse_chord("ctrl+alt+Del").unwrap().display(), "⌃⌥⌦");
    }

    #[test]
    fn parse_literal_plus_key() {
        let c = parse_chord("Cmd++").unwrap();
        assert_eq!(c, Chord::new(Mods::none().cmd(), Key::Char('+')));
        let bare = parse_chord("+").unwrap();
        assert_eq!(bare.key, Key::Char('+'));
    }

    #[test]
    fn parse_error_cases() {
        assert_eq!(parse_chord(""), Err(ParseError::Empty));
        assert_eq!(parse_chord("   "), Err(ParseError::Empty));
        assert_eq!(parse_chord("Cmd+Shift"), Err(ParseError::MissingKey));
        assert_eq!(parse_chord("Cmd+A+B"), Err(ParseError::MultipleKeys));
        assert_eq!(
            parse_chord("Cmd+F0"),
            Err(ParseError::BadFunctionKey("F0".to_string())),
        );
        assert_eq!(
            parse_chord("Cmd+F99"),
            Err(ParseError::BadFunctionKey("F99".to_string())),
        );
        assert_eq!(
            parse_chord("Cmd+nope"),
            Err(ParseError::UnknownKey("nope".to_string())),
        );
    }

    #[test]
    fn mods_builder_union_and_queries() {
        let m = Mods::none().cmd().shift();
        assert!(m.has_cmd() && m.has_shift());
        assert!(!m.has_ctrl() && !m.has_alt());
        assert!(!m.is_empty());
        assert!(Mods::none().is_empty());

        let u = Mods::none().cmd().union(Mods::none().alt());
        assert_eq!(u, Mods::none().cmd().alt());
        // Union is idempotent and commutative.
        assert_eq!(u.union(u), u);
        assert_eq!(
            Mods::none().ctrl().union(Mods::none().shift()),
            Mods::none().shift().union(Mods::none().ctrl()),
        );
    }

    #[test]
    fn display_modifier_canonical_order() {
        // Even if parsed in a different order, display uses ⌘⌃⌥⇧ then key.
        let c = parse_chord("Shift+Alt+Ctrl+Cmd+A").unwrap();
        assert_eq!(c.display(), "⌘⌃⌥⇧A");
        // Display via the Display trait matches `display()`.
        assert_eq!(format!("{c}"), c.display());
    }

    #[test]
    fn keymap_bind_lookup_roundtrip() {
        let mut km = Keymap::new();
        assert!(km.is_empty());
        km.bind(parse_chord("Cmd+S").unwrap(), "save").unwrap();
        // Lookup tolerates differently-cased / symbol-spelled equivalents.
        assert_eq!(km.lookup(&parse_chord("⌘s").unwrap()), Some("save"));
        assert_eq!(km.lookup(&parse_chord("cmd+s").unwrap()), Some("save"));
        assert_eq!(km.len(), 1);
        assert!(km.contains(&parse_chord("Cmd+S").unwrap()));
    }

    #[test]
    fn keymap_conflict_detection() {
        let mut km = Keymap::new();
        let k = parse_chord("Cmd+Shift+K").unwrap();
        km.bind(k.clone(), "command_palette").unwrap();

        // Re-binding the occupied chord is a conflict, even to a new action.
        let err = km.bind(k.clone(), "other").unwrap_err();
        assert_eq!(err.chord, k);
        assert_eq!(err.existing, "command_palette");
        // The original binding is untouched.
        assert_eq!(km.lookup(&k), Some("command_palette"));

        // Two distinct chords may share the same action string.
        assert!(km.bind(parse_chord("Cmd+P").unwrap(), "command_palette").is_ok());
        assert_eq!(km.len(), 2);
    }

    #[test]
    fn keymap_rebind_unbind_and_iter() {
        let mut km = Keymap::new();
        let s = parse_chord("Cmd+S").unwrap();
        km.bind(s.clone(), "save").unwrap();

        // rebind overwrites and returns the prior action.
        assert_eq!(km.rebind(s.clone(), "save_as"), Some("save".to_string()));
        assert_eq!(km.lookup(&s), Some("save_as"));

        // unbind removes and returns the action.
        assert_eq!(km.unbind(&s), Some("save_as".to_string()));
        assert!(km.lookup(&s).is_none());
        assert_eq!(km.unbind(&s), None);

        // iter yields chord-sorted, deterministic order.
        km.bind(parse_chord("Cmd+B").unwrap(), "bold").unwrap();
        km.bind(parse_chord("Cmd+A").unwrap(), "all").unwrap();
        let actions: Vec<&str> = km.iter().map(|(_, a)| a).collect();
        assert_eq!(actions, vec!["all", "bold"]);
    }

    #[test]
    fn key_char_normalizes_case() {
        assert_eq!(Key::char('K'), Key::Char('k'));
        assert_eq!(Key::char('k'), Key::Char('k'));
        // Char display token is shown upper-cased.
        assert_eq!(Key::Char('k').display_token(), "K");
    }
}

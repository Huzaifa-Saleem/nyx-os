//! A tiny but correct regular-expression engine built on a Thompson NFA.
//!
//! `nyx-regex` compiles a pattern into a non-deterministic finite automaton and
//! runs it with a Pike-style virtual machine. Because matching simulates all NFA
//! states in lock-step it runs in `O(pattern * text)` time and never suffers the
//! catastrophic backtracking that plagues recursive engines.
//!
//! Matching is fully deterministic: there is no wall-clock access, no randomness,
//! and no global state. The engine operates over Unicode scalar values
//! (`char`s), while [`Regex::find`] reports the match as a byte range so the
//! result can index the original `&str` directly.
//!
//! # Supported syntax
//!
//! - Literal characters.
//! - `.` matches any character except a newline.
//! - Quantifiers `*`, `+`, `?` (greedy).
//! - Character classes `[abc]`, ranges `[a-z]`, negation `[^abc]`.
//! - Escapes `\d`, `\w`, `\s` (and their negations `\D`, `\W`, `\S`) plus
//!   escaped metacharacters such as `\.`, `\*`, `\(`.
//! - Anchors `^` (start of text) and `$` (end of text).
//! - Alternation `a|b` and grouping `( ... )`.
//!
//! Invalid patterns (for example an unbalanced parenthesis or class) return a
//! [`RegexError`] from [`Regex::new`] instead of panicking.
//!
//! # Example
//!
//! ```
//! use nyx_regex::Regex;
//!
//! let re = Regex::new(r"^\d+-(cat|dog)$").unwrap();
//! assert!(re.is_match("42-cat"));
//! assert!(!re.is_match("42-fish"));
//!
//! let re = Regex::new(r"\d+").unwrap();
//! assert_eq!(re.find("abc123def"), Some((3, 6)));
//! ```

#![forbid(unsafe_code)]

use std::fmt;

/// An error produced while compiling a regular-expression pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegexError {
    /// A `(` had no matching `)`.
    UnbalancedParen,
    /// A `[` character class was never closed with `]`.
    UnterminatedClass,
    /// A quantifier (`*`, `+`, `?`) appeared with nothing to repeat.
    DanglingQuantifier,
    /// A trailing backslash had no character to escape.
    TrailingEscape,
    /// An unrecognised escape sequence such as `\q`.
    UnknownEscape(char),
    /// A range like `[z-a]` whose start is greater than its end.
    InvalidRange(char, char),
}

impl fmt::Display for RegexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RegexError::UnbalancedParen => write!(f, "unbalanced parenthesis"),
            RegexError::UnterminatedClass => write!(f, "unterminated character class"),
            RegexError::DanglingQuantifier => write!(f, "quantifier has nothing to repeat"),
            RegexError::TrailingEscape => write!(f, "pattern ends with a backslash"),
            RegexError::UnknownEscape(c) => write!(f, "unknown escape sequence: \\{c}"),
            RegexError::InvalidRange(a, b) => write!(f, "invalid character range: {a}-{b}"),
        }
    }
}

impl std::error::Error for RegexError {}

// ---------------------------------------------------------------------------
// AST
// ---------------------------------------------------------------------------

/// One entry inside a character class, either a single char or an inclusive range.
#[derive(Debug, Clone, PartialEq, Eq)]
enum ClassItem {
    Char(char),
    Range(char, char),
    /// A built-in escape set such as `\d` embedded inside a class.
    Builtin(Builtin),
}

/// Built-in escape character sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Builtin {
    Digit,
    NotDigit,
    Word,
    NotWord,
    Space,
    NotSpace,
}

impl Builtin {
    fn matches(self, c: char) -> bool {
        let is_digit = c.is_ascii_digit();
        let is_word = c.is_ascii_alphanumeric() || c == '_';
        let is_space = c == ' ' || c == '\t' || c == '\n' || c == '\r' || c == '\x0c' || c == '\x0b';
        match self {
            Builtin::Digit => is_digit,
            Builtin::NotDigit => !is_digit,
            Builtin::Word => is_word,
            Builtin::NotWord => !is_word,
            Builtin::Space => is_space,
            Builtin::NotSpace => !is_space,
        }
    }
}

/// A parsed character class, e.g. `[a-z0-9]` or `[^abc]`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Class {
    negated: bool,
    items: Vec<ClassItem>,
}

impl Class {
    fn matches(&self, c: char) -> bool {
        let mut hit = false;
        for item in &self.items {
            let m = match item {
                ClassItem::Char(ch) => *ch == c,
                ClassItem::Range(lo, hi) => *lo <= c && c <= *hi,
                ClassItem::Builtin(b) => b.matches(c),
            };
            if m {
                hit = true;
                break;
            }
        }
        hit ^ self.negated
    }
}

/// Abstract syntax tree node for a parsed pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Ast {
    /// Matches nothing and consumes no input (used for empty branches).
    Empty,
    /// A single literal character.
    Literal(char),
    /// `.` — any character except `\n`.
    AnyChar,
    /// A built-in escape set.
    Builtin(Builtin),
    /// A bracketed character class.
    Class(Class),
    /// `^` start anchor.
    StartAnchor,
    /// `$` end anchor.
    EndAnchor,
    /// Sequence of sub-expressions matched in order.
    Concat(Vec<Ast>),
    /// Alternation: any one of the branches.
    Alt(Vec<Ast>),
    /// `*` zero-or-more (greedy flag carried for completeness).
    Star(Box<Ast>),
    /// `+` one-or-more.
    Plus(Box<Ast>),
    /// `?` zero-or-one.
    Quest(Box<Ast>),
}

// ---------------------------------------------------------------------------
// Parser
// ---------------------------------------------------------------------------

struct Parser {
    chars: Vec<char>,
    pos: usize,
}

impl Parser {
    fn new(pattern: &str) -> Self {
        Parser {
            chars: pattern.chars().collect(),
            pos: 0,
        }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.chars.get(self.pos).copied();
        if c.is_some() {
            self.pos += 1;
        }
        c
    }

    /// Top-level: parse an alternation `branch (| branch)*`.
    fn parse_alternation(&mut self) -> Result<Ast, RegexError> {
        let mut branches = vec![self.parse_concat()?];
        while self.peek() == Some('|') {
            self.bump();
            branches.push(self.parse_concat()?);
        }
        if branches.len() == 1 {
            Ok(branches.pop().unwrap())
        } else {
            Ok(Ast::Alt(branches))
        }
    }

    /// Parse a concatenation of quantified atoms until `|`, `)` or end.
    fn parse_concat(&mut self) -> Result<Ast, RegexError> {
        let mut items = Vec::new();
        loop {
            match self.peek() {
                None | Some('|') | Some(')') => break,
                _ => {}
            }
            let atom = self.parse_atom()?;
            let quantified = self.parse_quantifier(atom)?;
            items.push(quantified);
        }
        match items.len() {
            0 => Ok(Ast::Empty),
            1 => Ok(items.pop().unwrap()),
            _ => Ok(Ast::Concat(items)),
        }
    }

    /// Apply any trailing `*`, `+`, `?` to the given atom.
    fn parse_quantifier(&mut self, atom: Ast) -> Result<Ast, RegexError> {
        match self.peek() {
            Some('*') => {
                self.bump();
                Ok(Ast::Star(Box::new(atom)))
            }
            Some('+') => {
                self.bump();
                Ok(Ast::Plus(Box::new(atom)))
            }
            Some('?') => {
                self.bump();
                Ok(Ast::Quest(Box::new(atom)))
            }
            _ => Ok(atom),
        }
    }

    /// Parse a single, un-quantified atom.
    fn parse_atom(&mut self) -> Result<Ast, RegexError> {
        match self.peek() {
            Some('(') => {
                self.bump();
                let inner = self.parse_alternation()?;
                if self.peek() != Some(')') {
                    return Err(RegexError::UnbalancedParen);
                }
                self.bump();
                Ok(inner)
            }
            Some(')') => Err(RegexError::UnbalancedParen),
            Some('[') => self.parse_class(),
            Some('.') => {
                self.bump();
                Ok(Ast::AnyChar)
            }
            Some('^') => {
                self.bump();
                Ok(Ast::StartAnchor)
            }
            Some('$') => {
                self.bump();
                Ok(Ast::EndAnchor)
            }
            Some('*') | Some('+') | Some('?') => Err(RegexError::DanglingQuantifier),
            Some('\\') => {
                self.bump();
                self.parse_escape()
            }
            Some(c) => {
                self.bump();
                Ok(Ast::Literal(c))
            }
            None => Ok(Ast::Empty),
        }
    }

    /// Parse an escape sequence (the leading `\` is already consumed).
    fn parse_escape(&mut self) -> Result<Ast, RegexError> {
        match self.bump() {
            None => Err(RegexError::TrailingEscape),
            Some(c) => match escape_meaning(c) {
                Escape::Builtin(b) => Ok(Ast::Builtin(b)),
                Escape::Literal(ch) => Ok(Ast::Literal(ch)),
                Escape::Unknown => Err(RegexError::UnknownEscape(c)),
            },
        }
    }

    /// Parse a `[ ... ]` character class (leading `[` not yet consumed).
    fn parse_class(&mut self) -> Result<Ast, RegexError> {
        self.bump(); // consume '['
        let mut negated = false;
        if self.peek() == Some('^') {
            self.bump();
            negated = true;
        }
        let mut items: Vec<ClassItem> = Vec::new();

        // A `]` as the very first member is treated as a literal.
        if self.peek() == Some(']') {
            self.bump();
            items.push(ClassItem::Char(']'));
        }

        loop {
            match self.peek() {
                None => return Err(RegexError::UnterminatedClass),
                Some(']') => {
                    self.bump();
                    break;
                }
                _ => {}
            }

            let lo = self.class_member()?;

            // Possible range: `a-z`. A `-` directly before `]` is a literal dash.
            if let MemberKind::Char(lo_ch) = lo {
                if self.peek() == Some('-') && self.chars.get(self.pos + 1) != Some(&']') {
                    // Only consume the `-` if there really is a range end.
                    if self.chars.get(self.pos + 1).is_some() {
                        self.bump(); // consume '-'
                        let hi = self.class_member()?;
                        match hi {
                            MemberKind::Char(hi_ch) => {
                                if lo_ch > hi_ch {
                                    return Err(RegexError::InvalidRange(lo_ch, hi_ch));
                                }
                                items.push(ClassItem::Range(lo_ch, hi_ch));
                                continue;
                            }
                            MemberKind::Builtin(_) => {
                                // `a-\d` is nonsensical; treat as two literals + dash.
                                items.push(ClassItem::Char(lo_ch));
                                items.push(ClassItem::Char('-'));
                                if let MemberKind::Builtin(b) = hi {
                                    items.push(ClassItem::Builtin(b));
                                }
                                continue;
                            }
                        }
                    }
                }
                items.push(ClassItem::Char(lo_ch));
            } else if let MemberKind::Builtin(b) = lo {
                items.push(ClassItem::Builtin(b));
            }
        }

        Ok(Ast::Class(Class { negated, items }))
    }

    /// Read a single member of a character class, resolving escapes.
    fn class_member(&mut self) -> Result<MemberKind, RegexError> {
        match self.bump() {
            None => Err(RegexError::UnterminatedClass),
            Some('\\') => match self.bump() {
                None => Err(RegexError::TrailingEscape),
                Some(c) => match escape_meaning(c) {
                    Escape::Builtin(b) => Ok(MemberKind::Builtin(b)),
                    Escape::Literal(ch) => Ok(MemberKind::Char(ch)),
                    Escape::Unknown => Err(RegexError::UnknownEscape(c)),
                },
            },
            Some(c) => Ok(MemberKind::Char(c)),
        }
    }
}

enum MemberKind {
    Char(char),
    Builtin(Builtin),
}

enum Escape {
    Builtin(Builtin),
    Literal(char),
    Unknown,
}

/// Resolve the meaning of the character following a backslash.
fn escape_meaning(c: char) -> Escape {
    match c {
        'd' => Escape::Builtin(Builtin::Digit),
        'D' => Escape::Builtin(Builtin::NotDigit),
        'w' => Escape::Builtin(Builtin::Word),
        'W' => Escape::Builtin(Builtin::NotWord),
        's' => Escape::Builtin(Builtin::Space),
        'S' => Escape::Builtin(Builtin::NotSpace),
        'n' => Escape::Literal('\n'),
        'r' => Escape::Literal('\r'),
        't' => Escape::Literal('\t'),
        // Escaped metacharacters and punctuation are literal.
        '.' | '*' | '+' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '|' | '^' | '$' | '\\'
        | '-' | '/' => Escape::Literal(c),
        _ => Escape::Unknown,
    }
}

// ---------------------------------------------------------------------------
// Compiled NFA program
// ---------------------------------------------------------------------------

/// One instruction in the compiled NFA program.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Inst {
    /// Match a single char satisfying the predicate, then advance to next pc.
    Char(CharMatcher),
    /// Split into two threads at the given program counters.
    Split(usize, usize),
    /// Unconditional jump.
    Jmp(usize),
    /// Succeed at the start of text only.
    AssertStart,
    /// Succeed at the end of text only.
    AssertEnd,
    /// Accept the input.
    Match,
}

/// A predicate over a single character.
#[derive(Debug, Clone, PartialEq, Eq)]
enum CharMatcher {
    Literal(char),
    Any,
    Builtin(Builtin),
    Class(Class),
}

impl CharMatcher {
    fn matches(&self, c: char) -> bool {
        match self {
            CharMatcher::Literal(ch) => *ch == c,
            CharMatcher::Any => c != '\n',
            CharMatcher::Builtin(b) => b.matches(c),
            CharMatcher::Class(cl) => cl.matches(c),
        }
    }
}

/// Compile an AST into a flat list of NFA instructions, appending `Match`.
fn compile(ast: &Ast) -> Vec<Inst> {
    let mut prog = Vec::new();
    emit(ast, &mut prog);
    prog.push(Inst::Match);
    prog
}

/// Emit instructions for `ast` onto `prog`.
fn emit(ast: &Ast, prog: &mut Vec<Inst>) {
    match ast {
        Ast::Empty => {}
        Ast::Literal(c) => prog.push(Inst::Char(CharMatcher::Literal(*c))),
        Ast::AnyChar => prog.push(Inst::Char(CharMatcher::Any)),
        Ast::Builtin(b) => prog.push(Inst::Char(CharMatcher::Builtin(*b))),
        Ast::Class(cl) => prog.push(Inst::Char(CharMatcher::Class(cl.clone()))),
        Ast::StartAnchor => prog.push(Inst::AssertStart),
        Ast::EndAnchor => prog.push(Inst::AssertEnd),
        Ast::Concat(items) => {
            for item in items {
                emit(item, prog);
            }
        }
        Ast::Alt(branches) => emit_alt(branches, prog),
        Ast::Star(inner) => {
            // L1: split L2, L3 ; L2: inner ; jmp L1 ; L3:
            let l1 = prog.len();
            prog.push(Inst::Split(0, 0)); // patched below
            emit(inner, prog);
            prog.push(Inst::Jmp(l1));
            let l3 = prog.len();
            prog[l1] = Inst::Split(l1 + 1, l3);
        }
        Ast::Plus(inner) => {
            // L1: inner ; split L1, L3 ; L3:
            let l1 = prog.len();
            emit(inner, prog);
            let split = prog.len();
            prog.push(Inst::Split(0, 0)); // patched below
            let l3 = prog.len();
            prog[split] = Inst::Split(l1, l3);
        }
        Ast::Quest(inner) => {
            // split L2, L3 ; L2: inner ; L3:
            let split = prog.len();
            prog.push(Inst::Split(0, 0)); // patched below
            emit(inner, prog);
            let l3 = prog.len();
            prog[split] = Inst::Split(split + 1, l3);
        }
    }
}

/// Emit an alternation as a chain of splits.
fn emit_alt(branches: &[Ast], prog: &mut Vec<Inst>) {
    if branches.is_empty() {
        return;
    }
    if branches.len() == 1 {
        emit(&branches[0], prog);
        return;
    }
    // split first, rest ; first ; jmp END ; rest... ; END
    let split = prog.len();
    prog.push(Inst::Split(0, 0)); // patched
    emit(&branches[0], prog);
    let jmp = prog.len();
    prog.push(Inst::Jmp(0)); // patched to END
    let rest_start = prog.len();
    prog[split] = Inst::Split(split + 1, rest_start);
    emit_alt(&branches[1..], prog);
    let end = prog.len();
    prog[jmp] = Inst::Jmp(end);
}

// ---------------------------------------------------------------------------
// Compiled regex + Pike VM execution
// ---------------------------------------------------------------------------

/// A compiled regular expression ready for matching.
///
/// Construct one with [`Regex::new`], then query with [`Regex::is_match`] or
/// [`Regex::find`]. A `Regex` is immutable and may be reused across many inputs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Regex {
    prog: Vec<Inst>,
    /// True when the pattern begins with `^`, so a match can only start at 0.
    anchored_start: bool,
}

impl Regex {
    /// Compile `pattern` into a [`Regex`].
    ///
    /// Returns a [`RegexError`] if the pattern is malformed (for example an
    /// unbalanced parenthesis or an unterminated character class).
    ///
    /// # Examples
    ///
    /// ```
    /// use nyx_regex::Regex;
    /// assert!(Regex::new("a(b|c)*d").is_ok());
    /// assert!(Regex::new("a(b").is_err());
    /// ```
    pub fn new(pattern: &str) -> Result<Regex, RegexError> {
        let mut parser = Parser::new(pattern);
        let ast = parser.parse_alternation()?;
        // Any leftover characters mean an unconsumed `)` (or similar).
        if parser.pos != parser.chars.len() {
            return Err(RegexError::UnbalancedParen);
        }
        let anchored_start = starts_with_anchor(&ast);
        let prog = compile(&ast);
        Ok(Regex {
            prog,
            anchored_start,
        })
    }

    /// Return `true` if the pattern matches anywhere within `text`.
    ///
    /// # Examples
    ///
    /// ```
    /// use nyx_regex::Regex;
    /// let re = Regex::new(r"\w+@\w+").unwrap();
    /// assert!(re.is_match("contact me at user@host today"));
    /// assert!(!re.is_match("no address here"));
    /// ```
    pub fn is_match(&self, text: &str) -> bool {
        self.find(text).is_some()
    }

    /// Return the byte range `(start, end)` of the leftmost match, if any.
    ///
    /// The returned indices are byte offsets into `text` (suitable for slicing).
    /// Among matches starting at the same position the longest (greedy) one is
    /// reported.
    ///
    /// # Examples
    ///
    /// ```
    /// use nyx_regex::Regex;
    /// let re = Regex::new("a+").unwrap();
    /// assert_eq!(re.find("xaaay"), Some((1, 4)));
    /// assert_eq!(re.find("zzz"), None);
    /// ```
    pub fn find(&self, text: &str) -> Option<(usize, usize)> {
        // Pre-compute (byte_offset, char) pairs plus the trailing byte length.
        let chars: Vec<(usize, char)> = text.char_indices().collect();
        let total_bytes = text.len();

        // Try each possible start position (leftmost-first).
        let max_start = chars.len();
        for start_idx in 0..=max_start {
            let start_byte = if start_idx < chars.len() {
                chars[start_idx].0
            } else {
                total_bytes
            };
            if let Some(end_byte) = self.run_from(&chars, start_idx, total_bytes) {
                return Some((start_byte, end_byte));
            }
            if self.anchored_start {
                // A `^`-anchored pattern can only ever match at position 0.
                break;
            }
        }
        None
    }

    /// Run the Pike VM starting from character index `start_idx`.
    ///
    /// Returns the byte offset of the end of the longest match found from this
    /// start, or `None` if no match begins here.
    fn run_from(
        &self,
        chars: &[(usize, char)],
        start_idx: usize,
        total_bytes: usize,
    ) -> Option<usize> {
        let n = self.prog.len();
        let mut clist = ThreadList::new(n);
        let mut nlist = ThreadList::new(n);

        // Best (longest) accepting byte position seen so far at this start.
        let mut best: Option<usize> = None;

        let byte_at = |idx: usize| -> usize {
            if idx < chars.len() {
                chars[idx].0
            } else {
                total_bytes
            }
        };

        add_thread(
            &mut clist,
            &self.prog,
            0,
            start_idx,
            chars.len(),
        );

        let mut pos = start_idx;
        loop {
            // Process accepting threads at the current position.
            for &pc in &clist.dense {
                if let Inst::Match = self.prog[pc] {
                    let here = byte_at(pos);
                    best = Some(match best {
                        Some(b) if b >= here => b,
                        _ => here,
                    });
                }
            }

            if pos >= chars.len() {
                break;
            }
            let c = chars[pos].1;

            nlist.clear();
            for i in 0..clist.dense.len() {
                let pc = clist.dense[i];
                if let Inst::Char(matcher) = &self.prog[pc] {
                    if matcher.matches(c) {
                        add_thread(&mut nlist, &self.prog, pc + 1, pos + 1, chars.len());
                    }
                }
            }

            std::mem::swap(&mut clist, &mut nlist);
            pos += 1;

            if clist.dense.is_empty() {
                break;
            }
        }

        best
    }
}

/// Does the AST necessarily begin with a start anchor on every branch?
fn starts_with_anchor(ast: &Ast) -> bool {
    match ast {
        Ast::StartAnchor => true,
        Ast::Concat(items) => items.first().map(starts_with_anchor).unwrap_or(false),
        Ast::Alt(branches) => {
            !branches.is_empty() && branches.iter().all(starts_with_anchor)
        }
        _ => false,
    }
}

/// A set of NFA thread program-counters with O(1) membership testing.
struct ThreadList {
    dense: Vec<usize>,
    on: Vec<bool>,
}

impl ThreadList {
    fn new(prog_len: usize) -> Self {
        ThreadList {
            dense: Vec::with_capacity(prog_len),
            on: vec![false; prog_len],
        }
    }

    fn clear(&mut self) {
        for &pc in &self.dense {
            self.on[pc] = false;
        }
        self.dense.clear();
    }
}

/// Add `pc` (following all epsilon transitions) to `list` at character index `pos`.
fn add_thread(list: &mut ThreadList, prog: &[Inst], pc: usize, pos: usize, len: usize) {
    if pc >= prog.len() || list.on[pc] {
        return;
    }
    list.on[pc] = true;
    list.dense.push(pc);
    match &prog[pc] {
        Inst::Jmp(target) => add_thread(list, prog, *target, pos, len),
        Inst::Split(a, b) => {
            add_thread(list, prog, *a, pos, len);
            add_thread(list, prog, *b, pos, len);
        }
        Inst::AssertStart => {
            if pos == 0 {
                add_thread(list, prog, pc + 1, pos, len);
            }
        }
        Inst::AssertEnd => {
            if pos == len {
                add_thread(list, prog, pc + 1, pos, len);
            }
        }
        // Char and Match are consumed by the main loop, not epsilon-followed.
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literals_and_substring() {
        let re = Regex::new("cat").unwrap();
        assert!(re.is_match("the cat sat"));
        assert!(!re.is_match("dog"));
        assert_eq!(re.find("a cat here"), Some((2, 5)));
    }

    #[test]
    fn quantifiers_greedy() {
        let star = Regex::new("ab*c").unwrap();
        assert!(star.is_match("ac"));
        assert!(star.is_match("abbbbc"));

        let plus = Regex::new("ab+c").unwrap();
        assert!(!plus.is_match("ac"));
        assert!(plus.is_match("abc"));

        let quest = Regex::new("ab?c").unwrap();
        assert!(quest.is_match("ac"));
        assert!(quest.is_match("abc"));
        assert!(!quest.is_match("abbc"));

        // Greedy: a+ over "aaaa" should consume all four.
        let g = Regex::new("a+").unwrap();
        assert_eq!(g.find("aaaa"), Some((0, 4)));
    }

    #[test]
    fn anchors() {
        let start = Regex::new("^abc").unwrap();
        assert!(start.is_match("abcdef"));
        assert!(!start.is_match("xabc"));

        let end = Regex::new("abc$").unwrap();
        assert!(end.is_match("xxabc"));
        assert!(!end.is_match("abcx"));

        let both = Regex::new("^abc$").unwrap();
        assert!(both.is_match("abc"));
        assert!(!both.is_match("abcd"));
        assert!(!both.is_match("zabc"));
    }

    #[test]
    fn character_classes() {
        let set = Regex::new("[abc]+").unwrap();
        assert_eq!(set.find("xbcay"), Some((1, 4)));

        let range = Regex::new("[a-z]+").unwrap();
        assert!(range.is_match("hello"));
        assert!(!range.is_match("12345"));

        let negated = Regex::new("[^0-9]").unwrap();
        assert!(negated.is_match("a"));
        assert!(!negated.is_match("5"));

        // A leading `]` is treated as a literal.
        let lit_bracket = Regex::new("[]x]+").unwrap();
        assert!(lit_bracket.is_match("]"));
        assert!(lit_bracket.is_match("x"));
    }

    #[test]
    fn escapes() {
        let digits = Regex::new(r"\d+").unwrap();
        assert_eq!(digits.find("abc123"), Some((3, 6)));

        let word = Regex::new(r"\w+").unwrap();
        assert_eq!(word.find("  hi_there!"), Some((2, 10)));

        let space = Regex::new(r"\s").unwrap();
        assert!(space.is_match("a b"));
        assert!(!space.is_match("ab"));

        // Escaped metacharacter is literal.
        let dot = Regex::new(r"a\.b").unwrap();
        assert!(dot.is_match("a.b"));
        assert!(!dot.is_match("axb"));

        // Negated builtins.
        let nondigit = Regex::new(r"\D").unwrap();
        assert!(nondigit.is_match("x"));
        assert!(!nondigit.is_match("7"));
    }

    #[test]
    fn alternation_and_grouping() {
        let re = Regex::new("cat|dog").unwrap();
        assert!(re.is_match("a dog"));
        assert!(re.is_match("my cat"));
        assert!(!re.is_match("a fish"));

        let grouped = Regex::new("^(cat|dog)s$").unwrap();
        assert!(grouped.is_match("cats"));
        assert!(grouped.is_match("dogs"));
        assert!(!grouped.is_match("cat"));
        assert!(!grouped.is_match("fishs"));

        let nested = Regex::new("a(b(c|d)e)+f").unwrap();
        assert!(nested.is_match("abcebdef"));
        assert!(!nested.is_match("abf"));
    }

    #[test]
    fn dot_and_newline() {
        let re = Regex::new("a.c").unwrap();
        assert!(re.is_match("axc"));
        assert!(re.is_match("a.c"));
        // `.` must not match a newline.
        assert!(!re.is_match("a\nc"));
    }

    #[test]
    fn leftmost_match() {
        // Leftmost wins even though a later match also exists.
        let re = Regex::new("a+").unwrap();
        assert_eq!(re.find("baaa"), Some((1, 4)));

        // Empty-matching pattern reports a zero-width match at the start.
        let re = Regex::new("a*").unwrap();
        assert_eq!(re.find("bbb"), Some((0, 0)));
        assert_eq!(re.find("aab"), Some((0, 2)));
    }

    #[test]
    fn unicode_byte_ranges() {
        // "héllo" — the 'é' occupies two bytes, so byte offsets differ from chars.
        let re = Regex::new("llo").unwrap();
        let text = "héllo";
        // h=0, é=1..3, l=3, l=4, o=5
        assert_eq!(re.find(text), Some((3, 6)));
        assert_eq!(&text[3..6], "llo");
    }

    #[test]
    fn compile_errors() {
        assert_eq!(Regex::new("a(b"), Err(RegexError::UnbalancedParen));
        assert_eq!(Regex::new("a)b"), Err(RegexError::UnbalancedParen));
        assert_eq!(Regex::new("[abc"), Err(RegexError::UnterminatedClass));
        assert_eq!(Regex::new("*ab"), Err(RegexError::DanglingQuantifier));
        assert_eq!(Regex::new(r"ab\"), Err(RegexError::TrailingEscape));
        assert_eq!(Regex::new(r"\q"), Err(RegexError::UnknownEscape('q')));
        assert_eq!(Regex::new("[z-a]"), Err(RegexError::InvalidRange('z', 'a')));
    }

    #[test]
    fn no_catastrophic_backtracking() {
        // A classic pathological pattern for backtracking engines. The Pike VM
        // handles it in linear time without blowing up.
        let re = Regex::new("(a+)+b").unwrap();
        let input = "a".repeat(40);
        assert!(!re.is_match(&input));
        assert!(re.is_match(&format!("{input}b")));
    }

    #[test]
    fn empty_pattern_matches_everything() {
        let re = Regex::new("").unwrap();
        assert_eq!(re.find("anything"), Some((0, 0)));
        assert!(re.is_match(""));
    }

    #[test]
    fn error_display_is_human_readable() {
        let e = Regex::new("(").unwrap_err();
        assert_eq!(e.to_string(), "unbalanced parenthesis");
    }
}

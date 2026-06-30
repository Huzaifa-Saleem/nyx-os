//! `nyx-shell` is a small, deterministic POSIX-ish shell command-line
//! tokenizer and parser. It performs **no execution** — it only turns a line
//! of shell-like input into structured [`Token`]s and a list of
//! [`Pipeline`]s.
//!
//! The tokenizer honours:
//! - single quotes (`'...'`) as fully literal text,
//! - double quotes (`"..."`) where `\` escapes `"`, `\`, `$` and `` ` ``,
//! - backslash escapes outside quotes,
//! - operator tokens `|`, `<`, `>`, `>>`, `&&`, `||` and `;`.
//!
//! The parser groups [`Command`]s into [`Pipeline`]s joined by `|`, attaches
//! input/output [`Redirect`]s, and records the [`Separator`] (`;`, `&&` or
//! `||`) that follows each pipeline.
//!
//! All operations are total and deterministic: no clocks, no randomness, and
//! invalid input is reported through [`ShellError`] rather than panicking.
//!
//! # Example
//!
//! ```
//! use nyx_shell::{parse, RedirectKind, Separator};
//!
//! let pipelines = parse("echo 'hi there' | grep hi > out.txt && echo done").unwrap();
//! assert_eq!(pipelines.len(), 2);
//!
//! let first = &pipelines[0];
//! assert_eq!(first.commands.len(), 2);
//! assert_eq!(first.commands[0].argv, vec!["echo", "hi there"]);
//! assert_eq!(first.commands[1].argv, vec!["grep", "hi"]);
//! assert_eq!(first.commands[1].redirects[0].kind, RedirectKind::Out);
//! assert_eq!(first.commands[1].redirects[0].target, "out.txt");
//! assert_eq!(first.separator, Separator::And);
//!
//! assert_eq!(pipelines[1].separator, Separator::None);
//! ```

#![forbid(unsafe_code)]

use std::fmt;

/// A single lexical token produced by [`tokenize`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Token {
    /// A word: a maximal run of unquoted text, quoted segments and escapes
    /// that are concatenated into one argument.
    Word(String),
    /// The pipe operator `|`.
    Pipe,
    /// Input redirection `<`.
    Less,
    /// Output (truncate) redirection `>`.
    Greater,
    /// Output (append) redirection `>>`.
    GreaterGreater,
    /// Logical AND separator `&&`.
    AndAnd,
    /// Logical OR separator `||`.
    OrOr,
    /// Command separator `;`.
    Semicolon,
}

impl Token {
    /// Returns `true` if this token is an operator (anything but a word).
    #[must_use]
    pub fn is_operator(&self) -> bool {
        !matches!(self, Token::Word(_))
    }
}

/// The direction/mode of a redirection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RedirectKind {
    /// Read standard input from a file (`<`).
    In,
    /// Write standard output to a file, truncating it (`>`).
    Out,
    /// Append standard output to a file (`>>`).
    Append,
}

/// A single redirection attached to a [`Command`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Redirect {
    /// Whether the redirect reads, truncates or appends.
    pub kind: RedirectKind,
    /// The file the redirect points at.
    pub target: String,
}

/// A simple command: an argument vector plus any attached redirections.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Command {
    /// The command name followed by its arguments.
    pub argv: Vec<String>,
    /// Redirections in the order they appeared.
    pub redirects: Vec<Redirect>,
}

impl Command {
    /// Returns `true` if the command carries no words and no redirects.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.argv.is_empty() && self.redirects.is_empty()
    }
}

/// The separator that terminates a [`Pipeline`] and links it to the next one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Separator {
    /// The pipeline is the last one, or ended at end-of-input.
    None,
    /// Sequenced with `;`.
    Seq,
    /// Conditional `&&` (run next only on success).
    And,
    /// Conditional `||` (run next only on failure).
    Or,
}

/// A pipeline: one or more [`Command`]s joined by `|`, plus the trailing
/// [`Separator`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pipeline {
    /// The commands joined by `|`, left to right.
    pub commands: Vec<Command>,
    /// The separator after this pipeline.
    pub separator: Separator,
}

/// Errors produced by [`tokenize`] and [`parse`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShellError {
    /// A single quote was opened but never closed.
    UnterminatedSingleQuote,
    /// A double quote was opened but never closed.
    UnterminatedDoubleQuote,
    /// A trailing backslash with no character to escape.
    TrailingBackslash,
    /// A redirection operator had no following filename target.
    MissingRedirectTarget(RedirectKind),
    /// A redirection operator appeared where its target word was an operator.
    UnexpectedOperator,
    /// A pipe was found with no command on one side.
    EmptyPipelineSegment,
    /// A separator (`;`, `&&`, `||`) had no preceding command.
    EmptyCommand,
}

impl fmt::Display for ShellError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ShellError::UnterminatedSingleQuote => write!(f, "unterminated single quote"),
            ShellError::UnterminatedDoubleQuote => write!(f, "unterminated double quote"),
            ShellError::TrailingBackslash => write!(f, "trailing backslash with nothing to escape"),
            ShellError::MissingRedirectTarget(k) => {
                write!(f, "missing target for redirect {k:?}")
            }
            ShellError::UnexpectedOperator => write!(f, "unexpected operator"),
            ShellError::EmptyPipelineSegment => write!(f, "empty command in pipeline"),
            ShellError::EmptyCommand => write!(f, "empty command before separator"),
        }
    }
}

impl std::error::Error for ShellError {}

/// Tokenizes a line of shell-like input into a flat list of [`Token`]s.
///
/// Word boundaries are unquoted whitespace; quoting rules follow the crate
/// documentation. Operators are recognized greedily (`>>` before `>`, `&&`
/// before a lone `&`, `||` before a lone `|`).
///
/// # Errors
///
/// Returns [`ShellError`] on unterminated quotes or a trailing backslash.
///
/// # Example
///
/// ```
/// use nyx_shell::{tokenize, Token};
///
/// let toks = tokenize("cat a.txt | wc -l").unwrap();
/// assert_eq!(toks[0], Token::Word("cat".into()));
/// assert_eq!(toks[2], Token::Pipe);
/// ```
pub fn tokenize(input: &str) -> Result<Vec<Token>, ShellError> {
    let chars: Vec<char> = input.chars().collect();
    let mut tokens: Vec<Token> = Vec::new();
    let mut i = 0;
    let len = chars.len();

    while i < len {
        let c = chars[i];

        // Skip unquoted whitespace between tokens.
        if c.is_whitespace() {
            i += 1;
            continue;
        }

        // Operators (checked before word accumulation).
        match c {
            '|' => {
                if i + 1 < len && chars[i + 1] == '|' {
                    tokens.push(Token::OrOr);
                    i += 2;
                } else {
                    tokens.push(Token::Pipe);
                    i += 1;
                }
                continue;
            }
            '&' => {
                if i + 1 < len && chars[i + 1] == '&' {
                    tokens.push(Token::AndAnd);
                    i += 2;
                    continue;
                }
                // A lone '&' is not a supported operator; treat it as a word
                // character so it can be part of an argument.
            }
            '<' => {
                tokens.push(Token::Less);
                i += 1;
                continue;
            }
            '>' => {
                if i + 1 < len && chars[i + 1] == '>' {
                    tokens.push(Token::GreaterGreater);
                    i += 2;
                } else {
                    tokens.push(Token::Greater);
                    i += 1;
                }
                continue;
            }
            ';' => {
                tokens.push(Token::Semicolon);
                i += 1;
                continue;
            }
            _ => {}
        }

        // Otherwise accumulate a word until we hit an unquoted operator or
        // whitespace.
        let mut word = String::new();
        while i < len {
            let ch = chars[i];

            if ch.is_whitespace() {
                break;
            }
            // Stop at the start of an unquoted operator.
            if matches!(ch, '|' | '<' | '>' | ';') {
                break;
            }
            if ch == '&' && i + 1 < len && chars[i + 1] == '&' {
                break;
            }

            match ch {
                '\'' => {
                    // Single quote: literal until the next single quote.
                    i += 1;
                    let mut closed = false;
                    while i < len {
                        if chars[i] == '\'' {
                            closed = true;
                            i += 1;
                            break;
                        }
                        word.push(chars[i]);
                        i += 1;
                    }
                    if !closed {
                        return Err(ShellError::UnterminatedSingleQuote);
                    }
                }
                '"' => {
                    // Double quote: \ escapes a small set of characters.
                    i += 1;
                    let mut closed = false;
                    while i < len {
                        let dc = chars[i];
                        if dc == '"' {
                            closed = true;
                            i += 1;
                            break;
                        }
                        if dc == '\\' {
                            if i + 1 >= len {
                                return Err(ShellError::UnterminatedDoubleQuote);
                            }
                            let next = chars[i + 1];
                            if matches!(next, '"' | '\\' | '$' | '`') {
                                word.push(next);
                                i += 2;
                            } else {
                                // Backslash is literal before other chars.
                                word.push('\\');
                                i += 1;
                            }
                        } else {
                            word.push(dc);
                            i += 1;
                        }
                    }
                    if !closed {
                        return Err(ShellError::UnterminatedDoubleQuote);
                    }
                }
                '\\' => {
                    // Unquoted backslash escapes the next character literally.
                    if i + 1 >= len {
                        return Err(ShellError::TrailingBackslash);
                    }
                    word.push(chars[i + 1]);
                    i += 2;
                }
                _ => {
                    word.push(ch);
                    i += 1;
                }
            }
        }

        tokens.push(Token::Word(word));
    }

    Ok(tokens)
}

/// Parses a line of shell-like input into a list of [`Pipeline`]s.
///
/// This first [`tokenize`]s the input, then groups words into commands,
/// commands into pipelines (split on `|`), and pipelines on the separators
/// `;`, `&&` and `||`.
///
/// A redirection operator consumes the following [`Token::Word`] as its
/// target; an operator there, or end of input, is an error.
///
/// # Errors
///
/// Returns [`ShellError`] for any tokenizer error, a missing redirect target,
/// an empty pipeline segment (e.g. `a | | b`), or an empty command before a
/// separator (e.g. `&& b`).
///
/// # Example
///
/// ```
/// use nyx_shell::{parse, Separator};
///
/// let p = parse("ls -la; pwd").unwrap();
/// assert_eq!(p[0].commands[0].argv, vec!["ls", "-la"]);
/// assert_eq!(p[0].separator, Separator::Seq);
/// assert_eq!(p[1].commands[0].argv, vec!["pwd"]);
/// ```
pub fn parse(input: &str) -> Result<Vec<Pipeline>, ShellError> {
    let tokens = tokenize(input)?;
    parse_tokens(&tokens)
}

/// Parses an already-tokenized stream into [`Pipeline`]s.
///
/// This is the same logic [`parse`] uses after tokenization, exposed for
/// callers that produce tokens by other means.
///
/// # Errors
///
/// See [`parse`].
pub fn parse_tokens(tokens: &[Token]) -> Result<Vec<Pipeline>, ShellError> {
    let mut pipelines: Vec<Pipeline> = Vec::new();
    let mut current_commands: Vec<Command> = Vec::new();
    let mut current = Command::default();
    // Tracks whether a `|` was seen and is awaiting a right-hand command.
    let mut pipe_pending = false;

    // Finish the in-progress command, pushing it into the current pipeline.
    // Returns an error if a pipe was pending but the command is empty.
    fn push_command(
        current: &mut Command,
        commands: &mut Vec<Command>,
        pipe_pending: bool,
    ) -> Result<(), ShellError> {
        if current.is_empty() {
            if pipe_pending {
                return Err(ShellError::EmptyPipelineSegment);
            }
            // Nothing accumulated and no pipe: nothing to push.
            return Ok(());
        }
        commands.push(std::mem::take(current));
        Ok(())
    }

    let mut i = 0;
    while i < tokens.len() {
        match &tokens[i] {
            Token::Word(w) => {
                current.argv.push(w.clone());
                i += 1;
            }
            Token::Less | Token::Greater | Token::GreaterGreater => {
                let kind = match &tokens[i] {
                    Token::Less => RedirectKind::In,
                    Token::Greater => RedirectKind::Out,
                    Token::GreaterGreater => RedirectKind::Append,
                    _ => unreachable!(),
                };
                // The next token must be a word target.
                match tokens.get(i + 1) {
                    Some(Token::Word(target)) => {
                        current.redirects.push(Redirect {
                            kind,
                            target: target.clone(),
                        });
                        i += 2;
                    }
                    _ => return Err(ShellError::MissingRedirectTarget(kind)),
                }
            }
            Token::Pipe => {
                push_command(&mut current, &mut current_commands, pipe_pending)?;
                // After this, we need a command on the right side.
                if current_commands.is_empty() {
                    return Err(ShellError::EmptyPipelineSegment);
                }
                pipe_pending = true;
                i += 1;
            }
            sep_tok @ (Token::Semicolon | Token::AndAnd | Token::OrOr) => {
                push_command(&mut current, &mut current_commands, pipe_pending)?;
                if current_commands.is_empty() {
                    return Err(ShellError::EmptyCommand);
                }
                let separator = match sep_tok {
                    Token::Semicolon => Separator::Seq,
                    Token::AndAnd => Separator::And,
                    Token::OrOr => Separator::Or,
                    _ => unreachable!(),
                };
                pipelines.push(Pipeline {
                    commands: std::mem::take(&mut current_commands),
                    separator,
                });
                pipe_pending = false;
                i += 1;
            }
        }
    }

    // Flush the final command / pipeline.
    push_command(&mut current, &mut current_commands, pipe_pending)?;
    if !current_commands.is_empty() {
        pipelines.push(Pipeline {
            commands: current_commands,
            separator: Separator::None,
        });
    } else if pipe_pending {
        // Trailing pipe with no right-hand command, e.g. "a |".
        return Err(ShellError::EmptyPipelineSegment);
    }

    Ok(pipelines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenize_simple_words() {
        let toks = tokenize("echo hello world").unwrap();
        assert_eq!(
            toks,
            vec![
                Token::Word("echo".into()),
                Token::Word("hello".into()),
                Token::Word("world".into()),
            ]
        );
    }

    #[test]
    fn tokenize_single_quotes_are_literal() {
        // Inside single quotes, backslashes and other quotes are literal.
        let toks = tokenize(r#"echo 'a b\c"d'"#).unwrap();
        assert_eq!(
            toks,
            vec![
                Token::Word("echo".into()),
                Token::Word(r#"a b\c"d"#.into()),
            ]
        );
    }

    #[test]
    fn tokenize_double_quotes_with_escapes() {
        // \" -> ", \\ -> \, \n stays as backslash+n (not a special escape).
        let toks = tokenize(r#""he said \"hi\" \\ \n""#).unwrap();
        assert_eq!(toks, vec![Token::Word(r#"he said "hi" \ \n"#.into())]);
    }

    #[test]
    fn tokenize_backslash_escape_outside_quotes() {
        // A backslash-space becomes a literal space inside a single word.
        let toks = tokenize(r"a\ b c").unwrap();
        assert_eq!(
            toks,
            vec![Token::Word("a b".into()), Token::Word("c".into())]
        );
    }

    #[test]
    fn tokenize_operators_greedy() {
        let toks = tokenize("a>>b|c<d&&e||f;g").unwrap();
        assert_eq!(
            toks,
            vec![
                Token::Word("a".into()),
                Token::GreaterGreater,
                Token::Word("b".into()),
                Token::Pipe,
                Token::Word("c".into()),
                Token::Less,
                Token::Word("d".into()),
                Token::AndAnd,
                Token::Word("e".into()),
                Token::OrOr,
                Token::Word("f".into()),
                Token::Semicolon,
                Token::Word("g".into()),
            ]
        );
    }

    #[test]
    fn tokenize_adjacent_quotes_concatenate() {
        let toks = tokenize(r#"pre'mid'"post"tail"#).unwrap();
        assert_eq!(toks, vec![Token::Word("premidposttail".into())]);
    }

    #[test]
    fn tokenize_lone_ampersand_is_word_char() {
        // A single '&' is not a supported operator; it stays in the word.
        let toks = tokenize("foo&bar").unwrap();
        assert_eq!(toks, vec![Token::Word("foo&bar".into())]);
    }

    #[test]
    fn tokenize_errors_on_unterminated_quotes() {
        assert_eq!(
            tokenize("echo 'oops"),
            Err(ShellError::UnterminatedSingleQuote)
        );
        assert_eq!(
            tokenize(r#"echo "oops"#),
            Err(ShellError::UnterminatedDoubleQuote)
        );
    }

    #[test]
    fn tokenize_errors_on_trailing_backslash() {
        assert_eq!(tokenize(r"echo foo\"), Err(ShellError::TrailingBackslash));
    }

    #[test]
    fn parse_single_command() {
        let p = parse("ls -la /tmp").unwrap();
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].commands.len(), 1);
        assert_eq!(p[0].commands[0].argv, vec!["ls", "-la", "/tmp"]);
        assert!(p[0].commands[0].redirects.is_empty());
        assert_eq!(p[0].separator, Separator::None);
    }

    #[test]
    fn parse_pipeline_with_redirects() {
        let p = parse("cat < in.txt | grep foo >> out.log").unwrap();
        assert_eq!(p.len(), 1);
        let cmds = &p[0].commands;
        assert_eq!(cmds.len(), 2);

        assert_eq!(cmds[0].argv, vec!["cat"]);
        assert_eq!(
            cmds[0].redirects,
            vec![Redirect {
                kind: RedirectKind::In,
                target: "in.txt".into()
            }]
        );

        assert_eq!(cmds[1].argv, vec!["grep", "foo"]);
        assert_eq!(
            cmds[1].redirects,
            vec![Redirect {
                kind: RedirectKind::Append,
                target: "out.log".into()
            }]
        );
    }

    #[test]
    fn parse_records_all_separators() {
        let p = parse("a && b || c ; d").unwrap();
        assert_eq!(p.len(), 4);
        assert_eq!(p[0].separator, Separator::And);
        assert_eq!(p[1].separator, Separator::Or);
        assert_eq!(p[2].separator, Separator::Seq);
        assert_eq!(p[3].separator, Separator::None);
        assert_eq!(p[0].commands[0].argv, vec!["a"]);
        assert_eq!(p[3].commands[0].argv, vec!["d"]);
    }

    #[test]
    fn parse_redirect_before_args_still_attaches() {
        // Redirects may appear before or after argv words.
        let p = parse("> out.txt echo hi").unwrap();
        let cmd = &p[0].commands[0];
        assert_eq!(cmd.argv, vec!["echo", "hi"]);
        assert_eq!(
            cmd.redirects,
            vec![Redirect {
                kind: RedirectKind::Out,
                target: "out.txt".into()
            }]
        );
    }

    #[test]
    fn parse_missing_redirect_target_errors() {
        assert_eq!(
            parse("echo >"),
            Err(ShellError::MissingRedirectTarget(RedirectKind::Out))
        );
        // A redirect followed by an operator (not a word) is also an error.
        assert_eq!(
            parse("echo > | cat"),
            Err(ShellError::MissingRedirectTarget(RedirectKind::Out))
        );
        assert_eq!(
            parse("cat <"),
            Err(ShellError::MissingRedirectTarget(RedirectKind::In))
        );
    }

    #[test]
    fn parse_empty_pipeline_segments_error() {
        assert_eq!(parse("| cat"), Err(ShellError::EmptyPipelineSegment));
        assert_eq!(parse("cat |"), Err(ShellError::EmptyPipelineSegment));
        assert_eq!(parse("a | | b"), Err(ShellError::EmptyPipelineSegment));
    }

    #[test]
    fn parse_empty_command_before_separator_errors() {
        assert_eq!(parse("&& b"), Err(ShellError::EmptyCommand));
        assert_eq!(parse("; ls"), Err(ShellError::EmptyCommand));
    }

    #[test]
    fn parse_empty_input_is_no_pipelines() {
        assert_eq!(parse("").unwrap(), vec![]);
        assert_eq!(parse("   \t  ").unwrap(), vec![]);
    }

    #[test]
    fn parse_trailing_separator_is_allowed() {
        // A trailing separator simply terminates the last pipeline.
        let p = parse("ls;").unwrap();
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].separator, Separator::Seq);
        assert_eq!(p[0].commands[0].argv, vec!["ls"]);
    }

    #[test]
    fn parse_quoted_redirect_target() {
        let p = parse(r#"echo hi > "my file.txt""#).unwrap();
        assert_eq!(
            p[0].commands[0].redirects,
            vec![Redirect {
                kind: RedirectKind::Out,
                target: "my file.txt".into()
            }]
        );
    }

    #[test]
    fn token_is_operator_classifies() {
        assert!(Token::Pipe.is_operator());
        assert!(Token::Semicolon.is_operator());
        assert!(!Token::Word("x".into()).is_operator());
    }

    #[test]
    fn error_display_is_descriptive() {
        let msg = ShellError::UnterminatedSingleQuote.to_string();
        assert!(msg.contains("single quote"));
        let msg2 = ShellError::MissingRedirectTarget(RedirectKind::Append).to_string();
        assert!(msg2.contains("Append"));
    }

    #[test]
    fn parse_tokens_matches_parse() {
        let input = "a | b > c";
        let toks = tokenize(input).unwrap();
        assert_eq!(parse_tokens(&toks).unwrap(), parse(input).unwrap());
    }
}

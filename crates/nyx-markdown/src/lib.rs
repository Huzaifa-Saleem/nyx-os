//! A small, deterministic CommonMark-subset Markdown to HTML renderer.
//!
//! `nyx-markdown` converts a useful subset of Markdown into HTML using only the
//! Rust standard library. It supports ATX headings (`#`..`######`), paragraphs,
//! inline emphasis (`**bold**`, `*italic*`) and inline `` `code` ``, links
//! `[text](url)`, unordered (`- `/`* `) and ordered (`1. `) lists, fenced code
//! blocks (```` ``` ````), blockquotes (`> `), and horizontal rules (`---`).
//!
//! All text is HTML-escaped (`&`, `<`, `>`, `"`). The renderer is fully
//! deterministic: identical input always produces identical output, with no
//! reliance on wall-clock time or randomness.
//!
//! # Example
//!
//! ```
//! use nyx_markdown::to_html;
//!
//! let html = to_html("# Title\n\nHello **world** and `code`.");
//! assert_eq!(
//!     html,
//!     "<h1>Title</h1>\n<p>Hello <strong>world</strong> and <code>code</code>.</p>\n"
//! );
//! ```
#![forbid(unsafe_code)]

/// Render a Markdown string into an HTML string.
///
/// The renderer handles a practical subset of CommonMark; see the crate-level
/// documentation for the full list of supported constructs. Unknown or
/// unsupported syntax is treated as plain (escaped) text, so this function is
/// total: it never panics on arbitrary input.
///
/// # Example
///
/// ```
/// use nyx_markdown::to_html;
///
/// assert_eq!(to_html("- a\n- b\n"), "<ul>\n<li>a</li>\n<li>b</li>\n</ul>\n");
/// ```
pub fn to_html(md: &str) -> String {
    let lines: Vec<&str> = md.lines().collect();
    let blocks = parse_blocks(&lines);
    let mut out = String::new();
    for block in &blocks {
        render_block(block, &mut out);
    }
    out
}

/// A parsed block-level element of a Markdown document.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Block {
    /// An ATX heading. The level is in the range `1..=6`.
    Heading { level: u8, text: String },
    /// A paragraph of inline content (joined source lines).
    Paragraph(String),
    /// A fenced code block. The optional info string is the language hint.
    Code { lang: Option<String>, code: String },
    /// A blockquote containing already-rendered HTML.
    Quote(String),
    /// A list. `ordered` selects `<ol>` vs `<ul>`; each item is inline source.
    List { ordered: bool, items: Vec<String> },
    /// A horizontal rule.
    HorizontalRule,
}

/// Parse a slice of source lines into a sequence of blocks.
fn parse_blocks(lines: &[&str]) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim_start();

        // Blank line: skip.
        if trimmed.trim().is_empty() {
            i += 1;
            continue;
        }

        // Fenced code block: ``` or ~~~
        if let Some(fence) = fence_marker(trimmed) {
            let lang = trimmed[fence.len()..].trim();
            let lang = if lang.is_empty() {
                None
            } else {
                Some(lang.to_string())
            };
            let mut code_lines = Vec::new();
            i += 1;
            while i < lines.len() {
                let cur = lines[i].trim_start();
                if fence_marker(cur).map(|f| f == fence).unwrap_or(false) {
                    i += 1;
                    break;
                }
                code_lines.push(lines[i]);
                i += 1;
            }
            blocks.push(Block::Code {
                lang,
                code: code_lines.join("\n"),
            });
            continue;
        }

        // Horizontal rule: ---, ***, ___ (3+ of the same marker).
        if is_horizontal_rule(trimmed) {
            blocks.push(Block::HorizontalRule);
            i += 1;
            continue;
        }

        // ATX heading: 1..6 '#' followed by a space (or end of line).
        if let Some((level, text)) = parse_heading(trimmed) {
            blocks.push(Block::Heading { level, text });
            i += 1;
            continue;
        }

        // Blockquote: consume a run of '>'-prefixed lines, then recurse.
        if trimmed.starts_with('>') {
            let mut inner = Vec::new();
            while i < lines.len() {
                let cur = lines[i].trim_start();
                if !cur.starts_with('>') {
                    break;
                }
                // Strip the leading '>' and an optional single space.
                let rest = &cur[1..];
                let rest = rest.strip_prefix(' ').unwrap_or(rest);
                inner.push(rest);
                i += 1;
            }
            let inner_blocks = parse_blocks(&inner);
            let mut inner_html = String::new();
            for b in &inner_blocks {
                render_block(b, &mut inner_html);
            }
            blocks.push(Block::Quote(inner_html));
            continue;
        }

        // Lists: unordered ("- "/"* "/"+ ") or ordered ("1. ").
        if let Some(ordered) = list_marker_kind(trimmed) {
            let mut items = Vec::new();
            while i < lines.len() {
                let cur = lines[i].trim_start();
                match (list_item_content(cur), list_marker_kind(cur)) {
                    (Some(content), Some(kind)) if kind == ordered => {
                        items.push(content.to_string());
                        i += 1;
                    }
                    _ => break,
                }
            }
            blocks.push(Block::List { ordered, items });
            continue;
        }

        // Otherwise: a paragraph runs until a blank line or a block boundary.
        let mut para_lines = Vec::new();
        while i < lines.len() {
            let cur = lines[i];
            let cur_trimmed = cur.trim_start();
            if cur_trimmed.trim().is_empty() {
                break;
            }
            if fence_marker(cur_trimmed).is_some()
                || is_horizontal_rule(cur_trimmed)
                || parse_heading(cur_trimmed).is_some()
                || cur_trimmed.starts_with('>')
                || list_marker_kind(cur_trimmed).is_some()
            {
                break;
            }
            para_lines.push(cur_trimmed);
            i += 1;
        }
        if !para_lines.is_empty() {
            blocks.push(Block::Paragraph(para_lines.join(" ")));
        }
    }
    blocks
}

/// Return the fence marker (``` ``` ``` or `~~~`) if `line` opens/closes a fence.
fn fence_marker(line: &str) -> Option<&str> {
    for marker in ["```", "~~~"] {
        if let Some(info) = line.strip_prefix(marker) {
            // The remainder of an opening fence must not contain the fence char.
            let bad = marker.chars().next().unwrap_or('`');
            if !info.contains(bad) {
                return Some(marker);
            }
        }
    }
    None
}

/// Return `true` if `line` is a horizontal rule (3+ of `-`, `*`, or `_`).
fn is_horizontal_rule(line: &str) -> bool {
    let t = line.trim();
    for marker in ['-', '*', '_'] {
        if t.len() >= 3 && t.chars().all(|c| c == marker) {
            return true;
        }
    }
    false
}

/// Parse an ATX heading, returning `(level, text)` if `line` is one.
fn parse_heading(line: &str) -> Option<(u8, String)> {
    let hashes = line.chars().take_while(|&c| c == '#').count();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    let rest = &line[hashes..];
    // Require a space after the hashes, unless the line is only hashes.
    if rest.is_empty() {
        return Some((hashes as u8, String::new()));
    }
    if !rest.starts_with(' ') {
        return None;
    }
    // Strip optional trailing hashes (closing sequence) and whitespace.
    let text = rest.trim().trim_end_matches('#').trim_end();
    Some((hashes as u8, text.to_string()))
}

/// Determine whether a line starts a list, returning `Some(ordered)`.
fn list_marker_kind(line: &str) -> Option<bool> {
    if line.starts_with("- ") || line.starts_with("* ") || line.starts_with("+ ") {
        return Some(false);
    }
    if ordered_marker_len(line).is_some() {
        return Some(true);
    }
    None
}

/// Length of an ordered-list marker like `12. ` (digits + `.` + space).
fn ordered_marker_len(line: &str) -> Option<usize> {
    let digits = line.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits == 0 {
        return None;
    }
    let after = &line[digits..];
    if after.starts_with(". ") {
        Some(digits + 2)
    } else {
        None
    }
}

/// Extract the content of a list item, stripping its marker.
fn list_item_content(line: &str) -> Option<&str> {
    if line.starts_with("- ") || line.starts_with("* ") || line.starts_with("+ ") {
        return Some(&line[2..]);
    }
    if let Some(len) = ordered_marker_len(line) {
        return Some(&line[len..]);
    }
    None
}

/// Render a single block into the output buffer.
fn render_block(block: &Block, out: &mut String) {
    match block {
        Block::Heading { level, text } => {
            out.push_str(&format!("<h{}>", level));
            out.push_str(&render_inline(text));
            out.push_str(&format!("</h{}>\n", level));
        }
        Block::Paragraph(text) => {
            out.push_str("<p>");
            out.push_str(&render_inline(text));
            out.push_str("</p>\n");
        }
        Block::Code { lang, code } => {
            match lang {
                Some(l) => out.push_str(&format!(
                    "<pre><code class=\"language-{}\">",
                    escape_html(l)
                )),
                None => out.push_str("<pre><code>"),
            }
            out.push_str(&escape_html(code));
            out.push_str("</code></pre>\n");
        }
        Block::Quote(inner_html) => {
            out.push_str("<blockquote>\n");
            out.push_str(inner_html);
            out.push_str("</blockquote>\n");
        }
        Block::List { ordered, items } => {
            let (open, close) = if *ordered {
                ("<ol>\n", "</ol>\n")
            } else {
                ("<ul>\n", "</ul>\n")
            };
            out.push_str(open);
            for item in items {
                out.push_str("<li>");
                out.push_str(&render_inline(item));
                out.push_str("</li>\n");
            }
            out.push_str(close);
        }
        Block::HorizontalRule => {
            out.push_str("<hr />\n");
        }
    }
}

/// HTML-escape the special characters `&`, `<`, `>`, and `"`.
fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

/// Render inline Markdown (emphasis, code, links) within a text run to HTML.
///
/// Inline `` `code` `` spans are handled first and their contents are escaped
/// verbatim (no further inline parsing). Outside of code spans, links and
/// emphasis are recognized, and all literal text is HTML-escaped.
fn render_inline(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '`' => {
                // Inline code span: find the matching closing backtick.
                if let Some(end) = find_char(&chars, i + 1, '`') {
                    let code: String = chars[i + 1..end].iter().collect();
                    out.push_str("<code>");
                    out.push_str(&escape_html(&code));
                    out.push_str("</code>");
                    i = end + 1;
                } else {
                    out.push_str("&#96;");
                    i += 1;
                }
            }
            '[' => {
                // Link: [text](url)
                if let Some((text_span, url, next)) = parse_link(&chars, i) {
                    let label = render_inline(&text_span);
                    out.push_str("<a href=\"");
                    out.push_str(&escape_html(&url));
                    out.push_str("\">");
                    out.push_str(&label);
                    out.push_str("</a>");
                    i = next;
                } else {
                    // Not a well-formed link; '[' is not special, emit literally.
                    out.push('[');
                    i += 1;
                }
            }
            '*' | '_' => {
                // Emphasis: ** / __ (strong) or * / _ (em).
                let marker = c;
                let double = i + 1 < chars.len() && chars[i + 1] == marker;
                let (open_len, tag) = if double { (2, "strong") } else { (1, "em") };
                let mut delim = String::new();
                for _ in 0..open_len {
                    delim.push(marker);
                }
                if let Some(end) = find_str(&chars, i + open_len, &delim) {
                    let inner: String = chars[i + open_len..end].iter().collect();
                    if !inner.is_empty() {
                        out.push('<');
                        out.push_str(tag);
                        out.push('>');
                        out.push_str(&render_inline(&inner));
                        out.push_str("</");
                        out.push_str(tag);
                        out.push('>');
                        i = end + open_len;
                        continue;
                    }
                }
                out.push(marker);
                i += 1;
            }
            _ => {
                out.push_str(&escape_html_char(c));
                i += 1;
            }
        }
    }
    out
}

/// Escape a single character for HTML output.
fn escape_html_char(c: char) -> String {
    match c {
        '&' => "&amp;".to_string(),
        '<' => "&lt;".to_string(),
        '>' => "&gt;".to_string(),
        '"' => "&quot;".to_string(),
        _ => c.to_string(),
    }
}

/// Find the index of the next occurrence of `needle` at or after `from`.
fn find_char(chars: &[char], from: usize, needle: char) -> Option<usize> {
    (from..chars.len()).find(|&j| chars[j] == needle)
}

/// Find the start index of the next occurrence of the multi-char `needle`.
fn find_str(chars: &[char], from: usize, needle: &str) -> Option<usize> {
    let pat: Vec<char> = needle.chars().collect();
    if pat.is_empty() || from >= chars.len() {
        return None;
    }
    let mut j = from;
    while j + pat.len() <= chars.len() {
        if chars[j..j + pat.len()] == pat[..] {
            return Some(j);
        }
        j += 1;
    }
    None
}

/// Parse a link `[text](url)` starting at the `[` index.
///
/// On success returns the link text, the URL, and the index just past the
/// closing parenthesis.
fn parse_link(chars: &[char], start: usize) -> Option<(String, String, usize)> {
    debug_assert_eq!(chars.get(start), Some(&'['));
    let close_bracket = find_char(chars, start + 1, ']')?;
    // The character immediately after ']' must be '('.
    if chars.get(close_bracket + 1) != Some(&'(') {
        return None;
    }
    let close_paren = find_char(chars, close_bracket + 2, ')')?;
    let text: String = chars[start + 1..close_bracket].iter().collect();
    let url: String = chars[close_bracket + 2..close_paren].iter().collect();
    Some((text, url, close_paren + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headings_all_levels() {
        assert_eq!(to_html("# H1"), "<h1>H1</h1>\n");
        assert_eq!(to_html("### H3"), "<h3>H3</h3>\n");
        assert_eq!(to_html("###### H6"), "<h6>H6</h6>\n");
        // Seven hashes is not a heading; it becomes a paragraph.
        assert_eq!(to_html("####### x"), "<p>####### x</p>\n");
        // Trailing closing hashes are stripped.
        assert_eq!(to_html("## Title ##"), "<h2>Title</h2>\n");
    }

    #[test]
    fn paragraphs_join_soft_breaks() {
        assert_eq!(to_html("hello"), "<p>hello</p>\n");
        assert_eq!(to_html("line one\nline two"), "<p>line one line two</p>\n");
        // Blank line separates two paragraphs.
        assert_eq!(to_html("a\n\nb"), "<p>a</p>\n<p>b</p>\n");
    }

    #[test]
    fn inline_emphasis_and_code() {
        assert_eq!(to_html("**bold**"), "<p><strong>bold</strong></p>\n");
        assert_eq!(to_html("*italic*"), "<p><em>italic</em></p>\n");
        assert_eq!(to_html("a `b` c"), "<p>a <code>b</code> c</p>\n");
        // Nested emphasis inside strong.
        assert_eq!(
            to_html("**a *b* c**"),
            "<p><strong>a <em>b</em> c</strong></p>\n"
        );
        // Unmatched marker is emitted literally.
        assert_eq!(to_html("a * b"), "<p>a * b</p>\n");
    }

    #[test]
    fn links_render_anchors() {
        assert_eq!(
            to_html("[Nyx](https://example.com)"),
            "<p><a href=\"https://example.com\">Nyx</a></p>\n"
        );
        // Emphasis works inside link text.
        assert_eq!(
            to_html("[**b**](/x)"),
            "<p><a href=\"/x\"><strong>b</strong></a></p>\n"
        );
        // A bracket without a following parenthesized URL stays literal.
        assert_eq!(to_html("[not a link]"), "<p>[not a link]</p>\n");
    }

    #[test]
    fn unordered_and_ordered_lists() {
        assert_eq!(
            to_html("- a\n- b\n"),
            "<ul>\n<li>a</li>\n<li>b</li>\n</ul>\n"
        );
        assert_eq!(
            to_html("* x\n* y\n"),
            "<ul>\n<li>x</li>\n<li>y</li>\n</ul>\n"
        );
        assert_eq!(
            to_html("1. one\n2. two\n"),
            "<ol>\n<li>one</li>\n<li>two</li>\n</ol>\n"
        );
        // Items may contain inline formatting.
        assert_eq!(
            to_html("- **a**\n- `b`\n"),
            "<ul>\n<li><strong>a</strong></li>\n<li><code>b</code></li>\n</ul>\n"
        );
    }

    #[test]
    fn fenced_code_blocks() {
        assert_eq!(
            to_html("```\nlet x = 1;\n```"),
            "<pre><code>let x = 1;</code></pre>\n"
        );
        // Language hint becomes a class; content is escaped, not parsed.
        assert_eq!(
            to_html("```rust\na < b && c\n```"),
            "<pre><code class=\"language-rust\">a &lt; b &amp;&amp; c</code></pre>\n"
        );
        // Markdown markers inside code are not interpreted.
        assert_eq!(
            to_html("```\n**not bold**\n```"),
            "<pre><code>**not bold**</code></pre>\n"
        );
    }

    #[test]
    fn blockquotes_nest_blocks() {
        assert_eq!(
            to_html("> quoted"),
            "<blockquote>\n<p>quoted</p>\n</blockquote>\n"
        );
        assert_eq!(
            to_html("> # Title\n> text"),
            "<blockquote>\n<h1>Title</h1>\n<p>text</p>\n</blockquote>\n"
        );
    }

    #[test]
    fn horizontal_rules() {
        assert_eq!(to_html("---"), "<hr />\n");
        assert_eq!(to_html("***"), "<hr />\n");
        assert_eq!(to_html("___"), "<hr />\n");
        assert_eq!(to_html("a\n\n---\n\nb"), "<p>a</p>\n<hr />\n<p>b</p>\n");
    }

    #[test]
    fn html_escaping() {
        assert_eq!(
            to_html("a < b & c > d \"e\""),
            "<p>a &lt; b &amp; c &gt; d &quot;e&quot;</p>\n"
        );
        // Escaping applies to heading and link URL text too.
        assert_eq!(to_html("# <tag>"), "<h1>&lt;tag&gt;</h1>\n");
        assert_eq!(
            to_html("[x](a&b)"),
            "<p><a href=\"a&amp;b\">x</a></p>\n"
        );
    }

    #[test]
    fn empty_and_whitespace_input() {
        assert_eq!(to_html(""), "");
        assert_eq!(to_html("\n\n\n"), "");
        assert_eq!(to_html("   "), "");
    }

    #[test]
    fn combined_document() {
        let md = "# Doc\n\nIntro **here**.\n\n- one\n- two\n\n> note\n\n---\n";
        let html = to_html(md);
        let expected = concat!(
            "<h1>Doc</h1>\n",
            "<p>Intro <strong>here</strong>.</p>\n",
            "<ul>\n<li>one</li>\n<li>two</li>\n</ul>\n",
            "<blockquote>\n<p>note</p>\n</blockquote>\n",
            "<hr />\n",
        );
        assert_eq!(html, expected);
    }

    #[test]
    fn unclosed_code_fence_is_handled() {
        // No closing fence: everything after the opener is code, no panic.
        assert_eq!(
            to_html("```\nunterminated"),
            "<pre><code>unterminated</code></pre>\n"
        );
    }
}

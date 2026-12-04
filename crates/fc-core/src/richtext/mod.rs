//! Rich text (DR6): one engine for notes, headings, documents, table cells, tickets, line labels and comments.
//!
//! **Rich text is stored as a Markdown source string.** That string is what `workspace.json` keeps, what MCP tools
//! read and write, and what the editor edits. [`parse`] reads it into a typed [`RichText`] tree, [`to_markdown`]
//! writes a tree back, and `parse(&to_markdown(&text)) == text.normalized()` for every tree. Plain text with no markup
//! parses to one paragraph per line and writes back unchanged. Plain text that happens to contain markup (`5*3*2`,
//! `a==b`, a line starting with `! `) would change meaning, so older notes go through [`escape_plain`] once when they
//! become rich text.
//!
//! The parser is written here instead of using a CommonMark crate because the editor needs the byte range of every
//! marker (to style the source while typing, see [`lines`] and [`inline`]), plain notes must keep their meaning
//! (CommonMark turns 4-space-indented lines into code and `text\n---` into a heading), and the extensions below need
//! a place in the grammar.
//!
//! # The dialect
//!
//! **Every source line is one block.** There are no lazy continuation lines: a line break in a note is a new line,
//! as the user typed it, and a blank line is an empty line.
//!
//! | Block (DR6.2, DR6.4) | Source |
//! |:--|:--|
//! | Large heading, heading, heading 3 | `# `, `## `, `### ` (`####`–`######` read as heading 3) |
//! | Body text, small text | plain line, `-# ` (small: Discord's subtext syntax) |
//! | Quote | `> ` |
//! | Callout info, warning, success, error | `! ` (also `!info `), `!warning `, `!success `, `!error ` |
//! | Bullets | `- ` or `* ` (the character is kept) |
//! | Numbered list | `1. ` (the renderer counts on from the first item, see [`lines::list_numbers`]) |
//! | Checklist | `- [ ] `, `- [x] ` |
//! | Divider | `---` |
//! | Code block | ```` ```lang ```` … ```` ``` ```` |
//! | Toggle (documents) | `::: Summary` (closed) or `:::+ Summary` (open) … `:::` |
//! | Table (documents) | GitHub pipe table: header, `\| --- \| :---: \|`, rows |
//! | Video (documents) | `![caption](asset:<file>)` or `![caption](fc://item/<board>/<item>)` alone on a line |
//! | Indent | two spaces per level before the marker, up to [`MAX_INDENT`] |
//! | Centred | ` {.center}` at the end of a text line (Pandoc attribute syntax) |
//!
//! | Inline (DR6.3, DR6.7, DR6.8, DR6.10) | Source |
//! |:--|:--|
//! | Bold, italic | `**b**`, `*i*` |
//! | Underline | `++u++` (markdown-it's insert syntax) |
//! | Strikethrough | `~~s~~` |
//! | Inline code | `` `c` `` |
//! | Link | `[text](https://…)` |
//! | Internal link | `[text](fc://board/12)`, `[text](fc://item/12/345)` (board, then item) |
//! | Text colour, highlight | `[text]{color=red}`, `[text]{highlight=yellow}`, `[text]{color=red highlight=mint}` |
//! | Size, weight of a span | `[text]{size=24}` (world units, 4–1000), `[text]{weight=700}` (100–900), alone or with the rest |
//! | Family, letter spacing of a span | `[text]{family="Playfair Display"}` (quotes when it has spaces), `[text]{spacing=12}` (percent of the size, −50–200) |
//! | Colour values | a palette name, `#rrggbb` or `project-<id>` (see [`crate::color::ColorRef::parse`]) |
//! | Highlight shorthand | `==text==` (yellow) |
//! | Mention | `@handle` after a space or at the start, or `@{Full Name}` anywhere |
//! | Hashtag | `#tag` (needs a letter) after a space or at the start, or `#{two words}` |
//! | Escape | `\` before a markup character ([`inline::INLINE_SPECIALS`]); at a line start, any punctuation or space |
//!
//! Emphasis may touch punctuation on either side (`**Note:**text` is bold), unlike CommonMark; see [`inline`].
//!
//! # Where the rest lives
//!
//! - [`command`]: `Command::RichText`, edits by structure (tick a box, open a toggle) for the UI and MCP.
//! - [`span_edit`]: a span's size, weight, family and letter spacing, and a link's address, edited in the source (E12.1, E3.3, E9.3).
//! - [`complete`]: `@` mentions, `/` commands and `:` emoji search while typing (DR6.6, DR6.7, DR6.9).
//! - [`edit`]: pure editing functions on (text, selection) → (text, selection) for the editor's shortcuts and
//!   typing conversions (DR6.5), so they are tested without a UI.
//! - [`crate::color::palette`]: the shared colour palette (DR6.1) and the contrast rules.
//! - fc-app's `richtext` module: layout, painting and the editor widget.

pub mod command;
pub mod complete;
pub mod edit;
pub mod inline;
pub mod lines;
pub mod span_edit;
mod parse;
mod serialize;
mod tree;

pub use parse::{parse, parse_spans};
pub use command::{RichTextCheckToggle, RichTextCommand, RichTextFoldToggle, rich_text};
pub use serialize::to_markdown;
pub use tree::{
    Align, BOLD_FONT_WEIGHT, Block, BlockKind, BulletMarker, CalloutTone, ColumnAlign, HeadingLevel, LinkTarget,
    MAX_INDENT, MAX_SPAN_FAMILY_LEN, MAX_SPAN_FONT_SIZE, MAX_SPAN_FONT_WEIGHT, MAX_SPAN_LETTER_SPACING,
    MIN_SPAN_FONT_SIZE, MIN_SPAN_FONT_WEIGHT, MIN_SPAN_LETTER_SPACING, RichText, Span, SpanContent, SpanStyle, Table,
    TextSize, VideoSource, clean_span_family, normalize_spans,
};

impl RichText {
    pub fn parse(source: &str) -> RichText {
        parse(source)
    }

    pub fn to_markdown(&self) -> String {
        to_markdown(self)
    }

    /// The words a reader sees, for search and word counts: one line per block, table cells separated by tabs,
    /// mentions as `@handle`, no markup. Folded toggle content is included.
    pub fn plain_text(&self) -> String {
        let mut lines = Vec::new();
        push_plain_lines(&self.blocks, &mut lines);
        lines.join("\n")
    }

    /// The lines of [`Self::plain_text`] with their spans, for setting each span in its own size and weight (a
    /// Design label's measure and SVG). Blocks that have no spans (code, dividers, videos) are one plain span.
    pub fn span_lines(&self) -> Vec<Vec<Span>> {
        let mut lines = Vec::new();
        push_span_lines(&self.blocks, &mut lines);
        lines
    }

    /// The font families the spans of this text set for themselves (E12.1), each once, in order of first use.
    pub fn span_families(&self) -> Vec<String> {
        let mut families: Vec<String> = Vec::new();
        for span in self.span_lines().iter().flatten() {
            let Some(family) = &span.style.font_family else { continue };
            if !families.iter().any(|known| known.eq_ignore_ascii_case(family)) {
                families.push(family.clone());
            }
        }
        families
    }

    /// Words in [`Self::plain_text`] (DR5.3 word count): runs of characters between whitespace.
    pub fn word_count(&self) -> usize {
        self.plain_text().split_whitespace().count()
    }
}

/// The font families the spans of a Markdown source set for themselves ([`RichText::span_families`]). Skips the
/// parse for the common source that has none.
pub fn span_families_of(source: &str) -> Vec<String> {
    if !source.contains("family=") {
        return Vec::new();
    }
    parse(source).span_families()
}

/// Plain text of a Markdown source (see [`RichText::plain_text`]).
pub fn plain_text(source: &str) -> String {
    parse(source).plain_text()
}

/// Markdown source whose text is exactly `text`, with every character that would read as markup escaped.
///
/// For text written before rich text existed (a note from an older file): `5*3*2`, `a==b`, `#{x}` or a line
/// starting with `! ` are plain text there, but markup in the dialect. Run it once when such text becomes rich text.
pub fn escape_plain(text: &str) -> String {
    let paragraph = |line: &str| {
        Block::new(BlockKind::Paragraph { size: TextSize::Body, content: vec![Span::plain(line)] })
    };
    to_markdown(&RichText { blocks: text.split('\n').map(paragraph).collect() })
}

fn spans_text(spans: &[Span]) -> String {
    spans.iter().map(Span::display_text).collect()
}

fn push_plain_lines(blocks: &[Block], lines: &mut Vec<String>) {
    for block in blocks {
        match &block.kind {
            BlockKind::Code { code, .. } => lines.push(code.clone()),
            BlockKind::Divider => lines.push(String::new()),
            BlockKind::Video { caption, .. } => lines.push(caption.clone()),
            BlockKind::Toggle { summary, children, .. } => {
                lines.push(spans_text(summary));
                push_plain_lines(children, lines);
            }
            BlockKind::Table(table) => {
                for row in std::iter::once(&table.header).chain(&table.rows) {
                    let cells: Vec<String> = row.iter().map(|cell| spans_text(cell)).collect();
                    lines.push(cells.join("\t"));
                }
            }
            BlockKind::Paragraph { content, .. }
            | BlockKind::Heading { content, .. }
            | BlockKind::Quote { content }
            | BlockKind::Callout { content, .. }
            | BlockKind::Bullet { content, .. }
            | BlockKind::Numbered { content, .. }
            | BlockKind::Check { content, .. } => lines.push(spans_text(content)),
        }
    }
}

fn push_span_lines(blocks: &[Block], lines: &mut Vec<Vec<Span>>) {
    let plain_line = |text: &str| if text.is_empty() { Vec::new() } else { vec![Span::plain(text)] };
    for block in blocks {
        match &block.kind {
            BlockKind::Code { code, .. } => lines.push(plain_line(code)),
            BlockKind::Divider => lines.push(Vec::new()),
            BlockKind::Video { caption, .. } => lines.push(plain_line(caption)),
            BlockKind::Toggle { summary, children, .. } => {
                lines.push(summary.clone());
                push_span_lines(children, lines);
            }
            BlockKind::Table(table) => {
                for row in std::iter::once(&table.header).chain(&table.rows) {
                    let mut line: Vec<Span> = Vec::new();
                    for (index, cell) in row.iter().enumerate() {
                        if index > 0 {
                            line.push(Span::plain("\t"));
                        }
                        line.extend(cell.iter().cloned());
                    }
                    lines.push(line);
                }
            }
            BlockKind::Paragraph { content, .. }
            | BlockKind::Heading { content, .. }
            | BlockKind::Quote { content }
            | BlockKind::Callout { content, .. }
            | BlockKind::Bullet { content, .. }
            | BlockKind::Numbered { content, .. }
            | BlockKind::Check { content, .. } => lines.push(content.clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_drops_markup_and_keeps_words() {
        let source = "# **Title**\n- [x] buy *milk* @ana\n```\ncode here\n```\n| a | b |\n| - | - |\n| 1 | 2 |";
        assert_eq!(plain_text(source), "Title\nbuy milk @ana\ncode here\na\tb\n1\t2");
    }

    #[test]
    fn plain_notes_from_older_files_stay_the_same_text() {
        let note = "Shopping\neggs, 2 * milk\n\nC:\\path and 50% off!";
        assert_eq!(plain_text(note), note);
        assert_eq!(to_markdown(&parse(note)), note);
        let indented = "Shopping\n  eggs\n    milk";
        assert_eq!(to_markdown(&parse(indented)), indented);
        assert_eq!(plain_text(indented), "Shopping\neggs\nmilk", "indentation is formatting, not text");
    }

    #[test]
    fn a_backslash_before_a_character_that_is_not_markup_stays_in_the_text() {
        for note in ["¯\\_(ツ)_/¯", "C:\\repo\\.git", "a\\b", "trailing\\", "pi is 3\\.14"] {
            assert_eq!(plain_text(note), note);
            assert_eq!(to_markdown(&parse(note)), note);
        }
    }

    #[test]
    fn escaped_plain_text_reads_back_as_the_same_text_with_no_markup() {
        let notes = [
            "5*3*2 and a==b and x++y++",
            "~~not struck~~ `not code` [not](a link) [x]{color=red}",
            "@ana #tag #{ruby} ¯\\_(ツ)_/¯ \\\\server\\share \\*",
            "! not a callout\n# not a heading\n- not a bullet\n1. not a list\n> not a quote\n---\n::: no toggle",
            "   odd indent\n\ntrailing space \nwide {.center}",
            "😀 漢字 | a | b |\n| - | - |",
        ];
        for note in notes {
            let source = escape_plain(note);
            let text = parse(&source);
            assert_eq!(text.plain_text(), note, "{source:?}");
            for block in &text.blocks {
                let BlockKind::Paragraph { content, .. } = &block.kind else { panic!("{note:?} gave {block:?}") };
                assert!(content.iter().all(|span| span.style == SpanStyle::default()), "{note:?} gave {content:?}");
                assert!(content.iter().all(|span| matches!(span.content, SpanContent::Text(_))), "{note:?}");
            }
        }
    }

    #[test]
    fn span_lines_match_the_lines_of_plain_text() {
        let source = "# **Title** [big]{size=40}\n- [x] buy *milk* @ana\n```\ncode here\n```\n\
                      | a | b |\n| - | - |\n| 1 | 2 |\n\nend";
        let text = parse(source);
        let joined: Vec<String> = text.span_lines().iter().map(|spans| spans_text(spans)).collect();
        assert_eq!(joined.join("\n"), text.plain_text());
        assert_eq!(text.span_lines()[0][1].style.font_size, None);
        assert_eq!(text.span_lines()[0][2].style.font_size, Some(40));
    }

    #[test]
    fn the_families_spans_set_are_listed_once_each() {
        let source = "[a]{family=Inter} [b]{family=\"Open Sans\"}\n[c]{family=inter} plain";
        assert_eq!(parse(source).span_families(), vec!["Inter".to_owned(), "Open Sans".to_owned()]);
        assert_eq!(span_families_of(source).len(), 2);
        assert!(span_families_of("**bold** only").is_empty());
    }

    #[test]
    fn word_count_counts_visible_words() {
        assert_eq!(parse("**two words**\n- [ ] and three more").word_count(), 5);
    }

    #[test]
    fn the_tree_serializes_to_json_for_agents_and_the_web_view() {
        let text = parse("**b** [x]{color=red}");
        let json = serde_json::to_string(&text).unwrap();
        assert!(json.contains(r#""color":{"type":"palette","name":"red"}"#), "{json}");
        assert_eq!(serde_json::from_str::<RichText>(&json).unwrap(), text);
    }
}

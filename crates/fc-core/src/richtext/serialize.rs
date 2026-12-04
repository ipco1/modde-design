//! [`RichText`] → Markdown source.
//!
//! The contract: `parse(&to_markdown(text)) == text.normalized()` for every tree, and Markdown written by a person
//! keeps its spelling where the tree allows it (bullet characters, numbers, `! ` callouts).
//!
//! Escaping is as light as possible: each line is first written without escapes, then parsed back. Only when that
//! reads differently is the line written again with every special character escaped. So a note that says
//! `2 * 3 = 6` stays `2 * 3 = 6`, and literal `**` in text becomes `\*\*`.
//!
//! Delimiters can't express every tree: when two marks overlap without nesting and the split falls on a space
//! (`**a ++b** c++`), the reopened `++` would sit before whitespace and not open. For those lines the last resort
//! writes every styled span as an attribute span, `[b]{bold underline}`, which has no such limit.

use super::lines::{CENTER_SUFFIX, INDENT_SPACES, video_markdown};
use super::inline::INLINE_SPECIALS;
use crate::color::ColorRef;
use super::parse::parse;
use super::tree::{
    Align, Block, BlockKind, ColumnAlign, Mark, RichText, Span, SpanContent, SpanStyle, Table, TextSize,
};


/// How a line is written, from the lightest to the most explicit. Each is tried until one reads back.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Writing {
    /// Text as it is, marks as delimiters.
    Light,
    /// Every character that could start markup escaped, marks as delimiters.
    Escaped,
    /// Escaped, and marks as `[text]{bold italic}` attribute spans.
    Attributes,
}

impl Writing {
    const ALL: [Writing; 3] = [Writing::Light, Writing::Escaped, Writing::Attributes];

    fn escapes(self) -> bool {
        self != Writing::Light
    }
}

/// Writes `text` as Markdown. Blocks are joined with `\n`.
pub fn to_markdown(text: &RichText) -> String {
    let text = text.normalized();
    let lines: Vec<String> = text.blocks.iter().map(write_block).collect();
    lines.join("\n")
}

/// Writes one block in the lightest [`Writing`] that reads back as the same block.
fn write_block(block: &Block) -> String {
    for writing in Writing::ALL {
        let written = write_block_with(block, writing);
        // A line that starts with `|` can join a table above it, and `:::` can close a toggle around it: checking
        // the line alone can't see that, so those are always escaped.
        let after_indent = written.trim_start_matches(' ');
        let depends_on_neighbours = after_indent.starts_with('|') || after_indent == ":::";
        if writing == Writing::Light && block.content().is_some() && depends_on_neighbours {
            continue;
        }
        if parse(&written).blocks.as_slice() == std::slice::from_ref(block) {
            return written;
        }
    }
    write_block_with(block, Writing::Attributes)
}

fn write_block_with(block: &Block, writing: Writing) -> String {
    let indent = " ".repeat(usize::from(block.indent) * INDENT_SPACES);
    let text_line = |prefix: &str, content: &[Span]| {
        let inline = write_spans(content, writing, LineStart::Yes);
        let suffix = match (block.align, inline.is_empty()) {
            (Align::Left, _) => String::new(),
            (Align::Center, true) => CENTER_SUFFIX.to_owned(),
            (Align::Center, false) => format!(" {CENTER_SUFFIX}"),
        };
        format!("{indent}{prefix}{inline}{suffix}")
    };
    match &block.kind {
        BlockKind::Paragraph { size: TextSize::Body, content } => text_line("", content),
        BlockKind::Paragraph { size: TextSize::Small, content } => text_line("-# ", content),
        BlockKind::Heading { level, content } => text_line(&format!("{} ", "#".repeat(level.hashes())), content),
        BlockKind::Quote { content } => text_line("> ", content),
        BlockKind::Callout { tone, content } => text_line(tone.prefix(), content),
        BlockKind::Bullet { marker, content } => text_line(&format!("{} ", marker.as_char()), content),
        BlockKind::Numbered { number, content } => text_line(&format!("{number}. "), content),
        BlockKind::Check { marker, is_checked, content } => {
            let check = if *is_checked { "x" } else { " " };
            text_line(&format!("{} [{check}] ", marker.as_char()), content)
        }
        BlockKind::Code { language, code } => write_code(&indent, language, code),
        BlockKind::Divider => format!("{indent}---"),
        BlockKind::Toggle { is_open, summary, children } => {
            let marker = if *is_open { ":::+ " } else { "::: " };
            let mut lines = vec![format!("{indent}{marker}{}", write_spans(summary, writing, LineStart::No))];
            lines.extend(children.iter().map(write_block));
            lines.push(format!("{indent}:::"));
            lines.join("\n")
        }
        BlockKind::Table(table) => write_table(&indent, table, writing),
        BlockKind::Video { caption, source } => {
            format!("{indent}{}", video_markdown(caption, source))
        }
    }
}

fn write_code(indent: &str, language: &str, code: &str) -> String {
    // The fence must be longer than any backtick-only line inside, or that line would close it.
    let longest_inner = code
        .split('\n')
        .map(str::trim)
        .filter(|line| !line.is_empty() && line.bytes().all(|b| b == b'`'))
        .map(str::len)
        .max()
        .unwrap_or(0);
    let fence = "`".repeat((longest_inner + 1).max(3));
    let language: String = language.chars().filter(|&c| c != '`' && c != '\n').collect();
    let mut lines = vec![format!("{indent}{fence}{}", language.trim())];
    if !code.is_empty() {
        lines.extend(code.split('\n').map(|line| format!("{indent}{line}")));
    }
    lines.push(format!("{indent}{fence}"));
    lines.join("\n")
}

fn write_table(indent: &str, table: &Table, writing: Writing) -> String {
    let row = |cells: &[Vec<Span>]| {
        let written: Vec<String> = cells.iter().map(|cell| write_spans(cell, writing, LineStart::No)).collect();
        format!("{indent}| {} |", written.join(" | "))
    };
    let delimiter: Vec<&str> = table
        .columns
        .iter()
        .map(|align| match align {
            ColumnAlign::Default => "---",
            ColumnAlign::Left => ":---",
            ColumnAlign::Center => ":---:",
            ColumnAlign::Right => "---:",
        })
        .collect();
    let mut lines = vec![row(&table.header), format!("{indent}| {} |", delimiter.join(" | "))];
    lines.extend(table.rows.iter().map(|cells| row(cells)));
    lines.join("\n")
}

/// Whether the content is the first thing on its line, where `-`, `>`, `1.` and friends are block markers.
#[derive(Clone, Copy, PartialEq, Eq)]
enum LineStart {
    Yes,
    No,
}

/// Inline content: links outermost, then colour spans, then the delimiter marks.
fn write_spans(spans: &[Span], writing: Writing, line_start: LineStart) -> String {
    let mut out = String::new();
    let mut index = 0;
    while index < spans.len() {
        let link = spans[index].style.link.clone();
        let end = run_end(spans, index, |span| span.style.link == link);
        let inner = write_colour_groups(&spans[index..end], writing);
        match &link {
            Some(target) => out.push_str(&format!("[{inner}]({})", escape_url(&target.to_url()))),
            None => out.push_str(&inner),
        }
        index = end;
    }
    if writing.escapes() && line_start == LineStart::Yes && starts_with_literal_text(spans) {
        escape_line_start(&mut out);
    }
    out
}

/// Whether the first written character is literal text (and so could be misread as a block marker). Markup at the
/// start of a line never reads as one: emphasis can't be followed by a space, and `[`, `@{`, `#{` aren't markers.
fn starts_with_literal_text(spans: &[Span]) -> bool {
    matches!(spans.first(), Some(Span { content: SpanContent::Text(_), style }) if *style == SpanStyle::default())
}

fn run_end(spans: &[Span], start: usize, is_same: impl Fn(&Span) -> bool) -> usize {
    spans[start..].iter().position(|span| !is_same(span)).map_or(spans.len(), |offset| start + offset)
}

fn write_colour_groups(spans: &[Span], writing: Writing) -> String {
    if writing == Writing::Attributes {
        return write_as_attributes(spans);
    }
    let mut out = String::new();
    let mut index = 0;
    while index < spans.len() {
        let group = Attributes::of(&spans[index].style);
        let end = run_end(spans, index, |span| Attributes::of(&span.style) == group);
        let inner = write_marks(&spans[index..end], writing);
        if group.is_set() {
            out.push_str(&format!("[{inner}]{{{group}}}"));
        } else {
            out.push_str(&inner);
        }
        index = end;
    }
    out
}

/// Every styled span as its own `[content]{attributes}` (the link is already written around them).
fn write_as_attributes(spans: &[Span]) -> String {
    let mut out = String::new();
    for span in spans {
        let mut content = String::new();
        write_content(&mut content, span, Writing::Attributes);
        let mut words: Vec<String> =
            Mark::ALL.into_iter().filter(|mark| mark.is_on(&span.style)).map(|mark| mark.word().to_owned()).collect();
        let attributes = Attributes::of(&span.style);
        if attributes.is_set() {
            words.push(attributes.to_string());
        }
        if words.is_empty() {
            out.push_str(&content);
        } else {
            out.push_str(&format!("[{content}]{{{}}}", words.join(" ")));
        }
    }
    out
}

/// The key=value attributes of a `[text]{...}` span: what a style sets besides the delimiter marks and the link.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Attributes<'a> {
    color: Option<ColorRef>,
    highlight: Option<ColorRef>,
    font_size: Option<u16>,
    font_weight: Option<u16>,
    font_family: Option<&'a str>,
    letter_spacing: Option<i16>,
}

impl<'a> Attributes<'a> {
    fn of(style: &'a SpanStyle) -> Self {
        Attributes {
            color: style.color,
            highlight: style.highlight,
            font_size: style.font_size,
            font_weight: style.font_weight,
            font_family: style.font_family.as_deref(),
            letter_spacing: style.letter_spacing,
        }
    }

    fn is_set(&self) -> bool {
        self.color.is_some()
            || self.highlight.is_some()
            || self.font_size.is_some()
            || self.font_weight.is_some()
            || self.font_family.is_some()
            || self.letter_spacing.is_some()
    }
}

impl std::fmt::Display for Attributes<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut parts = Vec::new();
        if let Some(color) = self.color {
            parts.push(format!("color={color}"));
        }
        if let Some(highlight) = self.highlight {
            parts.push(format!("highlight={highlight}"));
        }
        if let Some(size) = self.font_size {
            parts.push(format!("size={size}"));
        }
        if let Some(weight) = self.font_weight {
            parts.push(format!("weight={weight}"));
        }
        if let Some(family) = self.font_family {
            parts.push(format!("family=\"{family}\""));
        }
        if let Some(spacing) = self.letter_spacing {
            parts.push(format!("spacing={spacing}"));
        }
        f.write_str(&parts.join(" "))
    }
}

/// The delimiter marks, closed innermost first. Marks that start together open longest-lasting first, so the
/// outer one is the one that runs on and nothing has to be closed and reopened.
fn write_marks(spans: &[Span], writing: Writing) -> String {
    let mut out = String::new();
    let mut open: Vec<Mark> = Vec::new();
    for (index, span) in spans.iter().enumerate() {
        let wanted = |mark: &Mark| mark.is_on(&span.style);
        let keep = open.iter().take_while(|mark| wanted(mark)).count();
        for mark in open.drain(keep..).rev() {
            out.push_str(mark.delimiter());
        }
        let mut opening: Vec<Mark> = Mark::ALL
            .into_iter()
            .filter(|mark| mark.is_on(&span.style) && !open.iter().any(|open_mark| open_mark.word() == mark.word()))
            .collect();
        opening.sort_by_key(|mark| std::cmp::Reverse(run_end(spans, index, |later| mark.is_on(&later.style))));
        for mark in opening {
            out.push_str(mark.delimiter());
            open.push(mark);
        }
        write_content(&mut out, span, writing);
    }
    for mark in open.into_iter().rev() {
        out.push_str(mark.delimiter());
    }
    out
}

fn write_content(out: &mut String, span: &Span, writing: Writing) {
    match &span.content {
        SpanContent::Text(text) => match writing {
            Writing::Light => out.push_str(text),
            Writing::Escaped | Writing::Attributes => {
                for c in text.chars() {
                    if INLINE_SPECIALS.contains(&c) {
                        out.push('\\');
                    }
                    out.push(c);
                }
            }
        },
        SpanContent::Code(code) => out.push_str(&code_span(code)),
        SpanContent::Mention(name) => write_word(out, '@', name, writing, |c| c.is_alphanumeric() || "_-.".contains(c)),
        SpanContent::Hashtag(name) => write_word(out, '#', name, writing, |c| c.is_alphanumeric() || "_-".contains(c)),
    }
}

/// `@name` when it reads back on its own, `@{name}` otherwise (always with full escaping).
fn write_word(out: &mut String, sigil: char, name: &str, writing: Writing, is_word_char: fn(char) -> bool) {
    let name: String = name.chars().filter(|&c| c != '}' && c != '\n').collect();
    let is_simple = name.chars().all(is_word_char) && !name.ends_with(['.', '-']);
    if writing == Writing::Light && is_simple {
        out.push(sigil);
        out.push_str(&name);
    } else {
        out.push(sigil);
        out.push('{');
        out.push_str(&name);
        out.push('}');
    }
}

/// A code span with a fence longer than any backtick run inside, padded when the code starts or ends with a
/// backtick or would lose a space to CommonMark's padding rule.
fn code_span(code: &str) -> String {
    let longest_run = code.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat(longest_run + 1);
    let is_all_spaces = code.bytes().all(|b| b == b' ');
    let needs_padding = code.starts_with('`')
        || code.ends_with('`')
        || (code.len() >= 2 && code.starts_with(' ') && code.ends_with(' ') && !is_all_spaces);
    if needs_padding { format!("{fence} {code} {fence}") } else { format!("{fence}{code}{fence}") }
}

pub(crate) fn escape_url(url: &str) -> String {
    let mut out = String::with_capacity(url.len());
    for c in url.chars() {
        if c == ')' || c == '\\' {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// With full escaping, nothing at the start of a line may read as a block marker or indentation.
fn escape_line_start(line: &mut String) {
    let Some(first) = line.chars().next() else { return };
    if first == ' ' || (first.is_ascii_punctuation() && !line.starts_with('\\')) {
        line.insert(0, '\\');
        return;
    }
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    if digits > 0 && line[digits..].starts_with('.') {
        line.insert(digits, '\\');
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::palette::PaletteColor;
    use crate::richtext::tree::{BulletMarker, CalloutTone, HeadingLevel, LinkTarget, MAX_INDENT, SpanStyle};

    /// A span style with only these marks.
    fn marks(is_bold: bool, is_italic: bool, is_underlined: bool, is_struck: bool) -> SpanStyle {
        SpanStyle { is_bold, is_italic, is_underlined, is_struck, ..Default::default() }
    }

    fn round_trip(source: &str) -> String {
        to_markdown(&parse(source))
    }

    #[test]
    fn canonical_markdown_is_written_back_unchanged() {
        let sources = [
            "plain text\n\nwith an empty line",
            "# Large\n## Heading\n### Three\n-# small print",
            "> quote\n! info\n!warning careful\n!success done\n!error broken",
            "- dash\n* star\n  - nested\n1. one\n2. two\n- [ ] todo\n- [x] done",
            "```rust\nfn main() {}\n```\n---\n::: More\ninside\n:::\n:::+ Open\n:::",
            "| a | b |\n| --- | :---: |\n| 1 | 2 |",
            "**b** *i* ++u++ ~~s~~ `c` [l](https://x.y) [t]{color=red} [h]{highlight=yellow} @ana #mood",
            "***both*** [**bold link**](fc://item/1/2) # not a heading inside",
            "Centred {.center}\n## Title {.center}",
            "2 * 3 = 6, C++ and a_b_c, mail@host.com",
        ];
        for source in sources {
            assert_eq!(round_trip(source), source);
        }
    }

    #[test]
    fn family_and_letter_spacing_are_written_as_attributes_and_read_back() {
        let styled = SpanStyle {
            font_family: Some("Playfair Display".into()),
            letter_spacing: Some(-5),
            font_size: Some(32),
            ..Default::default()
        };
        let text = paragraph(vec![Span::plain("a "), Span::text("big", styled), Span::plain(" word")]);
        let written = to_markdown(&text);
        assert_eq!(written, "a [big]{size=32 family=\"Playfair Display\" spacing=-5} word");
        assert_eq!(parse(&written), text);
        assert_eq!(round_trip("[x]{spacing=12 family=Inter}"), "[x]{family=\"Inter\" spacing=12}");
        let out_of_range = parse("[x]{spacing=201}");
        assert_eq!(out_of_range.plain_text(), "[x]{spacing=201}", "out of range is text");
    }

    #[test]
    fn size_and_weight_are_written_as_attributes_and_read_back() {
        let big = SpanStyle { font_size: Some(32), font_weight: Some(800), ..Default::default() };
        let text = paragraph(vec![Span::plain("a "), Span::text("big", big), Span::plain(" word")]);
        let written = to_markdown(&text);
        assert_eq!(written, "a [big]{size=32 weight=800} word");
        assert_eq!(parse(&written), text);
        assert_eq!(round_trip("[x]{weight=300 color=red size=9}"), "[x]{color=red size=9 weight=300}");
        let bold_and_big = SpanStyle { is_bold: true, font_size: Some(20), ..Default::default() };
        let text = paragraph(vec![Span::text("both", bold_and_big)]);
        assert_eq!(to_markdown(&text), "[**both**]{size=20}");
        assert_eq!(parse(&to_markdown(&text)), text);
    }

    #[test]
    fn literal_markup_characters_are_escaped_only_when_needed() {
        let text = paragraph(vec![Span::plain("**not bold**")]);
        let written = to_markdown(&text);
        assert_eq!(written, r"\*\*not bold\*\*");
        assert_eq!(parse(&written), text);
    }

    #[test]
    fn text_that_looks_like_a_block_marker_is_escaped_at_line_start() {
        for literal in ["- not a bullet", "# not a heading", "1. not a number", "---", "> no", "  spaced", "::: x"] {
            let text = paragraph(vec![Span::plain(literal)]);
            assert_eq!(parse(&to_markdown(&text)), text, "{literal:?} -> {:?}", to_markdown(&text));
        }
    }

    #[test]
    fn numbered_lists_bullets_and_callouts_keep_their_spelling() {
        assert_eq!(round_trip("7. seven\n* star\n! note"), "7. seven\n* star\n! note");
    }

    #[test]
    fn non_canonical_spellings_settle_after_one_pass() {
        let sources =
            ["#### h4", "- [X] done", "!info x", "```\ncode", "::: open\nx", "==mark==", "`` x ``", "| a |\n|:-:|"];
        for source in sources {
            let once = round_trip(source);
            assert_eq!(round_trip(&once), once, "{source:?}");
            assert_eq!(parse(&once), parse(source), "{source:?}");
        }
    }

    #[test]
    fn mentions_and_hashtags_fall_back_to_braces_when_needed() {
        let spans = vec![
            Span::plain("x"),
            Span { content: SpanContent::Mention("ana".into()), style: SpanStyle::default() },
            Span { content: SpanContent::Hashtag("2024".into()), style: SpanStyle::default() },
        ];
        let text = RichText { blocks: vec![Block::new(BlockKind::Paragraph { size: TextSize::Body, content: spans })] };
        let written = to_markdown(&text);
        assert_eq!(parse(&written), text, "{written}");
        assert!(written.contains("@{ana}"));
    }

    #[test]
    fn code_with_backticks_and_fence_lines_reads_back() {
        let spans = vec![Span { content: SpanContent::Code("a ``b`` `".into()), style: SpanStyle::default() }];
        let text = RichText {
            blocks: vec![
                Block::new(BlockKind::Paragraph { size: TextSize::Body, content: spans }),
                Block::new(BlockKind::Code { language: "md".into(), code: "```\ninside\n````".into() }),
            ],
        };
        assert_eq!(parse(&to_markdown(&text)), text, "{}", to_markdown(&text));
    }

    /// A small deterministic generator, so the fuzz test needs no extra crate.
    struct Random(u64);

    impl Random {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }

        fn below(&mut self, limit: usize) -> usize {
            usize::try_from(self.next() % limit as u64).expect("small")
        }

        fn chance(&mut self, one_in: usize) -> bool {
            self.below(one_in) == 0
        }
    }

    const PIECES: &[&str] = &[
        "a", "word", " ", "  ", "*", "**", "_", "~", "~~", "+", "++", "=", "==", "`", "[", "]", "(", ")", "{", "}",
        "\\",
        "@", "#", "|", "-", ">", "!", ":", ".", "1.", "é", "x y", "{.center}", "\t",
    ];

    /// One to `max_pieces` pieces of [`PIECES`].
    fn random_text(random: &mut Random, max_pieces: usize) -> String {
        let count = 1 + random.below(max_pieces);
        (0..count).map(|_| PIECES[random.below(PIECES.len())]).collect()
    }

    fn paragraph(content: Vec<Span>) -> RichText {
        RichText { blocks: vec![Block::new(BlockKind::Paragraph { size: TextSize::Body, content })] }
    }

    fn random_spans(random: &mut Random) -> Vec<Span> {
        let count = random.below(6);
        (0..count)
            .map(|_| {
                let content = match random.below(10) {
                    0 => SpanContent::Code(random_text(random, 3)),
                    1 => SpanContent::Mention(["ana", "a.b", "Isaac G", "x-"][random.below(4)].into()),
                    2 => SpanContent::Hashtag(["mood", "2024", "two words"][random.below(3)].into()),
                    _ => SpanContent::Text(random_text(random, 4)),
                };
                let mut style = marks(random.chance(3), random.chance(3), random.chance(5), random.chance(5));
                if random.chance(5) {
                    style.color = Some(ColorRef::Palette { name: PaletteColor::Red });
                }
                if random.chance(6) {
                    style.highlight = Some(ColorRef::Custom { rgba: crate::Rgba::rgb(1, 2, 3) });
                }
                if random.chance(6) {
                    style.font_size = Some([4, 12, 24, 1000][random.below(4)]);
                }
                if random.chance(6) {
                    style.font_weight = Some([100, 400, 700, 900][random.below(4)]);
                }
                if random.chance(8) {
                    style.font_family = Some(["Inter", "Playfair Display", "Geist Mono"][random.below(3)].into());
                }
                if random.chance(8) {
                    style.letter_spacing = Some([-50, -5, 0, 12, 200][random.below(5)]);
                }
                if random.chance(5) {
                    style.link = Some(if random.chance(2) {
                        LinkTarget::Url { url: "https://a.b/(c)".into() }
                    } else {
                        LinkTarget::Item { board: 1, item: 2 }
                    });
                }
                Span { content, style }
            })
            .collect()
    }

    fn random_block(random: &mut Random, depth: usize) -> Block {
        let spans = random_spans(random);
        let kind = match random.below(13) {
            0 => {
                let level = [HeadingLevel::One, HeadingLevel::Two, HeadingLevel::Three][random.below(3)];
                BlockKind::Heading { level, content: spans }
            }
            1 => BlockKind::Quote { content: spans },
            2 => BlockKind::Callout { tone: CalloutTone::ALL[random.below(4)], content: spans },
            3 => BlockKind::Bullet { marker: BulletMarker::Star, content: spans },
            4 => BlockKind::Numbered { number: u32::try_from(random.below(20)).expect("small"), content: spans },
            5 => BlockKind::Check { marker: BulletMarker::Dash, is_checked: random.chance(2), content: spans },
            6 => {
                let lines: Vec<String> = (0..random.below(3)).map(|_| random_text(random, 1)).collect();
                BlockKind::Code { language: "rs".into(), code: lines.join("\n") }
            }
            7 => BlockKind::Divider,
            8 if depth < 2 => BlockKind::Toggle {
                is_open: random.chance(2),
                summary: spans,
                children: (0..random.below(3)).map(|_| random_block(random, depth + 1)).collect(),
            },
            9 => BlockKind::Table(Table {
                columns: vec![ColumnAlign::Default, ColumnAlign::Right],
                header: vec![spans, random_spans(random)],
                rows: vec![vec![random_spans(random), random_spans(random)]],
            }),
            10 => BlockKind::Paragraph { size: TextSize::Small, content: spans },
            _ => BlockKind::Paragraph { size: TextSize::Body, content: spans },
        };
        let indent = u8::try_from(random.below(usize::from(MAX_INDENT) + 2)).expect("small");
        let align = if random.chance(4) { Align::Center } else { Align::Left };
        Block { kind, indent, align }
    }

    /// Points at the first block that differs, so a fuzz failure is readable.
    fn assert_same_blocks(read: &RichText, expected: &RichText, context: &str) {
        for (index, (read, expected)) in read.blocks.iter().zip(&expected.blocks).enumerate() {
            let written = to_markdown(&RichText { blocks: vec![expected.clone()] });
            assert_eq!(read, expected, "block {index} of {context}\nwritten: {written:?}");
        }
        assert_eq!(read.blocks.len(), expected.blocks.len(), "{context}");
    }

    #[test]
    fn any_tree_reads_back_as_its_normal_form() {
        let mut random = Random(0x2545_F491_4F6C_DD1D);
        for case in 0..4000 {
            let text = RichText { blocks: (0..1 + random.below(4)).map(|_| random_block(&mut random, 0)).collect() };
            let written = to_markdown(&text);
            assert_same_blocks(&parse(&written), &text.normalized(), &format!("case {case}: {written:?}"));
        }
    }

    #[test]
    fn any_source_settles_after_one_round_trip() {
        let mut random = Random(0x9E37_79B9_7F4A_7C15);
        let line_starts =
            ["", "# ", "- ", "* ", "1. ", "> ", "! ", "- [ ] ", "  ", "```", ":::", "::: ", "| ", "---", "-# "];
        for case in 0..4000 {
            let lines: Vec<String> = (0..1 + random.below(5))
                .map(|_| {
                    let start = line_starts[random.below(line_starts.len())];
                    let body: String = (0..random.below(6)).map(|_| PIECES[random.below(PIECES.len())]).collect();
                    format!("{start}{body}")
                })
                .collect();
            let source = lines.join("\n");
            let parsed = parse(&source);
            let written = to_markdown(&parsed);
            assert_same_blocks(&parse(&written), &parsed, &format!("case {case}: {source:?} -> {written:?}"));
        }
    }
}

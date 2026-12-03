//! Block-level reading of a Markdown source, one entry per source line, with byte ranges.
//!
//! This is the half of the parser that the editor shares: it says what each line is (heading, bullet, code, ...),
//! where its marker ends and its content starts. The tree builder (`parse.rs`) and the editor's live styling both
//! read the same [`LineInfo`]s, so what the editor shows and what the card shows can't disagree.

use super::tree::{Align, BulletMarker, CalloutTone, ColumnAlign, HeadingLevel, MAX_INDENT, TextSize, VideoSource};
use std::ops::Range;

/// Spaces per indent level in the source.
pub const INDENT_SPACES: usize = 2;
/// Written after a text block's content to centre it.
pub const CENTER_SUFFIX: &str = "{.center}";
/// Shortest code fence.
const MIN_FENCE: usize = 3;

/// One source line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineInfo {
    /// The whole line, without its `\n`.
    pub range: Range<usize>,
    pub kind: LineKind,
    pub indent: u8,
    pub align: Align,
    /// What the line holds after its marker: inline content for text lines, toggle summaries and table rows; the
    /// code for code lines; the language for an opening fence. Empty (at the end) for dividers and closing fences.
    /// Everything in `range` outside `content` is markup.
    pub content: Range<usize>,
    /// Inside a closed toggle: hidden when the text is displayed (always shown while editing).
    pub is_folded: bool,
}

impl LineInfo {
    /// The marker before the content, indentation included (`"  - [ ] "`).
    pub fn prefix(&self) -> Range<usize> {
        self.range.start..self.content.start
    }

    /// Text lines can hold inline formatting, be centred and take a block style.
    pub fn is_text(&self) -> bool {
        self.kind.is_text()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineKind {
    Paragraph(TextSize),
    Heading(HeadingLevel),
    Quote,
    Callout(CalloutTone),
    Bullet(BulletMarker),
    Numbered(u32),
    Check { marker: BulletMarker, is_checked: bool },
    Divider,
    CodeFence { is_opening: bool },
    CodeLine,
    ToggleStart { is_open: bool },
    ToggleEnd,
    TableHeader,
    TableDelimiter,
    TableRow,
    /// `![caption](asset:…)` or `![caption](fc://item/…)` alone on a line: a video. `content` is the caption.
    Video,
}

impl LineKind {
    pub fn is_text(self) -> bool {
        match self {
            LineKind::Paragraph(_)
            | LineKind::Heading(_)
            | LineKind::Quote
            | LineKind::Callout(_)
            | LineKind::Bullet(_)
            | LineKind::Numbered(_)
            | LineKind::Check { .. } => true,
            LineKind::Divider
            | LineKind::CodeFence { .. }
            | LineKind::CodeLine
            | LineKind::ToggleStart { .. }
            | LineKind::ToggleEnd
            | LineKind::TableHeader
            | LineKind::TableDelimiter
            | LineKind::TableRow
            | LineKind::Video => false,
        }
    }

    /// Lines that continue on Enter: bullets, numbers, checks, quotes and callouts.
    pub fn is_list_like(self) -> bool {
        matches!(
            self,
            LineKind::Bullet(_)
                | LineKind::Numbered(_)
                | LineKind::Check { .. }
                | LineKind::Quote
                | LineKind::Callout(_)
        )
    }
}

/// Byte ranges of every line of `source` (split on `\n`; an empty source is one empty line).
pub fn line_ranges(source: &str) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut start = 0;
    for (index, byte) in source.bytes().enumerate() {
        if byte == b'\n' {
            ranges.push(start..index);
            start = index + 1;
        }
    }
    ranges.push(start..source.len());
    ranges
}

struct OpenCode {
    fence_len: usize,
    indent: u8,
}

/// What a text may hold: a document (a page) has video lines; a note, a label or a task does not.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Dialect {
    Document,
    Short,
}

/// What every line of `source` is. Always at least one line.
pub fn lines(source: &str) -> Vec<LineInfo> {
    read_lines(source, Dialect::Document)
}

/// What every line of `source` is when the text is not a document (a note, a line label, a task): `![x](asset:.)`
/// is an ordinary paragraph there, so it takes the height it always had.
pub fn lines_of_short_text(source: &str) -> Vec<LineInfo> {
    read_lines(source, Dialect::Short)
}

fn read_lines(source: &str, dialect: Dialect) -> Vec<LineInfo> {
    let ranges = line_ranges(source);
    let mut infos = Vec::with_capacity(ranges.len());
    let mut code: Option<OpenCode> = None;
    // One entry per open toggle: whether it is open.
    let mut toggles: Vec<bool> = Vec::new();
    let mut table: Option<u8> = None;
    let mut index = 0;
    while index < ranges.len() {
        let range = ranges[index].clone();
        let is_folded = toggles.iter().any(|is_open| !is_open);
        if let Some(open) = &code {
            let info = code_line(source, range, open, is_folded);
            if info.kind == (LineKind::CodeFence { is_opening: false }) {
                code = None;
            }
            infos.push(info);
            index += 1;
            continue;
        }
        let (indent, rest) = split_indent(source, &range);
        let text = &source[rest.clone()];
        let base = LineInfo {
            range: range.clone(),
            kind: LineKind::Paragraph(TextSize::Body),
            indent,
            align: Align::Left,
            content: rest.clone(),
            is_folded,
        };

        if let Some(table_indent) = table {
            // A row followed by a delimiter row starts the next table, so two tables in a row stay two.
            let starts_next_table = is_table_start(source, &ranges, index, indent);
            if table_indent == indent && text.starts_with('|') && !starts_next_table {
                infos.push(LineInfo { kind: LineKind::TableRow, ..base });
                index += 1;
                continue;
            }
            table = None;
        }
        if let Some(fence_len) = opening_fence(text) {
            let language = trimmed(source, rest.start + fence_len..rest.end);
            code = Some(OpenCode { fence_len, indent });
            infos.push(LineInfo { kind: LineKind::CodeFence { is_opening: true }, content: language, ..base });
        } else if text == ":::" && !toggles.is_empty() {
            toggles.pop();
            infos.push(LineInfo { kind: LineKind::ToggleEnd, content: rest.end..rest.end, ..base });
        } else if let Some((is_open, marker_len)) = toggle_start(text) {
            toggles.push(is_open);
            let content = rest.start + marker_len..rest.end;
            infos.push(LineInfo { kind: LineKind::ToggleStart { is_open }, content, ..base });
        } else if text.starts_with('|') && is_table_start(source, &ranges, index, indent) {
            table = Some(indent);
            infos.push(LineInfo { kind: LineKind::TableHeader, ..base });
            let delimiter = ranges[index + 1].clone();
            let (_, delimiter_rest) = split_indent(source, &delimiter);
            let delimiter_info =
                LineInfo { range: delimiter, kind: LineKind::TableDelimiter, content: delimiter_rest, ..base };
            infos.push(delimiter_info);
            index += 2;
            continue;
        } else if text == "---" {
            infos.push(LineInfo { kind: LineKind::Divider, content: rest.end..rest.end, ..base });
        } else if let Some(video) = video_line(source, rest.clone()).filter(|_| dialect == Dialect::Document) {
            infos.push(LineInfo { kind: LineKind::Video, content: video.caption, ..base });
        } else {
            let (kind, marker_len) = text_marker(text);
            let content = rest.start + marker_len..rest.end;
            let (content, align) = split_align(source, content);
            infos.push(LineInfo { kind, content, align, ..base });
        }
        index += 1;
    }
    infos
}

/// The parts of a video line (`![caption](target)`, see [`LineKind::Video`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoLine {
    /// The caption as written: `\]` and `\\` are escapes (see [`video_caption`]).
    pub caption: Range<usize>,
    pub source: VideoSource,
}

/// Reads `source[rest]` (a line after its indent) as a video line: `![`, a caption where `]` and `\` are escaped
/// with `\`, `](`, a video address with no spaces, `)` at the end of the line.
pub fn video_line(source: &str, rest: Range<usize>) -> Option<VideoLine> {
    let text = &source[rest.clone()];
    let after_open = text.strip_prefix("![")?;
    let inner = after_open.strip_suffix(')')?;
    let bytes = inner.as_bytes();
    let mut index = 0;
    let caption_end = loop {
        match bytes.get(index)? {
            b'\\' => index += 2,
            b']' => break index,
            _ => index += 1,
        }
    };
    let target = inner.get(caption_end..)?.strip_prefix("](")?;
    if target.is_empty() || target.contains(char::is_whitespace) {
        return None;
    }
    let source_ref = VideoSource::from_url(target)?;
    let caption_start = rest.start + 2;
    Some(VideoLine { caption: caption_start..caption_start + caption_end, source: source_ref })
}

/// A video caption as written in the source, with its escapes removed: `\` before ASCII punctuation (so a caption
/// written with inline escapes, `\*`, reads the same).
pub fn video_caption(written: &str) -> String {
    let mut caption = String::with_capacity(written.len());
    let mut chars = written.chars();
    while let Some(character) = chars.next() {
        match (character, chars.clone().next()) {
            ('\\', Some(next)) if next.is_ascii_punctuation() => {
                caption.push(next);
                chars.next();
            }
            _ => caption.push(character),
        }
    }
    caption
}

/// A caption written for a video line: `\` and `]` escaped, and line breaks turned into spaces (a video line is
/// one line of the source).
pub fn write_video_caption(caption: &str) -> String {
    caption.replace(['\r', '\n'], " ").replace('\\', "\\\\").replace(']', "\\]")
}

/// A video line as written in the source, without indent: `![caption](address)`.
pub fn video_markdown(caption: &str, source: &VideoSource) -> String {
    format!("![{}]({})", write_video_caption(caption), source.to_url())
}

/// Indent level and the rest of the line. Only whole pairs of spaces count, up to [`MAX_INDENT`].
fn split_indent(source: &str, range: &Range<usize>) -> (u8, Range<usize>) {
    let spaces = source[range.clone()].bytes().take_while(|&b| b == b' ').count();
    let level = (spaces / INDENT_SPACES).min(usize::from(MAX_INDENT));
    let level_u8 = u8::try_from(level).expect("level is at most MAX_INDENT");
    (level_u8, range.start + level * INDENT_SPACES..range.end)
}

fn trimmed(source: &str, range: Range<usize>) -> Range<usize> {
    let text = &source[range.clone()];
    let start = range.start + (text.len() - text.trim_start().len());
    let end = range.end - (text.len() - text.trim_end().len());
    if start > end { range.end..range.end } else { start..end }
}

fn code_line(source: &str, range: Range<usize>, open: &OpenCode, is_folded: bool) -> LineInfo {
    let text = &source[range.clone()];
    let indent = open.indent;
    let close_len = text.trim_start_matches(' ').bytes().take_while(|&b| b == b'`').count();
    let is_close = close_len >= open.fence_len && text.trim().bytes().all(|b| b == b'`');
    if is_close {
        let end = range.end;
        let kind = LineKind::CodeFence { is_opening: false };
        return LineInfo { range, kind, indent, align: Align::Left, content: end..end, is_folded };
    }
    let strip = text.bytes().take(usize::from(indent) * INDENT_SPACES).take_while(|&b| b == b' ').count();
    let content = range.start + strip..range.end;
    LineInfo { range, kind: LineKind::CodeLine, indent, align: Align::Left, content, is_folded }
}

/// Length of the backtick fence when `text` opens a code block (three or more backticks, no backtick after).
fn opening_fence(text: &str) -> Option<usize> {
    let fence_len = text.bytes().take_while(|&b| b == b'`').count();
    let is_fence = fence_len >= MIN_FENCE && !text[fence_len..].contains('`');
    is_fence.then_some(fence_len)
}

/// `::: summary` (closed) or `:::+ summary` (open): whether it is open, and the marker length.
fn toggle_start(text: &str) -> Option<(bool, usize)> {
    if text.starts_with(":::+ ") {
        Some((true, 5))
    } else if text.starts_with("::: ") {
        Some((false, 4))
    } else {
        None
    }
}

fn is_table_start(source: &str, ranges: &[Range<usize>], index: usize, indent: u8) -> bool {
    let Some(next) = ranges.get(index + 1) else { return false };
    let (next_indent, next_rest) = split_indent(source, next);
    if next_indent != indent || !source[next_rest.clone()].starts_with('|') {
        return false;
    }
    let (_, rest) = split_indent(source, &ranges[index]);
    let header = table_cells(source, rest);
    let delimiter = table_cells(source, next_rest);
    header.len() == delimiter.len() && delimiter.iter().all(|cell| column_align(&source[cell.clone()]).is_some())
}

/// The kind of a text line and the length of its marker.
fn text_marker(text: &str) -> (LineKind, usize) {
    let hashes = text.bytes().take_while(|&b| b == b'#').count();
    if (1..=6).contains(&hashes) && text[hashes..].starts_with(' ') {
        let level = match hashes {
            1 => HeadingLevel::One,
            2 => HeadingLevel::Two,
            _ => HeadingLevel::Three,
        };
        return (LineKind::Heading(level), hashes + 1);
    }
    if text.starts_with("-# ") {
        return (LineKind::Paragraph(TextSize::Small), 3);
    }
    if text.starts_with("> ") {
        return (LineKind::Quote, 2);
    }
    if let Some(callout) = callout_marker(text) {
        return callout;
    }
    for (marker, prefix) in [(BulletMarker::Dash, "- "), (BulletMarker::Star, "* ")] {
        let Some(after) = text.strip_prefix(prefix) else { continue };
        if let Some((is_checked, box_len)) = check_box(after) {
            return (LineKind::Check { marker, is_checked }, prefix.len() + box_len);
        }
        return (LineKind::Bullet(marker), prefix.len());
    }
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    if (1..=9).contains(&digits)
        && text[digits..].starts_with(". ")
        && let Ok(number) = text[..digits].parse()
    {
        return (LineKind::Numbered(number), digits + 2);
    }
    (LineKind::Paragraph(TextSize::Body), 0)
}

fn callout_marker(text: &str) -> Option<(LineKind, usize)> {
    if text.starts_with("!info ") {
        return Some((LineKind::Callout(CalloutTone::Info), "!info ".len()));
    }
    CalloutTone::ALL
        .into_iter()
        .find(|tone| text.starts_with(tone.prefix()))
        .map(|tone| (LineKind::Callout(tone), tone.prefix().len()))
}

/// `[ ] `, `[x] ` or `[X] ` after a bullet, or the box alone at the end of the line.
fn check_box(after_bullet: &str) -> Option<(bool, usize)> {
    for (written, is_checked) in [("[ ]", false), ("[x]", true), ("[X]", true)] {
        if let Some(rest) = after_bullet.strip_prefix(written) {
            if rest.is_empty() {
                return Some((is_checked, written.len()));
            }
            if rest.starts_with(' ') {
                return Some((is_checked, written.len() + 1));
            }
        }
    }
    None
}

/// Splits a trailing ` {.center}` off a text line's content.
fn split_align(source: &str, content: Range<usize>) -> (Range<usize>, Align) {
    let text = &source[content.clone()];
    let Some(before) = text.strip_suffix(CENTER_SUFFIX) else { return (content, Align::Left) };
    if before.is_empty() {
        return (content.start..content.start, Align::Center);
    }
    match before.strip_suffix(' ') {
        Some(kept) => (content.start..content.start + kept.len(), Align::Center),
        None => (content, Align::Left),
    }
}

/// Cell content ranges of a table row (`rest` starts at its first `|`), trimmed of spaces. A pipe inside a code
/// span or escaped as `\|` doesn't split cells.
pub fn table_cells(source: &str, rest: Range<usize>) -> Vec<Range<usize>> {
    let bytes = source.as_bytes();
    let mut pipes = Vec::new();
    let mut index = rest.start;
    while index < rest.end {
        match bytes[index] {
            b'\\' => index += 2,
            b'`' => index = skip_code_span(bytes, index, rest.end),
            b'|' => {
                pipes.push(index);
                index += 1;
            }
            _ => index += 1,
        }
    }
    let ends_with_pipe = pipes.last() == Some(&(rest.end - 1)) && source[rest.clone()].ends_with('|');
    let mut cells = Vec::new();
    for pair in pipes.windows(2) {
        cells.push(trimmed(source, pair[0] + 1..pair[1]));
    }
    if !ends_with_pipe && let Some(&last) = pipes.last() {
        cells.push(trimmed(source, last + 1..rest.end));
    }
    cells
}

/// Index after the code span that starts at `start`, or after the backtick run when it doesn't close.
fn skip_code_span(bytes: &[u8], start: usize, end: usize) -> usize {
    let run = bytes[start..end].iter().take_while(|&&b| b == b'`').count();
    let mut index = start + run;
    while index < end {
        if bytes[index] == b'`' {
            let close = bytes[index..end].iter().take_while(|&&b| b == b'`').count();
            if close == run {
                return index + close;
            }
            index += close;
        } else {
            index += 1;
        }
    }
    start + run
}

/// The alignment a delimiter cell (`---`, `:---`, `:---:`, `---:`) stands for.
pub fn column_align(cell: &str) -> Option<ColumnAlign> {
    let starts = cell.starts_with(':');
    let ends = cell.len() > 1 && cell.ends_with(':');
    let dashes = &cell[usize::from(starts)..cell.len() - usize::from(ends)];
    if dashes.is_empty() || !dashes.bytes().all(|b| b == b'-') {
        return None;
    }
    Some(match (starts, ends) {
        (false, false) => ColumnAlign::Default,
        (true, false) => ColumnAlign::Left,
        (true, true) => ColumnAlign::Center,
        (false, true) => ColumnAlign::Right,
    })
}

/// The number each numbered line shows: the first item's number, counting up through items at the same indent.
/// Deeper lines don't break a list; any other line at the same or a shallower indent does.
pub fn list_numbers(lines: &[LineInfo]) -> Vec<Option<u32>> {
    // Next number per indent level, for the lists that are open.
    let mut next: Vec<Option<u32>> = vec![None; usize::from(MAX_INDENT) + 1];
    lines
        .iter()
        .map(|line| {
            let level = usize::from(line.indent);
            for deeper in next.iter_mut().skip(level + 1) {
                *deeper = None;
            }
            let LineKind::Numbered(written) = line.kind else {
                next[level] = None;
                return None;
            };
            let shown = next[level].unwrap_or(written);
            next[level] = Some(shown.saturating_add(1));
            Some(shown)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(source: &str) -> Vec<LineKind> {
        lines(source).into_iter().map(|line| line.kind).collect()
    }

    fn contents(source: &str) -> Vec<&str> {
        lines(source).into_iter().map(|line| &source[line.content]).collect()
    }

    #[test]
    fn every_line_start_marker_reads_as_its_block() {
        let source = "# a\n## b\n### c\n#### d\n-# e\n> f\n! g\n!warning h\n!success i\n!error j\n\
                      - k\n* l\n1. m\n- [ ] n\n- [x] o\n---\np";
        assert_eq!(
            kinds(source),
            vec![
                LineKind::Heading(HeadingLevel::One),
                LineKind::Heading(HeadingLevel::Two),
                LineKind::Heading(HeadingLevel::Three),
                LineKind::Heading(HeadingLevel::Three),
                LineKind::Paragraph(TextSize::Small),
                LineKind::Quote,
                LineKind::Callout(CalloutTone::Info),
                LineKind::Callout(CalloutTone::Warning),
                LineKind::Callout(CalloutTone::Success),
                LineKind::Callout(CalloutTone::Error),
                LineKind::Bullet(BulletMarker::Dash),
                LineKind::Bullet(BulletMarker::Star),
                LineKind::Numbered(1),
                LineKind::Check { marker: BulletMarker::Dash, is_checked: false },
                LineKind::Check { marker: BulletMarker::Dash, is_checked: true },
                LineKind::Divider,
                LineKind::Paragraph(TextSize::Body),
            ]
        );
        assert_eq!(contents(source)[0], "a");
        assert_eq!(contents(source)[14], "o");
    }

    #[test]
    fn markers_without_their_space_are_plain_text() {
        for source in ["#tag", "-dash", ">quote", "1.5 kg", "**bold**", "!wow", "-", "1.", "::: "] {
            let kind = kinds(source)[0];
            let is_plain = kind == LineKind::Paragraph(TextSize::Body) || source == "::: ";
            assert!(is_plain, "{source:?} read as {kind:?}");
        }
    }

    #[test]
    fn indentation_counts_pairs_of_spaces() {
        let infos = lines("  - a\n   b\n    c");
        assert_eq!(infos.iter().map(|line| line.indent).collect::<Vec<_>>(), vec![1, 1, 2]);
        assert_eq!(&"  - a\n   b\n    c"[infos[1].content.clone()], " b");
    }

    #[test]
    fn a_trailing_center_attribute_centres_text_lines() {
        let source = "# Title {.center}\nx{.center}\n{.center}";
        let infos = lines(source);
        assert_eq!(infos[0].align, Align::Center);
        assert_eq!(&source[infos[0].content.clone()], "Title");
        assert_eq!(infos[1].align, Align::Left, "needs a space before the attribute");
        assert_eq!(infos[2].align, Align::Center);
        assert!(infos[2].content.is_empty());
    }

    #[test]
    fn code_fences_hold_their_lines_verbatim_until_the_closing_fence() {
        let source = "```rust\n# not a heading\n  - not a bullet\n```\n# heading";
        assert_eq!(
            kinds(source),
            vec![
                LineKind::CodeFence { is_opening: true },
                LineKind::CodeLine,
                LineKind::CodeLine,
                LineKind::CodeFence { is_opening: false },
                LineKind::Heading(HeadingLevel::One),
            ]
        );
        assert_eq!(contents(source)[0], "rust");
        assert_eq!(contents(source)[2], "  - not a bullet");
    }

    #[test]
    fn a_caption_with_a_line_break_still_writes_one_video_line() {
        let source = VideoSource::Asset { asset: "ab12.mp4".into() };
        let written = video_markdown("Walk\nin the hall\r\nat dusk", &source);
        assert_eq!(written, "![Walk in the hall  at dusk](asset:ab12.mp4)");
        assert_eq!(kinds(&written), vec![LineKind::Video]);
    }

    #[test]
    fn outside_a_document_a_video_address_line_is_a_paragraph() {
        let source = "![x](asset:ab12.mp4)\n![y](fc://item/3/45)";
        assert_eq!(kinds(source), vec![LineKind::Video, LineKind::Video]);
        let short: Vec<LineKind> = lines_of_short_text(source).into_iter().map(|line| line.kind).collect();
        assert_eq!(short, vec![LineKind::Paragraph(TextSize::Body), LineKind::Paragraph(TextSize::Body)]);
        let content = &source[lines_of_short_text(source)[0].content.clone()];
        assert_eq!(content, "![x](asset:ab12.mp4)", "the whole line is text, as it was before video lines existed");
    }

    #[test]
    fn an_unclosed_fence_runs_to_the_end() {
        assert_eq!(kinds("```\na\nb").last(), Some(&LineKind::CodeLine));
    }

    #[test]
    fn toggles_nest_and_fold_their_children_when_closed() {
        let source = "::: outer\n:::+ inner\nx\n:::\ny\n:::\n:::\nz";
        let infos = lines(source);
        let kinds: Vec<LineKind> = infos.iter().map(|line| line.kind).collect();
        assert_eq!(kinds[0], LineKind::ToggleStart { is_open: false });
        assert_eq!(kinds[1], LineKind::ToggleStart { is_open: true });
        assert_eq!(kinds[3], LineKind::ToggleEnd);
        assert_eq!(kinds[5], LineKind::ToggleEnd);
        assert_eq!(kinds[6], LineKind::Paragraph(TextSize::Body), "a stray ::: is text");
        let folded: Vec<bool> = infos.iter().map(|line| line.is_folded).collect();
        assert_eq!(folded, vec![false, true, true, true, true, true, false, false]);
    }

    #[test]
    fn a_table_needs_a_delimiter_row_with_the_same_cell_count() {
        let source = "| a | b |\n| --- | :---: |\n| 1 | 2 |\n|x|\nafter";
        assert_eq!(
            kinds(source),
            vec![
                LineKind::TableHeader,
                LineKind::TableDelimiter,
                LineKind::TableRow,
                LineKind::TableRow,
                LineKind::Paragraph(TextSize::Body),
            ]
        );
        assert_eq!(kinds("| a | b |\n| --- |")[0], LineKind::Paragraph(TextSize::Body));
        assert_eq!(kinds("| just pipes |")[0], LineKind::Paragraph(TextSize::Body));
    }

    #[test]
    fn table_cells_split_on_pipes_outside_code_and_escapes() {
        let source = r"| a \| b | `c | d` | e |";
        let cells: Vec<&str> = table_cells(source, 0..source.len()).into_iter().map(|cell| &source[cell]).collect();
        assert_eq!(cells, vec![r"a \| b", "`c | d`", "e"]);
    }

    #[test]
    fn numbered_lists_count_on_from_their_first_number() {
        let infos = lines("3. a\n7. b\n  1. nested\n9. c\ntext\n1. d");
        assert_eq!(list_numbers(&infos), vec![Some(3), Some(4), Some(1), Some(5), None, Some(1)]);
    }
}

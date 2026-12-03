//! Markdown source → [`RichText`], built from the line reading (`lines.rs`) and the inline runs (`inline.rs`).

use super::inline::{RunRole, runs};
use super::lines::{LineInfo, LineKind, column_align, lines, table_cells, video_caption, video_line};
use super::tree::{Block, BlockKind, ColumnAlign, RichText, Span, SpanContent, Table, normalize_spans};
use std::ops::Range;

/// Reads a Markdown source. Never fails: anything that isn't markup is text.
pub fn parse(source: &str) -> RichText {
    let infos = lines(source);
    let mut index = 0;
    let blocks = blocks_until_toggle_end(source, &infos, &mut index);
    RichText { blocks }.normalized()
}

/// The inline content of `source[content]` as spans (markers dropped).
pub fn parse_spans(source: &str, content: Range<usize>) -> Vec<Span> {
    let spans: Vec<Span> = runs(source, content)
        .into_iter()
        .filter_map(|run| {
            let content = match run.role {
                RunRole::Text => SpanContent::Text(source[run.range].to_owned()),
                RunRole::Code => SpanContent::Code(source[run.range].to_owned()),
                RunRole::Mention { name } => SpanContent::Mention(source[name].to_owned()),
                RunRole::Hashtag { name } => SpanContent::Hashtag(source[name].to_owned()),
                RunRole::Marker { .. } => return None,
            };
            Some(Span { content, style: run.style })
        })
        .collect();
    normalize_spans(&spans)
}

/// Blocks from `infos[*index]` up to the `:::` that closes the current toggle (consumed) or the end.
fn blocks_until_toggle_end(source: &str, infos: &[LineInfo], index: &mut usize) -> Vec<Block> {
    let mut blocks = Vec::new();
    while *index < infos.len() {
        let line = &infos[*index];
        *index += 1;
        let kind = match line.kind {
            LineKind::ToggleEnd => return blocks,
            LineKind::ToggleStart { is_open } => {
                let summary = parse_spans(source, line.content.clone());
                let children = blocks_until_toggle_end(source, infos, index);
                BlockKind::Toggle { is_open, summary, children }
            }
            LineKind::CodeFence { is_opening: true } => code_block(source, infos, index, line),
            // A closing fence or code line is always consumed by its opening fence; a delimiter row by its header.
            LineKind::CodeFence { is_opening: false }
            | LineKind::CodeLine
            | LineKind::TableDelimiter
            | LineKind::TableRow => {
                continue;
            }
            LineKind::TableHeader => BlockKind::Table(table(source, infos, index, line)),
            LineKind::Divider => BlockKind::Divider,
            LineKind::Video => video_block(source, line),
            text_kind => text_block(text_kind, parse_spans(source, line.content.clone())),
        };
        blocks.push(Block { kind, indent: line.indent, align: line.align });
    }
    blocks
}

fn text_block(kind: LineKind, content: Vec<Span>) -> BlockKind {
    match kind {
        LineKind::Paragraph(size) => BlockKind::Paragraph { size, content },
        LineKind::Heading(level) => BlockKind::Heading { level, content },
        LineKind::Quote => BlockKind::Quote { content },
        LineKind::Callout(tone) => BlockKind::Callout { tone, content },
        LineKind::Bullet(marker) => BlockKind::Bullet { marker, content },
        LineKind::Numbered(number) => BlockKind::Numbered { number, content },
        LineKind::Check { marker, is_checked } => BlockKind::Check { marker, is_checked, content },
        LineKind::Divider
        | LineKind::CodeFence { .. }
        | LineKind::CodeLine
        | LineKind::ToggleStart { .. }
        | LineKind::ToggleEnd
        | LineKind::TableHeader
        | LineKind::TableDelimiter
        | LineKind::TableRow
        | LineKind::Video => unreachable!("only text kinds reach text_block"),
    }
}

fn video_block(source: &str, line: &LineInfo) -> BlockKind {
    // The caption starts right after `![`.
    let rest = line.content.start - "![".len()..line.range.end;
    let video = video_line(source, rest).expect("a video line reads as one");
    BlockKind::Video { caption: video_caption(&source[video.caption]), source: video.source }
}

fn code_block(source: &str, infos: &[LineInfo], index: &mut usize, fence: &LineInfo) -> BlockKind {
    let mut code_lines = Vec::new();
    while let Some(line) = infos.get(*index) {
        *index += 1;
        if line.kind == (LineKind::CodeFence { is_opening: false }) {
            break;
        }
        code_lines.push(&source[line.content.clone()]);
    }
    BlockKind::Code { language: source[fence.content.clone()].to_owned(), code: code_lines.join("\n") }
}

fn table(source: &str, infos: &[LineInfo], index: &mut usize, header: &LineInfo) -> Table {
    let cells_of = |line: &LineInfo| -> Vec<Vec<Span>> {
        table_cells(source, line.content.clone()).into_iter().map(|cell| parse_spans(source, cell)).collect()
    };
    let delimiter = &infos[*index];
    *index += 1;
    let columns: Vec<ColumnAlign> = table_cells(source, delimiter.content.clone())
        .into_iter()
        .map(|cell| column_align(&source[cell]).unwrap_or_default())
        .collect();
    let mut rows = Vec::new();
    while let Some(line) = infos.get(*index).filter(|line| line.kind == LineKind::TableRow) {
        rows.push(cells_of(line));
        *index += 1;
    }
    Table { columns, header: cells_of(header), rows }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::ColorRef;
    use crate::richtext::tree::{Align, BulletMarker, CalloutTone, HeadingLevel, LinkTarget, SpanStyle, TextSize};

    fn first(source: &str) -> BlockKind {
        parse(source).blocks.into_iter().next().expect("one block").kind
    }

    fn plain(text: &str) -> Vec<Span> {
        vec![Span::plain(text)]
    }

    #[test]
    fn plain_text_parses_to_one_paragraph_per_line() {
        let text = parse("first line\n\nthird line");
        let lines: Vec<BlockKind> = text.blocks.into_iter().map(|block| block.kind).collect();
        assert_eq!(
            lines,
            vec![
                BlockKind::Paragraph { size: TextSize::Body, content: plain("first line") },
                BlockKind::Paragraph { size: TextSize::Body, content: vec![] },
                BlockKind::Paragraph { size: TextSize::Body, content: plain("third line") },
            ]
        );
    }

    #[test]
    fn the_empty_source_is_the_empty_document() {
        assert_eq!(parse(""), RichText::default());
    }

    #[test]
    fn every_block_style_parses() {
        assert_eq!(first("# a"), BlockKind::Heading { level: HeadingLevel::One, content: plain("a") });
        assert_eq!(first("## a"), BlockKind::Heading { level: HeadingLevel::Two, content: plain("a") });
        assert_eq!(first("### a"), BlockKind::Heading { level: HeadingLevel::Three, content: plain("a") });
        assert_eq!(first("-# a"), BlockKind::Paragraph { size: TextSize::Small, content: plain("a") });
        assert_eq!(first("> a"), BlockKind::Quote { content: plain("a") });
        assert_eq!(first("! a"), BlockKind::Callout { tone: CalloutTone::Info, content: plain("a") });
        assert_eq!(first("!error a"), BlockKind::Callout { tone: CalloutTone::Error, content: plain("a") });
        assert_eq!(first("* a"), BlockKind::Bullet { marker: BulletMarker::Star, content: plain("a") });
        assert_eq!(first("- a"), BlockKind::Bullet { marker: BulletMarker::Dash, content: plain("a") });
        assert_eq!(first("4. a"), BlockKind::Numbered { number: 4, content: plain("a") });
        assert_eq!(
            first("- [x] a"),
            BlockKind::Check { marker: BulletMarker::Dash, is_checked: true, content: plain("a") }
        );
        assert_eq!(first("---"), BlockKind::Divider);
    }

    #[test]
    fn code_blocks_keep_language_and_text() {
        assert_eq!(
            first("```rust\nfn a() {}\n  **x**\n```"),
            BlockKind::Code { language: "rust".into(), code: "fn a() {}\n  **x**".into() }
        );
    }

    #[test]
    fn toggles_hold_their_children() {
        let BlockKind::Toggle { is_open, summary, children } = first(":::+ More\n- a\n- b\n:::") else {
            panic!("not a toggle")
        };
        assert!(is_open);
        assert_eq!(summary, plain("More"));
        assert_eq!(children.len(), 2);
    }

    #[test]
    fn tables_read_header_alignment_and_rows() {
        let BlockKind::Table(table) = first("| a | **b** |\n| --- | :-: |\n| 1 | 2 |\n| 3 |") else {
            panic!("not a table")
        };
        assert_eq!(table.columns, vec![ColumnAlign::Default, ColumnAlign::Center]);
        assert_eq!(table.header[0], plain("a"));
        assert!(table.header[1][0].style.is_bold);
        assert_eq!(table.rows.len(), 2);
        assert_eq!(table.rows[1].len(), 2, "short rows are padded");
    }

    #[test]
    fn indent_and_alignment_are_block_fields() {
        let text = parse("    - deep {.center}");
        assert_eq!(text.blocks[0].indent, 2);
        assert_eq!(text.blocks[0].align, Align::Center);
    }

    #[test]
    fn inline_styles_mentions_hashtags_and_links_reach_the_tree() {
        let spans = match first("**b** @ana #mood [go](fc://board/7) [red]{color=red}") {
            BlockKind::Paragraph { content, .. } => content,
            other => panic!("{other:?}"),
        };
        assert!(spans[0].style.is_bold);
        assert_eq!(spans[2].content, SpanContent::Mention("ana".into()));
        assert_eq!(spans[4].content, SpanContent::Hashtag("mood".into()));
        assert_eq!(spans[6].style.link, Some(LinkTarget::Board { board: 7 }));
        assert_eq!(spans[8], Span::text("red", SpanStyle { color: ColorRef::parse("red"), ..Default::default() }));
    }
}

#[cfg(test)]
mod video_tests {
    use super::*;
    use crate::richtext::{VideoSource, escape_plain, to_markdown};

    #[test]
    fn a_video_line_reads_as_a_video_block_and_writes_back_the_same() {
        let source = "Intro\n  ![The *walk*](asset:ab12.mp4)\n![](fc://item/3/45)";
        let text = parse(source);
        assert_eq!(
            text.blocks[1].kind,
            BlockKind::Video { caption: "The *walk*".into(), source: VideoSource::Asset { asset: "ab12.mp4".into() } }
        );
        assert_eq!(text.blocks[1].indent, 1);
        assert_eq!(text.blocks[2].kind, BlockKind::Video { caption: String::new(), source: VideoSource::Item { board: 3, item: 45 } });
        assert_eq!(to_markdown(&text), source);
    }

    #[test]
    fn other_image_like_lines_stay_text() {
        for line in ["![a](https://example.com/a.mp4)", "![a](fc://board/3)", "![a](asset:../x)", "![a](asset:x) more"] {
            assert!(matches!(parse(line).blocks[0].kind, BlockKind::Paragraph { .. }), "{line}");
        }
    }

    #[test]
    fn plain_text_that_looks_like_a_video_line_is_escaped() {
        let note = "![clip](asset:ab12.mp4)";
        assert_eq!(crate::richtext::plain_text(&escape_plain(note)), note);
        assert!(matches!(parse(&escape_plain(note)).blocks[0].kind, BlockKind::Paragraph { .. }));
    }
}

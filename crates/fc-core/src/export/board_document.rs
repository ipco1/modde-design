//! A board as one linear document (DR14.1.3): its words in reading order as Markdown, plain text or Word.
//!
//! The board is read like a person reads it: rows from the top, each row left to right, and the cards of a wall
//! right after the wall's title (`arrange::reading_sequence`). Every item that has words gives a block of the
//! Markdown dialect: notes and texts as written, a page under its title, a to-do list as checkboxes, a table as a
//! pipe table, a kanban as a heading per column, a video as a video block. Pictures can't be set in the text, so an
//! image is a line naming it; the files themselves are in `board_files` (DR14.1.4).
//!
//! Only the board's own cards are read, never the Design frames' contents (a frame is a layout, not prose).

use crate::arrange::{index_by_id, reading_sequence};
use crate::export::document::{self, ExportDocument};
use crate::kinds::kanban::Kanban;
use crate::kinds::table::{self, csv};
use crate::kinds::todo::TodoList;
use crate::model::{Document, Id, Item, ItemKind};
use crate::project_info::ProjectColor;
use crate::richtext::lines::{LineKind, lines, video_markdown};
use crate::richtext::{RichText, VideoSource, escape_plain, plain_text};
use crate::assets::MediaKind;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Blocks in one document. A board holds hundreds of cards; the cap keeps a hostile or runaway board from
/// building a document nobody can open.
const MAX_BLOCKS: usize = 20_000;
/// Rows of one table in the document. Longer tables are cut with a note.
const MAX_TABLE_ROWS: usize = 500;

/// The formats a board exports to as a document.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DocumentFormat {
    Markdown,
    PlainText,
    Word,
}

impl DocumentFormat {
    /// The file name extension, without the dot.
    pub fn extension(self) -> &'static str {
        match self {
            DocumentFormat::Markdown => "md",
            DocumentFormat::PlainText => "txt",
            DocumentFormat::Word => "docx",
        }
    }
}

/// The board as the Markdown dialect, without its title: blocks separated by a blank line, ending with a line
/// break (empty for a board with no words).
pub fn markdown_body(doc: &Document) -> String {
    let mut blocks = Vec::new();
    let index = index_by_id(doc);
    // What is inside a hidden frame is hidden too (a linked copy of another page's component, for one).
    let hidden_content = crate::kinds::frame::hidden_content(doc);
    let readable: Vec<Id> =
        doc.items.iter().filter(|item| !item.is_hidden && !hidden_content.contains(&item.id)).map(|item| item.id).collect();
    let children = cards_by_wall(doc);
    for id in reading_sequence(doc, &index, &readable) {
        let Some(&at) = index.get(&id) else { continue };
        let item = &doc.items[at];
        // A card in a wall is read with its wall; a card whose wall is gone is read where it lies.
        if item.parent.is_some_and(|wall| index.contains_key(&wall)) {
            continue;
        }
        blocks.extend(item_blocks(item));
        for card in children.get(&item.id).into_iter().flatten() {
            blocks.extend(item_blocks(card));
        }
        if blocks.len() >= MAX_BLOCKS {
            blocks.truncate(MAX_BLOCKS);
            break;
        }
    }
    if blocks.is_empty() { String::new() } else { format!("{}\n", blocks.join("\n\n")) }
}

/// A board as a document in `format`: the bytes of the file. `title` is the board's name; `project_colors` the
/// project's, for coloured text.
pub fn export(title: &str, doc: &Document, format: DocumentFormat, project_colors: &[ProjectColor]) -> Vec<u8> {
    let body = markdown_body(doc);
    let title = title.trim();
    match format {
        DocumentFormat::Markdown => with_title(title, &body, |title| format!("# {}", escape_plain(title))).into_bytes(),
        DocumentFormat::PlainText => with_title(title, &plain_text(&body), str::to_owned).into_bytes(),
        DocumentFormat::Word => {
            let text = RichText::parse(&body);
            document::docx::write(&ExportDocument { title, text: &text, project_colors })
        }
    }
}

/// A copy of `doc` with only `items` (and the cards of the walls among them), for exporting a selection. An empty
/// list keeps everything.
pub fn only_items(doc: &Document, items: &[Id]) -> Document {
    if items.is_empty() {
        return doc.clone();
    }
    let asked: std::collections::HashSet<Id> = items.iter().copied().collect();
    let is_kept = |item: &Item| asked.contains(&item.id) || item.parent.is_some_and(|wall| asked.contains(&wall));
    Document { items: doc.items.iter().filter(|item| is_kept(item)).cloned().collect(), ..Document::default() }
}

/// `heading` of the title, a blank line, then the body.
fn with_title(title: &str, body: &str, heading: impl Fn(&str) -> String) -> String {
    match (title.is_empty(), body.trim().is_empty()) {
        (true, _) => body.to_owned(),
        (false, true) => format!("{}\n", heading(title)),
        (false, false) => format!("{}\n\n{body}", heading(title)),
    }
}

/// The cards of each wall, in the wall's order (the order of the board's items).
fn cards_by_wall(doc: &Document) -> HashMap<Id, Vec<&Item>> {
    let mut cards: HashMap<Id, Vec<&Item>> = HashMap::new();
    for item in doc.items.iter().filter(|item| !item.is_hidden) {
        if let Some(wall) = item.parent {
            cards.entry(wall).or_default().push(item);
        }
    }
    cards
}

/// The blocks one item adds to the document: none when it has no words.
fn item_blocks(item: &Item) -> Vec<String> {
    let mut blocks = match &item.kind {
        ItemKind::Note { text } | ItemKind::Text { text, .. } => vec![written(text)],
        ItemKind::Scene { title, body } => vec![heading(3, title), written(body)],
        ItemKind::Wall { title } => vec![heading(2, title)],
        ItemKind::FreeWall(wall) => vec![heading(2, &wall.title)],
        ItemKind::Zone(zone) => vec![heading(2, &zone.title)],
        ItemKind::Page(page) => vec![heading(2, &page.title), written(&page.content)],
        ItemKind::Ticket(ticket) => vec![heading(3, &ticket.title), written(&ticket.description)],
        ItemKind::Bookmark(bookmark) => vec![link_line(&bookmark.title, &bookmark.url)],
        ItemKind::Map(place) => vec![join_words([place.name.as_str(), place.address.as_str()], " \u{2014} ")],
        ItemKind::Todo(list) => todo_blocks(list),
        ItemKind::Table(grid) => table_blocks(grid),
        ItemKind::Kanban(board) => kanban_blocks(board),
        ItemKind::GuideStep(step) => {
            let front = &step.front;
            vec![heading(3, &front.title), plain_line(&front.subtitle), written(&front.content)]
        }
        ItemKind::Media { asset, media } => vec![media_block(item, asset, *media)],
        ItemKind::File(_) | ItemKind::Audio(_) | ItemKind::ImageStack(_) => vec![named_line(item)],
        ItemKind::Rect { .. }
        | ItemKind::Ellipse
        | ItemKind::Path { .. }
        | ItemKind::Polygon(_)
        | ItemKind::Icon(_)
        | ItemKind::Group(_)
        | ItemKind::Frame(_)
        | ItemKind::FramePreview(_)
        | ItemKind::BoardRef { .. }
        | ItemKind::BoardShortcut { .. }
        | ItemKind::Swatch(_)
        | ItemKind::Font(_)
        | ItemKind::Drawing(_)
        | ItemKind::Comment(_) => Vec::new(),
    };
    // A caption goes under the item, except where the block already shows it.
    let shows_caption = matches!(item.kind, ItemKind::Media { .. });
    if !shows_caption && !item.caption.trim().is_empty() {
        blocks.push(plain_line(&item.caption));
    }
    blocks.retain(|block| !block.trim().is_empty());
    blocks
}

/// Markdown a person wrote, as a block that ends where it ends: a code block or toggle left open is closed, so it
/// can't swallow the blocks after it.
fn written(text: &str) -> String {
    let text = text.trim();
    let mut closed = text.to_owned();
    let mut open_fence: Option<String> = None;
    let mut open_toggles = 0usize;
    for line in lines(text) {
        match line.kind {
            LineKind::CodeFence { is_opening: true } => {
                let backticks = text[line.range.clone()].trim_start().bytes().take_while(|&byte| byte == b'`').count();
                open_fence = Some("`".repeat(backticks));
            }
            LineKind::CodeFence { is_opening: false } => open_fence = None,
            LineKind::ToggleStart { .. } => open_toggles += 1,
            LineKind::ToggleEnd => open_toggles = open_toggles.saturating_sub(1),
            _ => {}
        }
    }
    if let Some(fence) = open_fence {
        closed.push('\n');
        closed.push_str(&fence);
    }
    for _ in 0..open_toggles {
        closed.push_str("\n:::");
    }
    closed
}

/// A heading of `level` (1 to 3) with `title` as plain text. Empty for an empty title.
fn heading(level: usize, title: &str) -> String {
    let title = title.trim();
    if title.is_empty() { String::new() } else { format!("{} {}", "#".repeat(level), escape_plain(title)) }
}

/// Plain text as a paragraph: markup characters in it stay as typed.
fn plain_line(text: &str) -> String {
    escape_plain(text.trim())
}

fn join_words<'a>(words: impl IntoIterator<Item = &'a str>, separator: &str) -> String {
    let kept: Vec<String> = words.into_iter().map(str::trim).filter(|word| !word.is_empty()).map(escape_plain).collect();
    kept.join(separator)
}

/// `[title](url)`; the address with the characters that end a link written as `%20` and `%29`.
fn link_line(title: &str, url: &str) -> String {
    let url = url.trim();
    if url.is_empty() {
        return plain_line(title);
    }
    let shown = if title.trim().is_empty() { url } else { title.trim() };
    let address = url.replace(' ', "%20").replace(')', "%29").replace('(', "%28");
    format!("[{}]({address})", escape_plain(shown))
}

fn todo_blocks(list: &TodoList) -> Vec<String> {
    let mut blocks = vec![heading(3, &list.title)];
    let tasks: Vec<String> = list
        .tasks
        .iter()
        .map(|task| {
            let mark = if task.is_done { "x" } else { " " };
            let indent = "  ".repeat(usize::from(task.indent.min(crate::richtext::MAX_INDENT)));
            format!("{indent}- [{mark}] {}", task.text.replace('\n', " ").trim())
        })
        .collect();
    blocks.push(tasks.join("\n"));
    blocks
}

fn table_blocks(grid: &table::Table) -> Vec<String> {
    let mut rows = csv::parse(&csv::export(grid));
    let is_cut = rows.len() > MAX_TABLE_ROWS + 1;
    rows.truncate(MAX_TABLE_ROWS + 1);
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    let mut blocks = vec![heading(3, &grid.title)];
    if width > 0 {
        let cell = |text: &str| escape_plain(&text.replace('\n', " ")).replace('|', "\\|");
        let line = |row: &[String]| {
            let cells: Vec<String> = (0..width).map(|column| cell(row.get(column).map_or("", String::as_str))).collect();
            format!("| {} |", cells.join(" | "))
        };
        let mut lines = vec![line(&rows[0]), format!("|{}", " --- |".repeat(width))];
        lines.extend(rows[1..].iter().map(|row| line(row)));
        blocks.push(lines.join("\n"));
    }
    if is_cut {
        blocks.push(plain_line(&format!("(The table has more than {MAX_TABLE_ROWS} rows; the rest is left out.)")));
    }
    blocks
}

fn kanban_blocks(board: &Kanban) -> Vec<String> {
    let mut blocks = vec![heading(2, &board.title)];
    for column in &board.columns {
        blocks.push(heading(3, &column.name));
        let tickets: Vec<String> = board
            .tickets
            .iter()
            .filter(|ticket| ticket.column == column.id)
            .map(|ticket| format!("- {}", escape_plain(ticket.title.trim())))
            .collect();
        blocks.push(tickets.join("\n"));
    }
    blocks
}

/// A video as a video block; an image or GIF as a line naming it.
fn media_block(item: &Item, asset: &str, media: MediaKind) -> String {
    match media {
        MediaKind::Video => {
            video_markdown(item.caption.trim(), &VideoSource::Asset { asset: asset.to_owned() })
        }
        MediaKind::Image | MediaKind::Gif => {
            let label = if media == MediaKind::Gif { "GIF" } else { "Image" };
            let name = if item.caption.trim().is_empty() { item.name.trim() } else { item.caption.trim() };
            let text = if name.is_empty() { format!("({label})") } else { format!("({label}: {name})") };
            plain_line(&text)
        }
    }
}

/// `(Kind: name)` for a card made of a file: the card's name or caption.
fn named_line(item: &Item) -> String {
    let name = if item.name.trim().is_empty() { item.caption.trim() } else { item.name.trim() };
    plain_line(&format!("({}{}{name})", item.kind.label(), if name.is_empty() { "" } else { ": " }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{V2, v2};

    fn doc_with(items: Vec<(ItemKind, V2)>) -> Document {
        let mut doc = Document::default();
        for (kind, at) in items {
            doc.add_item(kind, at, v2(200.0, 100.0));
        }
        doc
    }

    fn note(text: &str) -> ItemKind {
        ItemKind::Note { text: text.into() }
    }

    #[test]
    fn the_board_reads_in_rows_top_to_bottom_each_left_to_right() {
        let doc = doc_with(vec![
            (note("third"), v2(0.0, 400.0)),
            (note("second"), v2(300.0, 0.0)),
            (note("first"), v2(0.0, 0.0)),
        ]);
        assert_eq!(markdown_body(&doc), "first\n\nsecond\n\nthird\n");
    }

    #[test]
    fn a_wall_is_read_with_its_cards_before_the_next_item() {
        let mut doc = Document::default();
        let wall = doc.add_item(ItemKind::Wall { title: "Ideas".into() }, v2(0.0, 0.0), v2(200.0, 300.0));
        let card = doc.add_item(note("in the wall"), v2(0.0, 40.0), v2(200.0, 50.0));
        doc.item_mut(card).unwrap().parent = Some(wall);
        doc.add_item(note("beside"), v2(400.0, 0.0), v2(200.0, 50.0));
        assert_eq!(markdown_body(&doc), "## Ideas\n\nin the wall\n\nbeside\n");
    }

    #[test]
    fn todo_lists_pages_and_videos_become_their_blocks() {
        let todo = TodoList {
            title: "Shots".into(),
            tasks: vec![
                crate::kinds::todo::Task { text: "Wide".into(), is_done: true, ..Default::default() },
                crate::kinds::todo::Task { text: "Close".into(), indent: 1, ..Default::default() },
            ],
        };
        let page = crate::kinds::page::Page { title: "Act I".into(), content: "The hall".into(), ..Default::default() };
        let mut doc = doc_with(vec![
            (ItemKind::Todo(todo), v2(0.0, 0.0)),
            (ItemKind::Page(page), v2(0.0, 300.0)),
            (ItemKind::Media { asset: "ab12.mp4".into(), media: MediaKind::Video }, v2(0.0, 600.0)),
        ]);
        doc.items[2].caption = "Walk [in]".into();
        assert_eq!(
            markdown_body(&doc),
            "### Shots\n\n- [x] Wide\n  - [ ] Close\n\n## Act I\n\nThe hall\n\n![Walk [in\\]](asset:ab12.mp4)\n"
        );
    }

    #[test]
    fn images_are_named_and_hidden_items_and_shapes_are_left_out() {
        let mut doc = doc_with(vec![
            (ItemKind::Media { asset: "ab12.png".into(), media: MediaKind::Image }, v2(0.0, 0.0)),
            (note("hidden"), v2(0.0, 300.0)),
            (ItemKind::Ellipse, v2(0.0, 600.0)),
        ]);
        doc.items[0].caption = "Moon".into();
        doc.items[1].is_hidden = true;
        assert_eq!(markdown_body(&doc), "(Image: Moon)\n");
    }

    #[test]
    fn tables_become_pipe_tables_that_read_back_as_tables() {
        let json = serde_json::json!({ "columns": [{ "id": 1, "name": "Shot" }, { "id": 2, "name": "Takes" }],
            "rows": [{ "id": 1, "cells": { "1": "Wide|a", "2": "3" } }] });
        let grid: table::Table = serde_json::from_value(json).unwrap();
        let doc = doc_with(vec![(ItemKind::Table(grid), v2(0.0, 0.0))]);
        let markdown = markdown_body(&doc);
        assert_eq!(markdown, "| Shot | Takes |\n| --- | --- |\n| Wide\\|a | 3 |\n");
        assert!(matches!(RichText::parse(&markdown).blocks[0].kind, crate::richtext::BlockKind::Table(_)));
    }

    #[test]
    fn every_format_writes_a_file_with_the_board_name_as_its_title() {
        let doc = doc_with(vec![(note("**bold** text"), v2(0.0, 0.0))]);
        let markdown = String::from_utf8(export("5*3 plan", &doc, DocumentFormat::Markdown, &[])).unwrap();
        assert_eq!(plain_text(&markdown), "5*3 plan\n\nbold text\n");
        let text = String::from_utf8(export("Plan", &doc, DocumentFormat::PlainText, &[])).unwrap();
        assert_eq!(text, "Plan\n\nbold text\n");
        assert_eq!(&export("Plan", &doc, DocumentFormat::Word, &[])[..2], b"PK");
        assert_eq!(String::from_utf8(export("", &Document::default(), DocumentFormat::Markdown, &[])).unwrap(), "");
    }

    #[test]
    fn an_unclosed_code_block_or_toggle_in_a_note_does_not_swallow_the_cards_after_it() {
        let doc = doc_with(vec![
            (note("```rust\nlet a = 1;"), v2(0.0, 0.0)),
            (note(":::+ More\ninside"), v2(0.0, 300.0)),
            (note("after"), v2(0.0, 600.0)),
        ]);
        let markdown = markdown_body(&doc);
        let kinds: Vec<LineKind> = lines(&markdown).into_iter().map(|line| line.kind).collect();
        let last = kinds.last().unwrap();
        assert!(matches!(last, LineKind::Paragraph(_)), "`after` is a paragraph again: {kinds:?}\n{markdown}");
        let blocks = RichText::parse(&markdown).blocks;
        assert!(matches!(blocks[0].kind, crate::richtext::BlockKind::Code { .. }));
        assert!(matches!(blocks.last().unwrap().kind, crate::richtext::BlockKind::Paragraph { .. }));
    }

    #[test]
    fn a_closed_code_block_and_toggle_are_written_as_they_are() {
        assert_eq!(written("```\ncode\n```"), "```\ncode\n```");
        assert_eq!(written("::: More\nx\n:::"), "::: More\nx\n:::");
        assert_eq!(written("  plain  "), "plain");
    }

    #[test]
    fn a_board_with_thousands_of_cards_stops_at_the_block_limit() {
        let mut doc = Document::default();
        for index in 0..(MAX_BLOCKS + 50) {
            doc.add_item(note("x"), v2((index % 100) as f32 * 10.0, (index / 100) as f32 * 10.0), v2(5.0, 5.0));
        }
        let body = markdown_body(&doc);
        assert_eq!(body.matches("\n\n").count(), MAX_BLOCKS - 1);
    }
}

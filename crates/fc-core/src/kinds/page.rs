//! Page: the spec's Document (DR5.3). Long rich text, shown on the board as a compact card with its
//! icon, title and word count, or the start of its text (DR5.3.2), and edited in a large editor.
//!
//! The text is Markdown (see `crate::richtext`). What a page derives from it lives next to this file:
//! the outline from its headings (DR5.3.4, [`outline`]), the writing analysis (DR5.3.6,
//! [`analysis`]) and the export formats (DR5.3.7, [`export`]). Side notes (DR5.3.5) are a second
//! Markdown text that belongs to the page but is not part of it: exports and word counts skip them.

pub mod analysis;
pub mod export;
pub mod section;

use super::{error, kind_command, kind_mut, wrong_kind};
use crate::assets::AssetId;
use crate::board_settings::CardIcon;
use crate::command::{CommandError, Outcome};
use crate::model::{Document, Id, ItemKind};
use crate::patch;
use crate::richtext::lines::{LineInfo, LineKind, lines, table_cells};
use crate::richtext::{self, HeadingLevel, RichText, VideoSource, parse_spans};
use crate::workspace::BoardId;
pub use section::PageSectionReplace;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Page {
    #[serde(default)]
    pub title: String,
    /// Rich text as Markdown (DR6).
    #[serde(default)]
    pub content: String,
    /// Cover image (an asset in `assets/`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<AssetId>,
    #[serde(default, skip_serializing_if = "is_auto")]
    pub icon: CardIcon,
    /// The card shows the start of the text instead of the icon (DR5.3.2).
    #[serde(default)]
    pub shows_preview: bool,
    /// The page's own notes panel (DR5.3.5), rich text as Markdown. Not part of the text: exports
    /// and the word count leave it out.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub side_notes: String,
}

fn is_auto(icon: &CardIcon) -> bool {
    *icon == CardIcon::Auto
}

impl Page {
    /// Words a reader sees in the content (markup not counted), as the card shows them.
    pub fn word_count(&self) -> usize {
        RichText::parse(&self.content).word_count()
    }
}

/// One heading of a page's outline (DR5.3.4).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct OutlineEntry {
    pub level: HeadingLevel,
    /// The heading as a reader sees it, without markup.
    pub text: String,
    /// Source line of the heading in `content`, counted from 0.
    pub line: usize,
    /// Byte offset in `content` where that line starts (where the editor puts the caret).
    pub start_byte: usize,
}

/// The headings of `content`, top to bottom, for jumping to each section (DR5.3.4). Headings in a
/// code block are code, not headings. Empty headings are left out.
pub fn outline(content: &str) -> Vec<OutlineEntry> {
    text_lines(content)
        .into_iter()
        .filter_map(|line| {
            let LineKind::Heading(level) = line.kind else { return None };
            if line.text.trim().is_empty() {
                return None;
            }
            Some(OutlineEntry { level, text: line.text, line: line.line, start_byte: line.start_byte })
        })
        .collect()
}

/// One line of a page as a reader sees it, without markup.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TextLine {
    pub line: usize,
    pub start_byte: usize,
    pub kind: LineKind,
    pub text: String,
}

/// The reading text of `content`, one entry per source line that holds words: text lines, toggle
/// summaries and table rows (cells joined by tabs). Code, fences, dividers and table rules are left
/// out, because they aren't prose (the analysis would count code as long sentences).
pub(crate) fn text_lines(content: &str) -> Vec<TextLine> {
    let infos = lines(content);
    let mut text_lines = Vec::new();
    for (index, info) in infos.iter().enumerate() {
        let Some(text) = reading_text(content, info) else { continue };
        text_lines.push(TextLine { line: index, start_byte: info.range.start, kind: info.kind, text });
    }
    text_lines
}

fn reading_text(content: &str, info: &LineInfo) -> Option<String> {
    let spans_text = |range| -> String { parse_spans(content, range).iter().map(|span| span.display_text()).collect() };
    match info.kind {
        LineKind::Paragraph(_)
        | LineKind::Heading(_)
        | LineKind::Quote
        | LineKind::Callout(_)
        | LineKind::Bullet(_)
        | LineKind::Numbered(_)
        | LineKind::Check { .. }
        | LineKind::ToggleStart { .. } => Some(spans_text(info.content.clone())),
        LineKind::TableHeader | LineKind::TableRow => {
            let cells: Vec<String> = table_cells(content, info.content.clone()).into_iter().map(spans_text).collect();
            Some(cells.join("\t"))
        }
        LineKind::Divider
        | LineKind::CodeFence { .. }
        | LineKind::CodeLine
        | LineKind::ToggleEnd
        | LineKind::TableDelimiter
        | LineKind::Video => None,
    }
}

kind_command!(
    /// Edits a page: any of its fields, one section of its text, or a video put in its text.
    PageCommand { Update(PageUpdate), SectionReplace(PageSectionReplace), VideoInsert(PageVideoInsert) }
);

/// Puts a video in a page's text on a line of its own (DR5.3.3): an uploaded file or a video card of the project
/// (the page editor's `/Video` list and its "Upload a video" button).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PageVideoInsert {
    pub board: BoardId,
    pub item: Id,
    /// The video: `{"type": "asset", "asset": "<hash>.mp4"}` (a file in the project's assets) or
    /// `{"type": "item", "board": 3, "item": 45}` (a video card).
    pub source: VideoSource,
    /// Shown under the video. One line.
    #[serde(default)]
    pub caption: String,
    /// Source line (counted from 0) the video goes before. Left out, or past the end: after the last line.
    // ponytail: a line number is a position, which another replica's edit moves. Sync needs "after the line that
    // starts with ..."; the page editor and agents send the number they just read until then.
    #[serde(default)]
    pub line: Option<usize>,
}

/// Refuses a caption with a line break, a file name that is not an asset id (it could name a path), and a video
/// card on the page's own board that isn't a video. A card on another board can't be checked here; the editor shows
/// it as missing if it isn't there.
fn check_video(doc: &Document, insert: &PageVideoInsert) -> Result<(), CommandError> {
    if insert.caption.contains('\n') {
        return error("a video caption is one line");
    }
    if let VideoSource::Asset { asset } = &insert.source
        && !crate::assets::is_asset_id(asset)
    {
        return error(format!("`{asset}` is not an asset id"));
    }
    if let VideoSource::Item { board, item } = insert.source
        && board == insert.board
    {
        let is_video = matches!(
            doc.item(item).map(|found| &found.kind),
            Some(ItemKind::Media { media: crate::assets::MediaKind::Video, .. })
        );
        if !is_video {
            return error(format!("item {item} on board {board} is not a video card"));
        }
    }
    Ok(())
}

/// The page text with a video line put before source line `line` (or at the end).
fn insert_video(content: &str, insert: &PageVideoInsert) -> String {
    let block = richtext::Block::new(richtext::BlockKind::Video {
        caption: insert.caption.clone(),
        source: insert.source.clone(),
    });
    let video_line = richtext::to_markdown(&RichText { blocks: vec![block] });
    let mut source_lines: Vec<&str> = if content.is_empty() { Vec::new() } else { content.split('\n').collect() };
    let at = insert.line.unwrap_or(source_lines.len()).min(source_lines.len());
    source_lines.insert(at, &video_line);
    source_lines.join("\n")
}

/// Edits a page: title, Markdown content, side notes, cover, icon, or preview on the card (typing
/// in the page editor, the card's inspector).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PageUpdate {
    pub board: BoardId,
    pub item: Id,
    /// One line.
    #[serde(default)]
    pub title: Option<String>,
    /// The whole text, as Markdown.
    #[serde(default)]
    pub content: Option<String>,
    /// The whole side notes panel, as Markdown (the editor's Notes tab).
    #[serde(default)]
    pub side_notes: Option<String>,
    /// Asset id of the cover image. `null` removes it.
    #[serde(default, deserialize_with = "patch::clearable", skip_serializing_if = "Option::is_none")]
    pub cover: Option<Option<AssetId>>,
    #[serde(default)]
    pub icon: Option<CardIcon>,
    /// Show the start of the text on the card instead of the icon (DR5.3.2).
    #[serde(default)]
    pub shows_preview: Option<bool>,
}

pub(crate) fn apply(doc: &mut Document, cmd: &PageCommand) -> Result<Outcome, CommandError> {
    let item = cmd.item();
    if let PageCommand::VideoInsert(insert) = cmd {
        check_video(doc, insert)?;
    }
    let page = match kind_mut(doc, item)? {
        ItemKind::Page(page) => page,
        other => return Err(wrong_kind(item, "page", other)),
    };
    match cmd {
        PageCommand::Update(update) => {
            if update.title.as_ref().is_some_and(|title| title.contains('\n')) {
                return error("a page title is one line");
            }
            patch::set(&mut page.title, &update.title);
            patch::set(&mut page.content, &update.content);
            patch::set(&mut page.side_notes, &update.side_notes);
            patch::set(&mut page.cover, &update.cover);
            patch::set(&mut page.icon, &update.icon);
            patch::set(&mut page.shows_preview, &update.shows_preview);
        }
        PageCommand::SectionReplace(replace) => page.content = section::replace(&page.content, replace)?,
        PageCommand::VideoInsert(insert) => page.content = insert_video(&page.content, insert),
    }
    Ok(Outcome::default())
}

/// How the large page editor sits on screen (DR5.3.3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PageEditorLayout {
    /// A panel on the right of the canvas; the board stays visible.
    #[default]
    Docked,
    /// Covers the whole window.
    FullScreen,
}

/// Opens a page in the large editor, like double-clicking its card, or closes the editor. Live
/// mode only: the editor is part of the running app's screen, not of the project.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PageOpen {
    /// Board the page is on. It is opened first if it isn't the current one.
    pub board: BoardId,
    /// The page to open. Leave out to close the editor.
    #[serde(default)]
    pub item: Option<Id>,
    /// Docked (default) or full screen. Left out, the editor keeps its current layout.
    #[serde(default)]
    pub layout: Option<PageEditorLayout>,
}

/// The internal link to a page (`fc://item/<board>/<item>`), the page's own address (DR5.3.3). It
/// is the internal link syntax of rich text, so the link pasted into a note opens the page.
pub fn page_link(board: BoardId, item: Id) -> String {
    richtext::LinkTarget::Item { board, item }.to_url()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{V2, v2};

    fn add_page(doc: &mut Document, page: Page) -> Id {
        doc.add_item(ItemKind::Page(page), V2::ZERO, v2(240.0, 160.0))
    }

    fn page_of(doc: &Document, item: Id) -> &Page {
        let ItemKind::Page(page) = &doc.item(item).unwrap().kind else { panic!("not a page") };
        page
    }

    #[test]
    fn page_update_patches_only_the_given_fields() {
        let mut doc = Document::default();
        let item = add_page(&mut doc, Page { title: "Plot".into(), content: "Once upon".into(), ..Default::default() });
        let update = PageUpdate { board: 1, item, content: Some("Once upon a time".into()), ..Default::default() };
        apply(&mut doc, &PageCommand::Update(update)).unwrap();
        assert_eq!((page_of(&doc, item).title.as_str(), page_of(&doc, item).word_count()), ("Plot", 4));
    }

    #[test]
    fn section_replace_rewrites_only_that_section() {
        let mut doc = Document::default();
        let item = add_page(&mut doc, Page { content: "# A
one
# B
two
".into(), ..Default::default() });
        let replace = PageSectionReplace { board: 1, item, heading: "A".into(), content: "uno".into(), ..Default::default() };
        apply(&mut doc, &PageCommand::SectionReplace(replace)).unwrap();
        assert_eq!(page_of(&doc, item).content, "# A
uno

# B
two
");
    }

    #[test]
    fn video_insert_puts_a_video_line_before_the_given_line() {
        let mut doc = Document::default();
        let video = doc.add_item(
            ItemKind::Media { asset: "ab12.mp4".into(), media: crate::assets::MediaKind::Video },
            V2::ZERO,
            v2(320.0, 180.0),
        );
        let item = add_page(&mut doc, Page { content: "# Act I\nThe hall".into(), ..Default::default() });
        let source = VideoSource::Item { board: 1, item: video };
        let insert = PageVideoInsert { board: 1, item, source: source.clone(), caption: "Walk [in]".into(), line: Some(1) };
        apply(&mut doc, &PageCommand::VideoInsert(insert)).unwrap();
        let content = page_of(&doc, item).content.clone();
        assert_eq!(content, format!("# Act I\n![Walk [in\\]](fc://item/1/{video})\nThe hall"));
        let blocks = RichText::parse(&content).blocks;
        assert_eq!(blocks[1].kind, richtext::BlockKind::Video { caption: "Walk [in]".into(), source });
        let upload = PageVideoInsert {
            board: 1,
            item,
            source: VideoSource::Asset { asset: "cd34.webm".into() },
            caption: String::new(),
            line: None,
        };
        apply(&mut doc, &PageCommand::VideoInsert(upload)).unwrap();
        assert!(page_of(&doc, item).content.ends_with("The hall\n![](asset:cd34.webm)"));
    }

    #[test]
    fn video_insert_refuses_a_card_that_is_not_a_video() {
        let mut doc = Document::default();
        let item = add_page(&mut doc, Page::default());
        let insert = PageVideoInsert { board: 1, item, source: VideoSource::Item { board: 1, item }, caption: String::new(), line: None };
        assert!(apply(&mut doc, &PageCommand::VideoInsert(insert)).is_err());
        assert_eq!(page_of(&doc, item).content, "");
    }

    #[test]
    fn video_insert_refuses_a_file_name_that_could_be_a_path_and_a_caption_with_a_line_break() {
        let mut doc = Document::default();
        let item = add_page(&mut doc, Page { content: "keep".into(), ..Default::default() });
        let insert = |source, caption: &str| PageVideoInsert {
            board: 1,
            item,
            source,
            caption: caption.into(),
            line: None,
        };
        let path = VideoSource::Asset { asset: "../x.mp4".into() };
        assert!(apply(&mut doc, &PageCommand::VideoInsert(insert(path, ""))).is_err());
        let asset = VideoSource::Asset { asset: "ab12.mp4".into() };
        assert!(apply(&mut doc, &PageCommand::VideoInsert(insert(asset, "two\nlines"))).is_err());
        assert_eq!(page_of(&doc, item).content, "keep");
    }

    #[test]
    fn a_page_title_is_one_line() {
        let mut doc = Document::default();
        let item = add_page(&mut doc, Page::default());
        let bad = PageUpdate { board: 1, item, title: Some("a\nb".into()), ..Default::default() };
        assert!(apply(&mut doc, &PageCommand::Update(bad)).is_err());
    }

    #[test]
    fn side_notes_are_kept_apart_from_the_text() {
        let mut doc = Document::default();
        let item = add_page(&mut doc, Page { content: "One two".into(), ..Default::default() });
        let notes = PageUpdate { board: 1, item, side_notes: Some("- check the dates".into()), ..Default::default() };
        apply(&mut doc, &PageCommand::Update(notes)).unwrap();
        let page = page_of(&doc, item);
        assert_eq!((page.side_notes.as_str(), page.content.as_str()), ("- check the dates", "One two"));
        assert_eq!(page.word_count(), 2, "side notes are not counted");
    }

    #[test]
    fn a_page_without_side_notes_loads_from_older_files() {
        let page: Page = serde_json::from_str(r##"{"title":"Plot","content":"# Act I"}"##).unwrap();
        assert_eq!(page.side_notes, "");
        assert!(!serde_json::to_string(&page).unwrap().contains("side_notes"), "empty notes aren't written");
    }

    #[test]
    fn word_count_skips_markup() {
        let page = Page { content: "# **Act I**\n- [ ] the *hall*\n---".into(), ..Default::default() };
        assert_eq!(page.word_count(), 4);
    }

    #[test]
    fn the_outline_lists_headings_with_their_line_and_offset() {
        let content = "# Act I\nIntro\n## The **hall**\n```\n# not a heading\n```\n### \n### Cellar";
        let entries = outline(content);
        let found: Vec<(HeadingLevel, &str, usize)> =
            entries.iter().map(|entry| (entry.level, entry.text.as_str(), entry.line)).collect();
        assert_eq!(
            found,
            [(HeadingLevel::One, "Act I", 0), (HeadingLevel::Two, "The hall", 2), (HeadingLevel::Three, "Cellar", 7)]
        );
        assert_eq!(&content[entries[1].start_byte..entries[1].start_byte + 2], "##");
    }

    #[test]
    fn the_page_link_is_an_internal_item_link() {
        assert_eq!(page_link(3, 45), "fc://item/3/45");
        let target = richtext::LinkTarget::from_url(&page_link(3, 45));
        assert_eq!(target, richtext::LinkTarget::Item { board: 3, item: 45 });
    }

    #[test]
    fn page_open_without_an_item_closes_the_editor() {
        let open: PageOpen = serde_json::from_str(r#"{"board": 2}"#).unwrap();
        assert_eq!((open.item, open.layout), (None, None));
        let open: PageOpen = serde_json::from_str(r#"{"board": 2, "item": 7, "layout": "full_screen"}"#).unwrap();
        assert_eq!((open.item, open.layout), (Some(7), Some(PageEditorLayout::FullScreen)));
    }
}

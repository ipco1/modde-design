//! Documents from outside as pages (DR14.3.1, DR14.3.2): a Markdown file, a Word file (`.docx`) or the text
//! poppler's `pdftotext` read out of a PDF becomes one page with that text, formatted. Cards split by headings are
//! that page converted afterwards (`ItemsConvert` to `notes`), so a split undoes like any other conversion.
//!
//! This module only turns bytes and text into a [`Page`] and its `ItemCreate`: reading the file and running
//! `pdftotext` or `pdftoppm` (`fc_render::poppler`) happen in the app (`import.rs`) and in fc-mcp (`document_import`),
//! which both end here, so a dropped file and an agent's import give the same page.
//!
//! The page's title is the document's first-line heading when it starts with one, else the file name without its
//! extension. Every input is capped ([`MAX_DOCUMENT_FILE_BYTES`], [`MAX_PAGE_TEXT_BYTES`]); going over is a
//! [`DocumentError`], and the caller keeps the file as a file card.

use super::docx;
use crate::arrange::convert::split_title;
use crate::command::ItemCreate;
use crate::kinds::Page;
use crate::math::{Aabb, V2, v2};
use crate::model::{Id, ItemKind};
use crate::richtext::{self, Block, BlockKind, RichText, Span, TextSize};
use crate::workspace::BoardId;
use std::path::Path;

/// Largest document file read to make a page (bytes). A long novel as `.docx` is a few MB.
pub const MAX_DOCUMENT_FILE_BYTES: u64 = 64 * 1024 * 1024;
/// Largest text a page made from a document may hold (bytes of Markdown), about 600 000 words.
// ponytail: 4 MB is my call: pages edit as one string and every undo step that touches one pays for it
// (code-style 6.7), so a whole book is the ceiling. Split the import per chapter if users need more.
pub const MAX_PAGE_TEXT_BYTES: usize = 4 * 1024 * 1024;
/// Gap between a card and what is placed beside it (world units).
pub const BESIDE_GAP: f32 = 16.0;
/// Columns of the grid placed beside a card (a PDF's pages as images).
const BESIDE_COLUMNS: usize = 4;
/// Most PDF pages one import turns into image cards; the rest are reported as skipped.
// ponytail: 30 pages at 1600 px are 30 PNGs of 1–3 MB each; a whole book as pictures should be its own choice.
pub const MAX_PDF_IMAGE_PAGES: u32 = 30;
/// Longest side of a PDF page drawn as an image card (pixels): sharp on a zoomed-in card, a few MB per page.
pub const PDF_IMAGE_SIDE: u32 = 1600;

/// A document format the import reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DocumentFormat {
    Markdown,
    Word,
    Pdf,
}

impl DocumentFormat {
    /// The format a file name says, compared without case (`NOTES.MD` is Markdown). `None` for other files.
    pub fn of_file_name(name: &str) -> Option<Self> {
        let extension = Path::new(name).extension()?.to_str()?.to_ascii_lowercase();
        match extension.as_str() {
            "md" | "markdown" => Some(DocumentFormat::Markdown),
            "docx" => Some(DocumentFormat::Word),
            "pdf" => Some(DocumentFormat::Pdf),
            _ => None,
        }
    }

    /// Whether a dropped file of this format becomes a page by itself. A PDF stays a file card with its page
    /// preview, and its menu offers the text as a page or the pages as images.
    pub fn becomes_page_on_drop(self) -> bool {
        match self {
            DocumentFormat::Markdown | DocumentFormat::Word => true,
            DocumentFormat::Pdf => false,
        }
    }
}

/// Why a document didn't become a page. The `Display` text is written for the user or the agent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DocumentError {
    /// The file or one of its parts is over its cap (bytes).
    TooLarge { bytes: u64, max: u64 },
    /// The bytes are not text (a binary file named `.md`).
    NotText,
    /// The file is not a Word document that can be read, and why.
    NotWord(String),
    /// The document has no text (a PDF of scanned pages has none to read).
    Empty,
    /// A PDF can't be read from its bytes here: its text comes from `pdftotext` ([`page_from_pdf_text`]).
    NeedsPdfText,
}

impl std::fmt::Display for DocumentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DocumentError::TooLarge { bytes, max } => {
                write!(f, "it is too large ({} MB; at most {} MB)", bytes.div_ceil(1 << 20), max / (1 << 20))
            }
            DocumentError::NotText => f.write_str("it is not a text file"),
            DocumentError::NotWord(reason) => write!(f, "it is not a Word document that can be read ({reason})"),
            DocumentError::Empty => f.write_str("it has no text to import (a scan has only pictures)"),
            DocumentError::NeedsPdfText => f.write_str("a PDF's text is read with pdftotext"),
        }
    }
}

impl std::error::Error for DocumentError {}

/// The page for a Markdown or Word file's bytes. A PDF needs [`page_from_pdf_text`] instead.
pub fn page_from_file(format: DocumentFormat, file_name: &str, bytes: &[u8]) -> Result<Page, DocumentError> {
    check_file_size(bytes.len() as u64)?;
    match format {
        DocumentFormat::Markdown => page_from_markdown(file_name, bytes),
        DocumentFormat::Word => page_from_word(file_name, bytes),
        DocumentFormat::Pdf => Err(DocumentError::NeedsPdfText),
    }
}

/// Refuses a document file over [`MAX_DOCUMENT_FILE_BYTES`] before it is read.
pub fn check_file_size(bytes: u64) -> Result<(), DocumentError> {
    if bytes > MAX_DOCUMENT_FILE_BYTES {
        return Err(DocumentError::TooLarge { bytes, max: MAX_DOCUMENT_FILE_BYTES });
    }
    Ok(())
}

/// A Markdown file as a page: its text as it is (the dialect reads common Markdown), line ends made `\n`.
pub fn page_from_markdown(file_name: &str, bytes: &[u8]) -> Result<Page, DocumentError> {
    if bytes.contains(&0) {
        return Err(DocumentError::NotText);
    }
    let text = String::from_utf8_lossy(bytes);
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    titled_page(file_name, text)
}

/// A Word file as a page, with its headings, lists, tables and inline formatting (`docx.rs`).
pub fn page_from_word(file_name: &str, bytes: &[u8]) -> Result<Page, DocumentError> {
    let text = docx::read(bytes)?;
    titled_page(file_name, spaced_markdown(text.blocks))
}

/// The text of a Word file as Markdown, headings included (a title is a `#` line, not cut out as a page's title
/// is). For reading a document without making a page of it.
pub fn markdown_from_word(bytes: &[u8]) -> Result<String, DocumentError> {
    check_file_size(bytes.len() as u64)?;
    let text = docx::read(bytes)?;
    Ok(spaced_markdown(text.blocks))
}

/// The text `pdftotext` printed for a PDF as a page: one paragraph per block of lines, lines of a paragraph joined
/// (a word hyphenated across lines joined back), markup characters escaped.
pub fn page_from_pdf_text(file_name: &str, text: &str) -> Result<Page, DocumentError> {
    let mut blocks = Vec::new();
    // pdftotext ends every page with a form feed.
    for page in text.split('\u{c}') {
        for paragraph in pdf_paragraphs(page) {
            let content = vec![Span::plain(paragraph)];
            blocks.push(Block::new(BlockKind::Paragraph { size: TextSize::Body, content }));
        }
    }
    titled_page(file_name, spaced_markdown(blocks))
}

/// The `ItemCreate` of a page card for `page`, named after its title. `pos`, `wall` and `index` as in
/// `ItemCreate` (a wall stacks it; no position puts it right of the board's content).
pub fn page_create(board: BoardId, page: Page, pos: Option<V2>, wall: Option<Id>, index: Option<usize>) -> ItemCreate {
    let name = page.title.clone();
    let name = if name.is_empty() { None } else { Some(name) };
    ItemCreate { board, kind: ItemKind::Page(page), pos, size: None, name, wall, index }
}

/// Centers for cards of `sizes` beside `card`: right of it, top-aligned with it, [`BESIDE_COLUMNS`] to a row, each
/// row as tall as its tallest card. For what a document card makes (its text as a page, its pages as images).
pub fn beside(card: Aabb, sizes: &[V2]) -> Vec<V2> {
    let column_width = sizes.iter().map(|size| size.x).fold(0.0, f32::max);
    let left = card.max.x + BESIDE_GAP;
    let mut top = card.min.y;
    let mut centers = Vec::with_capacity(sizes.len());
    for row in sizes.chunks(BESIDE_COLUMNS) {
        for (column, size) in row.iter().enumerate() {
            let x = left + column as f32 * (column_width + BESIDE_GAP) + size.x * 0.5;
            centers.push(v2(x, top + size.y * 0.5));
        }
        let row_height = row.iter().map(|size| size.y).fold(0.0, f32::max);
        top += row_height + BESIDE_GAP;
    }
    centers
}

/// The file name without its folder and extension: `notes/Pitch.docx` → `Pitch`.
pub fn title_from_file_name(file_name: &str) -> String {
    let stem = Path::new(file_name).file_stem().map(|stem| stem.to_string_lossy().into_owned());
    stem.unwrap_or_default().trim().to_owned()
}

/// A page from Markdown `text`: a first-line heading becomes the title, else the file name does.
fn titled_page(file_name: &str, text: String) -> Result<Page, DocumentError> {
    if text.len() > MAX_PAGE_TEXT_BYTES {
        return Err(DocumentError::TooLarge { bytes: text.len() as u64, max: MAX_PAGE_TEXT_BYTES as u64 });
    }
    if richtext::plain_text(&text).trim().is_empty() {
        return Err(DocumentError::Empty);
    }
    let (heading, content) = split_title(&text);
    let title = if heading.is_empty() { title_from_file_name(file_name) } else { heading };
    Ok(Page { title, content, ..Default::default() })
}

/// Markdown for `blocks` with a blank line between blocks, except between the items of one list.
fn spaced_markdown(blocks: Vec<Block>) -> String {
    let mut spaced: Vec<Block> = Vec::with_capacity(blocks.len() * 2);
    for block in blocks {
        let joins_list = is_list_item(&block) && spaced.last().is_some_and(is_list_item);
        if !spaced.is_empty() && !joins_list {
            spaced.push(Block::new(BlockKind::Paragraph { size: TextSize::Body, content: Vec::new() }));
        }
        spaced.push(block);
    }
    RichText { blocks: spaced }.to_markdown()
}

fn is_list_item(block: &Block) -> bool {
    matches!(block.kind, BlockKind::Bullet { .. } | BlockKind::Numbered { .. } | BlockKind::Check { .. })
}

/// The paragraphs of one page of `pdftotext` output: runs of non-blank lines, joined with spaces.
fn pdf_paragraphs(page: &str) -> Vec<String> {
    let mut paragraphs = Vec::new();
    let mut current = String::new();
    for line in page.lines().map(str::trim) {
        if line.is_empty() {
            if !current.is_empty() {
                paragraphs.push(std::mem::take(&mut current));
            }
            continue;
        }
        join_pdf_line(&mut current, line);
    }
    if !current.is_empty() {
        paragraphs.push(current);
    }
    paragraphs
}

/// Adds `line` to a paragraph: after a space, or straight on when the paragraph ends in a hyphen and the line
/// starts in lower case (a word broken across lines: `hyphen-` + `ated`).
fn join_pdf_line(paragraph: &mut String, line: &str) {
    if paragraph.is_empty() {
        paragraph.push_str(line);
        return;
    }
    let starts_lower = line.chars().next().is_some_and(char::is_lowercase);
    if starts_lower && paragraph.ends_with('-') {
        paragraph.pop();
        paragraph.push_str(line);
        return;
    }
    paragraph.push(' ');
    paragraph.push_str(line);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Command, apply};
    use crate::{Author, Stamp, Workspace};

    #[test]
    fn formats_come_from_the_extension_without_case() {
        assert_eq!(DocumentFormat::of_file_name("NOTES.MD"), Some(DocumentFormat::Markdown));
        assert_eq!(DocumentFormat::of_file_name("a.markdown"), Some(DocumentFormat::Markdown));
        assert_eq!(DocumentFormat::of_file_name("Pitch.Docx"), Some(DocumentFormat::Word));
        assert_eq!(DocumentFormat::of_file_name("deck.pdf"), Some(DocumentFormat::Pdf));
        assert_eq!(DocumentFormat::of_file_name("old.doc"), None);
        assert_eq!(DocumentFormat::of_file_name("README"), None);
        assert!(!DocumentFormat::Pdf.becomes_page_on_drop());
    }

    #[test]
    fn a_markdown_file_keeps_its_formatting_and_its_first_heading_becomes_the_title() {
        let source = "\u{feff}# Haunted house\r\n\r\n- fog\r\n- **bones**\r\n";
        let page = page_from_markdown("brief.md", source.as_bytes()).unwrap();
        assert_eq!(page.title, "Haunted house");
        assert_eq!(page.content, "- fog\n- **bones**\n");
        let untitled = page_from_markdown("notes/Moodboard.md", b"just text").unwrap();
        assert_eq!((untitled.title.as_str(), untitled.content.as_str()), ("Moodboard", "just text"));
    }

    #[test]
    fn a_binary_or_empty_markdown_file_is_refused() {
        assert_eq!(page_from_markdown("x.md", b"PK\0\0"), Err(DocumentError::NotText));
        assert_eq!(page_from_markdown("x.md", b"  \n\n "), Err(DocumentError::Empty));
        let invalid_utf8 = page_from_markdown("x.md", &[b'a', 0xff, b'b']).unwrap();
        assert_eq!(invalid_utf8.content, "a\u{fffd}b", "bad bytes read as replacement characters");
    }

    #[test]
    fn a_word_file_becomes_a_page_with_its_title_heading_and_spaced_paragraphs() {
        let body = r#"<w:p><w:pPr><w:pStyle w:val="Title"/></w:pPr><w:r><w:t>Pitch</w:t></w:r></w:p>
            <w:p><w:r><w:t>First idea.</w:t></w:r></w:p>
            <w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Look</w:t></w:r></w:p>
            <w:p><w:r><w:t>Dark.</w:t></w:r></w:p>"#;
        let bytes = super::super::docx::tests::docx(body, None, None, None);
        let page = page_from_file(DocumentFormat::Word, "pitch.docx", &bytes).unwrap();
        assert_eq!(page.title, "Pitch");
        assert_eq!(page.content, "First idea.\n\n# Look\n\nDark.");
    }

    #[test]
    fn a_word_file_reads_as_markdown_with_its_title_as_a_heading() {
        let body = r#"<w:p><w:pPr><w:pStyle w:val="Title"/></w:pPr><w:r><w:t>Pitch</w:t></w:r></w:p>
            <w:p><w:r><w:t>First idea.</w:t></w:r></w:p>"#;
        let bytes = super::super::docx::tests::docx(body, None, None, None);
        assert_eq!(markdown_from_word(&bytes).unwrap(), "# Pitch\n\nFirst idea.");
        assert!(matches!(markdown_from_word(b"not a zip"), Err(DocumentError::NotWord(_))));
    }

    #[test]
    fn pdf_text_joins_lines_into_paragraphs_and_mends_hyphenated_words() {
        let text = "Chapter One\n\nThe house was hyphen-\nated and cold.\nNobody came.\n\u{c}Second page\n\u{c}";
        let page = page_from_pdf_text("book.pdf", text).unwrap();
        assert_eq!(page.title, "book");
        assert_eq!(page.content, "Chapter One\n\nThe house was hyphenated and cold. Nobody came.\n\nSecond page");
        let markup = page_from_pdf_text("x.pdf", "# 5*3*2 a==b").unwrap();
        assert_eq!(richtext::plain_text(&markup.content), "# 5*3*2 a==b", "PDF text is never markup");
        assert_eq!(page_from_pdf_text("scan.pdf", "\u{c}\u{c}  \n"), Err(DocumentError::Empty));
    }

    #[test]
    fn documents_over_their_caps_are_refused_not_cut() {
        let error = check_file_size(MAX_DOCUMENT_FILE_BYTES + 1).unwrap_err();
        assert!(matches!(error, DocumentError::TooLarge { .. }));
        let huge = "word ".repeat(MAX_PAGE_TEXT_BYTES / 5 + 10);
        assert!(matches!(page_from_pdf_text("big.pdf", &huge), Err(DocumentError::TooLarge { .. })));
        assert_eq!(page_from_file(DocumentFormat::Pdf, "a.pdf", b"%PDF"), Err(DocumentError::NeedsPdfText));
    }

    #[test]
    fn hostile_text_never_panics() {
        for text in ["", "\u{c}", "-\nä", "é-\nü", "#", "# \n", "😀-\n😀", "\r\r\r", "\u{feff}"] {
            let _ = page_from_pdf_text("x.pdf", text);
            let _ = page_from_markdown("x.md", text.as_bytes());
        }
    }

    #[test]
    fn the_page_card_lands_on_the_board_and_splits_into_cards_by_headings() {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Refs");
        let page = page_from_markdown("story.md", b"# Story\nIntro\n## Act one\nFog\n## Act two\nBones").unwrap();
        let create = page_create(board, page, Some(v2(0.0, 0.0)), None, None);
        let stamp = Stamp::now(Author::User);
        let created = apply(&mut workspace, &Command::ItemCreate(create), &stamp).unwrap();
        let page_id = created.items[0];
        let doc = &workspace.board(board).unwrap().doc;
        let item = doc.item(page_id).unwrap();
        assert_eq!(item.name, "Story");
        assert!(matches!(&item.kind, ItemKind::Page(page) if page.title == "Story"));

        let convert = crate::arrange::ItemsConvert {
            board,
            items: vec![page_id],
            to: crate::arrange::ConvertTarget::Notes,
            status_column: None,
        };
        let split = apply(&mut workspace, &Command::Arrange(crate::arrange::ArrangeCommand::Convert(convert)), &stamp);
        assert_eq!(split.unwrap().items.len(), 3, "the intro and one card per heading");
    }

    #[test]
    fn cards_beside_a_card_start_at_its_right_edge_four_to_a_row() {
        let card = Aabb::from_points(v2(0.0, 0.0), v2(100.0, 50.0));
        let sizes = vec![v2(40.0, 30.0); 5];
        let centers = beside(card, &sizes);
        assert_eq!(centers[0], v2(100.0 + BESIDE_GAP + 20.0, 15.0));
        assert_eq!(centers[1].x, centers[0].x + 40.0 + BESIDE_GAP);
        assert_eq!(centers[4], v2(centers[0].x, 30.0 + BESIDE_GAP + 15.0), "the fifth starts a second row");
        assert!(beside(card, &[]).is_empty());
    }
}

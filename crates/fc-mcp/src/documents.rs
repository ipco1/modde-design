//! `document_import` (DR14.3.1, DR14.3.2): a PDF, Word (`.docx`) or Markdown file becomes a formatted page, cards
//! split by its headings, or (a PDF) one image card per page. The same choices the app offers: a dropped Word or
//! Markdown file is a page, and a PDF card's menu has "Import text as a page" and "Add pages as images".
//!
//! The page comes from fc-core (`items::paste_text::document`), so an agent and a drop give the same text. A
//! PDF's text is read by poppler's `pdftotext` and its pages drawn by `pdftoppm` (`fc_render::poppler`, the same
//! calls the app's PDF previews make). Cards are the page converted with `ItemsConvert` to `notes`, like the canvas
//! menu's Convert.

use crate::Server;
use crate::media::{MediaFile, expand_tilde};
use fc_core::arrange::{ArrangeCommand, ConvertTarget, ItemsConvert};
use fc_core::assets;
use fc_core::command::{self, Command, ItemCreate};
use fc_core::items::paste_text::document::{self, DocumentFormat, MAX_PDF_IMAGE_PAGES, PDF_IMAGE_SIDE};
use fc_core::{Aabb, BoardId, Document, Id, ItemKind, MediaKind, V2, place, project, wall};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// Imports a PDF, Word (`.docx`) or Markdown document as a formatted page (`into: page`, the default), as cards
/// split by its headings (`cards`), or, for a PDF, as one image card per page (`images`, at most 30 pages).
/// Like dropping a Word or Markdown file on the board, or a PDF card's menu "Import text as a page" / "Add pages
/// as images". Pass the document as `file`, or point `item` at a file card already on the board (the new cards
/// go right of it). A PDF's text needs poppler's `pdftotext` on this machine, its pages `pdftoppm`; a scanned
/// PDF has no text to import. Returns the new item ids (the page first) and anything skipped, with the reason.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DocumentImport {
    pub board: BoardId,
    /// The document: `{"path": "/abs/notes.docx"}` or `{"base64": "...", "name": "notes.md"}`. Leave it out to
    /// import the file of the file card `item`.
    #[serde(default)]
    pub file: Option<MediaFile>,
    /// A file card on `board` whose PDF, Word or Markdown file to import (instead of `file`).
    #[serde(default)]
    pub item: Option<Id>,
    /// What the document becomes. Default `page`.
    #[serde(default)]
    pub into: DocumentInto,
    /// Center of the new page, or of the group of new cards. Default: right of `item`, else right of the
    /// board's content.
    #[serde(default)]
    pub at: Option<V2>,
    /// Stack the new cards in this wall (then `at` is ignored).
    #[serde(default)]
    pub wall: Option<Id>,
    /// Position of the first new card inside `wall` (0 = top). Default: end.
    #[serde(default)]
    pub index: Option<usize>,
}

/// What an imported document becomes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DocumentInto {
    /// One page with the document's text, formatted. Its first heading is the title.
    #[default]
    Page,
    /// One note card per heading section (the page, converted like Convert › Notes).
    Cards,
    /// One image card per page. PDF only.
    Images,
}

/// A page the import couldn't turn into an image.
#[derive(Clone, Debug, PartialEq, Serialize)]
struct SkippedPage {
    page: u32,
    reason: String,
}

/// Where the document's file is, and what it is called.
pub(crate) struct Source {
    pub(crate) name: String,
    pub(crate) path: PathBuf,
    /// A copy written for a base64 document, held only so it is removed when the import ends.
    _copy: Option<TempFile>,
    /// The card the document came from, for placing the new cards right of it.
    card: Option<Aabb>,
}

/// A file deleted when dropped.
struct TempFile(PathBuf);

impl Drop for TempFile {
    fn drop(&mut self) {
        // A copy left in the temp folder is only clutter; the import's result doesn't depend on it.
        let _ = std::fs::remove_file(&self.0);
    }
}

pub fn import(server: &mut Server, args: DocumentImport) -> Result<Value, String> {
    let (doc, _) = server.board_doc(args.board)?;
    if let Some(wall_id) = args.wall
        && !wall::is_wall(&doc, wall_id)
    {
        return Err(format!("item {wall_id} is not a wall on board {}", args.board));
    }
    let source = source(server, &doc, &args)?;
    let Some(format) = DocumentFormat::of_file_name(&source.name) else {
        return Err(format!("{} is not a PDF, Word (.docx) or Markdown file", source.name));
    };
    match args.into {
        DocumentInto::Page | DocumentInto::Cards => import_page(server, &doc, &args, &source, format),
        DocumentInto::Images if format == DocumentFormat::Pdf => {
            import_pages_as_images(server, &doc, &args, &source)
        }
        DocumentInto::Images => Err(format!("only a PDF has pages to add as images; {} is not one", source.name)),
    }
}

fn source(server: &Server, doc: &Document, args: &DocumentImport) -> Result<Source, String> {
    match (&args.file, args.item) {
        (Some(_), Some(_)) => Err("pass `file` or `item`, not both".into()),
        (None, None) => Err("pass the document as `file`, or a file card as `item`".into()),
        (Some(file), None) => file_source(file),
        (None, Some(item)) => card_source(server, doc, item),
    }
}

pub(crate) fn file_source(file: &MediaFile) -> Result<Source, String> {
    let name = file.name();
    match file {
        MediaFile::Path { path } => Ok(Source { name, path: expand_tilde(path), _copy: None, card: None }),
        MediaFile::Bytes { base64, .. } => {
            let bytes = crate::base64::decode(base64)?;
            source_from_bytes(name, &bytes)
        }
        MediaFile::Url { .. } => Err("a document is imported from a file: download it first, or use url_add".into()),
    }
}

/// A document that arrived as bytes (base64 or a download). poppler reads files, so the bytes get a short-lived
/// copy on disk, removed when the [`Source`] is dropped.
pub(crate) fn source_from_bytes(name: String, bytes: &[u8]) -> Result<Source, String> {
    document::check_file_size(bytes.len() as u64).map_err(|error| format!("{name}: {error}"))?;
    let extension = Path::new(&name).extension().map(|ext| ext.to_string_lossy().into_owned());
    // The counter keeps two documents of one call, made in the same millisecond, from sharing a name.
    let number = NEXT_COPY.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let unique = format!("fc-document-{}-{}-{number}", std::process::id(), fc_core::author::unix_ms_now());
    let path = std::env::temp_dir().join(unique).with_extension(extension.unwrap_or_default());
    std::fs::write(&path, bytes).map_err(|error| format!("can't write a copy of {name}: {error}"))?;
    Ok(Source { name, path: path.clone(), _copy: Some(TempFile(path)), card: None })
}

/// Numbers the copies written by [`source_from_bytes`].
static NEXT_COPY: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub(crate) fn card_source(server: &Server, doc: &Document, item: Id) -> Result<Source, String> {
    let Some(card) = doc.item(item) else { return Err(format!("item {item} does not exist")) };
    let ItemKind::File(attachment) = &card.kind else {
        return Err(format!("item {item} is a {}, not a file card", card.kind.label()));
    };
    let Some(asset) = &attachment.asset else { return Err(format!("item {item} is empty: it has no file yet")) };
    let path = assets::asset_path(&project::assets_dir(server.root()), asset);
    let bounds = Some(card.transform.aabb());
    Ok(Source { name: attachment.file_name.clone(), path, _copy: None, card: bounds })
}

/// The document as one page, then (for `cards`) that page split by its headings.
fn import_page(
    server: &mut Server,
    doc: &Document,
    args: &DocumentImport,
    source: &Source,
    format: DocumentFormat,
) -> Result<Value, String> {
    let page = read_page(source, format).map_err(|reason| format!("{}: {reason}", source.name))?;
    let kind = ItemKind::Page(page.clone());
    let size = command::default_size(&kind);
    let pos = position(doc, args, source, &[size]).into_iter().next().flatten();
    let create = document::page_create(args.board, page, pos, args.wall, args.index);
    let created = server.apply(Command::ItemCreate(create))?;
    let Some(&page_id) = created.items.first() else { return Err("the page was not created".into()) };
    if args.into != DocumentInto::Cards {
        return Ok(json!({ "items": [page_id], "skipped": [] }));
    }
    let to = ConvertTarget::Notes;
    let convert = ItemsConvert { board: args.board, items: vec![page_id], to, status_column: None };
    let split = server.apply(Command::Arrange(ArrangeCommand::Convert(convert)))?;
    Ok(json!({ "items": split.items, "skipped": [] }))
}

fn read_page(source: &Source, format: DocumentFormat) -> Result<fc_core::kinds::Page, String> {
    if format == DocumentFormat::Pdf {
        let text = fc_render::poppler::text(&source.path, None, document::MAX_PAGE_TEXT_BYTES)?;
        return document::page_from_pdf_text(&source.name, &text).map_err(|error| error.to_string());
    }
    let size = std::fs::metadata(&source.path).map_err(|error| format!("can't read it: {error}"))?.len();
    document::check_file_size(size).map_err(|error| error.to_string())?;
    let bytes = std::fs::read(&source.path).map_err(|error| format!("can't read it: {error}"))?;
    document::page_from_file(format, &source.name, &bytes).map_err(|error| error.to_string())
}

/// Centers for new cards of `sizes`: in the wall (none), at `at`, right of the source card, or right of the
/// board's content.
fn position(doc: &Document, args: &DocumentImport, source: &Source, sizes: &[V2]) -> Vec<Option<V2>> {
    if args.wall.is_some() {
        return vec![None; sizes.len()];
    }
    let centers = match (args.at, source.card) {
        (Some(at), _) => place::grid_centers(sizes, at, place::MEDIA_CARD_WIDTH, place::DROP_GAP),
        (None, Some(card)) => document::beside(card, sizes),
        (None, None) => {
            // The free spot is the top-left corner of free space: place as if beside a card ending there.
            let corner = command::free_spot(doc);
            let card = Aabb::from_points(corner - fc_core::v2(document::BESIDE_GAP, 0.0), corner);
            document::beside(card, sizes)
        }
    };
    centers.into_iter().map(Some).collect()
}

/// One image card per PDF page, up to [`MAX_PDF_IMAGE_PAGES`], named `<file> · page N`.
fn import_pages_as_images(
    server: &mut Server,
    doc: &Document,
    args: &DocumentImport,
    source: &Source,
) -> Result<Value, String> {
    let page_count = fc_render::poppler::page_count(&source.path)?;
    let assets_dir = project::assets_dir(server.root());
    let mut pages = Vec::new();
    let mut skipped = Vec::new();
    for page in 1..=page_count.min(MAX_PDF_IMAGE_PAGES) {
        let stored = fc_render::poppler::page_png(&source.path, page, PDF_IMAGE_SIDE)
            .and_then(|png| assets::import_bytes(&assets_dir, &png, "png", "page.png").map_err(|e| e.to_string()));
        match stored {
            Ok(asset) => pages.push((page, asset)),
            Err(reason) => skipped.push(SkippedPage { page, reason }),
        }
    }
    if pages.is_empty() {
        return Err(format!("{}: no page could be drawn ({})", source.name, first_reason(&skipped)));
    }
    if page_count > MAX_PDF_IMAGE_PAGES {
        // One entry for the rest, not one per page: a PDF can claim thousands.
        let reason = format!("pages {}-{page_count} not added: only the first {MAX_PDF_IMAGE_PAGES} become images", MAX_PDF_IMAGE_PAGES + 1);
        skipped.push(SkippedPage { page: MAX_PDF_IMAGE_PAGES + 1, reason });
    }
    let sizes: Vec<V2> = pages.iter().map(|(_, asset)| asset.card_size()).collect();
    let centers = position(doc, args, source, &sizes);
    let mut items = Vec::new();
    for (offset, (((page, asset), size), pos)) in pages.into_iter().zip(sizes).zip(centers).enumerate() {
        let create = ItemCreate {
            board: args.board,
            kind: ItemKind::Media { asset: asset.id, media: MediaKind::Image },
            pos,
            size: Some(size),
            name: Some(format!("{} · page {page}", source.name)),
            wall: args.wall,
            index: args.index.map(|first| first + offset),
        };
        items.extend(server.apply(Command::ItemCreate(create))?.items);
    }
    Ok(json!({ "items": items, "skipped": skipped }))
}

fn first_reason(skipped: &[SkippedPage]) -> &str {
    skipped.first().map_or("the PDF has no pages", |page| page.reason.as_str())
}

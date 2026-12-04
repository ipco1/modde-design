//! Documents on the board (DR14.3.1, DR14.3.2): a dropped Word (`.docx`) or Markdown file becomes a formatted page
//! instead of a file card, and a document's file card (a PDF, or a Word or Markdown file dropped on a placeholder)
//! offers its text as a page and, for a PDF, its pages as image cards (the card's menu, `canvas/media_controls.rs`).
//!
//! The page comes from fc-core (`items::paste_text::document`), the same reader MCP `document_import` uses.
//! Reading a file, `pdftotext` and `pdftoppm` run on workers; [`poll`] places what they made with `ItemCreate`
//! beside the card. Every new page raises a toast whose "Split into cards" converts it to one note per heading
//! section (`ItemsConvert` to `notes`, like the canvas menu's Convert), so the split is the user's choice.
// ponytail: the toast with "Split into cards" is my UI (the kit's toast with an action, E-03 style); the Pencil kit
// has no import-choice design. Move it if the owner designs one.

use super::{PROGRESS_REPAINT, Source, doc_of, source_name, with_extension};
use crate::app::FrankApp;
use crate::toast::{self, Toast};
use eframe::egui;
use fc_core::arrange::{ArrangeCommand, ConvertTarget, ItemsConvert};
use fc_core::assets::{self, ImportedAsset};
use fc_core::command::{self, Command, ItemCreate};
use fc_core::items::paste_text::document::{self, DocumentFormat, MAX_PDF_IMAGE_PAGES, PDF_IMAGE_SIDE};
use fc_core::kinds::Page;
use fc_core::{AssetId, BoardId, Id, ItemKind, MediaKind, V2, project, v2};
use std::path::Path;
use std::thread::JoinHandle;
use crate::i18n::trf;

/// Names the "Split into cards" action of the new page toast (`toast::take_clicked`).
const SPLIT_KEY: &str = "import-split-pages";
/// Width of an image card made from a PDF page (world units), like a dropped image's.
const PAGE_IMAGE_WIDTH: f32 = fc_core::place::MEDIA_CARD_WIDTH;

/// Document imports from a card, still running, and the pages the last toast offers to split.
#[derive(Default)]
pub struct DocumentsState {
    pending: Vec<PendingDocument>,
    /// The pages the newest "as a page" toast splits, and their board. A newer import replaces them.
    split_offer: Option<(BoardId, Vec<Id>)>,
}

/// A card's document being read on a worker; what it makes lands beside `card`.
struct PendingDocument {
    board: BoardId,
    card: Id,
    file_name: String,
    worker: JoinHandle<Result<Made, String>>,
}

/// What a document worker made.
enum Made {
    Page(Page),
    /// PDF pages drawn as PNG and stored in `assets/`, with their page number from 1, and how many pages were left
    /// out (past [`MAX_PDF_IMAGE_PAGES`], or that couldn't be drawn).
    Images { pages: Vec<(u32, ImportedAsset)>, left_out: u32 },
}

/// Worker side of a drop: the page a dropped Word or Markdown file makes, or `None` for every other file (it is
/// copied as it is). A document that can't be read is `Some(Err(why))`, and the caller copies it as a file card.
pub(super) fn dropped_page(source: &Source) -> Option<Result<Page, String>> {
    let name = match source {
        Source::Path(_) => source_name(source),
        Source::Bytes { name, ext, .. } => with_extension(name, ext),
        Source::Picture { .. } => return None,
    };
    let format = DocumentFormat::of_file_name(&name).filter(|format| format.becomes_page_on_drop())?;
    let page = match source {
        Source::Path(path) => read_page(path, format, &name),
        Source::Bytes { bytes, .. } => {
            document::page_from_file(format, &name, bytes).map_err(|error| error.to_string())
        }
        Source::Picture { .. } => return None,
    };
    Some(page.map_err(|reason| format!("{name}: {reason}")))
}

/// "Import text as a page" (a PDF card) and "Import as a page" (a Word or Markdown card): the card's document as a
/// formatted page right of the card. Runs on a worker; the page lands on a later frame.
pub fn import_text(app: &mut FrankApp, card: Id) {
    let Some((asset, file_name, format)) = document_card(app, card) else { return };
    let path = assets::asset_path(&project::assets_dir(&app.root), &asset);
    let worker_name = file_name.clone();
    start(app, card, file_name, move || {
        let page = match format {
            DocumentFormat::Pdf => {
                let text = crate::media::pdf::text(&path, document::MAX_PAGE_TEXT_BYTES)?;
                document::page_from_pdf_text(&worker_name, &text).map_err(|error| error.to_string())
            }
            DocumentFormat::Markdown | DocumentFormat::Word => read_page(&path, format, &worker_name),
        };
        page.map(Made::Page)
    });
}

/// "Add pages as images" (a PDF card): one image card per page right of the card, up to [`MAX_PDF_IMAGE_PAGES`].
pub fn add_pdf_pages(app: &mut FrankApp, card: Id) {
    let Some((asset, file_name, DocumentFormat::Pdf)) = document_card(app, card) else { return };
    let assets_dir = project::assets_dir(&app.root);
    let path = assets::asset_path(&assets_dir, &asset);
    start(app, card, file_name, move || draw_pages(&path, &assets_dir));
}

/// The document of file card `card` on the board on screen: its asset, file name and format.
fn document_card(app: &FrankApp, card: Id) -> Option<(AssetId, String, DocumentFormat)> {
    let ItemKind::File(attachment) = &app.doc.item(card)?.kind else { return None };
    let format = DocumentFormat::of_file_name(&attachment.file_name)?;
    Some((attachment.asset.clone()?, attachment.file_name.clone(), format))
}

fn start(
    app: &mut FrankApp,
    card: Id,
    file_name: String,
    work: impl FnOnce() -> Result<Made, String> + Send + 'static,
) {
    let spawned = std::thread::Builder::new().name("fc-document".to_owned()).spawn(work);
    match spawned {
        Ok(worker) => {
            app.status = format!("Reading {file_name}…");
            let pending = PendingDocument { board: app.current, card, file_name, worker };
            app.import_ui.documents.pending.push(pending);
        }
        Err(error) => app.status = format!("Could not read {file_name}: {error}"),
    }
}

/// A Markdown or Word file on disk as a page, refused before reading when it is over the size cap.
fn read_page(path: &Path, format: DocumentFormat, name: &str) -> Result<Page, String> {
    let size = std::fs::metadata(path).map_err(|error| format!("can't read it: {error}"))?.len();
    document::check_file_size(size).map_err(|error| error.to_string())?;
    let bytes = std::fs::read(path).map_err(|error| format!("can't read it: {error}"))?;
    document::page_from_file(format, name, &bytes).map_err(|error| error.to_string())
}

/// Draws a PDF's pages as PNGs into `assets/`. Blocking: runs on a worker.
fn draw_pages(path: &Path, assets_dir: &Path) -> Result<Made, String> {
    let counted = crate::media::pdf::page_count(path);
    let page_count = counted.ok_or_else(|| "pdfinfo couldn't count its pages (install poppler)".to_owned())?;
    let mut pages = Vec::new();
    let mut left_out = page_count.saturating_sub(MAX_PDF_IMAGE_PAGES);
    let mut first_error = None;
    for page in 1..=page_count.min(MAX_PDF_IMAGE_PAGES) {
        let stored = crate::media::pdf::page_png(path, page - 1, PDF_IMAGE_SIDE)
            .and_then(|png| assets::import_bytes(assets_dir, &png, "png", "page.png").map_err(|e| e.to_string()));
        match stored {
            Ok(asset) => pages.push((page, asset)),
            Err(error) => {
                left_out += 1;
                first_error.get_or_insert(error);
            }
        }
    }
    if pages.is_empty() {
        return Err(first_error.unwrap_or_else(|| "the PDF has no pages".to_owned()));
    }
    Ok(Made::Images { pages, left_out })
}

/// Places what finished workers made, and runs the toast's "Split into cards". Call once per frame.
pub(super) fn poll(app: &mut FrankApp, ctx: &egui::Context) {
    if toast::take_clicked(ctx, SPLIT_KEY) {
        split_offered_pages(app);
    }
    if app.import_ui.documents.pending.is_empty() {
        return;
    }
    let pending = std::mem::take(&mut app.import_ui.documents.pending);
    let (finished, reading): (Vec<PendingDocument>, Vec<PendingDocument>) =
        pending.into_iter().partition(|document| document.worker.is_finished());
    app.import_ui.documents.pending = reading;
    for document in finished {
        place(app, ctx, document);
    }
    if !app.import_ui.documents.pending.is_empty() {
        ctx.request_repaint_after(PROGRESS_REPAINT);
    }
}

fn place(app: &mut FrankApp, ctx: &egui::Context, document: PendingDocument) {
    let made = match document.worker.join() {
        Ok(Ok(made)) => made,
        Ok(Err(reason)) => {
            app.status = format!("Could not import {}: {reason}", document.file_name);
            toast::push(ctx, Toast::error(trf("Could not import {}", &[&document.file_name])));
            return;
        }
        Err(_) => {
            app.status = trf("Could not import {}: the worker crashed", &[&document.file_name]);
            return;
        }
    };
    // The card may be gone, or on a board no longer on screen: the new cards go beside where it is now.
    let Some(card) = doc_of(app, document.board).and_then(|doc| doc.item(document.card)) else { return };
    let card_bounds = card.transform.aabb();
    let creates = match made {
        Made::Page(page) => {
            let size = command::default_size(&ItemKind::Page(page.clone()));
            let pos = document::beside(card_bounds, &[size]).first().copied();
            vec![document::page_create(document.board, page, pos, None, None)]
        }
        Made::Images { pages, left_out } => {
            if left_out > 0 {
                app.status = trf("Added the first {} pages of {}", &[&pages.len(), &document.file_name]);
            }
            page_image_creates(document.board, card_bounds, &document.file_name, pages)
        }
    };
    let is_page = matches!(creates.first().map(|create| &create.kind), Some(ItemKind::Page(_)));
    let mut ids = Vec::new();
    for create in creates {
        match app.dispatch(Command::ItemCreate(create)) {
            Ok(outcome) => ids.extend(outcome.items),
            Err(error) => app.status = format!("Could not import {}: {error}", document.file_name),
        }
    }
    if document.board == app.current && !ids.is_empty() {
        app.sel.items = ids.clone();
        app.sel.link = None;
    }
    if is_page {
        offer_split(app, ctx, document.board, ids, &document.file_name);
    }
}

fn page_image_creates(
    board: BoardId,
    card: fc_core::Aabb,
    file_name: &str,
    pages: Vec<(u32, ImportedAsset)>,
) -> Vec<ItemCreate> {
    let sizes: Vec<V2> = pages.iter().map(|(_, asset)| page_image_size(asset)).collect();
    let centers = document::beside(card, &sizes);
    let cards = pages.into_iter().zip(sizes).zip(centers);
    cards
        .map(|(((page, asset), size), center)| ItemCreate {
            board,
            kind: ItemKind::Media { asset: asset.id, media: MediaKind::Image },
            pos: Some(center),
            size: Some(size),
            name: Some(format!("{file_name} · page {page}")),
            wall: None,
            index: None,
        })
        .collect()
}

/// [`PAGE_IMAGE_WIDTH`] wide, as tall as the page's aspect (A4 when unknown).
fn page_image_size(asset: &ImportedAsset) -> V2 {
    let aspect = match asset.size {
        Some((width, height)) if width > 0 && height > 0 => height as f32 / width as f32,
        _ => std::f32::consts::SQRT_2,
    };
    v2(PAGE_IMAGE_WIDTH, PAGE_IMAGE_WIDTH * aspect)
}

/// Raises "Added <file> as a page" with "Split into cards", which converts `pages` on `board` into one note per
/// heading section.
pub(super) fn offer_split(app: &mut FrankApp, ctx: &egui::Context, board: BoardId, pages: Vec<Id>, name: &str) {
    if pages.is_empty() {
        return;
    }
    let message = match pages.len() {
        1 => format!("Added {name} as a page"),
        count => format!("Added {count} documents as pages"),
    };
    app.import_ui.documents.split_offer = Some((board, pages));
    toast::push(ctx, Toast::success(message).with_action("Split into cards", SPLIT_KEY));
}

/// The toast's "Split into cards": each offered page that is still a page becomes notes by its headings.
fn split_offered_pages(app: &mut FrankApp) {
    let Some((board, pages)) = app.import_ui.documents.split_offer.take() else { return };
    let mut cards = Vec::new();
    for page in pages {
        let is_page = doc_of(app, board).and_then(|doc| doc.item(page)).is_some_and(|item| {
            matches!(item.kind, ItemKind::Page(_))
        });
        if !is_page {
            continue;
        }
        let convert = ItemsConvert { board, items: vec![page], to: ConvertTarget::Notes, status_column: None };
        match app.dispatch(Command::Arrange(ArrangeCommand::Convert(convert))) {
            Ok(outcome) => cards.extend(outcome.items),
            Err(error) => app.status = trf("Could not split the page: {}", &[&error]),
        }
    }
    if board == app.current && !cards.is_empty() {
        app.status = trf("Split into {} cards", &[&cards.len()]);
        app.sel.items = cards;
        app.sel.link = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::Duration;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("fc-import-documents-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn app_in(dir: &Path) -> FrankApp {
        let mut app = FrankApp::new(Some(dir.join("project")));
        app.doc = fc_core::Document::default();
        app
    }

    /// Runs the import's `poll` the way the frame loop does until every copy and document worker has finished.
    fn wait(app: &mut FrankApp) {
        let ctx = egui::Context::default();
        for _ in 0..500 {
            super::super::poll(app, &ctx);
            if super::super::progress(app).is_none() && app.import_ui.documents.pending.is_empty() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("the import never finished");
    }

    fn kinds(app: &FrankApp) -> Vec<&'static str> {
        app.doc.items.iter().map(|item| item.kind.label()).collect()
    }

    #[test]
    fn a_dropped_markdown_file_becomes_a_page_and_the_toast_splits_it_into_cards() {
        let dir = temp_dir("drop");
        let notes = dir.join("story.md");
        std::fs::write(&notes, "# Story\nIntro\n## Act one\nFog\n## Act two\nBones").unwrap();
        let mut app = app_in(&dir);
        super::super::import_paths(&mut app, &[notes], V2::ZERO);
        wait(&mut app);
        let [page] = app.sel.items[..] else { panic!("one card: {:?}", kinds(&app)) };
        let item = app.doc.item(page).unwrap();
        assert!(matches!(&item.kind, ItemKind::Page(page) if page.title == "Story"), "{:?}", item.kind);
        assert!(app.import_ui.documents.split_offer.is_some(), "the toast offers the split");

        split_offered_pages(&mut app);
        assert_eq!(app.sel.items.len(), 3, "the intro and one card per act");
        assert!(app.doc.items.iter().all(|item| matches!(item.kind, ItemKind::Note { .. })));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_dropped_word_file_that_cant_be_read_lands_as_a_file_card_and_says_why() {
        let dir = temp_dir("broken");
        let broken = dir.join("pitch.docx");
        std::fs::write(&broken, b"not a zip").unwrap();
        let mut app = app_in(&dir);
        super::super::import_paths(&mut app, &[broken], V2::ZERO);
        wait(&mut app);
        assert_eq!(kinds(&app), ["File"]);
        assert!(app.status.contains("added as a file, not a page"), "{}", app.status);
        assert!(app.import_ui.documents.split_offer.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_markdown_file_card_imports_as_a_page_right_of_the_card() {
        let dir = temp_dir("card");
        let notes = dir.join("attic.md");
        std::fs::write(&notes, "Notes about the attic").unwrap();
        let mut app = app_in(&dir);
        // A file dropped on a placeholder stays a file: that is the card the menu imports from.
        let placeholder = ItemCreate {
            board: app.current,
            kind: ItemKind::File(Default::default()),
            pos: Some(V2::ZERO),
            size: None,
            name: None,
            wall: None,
            index: None,
        };
        let card = app.dispatch(Command::ItemCreate(placeholder)).unwrap().items[0];
        super::super::import_paths(&mut app, &[notes], V2::ZERO);
        wait(&mut app);
        assert_eq!(kinds(&app), ["File"], "the placeholder took the file");

        import_text(&mut app, card);
        wait(&mut app);
        let [page] = app.sel.items[..] else { panic!("one page: {:?}", kinds(&app)) };
        let card_bounds = app.doc.item(card).unwrap().transform.aabb();
        let page_bounds = app.doc.item(page).unwrap().transform.aabb();
        assert!(page_bounds.min.x > card_bounds.max.x, "the page is right of the card");
        assert_eq!(page_bounds.min.y, card_bounds.min.y);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

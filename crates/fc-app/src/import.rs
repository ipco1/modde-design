//! Getting files onto the board and out again: OS drag & drop (one or many files), clipboard paste, file pickers,
//! a video frame grabbed as an image, and "Save a copy" of a card's file.
//!
//! Every import ends in [`import_paths`] / [`import_sources`]. A worker thread copies the files into
//! `<project>/assets/` (file I/O through `fc_core::assets`), because hashing and copying a big video takes seconds
//! and must not freeze the UI. When the copy is done, [`poll`] places one card per file with `Command::ItemCreate`
//! (`kinds::file::imported_card` picks it: media, audio or file card), in a grid around the drop point (or stacked
//! into the wall under it), and selects the new cards. One file dropped on an empty file card fills it instead
//! (DR5.7.3), and "Choose file…" / "Choose cover…" put one file into a file or audio card; both go through
//! `kinds::file::fill_command`. Cards are never added to the model directly (MCP parity; the MCP twin is
//! `file_import`).
//!
//! A file that can't be copied (unreadable, too large) raises an error toast with Retry (E-03); Retry copies the
//! files that failed again, to the same board, point or wall.
//!
//! Settings › Media › Images on import "Shrink large images" (`prefs.rs` `image_import`) scales a photo longer than
//! [`SHRINK_MAX_SIDE`] down before the copy, on the same worker.
//!
//! Grabbing a frame (DR5.8.3) runs ffmpeg on a worker too, then places the image with `video::frame_create` and
//! links it from the video, like MCP `video_frame_grab`.
//!
//! A dropped Word or Markdown file becomes a formatted page instead of a file card, read on the same worker, and a
//! document card offers its text as a page or a PDF's pages as images ([`documents`], MCP `document_import`).
//!
//! A link or an image dragged in from a browser arrives as a web address, not a file ([`web_drops`]; MCP `url_add`
//! and `media_import` `url`). A pasted picture is encoded as a PNG on the copy worker, and the clipboard itself is
//! read on a worker too, so a paste never waits on the frame loop. While files copy, the board shows a skeleton card
//! for each at the drop point ([`paint_placeholders`]). The image menu's "Remove background" cuts a picture's plain
//! background on a worker ([`cutout`], MCP `image_remove_background`).

pub mod cutout;
pub mod documents;
pub mod web_drops;

use crate::app::FrankApp;
use crate::canvas::camera::Camera;
use crate::canvas::paint as canvas_paint;
use crate::icons::{self, Icon};
use crate::theme;
use crate::toast::{self, Toast};
use eframe::egui::{self, CornerRadius, Pos2, Rect, Stroke, vec2};
use fc_core::assets::{self, AssetError, Imported, ImportedAsset};
use fc_core::kinds::{self, file::imported_card};
use fc_core::wall::{self, insertion_index};
use fc_core::{AssetId, BoardId, Command, Id, ItemKind, MediaKind, V2, command, project, v2, video};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

/// Width of a new media card, in world units.
pub const CARD_W: f32 = 280.0;
/// Gap between cards when several files land at once.
pub const GRID_GAP: f32 = 16.0;
/// How often the frame loop wakes up while files copy: to move the progress line and to place the finished cards.
const PROGRESS_REPAINT: Duration = Duration::from_millis(100);
/// Names the Retry action of the upload error toast (`toast::take_clicked`).
const RETRY_KEY: &str = "import-retry";
/// The drop overlay's pill: padding, icon, gap and height, on the 4 px grid.
const PILL_PADDING: f32 = 16.0;
const PILL_ICON_SIZE: f32 = 20.0;
const PILL_GAP: f32 = 8.0;
const PILL_HEIGHT: f32 = 40.0;
/// Inset of the dashed drop outline from the canvas edge, and its corner radius.
const DROP_OUTLINE_INSET: f32 = 12.0;
const DROP_OUTLINE_RADIUS: f32 = 12.0;
/// Most skeleton cards one import draws at its drop point. A bigger import draws these and counts the rest.
const MAX_PLACEHOLDERS: usize = 24;
/// A skeleton card is [`CARD_W`] wide and this share of it tall: the shape an image card takes before its size is
/// known.
const PLACEHOLDER_ASPECT: f32 = 0.75;
/// The check mark on a skeleton card whose file is copied (world units), and the narrowest card (screen points) that
/// has room for it.
const PLACEHOLDER_CHECK_SIZE: f32 = 20.0;
const PLACEHOLDER_MIN_CHECK_WIDTH: f32 = 40.0;
/// Gap between the last row of skeleton cards and the "+ N more" label under it (screen points).
const PLACEHOLDER_LABEL_GAP: f32 = 8.0;
/// Clipboard reads running at once. A paste starts one and it ends in a moment, so this only bounds a clipboard
/// owner that never answers; past it, a text paste goes in without looking for a picture.
const MAX_PASTE_READS: usize = 4;

/// Longest side a photo keeps under "Shrink large images" (pixels).
// ponytail: 4096 px is my call: sharp on a 4K screen, a fraction of a 50 MP photo's memory.
pub const SHRINK_MAX_SIDE: u32 = 4096;
/// JPEG quality of a shrunk JPEG photo.
const SHRINK_JPEG_QUALITY: u8 = 90;

/// Extensions offered by the file picker (lower case; upper case is added for case-sensitive portals).
const MEDIA_EXTS: [&str; 10] = ["png", "jpg", "jpeg", "webp", "gif", "mp4", "mov", "webm", "mkv", "m4v"];
/// Extensions offered by "Add sound…".
const AUDIO_EXTS: [&str; 9] = ["mp3", "wav", "ogg", "opus", "flac", "m4a", "aac", "aif", "aiff"];
/// Documents the picker offers: Word and Markdown become pages, a PDF a file card (`documents`).
const DOCUMENT_EXTS: [&str; 4] = ["pdf", "docx", "md", "markdown"];
/// Extensions offered by "Choose cover…".
const IMAGE_EXTS: [&str; 5] = ["png", "jpg", "jpeg", "webp", "gif"];

#[derive(Default)]
pub struct ImportState {
    /// Files and web addresses currently hovering over the window (for the drop overlay).
    pub hovering: usize,
    /// How many of those are web addresses (a link or an image dragged from a browser), and how many of the
    /// addresses end in an image extension.
    pub hovering_links: usize,
    pub hovering_images: usize,
    /// Imports whose files are still copying, oldest first.
    pending: Vec<PendingImport>,
    /// Text pastes waiting to hear whether the clipboard holds a picture too.
    pending_pastes: Vec<PendingPaste>,
    /// Video frames ffmpeg is still grabbing.
    pending_frames: Vec<PendingFrame>,
    /// "Save a copy" copies still writing.
    pending_exports: Vec<JoinHandle<Result<PathBuf, String>>>,
    /// The files the last import couldn't copy, for the error toast's Retry. A newer failure replaces them.
    retry: Option<RetryImport>,
    /// Documents read into pages or page images, and the "Split into cards" offer.
    documents: documents::DocumentsState,
    /// Pictures whose plain background is being cut out (the image menu's "Remove background").
    cutouts: cutout::CutoutState,
}

/// Files to copy again, and where their cards go.
struct RetryImport {
    target: Target,
    sources: Vec<Source>,
}

/// A pasted text whose clipboard is being read for a picture on a worker (browsers put both on the clipboard, and
/// the picture is what a mood board wants). The worker answers with the picture as PNG bytes, or `None`.
struct PendingPaste {
    board: BoardId,
    at: V2,
    text: String,
    worker: JoinHandle<Option<Vec<u8>>>,
}

/// A frame of `video` being grabbed on a worker (ffmpeg, then the copy into `assets/`).
struct PendingFrame {
    board: BoardId,
    video: Id,
    at_ms: u64,
    worker: JoinHandle<Result<ImportedAsset, String>>,
}

/// Where the cards of one import go, decided when the files were dropped.
#[derive(Clone, Copy)]
struct Target {
    board: BoardId,
    at: V2,
    wall: Option<Id>,
    first_index: Option<usize>,
    /// A card the one file goes into instead of a new card: an empty file card under the drop point, or the card
    /// "Choose file…" / "Choose cover…" was picked for.
    fill: Option<Id>,
}

/// One drop, paste or pick whose files a worker thread is copying into the project.
struct PendingImport {
    target: Target,
    /// Inputs the caller rejected before the copy; they count in the status line.
    pre_skipped: usize,
    total: usize,
    /// Files the worker has finished, for the progress line.
    copied: Arc<AtomicUsize>,
    worker: JoinHandle<CopyResult>,
}

/// What a worker copied: the new assets and pages in drop order, and what it skipped or couldn't copy.
#[derive(Default)]
struct CopyResult {
    imported: Vec<Copied>,
    /// Inputs that aren't files (folders).
    skipped: usize,
    /// The files that couldn't be copied, kept for Retry.
    failed: Vec<FailedCopy>,
    /// Documents that couldn't be read as pages and were copied as file cards instead, with why.
    unread_documents: Vec<String>,
}

/// One dropped file, ready for its card: an asset in `assets/`, or the page a Word or Markdown file made.
enum Copied {
    Asset(Imported),
    Page(fc_core::kinds::Page),
}

/// A file the worker couldn't copy, and why.
struct FailedCopy {
    source: Source,
    reason: String,
}

/// One thing to import: a file on disk, in-memory bytes (drops without a path) or a pasted picture's pixels.
pub enum Source {
    Path(PathBuf),
    Bytes { bytes: Vec<u8>, ext: String, name: String },
    /// A picture pasted from the clipboard. The copy worker encodes its PNG, because a screenshot takes a few hundred
    /// milliseconds to encode and the frame loop must not wait for that.
    Picture { image: std::sync::Arc<egui::ColorImage>, name: String },
}

/// Imports files dropped on the window this frame and places them where they were dropped
/// (into a wall if dropped on one). Also handles Ctrl/Cmd+V of images and of copied files. A link or an image dragged
/// in from a browser comes as a web address and goes to [`web_drops::drop_addresses`].
// ponytail: a browser's drag reaches egui only through the patched winit (`ipco1/winit`, see the root Cargo.toml; X11, XWayland and
// Windows): winit 0.30 refuses every drag that isn't a file. On macOS, and on native Wayland (opt-in with
// FRANKENCANVAS_WAYLAND=1, where winit has no drops at all), the way in is the clipboard: Ctrl+V of a copied link
// makes its card (`web::add_url`) and of a copied image an image card ([`handle_paste`]). Drop the patch when eframe
// moves to a winit with a data transfer API.
pub fn handle_os_drops(app: &mut FrankApp, ctx: &egui::Context) {
    let (hovering, hovering_links, hovering_images, dropped, pointer) = ctx.input(|i| {
        let addresses = || {
            i.raw.hovered_files.iter().filter_map(|file| web_drops::web_address_text(file.path.as_deref()?))
        };
        let images = addresses().filter(|address| fc_core::kinds::bookmark::is_image_url(address)).count();
        (i.raw.hovered_files.len(), addresses().count(), images, i.raw.dropped_files.clone(), i.pointer.latest_pos())
    });
    app.import_ui.hovering = hovering;
    app.import_ui.hovering_links = hovering_links;
    app.import_ui.hovering_images = hovering_images;

    if !dropped.is_empty() {
        let at = drop_point(app, pointer);
        let mut sources = Vec::new();
        let mut addresses = Vec::new();
        let mut skipped = 0;
        for file in &dropped {
            if let Some(address) = web_drops::web_address(file.path()) {
                addresses.push(address.to_owned());
            } else if let Some(source) = dropped_source(file) {
                sources.push(source);
            } else {
                skipped += 1;
            }
        }
        if !addresses.is_empty() {
            web_drops::drop_addresses(app, &addresses, at);
        }
        if !sources.is_empty() || skipped > 0 {
            import_sources(app, sources, at, skipped);
        }
    }

    handle_paste(app, ctx, pointer);
}

/// What to copy for a dropped file: its path, or its bytes when the drop has no usable path (a sandboxed drop, the
/// web). `None` for a folder or a file that can't be read.
fn dropped_source(file: &egui::DroppedFileHandle) -> Option<Source> {
    let path = file.path();
    if path.is_file() {
        return Some(Source::Path(path.to_path_buf()));
    }
    let bytes = file.bytes().ok()?;
    let name = path.file_name().map_or_else(|| "Dropped file".to_owned(), |n| n.to_string_lossy().into_owned());
    let ext = path.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
    Some(Source::Bytes { bytes, ext, name })
}

/// The one upload picker (toolbar Upload, the canvas menu's "Upload…"): any files, multi-select, imported at
/// world point `at`. Each file becomes the card its type asks for (image, GIF, video, sound or file card,
/// `kinds::file::imported_card`); the filters only narrow what the picker shows.
pub fn open_upload_dialog(app: &mut FrankApp, at: V2) {
    // ponytail: blocking dialog; the frame loop stalls while it is open. Move to rfd::AsyncFileDialog if it bothers.
    let picked = rfd::FileDialog::new()
        .set_title("Upload files")
        .add_filter("All files", &["*"])
        .add_filter("Images, GIFs and videos", &with_upper(&MEDIA_EXTS))
        .add_filter("Documents", &with_upper(&DOCUMENT_EXTS))
        .add_filter("Sound", &with_upper(&AUDIO_EXTS))
        .pick_files();
    if let Some(paths) = picked {
        import_paths(app, &paths, at);
    }
}

/// Opens the system file picker for sound files and imports them at world point `at` as audio cards (DR5.9).
pub fn open_sound_dialog(app: &mut FrankApp, at: V2) {
    let dialog = rfd::FileDialog::new().set_title("Add sounds").add_filter("Sound", &with_upper(&AUDIO_EXTS));
    // ponytail: blocking dialog, like `open_upload_dialog`.
    if let Some(paths) = dialog.pick_files() {
        import_paths(app, &paths, at);
    }
}

/// Opens the system file picker for one file and puts it in `card`: any file in a file card (filling a placeholder,
/// DR5.7.3, or replacing its file), a sound in an audio card.
pub fn choose_file_for(app: &mut FrankApp, card: Id) {
    let Some(found) = app.doc.item(card) else { return };
    let at = found.transform.pos;
    let dialog = rfd::FileDialog::new().set_title("Choose a file");
    let dialog = match found.kind {
        ItemKind::Audio(_) => dialog.add_filter("Sound", &with_upper(&AUDIO_EXTS)),
        _ => dialog,
    };
    // ponytail: blocking dialog, like `open_upload_dialog`.
    let Some(path) = dialog.pick_file() else { return };
    start_import(app, vec![Source::Path(path)], at, 0, Some(card));
}

/// Opens the system file picker for one image and makes it the cover of audio card `audio` (DR5.9).
pub fn choose_cover_for(app: &mut FrankApp, audio: Id) {
    let Some(found) = app.doc.item(audio) else { return };
    let at = found.transform.pos;
    let dialog = rfd::FileDialog::new().set_title("Choose a cover").add_filter("Image", &with_upper(&IMAGE_EXTS));
    // ponytail: blocking dialog, like `open_upload_dialog`.
    let Some(path) = dialog.pick_file() else { return };
    start_import(app, vec![Source::Path(path)], at, 0, Some(audio));
}

/// `exts` in lower and upper case, for pickers on case-sensitive portals.
fn with_upper(exts: &[&str]) -> Vec<String> {
    let lower = exts.iter().map(|ext| (*ext).to_owned());
    let upper = exts.iter().map(|ext| ext.to_uppercase());
    lower.chain(upper).collect()
}

/// The toolbar's Upload button: [`open_upload_dialog`] at the center of the canvas.
pub fn open_file_dialog(app: &mut FrankApp) {
    let at = canvas_center(app);
    open_upload_dialog(app, at);
}

/// Imports `paths` at world point `at` (into the wall under `at`, if any). See [`import_sources`].
pub fn import_paths(app: &mut FrankApp, paths: &[PathBuf], at: V2) {
    import_sources(app, paths.iter().cloned().map(Source::Path).collect(), at, 0);
}

/// Starts copying `sources` into the project on a worker thread. The cards land at world point `at`, or in the wall
/// under it, when [`poll`] sees the copy finish. `pre_skipped` counts inputs the caller already rejected; they show
/// up in the status line.
pub fn import_sources(app: &mut FrankApp, sources: Vec<Source>, at: V2, pre_skipped: usize) {
    let placeholder = if sources.len() == 1 { placeholder_at(app, at) } else { None };
    start_import(app, sources, at, pre_skipped, placeholder);
}

/// The empty file card under world point `at`, if any (topmost first).
fn placeholder_at(app: &FrankApp, at: V2) -> Option<Id> {
    let time = app.time;
    let doc = &app.doc;
    let is_empty_file = |kind: &ItemKind| matches!(kind, ItemKind::File(attachment) if attachment.is_placeholder());
    let under = doc.items.iter().rev().find(|item| doc.transform_at(item, time).aabb().contains(at))?;
    if is_empty_file(&under.kind) { Some(under.id) } else { None }
}

fn start_import(app: &mut FrankApp, sources: Vec<Source>, at: V2, pre_skipped: usize, fill: Option<Id>) {
    // Read-only queries, made now on the board the files were dropped on: the user may open another board while
    // the files copy. The cards themselves are created by `ItemCreate` in `place_cards`.
    let wall = wall::wall_at(&app.doc, at, None);
    let first_index = wall.map(|wall_id| insertion_index(&app.doc, wall_id, at));
    let target = Target { board: app.current, at, wall, first_index, fill };
    start_copy(app, sources, target, pre_skipped);
}

/// Starts the worker that copies `sources` into the project; [`poll`] places the cards at `target`.
fn start_copy(app: &mut FrankApp, sources: Vec<Source>, target: Target, pre_skipped: usize) {
    if let Some(error) = crate::present::local_edit_refusal(app, Some(target.board)) {
        app.status = error.to_string();
        return;
    }
    let assets_dir = project::assets_dir(&app.root);
    let image_import = crate::prefs::get().image_import;
    // A file going into a card stays a file; a dropped document becomes a page only as a new card.
    let reads_documents = target.fill.is_none();
    let total = sources.len();
    let copied = Arc::new(AtomicUsize::new(0));
    let worker_copied = Arc::clone(&copied);
    let spawned = std::thread::Builder::new().name("fc-import".to_owned()).spawn(move || {
        let options = CopyOptions { image_import, reads_documents };
        copy_into_project(&assets_dir, sources, options, &worker_copied)
    });
    let worker = match spawned {
        Ok(worker) => worker,
        Err(error) => {
            app.status = format!("Could not start the import: {error}");
            return;
        }
    };
    app.import_ui.pending.push(PendingImport { target, pre_skipped, total, copied, worker });
}

/// The error toast's Retry: copies the files that failed last time again, to the same place.
fn retry_failed(app: &mut FrankApp) {
    let Some(retry) = app.import_ui.retry.take() else { return };
    start_copy(app, retry.sources, retry.target, 0);
}

/// Places the cards of every import whose copy finished. While other imports are still copying, it keeps the frame
/// loop waking up, so the progress line moves and the cards land without waiting for input.
pub fn poll(app: &mut FrankApp, ctx: &egui::Context) {
    poll_frames(app, ctx);
    poll_exports(app, ctx);
    poll_pastes(app, ctx);
    cutout::poll(app, ctx);
    documents::poll(app, ctx);
    if toast::take_clicked(ctx, RETRY_KEY) {
        retry_failed(app);
    }
    if app.import_ui.pending.is_empty() {
        return;
    }
    let pending = std::mem::take(&mut app.import_ui.pending);
    let (finished, copying): (Vec<PendingImport>, Vec<PendingImport>) =
        pending.into_iter().partition(|import| import.worker.is_finished());
    app.import_ui.pending = copying;
    for import in finished {
        place_cards(app, ctx, import);
    }
    if !app.import_ui.pending.is_empty() {
        ctx.request_repaint_after(PROGRESS_REPAINT);
    }
}

/// "3 of 30 files" while files are copying (for the hint line), else `None`.
pub fn progress(app: &FrankApp) -> Option<String> {
    let pending = &app.import_ui.pending;
    if pending.is_empty() {
        return None;
    }
    let total: usize = pending.iter().map(|import| import.total).sum();
    let copied: usize = pending.iter().map(|import| import.copied.load(Ordering::Relaxed)).sum();
    let noun = if total == 1 { "file" } else { "files" };
    Some(format!("{copied} of {total} {noun}"))
}

/// How the copy worker treats what it copies.
struct CopyOptions {
    image_import: crate::prefs::ImageImport,
    /// Whether a Word or Markdown file becomes a page (a new card) instead of a file.
    reads_documents: bool,
}

/// Copies each source into the project's assets folder, counting finished files in `copied`. Runs on a worker.
fn copy_into_project(
    assets_dir: &Path,
    sources: Vec<Source>,
    options: CopyOptions,
    copied: &AtomicUsize,
) -> CopyResult {
    let mut result = CopyResult::default();
    for source in sources {
        let source = match encode_pasted_picture(source) {
            Ok(source) => source,
            Err(failed) => {
                result.failed.push(failed);
                copied.fetch_add(1, Ordering::Relaxed);
                continue;
            }
        };
        let page = if options.reads_documents { documents::dropped_page(&source) } else { None };
        match page {
            Some(Ok(page)) => {
                result.imported.push(Copied::Page(page));
                copied.fetch_add(1, Ordering::Relaxed);
                continue;
            }
            Some(Err(reason)) => result.unread_documents.push(reason),
            None => {}
        }
        let shrunk = match options.image_import {
            crate::prefs::ImageImport::KeepOriginal => None,
            crate::prefs::ImageImport::ShrinkLarge => shrink_large_photo(&source),
        };
        let imported = match (&shrunk, &source) {
            (Some(photo), _) => assets::import_any_bytes(assets_dir, &photo.bytes, &photo.name),
            (None, Source::Path(path)) => assets::import_any_file(assets_dir, path),
            (None, Source::Bytes { bytes, ext, name }) => import_any_bytes(assets_dir, bytes, ext, name),
            // A picture is encoded before it gets here (`encode_pasted_picture`).
            (None, Source::Picture { .. }) => Err(AssetError::Unsupported("a picture that was not encoded".to_owned())),
        };
        match imported {
            Ok(asset) => result.imported.push(Copied::Asset(asset)),
            Err(AssetError::Unsupported(_)) => result.skipped += 1,
            Err(error @ (AssetError::Io(_) | AssetError::TooLarge { .. })) => {
                result.failed.push(FailedCopy { source, reason: error.to_string() });
            }
        }
        copied.fetch_add(1, Ordering::Relaxed);
    }
    result
}

/// A pasted picture as PNG bytes, encoded here on the worker; every other source as it is.
fn encode_pasted_picture(source: Source) -> Result<Source, FailedCopy> {
    let Source::Picture { image, name } = source else { return Ok(source) };
    match color_image_png(&image) {
        Some(bytes) => Ok(Source::Bytes { bytes, ext: "png".to_owned(), name }),
        None => Err(FailedCopy {
            source: Source::Picture { image, name },
            reason: "the picture could not be encoded".to_owned(),
        }),
    }
}

/// A photo scaled down to [`SHRINK_MAX_SIDE`], with the name it is imported under.
struct ShrunkPhoto {
    bytes: Vec<u8>,
    name: String,
}

/// `source` scaled down when it is a PNG, JPEG or WebP photo longer than [`SHRINK_MAX_SIDE`]: a JPEG stays a JPEG,
/// the others become PNG. `None` keeps the file as it is (GIFs and SVGs, small or unreadable pictures, other files).
fn shrink_large_photo(source: &Source) -> Option<ShrunkPhoto> {
    let (bytes, name) = match source {
        Source::Path(path) => {
            let name = path.file_name()?.to_string_lossy().into_owned();
            // The header alone says whether the photo is large, so small files are never read whole here.
            let (width, height) = image::image_dimensions(path).ok()?;
            if width.max(height) <= SHRINK_MAX_SIDE {
                return None;
            }
            (std::fs::read(path).ok()?, name)
        }
        Source::Bytes { bytes, ext, name } => (bytes.clone(), with_extension(name, ext)),
        // A picture is encoded to bytes before it gets here (`encode_pasted_picture`).
        Source::Picture { .. } => return None,
    };
    let format = image::guess_format(&bytes).ok()?;
    let is_photo = matches!(format, image::ImageFormat::Png | image::ImageFormat::Jpeg | image::ImageFormat::WebP);
    if !is_photo {
        return None;
    }
    let picture = image::load_from_memory_with_format(&bytes, format).ok()?;
    if picture.width().max(picture.height()) <= SHRINK_MAX_SIDE {
        return None;
    }
    let smaller = picture.resize(SHRINK_MAX_SIDE, SHRINK_MAX_SIDE, image::imageops::FilterType::Lanczos3);
    let stem = Path::new(&name).file_stem().map(|stem| stem.to_string_lossy().into_owned());
    let stem = stem.unwrap_or_else(|| "image".to_owned());
    let mut encoded = Vec::new();
    if format == image::ImageFormat::Jpeg {
        let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut encoded, SHRINK_JPEG_QUALITY);
        smaller.to_rgb8().write_with_encoder(encoder).ok()?;
        return Some(ShrunkPhoto { bytes: encoded, name: format!("{stem}.jpg") });
    }
    smaller.write_to(&mut std::io::Cursor::new(&mut encoded), image::ImageFormat::Png).ok()?;
    Some(ShrunkPhoto { bytes: encoded, name: format!("{stem}.png") })
}

/// `name` with `.ext` added when it has no extension and `ext` isn't empty.
fn with_extension(name: &str, ext: &str) -> String {
    if Path::new(name).extension().is_some() || ext.is_empty() {
        return name.to_owned();
    }
    format!("{name}.{ext}")
}

/// [`assets::import_any_bytes`] with an extension hint for media bytes that have no name extension (a paste).
fn import_any_bytes(assets_dir: &Path, bytes: &[u8], ext: &str, name: &str) -> Result<Imported, AssetError> {
    assets::import_any_bytes(assets_dir, bytes, &with_extension(name, ext))
}

/// Creates one card per copied file, in a grid around the drop point or stacked into the wall, and selects the new
/// cards if their board is still the one on screen. A single file dropped on an empty file card fills it. Files
/// that couldn't be copied raise the error toast with Retry.
fn place_cards(app: &mut FrankApp, ctx: &egui::Context, import: PendingImport) {
    let Ok(copy) = import.worker.join() else {
        app.status = "Import failed: the copy thread crashed".to_owned();
        toast::push(ctx, Toast::error("Could not upload the files"));
        return;
    };
    let target = import.target;
    let mut failed: Vec<String> =
        copy.failed.iter().map(|file| format!("{}: {}", source_name(&file.source), file.reason)).collect();
    report_failed_copies(app, ctx, target, copy.failed);
    if let (Some(card), [Copied::Asset(imported)]) = (target.fill, copy.imported.as_slice()) {
        fill_card(app, target.board, card, imported);
        return;
    }
    let cards: Vec<(ItemKind, String)> = copy.imported.iter().map(copied_card).collect();
    let sizes: Vec<V2> =
        copy.imported.iter().zip(&cards).map(|(copied, (kind, _))| card_size(app, copied, kind)).collect();
    let centers = grid_centers(&sizes, target.at, CARD_W, GRID_GAP);
    let mut ids = Vec::with_capacity(cards.len());
    let mut pages = Vec::new();
    for (offset, (((kind, name), size), center)) in cards.into_iter().zip(sizes).zip(centers).enumerate() {
        let is_page = matches!(kind, ItemKind::Page(_));
        let create = Command::ItemCreate(command::ItemCreate {
            board: target.board,
            kind,
            pos: Some(center),
            size: Some(size),
            name: Some(name.clone()),
            wall: target.wall,
            index: target.first_index.map(|first| first + offset),
        });
        match app.dispatch(create) {
            Ok(outcome) if is_page => {
                pages.extend(outcome.items.iter().copied());
                ids.extend(outcome.items);
            }
            Ok(outcome) => ids.extend(outcome.items),
            Err(error) => failed.push(format!("{name}: {error}")),
        }
    }
    let added = ids.len();
    let is_board_on_screen = target.board == app.current;
    if is_board_on_screen && added > 0 {
        app.sel.items = ids;
        app.sel.link = None;
    }
    let first_page = pages.first().and_then(|page| doc_of(app, target.board)?.item(*page));
    let page_name = first_page.map(|item| item.name.clone()).unwrap_or_default();
    documents::offer_split(app, ctx, target.board, pages, &page_name);
    let wall_name = target.wall.filter(|_| is_board_on_screen).and_then(|wall_id| wall_title(app, wall_id));
    app.status = status_line(added, copy.skipped + import.pre_skipped, &failed, wall_name);
    // A document that couldn't be read as a page still landed, as a file card; the line says why.
    if let Some(reason) = copy.unread_documents.first() {
        app.status.push_str(&format!(" · added as a file, not a page ({reason})"));
    }
}

/// The card a copied file makes: its media, audio or file card, or the page of a Word or Markdown file.
fn copied_card(copied: &Copied) -> (ItemKind, String) {
    match copied {
        Copied::Asset(imported) => imported_card(imported),
        Copied::Page(page) => (ItemKind::Page(page.clone()), page.title.clone()),
    }
}

/// Keeps the files that couldn't be copied for Retry and raises the error toast (E-03): "Could not upload
/// photo.png", or the count when several failed. The status line keeps each file's reason.
fn report_failed_copies(app: &mut FrankApp, ctx: &egui::Context, target: Target, failed: Vec<FailedCopy>) {
    let message = match failed.as_slice() {
        [] => return,
        [only] => format!("Could not upload {}", source_name(&only.source)),
        several => format!("Could not upload {} files", several.len()),
    };
    let sources = failed.into_iter().map(|file| file.source).collect();
    app.import_ui.retry = Some(RetryImport { target, sources });
    toast::push(ctx, Toast::error(message).with_action("Retry", RETRY_KEY));
}

/// Puts an imported file in `card` (a file card, or an audio card's sound or cover) and selects it.
fn fill_card(app: &mut FrankApp, board: BoardId, card: Id, imported: &Imported) {
    let (file_name, size_bytes) = match imported {
        Imported::Media(asset) => {
            // The asset file was just written, so this is a cheap stat.
            let path = assets::asset_path(&project::assets_dir(&app.root), &asset.id);
            (asset.original_name.clone(), std::fs::metadata(path).map_or(0, |meta| meta.len()))
        }
        Imported::File(file) => (file.file_name.clone(), file.size_bytes),
    };
    let Some(found) = doc_of(app, board).and_then(|doc| doc.item(card)) else { return };
    let fill = match kinds::file::fill_command(board, found, imported, size_bytes) {
        Ok(fill) => fill,
        Err(error) => {
            app.status = format!("Could not add {file_name}: {error}");
            return;
        }
    };
    if app.dispatch(fill).is_ok() {
        if board == app.current {
            app.sel.set(card);
        }
        app.status = format!("Added {file_name}");
    }
}

// ---------------------------------------------------------------------------------------------
// Video frames and copies out

/// Starts grabbing the frame of `video` (on the board on screen) at `at_ms`. The image lands next to the video,
/// linked from it, when [`poll`] sees ffmpeg finish.
pub fn grab_video_frame(app: &mut FrankApp, video: Id, at_ms: u64) {
    if let Some(error) = crate::present::local_edit_refusal(app, None) {
        app.status = error.to_string();
        return;
    }
    let Some(ItemKind::Media { asset, media: MediaKind::Video }) = app.doc.item(video).map(|item| &item.kind) else {
        return;
    };
    let assets_dir = project::assets_dir(&app.root);
    let path = assets::asset_path(&assets_dir, asset);
    let spawned = std::thread::Builder::new().name("fc-frame-grab".to_owned()).spawn(move || {
        let png = crate::media::video::frame_png(&path, at_ms)?;
        assets::import_bytes(&assets_dir, &png, "png", "frame.png").map_err(|error| error.to_string())
    });
    match spawned {
        Ok(worker) => {
            app.import_ui.pending_frames.push(PendingFrame { board: app.current, video, at_ms, worker });
            app.status = format!("Grabbing the frame at {}…", video::timecode(at_ms));
        }
        Err(error) => app.status = format!("Could not grab the frame: {error}"),
    }
}

/// Places the grabbed frames whose worker finished: the image next to its video, a link from the video to it.
fn poll_frames(app: &mut FrankApp, ctx: &egui::Context) {
    if app.import_ui.pending_frames.is_empty() {
        return;
    }
    let pending = std::mem::take(&mut app.import_ui.pending_frames);
    let (finished, grabbing): (Vec<PendingFrame>, Vec<PendingFrame>) =
        pending.into_iter().partition(|frame| frame.worker.is_finished());
    app.import_ui.pending_frames = grabbing;
    for frame in finished {
        place_frame(app, frame);
    }
    if !app.import_ui.pending_frames.is_empty() {
        ctx.request_repaint_after(PROGRESS_REPAINT);
    }
}

fn place_frame(app: &mut FrankApp, frame: PendingFrame) {
    let asset = match frame.worker.join() {
        Ok(Ok(asset)) => asset,
        Ok(Err(error)) => {
            app.status = format!("Could not grab the frame: {error}");
            return;
        }
        Err(_) => {
            app.status = "Could not grab the frame: the worker crashed".to_owned();
            return;
        }
    };
    // The frame goes on the video's board, which may not be the one on screen any more.
    let Some(doc) = doc_of(app, frame.board) else { return };
    let create = match video::frame_create(doc, frame.board, frame.video, asset.id, asset.size, frame.at_ms) {
        Ok(create) => create,
        Err(error) => {
            app.status = format!("Could not place the frame: {error}");
            return;
        }
    };
    let Ok(created) = app.dispatch(Command::ItemCreate(create)) else { return };
    let Some(&image) = created.items.first() else { return };
    let origin = doc_of(app, frame.board).and_then(|doc| video::frame_origin(doc, frame.board, frame.video, image));
    // A failed link leaves the frame on the board; the status line says why.
    if app.dispatch(Command::LinkCreate(video::frame_link(frame.board, frame.video, image))).is_ok() {
        app.status = format!("Grabbed the frame at {}", video::timecode(frame.at_ms));
    }
    if let Some(origin) = origin
        && let Err(error) = app.dispatch(Command::ItemUpdate(origin))
    {
        app.status = format!("Grabbed the frame, but not where it came from: {error}");
    }
    if frame.board == app.current {
        app.sel.set(image);
    }
}

/// A board's document: `app.doc` for the board on screen (its copy in `ws` is stale while it is open).
fn doc_of(app: &FrankApp, board: BoardId) -> Option<&fc_core::Document> {
    if board == app.current {
        return Some(&app.doc);
    }
    app.ws.board(board).map(|found| &found.doc)
}

/// Opens `asset` in the app the system uses for its type (a PDF viewer, a spreadsheet), on a worker that waits for
/// the opener to exit.
// ponytail: the system app shows the asset's hash name; "Save a copy…" gives the file its own name.
pub fn open_in_system(app: &mut FrankApp, asset: &AssetId) {
    let path = assets::asset_path(&project::assets_dir(&app.root), asset);
    let spawned = std::thread::Builder::new().name("fc-open-file".to_owned()).spawn(move || {
        let opened = system_opener(&path).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
        // Nobody waits for the result: a missing opener means the file just doesn't open.
        drop(opened);
    });
    if let Err(error) = spawned {
        app.status = format!("Could not open the file: {error}");
    }
}

/// The command that opens a file with the system's default app.
fn system_opener(path: &Path) -> std::process::Command {
    if cfg!(target_os = "macos") {
        let mut open = std::process::Command::new("open");
        open.arg(path);
        return open;
    }
    if cfg!(windows) {
        let mut start = std::process::Command::new("cmd");
        start.args(["/C", "start", ""]).arg(path);
        return start;
    }
    let mut xdg_open = std::process::Command::new("xdg-open");
    xdg_open.arg(path);
    xdg_open
}

/// Asks where to save a copy of `asset` (offering `file_name`) and copies it there on a worker.
pub fn save_copy(app: &mut FrankApp, asset: &AssetId, file_name: &str) {
    let source = assets::asset_path(&project::assets_dir(&app.root), asset);
    // ponytail: blocking dialog, like `open_upload_dialog`.
    let Some(target) = rfd::FileDialog::new().set_title("Save a copy").set_file_name(file_name).save_file() else {
        return;
    };
    let spawned = std::thread::Builder::new().name("fc-save-copy".to_owned()).spawn(move || {
        std::fs::copy(&source, &target).map_err(|error| format!("{}: {error}", target.display()))?;
        Ok(target)
    });
    match spawned {
        Ok(worker) => app.import_ui.pending_exports.push(worker),
        Err(error) => app.status = format!("Could not save the copy: {error}"),
    }
}

fn poll_exports(app: &mut FrankApp, ctx: &egui::Context) {
    if app.import_ui.pending_exports.is_empty() {
        return;
    }
    let pending = std::mem::take(&mut app.import_ui.pending_exports);
    let (finished, copying): (Vec<_>, Vec<_>) = pending.into_iter().partition(|worker| worker.is_finished());
    app.import_ui.pending_exports = copying;
    for worker in finished {
        app.status = match worker.join() {
            Ok(Ok(target)) => format!("Saved a copy to {}", target.display()),
            Ok(Err(error)) => format!("Could not save the copy: {error}"),
            Err(_) => "Could not save the copy: the worker crashed".to_owned(),
        };
    }
    if !app.import_ui.pending_exports.is_empty() {
        ctx.request_repaint_after(PROGRESS_REPAINT);
    }
}

/// Draws the "Drop to add N files" overlay while files hover the window, and the skeleton cards of the files that are
/// still copying.
pub fn paint_drop_overlay(app: &mut FrankApp, ui: &mut egui::Ui, canvas: egui::Rect) {
    paint_placeholders(app, ui, canvas);
    let n = app.import_ui.hovering;
    if n == 0 {
        return;
    }
    let ctx = ui.ctx().clone();
    // Above the toolbar/breadcrumb areas, clipped to the canvas.
    let layer = egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("fc-drop-overlay"));
    let painter = ctx.layer_painter(layer).with_clip_rect(canvas);

    painter.rect_filled(canvas, 0.0, theme::accent_subtle().gamma_multiply(0.6));
    let frame = canvas.shrink(DROP_OUTLINE_INSET);
    let outline = rounded_rect_outline(frame, DROP_OUTLINE_RADIUS);
    painter.extend(egui::Shape::dashed_line(&outline, Stroke::new(2.0, theme::accent()), 8.0, 6.0));

    let pointer = ctx.input(|i| i.pointer.latest_pos());
    let wall = pointer
        .filter(|p| canvas.contains(*p))
        .map(|p| app.canvas.cam.to_world(app.canvas.rect, p))
        .and_then(|w| wall::wall_at(&app.doc, w, None))
        .and_then(|w| wall_title(app, w));
    let noun = hover_noun(n, app.import_ui.hovering_links, app.import_ui.hovering_images);
    let mut text = format!("Drop to add {n} {noun}");
    // Files stack into the wall under the pointer; a link or an image from a browser lands beside it
    // (`web_drops`).
    if app.import_ui.hovering_links == 0
        && let Some(title) = wall
    {
        text.push_str(&format!(" to {title}"));
    }

    // A long wall title is cut so the pill stays inside the canvas.
    let text_max_width = (frame.width() - PILL_PADDING * 2.0 - PILL_ICON_SIZE - PILL_GAP).max(0.0);
    let font = theme::medium(theme::UI_LG);
    let galley = crate::projects::truncated(ui, &text, font, theme::text_primary(), text_max_width);
    let pill_width = PILL_PADDING + PILL_ICON_SIZE + PILL_GAP + galley.size().x + PILL_PADDING;
    let pill = Rect::from_center_size(canvas.center(), vec2(pill_width, PILL_HEIGHT));
    let radius = CornerRadius::same((PILL_HEIGHT / 2.0) as u8);
    painter.add(theme::shadow_md().as_shape(pill, radius));
    painter.rect(pill, radius, theme::bg_elevated(), Stroke::new(1.0, theme::border()), egui::StrokeKind::Inside);
    let icon_top = pill.center().y - PILL_ICON_SIZE / 2.0;
    let icon_size = vec2(PILL_ICON_SIZE, PILL_ICON_SIZE);
    let icon_rect = Rect::from_min_size(Pos2::new(pill.min.x + PILL_PADDING, icon_top), icon_size);
    icons::paint(&painter, icon_rect, Icon::UploadSimple, theme::accent());
    let text_pos = Pos2::new(icon_rect.max.x + PILL_GAP, pill.center().y - galley.size().y / 2.0);
    painter.galley(text_pos, galley, theme::text_primary());
}

/// What the drop overlay calls the `count` things hovering the window, `links` of which are web addresses dragged from
/// a browser and `images` of those addresses end in an image extension.
fn hover_noun(count: usize, links: usize, images: usize) -> &'static str {
    let (one, many) = match (links, images) {
        (0, _) => ("file", "files"),
        (links, images) if links == count && images == links => ("image", "images"),
        (links, _) if links == count => ("link", "links"),
        _ => ("item", "items"),
    };
    if count == 1 { one } else { many }
}

// ---------------------------------------------------------------------------------------------
// Skeleton cards while files copy

/// How many skeleton cards an import of `total` files draws, and how many more it only counts.
fn placeholder_counts(total: usize) -> (usize, usize) {
    (total.min(MAX_PLACEHOLDERS), total.saturating_sub(MAX_PLACEHOLDERS))
}

/// Draws a skeleton card at the drop point for each file an import is still copying, with a check mark on the ones
/// already copied, so a drop shows in place what is coming (the hint line says how far it got). UI only: the cards
/// themselves are made by [`poll`] when the copy ends. An import into an empty file card draws none, and one into a
/// wall draws its skeletons over the wall.
// ponytail: every skeleton is 4:3 because a file's shape isn't known until it is copied; the real cards then land
// in the same grid with their own shapes. A wall's cards stack inside it, so there the skeletons only mark the place.
fn paint_placeholders(app: &FrankApp, ui: &egui::Ui, canvas: Rect) {
    if app.import_ui.pending.is_empty() {
        return;
    }
    let painter = ui.painter().with_clip_rect(canvas);
    for import in &app.import_ui.pending {
        let is_new_cards_here = import.target.board == app.current && import.target.fill.is_none();
        if is_new_cards_here {
            paint_import_placeholders(&painter, app.canvas.cam, canvas, import);
        }
    }
}

fn paint_import_placeholders(painter: &egui::Painter, cam: Camera, canvas: Rect, import: &PendingImport) {
    let (shown, left_out) = placeholder_counts(import.total);
    let size = v2(CARD_W, CARD_W * PLACEHOLDER_ASPECT);
    let centers = grid_centers(&vec![size; shown], import.target.at, CARD_W, GRID_GAP);
    let copied = import.copied.load(Ordering::Relaxed);
    let corners = canvas_paint::radius(canvas_paint::CARD_RADIUS * cam.zoom);
    let outline = Stroke::new(1.0, theme::border_subtle());
    let mut grid_bottom = import.target.at.y;
    for (index, center) in centers.iter().enumerate() {
        grid_bottom = grid_bottom.max(center.y + size.y * 0.5);
        let card = Rect::from_min_max(
            cam.to_screen(canvas, *center - size * 0.5),
            cam.to_screen(canvas, *center + size * 0.5),
        );
        if !card.intersects(canvas) {
            continue;
        }
        painter.rect(card, corners, canvas_paint::skeleton(), outline, egui::StrokeKind::Inside);
        let has_room_for_check = card.width() >= PLACEHOLDER_MIN_CHECK_WIDTH;
        if index < copied && has_room_for_check {
            let check = Rect::from_center_size(card.center(), egui::Vec2::splat(PLACEHOLDER_CHECK_SIZE * cam.zoom));
            icons::paint(painter, check, Icon::Check, theme::icon_secondary());
        }
    }
    if left_out > 0 {
        let label_at = cam.to_screen(canvas, v2(import.target.at.x, grid_bottom)) + vec2(0.0, PLACEHOLDER_LABEL_GAP);
        let text = format!("+ {left_out} more");
        painter.text(label_at, egui::Align2::CENTER_TOP, text, theme::medium(theme::UI_SM), theme::text_secondary());
    }
}

// ---------------------------------------------------------------------------------------------
// Paste

fn handle_paste(app: &mut FrankApp, ctx: &egui::Context, pointer: Option<Pos2>) {
    // A focused TextEdit owns Ctrl+V.
    if ctx.egui_wants_keyboard_input() {
        return;
    }
    // egui-winit turns Ctrl/Cmd+V into Paste(text) or, when there is no text, PasteImage.
    let pasted: Vec<egui::Event> = ctx.input(|i| {
        i.events.iter().filter(|e| matches!(e, egui::Event::Paste(_) | egui::Event::PasteImage(_))).cloned().collect()
    });
    for event in pasted {
        let at = drop_point(app, pointer);
        // Items copied in this app, while the OS clipboard still holds that copy (the newest content wins).
        if crate::clipboard::paste_event(app, &event, at) {
            continue;
        }
        match event {
            egui::Event::Paste(text) => {
                if let Some(paths) = parse_path_list(&text, Path::is_file) {
                    import_paths(app, &paths, at);
                } else {
                    // Text, and maybe a picture as well (browsers put both on the clipboard, and the picture is what
                    // a mood board wants): a worker looks, and the text becomes a note, a link card or a map card
                    // when it finds none.
                    start_paste_read(app, text, at, clipboard_image_png);
                }
            }
            egui::Event::PasteImage(image) => paste_picture(app, image, at),
            _ => {}
        }
    }
}

/// Imports a picture the clipboard gave as pixels. The worker that copies it encodes the PNG.
fn paste_picture(app: &mut FrankApp, image: std::sync::Arc<egui::ColorImage>, at: V2) {
    let source = Source::Picture { image, name: "Pasted image".to_owned() };
    import_sources(app, vec![source], at, 0);
}

/// Imports a picture the clipboard gave as PNG bytes.
fn paste_png(app: &mut FrankApp, png: Vec<u8>, at: V2) {
    let src = Source::Bytes { bytes: png, ext: "png".to_owned(), name: "Pasted image".to_owned() };
    import_sources(app, vec![src], at, 0);
}

/// Starts `read_picture` on a worker for a pasted `text`: the clipboard's picture as PNG bytes, if it has one (asking
/// the program that owns the clipboard can take a while, and encoding a screenshot a few hundred milliseconds, so
/// neither runs on the frame loop). [`poll_pastes`] pastes the picture, or the text when there is none. Without a
/// free worker the text is pasted at once.
fn start_paste_read(
    app: &mut FrankApp,
    text: String,
    at: V2,
    read_picture: impl FnOnce() -> Option<Vec<u8>> + Send + 'static,
) {
    if app.import_ui.pending_pastes.len() < MAX_PASTE_READS
        && let Ok(worker) = std::thread::Builder::new().name("fc-paste".to_owned()).spawn(read_picture)
    {
        app.import_ui.pending_pastes.push(PendingPaste { board: app.current, at, text, worker });
        return;
    }
    crate::clipboard::paste_text(app, &text, at);
}

/// Finishes the pastes whose clipboard read ended: the picture the clipboard held, or else the pasted text. A paste
/// whose board was left in the meantime is dropped, as the user moved on.
fn poll_pastes(app: &mut FrankApp, ctx: &egui::Context) {
    if app.import_ui.pending_pastes.is_empty() {
        return;
    }
    let pending = std::mem::take(&mut app.import_ui.pending_pastes);
    let (finished, reading): (Vec<PendingPaste>, Vec<PendingPaste>) =
        pending.into_iter().partition(|paste| paste.worker.is_finished());
    app.import_ui.pending_pastes = reading;
    for PendingPaste { board, at, text, worker } in finished {
        if board != app.current {
            app.status = "Paste cancelled: another board was opened".to_owned();
            continue;
        }
        match worker.join() {
            Ok(Some(png)) => paste_png(app, png, at),
            // No picture on the clipboard, or its reader crashed: the text is what was pasted.
            Ok(None) | Err(_) => crate::clipboard::paste_text(app, &text, at),
        }
    }
    if !app.import_ui.pending_pastes.is_empty() {
        ctx.request_repaint_after(PROGRESS_REPAINT);
    }
}

/// The clipboard image as PNG bytes, if there is one. Blocking: runs on a worker.
fn clipboard_image_png() -> Option<Vec<u8>> {
    let img = arboard::Clipboard::new().ok()?.get_image().ok()?;
    encode_png(img.width as u32, img.height as u32, img.bytes.into_owned())
}

/// A pasted picture's pixels as PNG bytes. Blocking: runs on the copy worker.
fn color_image_png(img: &egui::ColorImage) -> Option<Vec<u8>> {
    let rgba: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
    encode_png(img.size[0] as u32, img.size[1] as u32, rgba)
}

fn encode_png(w: u32, h: u32, rgba: Vec<u8>) -> Option<Vec<u8>> {
    let img = image::RgbaImage::from_raw(w, h, rgba)?;
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

/// Clipboard text → file paths, if every line names an existing file. Accepts plain paths,
/// `file://` URIs (text/uri-list, `#` comments), GNOME's `copy`/`cut` first line and, on Windows, the
/// double-quoted paths of Explorer's "Copy as path".
pub fn parse_path_list(text: &str, exists: impl Fn(&Path) -> bool) -> Option<Vec<PathBuf>> {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).peekable();
    if lines.peek().is_some_and(|l| *l == "copy" || *l == "cut") {
        lines.next();
    }
    let mut paths = Vec::new();
    for line in lines {
        // A Windows file name can't hold `"`, so quotes around a line only wrap it. On Unix they can be the name's.
        let line = match line.strip_prefix('"').and_then(|rest| rest.strip_suffix('"')) {
            Some(inner) if cfg!(windows) => inner,
            _ => line,
        };
        let path = match line.strip_prefix("file://") {
            Some(rest) => uri_path(rest)?,
            None => PathBuf::from(line),
        };
        if !path.is_absolute() || !exists(&path) {
            return None;
        }
        paths.push(path);
    }
    (!paths.is_empty()).then_some(paths)
}

/// The path part of a `file://` URI (after the scheme), percent-decoded.
fn uri_path(rest: &str) -> Option<PathBuf> {
    // `file:///a` (empty host) or `file://localhost/a`; other hosts are not local files.
    let path = if rest.starts_with('/') { rest } else { rest.strip_prefix("localhost")? };
    let decoded = percent_decode(path)?;
    // Windows: `file:///C:/x` → `C:/x`.
    let decoded = match decoded.as_bytes() {
        [b'/', d, b':', ..] if cfg!(windows) && d.is_ascii_alphabetic() => decoded[1..].to_owned(),
        _ => decoded,
    };
    Some(PathBuf::from(decoded))
}

fn percent_decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

// ---------------------------------------------------------------------------------------------
// Placement

/// World point under the pointer if it is over the canvas, else the canvas center.
fn drop_point(app: &FrankApp, pointer: Option<Pos2>) -> V2 {
    match pointer.filter(|p| app.canvas.rect.contains(*p)) {
        Some(p) => app.canvas.cam.to_world(app.canvas.rect, p),
        None => canvas_center(app),
    }
}

fn canvas_center(app: &FrankApp) -> V2 {
    app.canvas.cam.to_world(app.canvas.rect, app.canvas.rect.center())
}

/// Card size for a copied file: media cards by their pixel aspect ([`media_card_size`]), other cards (files,
/// sounds, pages) their kind's default size.
fn card_size(app: &mut FrankApp, copied: &Copied, kind: &ItemKind) -> V2 {
    match copied {
        Copied::Asset(Imported::Media(asset)) => media_card_size(app, asset),
        Copied::Asset(Imported::File(_)) => kinds::file::imported_card_size(kind),
        Copied::Page(_) => command::default_size(kind),
    }
}

/// Card size for a new asset: [`CARD_W`] wide, height from the pixel aspect.
/// Videos use 16:9 unless the media cache already knows their size.
fn media_card_size(app: &mut FrankApp, a: &ImportedAsset) -> V2 {
    let px = a.size.map(|(w, h)| (w as f32, h as f32)).or_else(|| {
        // Also kicks off the poster/probe job, so the real size arrives soon.
        app.media.natural_size(&a.id, a.kind).map(|s| (s.x, s.y))
    });
    match px {
        Some((w, h)) if w > 0.0 && h > 0.0 => v2(CARD_W, CARD_W * h / w),
        _ if a.kind == MediaKind::Video => v2(CARD_W, CARD_W * 9.0 / 16.0),
        // ponytail: unknown image size → 4:3 placeholder.
        _ => v2(CARD_W, CARD_W * 3.0 / 4.0),
    }
}

/// Centers for cards of `sizes` laid out row by row in a grid centered on `at`:
/// `ceil(sqrt(n))` columns of width `col_w`, each row as tall as its tallest card, `gap` between.
/// Cards are top-aligned within their row.
pub fn grid_centers(sizes: &[V2], at: V2, col_w: f32, gap: f32) -> Vec<V2> {
    let n = sizes.len();
    if n == 0 {
        return Vec::new();
    }
    let cols = (n as f32).sqrt().ceil() as usize;
    let row_h: Vec<f32> = sizes.chunks(cols).map(|row| row.iter().fold(0.0_f32, |m, s| m.max(s.y))).collect();
    let used_cols = cols.min(n) as f32;
    let total_w = used_cols * col_w + (used_cols - 1.0) * gap;
    let total_h = row_h.iter().sum::<f32>() + (row_h.len() as f32 - 1.0) * gap;
    let (left, mut top) = (at.x - total_w / 2.0, at.y - total_h / 2.0);

    let mut out = Vec::with_capacity(n);
    for (r, row) in sizes.chunks(cols).enumerate() {
        for (c, s) in row.iter().enumerate() {
            let x = left + c as f32 * (col_w + gap) + col_w / 2.0;
            out.push(v2(x, top + s.y / 2.0));
        }
        top += row_h[r] + gap;
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Helpers

fn wall_title(app: &FrankApp, wall: Id) -> Option<String> {
    match &app.doc.item(wall)?.kind {
        ItemKind::Wall { title } if !title.trim().is_empty() => Some(title.clone()),
        ItemKind::Wall { .. } => Some("the wall".to_owned()),
        _ => None,
    }
}

fn source_name(src: &Source) -> String {
    match src {
        Source::Path(p) => p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned()),
        Source::Bytes { name, .. } | Source::Picture { name, .. } => name.clone(),
    }
}

fn status_line(added: usize, skipped: usize, failed: &[String], wall: Option<String>) -> String {
    let mut s = match (added, &wall) {
        (0, _) => "Added nothing".to_owned(),
        (n, Some(w)) => format!("Added {n} to {w}"),
        (n, _) => format!("Added {n}"),
    };
    if skipped > 0 {
        let noun = if skipped == 1 { "folder" } else { "folders" };
        s.push_str(&format!(" · skipped {skipped} {noun}"));
    }
    if let Some(first) = failed.first() {
        s.push_str(&format!(" · {} failed ({first})", failed.len()));
    }
    s
}

/// Closed polyline around a rounded rect (for the dashed drop border).
fn rounded_rect_outline(r: Rect, radius: f32) -> Vec<Pos2> {
    let radius = radius.min(r.width() / 2.0).min(r.height() / 2.0);
    const STEPS: usize = 8;
    let corners = [
        (Pos2::new(r.max.x - radius, r.min.y + radius), -90.0_f32),
        (Pos2::new(r.max.x - radius, r.max.y - radius), 0.0),
        (Pos2::new(r.min.x + radius, r.max.y - radius), 90.0),
        (Pos2::new(r.min.x + radius, r.min.y + radius), 180.0),
    ];
    let mut pts = Vec::with_capacity(4 * (STEPS + 1) + 1);
    for (c, start) in corners {
        for k in 0..=STEPS {
            let a = (start + 90.0 * k as f32 / STEPS as f32).to_radians();
            pts.push(c + radius * vec2(a.cos(), a.sin()));
        }
    }
    pts.push(pts[0]);
    pts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_card_centers_on_drop_point() {
        let c = grid_centers(&[v2(280.0, 140.0)], v2(10.0, 20.0), 280.0, 16.0);
        assert_eq!(c, vec![v2(10.0, 20.0)]);
    }

    #[test]
    fn grid_is_square_ish_and_centered() {
        // 5 cards → 3 columns, 2 rows. Row 0 is 200 tall (tallest), row 1 is 100.
        let sizes = [v2(280.0, 100.0), v2(280.0, 200.0), v2(280.0, 150.0), v2(280.0, 100.0), v2(280.0, 50.0)];
        let c = grid_centers(&sizes, v2(0.0, 0.0), 280.0, 16.0);
        assert_eq!(c.len(), 5);
        // Columns: total width 3*280 + 2*16 = 872 → left = -436.
        assert_eq!(c[0].x, -436.0 + 140.0);
        assert_eq!(c[1].x, 0.0);
        assert_eq!(c[2].x, 436.0 - 140.0);
        assert_eq!(c[3].x, c[0].x);
        // Rows: total height 200 + 16 + 100 = 316 → top = -158. Cards top-aligned.
        assert_eq!(c[0].y, -158.0 + 50.0);
        assert_eq!(c[1].y, -158.0 + 100.0);
        assert_eq!(c[3].y, -158.0 + 200.0 + 16.0 + 50.0);
        assert_eq!(c[4].y, -158.0 + 216.0 + 25.0);
    }

    #[test]
    fn empty_grid() {
        assert!(grid_centers(&[], v2(0.0, 0.0), 280.0, 16.0).is_empty());
    }

    // `/tmp/…` is absolute only on Unix; Windows paths start with a drive.
    #[cfg(unix)]
    #[test]
    fn parses_paths_and_uris() {
        let yes = |_: &Path| true;
        let got = parse_path_list("file:///tmp/a%20b.png\r\n# comment\n/tmp/c.gif\n", yes).unwrap();
        assert_eq!(got, vec![PathBuf::from("/tmp/a b.png"), PathBuf::from("/tmp/c.gif")]);
        let gnome = parse_path_list("copy\nfile://localhost/tmp/x.mp4", yes).unwrap();
        assert_eq!(gnome, vec![PathBuf::from("/tmp/x.mp4")]);
    }

    #[cfg(windows)]
    #[test]
    fn parses_windows_paths_and_uris() {
        let yes = |_: &Path| true;
        let text = "file:///C:/Users/me/a%20b.png\r\n# comment\r\nC:\\Users\\me\\c.gif\r\n";
        let got = parse_path_list(text, yes).unwrap();
        assert_eq!(got, vec![PathBuf::from("C:/Users/me/a b.png"), PathBuf::from("C:\\Users\\me\\c.gif")]);
        let localhost = parse_path_list("file://localhost/D:/x.mp4", yes).unwrap();
        assert_eq!(localhost, vec![PathBuf::from("D:/x.mp4")]);
        // Explorer's "Copy as path", one file or several.
        let copied = parse_path_list("\"C:\\My files\\a.png\"\r\n\"C:\\b.gif\"", yes).unwrap();
        assert_eq!(copied, vec![PathBuf::from("C:\\My files\\a.png"), PathBuf::from("C:\\b.gif")]);
        assert!(parse_path_list("/tmp/a.png", yes).is_none(), "no drive: not a Windows file");
    }

    #[test]
    fn rejects_non_paths() {
        let yes = |_: &Path| true;
        assert!(parse_path_list("hello world", yes).is_none());
        assert!(parse_path_list("", yes).is_none());
        assert!(parse_path_list("file://server/share/a.png", yes).is_none());
        assert!(parse_path_list("/tmp/a.png\nnot a path", yes).is_none());
        assert!(parse_path_list("/tmp/missing.png", |_: &Path| false).is_none());
    }
}

#[cfg(test)]
mod flow_tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("fc-import-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn png(path: &Path, w: u32, h: u32) {
        image::RgbaImage::new(w, h).save(path).unwrap();
    }

    /// Runs `poll` the way the frame loop does until every import has landed. Returns the selection: the new cards.
    fn wait_for_imports(app: &mut FrankApp) -> Vec<Id> {
        let ctx = egui::Context::default();
        for _ in 0..500 {
            poll(app, &ctx);
            if app.import_ui.pending.is_empty() {
                return app.sel.items.clone();
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("the import never finished");
    }

    #[test]
    fn imports_any_file_as_its_card_and_skips_folders() {
        let dir = temp_dir("canvas");
        let (a, b, txt) = (dir.join("a.png"), dir.join("b.png"), dir.join("notes.txt"));
        png(&a, 200, 100);
        png(&b, 100, 100);
        std::fs::write(&txt, "hello").unwrap();

        let mut app = FrankApp::new(Some(dir.join("project")));
        app.doc = fc_core::Document::default();
        let folder = dir.join("folder");
        std::fs::create_dir_all(&folder).unwrap();
        import_paths(&mut app, &[a, txt, b, folder], v2(5000.0, 5000.0));
        let ids = wait_for_imports(&mut app);
        assert_eq!(ids.len(), 3, "the images and the text file landed and got selected");
        assert_eq!(app.status, "Added 3 · skipped 1 folder");
        let first = app.doc.item(ids[0]).unwrap();
        assert_eq!(first.name, "a.png");
        assert_eq!(first.transform.size, v2(280.0, 140.0));
        assert!(matches!(&first.kind, ItemKind::Media { .. }) && first.caption.is_empty());
        let text = app.doc.item(ids[1]).unwrap();
        assert!(matches!(&text.kind, ItemKind::File(file) if file.file_name == "notes.txt" && file.size_bytes == 5));
        assert_eq!(app.doc.item(ids[2]).unwrap().transform.size, v2(280.0, 280.0));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn shrink_large_images_scales_a_long_photo_down_and_keeps_small_ones_and_gifs() {
        let dir = temp_dir("shrink");
        let (long, small) = (dir.join("long.png"), dir.join("small.png"));
        png(&long, 5_000, 100);
        png(&small, 300, 200);
        let shrunk = shrink_large_photo(&Source::Path(long)).expect("a 5000 px photo is shrunk");
        assert_eq!(shrunk.name, "long.png");
        let picture = image::load_from_memory(&shrunk.bytes).unwrap();
        assert_eq!((picture.width(), picture.height()), (SHRINK_MAX_SIDE, 82));
        assert!(shrink_large_photo(&Source::Path(small)).is_none(), "a small photo is copied as it is");
        let mut gif = Vec::new();
        image::DynamicImage::new_rgba8(5_000, 10)
            .write_to(&mut std::io::Cursor::new(&mut gif), image::ImageFormat::Gif)
            .unwrap();
        let pasted = Source::Bytes { bytes: gif, ext: "gif".into(), name: "wide".into() };
        assert!(shrink_large_photo(&pasted).is_none(), "GIFs keep their frames");
        let garbage = Source::Bytes { bytes: b"not a picture".to_vec(), ext: "png".into(), name: "x".into() };
        assert!(shrink_large_photo(&garbage).is_none(), "unreadable bytes are copied as they are");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn files_copy_on_a_worker_and_the_cards_land_on_a_later_poll() {
        let dir = temp_dir("worker");
        let image = dir.join("a.png");
        png(&image, 10, 10);

        let mut app = FrankApp::new(Some(dir.join("project")));
        app.doc = fc_core::Document::default();
        import_paths(&mut app, &[image], v2(0.0, 0.0));
        assert!(app.doc.items.is_empty(), "the drop returns before any card exists");
        assert!(progress(&app).is_some_and(|line| line.ends_with("of 1 file")));

        assert_eq!(wait_for_imports(&mut app).len(), 1);
        assert_eq!(app.doc.items.len(), 1);
        assert_eq!(progress(&app), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_fails_to_copy_raises_a_retry_toast_and_retry_lands_it_at_the_drop_point() {
        let dir = temp_dir("retry");
        let missing = dir.join("late.png");
        let mut app = FrankApp::new(Some(dir.join("project")));
        app.doc = fc_core::Document::default();
        let drop_point = v2(640.0, 320.0);
        import_paths(&mut app, std::slice::from_ref(&missing), drop_point);
        assert!(wait_for_imports(&mut app).is_empty());
        assert!(app.status.contains("1 failed"), "the status line says why: {}", app.status);
        assert!(app.import_ui.retry.is_some(), "the failed file is kept for Retry");

        png(&missing, 10, 10);
        retry_failed(&mut app);
        assert!(app.import_ui.retry.is_none(), "Retry takes the files");
        let ids = wait_for_imports(&mut app);
        assert_eq!(ids.len(), 1);
        assert_eq!(app.doc.item(ids[0]).unwrap().transform.pos, drop_point);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn one_file_dropped_on_an_empty_file_card_fills_it() {
        let dir = temp_dir("placeholder");
        let pdf = dir.join("pitch.pdf");
        std::fs::write(&pdf, b"%PDF-1.4").unwrap();

        let mut app = FrankApp::new(Some(dir.join("project")));
        app.doc = fc_core::Document::default();
        let create = Command::ItemCreate(command::ItemCreate {
            board: app.current,
            kind: ItemKind::File(Default::default()),
            pos: Some(v2(0.0, 0.0)),
            size: None,
            name: None,
            wall: None,
            index: None,
        });
        let placeholder = app.dispatch(create).unwrap().items[0];
        import_paths(&mut app, &[pdf], v2(0.0, 0.0));
        assert_eq!(wait_for_imports(&mut app), [placeholder]);
        assert_eq!(app.doc.items.len(), 1, "no new card");
        let ItemKind::File(file) = &app.doc.item(placeholder).unwrap().kind else { panic!("not a file card") };
        assert_eq!((file.file_name.as_str(), file.size_bytes), ("pitch.pdf", 8));
        assert!(file.asset.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn drop_on_wall_stacks_in_order() {
        let dir = temp_dir("wall");
        let (a, b) = (dir.join("a.png"), dir.join("b.png"));
        png(&a, 10, 10);
        png(&b, 20, 10);

        let mut app = FrankApp::new(Some(dir.join("project")));
        app.doc = fc_core::Document::default();
        let wall_cmd = Command::ItemCreate(command::ItemCreate {
            board: app.current,
            kind: ItemKind::Wall { title: "Refs".into() },
            pos: Some(v2(0.0, 0.0)),
            size: Some(v2(288.0, 400.0)),
            name: None,
            wall: None,
            index: None,
        });
        let w = app.dispatch(wall_cmd).unwrap().items[0];
        app.commit_history();
        // An empty wall is laid out to its empty height; drop on wherever it ended up.
        let on_wall = app.doc.item(w).unwrap().transform.pos;
        import_paths(&mut app, &[a, b], on_wall);
        let ids = wait_for_imports(&mut app);
        assert_eq!(wall::children(&app.doc, w), ids);
        assert_eq!(app.status, "Added 2 to Refs");
        // The cards came in through commands on the workspace, so one undo takes them out again.
        app.commit_history();
        app.undo();
        assert!(ids.iter().all(|id| app.doc.item(*id).is_none()));
        assert!(wall::children(&app.doc, w).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod paste_and_drop_tests {
    use super::*;
    use std::sync::Arc;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("fc-import-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn app_in(dir: &Path) -> FrankApp {
        let mut app = FrankApp::new(Some(dir.join("project")));
        app.doc = fc_core::Document::default();
        app
    }

    /// Runs `poll` the way the frame loop does until no import and no paste is waiting.
    fn settle(app: &mut FrankApp) {
        let ctx = egui::Context::default();
        for _ in 0..500 {
            poll(app, &ctx);
            if app.import_ui.pending.is_empty() && app.import_ui.pending_pastes.is_empty() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("the import or the paste never finished");
    }

    fn picture(width: usize, height: usize) -> Arc<egui::ColorImage> {
        let pixels = (0..width * height).map(|index| egui::Color32::from_rgb((index * 10 % 256) as u8, 20, 200));
        Arc::new(egui::ColorImage::new([width, height], pixels.collect()))
    }

    fn png_bytes(width: u32, height: u32) -> Vec<u8> {
        encode_png(width, height, vec![255; (width * height * 4) as usize]).unwrap()
    }

    fn notes(app: &FrankApp) -> usize {
        app.doc.items.iter().filter(|item| matches!(item.kind, ItemKind::Note { .. })).count()
    }

    fn images(app: &FrankApp) -> usize {
        app.doc.items.iter().filter(|item| matches!(item.kind, ItemKind::Media { .. })).count()
    }

    #[test]
    fn a_pasted_picture_is_encoded_by_the_copy_worker_and_lands_as_an_image_card() {
        let dir = temp_dir("paste-picture");
        let mut app = app_in(&dir);
        let pasted = picture(6, 4);
        let source = Source::Picture { image: Arc::clone(&pasted), name: "Pasted image".into() };
        import_sources(&mut app, vec![source], v2(0.0, 0.0), 0);
        assert!(app.doc.items.is_empty(), "the paste returns before the picture is encoded");
        settle(&mut app);
        assert_eq!(images(&app), 1);
        let ItemKind::Media { asset, media } = &app.doc.items[0].kind else { panic!("not an image card") };
        assert_eq!(*media, MediaKind::Image);
        let stored = image::open(assets::asset_path(&project::assets_dir(&app.root), asset)).unwrap().to_rgba8();
        assert_eq!(stored.dimensions(), (6, 4));
        assert_eq!(stored.get_pixel(1, 0).0, pasted.pixels[1].to_srgba_unmultiplied());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_picture_that_cannot_be_encoded_is_a_failed_copy_kept_for_retry() {
        let dir = temp_dir("paste-empty");
        let mut app = app_in(&dir);
        let empty = Arc::new(egui::ColorImage::new([0, 0], Vec::new()));
        import_sources(&mut app, vec![Source::Picture { image: empty, name: "Pasted image".into() }], v2(0.0, 0.0), 0);
        settle(&mut app);
        assert!(app.doc.items.is_empty());
        assert!(app.status.contains("1 failed"), "{}", app.status);
        assert!(app.import_ui.retry.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_pasted_text_waits_for_the_clipboard_read_and_is_pasted_when_there_is_no_picture() {
        let dir = temp_dir("paste-text");
        let mut app = app_in(&dir);
        start_paste_read(&mut app, "fog machine".to_owned(), v2(10.0, 10.0), || None);
        assert_eq!(app.import_ui.pending_pastes.len(), 1, "the clipboard is read on a worker");
        assert_eq!(notes(&app), 0, "the paste returns before the text lands");
        settle(&mut app);
        assert_eq!(notes(&app), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_pasted_text_with_a_picture_on_the_clipboard_pastes_the_picture_and_not_the_text() {
        let dir = temp_dir("paste-both");
        let mut app = app_in(&dir);
        let png = png_bytes(8, 8);
        start_paste_read(&mut app, "<img src=…>".to_owned(), v2(0.0, 0.0), move || Some(png));
        settle(&mut app);
        assert_eq!((images(&app), notes(&app)), (1, 0));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn while_the_clipboard_readers_are_all_busy_a_text_paste_goes_in_at_once() {
        let dir = temp_dir("paste-busy");
        let mut app = app_in(&dir);
        let release = Arc::new(std::sync::atomic::AtomicBool::new(false));
        for _ in 0..MAX_PASTE_READS {
            let release = Arc::clone(&release);
            let slow_reader = move || {
                while !release.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(5));
                }
                None
            };
            start_paste_read(&mut app, "waiting".to_owned(), v2(0.0, 0.0), slow_reader);
        }
        assert_eq!(app.import_ui.pending_pastes.len(), MAX_PASTE_READS);
        start_paste_read(&mut app, "now".to_owned(), v2(0.0, 0.0), || None);
        assert_eq!(app.import_ui.pending_pastes.len(), MAX_PASTE_READS, "no fifth reader");
        assert_eq!(notes(&app), 1, "the text went in without waiting");
        release.store(true, Ordering::Relaxed);
        settle(&mut app);
        assert_eq!(notes(&app), 1 + MAX_PASTE_READS);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_paste_whose_board_was_left_is_dropped_with_a_word_on_the_status_line() {
        let dir = temp_dir("paste-left");
        let mut app = app_in(&dir);
        start_paste_read(&mut app, "stale".to_owned(), v2(0.0, 0.0), || None);
        app.import_ui.pending_pastes[0].board += 1;
        settle(&mut app);
        assert_eq!(notes(&app), 0);
        assert!(app.status.starts_with("Paste cancelled"), "{}", app.status);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ctrl_v_of_text_queues_one_clipboard_read_and_makes_no_card_before_it_answers() {
        let dir = temp_dir("ctrl-v");
        let mut app = app_in(&dir);
        let ctx = egui::Context::default();
        let input = egui::RawInput { events: vec![egui::Event::Paste("a few words".into())], ..Default::default() };
        let mut output = ctx.run_ui(input, |ui| handle_os_drops(&mut app, ui.ctx()));
        output.textures_delta.clear();
        assert_eq!(app.import_ui.pending_pastes.len(), 1);
        assert!(app.doc.items.is_empty());
        settle(&mut app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ctrl_v_of_a_picture_imports_it_through_the_copy_worker() {
        let dir = temp_dir("ctrl-v-picture");
        let mut app = app_in(&dir);
        let ctx = egui::Context::default();
        let events = vec![egui::Event::PasteImage(picture(3, 3))];
        let mut output = ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| {
            handle_os_drops(&mut app, ui.ctx());
        });
        output.textures_delta.clear();
        assert!(app.doc.items.is_empty(), "the frame returns before the picture is encoded");
        assert_eq!(app.import_ui.pending.len(), 1);
        settle(&mut app);
        assert_eq!(images(&app), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A dropped entry with a path and no bytes, like the ones winit reports.
    #[derive(Debug)]
    struct Dropped(PathBuf);

    impl egui::DroppedFile for Dropped {
        fn path(&self) -> &Path {
            &self.0
        }

        fn bytes(&self) -> Result<Vec<u8>, String> {
            std::fs::read(&self.0).map_err(|error| error.to_string())
        }
    }

    fn drop_frame(app: &mut FrankApp, dropped: Vec<PathBuf>) {
        let ctx = egui::Context::default();
        let dropped_files = dropped.into_iter().map(|path| -> egui::DroppedFileHandle { Arc::new(Dropped(path)) });
        let input = egui::RawInput { dropped_files: dropped_files.collect(), ..Default::default() };
        let mut output = ctx.run_ui(input, |ui| handle_os_drops(app, ui.ctx()));
        output.textures_delta.clear();
    }

    #[test]
    fn a_drop_of_a_file_and_a_web_address_imports_the_file_and_adds_the_link() {
        let dir = temp_dir("mixed-drop");
        let file = dir.join("a.png");
        image::RgbaImage::new(10, 10).save(&file).unwrap();
        let mut app = app_in(&dir);
        crate::web::hold_jobs(&mut app);
        drop_frame(&mut app, vec![file, PathBuf::from("https://example.com/post")]);
        let links = app.doc.items.iter().filter(|item| matches!(item.kind, ItemKind::Bookmark(_))).count();
        assert_eq!(links, 1, "the link card exists at once");
        assert_eq!(crate::web::held_job_count(&app), 1, "and its preview waits on the web worker");
        settle(&mut app);
        assert_eq!(images(&app), 1, "the file lands after its copy");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_web_address_is_never_read_as_a_file_to_copy() {
        let dir = temp_dir("web-only-drop");
        let mut app = app_in(&dir);
        crate::web::hold_jobs(&mut app);
        drop_frame(&mut app, vec![PathBuf::from("https://example.com/a")]);
        assert!(app.import_ui.pending.is_empty(), "no copy worker for an address");
        assert_eq!(app.doc.items.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_drop_overlay_calls_what_hovers_files_links_images_or_items() {
        assert_eq!(hover_noun(1, 0, 0), "file");
        assert_eq!(hover_noun(3, 0, 0), "files");
        assert_eq!(hover_noun(1, 1, 0), "link");
        assert_eq!(hover_noun(2, 2, 1), "links", "a page and a picture are links");
        assert_eq!(hover_noun(1, 1, 1), "image");
        assert_eq!(hover_noun(2, 2, 2), "images");
        assert_eq!(hover_noun(2, 1, 0), "items", "a file and a link");
    }

    fn count_rects(shape: &egui::Shape, fill: egui::Color32) -> usize {
        match shape {
            egui::Shape::Rect(rect) => usize::from(rect.fill == fill),
            egui::Shape::Vec(shapes) => shapes.iter().map(|inner| count_rects(inner, fill)).sum(),
            _ => 0,
        }
    }

    /// The skeleton cards painted in one frame over a canvas the whole drop fits in.
    fn painted_skeletons(app: &FrankApp) -> usize {
        let canvas = Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 1000.0));
        let ctx = egui::Context::default();
        let input = egui::RawInput { screen_rect: Some(canvas), ..Default::default() };
        let mut output = ctx.run_ui(input, |ui| paint_placeholders(app, ui, canvas));
        output.textures_delta.clear();
        let fill = canvas_paint::skeleton();
        output.shapes.iter().map(|clipped| count_rects(&clipped.shape, fill)).sum()
    }

    #[test]
    fn files_that_are_copying_show_a_skeleton_card_each_up_to_a_cap_and_none_once_they_land() {
        let dir = temp_dir("skeletons");
        let mut app = app_in(&dir);
        app.canvas.cam = Camera { offset: vec2(800.0, 500.0), zoom: 0.25 };
        assert_eq!(painted_skeletons(&app), 0, "nothing is importing");
        let files: Vec<PathBuf> = (0..MAX_PLACEHOLDERS + 6).map(|n| dir.join(format!("missing-{n}.png"))).collect();
        import_paths(&mut app, &files, v2(0.0, 0.0));
        assert_eq!(painted_skeletons(&app), MAX_PLACEHOLDERS, "the rest are counted in a label, not drawn");
        settle(&mut app);
        assert_eq!(painted_skeletons(&app), 0, "the cards replace the skeletons");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_skeleton_card_stays_out_of_an_import_into_an_empty_file_card_or_for_another_board() {
        let dir = temp_dir("skeletons-elsewhere");
        let mut app = app_in(&dir);
        app.canvas.cam = Camera { offset: vec2(800.0, 500.0), zoom: 0.25 };
        import_paths(&mut app, &[dir.join("missing.png")], v2(0.0, 0.0));
        app.import_ui.pending[0].target.board += 1;
        assert_eq!(painted_skeletons(&app), 0, "the drop was on another board");
        app.import_ui.pending[0].target.board -= 1;
        app.import_ui.pending[0].target.fill = Some(7);
        assert_eq!(painted_skeletons(&app), 0, "a file filling a card makes no new card");
        settle(&mut app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_big_import_draws_the_cap_and_counts_the_rest() {
        assert_eq!(placeholder_counts(0), (0, 0));
        assert_eq!(placeholder_counts(5), (5, 0));
        assert_eq!(placeholder_counts(MAX_PLACEHOLDERS), (MAX_PLACEHOLDERS, 0));
        assert_eq!(placeholder_counts(MAX_PLACEHOLDERS + 40), (MAX_PLACEHOLDERS, 40));
    }
}

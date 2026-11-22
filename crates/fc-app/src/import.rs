//! Getting media onto the board: OS drag & drop (one or many files), clipboard paste, file picker.
//!
//! Every entry point ends in [`import_paths`] / [`import_sources`]. A worker thread copies the files into
//! `<project>/assets/` (file I/O through `fc_core::assets`), because hashing and copying a big video takes seconds
//! and must not freeze the UI. When the copy is done, [`poll`] places one Media card per file with
//! `Command::ItemCreate`, in a grid around the drop point (or stacked into the wall under it), and selects the new
//! cards. Cards are never added to the model directly (MCP parity).

use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::theme;
use eframe::egui::{self, CornerRadius, Pos2, Rect, Stroke, vec2};
use fc_core::assets::{self, AssetError, ImportedAsset};
use fc_core::wall::{self, insertion_index};
use fc_core::{BoardId, Command, Id, ItemKind, MediaKind, V2, command, project, v2};
use std::path::{Path, PathBuf};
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

/// Extensions offered by the file picker (lower case; upper case is added for case-sensitive portals).
const MEDIA_EXTS: [&str; 10] = ["png", "jpg", "jpeg", "webp", "gif", "mp4", "mov", "webm", "mkv", "m4v"];

#[derive(Default)]
pub struct ImportState {
    /// Files currently hovering over the window (for the drop overlay).
    pub hovering: usize,
    /// Imports whose files are still copying, oldest first.
    pending: Vec<PendingImport>,
}

/// One drop, paste or pick whose files a worker thread is copying into the project.
struct PendingImport {
    /// Where the cards go, decided when the files were dropped.
    board: BoardId,
    at: V2,
    wall: Option<Id>,
    first_index: Option<usize>,
    /// Inputs the caller rejected before the copy; they count in the status line.
    pre_skipped: usize,
    total: usize,
    /// Files the worker has finished, for the progress line.
    copied: Arc<AtomicUsize>,
    worker: JoinHandle<CopyResult>,
}

/// What a worker copied: the new assets in drop order, and what it skipped or couldn't copy.
#[derive(Default)]
struct CopyResult {
    imported: Vec<ImportedAsset>,
    /// Inputs that aren't an image or a video.
    skipped: usize,
    /// One "name: error" per file that couldn't be read or written.
    failed: Vec<String>,
}

/// One thing to import: a file on disk or in-memory bytes (clipboard, drops without a path).
pub enum Source {
    Path(PathBuf),
    Bytes { bytes: Vec<u8>, ext: String, name: String },
}

/// Imports files dropped on the window this frame and places them where they were dropped
/// (into a wall if dropped on one). Also handles Ctrl/Cmd+V of images and of copied files.
pub fn handle_os_drops(app: &mut FrankApp, ctx: &egui::Context) {
    let (hovering, dropped, pointer) =
        ctx.input(|i| (i.raw.hovered_files.len(), i.raw.dropped_files.clone(), i.pointer.latest_pos()));
    app.import_ui.hovering = hovering;

    if !dropped.is_empty() {
        let sources: Vec<Source> = dropped
            .iter()
            .filter_map(|f| {
                let path = f.path();
                if path.is_file() {
                    return Some(Source::Path(path.to_path_buf()));
                }
                // No usable path (sandboxed drop, web): read the bytes through the integration.
                let bytes = f.bytes().ok()?;
                let name = path.file_name().map_or_else(|| "Dropped file".to_owned(), |n| n.to_string_lossy().into_owned());
                let ext = path.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
                Some(Source::Bytes { bytes, ext, name })
            })
            .collect();
        let skipped = dropped.len() - sources.len();
        let at = drop_point(app, pointer);
        import_sources(app, sources, at, skipped);
    }

    handle_paste(app, ctx, pointer);
}

/// Opens the system file picker (images, GIFs, videos; multi-select) and imports the result
/// at the center of the canvas.
pub fn open_file_dialog(app: &mut FrankApp) {
    let mut media: Vec<String> = MEDIA_EXTS.iter().map(|e| (*e).to_owned()).collect();
    media.extend(MEDIA_EXTS.iter().map(|e| e.to_uppercase()));
    // ponytail: blocking dialog; the frame loop stalls while it is open. Move to rfd::AsyncFileDialog if it bothers.
    let picked = rfd::FileDialog::new()
        .set_title("Add images or videos")
        .add_filter("Media", &media)
        .add_filter("All files", &["*"])
        .pick_files();
    if let Some(paths) = picked {
        let at = canvas_center(app);
        import_paths(app, &paths, at);
    }
}

/// Imports `paths` at world point `at` (into the wall under `at`, if any). See [`import_sources`].
pub fn import_paths(app: &mut FrankApp, paths: &[PathBuf], at: V2) {
    import_sources(app, paths.iter().cloned().map(Source::Path).collect(), at, 0);
}

/// Starts copying `sources` into the project on a worker thread. The cards land at world point `at`, or in the wall
/// under it, when [`poll`] sees the copy finish. `pre_skipped` counts inputs the caller already rejected; they show
/// up in the status line.
pub fn import_sources(app: &mut FrankApp, sources: Vec<Source>, at: V2, pre_skipped: usize) {
    let assets_dir = project::assets_dir(&app.root);
    let total = sources.len();
    let copied = Arc::new(AtomicUsize::new(0));
    let worker_copied = Arc::clone(&copied);
    let spawned = std::thread::Builder::new()
        .name("fc-import".to_owned())
        .spawn(move || copy_into_project(&assets_dir, sources, &worker_copied));
    let worker = match spawned {
        Ok(worker) => worker,
        Err(error) => {
            app.status = format!("Could not start the import: {error}");
            return;
        }
    };
    // Read-only queries, made now on the board the files were dropped on: the user may open another board while
    // the files copy. The cards themselves are created by `ItemCreate` in `place_cards`.
    let target_wall = wall::wall_at(&app.doc, at, None);
    let first_index = target_wall.map(|wall_id| insertion_index(&app.doc, wall_id, at));
    app.import_ui.pending.push(PendingImport {
        board: app.current,
        at,
        wall: target_wall,
        first_index,
        pre_skipped,
        total,
        copied,
        worker,
    });
}

/// Places the cards of every import whose copy finished. While other imports are still copying, it keeps the frame
/// loop waking up, so the progress line moves and the cards land without waiting for input.
pub fn poll(app: &mut FrankApp, ctx: &egui::Context) {
    if app.import_ui.pending.is_empty() {
        return;
    }
    let pending = std::mem::take(&mut app.import_ui.pending);
    let (finished, copying): (Vec<PendingImport>, Vec<PendingImport>) =
        pending.into_iter().partition(|import| import.worker.is_finished());
    app.import_ui.pending = copying;
    for import in finished {
        place_cards(app, import);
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

/// Copies each source into the project's assets folder, counting finished files in `copied`. Runs on a worker.
fn copy_into_project(assets_dir: &Path, sources: Vec<Source>, copied: &AtomicUsize) -> CopyResult {
    let mut result = CopyResult::default();
    for source in sources {
        let imported = match &source {
            Source::Path(path) if path.is_dir() => Err(AssetError::Unsupported(path.display().to_string())),
            Source::Path(path) => assets::import_file(assets_dir, path),
            Source::Bytes { bytes, ext, name } => assets::import_bytes(assets_dir, bytes, ext, name),
        };
        match imported {
            Ok(asset) => result.imported.push(asset),
            Err(AssetError::Unsupported(_)) => result.skipped += 1,
            Err(error @ (AssetError::Io(_) | AssetError::TooLarge { .. })) => {
                result.failed.push(format!("{}: {error}", source_name(&source)));
            }
        }
        copied.fetch_add(1, Ordering::Relaxed);
    }
    result
}

/// Creates one Media card per copied file, in a grid around the drop point or stacked into the wall, and selects
/// the new cards if their board is still the one on screen.
fn place_cards(app: &mut FrankApp, import: PendingImport) {
    let Ok(copy) = import.worker.join() else {
        app.status = "Import failed: the copy thread crashed".to_owned();
        return;
    };
    let sizes: Vec<V2> = copy.imported.iter().map(|asset| card_size(app, asset)).collect();
    let centers = grid_centers(&sizes, import.at, CARD_W, GRID_GAP);
    let mut failed = copy.failed;
    let mut ids = Vec::with_capacity(copy.imported.len());
    for (offset, ((asset, size), center)) in copy.imported.into_iter().zip(sizes).zip(centers).enumerate() {
        let create = Command::ItemCreate(command::ItemCreate {
            board: import.board,
            kind: ItemKind::Media { asset: asset.id, media: asset.kind },
            pos: Some(center),
            size: Some(size),
            name: Some(asset.original_name.clone()),
            wall: import.wall,
            index: import.first_index.map(|first| first + offset),
        });
        match app.dispatch(create) {
            Ok(outcome) => ids.extend(outcome.items),
            Err(error) => failed.push(format!("{}: {error}", asset.original_name)),
        }
    }
    let added = ids.len();
    let is_board_on_screen = import.board == app.current;
    if is_board_on_screen && added > 0 {
        app.sel.items = ids;
        app.sel.link = None;
    }
    let wall_name = import.wall.filter(|_| is_board_on_screen).and_then(|wall_id| wall_title(app, wall_id));
    app.status = status_line(added, copy.skipped + import.pre_skipped, &failed, wall_name);
}

/// Draws the "Drop to add N files" overlay while files hover the window.
pub fn paint_drop_overlay(app: &mut FrankApp, ui: &mut egui::Ui, canvas: egui::Rect) {
    let n = app.import_ui.hovering;
    if n == 0 {
        return;
    }
    let ctx = ui.ctx().clone();
    // Above the toolbar/breadcrumb areas, clipped to the canvas.
    let layer = egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("fc-drop-overlay"));
    let painter = ctx.layer_painter(layer).with_clip_rect(canvas);

    painter.rect_filled(canvas, 0.0, theme::ACCENT_SOFT.gamma_multiply(0.6));
    let frame = canvas.shrink(12.0);
    let outline = rounded_rect_outline(frame, 12.0);
    painter.extend(egui::Shape::dashed_line(&outline, Stroke::new(2.0, theme::ACCENT), 8.0, 6.0));

    let pointer = ctx.input(|i| i.pointer.latest_pos());
    let wall = pointer
        .filter(|p| canvas.contains(*p))
        .map(|p| app.canvas.cam.to_world(app.canvas.rect, p))
        .and_then(|w| wall::wall_at(&app.doc, w, None))
        .and_then(|w| wall_title(app, w));
    let mut text = format!("Drop to add {n} {}", if n == 1 { "file" } else { "files" });
    if let Some(title) = wall {
        text.push_str(&format!(" to {title}"));
    }

    let galley = painter.layout_no_wrap(text, theme::medium(14.0), theme::TEXT);
    let (pad, icon, gap, h) = (16.0, 20.0, 8.0, 40.0);
    let pill = Rect::from_center_size(canvas.center(), vec2(pad + icon + gap + galley.size().x + pad, h));
    let radius = CornerRadius::same((h / 2.0) as u8);
    painter.add(theme::card_shadow().as_shape(pill, radius));
    painter.rect(pill, radius, theme::ISLAND, Stroke::new(1.0, theme::LINE), egui::StrokeKind::Inside);
    let icon_rect = Rect::from_min_size(Pos2::new(pill.min.x + pad, pill.center().y - icon / 2.0), vec2(icon, icon));
    icons::paint(&painter, icon_rect, Icon::UploadSimple, theme::ACCENT);
    let text_pos = Pos2::new(icon_rect.max.x + gap, pill.center().y - galley.size().y / 2.0);
    painter.galley(text_pos, galley, theme::TEXT);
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
                } else if let Some(png) = clipboard_image_png() {
                    // Text and an image on the clipboard (browsers): the image is what a mood board wants.
                    paste_png(app, png, at);
                } else {
                    // Text: a note, a link card or a map card.
                    crate::clipboard::paste_text(app, &text, at);
                }
            }
            egui::Event::PasteImage(img) => match color_image_png(&img) {
                Some(png) => paste_png(app, png, at),
                None => app.status = "Could not read the pasted image".to_owned(),
            },
            _ => {}
        }
    }
}

fn paste_png(app: &mut FrankApp, png: Vec<u8>, at: V2) {
    let src = Source::Bytes { bytes: png, ext: "png".to_owned(), name: "Pasted image".to_owned() };
    import_sources(app, vec![src], at, 0);
}

/// The clipboard image as PNG bytes, if there is one.
fn clipboard_image_png() -> Option<Vec<u8>> {
    let img = arboard::Clipboard::new().ok()?.get_image().ok()?;
    encode_png(img.width as u32, img.height as u32, img.bytes.into_owned())
}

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
/// `file://` URIs (text/uri-list, `#` comments) and GNOME's `copy`/`cut` first line.
pub fn parse_path_list(text: &str, exists: impl Fn(&Path) -> bool) -> Option<Vec<PathBuf>> {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).peekable();
    if lines.peek().is_some_and(|l| *l == "copy" || *l == "cut") {
        lines.next();
    }
    let mut paths = Vec::new();
    for line in lines {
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

/// Card size for a new asset: [`CARD_W`] wide, height from the pixel aspect.
/// Videos use 16:9 unless the media cache already knows their size.
fn card_size(app: &mut FrankApp, a: &ImportedAsset) -> V2 {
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
        Source::Bytes { name, .. } => name.clone(),
    }
}

fn status_line(added: usize, skipped: usize, failed: &[String], wall: Option<String>) -> String {
    let mut s = match (added, &wall) {
        (0, _) => "Added nothing".to_owned(),
        (n, Some(w)) => format!("Added {n} to {w}"),
        (n, _) => format!("Added {n}"),
    };
    if skipped > 0 {
        s.push_str(&format!(" · skipped {skipped} (not an image or video)"));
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

    #[test]
    fn parses_paths_and_uris() {
        let yes = |_: &Path| true;
        let got = parse_path_list("file:///tmp/a%20b.png\r\n# comment\n/tmp/c.gif\n", yes).unwrap();
        assert_eq!(got, vec![PathBuf::from("/tmp/a b.png"), PathBuf::from("/tmp/c.gif")]);
        let gnome = parse_path_list("copy\nfile://localhost/tmp/x.mp4", yes).unwrap();
        assert_eq!(gnome, vec![PathBuf::from("/tmp/x.mp4")]);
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
    fn imports_into_canvas_and_skips_unsupported() {
        let dir = temp_dir("canvas");
        let (a, b, txt) = (dir.join("a.png"), dir.join("b.png"), dir.join("notes.txt"));
        png(&a, 200, 100);
        png(&b, 100, 100);
        std::fs::write(&txt, "hello").unwrap();

        let mut app = FrankApp::new(Some(dir.join("project")));
        app.doc = fc_core::Document::default();
        import_paths(&mut app, &[a, txt, b], v2(5000.0, 5000.0));
        let ids = wait_for_imports(&mut app);
        assert_eq!(ids.len(), 2, "both images landed and got selected");
        assert_eq!(app.status, "Added 2 · skipped 1 (not an image or video)");
        let first = app.doc.item(ids[0]).unwrap();
        assert_eq!(first.name, "a.png");
        assert_eq!(first.transform.size, v2(280.0, 140.0));
        assert!(matches!(&first.kind, ItemKind::Media { .. }) && first.caption.is_empty());
        assert_eq!(app.doc.item(ids[1]).unwrap().transform.size, v2(280.0, 280.0));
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

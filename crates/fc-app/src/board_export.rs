//! Board export as a picture (DR14.1.1 PNG or JPEG, DR14.1.2 PDF): the whole board, the selection or one zone frame,
//! drawn by the canvas without any interface and read back from the screen.
//!
//! egui draws to the window only, so the export takes over the window for a moment, like the presentation does
//! (`present.rs`): the canvas without bars, grid or selection, with the camera on each tile of the area in turn. A
//! tile settles for [`SETTLE`] (images decode on worker threads), then a screenshot is taken and the tile's pixels
//! are copied into the picture. High quality uses 2×2 tiles, so the picture has four times the pixels of the window.
//! The file is encoded and written on a thread. Unlike Milanote, a big board isn't squeezed into one small page: it
//! keeps the window's resolution per tile.
//!
//! Live mode's `board_export` (MCP) runs the same job and gets its answer when the file is written.
//!
//! The project as one file (DR14.4) is here too, as menu entries over `fc_core::project_archive`.

mod pdf;

use crate::app::FrankApp;
use crate::canvas::Camera;
use crate::canvas::menu::{divider, entry, submenu, toggle_entry};
use eframe::egui::{self, ColorImage};
use fc_core::export::board_document::SubBoards;
use fc_core::math::{Aabb, v2};
use fc_core::remote::{BoardExport, BoardExported, ExportFormat, Response};
use fc_core::{BoardId, Id};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;
use crate::i18n::trf;

/// How long a tile is shown before it is captured, so images and video posters can decode (seconds).
// ponytail: a fixed wait; ask the media cache whether everything on screen is decoded instead.
const SETTLE: f64 = 0.8;
/// Room around the exported area (world units).
const MARGIN: f32 = 32.0;
/// JPEG quality of a standard and a high-quality export (also the picture inside a PDF).
const JPEG_QUALITY: u8 = 85;
const JPEG_QUALITY_HIGH: u8 = 95;

/// The export in progress, and the results of writer threads.
pub struct ExportState {
    job: Option<Job>,
    written: (Sender<WriteResult>, Receiver<WriteResult>),
    /// The export menu's "Include sub-boards" switch: documents and zips also take the boards inside the board.
    // ponytail: a menu switch kept for the session, not a saved preference; the kit has no export dialog.
    include_boards: bool,
}

impl ExportState {
    /// The items the running export draws, when it exports a selection.
    pub fn shown_only(&self) -> Option<&HashSet<Id>> {
        self.job.as_ref().and_then(|job| job.only.as_ref())
    }
}

impl Default for ExportState {
    fn default() -> Self {
        ExportState { job: None, written: channel(), include_boards: false }
    }
}

struct WriteResult {
    message: String,
}

struct Job {
    request: BoardExport,
    board: BoardId,
    /// The world area to export, margin included.
    area: Aabb,
    /// Tiles per side (1, or 2 for high quality).
    tiles: u32,
    tile: u32,
    /// When the current tile started showing (egui time, seconds).
    tile_started: Option<f64>,
    /// The screenshot of the current tile, once it arrives.
    shot: Option<Receiver<Arc<ColorImage>>>,
    picture: Option<image::RgbaImage>,
    /// Pixels of one tile in the picture.
    tile_px: [u32; 2],
    only: Option<HashSet<Id>>,
    camera_before: Camera,
    reply: Option<Sender<Response>>,
}

/// Whether an export is drawing the board right now.
pub fn is_running(app: &FrankApp) -> bool {
    app.export_ui.job.is_some()
}

/// Whether the running export leaves this item out (exporting a selection).
pub fn hides(app: &FrankApp, item: Id) -> bool {
    let Some(job) = &app.export_ui.job else { return false };
    job.only.as_ref().is_some_and(|only| !only.contains(&item))
}

/// Starts an export of the open board (`request.board` is opened first). `reply` gets the answer for live mode;
/// without it the result goes to the status line.
pub fn start(app: &mut FrankApp, request: BoardExport, reply: Option<Sender<Response>>) {
    if let Err(message) = try_start(app, request, reply.clone()) {
        match reply {
            Some(reply) => {
                // The connection may have hung up; then nobody waits for the answer.
                let _ = reply.send(Response::err(message));
            }
            None => app.status = message,
        }
    }
}

fn try_start(app: &mut FrankApp, request: BoardExport, reply: Option<Sender<Response>>) -> Result<(), String> {
    if is_running(app) {
        return Err("an export is already running".into());
    }
    if !request.format.is_picture() {
        return Err("only pictures are drawn by the app; documents and zips are written from the board's data".into());
    }
    if app.ws.board(request.board).is_none() {
        return Err(format!("board {} does not exist", request.board));
    }
    let path = PathBuf::from(&request.path);
    if !path.is_absolute() {
        return Err("path must be absolute".into());
    }
    if path.parent().is_some_and(|folder| !folder.is_dir()) {
        return Err(format!("the folder of {} does not exist", path.display()));
    }
    if request.board != app.current {
        app.open_board(request.board);
    }
    let doc = &app.doc;
    let (ids, only): (Vec<Id>, Option<HashSet<Id>>) = match (request.zone, request.items.is_empty()) {
        (Some(zone), _) => {
            let item = doc.item(zone).ok_or_else(|| format!("item {zone} does not exist on this board"))?;
            if !matches!(item.kind, fc_core::ItemKind::Zone(_)) {
                return Err(format!("item {zone} is not a zone frame"));
            }
            (vec![zone], None)
        }
        (None, true) => (doc.items.iter().map(|item| item.id).collect(), None),
        (None, false) => {
            let mut only: HashSet<Id> = request.items.iter().copied().collect();
            // A selected column brings its cards.
            let is_stacked = |item: &&fc_core::Item| item.parent.is_some_and(|wall| only.contains(&wall));
            let stacked: Vec<Id> = doc.items.iter().filter(is_stacked).map(|item| item.id).collect();
            only.extend(stacked);
            (request.items.clone(), Some(only))
        }
    };
    let bounds = ids
        .iter()
        .filter_map(|id| doc.item(*id))
        .filter(|item| !item.is_hidden)
        .map(|item| item.transform.aabb())
        .reduce(|a, b| Aabb { min: a.min.min(b.min), max: a.max.max(b.max) })
        .ok_or("there is nothing to export")?;
    let margin = if request.zone.is_some() { 0.0 } else { MARGIN };
    let area = Aabb { min: bounds.min - v2(margin, margin), max: bounds.max + v2(margin, margin) };
    let tiles = if request.is_high_quality { 2 } else { 1 };
    app.sel.clear();
    app.canvas.editing = None;
    app.export_ui.job = Some(Job {
        board: app.current,
        request,
        area,
        tiles,
        tile: 0,
        tile_started: None,
        shot: None,
        picture: None,
        tile_px: [0, 0],
        only,
        camera_before: app.canvas.cam,
        reply,
    });
    Ok(())
}

/// One frame of the running export, after the canvas was drawn in `rect`: puts the camera on the current tile,
/// takes its screenshot once it has settled, and copies it into the picture.
pub fn drive(app: &mut FrankApp, ctx: &egui::Context, rect: egui::Rect) {
    poll_written(app);
    let Some(mut job) = app.export_ui.job.take() else { return };
    if job.board != app.current {
        finish(app, job, Err("the board was closed during the export".into()));
        return;
    }
    let tile_area = tile_area(&job);
    let tile_size = tile_area.max - tile_area.min;
    let zoom = (rect.width() / tile_size.x).min(rect.height() / tile_size.y);
    app.canvas.cam.zoom = zoom.clamp(0.01, 64.0);
    app.canvas.cam.center_on(rect, (tile_area.min + tile_area.max) * 0.5);
    let now = ctx.input(|input| input.time);
    ctx.request_repaint_after(Duration::from_millis(30));
    let started = *job.tile_started.get_or_insert(now);
    if job.shot.is_none() {
        if now - started >= SETTLE {
            let (sender, receiver) = channel();
            ctx.request_screenshot(move |image| {
                // The job may be gone (the window closed); then nobody needs the picture.
                let _ = sender.send(image);
            });
            job.shot = Some(receiver);
        }
        app.export_ui.job = Some(job);
        return;
    }
    let arrived = job.shot.as_ref().and_then(|receiver| receiver.try_recv().ok());
    let Some(image) = arrived else {
        app.export_ui.job = Some(job);
        return;
    };
    let pixels_per_point = ctx.pixels_per_point();
    let cam = app.canvas.cam;
    let screen_min = cam.to_screen(rect, tile_area.min);
    let screen_max = cam.to_screen(rect, tile_area.max);
    let crop = egui::Rect::from_min_max(screen_min, screen_max).intersect(rect);
    copy_tile(&mut job, &image, crop, pixels_per_point);
    job.tile += 1;
    job.tile_started = None;
    job.shot = None;
    if job.tile < job.tiles * job.tiles {
        app.export_ui.job = Some(job);
        return;
    }
    let picture = job.picture.take();
    match picture {
        Some(picture) => write_in_background(app, job, picture),
        None => finish(app, job, Err("the screen could not be read".into())),
    }
}

/// The world area of the job's current tile, tiles row by row from the top left.
fn tile_area(job: &Job) -> Aabb {
    let size = (job.area.max - job.area.min) * (1.0 / job.tiles as f32);
    let column = (job.tile % job.tiles) as f32;
    let row = (job.tile / job.tiles) as f32;
    let min = job.area.min + v2(size.x * column, size.y * row);
    Aabb { min, max: min + size }
}

/// Copies the part of a screenshot under `crop` (screen points) into the job's picture at the tile's place. The
/// first tile decides the size of every tile.
fn copy_tile(job: &mut Job, image: &ColorImage, crop: egui::Rect, pixels_per_point: f32) {
    let left = (crop.min.x * pixels_per_point).round().max(0.0) as u32;
    let top = (crop.min.y * pixels_per_point).round().max(0.0) as u32;
    let image_width = image.size[0] as u32;
    let image_height = image.size[1] as u32;
    if job.picture.is_none() {
        let width = ((crop.width() * pixels_per_point).round() as u32).min(image_width.saturating_sub(left)).max(1);
        let height = ((crop.height() * pixels_per_point).round() as u32).min(image_height.saturating_sub(top)).max(1);
        job.tile_px = [width, height];
        job.picture = Some(image::RgbaImage::new(width * job.tiles, height * job.tiles));
    }
    let [tile_width, tile_height] = job.tile_px;
    let column = job.tile % job.tiles;
    let row = job.tile / job.tiles;
    let Some(picture) = job.picture.as_mut() else { return };
    for y in 0..tile_height {
        let source_y = top + y;
        if source_y >= image_height {
            break;
        }
        for x in 0..tile_width {
            let source_x = left + x;
            if source_x >= image_width {
                break;
            }
            let pixel = image.pixels[(source_y * image_width + source_x) as usize];
            let target = image::Rgba([pixel.r(), pixel.g(), pixel.b(), 255]);
            picture.put_pixel(column * tile_width + x, row * tile_height + y, target);
        }
    }
}

fn write_in_background(app: &mut FrankApp, mut job: Job, picture: image::RgbaImage) {
    app.canvas.cam = job.camera_before;
    let path = PathBuf::from(&job.request.path);
    let format = job.request.format;
    let quality = if job.request.is_high_quality { JPEG_QUALITY_HIGH } else { JPEG_QUALITY };
    let reply = job.reply.take();
    let written = app.export_ui.written.0.clone();
    std::thread::spawn(move || {
        let size = picture.dimensions();
        let result = write_picture(&path, format, quality, picture).map(|()| BoardExported {
            path: path.display().to_string(),
            width_px: size.0,
            height_px: size.1,
        });
        let message = match &result {
            Ok(exported) => format!("Exported {} ({} × {} px)", exported.path, exported.width_px, exported.height_px),
            Err(error) => format!("Could not export the board: {error}"),
        };
        if let Some(reply) = reply {
            let response = match result {
                Ok(exported) => Response::ok(exported),
                Err(error) => Response::err(error),
            };
            // The agent may have hung up; the status line still says what happened.
            let _ = reply.send(response);
        }
        // The app only hangs up at shutdown.
        let _ = written.send(WriteResult { message });
    });
}

fn write_picture(
    path: &std::path::Path,
    format: ExportFormat,
    quality: u8,
    picture: image::RgbaImage,
) -> Result<(), String> {
    let rgb = image::DynamicImage::ImageRgba8(picture).into_rgb8();
    match format {
        ExportFormat::Png => rgb.save_with_format(path, image::ImageFormat::Png).map_err(|error| error.to_string()),
        ExportFormat::Jpeg => {
            let jpeg = encode_jpeg(&rgb, quality)?;
            std::fs::write(path, jpeg).map_err(|error| error.to_string())
        }
        ExportFormat::Pdf => {
            let jpeg = encode_jpeg(&rgb, quality)?;
            let document = pdf::one_page_with_jpeg(&jpeg, rgb.width(), rgb.height());
            std::fs::write(path, document).map_err(|error| error.to_string())
        }
        ExportFormat::Markdown | ExportFormat::PlainText | ExportFormat::Word | ExportFormat::Zip => {
            Err("a picture was expected".into())
        }
    }
}

fn encode_jpeg(rgb: &image::RgbImage, quality: u8) -> Result<Vec<u8>, String> {
    let mut jpeg = Vec::new();
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, quality);
    rgb.write_with_encoder(encoder).map_err(|error| error.to_string())?;
    Ok(jpeg)
}

fn finish(app: &mut FrankApp, job: Job, result: Result<(), String>) {
    app.canvas.cam = job.camera_before;
    if let Err(message) = result {
        match job.reply {
            Some(reply) => {
                // The agent may have hung up.
                let _ = reply.send(Response::err(message));
            }
            None => app.status = message,
        }
    }
}

fn poll_written(app: &mut FrankApp) {
    while let Ok(result) = app.export_ui.written.1.try_recv() {
        app.status = result.message;
    }
}

/// Called every frame, so a write that finished after the export screen closed still reaches the status line.
pub fn poll(app: &mut FrankApp) {
    if !is_running(app) {
        poll_written(app);
    }
}

/// The canvas menu's export entries (board as a picture, the project as one file).
pub fn menu_entries(app: &mut FrankApp, ui: &mut egui::Ui) {
    let mut picked = None;
    let mut picked_document = None;
    let mut include_boards = app.export_ui.include_boards;
    submenu(ui, "Export board", true, |ui| {
        for (label, format, is_high_quality) in EXPORT_CHOICES {
            if entry(ui, label, "") {
                picked = Some((format, is_high_quality));
            }
        }
        divider(ui);
        picked_document = document_choices(ui, &mut include_boards);
    });
    app.export_ui.include_boards = include_boards;
    if let Some((format, is_high_quality)) = picked {
        ui.close();
        export_with_dialog(app, format, is_high_quality, Vec::new());
    }
    if let Some(format) = picked_document {
        ui.close();
        export_document_with_dialog(app, format, Vec::new());
    }
    if entry(ui, "Export project…", "") {
        ui.close();
        export_project_with_dialog(app);
    }
    if entry(ui, "Import project…", "") {
        ui.close();
        import_project_with_dialog(app);
    }
    if entry(ui, "Import Notion export…", "") {
        ui.close();
        crate::import::notion::pick_and_start(app);
    }
}

const EXPORT_CHOICES: [(&str, ExportFormat, bool); 5] = [
    ("PNG", ExportFormat::Png, false),
    ("PNG, high quality", ExportFormat::Png, true),
    ("JPEG", ExportFormat::Jpeg, false),
    ("PDF", ExportFormat::Pdf, false),
    ("PDF, high quality", ExportFormat::Pdf, true),
];

/// The entries that write the board's data instead of drawing it: its words in reading order, and every file.
const DOCUMENT_CHOICES: [(&str, ExportFormat); 4] = [
    ("Words as Markdown", ExportFormat::Markdown),
    ("Words as plain text", ExportFormat::PlainText),
    ("Words as Word document", ExportFormat::Word),
    ("All files as zip", ExportFormat::Zip),
];

/// Lists [`DOCUMENT_CHOICES`] and the "Include sub-boards" switch in an open submenu and returns the format clicked.
fn document_choices(ui: &mut egui::Ui, include_boards: &mut bool) -> Option<ExportFormat> {
    let mut picked = None;
    for (label, format) in DOCUMENT_CHOICES {
        if entry(ui, label, "") {
            picked = Some(format);
        }
    }
    if toggle_entry(ui, *include_boards, "Include sub-boards") {
        *include_boards = !*include_boards;
    }
    picked
}

/// Item menu: export the selection, or the selected zone, as a picture.
pub fn selection_section(app: &mut FrankApp, ui: &mut egui::Ui) -> std::ops::ControlFlow<()> {
    let mut picked = None;
    let mut picked_document = None;
    let mut include_boards = app.export_ui.include_boards;
    submenu(ui, "Export selection", true, |ui| {
        for (label, format, is_high_quality) in EXPORT_CHOICES {
            if entry(ui, label, "") {
                picked = Some((format, is_high_quality));
            }
        }
        divider(ui);
        picked_document = document_choices(ui, &mut include_boards);
    });
    app.export_ui.include_boards = include_boards;
    if let Some((format, is_high_quality)) = picked {
        ui.close();
        export_with_dialog(app, format, is_high_quality, app.sel.items.clone());
    }
    if let Some(format) = picked_document {
        ui.close();
        export_document_with_dialog(app, format, app.sel.items.clone());
    }
    std::ops::ControlFlow::Continue(())
}

fn export_with_dialog(app: &mut FrankApp, format: ExportFormat, is_high_quality: bool, items: Vec<Id>) {
    let extension = format.extension();
    let name = app.ws.board(app.current).map_or("Board".to_owned(), |board| board.name.clone());
    let dialog = rfd::FileDialog::new()
        .set_title("Export board")
        .add_filter(extension.to_uppercase(), &[extension])
        .set_file_name(format!("{name}.{extension}"));
    let Some(path) = dialog.save_file() else { return };
    // A single selected zone exports its area with what lies in it, not the zone alone.
    let single_zone = match items.as_slice() {
        [only] if app.doc.item(*only).is_some_and(|item| matches!(item.kind, fc_core::ItemKind::Zone(_))) => {
            Some(*only)
        }
        _ => None,
    };
    let items = if single_zone.is_some() { Vec::new() } else { items };
    let request = BoardExport {
        board: app.current,
        path: path.display().to_string(),
        format,
        items,
        zone: single_zone,
        is_high_quality,
        include_boards: false,
        // The user chose this file in the save dialog, which asks before replacing one.
        overwrite: true,
    };
    start(app, request, None);
}

/// Asks where to save the board's words as a document (DR14.1.3) or every file of the board as a zip (DR14.1.4), and
/// writes it on a thread. `items` limits it to those cards; empty is the whole board. The result reaches the status
/// line when the thread is done.
fn export_document_with_dialog(app: &mut FrankApp, format: ExportFormat, items: Vec<Id>) {
    let extension = format.extension();
    let name = app.ws.board(app.current).map_or("Board".to_owned(), |board| board.name.clone());
    let stem = fc_core::kinds::page::export::file_stem(&name, "Board");
    let dialog = rfd::FileDialog::new()
        .set_title("Export board")
        .add_filter(extension.to_uppercase(), &[extension])
        .set_file_name(format!("{stem}.{extension}"));
    let Some(path) = dialog.save_file() else { return };
    // One copy of the cards for the thread, made at the click.
    let board = fc_core::export::board_document::only_items(&app.doc, &items);
    let sub_boards = if app.export_ui.include_boards { sub_boards_of(app, &board) } else { SubBoards::default() };
    let colors = app.ws.project_info(app.current).colors.clone();
    let assets_dir = fc_core::project::assets_dir(&app.root);
    let written = app.export_ui.written.0.clone();
    std::thread::spawn(move || {
        let result = fc_core::export::board_files::write_file(&board, &sub_boards, &name, format, &colors, &assets_dir, &path);
        let message = match result {
            Ok(exported) => format!("Exported {} ({} bytes)", exported.path, exported.bytes),
            Err(error) => format!("Could not export the board: {error}"),
        };
        // The app only hangs up at shutdown.
        let _ = written.send(WriteResult { message });
    });
}

/// The boards inside `board`, copied for the writer thread. The open board's own content is `app.doc`, but a board
/// inside it is stored in the workspace.
fn sub_boards_of(app: &mut FrankApp, board: &fc_core::Document) -> SubBoards {
    let current = app.current;
    app.read_workspace(|ws| {
        SubBoards::gather(current, board, |id| ws.board(id).map(|found| (found.name.clone(), found.doc.clone())))
    })
}

fn export_project_with_dialog(app: &mut FrankApp) {
    let project = app.ws.project_of(app.current);
    let name = app.ws.board(project).map_or("Project".to_owned(), |board| board.name.clone());
    let extension = fc_core::project_archive::EXTENSION;
    let dialog = rfd::FileDialog::new()
        .set_title("Export project")
        .add_filter("Frankencanvas project", &[extension])
        .set_file_name(format!("{name}.{extension}"));
    let Some(path) = dialog.save_file() else { return };
    let assets_dir = fc_core::project::assets_dir(&app.root);
    let result = app.read_workspace(|ws| fc_core::project_archive::export(ws, project, &assets_dir, &path));
    app.status = match result {
        Ok(summary) => format!("Exported {} ({} boards, {} files)", path.display(), summary.boards, summary.assets),
        Err(error) => format!("Could not export the project: {error}"),
    };
}

fn import_project_with_dialog(app: &mut FrankApp) {
    let extension = fc_core::project_archive::EXTENSION;
    let dialog = rfd::FileDialog::new().set_title("Import project").add_filter("Frankencanvas project", &[extension]);
    let Some(path) = dialog.pick_file() else { return };
    let assets_dir = fc_core::project::assets_dir(&app.root);
    let command = match fc_core::project_archive::read(&path, &assets_dir) {
        Ok(command) => command,
        Err(error) => {
            app.status = format!("Could not import {}: {error}", path.display());
            return;
        }
    };
    if let Ok(outcome) = app.dispatch(command)
        && let Some(&project) = outcome.boards.first()
    {
        app.open_board(project);
        app.status = trf("Imported {}", &[&path.display()]);
    }
}

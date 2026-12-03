//! "Extract palette" (DR5.11.3): the main colours of an image card become swatches in a row under it.
//!
//! Decoding runs on a worker thread; [`poll`] dispatches one `swatch_create` when it is done, the same command
//! the MCP tool `swatch_palette_from_image` applies.

use crate::app::FrankApp;
use crate::icons::Icon;
use fc_core::color::Color16;
use fc_core::color::extract::dominant_colors;
use fc_core::command::Command;
use fc_core::kinds::swatch::{self, ColorFormat, DEFAULT_PALETTE_SIZE, NewSwatch, SwatchCreate, SwatchStyle};
use fc_core::{AssetId, BoardId, Id, Item, ItemKind, MediaKind, Rgba, project};
use eframe::egui;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;
use crate::i18n::trf;

/// Extractions running at once. Each holds one decoded image of up to full size for a moment (a 24 MP photo is
/// ~100 MB of RGBA before the thumbnail), so two keep a burst of clicks from filling memory.
pub const MAX_JOBS: usize = 2;
/// Longest side the image is shrunk to before its colours are counted (pixels). Same as fc-mcp's tool.
pub const DECODE_SIDE: u32 = 256;

/// One extraction in flight.
pub struct PaletteJob {
    board: BoardId,
    item: Id,
    worker: JoinHandle<Result<Vec<Rgba>, String>>,
}

/// The asset whose colours "Extract palette" reads: an image or GIF card, or the top image of a stack.
pub fn source_asset(item: &Item) -> Option<&AssetId> {
    match &item.kind {
        ItemKind::Media { asset, media: MediaKind::Image | MediaKind::Gif } => Some(asset),
        ItemKind::ImageStack(stack) => stack.images.first().map(|image| &image.asset),
        _ => None,
    }
}

/// Context-menu section (listed in `menu::SELECTION_SECTIONS`): "Extract palette" on one selected image.
pub fn menu_section(app: &mut FrankApp, ui: &mut egui::Ui) -> ControlFlow<()> {
    let Some(item) = app.sel.single() else { return ControlFlow::Continue(()) };
    let is_image = app.doc.item(item).and_then(source_asset).is_some();
    let extract = |ui: &mut egui::Ui| {
        crate::widgets::menu_row(ui, crate::widgets::MenuRowKind::Default, Some(Icon::Palette), "Extract palette", "")
    };
    if is_image && extract(ui).clicked() {
        ui.close();
        start(app, item);
    }
    ControlFlow::Continue(())
}

/// Starts extracting the palette of image card `item` on the current board.
pub fn start(app: &mut FrankApp, item: Id) {
    let Some(asset) = app.doc.item(item).and_then(source_asset) else { return };
    let board = app.current;
    let jobs = &app.swatch_font_ui.palette_jobs;
    if jobs.iter().any(|job| job.board == board && job.item == item) {
        return;
    }
    if jobs.len() >= MAX_JOBS {
        app.status = "Still extracting palettes; try again in a moment".to_owned();
        return;
    }
    let path = fc_core::assets::asset_path(&project::assets_dir(&app.root), asset);
    let spawned = std::thread::Builder::new().name("fc-palette".to_owned()).spawn(move || image_colors(&path));
    match spawned {
        Ok(worker) => {
            app.swatch_font_ui.palette_jobs.push(PaletteJob { board, item, worker });
            app.status = "Extracting the palette…".to_owned();
        }
        Err(e) => app.status = format!("Could not start the palette extraction: {e}"),
    }
}

/// Turns finished extractions into swatches.
pub fn poll(app: &mut FrankApp) {
    let jobs = std::mem::take(&mut app.swatch_font_ui.palette_jobs);
    let (finished, running): (Vec<_>, Vec<_>) = jobs.into_iter().partition(|job| job.worker.is_finished());
    app.swatch_font_ui.palette_jobs = running;
    for job in finished {
        let result = job.worker.join().unwrap_or_else(|_| Err("the palette worker crashed".to_owned()));
        match result {
            Ok(colors) if colors.is_empty() => app.status = "The image has no opaque pixels".to_owned(),
            Ok(colors) => add_swatches(app, job.board, job.item, &colors),
            Err(e) => app.status = e,
        }
    }
}

fn add_swatches(app: &mut FrankApp, board: BoardId, image: Id, colors: &[Rgba]) {
    let style = SwatchStyle::Classic;
    let format = ColorFormat::Hex;
    let card_size = swatch::card_size(style, format);
    let doc = if board == app.current { Some(&app.doc) } else { app.ws.board(board).map(|b| &b.doc) };
    let at = doc.and_then(|doc| doc.item(image)).map(|item| swatch::row_under(&item.transform, card_size));
    let new_swatches = colors.iter().map(|color| NewSwatch { hex: Color16::from(*color).to_hex(), name: None });
    let create = SwatchCreate { board, colors: new_swatches.collect(), at, format, style, is_in_palette: false };
    if let Ok(outcome) = app.dispatch(Command::SwatchCreate(create)) {
        app.status = trf("Added {} swatches", &[&outcome.items.len()]);
        if board == app.current {
            app.sel.clear();
            app.sel.items = outcome.items;
        }
    }
}

/// The main colours of the image at `path` (worker thread).
fn image_colors(path: &Path) -> Result<Vec<Rgba>, String> {
    let image = image::open(path).map_err(|e| format!("Could not read {}: {e}", display_name(path)))?;
    // Only ever shrink: scaling a small image up would blend its edges into colours it doesn't have.
    let is_large = image.width().max(image.height()) > DECODE_SIDE;
    let image = if is_large { image.thumbnail(DECODE_SIDE, DECODE_SIDE) } else { image };
    Ok(dominant_colors(image.to_rgba8().as_raw(), DEFAULT_PALETTE_SIZE))
}

fn display_name(path: &Path) -> String {
    path.file_name().map(PathBuf::from).unwrap_or_default().display().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::V2;
    use fc_core::command::ItemCreate;

    #[test]
    fn extract_palette_adds_one_swatch_per_main_colour_under_the_image() {
        let dir = std::env::temp_dir().join(format!("fc-palette-test-{}", std::process::id()));
        let mut app = FrankApp::new(Some(dir.clone()));
        let assets = project::assets_dir(&app.root);
        std::fs::create_dir_all(&assets).unwrap();
        // Left half red, right half blue.
        let picture = image::RgbaImage::from_fn(8, 8, |x, _| {
            if x < 4 { image::Rgba([220, 38, 38, 255]) } else { image::Rgba([37, 99, 235, 255]) }
        });
        picture.save(assets.join("two-colours.png")).unwrap();
        let kind = ItemKind::Media { asset: "two-colours.png".into(), media: MediaKind::Image };
        let create = ItemCreate {
            board: app.current,
            kind,
            pos: Some(V2::ZERO),
            size: None,
            name: None,
            wall: None,
            index: None,
        };
        let image = app.dispatch(Command::ItemCreate(create)).unwrap().items[0];

        start(&mut app, image);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !app.swatch_font_ui.palette_jobs.is_empty() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(10));
            poll(&mut app);
        }

        let is_swatch = |item: &&Item| matches!(item.kind, ItemKind::Swatch(_));
        let swatches: Vec<&Item> = app.doc.items.iter().filter(is_swatch).collect();
        assert_eq!(swatches.len(), 2, "{}", app.status);
        let image_bottom = app.doc.item(image).unwrap().transform.aabb().max.y;
        assert!(swatches.iter().all(|swatch| swatch.transform.aabb().min.y > image_bottom), "the row sits under it");
        assert_eq!(app.sel.items.len(), 2, "the new swatches are selected");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

//! App-side work for swatches and font cards (DR5.11, DR5.12) that can't run inside a card's paint: palette
//! extraction from an image and font uploads (both on worker threads), the font library that loads faces for
//! the font cards, and the eyedropper.
//!
//! The frame loop calls [`poll`] once per frame. It picks up finished workers and turns their results into
//! Commands (`swatch_create`, `project_font_create` + `item_create`), so the UI path matches the MCP tools
//! `swatch_palette_from_image` and `font_import`.

pub mod eyedropper;
pub mod fonts;
pub mod palette;

use crate::app::FrankApp;
use eframe::egui;

/// Workers in flight. Each finishes on its own; `poll` collects them.
#[derive(Default)]
pub struct SwatchFontState {
    pub palette_jobs: Vec<palette::PaletteJob>,
    pub font_uploads: Vec<fonts::FontUpload>,
}

/// Collects finished palette extractions and font uploads, lets the font library register loaded faces, and
/// draws the eyedropper's layer while it picks.
pub fn poll(app: &mut FrankApp, ctx: &egui::Context) {
    eyedropper::show_layer(ctx);
    palette::poll(app);
    fonts::poll_uploads(app);
    let assets_dir = fc_core::project::assets_dir(&app.root);
    fonts::library(ctx).lock().register_loaded(ctx, &assets_dir);
}

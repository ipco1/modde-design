//! App-side work for swatches and fonts (DR5.11, DR5.12) that can't run inside a card's paint: palette
//! extraction from an image and font uploads (both on worker threads), the font library that loads faces for
//! font cards and Design's labels, the font picker's previews, copying the fonts a board uses into its project,
//! and the eyedropper.
//!
//! The frame loop calls [`poll`] once per frame. It picks up finished workers and turns their results into
//! Commands (`swatch_create`, `project_font_create` + `item_create`, `project_font_embed`), so the UI path matches
//! the MCP tools `swatch_palette_from_image`, `font_import` and `project_font_embed`.

pub mod carry;
pub mod eyedropper;
pub mod fonts;
pub mod palette;
pub mod previews;

use crate::app::FrankApp;
use eframe::egui;

/// Workers in flight. Each finishes on its own; `poll` collects them.
#[derive(Default)]
pub struct SwatchFontState {
    pub palette_jobs: Vec<palette::PaletteJob>,
    pub font_uploads: Vec<fonts::FontUpload>,
    pub carry: carry::CarryState,
}

/// Collects finished palette extractions and font uploads, lets the font library register loaded faces, and
/// draws the eyedropper's layer while it picks.
pub fn poll(app: &mut FrankApp, ctx: &egui::Context) {
    eyedropper::show_layer(ctx);
    palette::poll(app);
    fonts::poll_uploads(app);
    carry::poll(app, ctx);
    let assets_dir = fc_core::project::assets_dir(&app.root);
    fonts::library(ctx).lock().register_loaded(ctx, &assets_dir);
}

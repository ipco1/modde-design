//! Getting media onto the board: OS drag & drop (one or many files), clipboard paste, file picker.
//!
//! OWNER: agent `import-dnd`.

use crate::app::FrankApp;
use eframe::egui;

#[derive(Default)]
pub struct ImportState {
    /// Files currently hovering over the window (for the drop overlay).
    pub hovering: usize,
}

/// Imports files dropped on the window this frame and places them where they were dropped
/// (into a wall if dropped on one). Also handles Ctrl+V of images.
pub fn handle_os_drops(_app: &mut FrankApp, _ctx: &egui::Context) {}

/// Opens the system file picker (images, GIFs, videos; multi-select) and imports the result
/// at the center of the canvas.
pub fn open_file_dialog(_app: &mut FrankApp) {}

/// Draws the "Drop to add N files" overlay while files hover the window.
pub fn paint_drop_overlay(_app: &mut FrankApp, _ui: &mut egui::Ui, _canvas: egui::Rect) {}

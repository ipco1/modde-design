//! Floating breadcrumb over the top-left of the canvas: ← back · Project / Board / Board.
//!
//! OWNER: agent `projects-nav`.

use crate::app::FrankApp;
use eframe::egui;

pub fn show(app: &mut FrankApp, ui: &mut egui::Ui, canvas: egui::Rect) {
    let path = app.ws.path(app.current);
    let names: Vec<String> = path.iter().filter_map(|id| app.ws.board(*id).map(|b| b.name.clone())).collect();
    ui.painter().text(
        canvas.left_top() + egui::vec2(16.0, 16.0),
        egui::Align2::LEFT_TOP,
        names.join(" / "),
        egui::FontId::proportional(13.0),
        egui::Color32::DARK_GRAY,
    );
}

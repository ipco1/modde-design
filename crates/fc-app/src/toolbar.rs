//! Floating bottom toolbar over the canvas (v2/v3 island style), plus zoom pill and hint line.
//!
//! OWNER: agent `toolbar`.

use crate::app::{FrankApp, Tool};
use eframe::egui;

pub fn show(app: &mut FrankApp, ui: &mut egui::Ui, canvas: egui::Rect) {
    let area = egui::Area::new(egui::Id::unique("toolbar")).fixed_pos(canvas.center_bottom() - egui::vec2(200.0, 64.0));
    area.show(ui.ctx(), |ui| {
        ui.horizontal(|ui| {
            for (tool, _icon, name, _, _) in Tool::ALL {
                if ui.selectable_label(app.tool == tool, name).clicked() {
                    app.set_tool(tool);
                }
            }
            if ui.button("Upload").clicked() {
                crate::import::open_file_dialog(app);
            }
        });
    });
}

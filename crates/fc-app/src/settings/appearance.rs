//! Settings › Appearance (pen `GC1vh`): theme, interface scale, reduce motion, the undo and redo buttons.

use super::rows;
use crate::app::FrankApp;
use eframe::egui::Ui;
use fc_core::remote::PrefsSet;

pub fn show(app: &mut FrankApp, ui: &mut Ui) {
    let prefs = crate::prefs::get();
    let mut set = PrefsSet::default();
    // ponytail: theme cards, interface scale and reduce motion are not built yet; only today's preference is here.
    let mut shows_undo_redo = prefs.shows_undo_redo;
    rows::row(ui, "Show undo and redo buttons", "In the canvas's top-left corner.", |ui| {
        if crate::widgets::switch(ui, &mut shows_undo_redo, "").changed() {
            set.shows_undo_redo = Some(shows_undo_redo);
        }
    });
    super::apply(app, &set);
}

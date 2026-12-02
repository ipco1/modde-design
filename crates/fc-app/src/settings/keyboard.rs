//! Settings › Keyboard shortcuts (pen `QLbyW`): search, preset, restore defaults, every shortcut by group with its
//! keys; record new keys, conflicts, turn one off.

use super::rows;
use crate::app::FrankApp;
use crate::widgets::{ButtonKind, ButtonSize};
use eframe::egui::Ui;

/// The section's UI state: nothing here is saved.
#[derive(Default)]
pub struct KeyboardState {}

pub fn show(app: &mut FrankApp, ui: &mut Ui) {
    // ponytail: the list is still the old shortcuts window; rebuild it here as the pen shows.
    rows::row(ui, "Every shortcut", "Turn a shortcut off in the list.", |ui| {
        let button = crate::widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, "Open the list");
        if button.clicked() {
            app.prefs_ui.is_shortcuts_open = true;
        }
    });
}

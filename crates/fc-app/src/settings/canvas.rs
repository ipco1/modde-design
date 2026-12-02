//! Settings › Canvas (pen `uKJ4t`): how new boards start, editing (snapping, double-click, keep the tool), nudge.

use super::rows;
use crate::app::FrankApp;
use eframe::egui::Ui;
use fc_core::remote::PrefsSet;

pub fn show(app: &mut FrankApp, ui: &mut Ui) {
    let prefs = crate::prefs::get();
    let mut set = PrefsSet::default();
    // ponytail: only today's preferences are here; minimap, editing and nudge rows are not built yet.
    rows::section_title(ui, "New boards");
    let mut shows_grid = prefs.new_board_shows_grid;
    rows::row(ui, "Show the dot grid", "", |ui| {
        if crate::widgets::switch(ui, &mut shows_grid, "").changed() {
            set.new_board_shows_grid = Some(shows_grid);
        }
    });
    rows::row(ui, "Start zoom", "The zoom a new board opens with.", |ui| {
        for (label, zoom) in [("200 %", Some(2.0)), ("50 %", Some(0.5)), ("100 %", None)] {
            if crate::widgets::radio(ui, prefs.new_board_start_zoom == zoom, label).clicked() {
                set.new_board_start_zoom = Some(zoom);
            }
        }
    });
    super::apply(app, &set);
}

/// The canvas rows of the app menu's Preferences › submenu (pen `GIOVn`): snap to grid, snap to other items, keep
/// the tool after use, double-click adds a note, Nudge amount ›. The same preferences as this section's rows.
pub(crate) fn preferences_menu_rows(_app: &mut FrankApp, _ui: &mut Ui) {
    // ponytail: filled in with the Canvas section's editing preferences.
}

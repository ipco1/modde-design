//! Settings › Canvas (pen `uKJ4t`): how new boards start, editing (snapping, double-click, keep the tool), nudge.

use super::rows;
use crate::app::FrankApp;
use eframe::egui::Ui;
use fc_core::Command;
use fc_core::board::BoardCommand;
use fc_core::board_settings::BoardUpdate;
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
///
/// Snap to grid is the open board's own setting (`board_update`, as in the canvas menu) and double-click adds a
/// note is the canvas's view preference, until the Canvas section saves them as preferences.
// ponytail: Snap to other items, Keep the tool after use and Nudge amount › come with the Canvas section's
// preferences; they don't exist yet.
pub(crate) fn preferences_menu_rows(app: &mut FrankApp, ui: &mut Ui) {
    use crate::canvas::menu::toggle_entry;
    if let Some(board) = app.ws.board(app.current) {
        let snaps = board.settings.grid.snaps;
        if toggle_entry(ui, snaps, "Snap to grid") {
            let update = BoardUpdate { board: app.current, snaps_to_grid: Some(!snaps), ..Default::default() };
            if let Err(error) = app.dispatch(Command::Board(BoardCommand::Update(update))) {
                app.status = error.to_string();
            }
        }
    }
    let view = &mut app.canvas.view.prefs;
    if toggle_entry(ui, view.double_click_creates_note, "Double-click adds a note") {
        view.double_click_creates_note = !view.double_click_creates_note;
    }
    crate::widgets::menu_separator(ui);
}

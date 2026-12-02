//! Settings › Canvas (pen `uKJ4t`): how new boards start (dot grid, start zoom, minimap), editing (snap to grid, snap
//! to other items, double-click adds a note, keep the tool after use) and the nudge steps. The app menu's
//! Preferences › shows the editing switches and Nudge amount › too ([`preferences_menu_rows`]).
//!
//! MCP parity: every row is a preference (`prefs_set`: `new_board_shows_grid`, `new_board_start_zoom`,
//! `shows_minimap`, `new_board_snaps_to_grid`, `snaps_to_items`, `double_click_adds_note`, `keeps_tool_after_use`,
//! `nudge_small_px`, `nudge_big_px`). Snap to grid also sets the open board's own setting through `board_update`
//! (`snaps_to_grid`), the same command as the View menu's switch.

use super::rows;
use crate::app::FrankApp;
use crate::prefs::{MAX_NUDGE, MIN_NUDGE, Prefs};
use crate::widgets::{self, SelectOption};
use eframe::egui::{self, Ui};
use fc_core::Command;
use fc_core::board::BoardCommand;
use fc_core::board_settings::BoardUpdate;
use fc_core::remote::PrefsSet;

/// Width of a select (pen: 160 px) and of a nudge field (pen: 64 px).
const SELECT_WIDTH: f32 = 160.0;
const NUDGE_FIELD_WIDTH: f32 = 64.0;
/// The switch's track (`switch/*`: 28 × 16).
const SWITCH_TRACK: egui::Vec2 = egui::vec2(28.0, 16.0);
/// Units a nudge field moves per point of a drag.
const NUDGE_DRAG_SPEED: f64 = 0.1;

/// Start zoom of new boards: fitted to their content (`None`) or a fixed zoom.
const START_ZOOMS: [SelectOption<'static, Option<StartZoom>>; 4] = [
    SelectOption { value: None, label: "Fit the content" },
    SelectOption { value: Some(StartZoom::Half), label: "50 %" },
    SelectOption { value: Some(StartZoom::Actual), label: "100 %" },
    SelectOption { value: Some(StartZoom::Double), label: "200 %" },
];

/// The fixed start zooms the select offers.
// ponytail: the pen shows only "Fit the content"; 50, 100 and 200 % are the zooms the old Preferences window had.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StartZoom {
    Half,
    Actual,
    Double,
}

impl StartZoom {
    fn zoom(self) -> f32 {
        match self {
            StartZoom::Half => 0.5,
            StartZoom::Actual => 1.0,
            StartZoom::Double => 2.0,
        }
    }

    /// The select's choice for a saved zoom; a zoom set over MCP that isn't one of them is `Err` with its label.
    fn from_zoom(zoom: f32) -> Result<Self, String> {
        let choices = [StartZoom::Half, StartZoom::Actual, StartZoom::Double];
        let found = choices.into_iter().find(|choice| (choice.zoom() - zoom).abs() < 0.001);
        found.ok_or_else(|| format!("{:.0} %", zoom * 100.0))
    }
}

/// Pairs Preferences › Nudge amount › offers (small step, big step, world units).
// ponytail: the pen names the submenu but doesn't draw it; these steps are my call (Figma's 1 and 10 first).
const NUDGE_PRESETS: [(f32, f32, &str); 4] =
    [(1.0, 10.0, "1 and 10 px"), (2.0, 20.0, "2 and 20 px"), (4.0, 40.0, "4 and 40 px"), (8.0, 80.0, "8 and 80 px")];

pub fn show(app: &mut FrankApp, ui: &mut Ui) {
    let prefs = crate::prefs::get();
    let mut set = PrefsSet::default();

    rows::section_title(ui, "New boards");
    switch_row(ui, "Show the dot grid", "", prefs.new_board_shows_grid, &mut set.new_board_shows_grid);
    start_zoom_row(ui, prefs.new_board_start_zoom, &mut set);
    switch_row(ui, "Show the minimap", "", prefs.shows_minimap, &mut set.shows_minimap);

    rows::section_title(ui, "Editing");
    let snaps_to_grid = snaps_to_grid(app, &prefs);
    let mut snap_change = None;
    let grid_description = "Items line up on the dot grid when you move them.";
    switch_row(ui, "Snap to grid", grid_description, snaps_to_grid, &mut snap_change);
    let items_description = "Shows guides and lines up edges and centres.";
    switch_row(ui, "Snap to other items", items_description, prefs.snaps_to_items, &mut set.snaps_to_items);
    let double_click = prefs.double_click_adds_note;
    switch_row(ui, "Double-click adds a note", "", double_click, &mut set.double_click_adds_note);
    let tool_description = "Draw several notes or shapes in a row.";
    let keeps_tool = prefs.keeps_tool_after_use;
    switch_row(ui, "Keep the tool after use", tool_description, keeps_tool, &mut set.keeps_tool_after_use);
    nudge_row(ui, &prefs, &mut set);

    super::apply(app, &set);
    if let Some(snaps) = snap_change {
        set_snap_to_grid(app, snaps);
    }
}

/// A row with a switch; a flip writes the new value into `change`.
fn switch_row(ui: &mut Ui, label: &str, description: &str, is_on: bool, change: &mut Option<bool>) {
    let mut value = is_on;
    rows::row(ui, label, description, |ui| {
        if row_switch(ui, &mut value).changed() {
            *change = Some(value);
        }
    });
}

/// The kit's switch, taking only its 28 × 16 track in the row's layout, so a row without a description is as tall
/// as the pen's (12 + 16 + 12): the kit's switch reserves a 24 px field height. Its click area stays 24 tall.
fn row_switch(ui: &mut Ui, is_on: &mut bool) -> egui::Response {
    let (track, _) = ui.allocate_exact_size(SWITCH_TRACK, egui::Sense::hover());
    let area = egui::Rect::from_center_size(track.center(), egui::vec2(SWITCH_TRACK.x, crate::theme::FIELD_HEIGHT));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
    widgets::switch(&mut child, is_on, "")
}

fn start_zoom_row(ui: &mut Ui, saved: Option<f32>, set: &mut PrefsSet) {
    let current = saved.map(StartZoom::from_zoom);
    rows::row(ui, "Start zoom", "", |ui| {
        let mut picked = match &current {
            None => None,
            Some(Ok(choice)) => Some(*choice),
            Some(Err(_)) => Some(StartZoom::Actual),
        };
        let custom_label = match &current {
            Some(Err(label)) => Some(label.as_str()),
            _ => None,
        };
        let response = match custom_label {
            // A zoom an agent set that isn't one of the choices still reads as itself.
            Some(label) => custom_start_zoom(ui, label, &mut picked),
            None => widgets::select(ui, "fc-settings-start-zoom", &mut picked, &START_ZOOMS, SELECT_WIDTH),
        };
        if response.changed() {
            set.new_board_start_zoom = Some(picked.map(StartZoom::zoom));
        }
    });
}

/// The start zoom select while it shows a zoom that isn't one of its choices.
fn custom_start_zoom(ui: &mut Ui, label: &str, picked: &mut Option<StartZoom>) -> egui::Response {
    let mut chosen = None;
    let mut response = widgets::select_menu(ui, "fc-settings-start-zoom", label, SELECT_WIDTH, |ui| {
        for option in &START_ZOOMS {
            if widgets::menu_row(ui, widgets::MenuRowKind::Default, None, option.label, "").clicked() {
                chosen = Some(option.value);
                ui.close();
            }
        }
    });
    if let Some(value) = chosen {
        *picked = value;
        response.mark_changed();
    }
    response
}

/// Nudge: the small step and the big step, each a number field ("1 px", "10 px").
fn nudge_row(ui: &mut Ui, prefs: &Prefs, set: &mut PrefsSet) {
    let description = "Arrow keys move by the small step; with Shift, by the big one.";
    rows::row(ui, "Nudge", description, |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        // Right to left: the big step's field is added first so it sits on the right, as in the pen.
        let mut big = prefs.nudge_big_px;
        if nudge_field(ui, &mut big).changed() {
            set.nudge_big_px = Some(big);
        }
        let mut small = prefs.nudge_small_px;
        if nudge_field(ui, &mut small).changed() {
            set.nudge_small_px = Some(small);
        }
    });
}

fn nudge_field(ui: &mut Ui, value: &mut f32) -> egui::Response {
    let drag = egui::DragValue::new(value)
        .range(MIN_NUDGE..=MAX_NUDGE)
        .speed(NUDGE_DRAG_SPEED)
        .custom_formatter(|step, _| step_label(step))
        .custom_parser(parse_step);
    widgets::drag_value(ui, drag, NUDGE_FIELD_WIDTH)
}

/// "1 px", "0.5 px": whole steps without decimals, as the pen writes them.
fn step_label(step: f64) -> String {
    if step.fract().abs() < 1e-6 {
        return format!("{step:.0} px");
    }
    format!("{step:.1} px")
}

/// A typed step, with or without its "px".
fn parse_step(text: &str) -> Option<f64> {
    let number = text.trim().trim_end_matches("px").trim();
    number.parse::<f64>().ok().filter(|step| step.is_finite())
}

/// Whether moves snap to the grid, as the row shows it: the open board's own setting, or the preference for new
/// boards while no board is open.
fn snaps_to_grid(app: &FrankApp, prefs: &Prefs) -> bool {
    app.ws.board(app.current).map_or(prefs.new_board_snaps_to_grid, |board| board.settings.grid.snaps)
}

/// Snap to grid from Settings or the app menu: the preference for new boards, and the open board's setting.
fn set_snap_to_grid(app: &mut FrankApp, snaps: bool) {
    let set = PrefsSet { new_board_snaps_to_grid: Some(snaps), ..Default::default() };
    super::apply(app, &set);
    if app.ws.board(app.current).is_none() {
        return;
    }
    let update = BoardUpdate { board: app.current, snaps_to_grid: Some(snaps), ..Default::default() };
    if let Err(error) = app.dispatch(Command::Board(BoardCommand::Update(update))) {
        app.status = error.to_string();
    }
}

/// The canvas rows of the app menu's Preferences › submenu (pen `GIOVn`): Snap to grid, Snap to other items, Keep
/// the tool after use, Double-click adds a note, then Nudge amount ›. The same preferences as this section's rows.
// ponytail: the pen puts Nudge amount › under Theme ›; the top bar calls this once, above its own rows, so it sits
// here until the top bar has a second hook (requested from the lead).
pub(crate) fn preferences_menu_rows(app: &mut FrankApp, ui: &mut Ui) {
    use crate::canvas::menu::toggle_entry;
    let prefs = crate::prefs::get();
    if toggle_entry(ui, snaps_to_grid(app, &prefs), "Snap to grid") {
        set_snap_to_grid(app, !snaps_to_grid(app, &prefs));
        ui.close();
    }
    let mut set = PrefsSet::default();
    if toggle_entry(ui, prefs.snaps_to_items, "Snap to other items") {
        set.snaps_to_items = Some(!prefs.snaps_to_items);
    }
    if toggle_entry(ui, prefs.keeps_tool_after_use, "Keep the tool after use") {
        set.keeps_tool_after_use = Some(!prefs.keeps_tool_after_use);
    }
    if toggle_entry(ui, prefs.double_click_adds_note, "Double-click adds a note") {
        set.double_click_adds_note = Some(!prefs.double_click_adds_note);
    }
    nudge_amount_menu(ui, &prefs, &mut set);
    if set != PrefsSet::default() {
        super::apply(app, &set);
        ui.close();
    }
    crate::widgets::menu_separator(ui);
}

/// Nudge amount ›: the step pairs, the current one checked.
fn nudge_amount_menu(ui: &mut Ui, prefs: &Prefs, set: &mut PrefsSet) {
    crate::canvas::menu::submenu(ui, "Nudge amount", true, |ui| {
        for (small, big, label) in NUDGE_PRESETS {
            let is_current = prefs.nudge_small_px == small && prefs.nudge_big_px == big;
            if crate::canvas::menu::toggle_entry(ui, is_current, label) {
                set.nudge_small_px = Some(small);
                set.nudge_big_px = Some(big);
            }
        }
    });
}

#[cfg(test)]
#[path = "section_harness.rs"]
pub(super) mod harness;
#[cfg(test)]
#[path = "canvas_tests.rs"]
mod tests;

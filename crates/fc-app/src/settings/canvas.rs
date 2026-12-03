//! Settings › Canvas (pen `uKJ4t`): how new boards start (dot grid, start zoom, minimap, template suggestions),
//! editing (snap to grid, snap to other items, double-click adds a note, keep the tool after use, avoid overlaps),
//! the nudge steps and the helpers (DR18: suggest a page for long notes, suggest to-do list titles, the bin for done
//! tasks). The app menu's Preferences › shows the editing switches ([`preferences_menu_rows`]) and Nudge amount ›
//! ([`preferences_menu_nudge_row`]) too.
//!
//! MCP parity: every row is a preference (`prefs_set`: `new_board_shows_grid`, `new_board_start_zoom`,
//! `shows_minimap`, `new_board_snaps_to_grid`, `snaps_to_items`, `double_click_adds_note`, `keeps_tool_after_use`,
//! `avoids_overlaps`, `nudge_small_px`, `nudge_big_px`, `suggests_page_for_long_notes`, `suggests_todo_title`,
//! `shows_done_tasks_bin`, `offers_synced_copy_on_duplicate`, `draws_with_ink_effect`, `draws_with_magnet`,
//! `slide_transition`). Two rows also live with the projects: Snap to grid sets the open board's own setting
//! through `board_update` (`snaps_to_grid`), the same command as the View menu's switch, and Suggest templates is the
//! workspace's `template_suggestions_set`, the same command as the suggestions' "Don't suggest".

use super::rows;
use crate::app::FrankApp;
use crate::prefs::{MAX_NUDGE, MIN_NUDGE, Prefs, SlideTransition};
use crate::widgets::{self, SelectOption};
use eframe::egui::{self, Ui};
use fc_core::Command;
use fc_core::board::BoardCommand;
use fc_core::board_settings::BoardUpdate;
use fc_core::remote::PrefsSet;
use fc_core::templates::{TemplateCommand, TemplateSuggestionsSet};

/// Width of a select (pen: 160 px) and of a nudge field (pen: 64 px).
const SELECT_WIDTH: f32 = 160.0;
const NUDGE_FIELD_WIDTH: f32 = 64.0;
/// Units a nudge field moves per point of a drag.
const NUDGE_DRAG_SPEED: f64 = 0.1;

/// Start zoom of new boards: fitted to their content (`None`) or a fixed zoom.
const START_ZOOMS: [SelectOption<'static, Option<StartZoom>>; 4] = [
    SelectOption { value: None, label: "Fit the content" },
    SelectOption { value: Some(StartZoom::Half), label: "50 %" },
    SelectOption { value: Some(StartZoom::Actual), label: "100 %" },
    SelectOption { value: Some(StartZoom::Double), label: "200 %" },
];

/// How a presentation moves between slides (DR13.3).
// ponytail: the pen has no Presenting section; the select and its words are mine.
const SLIDE_TRANSITIONS: [SelectOption<'static, SlideTransition>; 3] = [
    SelectOption { value: SlideTransition::Glide, label: "Glide" },
    SelectOption { value: SlideTransition::Fade, label: "Fade" },
    SelectOption { value: SlideTransition::Cut, label: "Cut" },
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
    // ponytail: the pen's Canvas page has no row for template suggestions, nor for Avoid overlaps and the Helpers
    // section below; they copy its switch rows, and the strings are mine.
    let mut suggestion_change = None;
    let templates_description = "Empty boards offer a few templates to start from.";
    let suggests = app.ws.templates.suggests_templates;
    switch_row(ui, "Suggest templates", templates_description, suggests, &mut suggestion_change);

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
    let overlaps_description = "Growing cards push the cards below them.";
    let avoids = prefs.avoids_overlaps;
    switch_row(ui, "Avoid overlaps", overlaps_description, avoids, &mut set.avoids_overlaps);
    nudge_row(ui, &prefs, &mut set);

    helper_rows(ui, &prefs, &mut set);
    if crate::design::is_design_board(app) {
        design_rows(ui, &prefs, &mut set);
    }
    drawing_and_presenting_rows(ui, &prefs, &mut set);

    super::apply(app, &set);
    if let Some(snaps) = snap_change {
        set_snap_to_grid(app, snaps);
    }
    if let Some(is_on) = suggestion_change {
        set_template_suggestions(app, is_on);
    }
}

fn design_rows(ui: &mut Ui, prefs: &Prefs, set: &mut PrefsSet) {
    // ponytail: the three Design-only switches share a group, not shown on Draft boards.
    rows::section_title(ui, "Design preferences");
    switch_row(
        ui,
        "Snap to pixel grid",
        "Round moves and sizes to whole pixels.",
        prefs.snaps_to_pixels,
        &mut set.snaps_to_pixels,
    );
    switch_row(
        ui,
        "Highlight layers on hover",
        "Show an outline around the hovered layer.",
        prefs.highlights_design_layers,
        &mut set.highlights_design_layers,
    );
    switch_row(
        ui,
        "Ctrl+click opens the context menu",
        "Use secondary click without a mouse button.",
        prefs.opens_context_menu_on_ctrl_click,
        &mut set.opens_context_menu_on_ctrl_click,
    );
}

/// Helpers: the small suggestions the board makes while you work.
fn helper_rows(ui: &mut Ui, prefs: &Prefs, set: &mut PrefsSet) {
    rows::section_title(ui, "Helpers");
    let words = fc_core::arrange::convert::PAGE_SUGGESTION_WORDS;
    let page_description = format!("A note over {words} words offers to become a page.");
    let suggests_page = prefs.suggests_page_for_long_notes;
    let page_change = &mut set.suggests_page_for_long_notes;
    switch_row(ui, "Suggest a page for long notes", &page_description, suggests_page, page_change);
    let title_description = "An untitled list offers a title made from its tasks.";
    let suggests_title = prefs.suggests_todo_title;
    switch_row(ui, "Suggest to-do list titles", title_description, suggests_title, &mut set.suggests_todo_title);
    let bin_description = "To-do lists show a bin that deletes their done tasks.";
    let shows_bin = prefs.shows_done_tasks_bin;
    switch_row(ui, "Bin for done tasks", bin_description, shows_bin, &mut set.shows_done_tasks_bin);
    let copy_description = "Duplicating cards asks if you want synced copies, which change together.";
    let offers_copy = prefs.offers_synced_copy_on_duplicate;
    let copy_change = &mut set.offers_synced_copy_on_duplicate;
    switch_row(ui, "Offer a synced copy when you duplicate", copy_description, offers_copy, copy_change);
}

/// What draw mode starts with, and how a presentation moves between slides.
// ponytail: the pen's Canvas page has neither section; they copy its switch and select rows.
fn drawing_and_presenting_rows(ui: &mut Ui, prefs: &Prefs, set: &mut PrefsSet) {
    rows::section_title(ui, "Drawing");
    let ink_description = "The pencil thins as you draw faster. The draw bar can still turn it off.";
    switch_row(ui, "Ink effect", ink_description, prefs.draws_with_ink_effect, &mut set.draws_with_ink_effect);
    let magnet_description = "A new drawing sticks to the card under it. The draw bar can still turn it off.";
    switch_row(ui, "Drawing magnet", magnet_description, prefs.draws_with_magnet, &mut set.draws_with_magnet);

    rows::section_title(ui, "Presenting");
    let description = "How the view moves from one slide to the next. Reduce motion always cuts.";
    rows::row(ui, "Slide transition", description, |ui| {
        let mut picked = prefs.slide_transition;
        let select = widgets::select(ui, "fc-settings-slide-transition", &mut picked, &SLIDE_TRANSITIONS, SELECT_WIDTH);
        if select.changed() {
            set.slide_transition = Some(picked);
        }
    });
}

/// Suggest templates: the workspace's own setting (every project in this folder), the same command as the
/// suggestions' "Don't suggest".
fn set_template_suggestions(app: &mut FrankApp, is_on: bool) {
    let set = TemplateSuggestionsSet { is_on };
    if let Err(error) = app.dispatch(Command::Template(TemplateCommand::SuggestionsSet(set))) {
        app.status = error.to_string();
    }
}

/// A row with a switch; a flip writes the new value into `change`.
fn switch_row(ui: &mut Ui, label: &str, description: &str, is_on: bool, change: &mut Option<bool>) {
    let mut value = is_on;
    rows::row(ui, label, description, |ui| {
        if rows::switch(ui, &mut value).changed() {
            *change = Some(value);
        }
    });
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
/// the tool after use, Double-click adds a note, then a separator. The same preferences as this section's rows.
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
    if set != PrefsSet::default() {
        super::apply(app, &set);
        ui.close();
    }
    crate::widgets::menu_separator(ui);
}

/// Preferences › Nudge amount › (pen `GIOVn`, right under Theme ›): the step pairs, the current one checked.
pub(crate) fn preferences_menu_nudge_row(app: &mut FrankApp, ui: &mut Ui) {
    let prefs = crate::prefs::get();
    let mut set = PrefsSet::default();
    nudge_amount_menu(ui, &prefs, &mut set);
    if set != PrefsSet::default() {
        super::apply(app, &set);
        ui.close();
    }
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

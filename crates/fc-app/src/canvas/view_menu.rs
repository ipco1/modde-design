//! The background part of the canvas context menu (DR3.6): select all, View › (grid, snap, minimap,
//! double-click-to-note), the board's background colour, Present ›, and the upload placeholder that Add › makes.
//!
//! Shown when the right-click was on empty canvas. Board changes go through `BoardUpdate` (MCP `board_update`),
//! the selection through the same path as `selection_set`, and the view toggles are MCP `view_set` fields.

use super::emit;
use super::menu::submenu;
use super::hit::hit_at;
use crate::app::FrankApp;
use crate::color_picker;
use crate::icons::Icon;
use crate::widgets::{self, MenuRowKind, TooltipExt};
use eframe::egui;
use fc_core::board::BoardCommand;
use fc_core::board_settings::{Background, BoardUpdate};
use fc_core::color::ColorRef;
use fc_core::color::palette::PaletteColor;
use fc_core::kinds::file::Attachment;
use fc_core::{Command, ItemKind, V2, command};
use crate::i18n::tr;

/// The menu section, after Paste and Add › (pen X-01, `docs/design/menus-and-bars.md`, Draft · empty canvas):
/// Select all, View ›, Board background ›, Present ›, then the board's own entries and Import and export ›.
/// Preferences live in the app menu.
pub fn show(app: &mut FrankApp, ui: &mut egui::Ui) {
    let point = app.canvas.menu_world;
    if hit_at(app, point).is_some() {
        return;
    }
    if row(ui, None, "Select all", "Ctrl+A").clicked() {
        select_all(app);
        ui.close();
    }
    menu_separator(ui);
    submenu(ui, "View", true, |ui| view_rows(app, ui));
    submenu(ui, "Board background", true, |ui| background_menu(app, ui));
    submenu(ui, "Present", true, |ui| crate::present::menu_rows(app, ui));
    menu_separator(ui);
    crate::boards::space_card::link_menu(app, ui, point);
    if row(ui, None, "Board settings…", "").clicked() {
        ui.close();
        crate::boards::open_settings(app, app.current);
    }
    if row(ui, None, "Templates…", "").clicked() {
        ui.close();
        crate::templates::open_library(app);
    }
    // ponytail: the kit's X-01 has no export rows; Export board ›, Export project… and Import project… share one
    // submenu so the top level stays at the kit's length.
    submenu(ui, "Import and export", true, |ui| crate::board_export::menu_entries(app, ui));
}

/// View ›: the board's grid and snap, the minimap, double-click adds a note.
fn view_rows(app: &mut FrankApp, ui: &mut egui::Ui) {
    if crate::design::is_design_board(app) {
        let prefs = crate::prefs::get();
        let toggle = |ui: &mut egui::Ui, is_on, label, shortcut| {
            let kind = if is_on { MenuRowKind::Checked } else { MenuRowKind::Unchecked };
            widgets::menu_row(ui, kind, None, label, shortcut).clicked()
        };
        if toggle(ui, prefs.shows_rulers, "Rulers", "Shift+R") {
            crate::design::overlay::toggle_rulers(app);
        }
        if toggle(ui, prefs.shows_pixel_grid, "Pixel grid", "Ctrl+'") {
            crate::design::overlay::toggle_pixel_grid(app);
        }
        if toggle(ui, prefs.shows_pixel_preview, "Pixel preview", "") {
            let set = fc_core::remote::PrefsSet { shows_pixel_preview: Some(!prefs.shows_pixel_preview), ..Default::default() };
            crate::settings::apply(app, &set);
        }
        if toggle(ui, prefs.shows_design_outlines, "Outlines", "Ctrl+Shift+O") {
            crate::design::overlay::toggle_outlines(app);
        }
    }
    board_toggles(app, ui);
    let are_comments_shown = !app.canvas.view.are_comments_hidden;
    if toggle_row(ui, are_comments_shown, "Show comments").clicked() {
        // View only, like `view_set comments_hidden`; the threads stay on the board.
        app.canvas.view.are_comments_hidden = are_comments_shown;
    }
    let is_panel_open = app.canvas.view.comments_panel.is_open;
    if toggle_row(ui, is_panel_open, "Comments panel").clicked() {
        // View only; the list itself is `comment_list`.
        app.canvas.view.comments_panel.is_open = !is_panel_open;
    }
    let is_minimap_shown = app.canvas.view.prefs.is_minimap_shown;
    if toggle_row(ui, is_minimap_shown, "Show minimap").clicked() {
        // A saved preference, the same as Settings › Canvas's row (`prefs_set shows_minimap`).
        super::set_minimap_shown(app, !is_minimap_shown);
    }
    let creates_note = app.canvas.view.prefs.double_click_creates_note;
    if toggle_row(ui, creates_note, "Double-click adds a note").clicked() {
        // A saved preference, the same as Settings › Canvas's row (`prefs_set double_click_adds_note`).
        app.canvas.view.prefs.double_click_creates_note = !creates_note;
        let set = fc_core::remote::PrefsSet { double_click_adds_note: Some(!creates_note), ..Default::default() };
        crate::settings::apply(app, &set);
    }
}

/// A plain menu row (`MenuItem/default`).
fn row(ui: &mut egui::Ui, icon: Option<Icon>, label: &str, shortcut: &str) -> egui::Response {
    widgets::menu_row(ui, MenuRowKind::Default, icon, label, shortcut)
}

/// A row that shows a check mark while `is_on` (`MenuItem/checked`). The menu stays open, so the mark is seen.
fn toggle_row(ui: &mut egui::Ui, is_on: bool, label: &str) -> egui::Response {
    let kind = if is_on { MenuRowKind::Checked } else { MenuRowKind::Unchecked };
    widgets::menu_row(ui, kind, None, label, "")
}

/// A hairline between groups of rows, 4 px above and below.
fn menu_separator(ui: &mut egui::Ui) {
    if widgets::overlay::is_dark_menu(ui) {
        widgets::menu_separator(ui);
        return;
    }
    ui.add_space(4.0);
    widgets::separator(ui);
    ui.add_space(4.0);
}

/// Selects every item on the board (cards in walls too), except comment cards while the view hides them.
pub fn select_all(app: &mut FrankApp) {
    let ids = app.doc.items.iter().map(|item| item.id).collect();
    app.sel.items = super::hit::without_hidden_comments(app, ids);
    app.sel.link = None;
}

/// An empty file card at `point` that a file can be dropped or picked into later (DR3.6, DR5.7.3).
pub(super) fn add_upload_placeholder(app: &mut FrankApp, point: V2) {
    let create = command::ItemCreate {
        board: app.current,
        kind: ItemKind::File(Attachment::default()),
        pos: Some(point),
        size: None,
        name: None,
        wall: None,
        index: None,
    };
    if let Ok(outcome) = app.dispatch(Command::ItemCreate(create))
        && let Some(&id) = outcome.items.first()
    {
        app.sel.set(id);
    }
}

/// "Default" and the colour picker. A picked colour becomes the board's background right away.
fn background_menu(app: &mut FrankApp, ui: &mut egui::Ui) {
    let Some(board) = app.ws.board(app.current) else { return };
    let current = board.settings.background.clone();
    if ui.selectable_label(current == Background::Default, tr("Default")).clicked() {
        update_board(app, BoardUpdate { background: Some(Background::Default), ..board_update(app) });
        ui.close();
    }
    let mut color = match current {
        Background::Color { color } => color,
        // The picker needs a starting colour; grey is the closest to the default board.
        Background::Default | Background::Image { .. } => ColorRef::Palette { name: PaletteColor::Grey },
    };
    let project = app.ws.project_info(app.current).clone();
    if color_picker::pick(ui, &mut color, &project) {
        update_board(app, BoardUpdate { background: Some(Background::Color { color }), ..board_update(app) });
    }
}

/// "Show grid" and "Snap to grid", the board's own settings (DR2.6.2, DR2.6.3).
fn board_toggles(app: &mut FrankApp, ui: &mut egui::Ui) {
    let Some(board) = app.ws.board(app.current) else { return };
    let grid = board.settings.grid;
    if toggle_row(ui, grid.is_shown, "Show grid").clicked() {
        update_board(app, BoardUpdate { grid_shown: Some(!grid.is_shown), ..board_update(app) });
    }
    let snap = toggle_row(ui, grid.snaps, "Snap to grid").tooltip("Hold Ctrl while dragging to switch it");
    if snap.clicked() {
        update_board(app, BoardUpdate { snaps_to_grid: Some(!grid.snaps), ..board_update(app) });
    }
}

/// A `BoardUpdate` of the open board that changes nothing yet.
fn board_update(app: &FrankApp) -> BoardUpdate {
    BoardUpdate { board: app.current, ..Default::default() }
}

fn update_board(app: &mut FrankApp, update: BoardUpdate) {
    emit(app, Command::Board(BoardCommand::Update(update)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn select_all_selects_every_item_and_drops_the_link() {
        let dir = std::env::temp_dir().join(format!("fc-view-menu-test-{}", std::process::id()));
        let mut app = FrankApp::new(Some(dir));
        app.sel.link = Some(1);
        select_all(&mut app);
        assert_eq!(app.sel.items.len(), app.doc.items.len());
        assert_eq!(app.sel.link, None);
    }

    #[test]
    fn the_upload_placeholder_is_an_empty_file_card_at_the_point() {
        let dir = std::env::temp_dir().join(format!("fc-view-menu-placeholder-{}", std::process::id()));
        let mut app = FrankApp::new(Some(dir));
        add_upload_placeholder(&mut app, fc_core::v2(321.0, -40.0));
        let id = app.sel.single().unwrap();
        let item = app.doc.item(id).unwrap();
        assert!(matches!(&item.kind, ItemKind::File(file) if file.asset.is_none()));
        assert_eq!(item.transform.pos, fc_core::v2(321.0, -40.0));
    }
}

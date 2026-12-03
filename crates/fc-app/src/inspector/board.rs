//! The panel with nothing selected (`RightPanel/Draft/none`, D-02): the open board's name, kind and item count,
//! its background, its grid and the view toggles.
//!
//! Board changes are one `BoardUpdate` each (MCP `board_update`). The minimap and double-click toggles are view
//! preferences (UI state, MCP `view_set`).

use super::{color_field, header, hex, popover, section};
use crate::app::FrankApp;
use crate::canvas::{self, menu};
use crate::color_picker;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, BadgeKind, IconButtonSize, TooltipExt};
use eframe::egui;
use fc_core::board::BoardCommand;
use fc_core::board_settings::{Background, BoardUpdate, MAX_GRID_SIZE, MIN_GRID_SIZE};
use fc_core::color::ColorRef;
use fc_core::color::palette::{PaletteColor, Theme};
use fc_core::{BoardId, BoardKind, Command};

/// Step of the grid size field (world units), so cells stay on the 4 px grid.
const GRID_STEP: f64 = 4.0;

/// What the panel shows about the open board, read once per frame.
struct Shown {
    board: BoardId,
    name: String,
    kind: BoardKind,
    background: Background,
    grid: fc_core::board_settings::Grid,
    /// The background field's chip and text.
    background_chip: egui::Color32,
    background_text: String,
}

pub(super) fn panel(app: &mut FrankApp, ui: &mut egui::Ui) {
    let Some(shown) = read(app) else { return };
    let subtitle = format!("{} · {}", kind_name(shown.kind), super::kind_count("Item", app.doc.items.len()));
    let mut updates: Vec<BoardUpdate> = Vec::new();
    header(ui, &shown.name, &subtitle, |ui| board_menu(app, ui, shown.board));
    section(ui, "Background", |ui| background_row(app, ui, &shown, &mut updates));
    section(ui, "Grid", |ui| grid_rows(ui, &shown, &mut updates));
    section(ui, "View", |ui| view_rows(app, ui));
    for update in updates {
        canvas::emit(app, Command::Board(BoardCommand::Update(update)));
    }
}

fn read(app: &FrankApp) -> Option<Shown> {
    let board = app.ws.board(app.current)?;
    let background = &board.settings.background;
    let (background_chip, background_text) = background_look(background, app.ws.project_info(app.current));
    Some(Shown {
        board: app.current,
        name: board.name.clone(),
        kind: board.kind,
        background: background.clone(),
        grid: board.settings.grid,
        background_chip,
        background_text,
    })
}

fn kind_name(kind: BoardKind) -> &'static str {
    match kind {
        BoardKind::Board => "Board",
        BoardKind::Folder => "Folder",
        BoardKind::Design => "Design space",
        BoardKind::Pages => "Documents",
    }
}

fn update(board: BoardId) -> BoardUpdate {
    BoardUpdate { board, ..Default::default() }
}

/// The header's "…" menu: the full settings window (icon, colour, background image, start zoom), the link, and
/// saving the board as a template.
fn board_menu(app: &mut FrankApp, ui: &mut egui::Ui, board: BoardId) {
    if menu::entry(ui, "Board settings…", "") {
        crate::boards::open_settings(app, board);
        ui.close();
    }
    if menu::entry(ui, "Copy link", "") {
        let ctx = ui.ctx().clone();
        crate::boards::copy_link(app, &ctx, board);
        ui.close();
    }
    if menu::entry(ui, "Save as template…", "") {
        crate::templates::open_save_dialog(app, board);
        ui.close();
    }
}

/// The background colour field; a click opens the palette, the "−" goes back to the default background.
fn background_row(app: &mut FrankApp, ui: &mut egui::Ui, shown: &Shown, updates: &mut Vec<BoardUpdate>) {
    let is_default = shown.background == Background::Default;
    ui.horizontal(|ui| {
        let reset_width = if is_default { 0.0 } else { theme::ICON_BUTTON_SIZE + ui.spacing().item_spacing.x };
        let width = ui.available_width() - reset_width;
        let field = color_field(ui, shown.background_chip, &shown.background_text, None, width);
        let field = field.tooltip("Background colour");
        popover(&field, |ui| background_picker(app, ui, shown, updates));
        if is_default {
            return;
        }
        let reset = widgets::icon_button(ui, Icon::X, IconButtonSize::Small, false, "Use the default background");
        if reset.clicked() {
            updates.push(BoardUpdate { background: Some(Background::Default), ..update(shown.board) });
        }
    });
}

/// The chip colour and the text of the background field.
fn background_look(background: &Background, project: &fc_core::project_info::ProjectInfo) -> (egui::Color32, String) {
    match background {
        Background::Default => (theme::bg_canvas(), "Default".to_owned()),
        Background::Color { color } => {
            let fill = color.fill(Theme::Light, &project.colors);
            (theme::color(fill, 1.0), hex(fill))
        }
        Background::Image { .. } => (theme::bg_pressed(), "Image".to_owned()),
    }
}

fn background_picker(app: &mut FrankApp, ui: &mut egui::Ui, shown: &Shown, updates: &mut Vec<BoardUpdate>) {
    let is_default = shown.background == Background::Default;
    if menu::toggle_entry(ui, is_default, "Default") && !is_default {
        updates.push(BoardUpdate { background: Some(Background::Default), ..update(shown.board) });
    }
    // The palette needs a starting colour; with none chosen yet it starts on grey.
    let mut color = match &shown.background {
        Background::Color { color } => *color,
        Background::Default | Background::Image { .. } => ColorRef::Palette { name: PaletteColor::Grey },
    };
    // The picker needs the project's colours; copied only while the popover is open.
    let project = app.ws.project_info(app.current).clone();
    if color_picker::pick(ui, &mut color, &project) {
        updates.push(BoardUpdate { background: Some(Background::Color { color }), ..update(shown.board) });
    }
    if menu::entry(ui, "Use an image…", "") {
        crate::boards::open_settings(app, shown.board);
        ui.close();
    }
}

fn grid_rows(ui: &mut egui::Ui, shown: &Shown, updates: &mut Vec<BoardUpdate>) {
    let mut grid = shown.grid;
    if widgets::switch(ui, &mut grid.is_shown, "Show grid").changed() {
        updates.push(BoardUpdate { grid_shown: Some(grid.is_shown), ..update(shown.board) });
    }
    let snap = widgets::switch(ui, &mut grid.snaps, "Snap to grid");
    if snap.tooltip("Hold Ctrl while dragging to switch it").changed() {
        updates.push(BoardUpdate { snaps_to_grid: Some(grid.snaps), ..update(shown.board) });
    }
    widgets::property_row(ui, "Size", |ui| {
        let field = egui::DragValue::new(&mut grid.size)
            .range(MIN_GRID_SIZE..=MAX_GRID_SIZE)
            .speed(GRID_STEP)
            .suffix(" px");
        // The kit's field spans to the panel's padding.
        let width = ui.available_width();
        if widgets::drag_value(ui, field, width).changed() {
            updates.push(BoardUpdate { grid_size: Some(grid.size), ..update(shown.board) });
        }
    });
}

/// The view preferences (the minimap for this session; double-click adds a note saved, like Settings › Canvas's
/// row) and the board lock the kit shows, which the app doesn't have yet.
fn view_rows(app: &mut FrankApp, ui: &mut egui::Ui) {
    let prefs = &mut app.canvas.view.prefs;
    widgets::switch(ui, &mut prefs.is_minimap_shown, "Minimap");
    if widgets::switch(ui, &mut prefs.double_click_creates_note, "Double-click adds a note").changed() {
        let set = fc_core::remote::PrefsSet {
            double_click_adds_note: Some(prefs.double_click_creates_note),
            ..Default::default()
        };
        crate::settings::apply(app, &set);
    }
    // ponytail: the kit's "Lock editing" needs a board-level lock in the model (a Command every edit checks);
    // shown disabled with a Soon badge until it exists.
    ui.horizontal(|ui| {
        let mut is_locked = false;
        ui.add_enabled_ui(false, |ui| widgets::switch(ui, &mut is_locked, "Lock editing"));
        widgets::badge(ui, BadgeKind::Soon, "Soon").tooltip("Locking a whole board is coming soon");
    });
}


//! The board settings window (DR2.2.4 icon, DR2.2.5 colour, DR2.6 background, grid, snap and start zoom, DR2.3.5
//! link). Opened from a board card's menu, the project tree, or the canvas background menu for the open board.
//!
//! The window reads the board once per frame, collects the user's changes, and dispatches one `BoardUpdate` per
//! change after drawing (MCP `board_update`). It is a kit modal (`Modal` in the interface kit): a title with a close
//! button, then panel sections with switches and property rows, like the right panel's board settings.

use super::{ImageUse, IconStyle, start_import, update_board};
use crate::app::FrankApp;
use crate::color_picker;
use crate::icons::Icon;
use crate::media::MediaCache;
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize, IconButtonSize};
use eframe::egui::{self, Align, Layout, RichText, Sense, Stroke, StrokeKind, Vec2};
use fc_core::board_icon::{self, ShownIcon};
use fc_core::board_info::{BoardSummary, board_link};
use fc_core::board_settings::{
    Background, BoardSettings, BoardUpdate, CardIcon, MAX_GRID_SIZE, MAX_START_ZOOM, MIN_GRID_SIZE, MIN_START_ZOOM,
};
use fc_core::color::ColorRef;
use fc_core::color::palette::{PaletteColor, Theme};
use fc_core::project_info::ProjectInfo;
use fc_core::{AssetId, BoardId, BoardKind, ItemKind, MediaKind};

const WINDOW_WIDTH: f32 = 296.0;
/// Board images offered as a background, at most (the newest kept), so a 100-image board stays one short row set.
const MAX_BACKGROUND_CHOICES: usize = 12;
/// Side of a background choice and of the icon preview (points), on the 4 px grid.
const CHOICE_SIDE: f32 = 40.0;
const PREVIEW_SIDE: f32 = 32.0;
const CHOICE_RADIUS: u8 = theme::RADIUS_MD;
/// Width of a number field in a property row.
const NUMBER_FIELD_WIDTH: f32 = 96.0;
/// Space under a section's content, above its hairline.
const SECTION_GAP: f32 = 8.0;
/// Step of the grid cell field (world units), so cells stay on the 4 px grid.
const GRID_STEP: f64 = 4.0;
/// Start zoom a board gets when the user turns the setting on (1 = 100 %).
const DEFAULT_START_ZOOM: f32 = 1.0;

/// What the window shows about the board, read before drawing.
struct Shown {
    board: BoardId,
    name: String,
    kind: BoardKind,
    settings: BoardSettings,
    project: ProjectInfo,
    summary: String,
    backgrounds: Vec<AssetId>,
}

/// What the user did in the window this frame.
#[derive(Default)]
struct Actions {
    updates: Vec<BoardUpdate>,
    open_picker: bool,
    import: Option<ImageUse>,
    copy_link: bool,
    save_template: bool,
}

pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(board) = app.boards_ui.settings else { return };
    let Some(shown) = read(app, board) else {
        app.boards_ui.settings = None;
        return;
    };
    let mut is_open = true;
    let mut actions = Actions::default();
    let media = &mut app.media;
    egui::Window::new(format!("{} settings", shown.name))
        .id(egui::Id::unique("fc-board-settings"))
        .title_bar(false)
        // Above the floating toolbar and zoom pill, like every kit modal.
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .frame(widgets::modal_frame())
        .collapsible(false)
        .resizable(false)
        .default_width(WINDOW_WIDTH)
        .show(ctx, |ui| {
            if title_row(ui, &shown.name) {
                is_open = false;
            }
            contents(ui, media, &shown, &mut actions);
        });
    if !is_open {
        app.boards_ui.settings = None;
    }
    for update in actions.updates {
        update_board(app, update);
    }
    if actions.open_picker {
        super::open_icon_picker(app, board);
    }
    if let Some(image_use) = actions.import {
        start_import(app, board, image_use);
    }
    if actions.copy_link {
        super::copy_link(app, ctx, board);
    }
    if actions.save_template {
        crate::templates::open_save_dialog(app, board);
    }
}

fn read(app: &FrankApp, board: BoardId) -> Option<Shown> {
    let found = app.ws.board(board)?;
    // The open board's items are in `app.doc`; its copy in `ws` is stale.
    let doc = if board == app.current { &app.doc } else { &found.doc };
    let mut backgrounds: Vec<AssetId> = Vec::new();
    for item in doc.items.iter().rev() {
        let ItemKind::Media { asset, media: MediaKind::Image | MediaKind::Gif } = &item.kind else { continue };
        if !backgrounds.contains(asset) {
            backgrounds.push(asset.clone());
        }
        if backgrounds.len() == MAX_BACKGROUND_CHOICES {
            break;
        }
    }
    Some(Shown {
        board,
        name: found.name.clone(),
        kind: found.kind,
        settings: found.settings.clone(),
        project: app.ws.project_info(board).clone(),
        summary: BoardSummary::of_doc(doc).text(),
        backgrounds,
    })
}

/// "<name> settings" and a close button. Returns true when the close button was clicked.
fn title_row(ui: &mut egui::Ui, name: &str) -> bool {
    ui.horizontal(|ui| {
        ui.set_width(WINDOW_WIDTH);
        let title = RichText::new(format!("{name} settings")).font(theme::semibold(theme::UI_LG));
        let title_width = WINDOW_WIDTH - theme::ICON_BUTTON_SIZE - ui.spacing().item_spacing.x;
        let title = egui::Label::new(title.color(theme::text_primary())).truncate();
        let title_size = egui::vec2(title_width, theme::ICON_BUTTON_SIZE);
        ui.allocate_ui_with_layout(title_size, Layout::left_to_right(Align::Center), |ui| ui.add(title));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            widgets::icon_button(ui, Icon::X, IconButtonSize::Small, false, "Close").clicked()
        })
        .inner
    })
    .inner
}

fn contents(ui: &mut egui::Ui, media: &mut MediaCache, shown: &Shown, actions: &mut Actions) {
    ui.set_width(WINDOW_WIDTH);
    ui.label(RichText::new(&shown.summary).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
    section(ui, "Icon");
    icon_row(ui, media, shown, actions);
    section(ui, "Colour");
    ui.push_id("fc-board-color", |ui| color_row(ui, shown, actions));
    section(ui, "Background");
    ui.push_id("fc-board-background", |ui| background_rows(ui, media, shown, actions));
    section(ui, "Grid");
    grid_rows(ui, shown, actions);
    section(ui, "Start zoom");
    start_zoom_row(ui, shown, actions);
    section(ui, "Link");
    link_row(ui, shown, actions);
    ui.add_space(SECTION_GAP);
    widgets::separator(ui);
    ui.add_space(SECTION_GAP);
    let save = widgets::button(ui, ButtonKind::Secondary, ButtonSize::Medium, None, "Save as template…");
    if save.on_hover_text("Reuse this board for new boards and projects").clicked() {
        actions.save_template = true;
    }
}

/// A hairline above every section but the first, then the section's title (`PanelSection`).
fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(SECTION_GAP);
    widgets::separator(ui);
    widgets::section_header(ui, title, None);
}

/// A small secondary button (`Button/secondary/sm`).
fn small_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, label)
}

/// A number field sized for a property row.
fn number_field(ui: &mut egui::Ui, field: egui::DragValue<'_>) -> egui::Response {
    let width = NUMBER_FIELD_WIDTH.min(ui.available_width());
    ui.add_sized([width, theme::FIELD_HEIGHT], field)
}

/// Secondary text for hints inside a section.
fn hint(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
}

fn update(shown: &Shown) -> BoardUpdate {
    BoardUpdate { board: shown.board, ..Default::default() }
}

fn icon_row(ui: &mut egui::Ui, media: &mut MediaCache, shown: &Shown, actions: &mut Actions) {
    let icon = board_icon::resolve(&shown.settings.icon, &shown.name, shown.kind);
    let accent = shown.settings.color.map(|color| color.fill(Theme::Light, &shown.project.colors));
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(PREVIEW_SIDE), Sense::hover());
        let style = IconStyle { accent, ink: theme::text_secondary(), opacity: 1.0 };
        super::paint_icon(ui.painter(), media, rect, &icon, &style);
        if small_button(ui, "Change…").clicked() {
            actions.open_picker = true;
        }
        let is_auto = shown.settings.icon == CardIcon::Auto;
        if !is_auto && small_button(ui, "Automatic").on_hover_text("Pick an icon from the board's name").clicked() {
            actions.updates.push(BoardUpdate { icon: Some(CardIcon::Auto), ..update(shown) });
        }
        if is_auto && matches!(icon, ShownIcon::Kind { .. }) {
            hint(ui, "No icon matches the name");
        }
    });
}

fn color_row(ui: &mut egui::Ui, shown: &Shown, actions: &mut Actions) {
    let is_neutral = shown.settings.color.is_none();
    if ui.selectable_label(is_neutral, "None").clicked() && !is_neutral {
        actions.updates.push(BoardUpdate { color: Some(None), ..update(shown) });
    }
    // The picker needs a starting colour; with none chosen yet it starts on grey and nothing is ringed.
    let mut color = shown.settings.color.unwrap_or(ColorRef::Palette { name: PaletteColor::Grey });
    if color_picker::pick(ui, &mut color, &shown.project) {
        actions.updates.push(BoardUpdate { color: Some(Some(color)), ..update(shown) });
    }
}

fn background_rows(ui: &mut egui::Ui, media: &mut MediaCache, shown: &Shown, actions: &mut Actions) {
    let current = &shown.settings.background;
    if ui.selectable_label(*current == Background::Default, "Default").clicked() {
        actions.updates.push(BoardUpdate { background: Some(Background::Default), ..update(shown) });
    }
    ui.collapsing("Colour", |ui| {
        let mut color = match current {
            Background::Color { color } => *color,
            Background::Default | Background::Image { .. } => ColorRef::Palette { name: PaletteColor::Grey },
        };
        if color_picker::pick(ui, &mut color, &shown.project) {
            actions.updates.push(BoardUpdate { background: Some(Background::Color { color }), ..update(shown) });
        }
    });
    hint(ui, "Image");
    ui.horizontal_wrapped(|ui| {
        for asset in &shown.backgrounds {
            let is_chosen = matches!(current, Background::Image { asset: chosen } if chosen == asset);
            if image_choice(ui, media, asset, is_chosen).clicked() && !is_chosen {
                let background = Background::Image { asset: asset.clone() };
                actions.updates.push(BoardUpdate { background: Some(background), ..update(shown) });
            }
        }
        if small_button(ui, "Choose file…").clicked() {
            actions.import = Some(ImageUse::Background);
        }
    });
    if shown.backgrounds.is_empty() {
        hint(ui, "Images on this board show here");
    }
}

/// A square thumbnail of a board image; a ring marks the chosen one.
fn image_choice(ui: &mut egui::Ui, media: &mut MediaCache, asset: &str, is_chosen: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(CHOICE_SIDE), Sense::click());
    let style = IconStyle { accent: None, ink: theme::text_secondary(), opacity: 1.0 };
    super::paint_icon(ui.painter(), media, rect, &ShownIcon::Image { asset: asset.to_owned() }, &style);
    let ring = if is_chosen { Stroke::new(2.0, theme::accent()) } else { Stroke::new(1.0, theme::border()) };
    ui.painter().rect_stroke(rect, CHOICE_RADIUS, ring, StrokeKind::Outside);
    response.on_hover_text("Use as background")
}

fn grid_rows(ui: &mut egui::Ui, shown: &Shown, actions: &mut Actions) {
    let mut grid = shown.settings.grid;
    if widgets::switch(ui, &mut grid.is_shown, "Show grid").changed() {
        actions.updates.push(BoardUpdate { grid_shown: Some(grid.is_shown), ..update(shown) });
    }
    let snap = widgets::switch(ui, &mut grid.snaps, "Snap to grid");
    let snap = snap.on_hover_text("Hold Ctrl while dragging to switch it");
    if snap.changed() {
        actions.updates.push(BoardUpdate { snaps_to_grid: Some(grid.snaps), ..update(shown) });
    }
    widgets::property_row(ui, "Cell size", |ui| {
        let field = egui::DragValue::new(&mut grid.size)
            .range(MIN_GRID_SIZE..=MAX_GRID_SIZE)
            .speed(GRID_STEP)
            .suffix(" px");
        if number_field(ui, field).changed() {
            actions.updates.push(BoardUpdate { grid_size: Some(grid.size), ..update(shown) });
        }
    });
}

fn start_zoom_row(ui: &mut egui::Ui, shown: &Shown, actions: &mut Actions) {
    let mut has_start_zoom = shown.settings.start_zoom.is_some();
    let toggle = widgets::switch(ui, &mut has_start_zoom, "Open at a fixed zoom");
    let toggle = toggle.on_hover_text("Otherwise it fits the board");
    if toggle.changed() {
        let start_zoom = if has_start_zoom { Some(DEFAULT_START_ZOOM) } else { None };
        actions.updates.push(BoardUpdate { start_zoom: Some(start_zoom), ..update(shown) });
    }
    let Some(zoom) = shown.settings.start_zoom else { return };
    let mut percent = zoom * 100.0;
    let is_changed = widgets::property_row(ui, "Zoom", |ui| {
        let field = egui::DragValue::new(&mut percent)
            .range(MIN_START_ZOOM * 100.0..=MAX_START_ZOOM * 100.0)
            .speed(5.0)
            .suffix(" %");
        number_field(ui, field).changed()
    });
    if is_changed {
        actions.updates.push(BoardUpdate { start_zoom: Some(Some(percent / 100.0)), ..update(shown) });
    }
}

fn link_row(ui: &mut egui::Ui, shown: &Shown, actions: &mut Actions) {
    let link = board_link(shown.board, &shown.name);
    ui.horizontal(|ui| {
        let link_size = egui::vec2(WINDOW_WIDTH - NUMBER_FIELD_WIDTH, theme::FIELD_HEIGHT);
        let text = RichText::new(&link).monospace().color(theme::text_secondary());
        let label = egui::Label::new(text).truncate();
        ui.allocate_ui_with_layout(link_size, Layout::left_to_right(Align::Center), |ui| ui.add(label));
        if small_button(ui, "Copy").clicked() {
            actions.copy_link = true;
        }
    });
}

//! The board card bar (pen `Bar/Board`): Icon, Colour | Open, Settings. Icon and colour are one `BoardUpdate`
//! each (MCP `board_update`), the board settings window's command.

use super::BarTarget;
use super::locked::{self, row};
use super::parts::{self, ButtonState};
use crate::app::FrankApp;
use crate::boards;
use crate::color_picker;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, TooltipExt};
use eframe::egui::{CornerRadius, Rect, Sense, Ui, Vec2, vec2};
use fc_core::board_settings::{BoardUpdate, CardIcon};
use fc_core::board::BoardCommand;
use fc_core::color::ColorRef;
use fc_core::color::palette::{PaletteColor, Theme};
use fc_core::command::Command;
use fc_core::{BoardId, ItemKind};

/// The quick icons of the Icon popover (pen `Pop/Board icon`), from the board icon library.
// ponytail: the kit's squares-four and file-text aren't library icons; note stands in, and "More icons…" opens the
// full picker.
const QUICK_ICONS: [&str; 5] = ["note", "image", "video-camera", "star", "globe"];
/// A quick icon: a 28 px cell with an 18 px glyph (pen).
const ICON_CELL: f32 = 28.0;
const ICON_GLYPH: f32 = 18.0;

pub(super) fn contents(app: &mut FrankApp, ui: &mut Ui, target: &BarTarget) {
    let Some(item) = target.items.first().and_then(|id| app.doc.item(*id)) else { return };
    let board = match item.kind {
        ItemKind::BoardRef { board } | ItemKind::BoardShortcut { board } => board,
        _ => return,
    };
    let Some(settings) = app.ws.board(board).map(|found| found.settings.clone()) else {
        // A shortcut whose board was deleted: nothing to change.
        parts::button(ui, Icon::SquaresFour, "This shortcut's board was deleted", ButtonState::Disabled);
        return;
    };
    let mut updates: Vec<BoardUpdate> = Vec::new();
    locked::menu(ui, target, "board_icon", Icon::SquaresFour, "Icon", ButtonState::Rest, |ui| {
        ui.horizontal(|ui| {
            for name in QUICK_ICONS {
                let is_current = matches!(&settings.icon, CardIcon::Library { name: current } if current == name);
                if icon_cell(ui, name, is_current) {
                    updates.push(BoardUpdate { icon: Some(CardIcon::Library { name: name.to_owned() }), ..update(board) });
                }
            }
        });
        locked::rows(ui, ICON_CELL * QUICK_ICONS.len() as f32, |ui| {
            widgets::menu_separator(ui);
            if row(ui, "More icons…", "") {
                boards::open_icon_picker(app, board);
            }
        });
    });
    color_menu(app, ui, target, board, settings.color, &mut updates);
    parts::divider(ui);
    if parts::button(ui, Icon::ArrowSquareOut, "Open", ButtonState::Rest).clicked() {
        app.open_board(board);
        return;
    }
    if parts::button(ui, Icon::Gear, "Board settings", ButtonState::Rest).clicked() {
        boards::open_settings(app, board);
    }
    for update in updates {
        crate::canvas::emit(app, Command::Board(BoardCommand::Update(update)));
    }
}

fn update(board: BoardId) -> BoardUpdate {
    BoardUpdate { board, ..Default::default() }
}

/// Colour: the palette and No colour (a neutral board), as in the board settings window.
fn color_menu(
    app: &FrankApp,
    ui: &mut Ui,
    target: &BarTarget,
    board: BoardId,
    current: Option<ColorRef>,
    updates: &mut Vec<BoardUpdate>,
) {
    let name = "board_color";
    let ctx = ui.ctx().clone();
    let project = app.ws.project_info(board);
    let shown = current.map(|color| theme::color(color.fill(Theme::Light, &project.colors), 1.0));
    // A neutral board shows the grey swatch the card draws its icon in.
    let swatch = shown.unwrap_or_else(theme::icon_secondary);
    let response = parts::color(ui, Some(swatch), "Colour", parts::state_for(&ctx, name, ButtonState::Rest));
    locked::open_on_click(&ctx, name, &response);
    parts::popover(ui, name, &response, target.is_below, |ui| {
        let mut color = current.unwrap_or(ColorRef::Palette { name: PaletteColor::Grey });
        if color_picker::pick(ui, &mut color, project) {
            updates.push(BoardUpdate { color: Some(Some(color)), ..update(board) });
        }
        if current.is_some() {
            locked::rows(ui, locked::ROWS_WIDTH, |ui| {
                widgets::menu_separator(ui);
                if row(ui, "No colour", "") {
                    updates.push(BoardUpdate { color: Some(None), ..update(board) });
                }
            });
        }
    });
}

/// One quick icon; true when clicked (and closes the popover).
fn icon_cell(ui: &mut Ui, name: &str, is_current: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(ICON_CELL), Sense::click());
    let response = response.tooltip(name);
    let fill = if is_current || response.is_pointer_button_down_on() {
        Some(theme::overlay_pressed())
    } else if response.hovered() {
        Some(theme::overlay_hover())
    } else {
        None
    };
    if let Some(fill) = fill {
        ui.painter().rect_filled(rect, CornerRadius::same(4), fill);
    }
    let glyph = Rect::from_center_size(rect.center(), vec2(ICON_GLYPH, ICON_GLYPH));
    boards::icon::paint_library(ui.painter(), glyph, name, theme::overlay_text());
    let is_clicked = response.clicked();
    if is_clicked {
        parts::close_popover(ui.ctx());
    }
    is_clicked
}

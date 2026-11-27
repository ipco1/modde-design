//! Favourites in the app (DR7.7): the sidebar's Favourites section (shown when there are any; a click opens the
//! board, or the item's board with the item selected and in view), "Add to favourites" in the item menu (a board
//! card adds its board) and in the project tree's row menu.

use super::OrganiseState;
use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets::{self, MenuRowKind, TooltipExt};
use eframe::egui::{self, Rect, Sense, pos2, vec2};
use fc_core::command::Command;
use fc_core::favourites::{self, Favourite, FavouriteAdd, FavouriteCommand, FavouriteRemove, FavouriteTarget};
use fc_core::model::ItemKind;
use fc_core::workspace::{BoardId, Workspace};

/// Height of one favourite row, the project tree's row height.
const ROW_HEIGHT: f32 = theme::LAYER_ROW_HEIGHT;
/// Rows shown before the section scrolls.
const VISIBLE_ROWS: f32 = 6.0;
/// Space between the row's edge and its icon, and between the icon and the name (the tree row's).
const ROW_PADDING: f32 = 8.0;

/// The favourites list, worked out once per change.
#[derive(Default)]
pub(crate) struct FavouritesCache {
    key: Option<(u64, BoardId)>,
    rows: Vec<Favourite>,
}

/// The sidebar's Favourites section. Draws nothing when there are none.
pub fn sidebar(app: &mut FrankApp, ui: &mut egui::Ui) {
    let rows = rows(app).to_vec();
    if rows.is_empty() {
        return;
    }
    ui.horizontal(|ui| {
        ui.add_space(ROW_PADDING);
        widgets::section_header(ui, "Favourites", None);
    });
    let mut open: Option<FavouriteTarget> = None;
    let mut remove: Option<FavouriteTarget> = None;
    egui::ScrollArea::vertical()
        .id_salt("fc-favourites")
        .max_height(ROW_HEIGHT * VISIBLE_ROWS)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for row in &rows {
                let response = row_ui(ui, row);
                if response.clicked() {
                    open = Some(row.target);
                }
                let menu = egui::Popup::context_menu(&response).frame(widgets::menu_frame());
                menu.show(|ui| {
                    let label = "Remove from favourites";
                    if widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::Star), label, "").clicked() {
                        remove = Some(row.target);
                        ui.close();
                    }
                });
            }
        });
    ui.add_space(8.0);
    if let Some(target) = open {
        open_target(app, target);
    }
    if let Some(target) = remove {
        // A refusal shows in the status line.
        let _ = app.dispatch(Command::Favourite(FavouriteCommand::Remove(FavouriteRemove { target })));
    }
}

fn rows(app: &mut FrankApp) -> &[Favourite] {
    let key = (app.doc_revision, app.current);
    let OrganiseState { favourites: cache, .. } = &mut app.organise_ui;
    if cache.key != Some(key) {
        cache.rows = favourites::list(&app.ws, Some((app.current, &app.doc)));
        cache.key = Some(key);
    }
    &app.organise_ui.favourites.rows
}

/// One favourite (a tree row without caret): star, name, and for an item its kind and board.
fn row_ui(ui: &mut egui::Ui, row: &Favourite) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    let painter = ui.painter();
    if response.hovered() {
        painter.rect_filled(rect, theme::RADIUS_MD, theme::bg_hover());
    }
    let icon_min = pos2(rect.left() + ROW_PADDING, rect.center().y - theme::ICON_SIZE * 0.5);
    let icon_rect = Rect::from_min_size(icon_min, vec2(theme::ICON_SIZE, theme::ICON_SIZE));
    icons::paint(painter, icon_rect, Icon::Star, theme::icon_default());
    let detail = match row.target {
        FavouriteTarget::Board { .. } => String::new(),
        FavouriteTarget::Item { .. } => format!("  {} · {}", row.kind, row.board_name),
    };
    let mut job = egui::text::LayoutJob::default();
    let name_format = egui::TextFormat::simple(theme::regular(theme::UI_MD), theme::text_primary());
    job.append(&row.name, 0.0, name_format);
    job.append(&detail, 0.0, egui::TextFormat::simple(theme::regular(theme::UI_SM), theme::text_secondary()));
    let text_left = icon_rect.right() + ROW_PADDING;
    job.wrap = egui::text::TextWrapping::truncate_at_width(rect.right() - ROW_PADDING - text_left);
    let text = painter.layout_job(job);
    painter.galley(pos2(text_left, rect.center().y - text.size().y * 0.5), text, theme::text_primary());
    response.tooltip(&row.board_name)
}

/// Opens a favourite: its board, and for an item, the item selected and in view.
pub fn open_target(app: &mut FrankApp, target: FavouriteTarget) {
    if target.board() != app.current {
        app.open_board(target.board());
    }
    if let FavouriteTarget::Item { item, .. } = target {
        app.sel.set(item);
        app.canvas.view.fit_selection_requested = true;
    }
}

/// What "Add to favourites" on the selection points at: a board card's board, or the one selected item.
fn selection_target(app: &FrankApp) -> Option<FavouriteTarget> {
    let id = app.sel.single()?;
    let item = app.doc.item(id)?;
    match item.kind {
        ItemKind::BoardRef { board } => Some(FavouriteTarget::Board { board }),
        _ => Some(FavouriteTarget::Item { board: app.current, item: id }),
    }
}

/// "Add to favourites" or "Remove from favourites" for one selected item.
pub fn menu_entry(app: &mut FrankApp, ui: &mut egui::Ui) {
    let Some(target) = selection_target(app) else { return };
    if let Some(command) = toggle_button(ui, &app.ws, target) {
        ui.close();
        crate::canvas::emit(app, command);
    }
}

/// The same entry in the project tree's row menu, for the row's board.
pub fn tree_menu(ui: &mut egui::Ui, ws: &Workspace, board: BoardId) {
    if let Some(command) = toggle_button(ui, ws, FavouriteTarget::Board { board }) {
        super::queue(ui.ctx(), command);
        ui.close();
    }
}

fn toggle_button(ui: &mut egui::Ui, ws: &Workspace, target: FavouriteTarget) -> Option<Command> {
    let is_favourite = favourites::is_favourite(ws, target);
    let label = if is_favourite { "Remove from favourites" } else { "Add to favourites" };
    if !widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::Star), label, "").clicked() {
        return None;
    }
    let command = if is_favourite {
        FavouriteCommand::Remove(FavouriteRemove { target })
    } else {
        FavouriteCommand::Add(FavouriteAdd { target })
    };
    Some(Command::Favourite(command))
}

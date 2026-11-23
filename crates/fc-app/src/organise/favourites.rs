//! Favourites in the app (DR7.7): the sidebar's Favourites section (shown when there are any; a click opens the
//! board, or the item's board with the item selected and in view), "Add to favourites" in the item menu (a board
//! card adds its board) and in the project tree's row menu.

use super::OrganiseState;
use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::theme;
use eframe::egui::{self, Rect, RichText, Sense, pos2, vec2};
use fc_core::command::Command;
use fc_core::favourites::{self, Favourite, FavouriteAdd, FavouriteCommand, FavouriteRemove, FavouriteTarget};
use fc_core::model::ItemKind;
use fc_core::workspace::{BoardId, Workspace};

/// Height of one favourite row (points), the project tree's row height.
const ROW_HEIGHT: f32 = 28.0;
/// Rows shown before the section scrolls.
const VISIBLE_ROWS: f32 = 6.0;
/// Row icon size (points).
const ICON_SIZE: f32 = 16.0;
/// Row text size (points), the project tree's.
const TEXT_SIZE: f32 = 13.0;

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
    ui.label(RichText::new("Favourites").size(11.0).color(theme::text_secondary()));
    ui.add_space(4.0);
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
                response.context_menu(|ui| {
                    if ui.button("Remove from favourites").clicked() {
                        remove = Some(row.target);
                        ui.close();
                    }
                });
            }
        });
    ui.add_space(12.0);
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

fn row_ui(ui: &mut egui::Ui, row: &Favourite) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    let painter = ui.painter();
    if response.hovered() {
        painter.rect_filled(rect, 6.0, theme::bg_hover());
    }
    let icon_min = pos2(rect.left() + 8.0, rect.center().y - ICON_SIZE * 0.5);
    let icon_rect = Rect::from_min_size(icon_min, vec2(ICON_SIZE, ICON_SIZE));
    icons::paint(painter, icon_rect, Icon::Star, theme::text_secondary());
    let detail = match row.target {
        FavouriteTarget::Board { .. } => String::new(),
        FavouriteTarget::Item { .. } => format!("  {} · {}", row.kind, row.board_name),
    };
    let mut job = egui::text::LayoutJob::default();
    job.append(&row.name, 0.0, egui::TextFormat::simple(theme::regular(TEXT_SIZE), theme::text_primary()));
    job.append(&detail, 0.0, egui::TextFormat::simple(theme::regular(11.0), theme::text_secondary()));
    job.wrap = egui::text::TextWrapping::truncate_at_width(rect.right() - icon_rect.right() - 16.0);
    let text = painter.layout_job(job);
    painter.galley(pos2(icon_rect.right() + 8.0, rect.center().y - text.size().y * 0.5), text, theme::text_primary());
    response.on_hover_text(&row.board_name)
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
    if !ui.button(label).clicked() {
        return None;
    }
    let command = if is_favourite {
        FavouriteCommand::Remove(FavouriteRemove { target })
    } else {
        FavouriteCommand::Add(FavouriteAdd { target })
    };
    Some(Command::Favourite(command))
}

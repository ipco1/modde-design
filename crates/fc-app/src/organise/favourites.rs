//! Favourites in the app (DR7.7): the sidebar's Favourites section (shown when there are any; a click opens the
//! board, or the item's board with the item selected and in view; drag a row, or use its menu's Move up and Move
//! down, to put it in another place: `favourite_move`), "Add to favourites" in the item menu (a board card adds its
//! board) and in the project tree's row menu.

use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets::{self, MenuRowKind, TooltipExt, reorder};
use eframe::egui::{self, Rect, Sense, pos2, vec2};
use fc_core::command::Command;
use fc_core::favourites::{
    self, Favourite, FavouriteAdd, FavouriteCommand, FavouriteMove, FavouriteRemove, FavouriteTarget,
};
use fc_core::model::ItemKind;
use fc_core::workspace::{BoardId, Workspace};

/// Height of one favourite row, the project tree's row height.
const ROW_HEIGHT: f32 = theme::LAYER_ROW_HEIGHT;
/// Rows shown before the section scrolls.
const VISIBLE_ROWS: f32 = 6.0;
/// Space between the row's edge and its icon, and between the icon and the name (the tree row's).
const ROW_PADDING: f32 = 8.0;

/// The favourites list, worked out once per change, and the row being dragged to another place.
#[derive(Default)]
pub(crate) struct FavouritesState {
    key: Option<(u64, BoardId)>,
    rows: Vec<Favourite>,
    dragging: Option<FavouriteTarget>,
}

/// What the user did in the section this frame.
enum Request {
    Open(FavouriteTarget),
    Remove(FavouriteTarget),
    Move(FavouriteMove),
}

/// The sidebar's Favourites section. Draws nothing when there are none.
pub fn sidebar(app: &mut FrankApp, ui: &mut egui::Ui) {
    let rows = take_rows(app);
    if rows.is_empty() {
        app.organise_ui.favourites.rows = rows;
        return;
    }
    ui.horizontal(|ui| {
        ui.add_space(ROW_PADDING);
        widgets::section_header(ui, "Favourites", None);
    });
    let mut dragging = app.organise_ui.favourites.dragging;
    let mut request: Option<Request> = None;
    egui::ScrollArea::vertical()
        .id_salt("fc-favourites")
        .max_height(ROW_HEIGHT * VISIBLE_ROWS)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            request = show_rows(ui, &rows, &mut dragging);
        });
    ui.add_space(8.0);
    app.organise_ui.favourites.dragging = dragging;
    app.organise_ui.favourites.rows = rows;
    match request {
        Some(Request::Open(target)) => open_target(app, target),
        // A refusal shows in the status line.
        Some(Request::Remove(target)) => {
            let _ = app.dispatch(Command::Favourite(FavouriteCommand::Remove(FavouriteRemove { target })));
        }
        Some(Request::Move(movement)) => {
            let _ = app.dispatch(Command::Favourite(FavouriteCommand::Move(movement)));
        }
        None => {}
    }
}

/// The rows, with their menus and the drag. Returns what a click, a menu entry or a finished drag asks for.
fn show_rows(ui: &mut egui::Ui, rows: &[Favourite], dragging: &mut Option<FavouriteTarget>) -> Option<Request> {
    let mut request = None;
    let mut list_top = None;
    for (index, row) in rows.iter().enumerate() {
        let response = row_ui(ui, row, *dragging == Some(row.target));
        list_top.get_or_insert(response.rect.top());
        if response.drag_started() {
            *dragging = Some(row.target);
        }
        if response.clicked() {
            request = Some(Request::Open(row.target));
        }
        let menu = egui::Popup::context_menu(&response).frame(widgets::menu_frame());
        menu.show(|ui| {
            if let Some(chosen) = row_menu(ui, rows, index) {
                request = Some(chosen);
            }
        });
    }
    let order: Vec<FavouriteTarget> = rows.iter().map(|row| row.target).collect();
    if let Some(finished) = reorder::drive(ui, dragging, list_top, ROW_HEIGHT, &order) {
        request = Some(Request::Move(FavouriteMove { target: finished.row, before: finished.before }));
    }
    request
}

/// The row's context menu: Move up, Move down (what a drag does, for those who don't drag) and Remove.
fn row_menu(ui: &mut egui::Ui, rows: &[Favourite], index: usize) -> Option<Request> {
    let target = rows[index].target;
    let mut chosen = None;
    let up_to = index.checked_sub(1).map(|previous| rows[previous].target);
    if menu_entry_row(ui, up_to.is_some(), Icon::ArrowUp, "Move up").clicked() {
        chosen = up_to.map(|before| Request::Move(FavouriteMove { target, before: Some(before) }));
    }
    // In front of the row after the next one, or last when the next one is the last.
    let has_next = index + 1 < rows.len();
    if menu_entry_row(ui, has_next, Icon::ArrowDown, "Move down").clicked() {
        let before = rows.get(index + 2).map(|row| row.target);
        chosen = Some(Request::Move(FavouriteMove { target, before }));
    }
    if widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::Star), "Remove from favourites", "").clicked() {
        chosen = Some(Request::Remove(target));
    }
    if chosen.is_some() {
        ui.close();
    }
    chosen
}

/// A menu row that is greyed out and does nothing when `is_enabled` is false.
fn menu_entry_row(ui: &mut egui::Ui, is_enabled: bool, icon: Icon, label: &str) -> egui::Response {
    ui.add_enabled_ui(is_enabled, |ui| widgets::menu_row(ui, MenuRowKind::Default, Some(icon), label, "")).inner
}

/// The favourites, ready to draw: worked out again when the board or its content changed. The caller puts them back
/// in the state when it is done, so a frame copies none of them.
fn take_rows(app: &mut FrankApp) -> Vec<Favourite> {
    let key = (app.doc_revision, app.current);
    if app.organise_ui.favourites.key != Some(key) {
        let rows = favourites::list(&app.ws, Some((app.current, &app.doc)));
        let state = &mut app.organise_ui.favourites;
        state.rows = rows;
        state.key = Some(key);
    }
    std::mem::take(&mut app.organise_ui.favourites.rows)
}

/// The id of a favourite's row (tests find its place on screen with it).
pub(crate) fn row_id(target: FavouriteTarget) -> egui::Id {
    egui::Id::unique(("fc-favourite-row", target))
}

/// One favourite (a tree row without caret): star, name, and for an item its kind and board.
fn row_ui(ui: &mut egui::Ui, row: &Favourite, is_dragged: bool) -> egui::Response {
    let (_, rect) = ui.allocate_space(vec2(ui.available_width(), ROW_HEIGHT));
    let response = ui.interact(rect, row_id(row.target), Sense::click_and_drag());
    let painter = ui.painter();
    if response.hovered() || is_dragged {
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
    let name_color = if is_dragged { theme::text_secondary() } else { theme::text_primary() };
    let name_format = egui::TextFormat::simple(theme::regular(theme::UI_MD), name_color);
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

//! One row of the board tree (`TreeRow`, levels 0–4 and deeper): indent, caret, icon, name; grey on hover,
//! `accent_subtle` for the open board and for a drop target, an inline field while renaming. On hover the row shows
//! "+" (new board inside) and "…" (the row's menu, the same one a right-click opens).

use super::{Action, BoardDrag, CARET_WIDTH, INDENT, ProjectsState, ROW_HEIGHT, ROW_INSET, Row, View, can_nest, row_icon};
use crate::app::FrankApp;
use crate::icons;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize, IconButtonSize, MenuRowKind, TooltipExt};
use eframe::egui::{self, Id, Key, Popup, PopupCloseBehavior, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use fc_core::BoardKind;

/// Space between the row's icon and its name.
const NAME_GAP: f32 = 8.0;
/// Space between the row's right edge and its last hover action.
const ACTIONS_INSET: f32 = 2.0;
/// Size of the caret glyph.
const CARET_ICON_SIZE: f32 = 12.0;
/// Narrowest the row menu gets.
const MENU_MIN_WIDTH: f32 = 200.0;

pub(super) fn row_ui(ui: &mut Ui, st: &mut ProjectsState, view: View<'_>, row: &Row, actions: &mut Vec<Action>) {
    if let Some(item) = row.document {
        document_row_ui(ui, row, item, actions);
        return;
    }
    let (_, rect) = ui.allocate_space(vec2(ui.available_width(), ROW_HEIGHT));
    let response = ui.interact(rect, Id::unique(("fc-board-row", row.id)), Sense::click_and_drag());
    let indent = rect.left() + ROW_INSET + row.depth as f32 * INDENT;
    let caret_rect = Rect::from_min_size(pos2(indent, rect.top()), vec2(CARET_WIDTH, ROW_HEIGHT));
    let caret = if row.has_children {
        Some(ui.interact(caret_rect, Id::unique(("fc-board-caret", row.id)), Sense::click()))
    } else {
        None
    };
    let is_renaming = st.renaming == Some(row.id);

    // Drag source + drop target.
    if !is_renaming {
        response.dnd_set_drag_payload(BoardDrag(row.id));
    }
    let hovered_drag = response.dnd_hover_payload::<BoardDrag>().map(|drag| drag.0);
    let can_drop = hovered_drag.is_some_and(|dragged| can_nest(view.ws, dragged, row.id));
    if let Some(drag) = response.dnd_release_payload::<BoardDrag>()
        && can_nest(view.ws, drag.0, row.id)
    {
        actions.push(Action::Nest(drag.0, row.id));
    }

    let menu_id = Id::unique(("fc-board-row-menu", row.id));
    let is_menu_open = Popup::is_id_open(ui.ctx(), menu_id);
    let is_dragging = egui::DragAndDrop::has_any_payload(ui.ctx());
    let is_hovered = ui.rect_contains_pointer(rect) && !is_dragging;
    let shows_actions = !is_renaming && (is_hovered || is_menu_open);
    paint_background(ui, rect, row, can_drop, is_hovered || is_menu_open);
    if row.has_children {
        let caret_icon = if row.expanded { Icon::CaretDown } else { Icon::CaretRight };
        let caret_glyph = Rect::from_center_size(caret_rect.center(), vec2(CARET_ICON_SIZE, CARET_ICON_SIZE));
        icons::paint(ui.painter(), caret_glyph, caret_icon, theme::icon_secondary());
    }
    let icon_min = pos2(caret_rect.right(), rect.center().y - theme::ICON_SIZE * 0.5);
    let icon_rect = Rect::from_min_size(icon_min, vec2(theme::ICON_SIZE, theme::ICON_SIZE));
    icons::paint(ui.painter(), icon_rect, row_icon(row.depth, row.kind), theme::icon_default());

    let actions_width = if shows_actions { theme::ICON_BUTTON_SIZE * 2.0 + ACTIONS_INSET } else { 0.0 };
    let name_left = icon_rect.right() + NAME_GAP;
    let name_rect = Rect::from_min_max(pos2(name_left, rect.top() + 2.0), pos2(rect.right() - 8.0, rect.bottom() - 2.0));
    if is_renaming {
        rename_field(ui, st, row, name_rect, actions);
        return;
    }
    let name_width = name_rect.width() - actions_width;
    let font = theme::regular(theme::UI_MD);
    let name = super::truncated(ui, &row.name, font, theme::text_primary(), name_width);
    ui.painter().galley(pos2(name_rect.left(), rect.center().y - name.size().y * 0.5), name, theme::text_primary());

    let more = if shows_actions { Some(hover_actions(ui, rect, row, actions)) } else { None };

    // Clicks.
    if let Some(caret) = &caret
        && caret.clicked()
    {
        actions.push(Action::Toggle(row.id));
    } else if response.double_clicked() {
        actions.push(Action::StartRename(row.id));
    } else if response.clicked() {
        actions.push(Action::Open(row.id));
    }

    // The same menu from a right-click and from "…"; both keep themselves open for the delete confirmation step.
    let context_menu = Popup::context_menu(&response)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .frame(widgets::menu_frame());
    context_menu.show(|ui| row_menu(ui, st, view, row, actions));
    if let Some(more) = &more {
        let more_menu = Popup::menu(more)
            .id(menu_id)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .frame(widgets::menu_frame());
        more_menu.show(|ui| row_menu(ui, st, view, row, actions));
    }
    if st.confirm_delete == Some(row.id) && !response.context_menu_opened() && !is_menu_open {
        st.confirm_delete = None;
    }
    // The tooltip's text is built only while the row is hovered.
    if !is_dragging && response.hovered() {
        let cards = if row.count == 1 { "1 card".to_owned() } else { format!("{} cards", row.count) };
        response.tooltip(&format!("{} · {cards}", row.name));
    }
}

/// A document outside any board (DR5.3.8): a page icon and its title, under its project. Click or double-click opens
/// the page editor; the menu opens it in a window, copies its link or deletes it. No caret, rename or drag: the
/// title is edited in the editor, and a document belongs to its project.
// ponytail: no kit design for a document row; it is a `TreeRow` with the page icon, same height, indent and hover.
fn document_row_ui(ui: &mut Ui, row: &Row, item: fc_core::Id, actions: &mut Vec<Action>) {
    let (_, rect) = ui.allocate_space(vec2(ui.available_width(), ROW_HEIGHT));
    let response = ui.interact(rect, Id::unique(("fc-document-row", row.id, item)), Sense::click());
    let is_menu_open = response.context_menu_opened();
    paint_background(ui, rect, row, false, response.hovered() || is_menu_open);
    let icon_min = pos2(rect.left() + ROW_INSET + row.depth as f32 * INDENT + CARET_WIDTH, rect.center().y - theme::ICON_SIZE * 0.5);
    let icon_rect = Rect::from_min_size(icon_min, vec2(theme::ICON_SIZE, theme::ICON_SIZE));
    icons::paint(ui.painter(), icon_rect, Icon::FileText, theme::icon_default());
    let name_left = icon_rect.right() + NAME_GAP;
    let name_width = (rect.right() - 8.0 - name_left).max(0.0);
    let font = theme::regular(theme::UI_MD);
    let name = super::truncated(ui, &row.name, font, theme::text_primary(), name_width);
    ui.painter().galley(pos2(name_left, rect.center().y - name.size().y * 0.5), name, theme::text_primary());
    if response.clicked() {
        actions.push(Action::OpenDocument { board: row.id, item });
    }
    let menu = Popup::context_menu(&response).close_behavior(PopupCloseBehavior::CloseOnClick).frame(widgets::menu_frame());
    menu.show(|ui| document_menu(ui, row, item, actions));
    if response.hovered() {
        let words = if row.count == 1 { "1 word".to_owned() } else { format!("{} words", row.count) };
        response.tooltip(&format!("{} \u{b7} {words}", row.name));
    }
}

fn document_menu(ui: &mut Ui, row: &Row, item: fc_core::Id, actions: &mut Vec<Action>) {
    ui.set_min_width(MENU_MIN_WIDTH);
    if widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::FileText), "Open", "").clicked() {
        actions.push(Action::OpenDocument { board: row.id, item });
    }
    let in_window = crate::boards::BoardRequest::OpenPageInWindow { board: row.id, item };
    if widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::ArrowSquareOut), "Open in new window", "").clicked() {
        crate::boards::request(ui.ctx(), in_window);
    }
    if widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::Link), "Copy link", "").clicked() {
        let link = fc_core::deep_link::DeepLink::Page { board: Some(row.id), item }.to_link();
        ui.ctx().copy_text(link);
    }
    widgets::separator(ui);
    if widgets::menu_row(ui, MenuRowKind::Danger, Some(Icon::Trash), "Delete", "").clicked() {
        actions.push(Action::DeleteDocument { board: row.id, item });
    }
}

/// Grey on hover, `accent_subtle` for the open board, `accent_subtle` with an accent outline for a drop target.
fn paint_background(ui: &Ui, rect: Rect, row: &Row, can_drop: bool, is_hovered: bool) {
    let painter = ui.painter();
    if row.current || can_drop {
        painter.rect_filled(rect, theme::RADIUS_MD, theme::accent_subtle());
    } else if is_hovered {
        painter.rect_filled(rect, theme::RADIUS_MD, theme::bg_hover());
    }
    if can_drop {
        painter.rect_stroke(rect, theme::RADIUS_MD, Stroke::new(1.0, theme::accent()), StrokeKind::Inside);
    }
}

/// The inline name field (`TreeRow/renaming`): Enter or a click elsewhere keeps the name, Escape drops it.
fn rename_field(ui: &mut Ui, st: &mut ProjectsState, row: &Row, name_rect: Rect, actions: &mut Vec<Action>) {
    let edit_rect = Rect::from_min_max(name_rect.min - vec2(4.0, 0.0), name_rect.max);
    let stroke = Stroke::new(1.0, theme::accent());
    ui.painter().rect(edit_rect, theme::RADIUS_SM, theme::bg_panel(), stroke, StrokeKind::Inside);
    let id = Id::unique(("fc-board-rename", row.id));
    let edit = ui.put(
        edit_rect,
        egui::TextEdit::singleline(&mut st.rename_buf)
            .id(id)
            .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(4, 0)))
            .font(theme::regular(theme::UI_MD))
            .text_color(theme::text_primary())
            .align(egui::Align2::LEFT_CENTER)
            .desired_width(edit_rect.width()),
    );
    if st.rename_focus {
        st.rename_focus = false;
        edit.request_focus();
        let mut state = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
        state.cursor.set_char_range(Some(egui::text::CCursorRange::select_all_str(&st.rename_buf)));
        state.store(ui.ctx(), id);
    } else if edit.lost_focus() {
        let is_cancelled = ui.input(|i| i.key_pressed(Key::Escape));
        actions.push(if is_cancelled { Action::CancelRename } else { Action::CommitRename(row.id) });
    }
}

/// "+" and "…" at the row's right end. Returns the "…" button, which anchors the row menu.
// ponytail: the pen's TreeRow hover shows lock and eye (Design layers); boards can't be locked or hidden, so the row
// offers what a board can do instead. Revisit when Design layers use this row.
fn hover_actions(ui: &mut Ui, rect: Rect, row: &Row, actions: &mut Vec<Action>) -> egui::Response {
    let width = theme::ICON_BUTTON_SIZE * 2.0;
    let actions_min = pos2(rect.right() - ACTIONS_INSET - width, rect.center().y - theme::ICON_BUTTON_SIZE * 0.5);
    let actions_rect = Rect::from_min_size(actions_min, vec2(width, theme::ICON_BUTTON_SIZE));
    let builder = egui::UiBuilder::new()
        .max_rect(actions_rect)
        .id_salt(("fc-board-row-actions", row.id))
        .layout(egui::Layout::left_to_right(egui::Align::Center));
    let mut child = ui.new_child(builder);
    child.spacing_mut().item_spacing.x = 0.0;
    let add = widgets::icon_button(&mut child, Icon::Plus, IconButtonSize::Small, false, "New board inside");
    if add.clicked() {
        actions.push(Action::NewChild(row.id, BoardKind::Board));
    }
    widgets::icon_button(&mut child, Icon::DotsThree, IconButtonSize::Small, false, "More")
}

/// The row's menu: new board or folder inside, project entries on a project, rename, move, the board and favourite
/// entries, and delete with a confirmation step.
fn row_menu(ui: &mut Ui, st: &mut ProjectsState, view: View<'_>, row: &Row, actions: &mut Vec<Action>) {
    ui.set_min_width(MENU_MIN_WIDTH);
    if st.confirm_delete == Some(row.id) {
        delete_confirmation(ui, st, view, row, actions);
        return;
    }
    if widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::SquaresFour), "New board inside", "").clicked() {
        actions.push(Action::NewChild(row.id, BoardKind::Board));
        ui.close();
    }
    if widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::FolderSimple), "New folder inside", "").clicked() {
        actions.push(Action::NewChild(row.id, BoardKind::Folder));
        ui.close();
    }
    if widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::FileText), "New document", "").clicked() {
        actions.push(Action::NewDocument(row.id));
        ui.close();
    }
    if row.depth == 0 {
        widgets::separator(ui);
        let status = view.ws.project_info(row.id).status;
        let mut picked = Vec::new();
        crate::dashboard::project_entries(ui, row.id, status, &mut picked);
        if !picked.is_empty() {
            actions.extend(picked.into_iter().map(Action::Project));
            ui.close();
        }
    }
    widgets::separator(ui);
    let rename_shortcut = if row.current { "F2" } else { "" };
    if widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::PencilSimple), "Rename", rename_shortcut).clicked() {
        actions.push(Action::StartRename(row.id));
        ui.close();
    }
    if row.depth > 0 && widgets::menu_row(ui, MenuRowKind::Default, None, "Move to top level", "").clicked() {
        actions.push(Action::ToTop(row.id));
        ui.close();
    }
    crate::boards::tree_menu(ui, row.id, row.depth == 0);
    crate::organise::favourites::tree_menu(ui, view.ws, row.id);
    widgets::separator(ui);
    if widgets::menu_row(ui, MenuRowKind::Danger, Some(Icon::Trash), "Delete…", "").clicked() {
        st.confirm_delete = Some(row.id);
    }
}

/// "Delete "Manor" and its 3 boards?" with Delete and Cancel. Undo or the Trash brings it back.
fn delete_confirmation(ui: &mut Ui, st: &mut ProjectsState, view: View<'_>, row: &Row, actions: &mut Vec<Action>) {
    let question = match view.descendants(row.id) {
        0 => format!("Delete \"{}\"?", row.name),
        1 => format!("Delete \"{}\" and its 1 board?", row.name),
        count => format!("Delete \"{}\" and its {count} boards?", row.name),
    };
    egui::Frame::new().inner_margin(egui::Margin::same(8)).show(ui, |ui| {
        let text = RichText::new(question).font(theme::regular(theme::UI_MD)).color(theme::text_primary());
        ui.add(egui::Label::new(text).wrap());
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if widgets::button(ui, ButtonKind::Danger, ButtonSize::Small, None, "Delete").clicked() {
                actions.push(Action::Delete(row.id));
                ui.close();
            }
            if widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, "Cancel").clicked() {
                st.confirm_delete = None;
                ui.close();
            }
        });
    });
}

/// The dragged row, drawn as a small card under the pointer.
pub(super) fn paint_drag_ghost(app: &FrankApp, ctx: &egui::Context) {
    let Some(drag) = egui::DragAndDrop::payload::<BoardDrag>(ctx) else { return };
    let Some(pointer) = ctx.pointer_interact_pos() else { return };
    let Some(board) = app.ws.board(drag.0) else { return };
    ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::unique("fc-board-drag")));
    let font = theme::regular(theme::UI_MD);
    let text = painter.layout_no_wrap(board.name.clone(), font, theme::text_primary());
    let width = 8.0 + theme::ICON_SIZE + NAME_GAP + text.size().x + 12.0;
    let rect = Rect::from_min_size(pointer + vec2(12.0, 8.0), vec2(width, ROW_HEIGHT));
    painter.add(theme::shadow_md().as_shape(rect, theme::RADIUS_LG));
    let stroke = Stroke::new(1.0, theme::border());
    painter.rect(rect, theme::RADIUS_LG, theme::bg_elevated(), stroke, StrokeKind::Inside);
    let icon_rect =
        Rect::from_min_size(pos2(rect.left() + 8.0, rect.center().y - theme::ICON_SIZE * 0.5), vec2(16.0, 16.0));
    let depth = if board.parent.is_some() { 1 } else { 0 };
    icons::paint(&painter, icon_rect, row_icon(depth, board.kind), theme::icon_default());
    let text_pos = pos2(icon_rect.right() + NAME_GAP, rect.center().y - text.size().y * 0.5);
    painter.galley(text_pos, text, theme::text_primary());
}

//! The Slides panel (DR13.3): the board's zone frames in slide order, a list to reorder by dragging.
//!
//! Dragging a row to another place sends `zone_move` (`Command::Zone`), which writes a fractional order key between
//! the new neighbours, so two people reordering different slides don't undo each other. Clicking a row moves the view
//! to that slide. Opening and closing the panel is view state of this window (UI-only: nothing on the board changes).
//! The panel shows over the canvas, top left, and goes away when another board opens.
//
// ponytail: the Pencil kit has no slides panel; it is built from the popover frame, the menu row's colours and the
// grip icon. Draw it in the kit (X-xx) when the owner wants it to look designed.

use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets::{self, IconButtonSize};
use eframe::egui::{self, Align2, Rect, Sense, Stroke, vec2};
use fc_core::kinds::ZoneCommand;
use fc_core::kinds::zone::{self, ZoneMove};
use fc_core::{BoardId, Command, Id, ItemKind};
use crate::i18n::tr;

/// Width of the panel and height of one row (screen points, on the 4 px grid).
const PANEL_WIDTH: f32 = 248.0;
const ROW_HEIGHT: f32 = 32.0;
/// Most rows the panel shows before it scrolls.
const MAX_VISIBLE_ROWS: f32 = 10.0;
/// Distance from the canvas's top-left corner (screen points).
const PANEL_MARGIN: f32 = 16.0;
const PANEL_TOP: f32 = 64.0;
/// Padding inside a row, and the grip icon's size (screen points).
const ROW_PADDING: f32 = 8.0;
const GRIP_SIZE: f32 = 16.0;
/// Thickness of the line that shows where a dragged slide will land (screen points).
const DROP_LINE_WIDTH: f32 = 2.0;

/// The panel while it is open.
#[derive(Clone, Debug)]
pub struct SlidesPanel {
    board: BoardId,
    /// The slide being dragged.
    dragging: Option<Id>,
}

/// One row of the list.
struct Row {
    id: Id,
    title: String,
}

/// What the user did in the panel this frame.
enum Request {
    None,
    Close,
    /// Move the view to this slide.
    Show(Id),
    /// Put `item` before `before`, or last.
    Move { item: Id, before: Option<Id> },
}

/// Opens the panel on the board on screen, or closes it when it is open.
pub fn toggle(app: &mut FrankApp) {
    let is_open = app.present_ui.slides_panel.as_ref().is_some_and(|panel| panel.board == app.current);
    app.present_ui.slides_panel = if is_open { None } else { Some(SlidesPanel { board: app.current, dragging: None }) };
}

/// Whether the panel is open on the board on screen.
pub fn is_open(app: &FrankApp) -> bool {
    app.present_ui.slides_panel.as_ref().is_some_and(|panel| panel.board == app.current)
}

/// Draws the panel over the canvas `canvas_rect` and does what the user asked.
pub fn show(app: &mut FrankApp, ui: &egui::Ui, canvas_rect: Rect) {
    if !is_open(app) {
        app.present_ui.slides_panel = None;
        return;
    }
    let rows = rows_of(app);
    // A board locked for editing still shows its slides, but they can't be reordered.
    let can_reorder = !super::is_locked(app);
    let mut dragging = app.present_ui.slides_panel.as_ref().and_then(|panel| panel.dragging);
    let mut request = Request::None;
    let anchor = canvas_rect.left_top() + vec2(PANEL_MARGIN, PANEL_TOP);
    let area = egui::Area::new(egui::Id::unique("fc-slides-panel")).order(egui::Order::Foreground).fixed_pos(anchor);
    area.show(ui.ctx(), |ui| {
        widgets::popover_frame().show(ui, |ui| {
            ui.set_width(PANEL_WIDTH);
            request = show_header(ui, rows.len());
            if rows.is_empty() {
                let hint = "No slides yet. Draw a zone frame around each slide.";
                ui.label(egui::RichText::new(hint).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
                return;
            }
            let list = egui::ScrollArea::vertical().max_height(ROW_HEIGHT * MAX_VISIBLE_ROWS).show(ui, |ui| {
                show_rows(ui, &rows, &mut dragging, can_reorder)
            });
            if let Some(chosen) = list.inner {
                request = chosen;
            }
            let hint = if can_reorder { "Drag a slide to reorder." } else { "Editing is locked." };
            ui.label(egui::RichText::new(hint).font(theme::regular(theme::UI_XS)).color(theme::text_secondary()));
        });
    });
    if let Some(panel) = &mut app.present_ui.slides_panel {
        panel.dragging = dragging;
    }
    carry_out(app, request);
}

/// "Slides", how many there are, and the close button. Returns `Close` when it was pressed.
fn show_header(ui: &mut egui::Ui, count: usize) -> Request {
    let mut request = Request::None;
    ui.horizontal(|ui| {
        let title = egui::RichText::new(tr("Slides")).font(theme::semibold(theme::UI_SM)).color(theme::text_primary());
        ui.label(title);
        let count_text = egui::RichText::new(count.to_string()).font(theme::regular(theme::UI_SM));
        ui.label(count_text.color(theme::text_secondary()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if widgets::icon_button(ui, Icon::X, IconButtonSize::Small, false, "Close").clicked() {
                request = Request::Close;
            }
        });
    });
    request
}

/// The rows, with the drag. Returns what a click or a finished drag asks for.
fn show_rows(ui: &mut egui::Ui, rows: &[Row], dragging: &mut Option<Id>, can_reorder: bool) -> Option<Request> {
    ui.spacing_mut().item_spacing.y = 0.0;
    let mut list_top = None;
    let mut chosen = None;
    for (index, row) in rows.iter().enumerate() {
        let size = vec2(ui.available_width(), ROW_HEIGHT);
        let sense = if can_reorder { Sense::click_and_drag() } else { Sense::click() };
        let (rect, response) = ui.allocate_exact_size(size, sense);
        list_top.get_or_insert(rect.top());
        if response.drag_started() {
            *dragging = Some(row.id);
        }
        if response.clicked() {
            chosen = Some(Request::Show(row.id));
        }
        paint_row(ui, rect, index, row, response.hovered(), *dragging == Some(row.id));
    }
    let (Some(list_top), Some(dragged)) = (list_top, *dragging) else { return chosen };
    if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
        *dragging = None;
        return chosen;
    }
    // Only a pointer over the list lands the slide; letting go anywhere else cancels the drag.
    let pointer = ui.input(|input| input.pointer.interact_pos());
    let slot = landing_slot(pointer, ui.clip_rect(), list_top, rows.len());
    if let Some(slot) = slot {
        paint_drop_line(ui, list_top, slot);
    }
    if ui.input(|input| input.pointer.any_released()) {
        *dragging = None;
        let order: Vec<Id> = rows.iter().map(|row| row.id).collect();
        if let Some(before) = slot.and_then(|slot| move_target(&order, dragged, slot)) {
            chosen = Some(Request::Move { item: dragged, before });
        }
    }
    chosen
}

fn paint_row(ui: &egui::Ui, rect: Rect, index: usize, row: &Row, is_hovered: bool, is_dragged: bool) {
    let painter = ui.painter();
    if is_hovered || is_dragged {
        painter.rect_filled(rect, theme::RADIUS_SM, theme::bg_hover());
    }
    let color = if is_dragged { theme::text_secondary() } else { theme::text_primary() };
    let grip = Rect::from_center_size(
        rect.left_center() + vec2(ROW_PADDING + GRIP_SIZE * 0.5, 0.0),
        vec2(GRIP_SIZE, GRIP_SIZE),
    );
    icons::paint(painter, grip, Icon::DotsSixVertical, theme::icon_secondary());
    let text_left = grip.right() + ROW_PADDING;
    let number = format!("{}", index + 1);
    let number_galley = painter.layout_no_wrap(number, theme::regular(theme::UI_SM), theme::text_secondary());
    let number_pos = egui::pos2(text_left, rect.center().y - number_galley.size().y * 0.5);
    let number_width = number_galley.size().x;
    painter.galley(number_pos, number_galley, theme::text_secondary());
    let title_left = text_left + number_width + ROW_PADDING;
    let title_pos = egui::pos2(title_left, rect.center().y);
    painter.text(title_pos, Align2::LEFT_CENTER, &row.title, theme::regular(theme::UI_MD), color);
}

/// A line between two rows (or above the first, under the last) where the dragged slide will land.
fn paint_drop_line(ui: &egui::Ui, list_top: f32, slot: usize) {
    let y = list_top + slot as f32 * ROW_HEIGHT;
    let clip = ui.clip_rect();
    let line = [egui::pos2(clip.left(), y), egui::pos2(clip.right(), y)];
    ui.painter().line_segment(line, Stroke::new(DROP_LINE_WIDTH, theme::accent()));
}

fn carry_out(app: &mut FrankApp, request: Request) {
    match request {
        Request::None => {}
        Request::Close => app.present_ui.slides_panel = None,
        Request::Show(item) => show_slide(app, item),
        Request::Move { item, before } => {
            let movement = ZoneMove { board: app.current, item, before };
            // A refusal (the slide was deleted meanwhile) is on the status line.
            let _ = app.dispatch(Command::Zone(ZoneCommand::Move(movement)));
        }
    }
}

/// Moves the view to a slide's frame.
fn show_slide(app: &mut FrankApp, item: Id) {
    let Some(bounds) = app.doc.item(item).map(|found| found.transform.aabb()) else { return };
    let rect = app.canvas.rect;
    crate::canvas::fit_world(app, rect, bounds);
}

fn rows_of(app: &FrankApp) -> Vec<Row> {
    let title_of = |id: Id| match app.doc.item(id).map(|item| &item.kind) {
        Some(ItemKind::Zone(found)) if !found.title.trim().is_empty() => found.title.clone(),
        _ => "Untitled slide".to_owned(),
    };
    zone::slides(&app.doc).into_iter().map(|id| Row { id, title: title_of(id) }).collect()
}

/// The gap a pointer lands a dragged slide in, or `None` when it is outside the `list` rect (letting go there cancels).
fn landing_slot(pointer: Option<egui::Pos2>, list: Rect, list_top: f32, count: usize) -> Option<usize> {
    let pointer = pointer.filter(|pointer| list.contains(*pointer))?;
    Some(drop_slot(pointer.y, list_top, count))
}

/// The gap a pointer at height `pointer_y` is closest to: 0 above the first row, `count` under the last.
fn drop_slot(pointer_y: f32, list_top: f32, count: usize) -> usize {
    let rows_down = (pointer_y - list_top) / ROW_HEIGHT;
    let slot = (rows_down + 0.5).floor().max(0.0) as usize;
    slot.min(count)
}

/// What to send for dropping `dragged` into gap `slot` of `order`: `None` when it would stay where it is, else
/// `Some(before)` with the slide it goes in front of (`None` inside: the end).
fn move_target(order: &[Id], dragged: Id, slot: usize) -> Option<Option<Id>> {
    let current = order.iter().position(|id| *id == dragged)?;
    if slot == current || slot == current + 1 {
        return None;
    }
    Some(order.get(slot).copied())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pointer_picks_the_nearest_gap_between_rows() {
        let top = 100.0;
        assert_eq!(drop_slot(top - 50.0, top, 4), 0, "above the list");
        assert_eq!(drop_slot(top + ROW_HEIGHT * 0.4, top, 4), 0);
        assert_eq!(drop_slot(top + ROW_HEIGHT * 0.6, top, 4), 1);
        assert_eq!(drop_slot(top + ROW_HEIGHT * 3.6, top, 4), 4, "under the last row");
        assert_eq!(drop_slot(top + ROW_HEIGHT * 99.0, top, 4), 4);
    }

    #[test]
    fn a_drop_outside_the_list_has_no_slot_so_the_slide_stays_where_it_was() {
        let list = Rect::from_min_size(egui::pos2(16.0, 100.0), vec2(PANEL_WIDTH, ROW_HEIGHT * 4.0));
        let inside = egui::pos2(40.0, 100.0 + ROW_HEIGHT * 2.6);
        assert_eq!(landing_slot(Some(inside), list, 100.0, 4), Some(3));
        for outside in [egui::pos2(600.0, 150.0), egui::pos2(40.0, 20.0), egui::pos2(40.0, 400.0)] {
            assert_eq!(landing_slot(Some(outside), list, 100.0, 4), None, "{outside:?}");
        }
        assert_eq!(landing_slot(None, list, 100.0, 4), None, "the pointer left the window");
    }

    #[test]
    fn dropping_a_slide_where_it_is_sends_nothing_and_elsewhere_names_what_follows_it() {
        let order = [10, 11, 12, 13];
        assert_eq!(move_target(&order, 11, 1), None);
        assert_eq!(move_target(&order, 11, 2), None);
        assert_eq!(move_target(&order, 11, 0), Some(Some(10)));
        assert_eq!(move_target(&order, 11, 3), Some(Some(13)));
        assert_eq!(move_target(&order, 11, 4), Some(None), "the end");
        assert_eq!(move_target(&order, 99, 0), None, "a slide that isn't in the list");
    }
}

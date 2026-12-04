//! The to-do list card (DR5.13): an optional title and tasks with a checkbox, rich text (DR6), subtasks by indent
//! with their progress, and a line of chips for the due date and the assignees (DR8).
//!
//! - `layout.rs` places every row; `measure.rs` measures task text through the rich text engine.
//! - Painting is here. The card grows to fit its tasks, like a note.
//! - `edit.rs` edits a task or the title in place (Enter, Tab, Shift+Tab, Backspace act on the list).
//! - `controls.rs` handles the checkboxes, the bin that deletes done tasks and the drag handle that reorders tasks
//!   (also into another list); `details.rs` is the popup with the due date, reminder and assignees.
//!
//! Every change is a `TodoCommand`, the same ones the `todo_*` MCP tools send.

#[cfg(test)]
mod canvas_tests;
mod chips;
mod controls;
mod details;
mod edit;
mod layout;
mod measure;

use super::{Card, CardPaint, CardView, DoubleClick, PartEdit};
use crate::widgets::TooltipExt;
use crate::app::FrankApp;
use crate::canvas::Field;
use crate::canvas::menu::AddEntry;
use crate::canvas::paint::{Anchor, CARD_RADIUS, Geo, Line, card, radius};
use crate::canvas::rich_card::RichContext;
use crate::task_fields::Boards;
use fc_core::tasks::TodoTaskAt;
use crate::icons::Icon;
use crate::theme::{self, vec};
use chips::ChipsPaint;
use eframe::egui::{self, StrokeKind, Vec2, epaint, vec2};
use fc_core::kinds::todo::{TodoClearDone, TodoCommand, TodoUpdate};
use fc_core::kinds::{Task, TodoList};
use fc_core::{BoardId, Command, Item, ItemKind, V2, command, v2};
use layout::{
    CHECKBOX_GAP, CHECKBOX_SIZE, LINE_HEIGHT, ListLayout, PAD_X, PAD_Y, TITLE_HEIGHT, TRASH_SIZE, TaskRow, trash_min,
};
use measure::TASK_FONT;
use std::ops::Range;

/// The due-date and assignee looks My tasks and the calendar share with the card (DR8.4, DR8.5).
pub use chips::{due_label, initial, person_fill};
pub use details::{is_open as is_details_open, parse_due, parse_time};

/// Context menu entries that add this kind at the clicked point.
pub const ADD: &[AddEntry] = &[AddEntry { label: "New to-do list", icon: Icon::CheckSquare, add: add_list }];

// ponytail: the title size and the copy below are my call (v3 has no to-do card); review with the design pass.
/// Title text size (world units).
pub const TITLE_FONT: f32 = theme::CANVAS_H2;
/// Shown in an untitled list's title row, muted.
pub const TITLE_PLACEHOLDER: &str = "To-do";
/// Shown where the first task goes in an empty list.
const EMPTY_HINT: &str = "Add a task";
/// Shown in an empty task.
const EMPTY_TASK_HINT: &str = "Task";
/// Corner radius of a task's checkbox (world units).
const CHECKBOX_RADIUS: f32 = 4.0;
/// Outline of an open task's checkbox (world units). `TEXT_3` keeps it above 3:1 on white.
const CHECKBOX_STROKE: f32 = 1.5;
/// The tick inside a done task's checkbox (world units).
const CHECK_ICON: f32 = 12.0;
/// Opacity of a task and its subtasks while they are dragged elsewhere.
const DRAGGED_OPACITY: f32 = 0.35;
/// Card heights snap to this grid, so tiny text metrics don't jitter the layout (world units).
const HEIGHT_GRID: f32 = 4.0;
/// Width of a new list (world units).
const NEW_LIST_WIDTH: f32 = 260.0;

pub struct TodoCard;

impl Card for TodoCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        let ItemKind::Todo(list) = &view.item.kind else { return None };
        let ctx = paint.painter.ctx().clone();
        let size = view.transform.size;
        let context = RichContext::for_board(&ctx, paint.ws, paint.board);
        let layout = measure::measure(&ctx, list, size.x, &context);
        paint_card(paint, view);
        let is_active = paint.hovered == Some(view.item.id) || paint.selection.contains(&view.item.id);
        paint_title(paint, view, list, is_active);
        if view.geo.shows_text(TASK_FONT) {
            let dragged = controls::dragged_range(&ctx, view.item.id, list);
            paint_tasks(paint, view, TaskRows { list, layout: &layout, context: &context }, dragged);
        } else {
            paint_bars(paint, view.geo, &layout);
        }
        let height = snapped_height(layout.height);
        if (height - size.y).abs() > 0.5 { Some(v2(size.x, height)) } else { None }
    }

    fn outline_radius(&self) -> f32 {
        CARD_RADIUS
    }

    fn double_click(&self, _item: &Item, local: V2, _size: V2) -> DoubleClick {
        // The rows are measured on the first editing frame, which has the egui context this method lacks.
        DoubleClick::Edit(Field::Part(edit::at_point_part(local)))
    }

    fn edit_part(&self, ui: &mut egui::Ui, edit: PartEdit<'_>) -> Option<egui::Response> {
        let item = edit.item;
        let ItemKind::Todo(list) = &item.kind else { return None };
        edit::edit_part(ui, list, edit)
    }

    fn interact(&self, ui: &egui::Ui, paint: &mut CardPaint<'_>, view: &CardView<'_>) {
        let ItemKind::Todo(list) = &view.item.kind else { return };
        controls::interact(ui, paint, view, list);
    }

    fn inspector(&self, ui: &mut egui::Ui, item: &Item, board: BoardId, edits: &mut Vec<Command>) {
        let ItemKind::Todo(list) = &item.kind else { return };
        let mut title = list.title.clone();
        let suggestion = if crate::prefs::helpers().suggests_todo_title { list.suggested_title() } else { None };
        let hint = suggestion.unwrap_or_else(|| TITLE_PLACEHOLDER.to_owned());
        let field = egui::TextEdit::singleline(&mut title).hint_text(hint).desired_width(f32::INFINITY);
        if ui.add(field).tooltip("The list's title (optional)").changed() {
            let update = TodoUpdate { board, item: item.id, title };
            edits.push(Command::Todo(TodoCommand::Update(update)));
        }
        let done = list.done_count();
        ui.label(egui::RichText::new(format!("{done} of {} done", list.tasks.len())).color(theme::text_secondary()));
        let clear = ui.add_enabled(done > 0, egui::Button::new("Delete completed tasks"));
        if clear.clicked() {
            let clear = TodoClearDone { board, item: item.id };
            edits.push(Command::Todo(TodoCommand::ClearDone(clear)));
        }
    }
}

/// Adds an empty list with one empty task at `point`, and starts typing in that task.
fn add_list(app: &mut FrankApp, point: V2) {
    let list = TodoList { title: String::new(), tasks: vec![Task::default()] };
    let height = ListLayout::new(&list, NEW_LIST_WIDTH, |_| false, |_| LINE_HEIGHT).height;
    let create = command::ItemCreate {
        board: app.current,
        kind: ItemKind::Todo(list),
        pos: Some(point),
        size: Some(v2(NEW_LIST_WIDTH, snapped_height(height))),
        name: None,
        wall: None,
        index: None,
    };
    let Ok(outcome) = app.dispatch(Command::ItemCreate(create)) else { return };
    let Some(&id) = outcome.items.first() else { return };
    let first_task = match app.doc.item(id).map(|item| &item.kind) {
        Some(ItemKind::Todo(list)) => list.tasks.first().map(|task| task.id),
        _ => None,
    };
    app.sel.set(id);
    if let Some(task) = first_task {
        app.canvas.start_editing(id, Field::Part(edit::task_part(task)));
    }
}

/// The card's height for content `height` high, on the grid.
fn snapped_height(height: f32) -> f32 {
    (height / HEIGHT_GRID).ceil() * HEIGHT_GRID
}

fn paint_card(paint: &CardPaint<'_>, view: &CardView<'_>) {
    card(paint.painter, view.geo, view.fill());
}

/// The title, or (muted) the suggested title while the card is hovered or selected, or the placeholder. Then the
/// bin that deletes done tasks, when there are some (DR5.13.3, DR5.13.4). Settings › Canvas › Helpers turns the
/// suggestion and the bin off.
fn paint_title(paint: &CardPaint<'_>, view: &CardView<'_>, list: &TodoList, is_active: bool) {
    let geo = view.geo;
    let width = geo.size.x;
    let has_done = paint.helpers.shows_done_tasks_bin && list.done_count() > 0;
    if has_done {
        let center = vec(trash_min(width)) + Vec2::splat(TRASH_SIZE * 0.5);
        geo.icon(paint.painter, Icon::Trash, center, TRASH_SIZE, theme::text_secondary());
    }
    let is_editing_title = view.editing.is_some_and(|field| field == Field::Part(edit::title_part()));
    if is_editing_title || !geo.shows_text(TITLE_FONT) {
        return;
    }
    let trash_room = if has_done { TRASH_SIZE + CHECKBOX_GAP } else { 0.0 };
    let title_mid = PAD_Y + TITLE_HEIGHT * 0.5;
    // "1/4" at the top right, left of the bin (pen `Card/Todo`).
    let progress_room = if list.tasks.is_empty() {
        0.0
    } else {
        let progress = format!("{}/{}", list.done_count(), list.tasks.len());
        let line = Line { text: &progress, font: paint.fonts.regular(TASK_FONT), color: theme::text_secondary() };
        let right = vec2(width - PAD_X - trash_room, title_mid);
        geo.line_mid(paint.painter, line, right, width / 2.0, Anchor::End) + CHECKBOX_GAP
    };
    let max_width = width - PAD_X * 2.0 - trash_room - progress_room;
    let at = vec2(PAD_X, title_mid);
    // The suggestion scans every task's words, so it is only worked out for the card under the pointer.
    let suggestion = if is_active && paint.helpers.suggests_todo_title { list.suggested_title() } else { None };
    let (text, color) = match (list.title.trim().is_empty(), suggestion) {
        (false, _) => (list.title.clone(), theme::text_primary()),
        (true, Some(suggestion)) => (suggestion, theme::text_secondary()),
        (true, None) => (TITLE_PLACEHOLDER.to_owned(), theme::text_secondary()),
    };
    let line = Line { text: &text, font: paint.fonts.strong(TITLE_FONT), color };
    geo.line_mid(paint.painter, line, at, max_width, Anchor::Start);
}

/// What painting the rows of one list needs besides the card: its tasks, where each sits, and the project's text look.
struct TaskRows<'a> {
    list: &'a TodoList,
    layout: &'a ListLayout,
    context: &'a RichContext,
}

/// Every task row on screen: checkbox, text and chips. `dragged` is the range being dragged away (dimmed).
fn paint_tasks(paint: &CardPaint<'_>, view: &CardView<'_>, rows: TaskRows<'_>, dragged: Option<Range<usize>>) {
    let TaskRows { list, layout, context } = rows;
    let geo = view.geo;
    if list.tasks.is_empty() {
        paint_empty_hint(paint, geo, layout);
        return;
    }
    let today = chips::today();
    let clip = paint.painter.clip_rect();
    let boards = Boards { ws: paint.ws, open_board: paint.board, open_doc: paint.doc };
    for (index, (task, row)) in list.tasks.iter().zip(&layout.rows).enumerate() {
        let row_rect = geo.sub(vec2(0.0, row.top), vec2(geo.size.x, row.height));
        if geo.rotation == 0.0 && !row_rect.intersects(clip) {
            continue;
        }
        let is_dragged = dragged.as_ref().is_some_and(|range| range.contains(&index));
        let opacity = if is_dragged { geo.opacity * DRAGGED_OPACITY } else { geo.opacity };
        let row_geo = Geo { opacity, ..*geo };
        paint_checkbox(paint, &row_geo, task, row);
        let is_editing = view.editing == Some(Field::Part(edit::task_part(task.id)));
        if !is_editing {
            paint_task_text(paint, &row_geo, task, row, context);
        }
        if row.has_chips {
            let people = &paint.ws.people;
            let today = crate::clock::Today { date: &today, format: paint.date_format };
            let at = TodoTaskAt { board: paint.board, item: view.item.id, task: task.id };
            let state = boards.state_of(at, task);
            let chips = ChipsPaint { painter: paint.painter, fonts: paint.fonts, geo: &row_geo, people, today, state };
            chips::paint(&chips, list, index, row);
        }
    }
}

fn paint_empty_hint(paint: &CardPaint<'_>, geo: &Geo, layout: &ListLayout) {
    let at = vec2(PAD_X + CHECKBOX_SIZE + CHECKBOX_GAP, layout.tasks_top + LINE_HEIGHT * 0.5);
    let line = Line { text: EMPTY_HINT, font: paint.fonts.regular(TASK_FONT), color: theme::text_secondary() };
    geo.line_mid(paint.painter, line, at, layout::text_width(geo.size.x, 0), Anchor::Start);
}

/// An open task's box is an outline; a done task's is filled with the accent and ticked.
fn paint_checkbox(paint: &CardPaint<'_>, geo: &Geo, task: &Task, row: &TaskRow) {
    let min = vec(row.checkbox_min());
    let size = Vec2::splat(CHECKBOX_SIZE);
    let corners = radius(CHECKBOX_RADIUS * geo.scale);
    if task.is_done {
        geo.fill(paint.painter, min, size, corners, theme::accent());
        geo.icon(paint.painter, Icon::Check, min + size * 0.5, CHECK_ICON, theme::icon_on_accent());
        return;
    }
    let stroke = egui::Stroke::new(CHECKBOX_STROKE * geo.scale, theme::icon_secondary().gamma_multiply(geo.opacity));
    let rect = geo.sub(min, size);
    let shape = epaint::RectShape::new(rect, corners, egui::Color32::TRANSPARENT, stroke, StrokeKind::Inside);
    paint.painter.add(shape.with_angle(geo.rotation));
}

fn paint_task_text(paint: &CardPaint<'_>, geo: &Geo, task: &Task, row: &TaskRow, context: &RichContext) {
    if task.text.is_empty() {
        let at = vec2(row.text_x, row.top + LINE_HEIGHT * 0.5);
        let line = Line { text: EMPTY_TASK_HINT, font: paint.fonts.regular(TASK_FONT), color: theme::text_secondary() };
        geo.line_mid(paint.painter, line, at, row.text_width, Anchor::Start);
        return;
    }
    let ctx = paint.painter.ctx();
    let text = measure::TaskText { width: row.text_width, scale: geo.scale, is_done: task.is_done, context };
    let shown = measure::task_text(ctx, &task.text, text);
    let placed = shown.place(ctx, geo.at(vec2(row.text_x, row.top)), geo.rotation);
    if geo.rotation != 0.0 {
        // ponytail: like rotated notes, a rotated list shows its glyphs without checklist boxes or highlights.
        let shape = epaint::TextShape::new(placed.origin, placed.galley.clone(), theme::text_primary());
        paint.painter.add(shape.with_opacity_factor(geo.opacity).with_angle(geo.rotation));
        return;
    }
    crate::search::paint_card_words(paint.painter, geo, &placed.galley, placed.origin);
    shown.paint(paint.painter, &placed, geo.opacity);
}

/// Level of detail: a grey bar per task when the text is too small to read.
fn paint_bars(paint: &CardPaint<'_>, geo: &Geo, layout: &ListLayout) {
    let color = theme::text_secondary().gamma_multiply(0.25);
    for row in &layout.rows {
        let min = vec2(row.checkbox_x, row.top + LINE_HEIGHT * 0.25);
        let size = vec2(row.text_x - row.checkbox_x + row.text_width * 0.6, LINE_HEIGHT * 0.5);
        geo.fill(paint.painter, min, size, radius(0.0), color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_height_snaps_up_to_the_grid() {
        assert_eq!(snapped_height(64.0), 64.0);
        assert_eq!(snapped_height(64.5), 68.0);
    }
}

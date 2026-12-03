//! The to-do card's controls (`Card::interact`): each task's checkbox (DR5.13.4), the bin that deletes done tasks,
//! and the drag handle that reorders a task in its list or moves it to another list (DR5.13.6).
//!
//! Controls are registered only for the card under the pointer and for the card a task is being dragged from, so
//! a board of many lists costs one card's widgets per frame. The drag in progress is kept in egui's memory.

use super::chips::today;
use super::details::{self, DetailsFrame};
use super::layout::{CHECKBOX_SIZE, DropSlot, LINE_HEIGHT, ListLayout, PAD_X, TRASH_SIZE, drop_slot, trash_min};
use super::measure::measure;
use crate::canvas::rich_card::RichContext;
use crate::widgets::TooltipExt;
use crate::canvas::cards::{CardPaint, CardView};
use crate::canvas::paint::Geo;
use crate::theme::{self, vec};
use eframe::egui::{self, CursorIcon, LayerId, Order, Pos2, Rect, Sense, Stroke, Vec2, vec2};
use fc_core::ids::TaskId;
use fc_core::kinds::TodoList;
use fc_core::kinds::todo::{TodoClearDone, TodoCommand, TodoTaskMove, TodoTaskTransfer, TodoTaskUpdate};
use fc_core::{Command, Id, Item, ItemKind, V2};
use std::ops::Range;

/// Controls smaller than this on screen (points) take no clicks; the card is too far away to aim at them.
const MIN_CONTROL_PX: f32 = 8.0;
/// Extra room around a checkbox that still takes its click (world units).
const CHECKBOX_SLOP: f32 = 2.0;
/// The drag handle's box: two columns of three dots (world units).
const GRIP_WIDTH: f32 = 12.0;
const GRIP_DOT_RADIUS: f32 = 1.25;
const GRIP_DOT_GAP: f32 = 4.0;
/// The drop line (screen points).
const DROP_LINE_WIDTH: f32 = 2.0;
const DROP_DOT_RADIUS: f32 = 3.0;

/// A task being dragged by its handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TaskDrag {
    from: Id,
    task: TaskId,
}

/// The dragged task and its subtasks, when they come from `item` (the card dims them).
pub fn dragged_range(ctx: &egui::Context, item: Id, list: &TodoList) -> Option<Range<usize>> {
    let drag = drag_state(ctx).filter(|drag| drag.from == item)?;
    let index = list.position(drag.task)?;
    Some(index..list.subtree_end(index))
}

/// The pointer in the card's local units (from its top-left corner), when it is over the unrotated card.
pub fn pointer_local(ctx: &egui::Context, geo: &Geo) -> Option<V2> {
    let pointer = ctx.pointer_hover_pos()?;
    if geo.rotation != 0.0 || !geo.full().contains(pointer) {
        return None;
    }
    Some(to_local(geo, pointer))
}

pub fn interact(ui: &egui::Ui, paint: &mut CardPaint<'_>, view: &CardView<'_>, list: &TodoList) {
    let geo = view.geo;
    if geo.rotation != 0.0 || CHECKBOX_SIZE * geo.scale < MIN_CONTROL_PX {
        return;
    }
    let ctx = ui.ctx();
    let item = view.item.id;
    let drag = drag_state(ctx);
    let is_drag_source = drag.is_some_and(|drag| drag.from == item);
    let is_details_open = details::is_open_on(ctx, item);
    let local = pointer_local(ctx, geo).filter(|_| ctx.pointer_hover_pos().is_some_and(|p| paint.rect.contains(p)));
    if local.is_none() && !is_drag_source && !is_details_open {
        return;
    }
    let context = RichContext::for_board(ctx, paint.ws, paint.board);
    let layout = measure(ctx, list, geo.size.x, &context);
    checkboxes(ui, paint, geo, item, list, &layout);
    trash(ui, paint, geo, item, list);
    let hovered_row = local.and_then(|local| layout.row_at_y(local.y));
    for (index, task) in list.tasks.iter().enumerate() {
        let grip_id = egui::Id::unique(("fc-todo-grip", item, task.id.0));
        let is_dragged = drag == Some(TaskDrag { from: item, task: task.id }) || ctx.is_being_dragged(grip_id);
        if hovered_row == Some(index) || is_dragged {
            grip(ui, paint, view.item, list, &layout, index, grip_id);
        }
        if hovered_row == Some(index) && drag.is_none() {
            details::button(ui, paint, geo, item, task, &layout.rows[index]);
        }
    }
    let today = today();
    let ws = paint.ws;
    let frame = DetailsFrame {
        board: paint.board,
        item,
        list,
        layout: &layout,
        geo,
        people: &ws.people,
        today: crate::clock::Today { date: &today, format: paint.date_format },
    };
    details::show(ctx, paint, &frame);
}

fn checkboxes(ui: &egui::Ui, paint: &mut CardPaint<'_>, geo: &Geo, item: Id, list: &TodoList, layout: &ListLayout) {
    for (task, row) in list.tasks.iter().zip(&layout.rows) {
        let rect = geo.sub(vec(row.checkbox_min()), Vec2::splat(CHECKBOX_SIZE)).expand(CHECKBOX_SLOP * geo.scale);
        let id = egui::Id::unique(("fc-todo-check", item, task.id.0));
        let response = ui
            .interact(rect.intersect(paint.rect), id, Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if response.clicked() {
            let update = TodoTaskUpdate {
                board: paint.board,
                item,
                task: task.id,
                is_done: Some(!task.is_done),
                ..Default::default()
            };
            paint.commands.push(Command::Todo(TodoCommand::TaskUpdate(update)));
        }
    }
}

fn trash(ui: &egui::Ui, paint: &mut CardPaint<'_>, geo: &Geo, item: Id, list: &TodoList) {
    if !paint.helpers.shows_done_tasks_bin || list.done_count() == 0 {
        return;
    }
    let rect = geo.sub(vec(trash_min(geo.size.x)), Vec2::splat(TRASH_SIZE));
    let response = ui
        .interact(rect.intersect(paint.rect), egui::Id::unique(("fc-todo-trash", item)), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
        .tooltip("Delete completed tasks");
    if response.clicked() {
        let clear = TodoClearDone { board: paint.board, item };
        paint.commands.push(Command::Todo(TodoCommand::ClearDone(clear)));
    }
}

/// A task's drag handle: drawn while its row is hovered, and the source of a drag to a new place.
fn grip(
    ui: &egui::Ui,
    paint: &mut CardPaint<'_>,
    item: &Item,
    list: &TodoList,
    layout: &ListLayout,
    index: usize,
    grip_id: egui::Id,
) {
    let geo = Geo::new(&paint.cam, paint.rect, &item.transform);
    let row = &layout.rows[index];
    let task = list.tasks[index].id;
    let center = geo.at(vec(row.grip_center()));
    let rect = Rect::from_center_size(center, vec2(GRIP_WIDTH, LINE_HEIGHT) * geo.scale);
    let response = ui.interact(rect.intersect(paint.rect), grip_id, Sense::drag()).on_hover_cursor(CursorIcon::Grab);
    let color = if response.hovered() || response.dragged() { theme::text_primary() } else { theme::text_secondary() };
    paint_grip(paint, center, geo.scale, color);
    if response.drag_started() {
        set_drag_state(ui.ctx(), Some(TaskDrag { from: item.id, task }));
    }
    let pointer = ui.ctx().input(|input| input.pointer.latest_pos());
    if response.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        if let Some(target) = pointer.and_then(|pointer| drop_target(ui.ctx(), paint, pointer)) {
            let slot = slot_for(item.id, list, index, &target);
            paint_drop_line(ui.ctx(), paint.rect, &target, &slot);
        }
    }
    if response.drag_stopped() {
        set_drag_state(ui.ctx(), None);
        let target = pointer.and_then(|pointer| drop_target(ui.ctx(), paint, pointer));
        if let Some(cmd) = target.and_then(|target| drop_command(paint.board, item.id, list, index, &target)) {
            paint.commands.push(cmd);
        }
    }
}

fn paint_grip(paint: &CardPaint<'_>, center: Pos2, scale: f32, color: egui::Color32) {
    for column in [-0.5, 0.5] {
        for line in [-1.0, 0.0, 1.0] {
            let dot = center + vec2(column, line) * GRIP_DOT_GAP * scale;
            paint.painter.circle_filled(dot, GRIP_DOT_RADIUS * scale, color);
        }
    }
}

/// A to-do list under the pointer during a drag, with what's needed to place the drop.
struct DropTarget<'a> {
    item: &'a Item,
    list: &'a TodoList,
    geo: Geo,
    layout: ListLayout,
    local: V2,
}

/// The topmost to-do list under `pointer` (screen points).
// ponytail: reads each list's stored transform, not the animated one; motion is parked, revisit when it returns.
fn drop_target<'a>(ctx: &egui::Context, paint: &CardPaint<'a>, pointer: Pos2) -> Option<DropTarget<'a>> {
    let world = paint.cam.to_world(paint.rect, pointer);
    let context = RichContext::for_board(ctx, paint.ws, paint.board);
    paint.doc.items.iter().rev().find_map(|item| {
        let ItemKind::Todo(list) = &item.kind else { return None };
        let transform = &item.transform;
        let local = transform.world_to_local(world) + transform.size * 0.5;
        let is_inside = (0.0..=transform.size.x).contains(&local.x) && (0.0..=transform.size.y).contains(&local.y);
        if !is_inside {
            return None;
        }
        let geo = Geo::new(&paint.cam, paint.rect, transform);
        let layout = measure(ctx, list, transform.size.x, &context);
        Some(DropTarget { item, list, geo, layout, local })
    })
}

/// Where the task at `index` of list `from` lands on `target`.
fn slot_for(from: Id, list: &TodoList, index: usize, target: &DropTarget<'_>) -> DropSlot {
    let moving = (target.item.id == from).then(|| index..list.subtree_end(index));
    drop_slot(target.list, &target.layout, target.local, moving)
}

/// The move or transfer a drop makes, or `None` when the task stays where it was.
fn drop_command(
    board: fc_core::BoardId,
    from: Id,
    list: &TodoList,
    index: usize,
    target: &DropTarget<'_>,
) -> Option<Command> {
    let slot = slot_for(from, list, index, target);
    let task = &list.tasks[index];
    if target.item.id != from {
        let transfer = TodoTaskTransfer {
            board,
            item: from,
            task: task.id,
            to: target.item.id,
            index: Some(slot.index),
            indent: Some(slot.indent),
        };
        return Some(Command::Todo(TodoCommand::TaskTransfer(transfer)));
    }
    if slot.index == index && slot.indent == task.indent {
        return None;
    }
    let task_move = TodoTaskMove { board, item: from, task: task.id, index: slot.index, indent: Some(slot.indent) };
    Some(Command::Todo(TodoCommand::TaskMove(task_move)))
}

/// The accent line where the dragged task would land, above every card.
fn paint_drop_line(ctx: &egui::Context, canvas: Rect, target: &DropTarget<'_>, slot: &DropSlot) {
    let layer = LayerId::new(Order::Foreground, egui::Id::unique("fc-todo-drop-line"));
    let painter = ctx.layer_painter(layer).with_clip_rect(canvas);
    let start = target.geo.at(vec(slot.line_start));
    let end = target.geo.at(vec2(target.layout.width - PAD_X, slot.line_start.y));
    painter.line_segment([start, end], Stroke::new(DROP_LINE_WIDTH, theme::accent()));
    painter.circle_filled(start, DROP_DOT_RADIUS, theme::accent());
}

fn to_local(geo: &Geo, screen: Pos2) -> V2 {
    let local = (screen - geo.at(Vec2::ZERO)) / geo.scale;
    fc_core::v2(local.x, local.y)
}

fn drag_state(ctx: &egui::Context) -> Option<TaskDrag> {
    ctx.data(|data| data.get_temp(egui::Id::unique("fc-todo-task-drag")))
}

fn set_drag_state(ctx: &egui::Context, drag: Option<TaskDrag>) {
    let id = egui::Id::unique("fc-todo-task-drag");
    match drag {
        Some(drag) => ctx.data_mut(|data| {
            data.insert_temp(id, drag);
        }),
        None => ctx.data_mut(|data| data.remove::<TaskDrag>(id)),
    }
}

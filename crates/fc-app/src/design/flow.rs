//! Reordering inside an auto layout flow on the Design canvas: dropping a dragged layer at the slot under the
//! pointer (with an insertion line, F8.2) and the arrow keys that move the selected children along the flow
//! (F8.1). Ctrl+D needs nothing here: `items_duplicate` seats the copy after its original in core (F8.3).
//!
//! Where a layer goes is [`fc_core::auto_layout::flow_slot`] and [`flow_steps`], the same answers an agent gets
//! from `design_read` and applies as a `design_move` or a `design_apply` `move` with a slot; this module only turns
//! pointer positions and keys into those calls.

use crate::app::FrankApp;
use crate::canvas;
use crate::theme;
use eframe::egui::{Painter, Pos2, Rect, Stroke, StrokeKind};
use fc_core::auto_layout::{self, FlowSlot, FlowStep};
use fc_core::design_tree::apply::MoveOp;
use fc_core::design_tree::{DesignApply, DesignCommand, DesignMove, DesignOp, NodeRef};
use fc_core::{Command, Id, ItemKind, V2};

/// Width of the insertion line (screen points).
const INSERTION_LINE_WIDTH: f32 = 2.0;
/// Radius of the knobs at the ends of the insertion line (screen points).
const INSERTION_KNOB_RADIUS: f32 = 3.5;
/// Width of the outline that follows the pointer in place of the dragged layer (screen points).
const GHOST_OUTLINE_WIDTH: f32 = 1.0;

/// The slot a drag of `moving` would drop into at `point`: an auto layout frame under the pointer. `None` outside
/// design spaces and over anything that isn't such a frame.
pub fn drop_target(app: &FrankApp, moving: &[Id], point: V2) -> Option<FlowSlot> {
    if !super::is_design_board(app) || moving.is_empty() {
        return None;
    }
    let frame = auto_layout::flow_frame_at(&app.doc, point, moving)?;
    if !may_hold(app, frame, moving) {
        return None;
    }
    auto_layout::flow_slot(&app.doc, frame, point, moving)
}

/// A variant only moves inside its own component set, and only main components go into a set (the core refuses
/// the rest, `design_apply` `move`).
fn may_hold(app: &FrankApp, frame: Id, moving: &[Id]) -> bool {
    use fc_core::components::{self, ComponentRole};
    let is_set = |id: Id| matches!(app.doc.item(id).and_then(components::role), Some(ComponentRole::Set(_)));
    moving.iter().filter_map(|id| app.doc.item(*id)).all(|item| {
        let own_set = item.frame.filter(|holder| is_set(*holder));
        match own_set {
            Some(set) => set == frame,
            None => !is_set(frame) || components::is_main(item),
        }
    })
}

/// Drops `moving` into the flow at `slot`: one `design_move` with the slot (or at the end of an empty flow).
pub fn drop_into(app: &mut FrankApp, moving: &[Id], slot: &FlowSlot) {
    let (parent, index) = match slot.slot {
        Some(_) => (None, None),
        None => (Some(slot.frame), None),
    };
    let moved = DesignMove { board: app.current, items: moving.to_vec(), parent, index, slot: slot.slot };
    canvas::emit(app, Command::Design(DesignCommand::Move(moved)));
}

/// Arrow keys on selected children of an auto layout: along the flow they move the selection one place (Shift:
/// to the end). Returns whether the keys were taken, which is also when the arrow points across the flow, since a
/// child of a flow can't be nudged. `false` for anything else, which nudges as usual.
pub fn reorder_with_arrow(app: &mut FrankApp, direction: V2, is_big_step: bool) -> bool {
    // Arrows nudge a path's anchor while its points are being edited.
    if !super::is_design_board(app) || app.design_ui.vector_edit.is_some() {
        return false;
    }
    let Some(frame) = common_flow_frame(app) else { return false };
    let is_column = flows_down(app, frame);
    let along = if is_column { direction.y } else { direction.x };
    if along == 0.0 {
        return true;
    }
    let step = match (along < 0.0, is_big_step) {
        (true, false) => FlowStep::Earlier,
        (false, false) => FlowStep::Later,
        (true, true) => FlowStep::First,
        (false, true) => FlowStep::Last,
    };
    let moves = auto_layout::flow_steps(&app.doc, frame, &app.sel.items, step);
    if moves.is_empty() {
        return true;
    }
    let ops = moves
        .into_iter()
        .map(|(item, slot)| MoveOp { node: NodeRef::Id(item), parent: None, index: None, slot: Some(slot) })
        .map(DesignOp::Move)
        .collect();
    let apply = DesignApply { board: app.current, ops };
    canvas::emit(app, Command::Design(DesignCommand::Apply(apply)));
    true
}

/// Whether the frame's children flow top to bottom (the arrows that matter are then up and down).
fn flows_down(app: &FrankApp, frame: Id) -> bool {
    let Some(ItemKind::Frame(data)) = app.doc.item(frame).map(|item| &item.kind) else { return false };
    data.layout.as_ref().is_some_and(|layout| layout.direction == auto_layout::Direction::Vertical)
}

/// The auto layout frame every selected layer is a free, unlocked child of. `None` when the selection is empty,
/// spans frames, or holds something the layout doesn't place (a hidden layer, one that ignores auto layout).
fn common_flow_frame(app: &FrankApp) -> Option<Id> {
    let first = app.sel.items.first().and_then(|id| app.doc.item(*id))?;
    let frame = first.frame?;
    let flow = auto_layout::flow_children(&app.doc, frame);
    let is_all_in_flow = app.sel.items.iter().all(|id| {
        let is_unlocked = app.doc.item(*id).is_some_and(|item| !item.is_locked);
        is_unlocked && flow.contains(id)
    });
    is_all_in_flow.then_some(frame)
}

/// Paints where the dragged layers would land: the insertion line, and an outline of each dragged layer following
/// the pointer, since the layers themselves wait in the flow until the drop.
pub fn paint_drop(app: &FrankApp, painter: &Painter, rect: Rect, slot: &FlowSlot, origins: &[(Id, V2)], delta: V2) {
    let cam = app.canvas.cam;
    let line = Stroke::new(INSERTION_LINE_WIDTH, theme::accent());
    let (from, to) = (cam.to_screen(rect, slot.line.from), cam.to_screen(rect, slot.line.to));
    painter.line_segment([from, to], line);
    for end in [from, to] {
        painter.circle(end, INSERTION_KNOB_RADIUS, canvas::paint::knob_fill(), line);
    }
    let outline = Stroke::new(GHOST_OUTLINE_WIDTH, theme::accent());
    for (id, origin) in origins {
        let Some(item) = app.doc.item(*id) else { continue };
        let centre = *origin + delta;
        let half = item.transform.size * 0.5;
        let corners: [Pos2; 2] = [cam.to_screen(rect, centre - half), cam.to_screen(rect, centre + half)];
        painter.rect_stroke(Rect::from_two_pos(corners[0], corners[1]), 0.0, outline, StrokeKind::Inside);
    }
}

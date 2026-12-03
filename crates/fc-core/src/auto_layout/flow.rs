//! Where children sit in a frame's flow, for the gestures that reorder them (Design: drop at the slot under the
//! pointer with an insertion line, arrow keys that move a child along the flow). The flow order is the layer order
//! (the bottom layer comes first), so a place in the flow is a [`LayerSlot`] next to a sibling, and a reorder is a
//! `design_move` (or a `design_apply` `move`) with that slot, which the layout then follows.
//!
//! The queries read the board and decide; only [`seat_copies`] changes it.

use super::{AutoLayout, Direction};
use crate::kinds::frame::{self, Frame};
use crate::layers::LayerSlot;
use crate::math::{Aabb, V2, v2};
use crate::model::{Document, Id, ItemKind};

/// The line the app draws where a dragged child would land (world units).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SlotLine {
    pub from: V2,
    pub to: V2,
}

/// A place among the in-flow children of a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlowSlot {
    pub frame: Id,
    /// Where the moved layers go, next to a child of the flow. `None`: the frame has no other child in its flow.
    pub slot: Option<LayerSlot>,
    /// How many in-flow children (not counting the moving ones) come before it.
    pub index: usize,
    pub line: SlotLine,
}

/// What an arrow key (or its Shift version) does to the selected children of a flow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlowStep {
    /// One place earlier in the flow (left in a row, up in a column).
    Earlier,
    /// One place later.
    Later,
    /// The first place of the flow.
    First,
    /// The last place of the flow.
    Last,
}

/// The children of `frame` that the layout places, in flow order. Children that ignore auto layout, hidden ones and
/// group members (a group flows as itself) are left out. Empty when the frame has no auto layout.
pub fn flow_children(doc: &Document, frame: Id) -> Vec<Id> {
    let Some(item) = doc.item(frame) else { return Vec::new() };
    let ItemKind::Frame(Frame { layout: Some(_), children, .. }) = &item.kind else { return Vec::new() };
    doc.items
        .iter()
        .filter(|child| child.frame == Some(frame) && child.parent.is_none() && child.group.is_none())
        .filter(|child| !child.is_hidden && !children.get(&child.id).is_some_and(|layout| layout.is_absolute))
        .map(|child| child.id)
        .collect()
}

/// The frame with auto layout under `point` that the `moving` items could be dropped into: the topmost frame there,
/// when it has auto layout. A moving frame never targets itself or what it holds.
pub fn flow_frame_at(doc: &Document, point: V2, moving: &[Id]) -> Option<Id> {
    let parents = frame::parents(doc);
    let mut excluded: std::collections::HashSet<Id> = moving.iter().copied().collect();
    for item in moving {
        excluded.extend(frame::descendants(doc, &parents, *item));
    }
    let target = frame::frame_at(doc, point, &excluded)?;
    let has_layout = matches!(&doc.item(target)?.kind, ItemKind::Frame(Frame { layout: Some(_), .. }));
    has_layout.then_some(target)
}

/// The slot of `frame`'s flow nearest to `point`, with the other `moving` children taken out of it: before the
/// child the pointer is nearest to when it is on that child's leading half (left of its centre in a row or grid,
/// above it in a column), after it otherwise. `None` when `frame` has no auto layout.
pub fn flow_slot(doc: &Document, frame: Id, point: V2, moving: &[Id]) -> Option<FlowSlot> {
    let item = doc.item(frame)?;
    let ItemKind::Frame(Frame { layout: Some(layout), .. }) = &item.kind else { return None };
    let others: Vec<Id> = flow_children(doc, frame).into_iter().filter(|child| !moving.contains(child)).collect();
    let is_column = layout.direction == Direction::Vertical;
    let boxes: Vec<(Id, Aabb)> =
        others.iter().filter_map(|child| Some((*child, doc.item(*child)?.transform.aabb()))).collect();
    let Some((nearest, (id, bounds))) = boxes
        .iter()
        .enumerate()
        .min_by(|(_, (_, a)), (_, (_, b))| distance_to(a, point).total_cmp(&distance_to(b, point)))
    else {
        return Some(FlowSlot { frame, slot: None, index: 0, line: empty_line(item.transform.aabb(), layout) });
    };
    let centre = (bounds.min + bounds.max) * 0.5;
    let is_before = if is_column { point.y < centre.y } else { point.x < centre.x };
    let half_gap = layout.gap.max(0.0) * 0.5;
    let (slot, index, at) = if is_before {
        (LayerSlot::Behind(*id), nearest, if is_column { bounds.min.y } else { bounds.min.x } - half_gap)
    } else {
        (LayerSlot::InFrontOf(*id), nearest + 1, if is_column { bounds.max.y } else { bounds.max.x } + half_gap)
    };
    let line = if is_column {
        SlotLine { from: v2(bounds.min.x, at), to: v2(bounds.max.x, at) }
    } else {
        SlotLine { from: v2(at, bounds.min.y), to: v2(at, bounds.max.y) }
    };
    Some(FlowSlot { frame, slot: Some(slot), index, line })
}

/// The line in a frame with nothing in its flow: at its padding edge, along the whole inside.
fn empty_line(bounds: Aabb, layout: &AutoLayout) -> SlotLine {
    let padding = layout.padding;
    let (min, max) = (bounds.min, bounds.max);
    if layout.direction == Direction::Vertical {
        let y = min.y + padding.top;
        SlotLine { from: v2(min.x + padding.left, y), to: v2(max.x - padding.right, y) }
    } else {
        let x = min.x + padding.left;
        SlotLine { from: v2(x, min.y + padding.top), to: v2(x, max.y - padding.bottom) }
    }
}

/// How far `point` is from a box (0 inside it).
fn distance_to(bounds: &Aabb, point: V2) -> f32 {
    let dx = (bounds.min.x - point.x).max(0.0).max(point.x - bounds.max.x);
    let dy = (bounds.min.y - point.y).max(0.0).max(point.y - bounds.max.y);
    dx.hypot(dy)
}

/// The moves that take the `selected` children of `frame` one step along its flow, as `(child, slot)` pairs to
/// apply one after the other (each slot names a sibling as it stands once the moves before it are done). A block
/// of selected children moves together and stops at the end; selected children that aren't in the flow are left
/// alone. Empty when nothing would change.
pub fn flow_steps(doc: &Document, frame: Id, selected: &[Id], step: FlowStep) -> Vec<(Id, LayerSlot)> {
    let mut order = flow_children(doc, frame);
    let is_selected = |id: &Id| selected.contains(id);
    let mut moves = Vec::new();
    match step {
        FlowStep::Earlier => {
            for at in 1..order.len() {
                if is_selected(&order[at]) && !is_selected(&order[at - 1]) {
                    moves.push((order[at], LayerSlot::Behind(order[at - 1])));
                    order.swap(at - 1, at);
                }
            }
        }
        FlowStep::Later => {
            for at in (0..order.len().saturating_sub(1)).rev() {
                if is_selected(&order[at]) && !is_selected(&order[at + 1]) {
                    moves.push((order[at], LayerSlot::InFrontOf(order[at + 1])));
                    order.swap(at, at + 1);
                }
            }
        }
        FlowStep::First => {
            let Some(first_other) = order.iter().copied().find(|id| !is_selected(id)) else { return moves };
            let selected_count = order.iter().filter(|id| is_selected(id)).count();
            let is_at_front = order.iter().take_while(|id| is_selected(id)).count() == selected_count;
            if !is_at_front {
                let selected_in_order = order.iter().filter(|id| is_selected(id));
                moves.extend(selected_in_order.map(|id| (*id, LayerSlot::Behind(first_other))));
            }
        }
        FlowStep::Last => {
            let Some(last_other) = order.iter().rev().copied().find(|id| !is_selected(id)) else { return moves };
            let selected_count = order.iter().filter(|id| is_selected(id)).count();
            let is_at_back = order.iter().rev().take_while(|id| is_selected(id)).count() == selected_count;
            if !is_at_back {
                let mut after = last_other;
                for id in order.iter().filter(|id| is_selected(id)) {
                    moves.push((*id, LayerSlot::InFrontOf(after)));
                    after = *id;
                }
            }
        }
    }
    moves
}

/// Seats duplicates in the flow of the frame their original is in: each copy goes right after its original and gets
/// the original's sizing (Fill, Hug, limits), as a copy made by `design_apply` `copy` does. `pairs` holds
/// `(original, copy)`. Originals outside an auto layout flow leave their copies where they are.
pub(crate) fn seat_copies(doc: &mut Document, pairs: &[(Id, Id)]) {
    for (original, copy) in pairs {
        let Some(frame) = doc.item(*original).and_then(|item| item.frame) else { continue };
        if !flow_children(doc, frame).contains(original) || doc.item(*copy).and_then(|item| item.frame) != Some(frame) {
            continue;
        }
        if let Some(ItemKind::Frame(data)) = doc.item_mut(frame).map(|item| &mut item.kind)
            && let Some(layout) = data.children.get(original).copied()
        {
            data.children.insert(*copy, layout);
        }
        // The copy exists and so does its original, so the move can't be refused.
        let _ = crate::layers::move_layers(doc, &[*copy], LayerSlot::InFrontOf(*original));
    }
}

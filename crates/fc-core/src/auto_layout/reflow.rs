//! Applied after every board command (`command.rs`): membership of frames with auto layout, then layout inside
//! out for hug sizes and outside in for places and fill sizes, then constraints of frames that changed size.

use super::{AutoLayout, ChildLayout, FlowChild, FrameSizing, MIN_ITEM_SIZE, Sizing, arrange, constrain};
use crate::kinds::frame::{self, Frame};
use crate::math::{Aabb, V2, v2};
use crate::model::{Document, Id, ItemKind};
use std::collections::HashMap;

/// Where every item was before a board command, so [`Before::reflow`] can tell what the command moved or resized.
pub struct Before {
    boxes: HashMap<Id, (V2, V2)>,
}

impl Before {
    /// Notes the board before a command. `None` when it has no frame, so boards without frames pay one scan.
    pub fn note(doc: &Document) -> Option<Before> {
        if !doc.items.iter().any(|item| frame::is_frame(&item.kind)) {
            return None;
        }
        let boxes = doc.items.iter().map(|item| (item.id, (item.transform.pos, item.transform.size))).collect();
        Some(Before { boxes })
    }

    /// Updates auto layout membership, lays out every frame with auto layout and applies constraints (see the
    /// module doc).
    pub fn reflow(self, doc: &mut Document) {
        update_membership(doc, &self);
        let parents = frame::parents(doc);
        let frames = frames_by_depth(doc, &parents);
        for frame_id in frames.iter().rev() {
            hug_frame(doc, &parents, *frame_id);
        }
        for frame_id in &frames {
            lay_out_frame(doc, &parents, &self, *frame_id);
        }
    }

    fn was(&self, item: Id) -> Option<(V2, V2)> {
        self.boxes.get(&item).copied()
    }
}

pub(super) fn frame_data(doc: &Document, id: Id) -> Option<&Frame> {
    match &doc.item(id)?.kind {
        ItemKind::Frame(data) => Some(data),
        _ => None,
    }
}

pub(super) fn frame_data_mut(doc: &mut Document, id: Id) -> Option<&mut Frame> {
    match &mut doc.item_mut(id)?.kind {
        ItemKind::Frame(data) => Some(data),
        _ => None,
    }
}

/// Members leave a frame with auto layout when they were moved out of it on their own (not with the frame), and
/// items that landed inside it join. Removals run first so an item moved from one frame to another joins the new
/// one at once.
fn update_membership(doc: &mut Document, before: &Before) {
    let auto_frames: Vec<(usize, Id)> = doc
        .items
        .iter()
        .enumerate()
        .filter(|(_, item)| matches!(&item.kind, ItemKind::Frame(data) if data.layout.is_some()))
        .map(|(index, item)| (index, item.id))
        .collect();
    if auto_frames.is_empty() {
        return;
    }
    let index_of: HashMap<Id, usize> = doc.items.iter().enumerate().map(|(index, item)| (item.id, index)).collect();
    for (frame_index, frame_id) in &auto_frames {
        let frame_item = &doc.items[*frame_index];
        let frame_box = frame_item.transform.aabb();
        let frame_delta = before.was(*frame_id).map_or(V2::ZERO, |(pos, _)| frame_item.transform.pos - pos);
        let Some(data) = frame_data(doc, *frame_id) else { continue };
        let leaving: Vec<Id> = data
            .children
            .keys()
            .copied()
            .filter(|member| {
                let Some(index) = index_of.get(member) else { return true };
                let item = &doc.items[*index];
                if *index < *frame_index || item.parent.is_some() {
                    return true;
                }
                let was_moved_alone =
                    before.was(*member).is_none_or(|(pos, _)| item.transform.pos - pos != frame_delta);
                let bounds = item.transform.aabb();
                was_moved_alone && !frame_box.contains((bounds.min + bounds.max) * 0.5)
            })
            .collect();
        if let Some(data) = frame_data_mut(doc, *frame_id) {
            for member in leaving {
                data.children.remove(&member);
            }
        }
    }
    let parents = frame::parents(doc);
    for (_, frame_id) in auto_frames {
        let joining: Vec<Id> =
            parents.iter().filter(|(_, parent)| **parent == frame_id).map(|(item, _)| *item).collect();
        if let Some(data) = frame_data_mut(doc, frame_id) {
            for item in joining {
                data.children.entry(item).or_default();
            }
        }
    }
}

/// Every frame, outer frames first (by nesting depth, then layer order).
fn frames_by_depth(doc: &Document, parents: &HashMap<Id, Id>) -> Vec<Id> {
    let depth = |id: Id| {
        let mut count = 0usize;
        let mut current = id;
        while let Some(parent) = parents.get(&current) {
            count += 1;
            current = *parent;
        }
        count
    };
    let mut frames: Vec<(usize, Id)> =
        doc.items.iter().filter(|item| frame::is_frame(&item.kind)).map(|item| (depth(item.id), item.id)).collect();
    frames.sort_by_key(|(depth, _)| *depth);
    frames.into_iter().map(|(_, id)| id).collect()
}

/// The direct children of `frame` in layer order (its flow order).
fn children_of(doc: &Document, parents: &HashMap<Id, Id>, frame: Id) -> Vec<Id> {
    doc.items.iter().filter(|item| parents.get(&item.id) == Some(&frame)).map(|item| item.id).collect()
}

/// The frame's layout as it applies now: an axis its own parent fills is fixed, not hugged.
fn effective_layout(doc: &Document, parents: &HashMap<Id, Id>, frame_id: Id) -> Option<AutoLayout> {
    let mut layout = frame_data(doc, frame_id)?.layout.clone()?;
    let outer = parents.get(&frame_id).and_then(|parent| frame_data(doc, *parent));
    if let Some(outer) = outer.filter(|outer| outer.layout.is_some()) {
        let child = outer.children.get(&frame_id).copied().unwrap_or_default();
        if child.width == Sizing::Fill {
            layout.width = FrameSizing::Fixed;
        }
        if child.height == Sizing::Fill {
            layout.height = FrameSizing::Fixed;
        }
    }
    Some(layout)
}

/// The members as the layout sees them. A hidden member takes no room, as in Figma.
fn flow_children(doc: &Document, frame_data: &Frame, members: &[Id]) -> Vec<FlowChild> {
    members
        .iter()
        .map(|member| {
            let item = doc.item(*member);
            let size = item.map_or(V2::ZERO, |item| item.transform.size);
            let mut layout = frame_data.children.get(member).copied().unwrap_or_default();
            layout.is_absolute |= item.is_some_and(|item| item.is_hidden);
            FlowChild { size, layout }
        })
        .collect()
}

/// Sets a frame that hugs to the size of its content, keeping its top-left corner.
fn hug_frame(doc: &mut Document, parents: &HashMap<Id, Id>, frame_id: Id) {
    let Some(layout) = effective_layout(doc, parents, frame_id) else { return };
    if layout.width == FrameSizing::Fixed && layout.height == FrameSizing::Fixed {
        return;
    }
    let members = children_of(doc, parents, frame_id);
    let Some(data) = frame_data(doc, frame_id) else { return };
    let children = flow_children(doc, data, &members);
    let Some(item) = doc.item(frame_id) else { return };
    let arranged = arrange(item.transform.size, &layout, &children);
    set_box_keeping_corner(doc, frame_id, arranged.frame_size);
}

fn set_box_keeping_corner(doc: &mut Document, id: Id, size: V2) {
    let Some(item) = doc.item_mut(id) else { return };
    if item.transform.size == size {
        return;
    }
    let corner = item.transform.pos - item.transform.size * 0.5;
    item.transform.size = size;
    item.transform.pos = corner + size * 0.5;
}

/// Lays out one frame's children: by its auto layout, or by their constraints when the frame changed size, or
/// along with it when it moved (moved by an outer layout, since the user's moves are followed already).
fn lay_out_frame(doc: &mut Document, parents: &HashMap<Id, Id>, before: &Before, frame_id: Id) {
    let members = children_of(doc, parents, frame_id);
    let Some(item) = doc.item(frame_id) else { return };
    let frame_box = item.transform.aabb();
    if let Some(layout) = effective_layout(doc, parents, frame_id) {
        let Some(data) = frame_data(doc, frame_id) else { return };
        let children = flow_children(doc, data, &members);
        let arranged = arrange(item.transform.size, &layout, &children);
        set_box_keeping_corner(doc, frame_id, arranged.frame_size);
        let corner = frame_box.min;
        for (member, placed) in members.iter().zip(arranged.boxes) {
            let Some(placed) = placed else { continue };
            place_item(doc, *member, Aabb { min: corner + placed.min, max: corner + placed.max });
        }
        return;
    }
    let Some((old_pos, old_size)) = before.was(frame_id) else { return };
    let old_box = Aabb { min: old_pos - old_size * 0.5, max: old_pos + old_size * 0.5 };
    if old_box == frame_box {
        return;
    }
    let is_resized = old_size != frame_box.max - frame_box.min;
    let Some(data) = frame_data(doc, frame_id) else { return };
    let settings: Vec<(Id, ChildLayout)> =
        members.iter().map(|member| (*member, data.children.get(member).copied().unwrap_or_default())).collect();
    for (member, child) in settings {
        let Some(child_item) = doc.item(member) else { continue };
        let Some((pos, size)) = before.was(member) else { continue };
        let is_untouched = child_item.transform.pos == pos && (!is_resized || child_item.transform.size == size);
        if !is_untouched {
            continue;
        }
        if !is_resized {
            let delta = frame_box.min - old_box.min;
            if let Some(child_item) = doc.item_mut(member) {
                child_item.transform.pos = child_item.transform.pos + delta;
            }
            continue;
        }
        let bounds = Aabb { min: pos - size * 0.5, max: pos + size * 0.5 };
        let (left, right) = constrain(
            child.constraints.horizontal,
            (old_box.min.x, old_box.max.x),
            (frame_box.min.x, frame_box.max.x),
            bounds.min.x,
            bounds.max.x,
        );
        let (top, bottom) = constrain(
            child.constraints.vertical,
            (old_box.min.y, old_box.max.y),
            (frame_box.min.y, frame_box.max.y),
            bounds.min.y,
            bounds.max.y,
        );
        place_item(doc, member, Aabb { min: v2(left, top), max: v2(right, bottom) });
    }
}

/// Puts an item in a box. Pen paths keep their size (their points would need scaling) and are only moved.
fn place_item(doc: &mut Document, id: Id, placed: Aabb) {
    let Some(item) = doc.item_mut(id) else { return };
    let size = placed.max - placed.min;
    if !matches!(item.kind, ItemKind::Path { .. }) {
        item.transform.size = size.max(v2(MIN_ITEM_SIZE, MIN_ITEM_SIZE));
    }
    let corner_offset = if matches!(item.kind, ItemKind::Path { .. }) { item.transform.size * 0.5 } else { size * 0.5 };
    item.transform.pos = placed.min + corner_offset;
}

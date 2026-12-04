//! Applied after every board command (`command.rs`): membership of frames with auto layout, then layout inside
//! out for hug sizes and outside in for places and fill sizes, then constraints of frames that changed size.

use super::{
    AutoLayout, ChildLayout, Constraint, ConstraintReference, FlowChild, FrameSizing, MIN_ITEM_SIZE, Sizing, arrange,
    constrain, track,
};
use crate::layout_guides::{GuideKind, LayoutGuide};
use crate::design_tree::apply::FittedFrames;
use crate::kinds::frame::{self, Frame};
use crate::math::{Aabb, V2, v2};
use crate::model::{Document, Id, ItemKind};
use crate::typography::TextResize;
use std::collections::HashMap;

/// Where every item was before a board command, so [`Before::reflow`] can tell what the command moved or resized,
/// and how every text label in a frame looked, so it can tell which ones to measure again.
pub struct Before {
    boxes: HashMap<Id, (V2, V2)>,
    texts: HashMap<Id, u64>,
    /// Where the items the command created were when it finished, before any layout: what their children were
    /// placed from (`design_apply` positions children from their new parent's corner).
    created: HashMap<Id, (V2, V2)>,
    fitted: FittedFrames,
}

impl Before {
    /// Notes the board before a command: one entry per item, so the command's new items can be told apart.
    pub fn note(doc: &Document) -> Before {
        let boxes = doc.items.iter().map(|item| (item.id, (item.transform.pos, item.transform.size))).collect();
        let has_frames = doc.items.iter().any(|item| frame::is_frame(&item.kind));
        let texts = if has_frames {
            doc.items.iter().filter_map(|item| Some((item.id, text_key(item)?))).collect()
        } else {
            HashMap::new()
        };
        Before { boxes, texts, created: HashMap::new(), fitted: FittedFrames::new() }
    }

    /// Keeps every item's frame true (`frame::settle`), lays out every frame with auto layout and applies
    /// constraints (see the module doc). Nothing to do on a board without frames.
    pub(crate) fn reflow(self, doc: &mut Document, adoption: frame::Adoption) {
        self.reflow_with_fits(doc, adoption, FittedFrames::new());
    }

    pub(crate) fn reflow_with_fits(mut self, doc: &mut Document, adoption: frame::Adoption, fitted: FittedFrames) {
        self.fitted = fitted;
        let was: HashMap<Id, V2> = self.boxes.iter().map(|(id, (pos, _))| (*id, *pos)).collect();
        for item in doc.items.iter().filter(|item| !self.boxes.contains_key(&item.id)) {
            self.created.insert(item.id, (item.transform.pos, item.transform.size));
        }
        frame::settle(doc, &was, adoption);
        let parents = frame::parents(doc);
        if parents.is_empty() && !doc.items.iter().any(|item| frame::is_frame(&item.kind)) {
            return;
        }
        let frames = frames_by_depth(doc, &parents);
        self.fit_texts(doc, TextPass::Changed);
        for frame_id in frames.iter().rev() {
            hug_frame(doc, &parents, *frame_id);
        }
        let wrap_widths = wrap_widths(doc);
        for frame_id in &frames {
            lay_out_frame(doc, &parents, &self, *frame_id);
        }
        // A text the layout gave a new width (fill) wraps again, and so does a wrap frame's flow; their frames hug
        // their new height.
        let has_rewrapped_text = self.fit_texts(doc, TextPass::Rewrapped);
        if has_rewrapped_text || wrap_widths != self::wrap_widths(doc) {
            for frame_id in frames.iter().rev() {
                hug_frame(doc, &parents, *frame_id);
            }
            for frame_id in &frames {
                lay_out_frame(doc, &parents, &self, *frame_id);
            }
        }
    }

    /// Sizes text labels in frames to their text (`design_tree::text::fit`): the ones the command created or whose
    /// text or type it changed, and fixed-width ones whose width changed. Labels nobody touched keep the size the
    /// app measured. Returns whether a size changed.
    fn fit_texts(&self, doc: &mut Document, pass: TextPass) -> bool {
        let mut is_changed = false;
        for item in doc.items.iter_mut() {
            if item.frame.is_none() {
                continue;
            }
            let Some(key) = text_key(item) else { continue };
            let is_rewrapping = crate::design_tree::text::resize(item) == TextResize::AutoHeight
                && self.was(item.id).is_none_or(|(_, size)| size.x != item.transform.size.x);
            let wants_fit = match pass {
                TextPass::Changed => self.texts.get(&item.id) != Some(&key) || is_rewrapping,
                TextPass::Rewrapped => is_rewrapping,
            };
            if wants_fit {
                is_changed |= crate::design_tree::text::fit(item);
            }
        }
        is_changed
    }

    fn was(&self, item: Id) -> Option<(V2, V2)> {
        self.boxes.get(&item).copied()
    }
}

/// The width of every frame whose auto layout wraps, in layer order.
fn wrap_widths(doc: &Document) -> Vec<(Id, f32)> {
    doc.items
        .iter()
        .filter_map(|item| match &item.kind {
            ItemKind::Frame(Frame { layout: Some(layout), .. }) if layout.direction == super::Direction::Wrap => {
                Some((item.id, item.transform.size.x))
            }
            _ => None,
        })
        .collect()
}

/// Which text labels [`Before::fit_texts`] measures.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TextPass {
    /// Created or changed by the command, or rewrapped.
    Changed,
    /// Given a new width by the layout.
    Rewrapped,
}

/// A hash of what a text label's size depends on: its text, font size and typeface. `None` for other kinds.
fn text_key(item: &crate::model::Item) -> Option<u64> {
    use std::hash::{Hash, Hasher};
    let ItemKind::Text { text, font_size } = &item.kind else { return None };
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    font_size.to_bits().hash(&mut hasher);
    if let Some(typeface) = &item.typeface {
        typeface.family.hash(&mut hasher);
        typeface.weight.hash(&mut hasher);
        let typography = &typeface.typography;
        typography.line_height_percent.map(f32::to_bits).hash(&mut hasher);
        typography.letter_spacing_percent.to_bits().hash(&mut hasher);
        typography.resize.hash(&mut hasher);
        typography.case.hash(&mut hasher);
    }
    Some(hasher.finish())
}

pub(super) fn frame_data(doc: &Document, id: Id) -> Option<&Frame> {
    match &doc.item(id)?.kind {
        ItemKind::Frame(data) => Some(data),
        _ => None,
    }
}

/// Every frame, outer frames first (by nesting depth, then layer order).
fn frames_by_depth(doc: &Document, parents: &HashMap<Id, Id>) -> Vec<Id> {
    let depth = |id: Id| frame::ancestors(parents, id).count();
    let mut frames: Vec<(usize, Id)> =
        doc.items.iter().filter(|item| frame::is_frame(&item.kind)).map(|item| (depth(item.id), item.id)).collect();
    frames.sort_by_key(|(depth, _)| *depth);
    frames.into_iter().map(|(_, id)| id).collect()
}

/// The direct children of `frame` in layer order (its flow order). A group's members flow as their group.
fn children_of(doc: &Document, parents: &HashMap<Id, Id>, frame: Id) -> Vec<Id> {
    doc.items
        .iter()
        .filter(|item| item.group.is_none() && parents.get(&item.id) == Some(&frame))
        .map(|item| item.id)
        .collect()
}

/// Which pass of [`Before::reflow`] asks for a frame's layout.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pass {
    /// Inside out: frames take the size of their content.
    Hug,
    /// Outside in: frames place their children in the size they were given.
    Place,
}

/// The frame's layout as it applies now: an axis its own parent fills is fixed, not hugged. In the hug pass a
/// frame that fills the height of a grid cell still hugs its content first, so its row can hug the tallest card
/// before every card in the row is stretched to it (CSS grid's auto rows).
fn effective_layout(doc: &Document, parents: &HashMap<Id, Id>, frame_id: Id, pass: Pass) -> Option<AutoLayout> {
    let mut layout = frame_data(doc, frame_id)?.layout.clone()?;
    let outer = parents.get(&frame_id).and_then(|parent| frame_data(doc, *parent));
    if let Some(outer) = outer.filter(|outer| outer.layout.is_some()) {
        let child = outer.children.get(&frame_id).copied().unwrap_or_default();
        let is_grid = outer.layout.as_ref().is_some_and(|outer| outer.direction == super::Direction::Grid);
        if child.width == Sizing::Fill {
            layout.width = FrameSizing::Fixed;
        }
        if child.height == Sizing::Fill {
            let hugs_into_its_row = is_grid && pass == Pass::Hug;
            layout.height = if hugs_into_its_row { FrameSizing::Hug } else { FrameSizing::Fixed };
        }
    }
    Some(layout)
}

/// The members as the layout sees them. A hidden member takes no room, as in Figma.
fn flow_children(doc: &Document, frame_data: &Frame, members: &[Id]) -> Vec<FlowChild> {
    let needs_baselines = frame_data.layout.as_ref().is_some_and(|layout| layout.is_baseline_aligned);
    members
        .iter()
        .map(|member| {
            let item = doc.item(*member);
            let size = item.map_or(V2::ZERO, |item| item.transform.size);
            let mut layout = frame_data.children.get(member).copied().unwrap_or_default();
            layout.is_absolute |= item.is_some_and(|item| item.is_hidden);
            let baseline = item.filter(|_| needs_baselines).and_then(text_baseline);
            FlowChild { size, layout, baseline }
        })
        .collect()
}

/// How far below a text label's top its first baseline sits, with the label's vertical alignment in a fixed box.
/// `None` for anything else (it lines up on its bottom edge).
fn text_baseline(item: &crate::model::Item) -> Option<f32> {
    use crate::design_tree::text;
    use crate::typography::{TextResize, VerticalAlign};
    let setting = text::setting(item)?;
    let baseline = crate::text_metrics::first_baseline(&setting);
    if text::resize(item) != TextResize::Fixed {
        return Some(baseline);
    }
    let text_height = text::measure(item)?.height;
    let room = (item.transform.size.y - text_height).max(0.0);
    let vertical_align = item.typeface.as_ref().map(|typeface| typeface.typography.vertical_align).unwrap_or_default();
    let offset = match vertical_align {
        VerticalAlign::Top => 0.0,
        VerticalAlign::Middle => room * 0.5,
        VerticalAlign::Bottom => room,
    };
    Some(baseline + offset)
}

/// Sets a frame that hugs to the size of its content, keeping its top-left corner.
fn hug_frame(doc: &mut Document, parents: &HashMap<Id, Id>, frame_id: Id) {
    let Some(layout) = effective_layout(doc, parents, frame_id, Pass::Hug) else { return };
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

/// Gives an item a new size and keeps its top-left corner where it is. On a turned item the corner is the turned one:
/// the box grows along its own axes.
fn set_box_keeping_corner(doc: &mut Document, id: Id, size: V2) {
    let Some(item) = doc.item_mut(id) else { return };
    if item.transform.size == size {
        return;
    }
    if item.transform.rotation != 0.0 {
        let rotation = item.transform.rotation;
        let corner = item.transform.pos + (item.transform.size * -0.5).rotate(rotation);
        item.transform.size = size;
        item.transform.pos = corner + (size * 0.5).rotate(rotation);
        return;
    }
    let corner = item.transform.pos - item.transform.size * 0.5;
    item.transform.size = size;
    item.transform.pos = corner + size * 0.5;
}

/// The box a frame lays its content out in, in world units. A turned frame's content is laid out in the frame's own
/// axes (see [`lay_out_frame`]), so its box here is the one before the turn, the one `Before` noted.
fn layout_box(transform: &crate::model::Transform) -> Aabb {
    if transform.rotation == 0.0 {
        return transform.aabb();
    }
    Aabb { min: transform.pos - transform.size * 0.5, max: transform.pos + transform.size * 0.5 }
}

/// Lays out one frame's children: by its auto layout, or by their constraints when the frame changed size, or
/// along with it when it moved (moved by an outer layout, since the user's moves are followed already).
fn lay_out_frame(doc: &mut Document, parents: &HashMap<Id, Id>, before: &Before, frame_id: Id) {
    let members = children_of(doc, parents, frame_id);
    let Some(item) = doc.item(frame_id) else { return };
    let frame_box = layout_box(&item.transform);
    if let Some(layout) = effective_layout(doc, parents, frame_id, Pass::Place) {
        let Some(data) = frame_data(doc, frame_id) else { return };
        let children = flow_children(doc, data, &members);
        let arranged = arrange(item.transform.size, &layout, &children);
        // The frame's top-left corner, which stays put: on a turned frame the corner of its own axes, and the
        // children go where the same offsets lead from it along those axes (they turn with the frame as one piece).
        let rotation = item.transform.rotation;
        let corner = if rotation == 0.0 {
            frame_box.min
        } else {
            item.transform.pos + (item.transform.size * -0.5).rotate(rotation)
        };
        set_box_keeping_corner(doc, frame_id, arranged.frame_size);
        let mut absolute = Vec::new();
        for (member, placed) in members.iter().zip(arranged.boxes) {
            let Some(placed) = placed else {
                absolute.push(*member);
                continue;
            };
            let in_world = if rotation == 0.0 {
                Aabb { min: corner + placed.min, max: corner + placed.max }
            } else {
                let center = corner + ((placed.min + placed.max) * 0.5).rotate(rotation);
                let half = (placed.max - placed.min) * 0.5;
                Aabb { min: center - half, max: center + half }
            };
            place_item(doc, *member, in_world);
        }
        // Children left out of the flow follow their constraints, as in a frame without auto layout.
        let laid_out_box = doc.item(frame_id).map_or(frame_box, |item| layout_box(&item.transform));
        follow_constraints(doc, before, frame_id, &absolute, laid_out_box);
        return;
    }
    follow_constraints(doc, before, frame_id, &members, frame_box);
}

/// Moves and resizes `members` of a frame that moved or changed size (from `before` to `frame_box`), each by its
/// constraints. Members the command itself moved or resized are left where it put them.
fn follow_constraints(doc: &mut Document, before: &Before, frame_id: Id, members: &[Id], frame_box: Aabb) {
    let frame_before = before.fitted.get(&frame_id).copied()
        .or_else(|| before.was(frame_id))
        .or_else(|| before.created.get(&frame_id).copied());
    let Some((old_pos, old_size)) = frame_before else {
        return;
    };
    let old_box = Aabb { min: old_pos - old_size * 0.5, max: old_pos + old_size * 0.5 };
    if old_box == frame_box || members.is_empty() {
        return;
    }
    let is_resized = old_size != frame_box.max - frame_box.min;
    let Some(data) = frame_data(doc, frame_id) else { return };
    let settings: Vec<(Id, ChildLayout)> =
        members.iter().map(|member| (*member, data.children.get(member).copied().unwrap_or_default())).collect();
    let guides = data.guides.clone();
    for (member, child) in settings {
        let Some(child_item) = doc.item(member) else { continue };
        let Some((pos, size)) = before.was(member).or_else(|| before.created.get(&member).copied()) else { continue };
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
        let constraints = child.constraints;
        let horizontal = Axis {
            constraint: constraints.horizontal,
            reference: (&guides, GuideKind::Columns, constraints.horizontal_reference),
            old: (old_box.min.x, old_box.max.x),
            new: (frame_box.min.x, frame_box.max.x),
        };
        let vertical = Axis {
            constraint: constraints.vertical,
            reference: (&guides, GuideKind::Rows, constraints.vertical_reference),
            old: (old_box.min.y, old_box.max.y),
            new: (frame_box.min.y, frame_box.max.y),
        };
        let (left, right) = horizontal.follow(bounds.min.x, bounds.max.x);
        let (top, bottom) = vertical.follow(bounds.min.y, bounds.max.y);
        place_item(doc, member, Aabb { min: v2(left, top), max: v2(right, bottom) });
    }
}


/// One axis of a frame that was resized, and how a child follows it.
struct Axis<'a> {
    constraint: Constraint,
    /// The frame's layout guides, the kind of guide this axis takes, and what the child is bound to.
    reference: (&'a [LayoutGuide], GuideKind, ConstraintReference),
    /// The frame's edges on this axis before and after.
    old: (f32, f32),
    new: (f32, f32),
}

impl Axis<'_> {
    /// Where a child's span `[start, end]` goes. Bound to a band of a layout guide, the band's edges before and
    /// after stand in for the frame's, so the child keeps its place in the band (B12.4).
    fn follow(&self, start: f32, end: f32) -> (f32, f32) {
        let (guides, kind, reference) = self.reference;
        let band = |(min, max): (f32, f32)| {
            let length = max - min;
            track::span(guides, kind, reference, length).map(|(from, to)| (min + from, min + to))
        };
        match (band(self.old), band(self.new)) {
            (Some(old), Some(new)) => constrain(self.constraint, old, new, start, end),
            _ => constrain(self.constraint, self.old, self.new, start, end),
        }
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

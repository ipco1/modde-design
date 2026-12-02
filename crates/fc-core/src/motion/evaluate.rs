//! What a composition looks like at an instant: pure functions over the board, nothing saved.
//!
//! [`pose_at`] samples the composition's tracks into a [`Pose`] (what each animated node changes); [`apply_pose`]
//! writes a pose onto a copy of the board, and [`frame_at`] does both. The viewer can draw from a pose without
//! copying the board (spec 0.4.7: only the open composition's tracks are evaluated); renders and agents use
//! [`frame_at`].
//!
//! A node's move, turn, scale and fade carry what is inside it, like a group in Figma Motion: the frame's children
//! move with the frame. Sizes and radii change on the node alone, and auto layout is not run again: motion is
//! drawn over the layout, the way CSS transforms are.

use super::composition::{Composition, KeyValue, Property, TimeLayer};
use crate::command::CommandError;
use crate::design_tree;
use crate::kinds::frame;
use crate::math::V2;
use crate::model::{Document, Id, ItemKind, Rgba};
use std::collections::HashMap;

/// What one animated node changes at an instant, relative to Design (see `composition.rs`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NodePose {
    pub node: Id,
    pub offset: V2,
    pub scale: f32,
    pub rotation_degrees: f32,
    pub opacity: f32,
    pub size_change: V2,
    pub radius_change: f32,
    pub fill: Option<Rgba>,
    /// Outside its layer's in and out points.
    pub is_hidden: bool,
}

impl NodePose {
    fn at_rest(node: Id) -> Self {
        NodePose {
            node,
            offset: V2::ZERO,
            scale: 1.0,
            rotation_degrees: 0.0,
            opacity: 1.0,
            size_change: V2::ZERO,
            radius_change: 0.0,
            fill: None,
            is_hidden: false,
        }
    }

    /// Whether the node looks as designed (a fill key always counts as a change).
    pub fn is_at_rest(&self) -> bool {
        *self == NodePose::at_rest(self.node)
    }

    fn set(&mut self, property: Property, value: KeyValue) {
        let number = match value {
            KeyValue::Number(number) => number,
            KeyValue::Color(color) => {
                if property == Property::Fill {
                    self.fill = Some(color);
                }
                return;
            }
        };
        match property {
            Property::X => self.offset.x = number,
            Property::Y => self.offset.y = number,
            Property::Scale => self.scale = number.max(0.0),
            Property::Rotation => self.rotation_degrees = number,
            Property::Opacity => self.opacity = number.clamp(0.0, 1.0),
            Property::Width => self.size_change.x = number,
            Property::Height => self.size_change.y = number,
            Property::Radius => self.radius_change = number,
            Property::Fill => {}
        }
    }
}

/// The animated nodes of a composition at an instant, outer nodes before what is inside them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pose {
    pub nodes: Vec<NodePose>,
}

impl Pose {
    /// Whether every node looks as designed: the frame is the static design.
    pub fn is_at_rest(&self) -> bool {
        self.nodes.iter().all(NodePose::is_at_rest)
    }
}

/// The pose of `composition` at composition time `time_ms` (clamped to the composition), with the animations its
/// instances play (`instances.rs`). Layers of nodes that are gone are left out.
pub fn pose_at(doc: &Document, composition: &Composition, time_ms: f32) -> Pose {
    let composition = super::instances::with_instances(doc, composition);
    let time_ms = time_ms.clamp(0.0, composition.duration_ms);
    let depth_of = depths(doc);
    let mut nodes: Vec<(usize, NodePose)> = composition
        .layers
        .iter()
        .filter_map(|layer| Some((*depth_of.get(&layer.node)?, layer_pose(layer, time_ms))))
        .collect();
    // Stable, so siblings keep the layers' order.
    nodes.sort_by_key(|(depth, _)| *depth);
    Pose { nodes: nodes.into_iter().map(|(_, pose)| pose).collect() }
}

pub(super) fn layer_pose(layer: &TimeLayer, time_ms: f32) -> NodePose {
    let mut pose = NodePose::at_rest(layer.node);
    if !layer.is_shown_at(time_ms) {
        pose.is_hidden = true;
        return pose;
    }
    let layer_time = time_ms - layer.offset_ms;
    for track in &layer.tracks {
        if let Some(value) = track.sample(layer_time) {
            pose.set(track.property, value);
        }
    }
    pose
}

/// How deep each design node sits (0 = top level), through the frame and group it is in.
pub(super) fn depths(doc: &Document) -> HashMap<Id, usize> {
    let parent_of: HashMap<Id, Id> =
        doc.items.iter().filter_map(|item| Some((item.id, design_tree::tree_parent(item)?))).collect();
    let mut depths = HashMap::new();
    for item in &doc.items {
        let mut depth = 0;
        let mut current = item.id;
        while let Some(parent) = parent_of.get(&current) {
            depth += 1;
            current = *parent;
            if depth > frame::MAX_DEPTH {
                break;
            }
        }
        depths.insert(item.id, depth);
    }
    depths
}

/// Writes `pose` onto `doc`.
pub fn apply_pose(doc: &mut Document, pose: &Pose) {
    let children = children_of(doc);
    let index_of: HashMap<Id, usize> = doc.items.iter().enumerate().map(|(index, item)| (item.id, index)).collect();
    for node in &pose.nodes {
        let Some(&index) = index_of.get(&node.node) else { continue };
        let inside = descendants(&children, node.node);
        // Outside its bar a node hides with what is inside it (a trimmed nested composition takes its scene).
        if node.is_hidden {
            for id in std::iter::once(node.node).chain(inside) {
                if let Some(&index) = index_of.get(&id) {
                    doc.items[index].is_hidden = true;
                }
            }
            continue;
        }
        let center = doc.items[index].transform.pos;
        restyle(&mut doc.items[index], node);
        let angle = node.rotation_degrees.to_radians();
        for id in std::iter::once(node.node).chain(inside) {
            let Some(&index) = index_of.get(&id) else { continue };
            let transform = &mut doc.items[index].transform;
            let from_center = (transform.pos - center) * node.scale;
            transform.pos = center + from_center.rotate(angle) + node.offset;
            transform.scale *= node.scale;
            transform.rotation += angle;
        }
    }
}

/// The node's own changes: opacity (the export fades its content with it), size, radius and fill.
pub(super) fn restyle(item: &mut crate::model::Item, node: &NodePose) {
    item.transform.opacity = (item.transform.opacity * node.opacity).clamp(0.0, 1.0);
    let size = item.transform.size + node.size_change;
    item.transform.size = size.max(V2::ZERO);
    if node.radius_change != 0.0 {
        match &mut item.kind {
            ItemKind::Rect { radius } => *radius = (*radius + node.radius_change).max(0.0),
            ItemKind::Frame(data) => data.radius = (data.radius + node.radius_change).max(0.0),
            _ => {}
        }
    }
    if let Some(fill) = node.fill {
        item.style.fill = fill;
    }
}

pub(super) fn children_of(doc: &Document) -> HashMap<Id, Vec<Id>> {
    let mut children: HashMap<Id, Vec<Id>> = HashMap::new();
    for item in &doc.items {
        if let Some(parent) = design_tree::tree_parent(item) {
            children.entry(parent).or_default().push(item.id);
        }
    }
    children
}

/// Everything inside `node`, at any depth.
pub(super) fn descendants(children: &HashMap<Id, Vec<Id>>, node: Id) -> Vec<Id> {
    let mut found = Vec::new();
    let mut is_seen = std::collections::HashSet::from([node]);
    let mut stack: Vec<Id> = children.get(&node).cloned().unwrap_or_default();
    while let Some(id) = stack.pop() {
        // A corrupt file's cycle would come back to a node already seen.
        if !is_seen.insert(id) {
            continue;
        }
        found.push(id);
        stack.extend(children.get(&id).into_iter().flatten().copied());
    }
    found
}

/// The board as composition `composition` (`Composition::id`; a frame's id names its default) shows it at
/// `time_ms`.
pub fn frame_at(doc: &Document, composition: Id, time_ms: f32) -> Result<Document, CommandError> {
    let Some(composition) = doc.timeline.composition_by_id(composition) else {
        let message = format!("{composition} names no composition; make one with composition_create");
        return Err(CommandError(message));
    };
    if !time_ms.is_finite() {
        return Err(CommandError("the time must be a number of milliseconds".into()));
    }
    let pose = pose_at(doc, composition, time_ms);
    let mut posed = doc.clone();
    apply_pose(&mut posed, &pose);
    Ok(posed)
}

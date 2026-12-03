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
//!
//! A layer with a `parent` (MO8.10, Parent & Link) follows that node's move, turn and scale instead of the frame or
//! group around it in Design ([`MotionTree`]): the Design tree and the layout don't change, only which node carries
//! which. Offsets stay in board axes, as for Design nesting: a turning parent swings its child around it, and the
//! child's own `x` keys still move it right. A link that would make a loop (a corrupt file) is ignored.
//! `orient_along_path` adds the path's heading to the rotation (`spatial.rs`).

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
    /// Pixels added to the node's layer blur.
    pub blur_change: f32,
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
            blur_change: 0.0,
            fill: None,
            is_hidden: false,
        }
    }

    /// A pose that changes only `values`: what a property keeps in the design when its animation is removed
    /// (`keys_remove`). Applied with [`apply_pose`], it moves what is inside the node like the animation did.
    pub(super) fn holding(node: Id, values: &[(Property, KeyValue)]) -> Self {
        let mut pose = NodePose::at_rest(node);
        for (property, value) in values {
            pose.set(*property, *value);
        }
        pose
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
            Property::Blur => self.blur_change = number.max(0.0),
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
    let depth_of = MotionTree::of(doc, &composition).depths(doc);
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
    layer_pose_sampled(layer, time_ms, time_ms)
}

/// The layer's pose for the frame at `frame_ms` with its values read at `sample_ms`: a blurred frame draws a layer
/// at several instants of the shutter, but the layer is there or not by the frame's own instant (MO18).
pub(super) fn layer_pose_sampled(layer: &TimeLayer, frame_ms: f32, sample_ms: f32) -> NodePose {
    let mut pose = NodePose::at_rest(layer.node);
    if !layer.is_shown_at(frame_ms) {
        pose.is_hidden = true;
        return pose;
    }
    let layer_time = sample_ms - layer.offset_ms;
    for track in &layer.tracks {
        if let Some(value) = track.sample(layer_time) {
            pose.set(track.property, value);
        }
    }
    let has_position = layer.track(Property::X).is_some() || layer.track(Property::Y).is_some();
    if has_position {
        pose.offset = super::spatial::position(layer, layer_time);
    }
    if layer.orient_along_path
        && let Some(heading) = super::spatial::heading_degrees(layer, layer_time)
    {
        pose.rotation_degrees += heading;
    }
    pose
}

/// Which node carries which while a composition plays: each node's Design parent (the frame or group around it),
/// or the node its layer links to (`TimeLayer::parent`).
#[derive(Clone, Debug, Default)]
pub struct MotionTree {
    parent_of: HashMap<Id, Id>,
}

impl MotionTree {
    pub fn of(doc: &Document, composition: &Composition) -> Self {
        let parent_of = doc.items.iter().filter_map(|item| Some((item.id, design_tree::tree_parent(item)?))).collect();
        let mut tree = MotionTree { parent_of };
        let exists: std::collections::HashSet<Id> = doc.items.iter().map(|item| item.id).collect();
        // Links in layer order; one that would close a loop with the ones before is left out.
        for layer in &composition.layers {
            let Some(parent) = layer.parent.filter(|parent| exists.contains(parent)) else { continue };
            let is_loop = tree.chain(parent).any(|ancestor| ancestor == layer.node);
            if !is_loop {
                tree.parent_of.insert(layer.node, parent);
            }
        }
        tree
    }

    /// `node` and the nodes that carry it, outwards (bounded, so a corrupt file can't loop).
    pub fn chain(&self, node: Id) -> impl Iterator<Item = Id> + '_ {
        let mut current = Some(node);
        let mut steps = 0;
        std::iter::from_fn(move || {
            let found = current?;
            steps += 1;
            current = if steps > 2 * frame::MAX_DEPTH { None } else { self.parent_of.get(&found).copied() };
            Some(found)
        })
    }

    /// How many nodes carry each node (0 = nothing).
    pub fn depths(&self, doc: &Document) -> HashMap<Id, usize> {
        doc.items.iter().map(|item| (item.id, self.chain(item.id).count() - 1)).collect()
    }

    /// The nodes each node carries directly.
    pub fn children(&self) -> HashMap<Id, Vec<Id>> {
        let mut children: HashMap<Id, Vec<Id>> = HashMap::new();
        let mut pairs: Vec<(Id, Id)> = self.parent_of.iter().map(|(child, parent)| (*child, *parent)).collect();
        // Sorted, so the order of what a node carries doesn't depend on the map.
        pairs.sort_unstable();
        for (child, parent) in pairs {
            children.entry(parent).or_default().push(child);
        }
        children
    }
}

/// Writes `pose` onto `doc`, each node carrying what `tree` says it carries.
pub fn apply_pose(doc: &mut Document, pose: &Pose, tree: &MotionTree) {
    let children = tree.children();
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
    if node.blur_change > 0.0 {
        add_layer_blur(item, node.blur_change);
    }
    if let Some(fill) = node.fill {
        item.style.fill = fill;
    }
}

/// Makes the item `extra` pixels blurrier: its layer blur grows by it (the effect is added when the design has
/// none), up to the widest blur Design takes.
fn add_layer_blur(item: &mut crate::model::Item, extra: f32) {
    use crate::paint::{Effect, EffectKind, MAX_BLUR, Paint};
    let paint = item.paint.get_or_insert_with(Paint::default);
    let blur = paint.effects.iter_mut().find_map(|effect| match &mut effect.kind {
        EffectKind::LayerBlur { radius } if effect.is_visible => Some(radius),
        _ => None,
    });
    match blur {
        Some(radius) => *radius = (*radius + extra).min(MAX_BLUR),
        None => paint.effects.push(Effect { kind: EffectKind::LayerBlur { radius: extra.min(MAX_BLUR) }, is_visible: true }),
    }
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
    let expanded = super::instances::with_instances(doc, composition);
    let tree = MotionTree::of(doc, &expanded);
    let mut posed = doc.clone();
    apply_pose(&mut posed, &pose, &tree);
    Ok(posed)
}

/// The track mattes the composition shows, with those of the animated components inside it, by matted node.
pub fn mattes(doc: &Document, composition: &Composition) -> std::collections::BTreeMap<Id, super::composition::Matte> {
    super::instances::with_instances(doc, composition).mattes()
}

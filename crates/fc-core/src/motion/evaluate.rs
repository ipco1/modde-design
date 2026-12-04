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
//! ponytail: the same holds for a child an auto layout places: its `x` and `y` keys are offsets from the place the
//! layout gave it (as After Effects offsets a child from where its parent holds it), and its siblings don't
//! reflow around it. Change this if the owner wants a child's position to take part in the flow.
//!
//! A layer with a `parent` (MO8.10, Parent & Link) follows that node's move, turn and scale instead of the frame or
//! group around it in Design ([`MotionTree`]): the Design tree and the layout don't change, only which node carries
//! which. Offsets stay in board axes, as for Design nesting: a turning parent swings its child around it, and the
//! child's own `x` keys still move it right. A link that would make a loop (a corrupt file) is ignored.
//! `orient_along_path` adds the path's heading to the rotation (`spatial.rs`).
//!
//! **The anchor** (MO2.1.4). A node scales and turns around its anchor, a point of its own box (the centre unless
//! the layer says otherwise): the anchor stays where it is, and the rest of the node, and what is inside it,
//! swings around it ([`Carry`]). `scale_x` and `scale_y` stretch along the node's own axes on top of the uniform
//! `scale`.

use super::composition::{Composition, KeyValue, Property, TimeLayer};
use super::looks::{self, Look};
use crate::command::CommandError;
use crate::design_tree;
use crate::kinds::frame;
use crate::math::{V2, v2};
use crate::model::{Document, Id, Item, ItemKind, Rgba, Transform};
use std::collections::HashMap;

/// What one animated node changes at an instant, relative to Design (see `composition.rs`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NodePose {
    pub node: Id,
    pub offset: V2,
    pub scale: f32,
    /// Extra stretch along the node's own x and y axes (1 = none), on top of `scale`.
    pub axis_scale: V2,
    /// The point scale and rotation pivot on, in pixels from the node's centre along its own axes: the layer's
    /// still anchor plus its `anchor_x` and `anchor_y` keys.
    pub anchor: V2,
    pub rotation_degrees: f32,
    pub opacity: f32,
    pub size_change: V2,
    pub radius_change: f32,
    /// Pixels added to the node's layer blur.
    pub blur_change: f32,
    pub fill: Option<Rgba>,
    /// The first stroke's colour in place of the design's, the factor on its opacity and the pixels added to its
    /// weight.
    pub stroke_color: Option<Rgba>,
    pub stroke_opacity: f32,
    pub stroke_width_change: f32,
    /// Trim path (MO17.2): per cent of the outline's length; 0, 100 and 0 draw it whole.
    pub trim_start: f32,
    pub trim_end: f32,
    pub trim_offset: f32,
    /// Degrees added to the first angled gradient, and the factor on the first image fill's scale (MO17.4).
    pub gradient_angle: f32,
    pub image_scale: f32,
    /// Outside its layer's in and out points, or keyed hidden (`Property::Visibility`).
    pub is_hidden: bool,
}

impl NodePose {
    fn at_rest(node: Id) -> Self {
        NodePose {
            node,
            offset: V2::ZERO,
            scale: 1.0,
            axis_scale: v2(1.0, 1.0),
            anchor: V2::ZERO,
            rotation_degrees: 0.0,
            opacity: 1.0,
            size_change: V2::ZERO,
            radius_change: 0.0,
            blur_change: 0.0,
            fill: None,
            stroke_color: None,
            stroke_opacity: 1.0,
            stroke_width_change: 0.0,
            trim_start: 0.0,
            trim_end: 100.0,
            trim_offset: 0.0,
            gradient_angle: 0.0,
            image_scale: 1.0,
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

    /// Whether the node looks as designed (a fill key always counts as a change). Where the anchor sits changes
    /// nothing until the node scales or turns, so it doesn't count.
    pub fn is_at_rest(&self) -> bool {
        NodePose { anchor: V2::ZERO, ..*self } == NodePose::at_rest(self.node)
    }

    fn set(&mut self, property: Property, value: KeyValue) {
        let number = match value {
            KeyValue::Number(number) => number,
            KeyValue::Color(color) => {
                match property {
                    Property::Fill => self.fill = Some(color),
                    Property::StrokeColor => self.stroke_color = Some(color),
                    _ => {}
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
            Property::AnchorX => self.anchor.x += number,
            Property::AnchorY => self.anchor.y += number,
            Property::ScaleX => self.axis_scale.x = number.max(0.0),
            Property::ScaleY => self.axis_scale.y = number.max(0.0),
            Property::TrimStart => self.trim_start = number.clamp(0.0, 100.0),
            Property::TrimEnd => self.trim_end = number.clamp(0.0, 100.0),
            Property::TrimOffset => self.trim_offset = number,
            Property::GradientAngle => self.gradient_angle = number,
            Property::ImageScale => self.image_scale = number.max(0.0),
            // Below half is hidden: a key holds 0 or 1, so the middle never shows.
            Property::Visibility => self.is_hidden = number < 0.5,
            Property::StrokeOpacity => self.stroke_opacity = number.clamp(0.0, 1.0),
            Property::StrokeWidth => self.stroke_width_change = number,
            Property::Fill | Property::StrokeColor => {}
        }
    }
}

/// The animated nodes of a composition at an instant, outer nodes before what is inside them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pose {
    pub nodes: Vec<NodePose>,
    /// The shapes and gradient stops that animate (MO17.1, MO17.4), by node; a node without such keys has none.
    pub looks: Vec<Look>,
}

impl Pose {
    /// Whether every node looks as designed: the frame is the static design.
    pub fn is_at_rest(&self) -> bool {
        self.nodes.iter().all(NodePose::is_at_rest) && self.looks.is_empty()
    }

    /// The look of `node`, when its shape or stops animate.
    pub fn look_of(&self, node: Id) -> Option<&Look> {
        self.looks.iter().find(|look| look.node == node)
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
        .filter_map(|layer| Some((*depth_of.get(&layer.node)?, layer_pose_in(&composition.layers, layer, time_ms, time_ms))))
        .collect();
    // Stable, so siblings keep the layers' order.
    nodes.sort_by_key(|(depth, _)| *depth);
    let looks = composition
        .layers
        .iter()
        .filter(|layer| depth_of.contains_key(&layer.node))
        .filter_map(|layer| layer_look_at(layer, time_ms, time_ms))
        .collect();
    Pose { nodes: nodes.into_iter().map(|(_, pose)| pose).collect(), looks }
}

pub(super) fn layer_pose(layer: &TimeLayer, time_ms: f32) -> NodePose {
    layer_pose_sampled(layer, time_ms, time_ms)
}

/// [`layer_pose_sampled`] with the properties that follow another layer's (MO19.1) read from `layers`.
pub(super) fn layer_pose_in(layers: &[TimeLayer], layer: &TimeLayer, frame_ms: f32, sample_ms: f32) -> NodePose {
    let mut pose = layer_pose_sampled(layer, frame_ms, sample_ms);
    if pose.is_hidden {
        return pose;
    }
    for link in &layer.links {
        if let Some(value) = super::links::linked_value(layers, layer, link.property, sample_ms, 0) {
            pose.set(link.property, KeyValue::Number(value));
        }
    }
    pose
}

/// The layer's shape and gradient stops at `sample_ms` (MO17.1, MO17.4); `None` without such keys or outside the
/// layer's bar.
pub(super) fn layer_look_at(layer: &TimeLayer, frame_ms: f32, sample_ms: f32) -> Option<Look> {
    if !layer.is_shown_at(frame_ms) {
        return None;
    }
    looks::layer_look(layer, sample_ms - layer.offset_ms)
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
    pose.anchor = v2(layer.anchor_x, layer.anchor_y);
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
        let carry = Carry::of(&doc.items[index], node);
        if let Some(look) = pose.look_of(node.node) {
            looks::apply_look(&mut doc.items[index], look);
        }
        restyle(&mut doc.items[index], node);
        for id in std::iter::once(node.node).chain(inside) {
            let Some(&index) = index_of.get(&id) else { continue };
            carry.apply(&mut doc.items[index].transform);
        }
    }
}

/// How a posed node moves itself and everything inside it: scaled, stretched, turned and moved around its anchor.
#[derive(Clone, Copy, Debug)]
pub(super) struct Carry {
    /// The anchor in board coordinates, before the pose.
    pivot: V2,
    /// The node's own turn in Design, radians: the axes `axis_scale` stretches along.
    design_angle: f32,
    pose: NodePose,
}

impl Carry {
    /// The carry of `pose` for `node`, which still has its Design placement (and what carries it already posed).
    pub(super) fn of(node: &Item, pose: &NodePose) -> Self {
        // Equal `scale_x` and `scale_y` scale the node and what is inside it, as `Pose::restretch` previews; unequal
        // ones stretch the boxes along the node's axes. The Scale row writes equal keys, so it scales.
        let mut pose = *pose;
        if pose.axis_scale.x == pose.axis_scale.y {
            pose.scale *= pose.axis_scale.x;
            pose.axis_scale = v2(1.0, 1.0);
        }
        Carry { pivot: node.transform.local_to_world(pose.anchor), design_angle: node.transform.rotation, pose }
    }

    /// `offset` from the anchor, stretched along the node's own axes.
    fn stretch(&self, offset: V2) -> V2 {
        if self.pose.axis_scale == v2(1.0, 1.0) {
            return offset;
        }
        let local = offset.rotate(-self.design_angle);
        v2(local.x * self.pose.axis_scale.x, local.y * self.pose.axis_scale.y).rotate(self.design_angle)
    }

    /// Where a board point goes.
    pub(super) fn point(&self, point: V2) -> V2 {
        let from_pivot = self.stretch(point - self.pivot) * self.pose.scale;
        self.pivot + from_pivot.rotate(self.pose.rotation_degrees.to_radians()) + self.pose.offset
    }

    /// Where the anchor shows once the node is posed: it doesn't turn or scale, it only follows the offset.
    pub(super) fn anchor_shown(&self) -> V2 {
        self.pivot + self.pose.offset
    }

    /// The same pose around another anchor, without its offset: the node as it would sit if only the anchor
    /// moved (`layer_anchor_set` works out the offset that keeps a node where it was).
    pub(super) fn around(&self, pivot: V2) -> Carry {
        Carry { pivot, pose: NodePose { offset: V2::ZERO, ..self.pose }, ..*self }
    }

    /// `vector` before the pose's scale, stretch and turn (the offset and the anchor don't touch a vector); `None`
    /// when the pose squashes the node flat, which can't be undone.
    pub(super) fn unpose_vector(&self, vector: V2) -> Option<V2> {
        let scale = self.pose.scale;
        let axis = self.pose.axis_scale;
        if scale <= f32::EPSILON || axis.x <= f32::EPSILON || axis.y <= f32::EPSILON {
            return None;
        }
        let unturned = vector.rotate(-self.pose.rotation_degrees.to_radians()) * (1.0 / scale);
        let local = unturned.rotate(-self.design_angle);
        Some(v2(local.x / axis.x, local.y / axis.y).rotate(self.design_angle))
    }

    /// Poses the transform of the node or of something inside it.
    pub(super) fn apply(&self, transform: &mut Transform) {
        if self.pose.axis_scale != v2(1.0, 1.0) {
            // The box follows its own axes: the stretch of the board direction each side lies along.
            let x_axis = v2(1.0, 0.0).rotate(transform.rotation);
            let y_axis = v2(0.0, 1.0).rotate(transform.rotation);
            let width = transform.size.x * self.stretch(x_axis).length();
            let height = transform.size.y * self.stretch(y_axis).length();
            transform.size = v2(width, height);
        }
        transform.pos = self.point(transform.pos);
        transform.scale *= self.pose.scale;
        transform.rotation += self.pose.rotation_degrees.to_radians();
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
        if let Some(corners) = &mut item.corners {
            *corners = corners.grown_by(node.radius_change);
        }
    }
    if node.blur_change > 0.0 {
        add_layer_blur(item, node.blur_change);
    }
    if let Some(fill) = node.fill {
        item.style.fill = fill;
    }
    restyle_stroke(item, node);
    if node.gradient_angle != 0.0 {
        looks::turn_gradient(item, node.gradient_angle);
    }
    if node.image_scale != 1.0 {
        looks::scale_image(item, node.image_scale);
    }
    // Last: the trim cuts the outline the morph and the radius left.
    looks::apply_trim(item, node.trim_start, node.trim_end, node.trim_offset);
}

/// Poses the item's first painted stroke: its own, or the bottom one over it when the design has none of its own.
/// A hidden stroke or one without a weight has nothing to animate and stays as designed.
fn restyle_stroke(item: &mut crate::model::Item, node: &NodePose) {
    if node.stroke_color.is_none() && node.stroke_opacity == 1.0 && node.stroke_width_change == 0.0 {
        return;
    }
    let weight = |width: f32| (width + node.stroke_width_change).clamp(0.0, crate::paint::MAX_SIDE_WIDTH);
    let posed = |color: Rgba| {
        let base = node.stroke_color.unwrap_or(color);
        let alpha = (f32::from(base.0[3]) * node.stroke_opacity).round() as u8;
        Rgba([base.0[0], base.0[1], base.0[2], alpha])
    };
    if crate::paint::first_stroke(item).is_some_and(|stroke| stroke.is_visible) {
        item.style.stroke = posed(item.style.stroke);
        item.style.stroke_width = weight(item.style.stroke_width);
        return;
    }
    let Some(paint) = &mut item.paint else { return };
    if let Some(layer) = paint.strokes.iter_mut().find(|layer| layer.is_painted()) {
        layer.color = posed(layer.color);
        layer.width = weight(layer.width);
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
    Ok(posed_board(doc, composition, time_ms))
}

/// The board as `composition` shows it at `time_ms`. The composition needn't be in the board's timeline yet, so an
/// operation that has edited it on a copy (`motion_apply`) can look at the result.
pub fn posed_board(doc: &Document, composition: &Composition, time_ms: f32) -> Document {
    let pose = pose_at(doc, composition, time_ms);
    let expanded = super::instances::with_instances(doc, composition);
    let tree = MotionTree::of(doc, &expanded);
    let mut posed = doc.clone();
    apply_pose(&mut posed, &pose, &tree);
    posed
}

/// The track mattes the composition shows, with those of the animated components inside it, by matted node.
pub fn mattes(doc: &Document, composition: &Composition) -> std::collections::BTreeMap<Id, super::composition::Matte> {
    super::instances::with_instances(doc, composition).mattes()
}

/// The nodes whose layers keep the transparency below them (MO8.8, `TimeLayer::preserve_transparency`), with those
/// of the animated components inside the composition.
pub fn keeps_transparency(doc: &Document, composition: &Composition) -> std::collections::BTreeSet<Id> {
    let expanded = super::instances::with_instances(doc, composition);
    expanded.layers.iter().filter(|layer| layer.preserve_transparency).map(|layer| layer.node).collect()
}

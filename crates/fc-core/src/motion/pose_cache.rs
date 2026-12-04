//! Drawing a composition every frame without copying the board every frame (spec 0.4.7).
//!
//! [`PosePlan`] works out once per board revision what [`evaluate::pose_at`] and [`evaluate::apply_pose`] work out
//! on every call: the layers in depth order and, for each, the index of its node and of everything inside it. With
//! it, [`PosedBoard`] keeps one posed copy of the board and, per frame, puts back only the items the last pose
//! touched and poses them again: a frame costs the animated nodes and their content, not the whole board. The
//! result is the same as [`evaluate::frame_at`] (a test says so).

use super::composition::Composition;
use super::evaluate::{self, NodePose, Pose};
use crate::math::V2;
use crate::model::{Document, Id};
use std::collections::HashMap;

/// One layer of the plan: where its node and the nodes inside it are in `doc.items`.
#[derive(Clone, Debug)]
struct PlannedLayer {
    /// Index in `composition.layers`.
    layer: usize,
    node: Id,
    node_index: usize,
    inside: Vec<usize>,
}

/// The layers of a composition over one revision of its board, outer nodes first.
#[derive(Clone, Debug, Default)]
pub struct PosePlan {
    layers: Vec<PlannedLayer>,
    /// Every item a pose may change, without repeats.
    touched: Vec<usize>,
}

impl PosePlan {
    pub fn new(doc: &Document, composition: &Composition) -> Self {
        let tree = evaluate::MotionTree::of(doc, composition);
        let depth_of = tree.depths(doc);
        let index_of: HashMap<Id, usize> = doc.items.iter().enumerate().map(|(index, item)| (item.id, index)).collect();
        let children = tree.children();
        let mut layers: Vec<(usize, PlannedLayer)> = Vec::new();
        for (layer_index, layer) in composition.layers.iter().enumerate() {
            let (Some(&depth), Some(&node_index)) = (depth_of.get(&layer.node), index_of.get(&layer.node)) else {
                continue;
            };
            let inside = evaluate::descendants(&children, layer.node)
                .into_iter()
                .filter_map(|id| index_of.get(&id).copied())
                .collect();
            layers.push((depth, PlannedLayer { layer: layer_index, node: layer.node, node_index, inside }));
        }
        // Stable, so siblings keep the layers' order (as `pose_at`).
        layers.sort_by_key(|(depth, _)| *depth);
        let layers: Vec<PlannedLayer> = layers.into_iter().map(|(_, layer)| layer).collect();
        let mut touched: Vec<usize> =
            layers.iter().flat_map(|layer| std::iter::once(layer.node_index).chain(layer.inside.iter().copied())).collect();
        touched.sort_unstable();
        touched.dedup();
        PosePlan { layers, touched }
    }

    /// The pose at composition time `time_ms`, as [`evaluate::pose_at`] gives it.
    pub fn pose(&self, composition: &Composition, time_ms: f32) -> Pose {
        let time_ms = time_ms.clamp(0.0, composition.duration_ms);
        let nodes = self
            .layers
            .iter()
            .filter_map(|planned| composition.layers.get(planned.layer))
            .map(|layer| evaluate::layer_pose_in(&composition.layers, layer, time_ms, time_ms))
            .collect();
        Pose { nodes, looks: self.looks(composition, time_ms, 0.0, false) }
    }

    /// The shapes and stops of the planned layers at `time_ms` (read `offset_ms` later on layers with motion blur
    /// when `is_blurred`).
    fn looks(&self, composition: &Composition, time_ms: f32, offset_ms: f32, is_blurred: bool) -> Vec<super::looks::Look> {
        self.layers
            .iter()
            .filter_map(|planned| composition.layers.get(planned.layer))
            .filter_map(|layer| {
                let sample_ms = if is_blurred && layer.has_motion_blur { time_ms + offset_ms } else { time_ms };
                evaluate::layer_look_at(layer, time_ms, sample_ms)
            })
            .collect()
    }

    /// The pose of the frame at `time_ms` with the layers that have their motion blur switch on read at
    /// `time_ms + offset_ms` (MO18): one instant of the shutter. The other layers stay on the frame's own instant.
    pub fn pose_sampled(&self, composition: &Composition, time_ms: f32, offset_ms: f32) -> Pose {
        let time_ms = time_ms.clamp(0.0, composition.duration_ms);
        let nodes = self
            .layers
            .iter()
            .filter_map(|planned| composition.layers.get(planned.layer))
            .map(|layer| {
                let sample_ms = if layer.has_motion_blur { time_ms + offset_ms } else { time_ms };
                evaluate::layer_pose_in(&composition.layers, layer, time_ms, sample_ms)
            })
            .collect();
        Pose { nodes, looks: self.looks(composition, time_ms, offset_ms, true) }
    }

    /// The items a pose of this plan can change (indexes in `doc.items`).
    pub fn touched(&self) -> &[usize] {
        &self.touched
    }

    /// Writes `pose` (made by [`Self::pose`]) onto `doc`, which must be the board the plan was made from. Where each
    /// posed node's anchor shows goes to `anchors` (cleared first), for the viewer's anchor handle.
    pub fn apply(&self, doc: &mut Document, pose: &Pose, anchors: &mut Vec<(Id, V2)>) {
        anchors.clear();
        for (planned, node) in self.layers.iter().zip(&pose.nodes) {
            if planned.node != node.node {
                continue;
            }
            if let Some(anchor) = apply_node(doc, planned, node, pose.look_of(planned.node)) {
                anchors.push((planned.node, anchor));
            }
        }
    }
}

/// Poses one planned layer; returns where its anchor shows (`None` for a node that is hidden).
fn apply_node(doc: &mut Document, planned: &PlannedLayer, node: &NodePose, look: Option<&super::looks::Look>) -> Option<V2> {
    // Outside its bar a node hides with what is inside it, as `evaluate::apply_pose`.
    if node.is_hidden {
        for &index in std::iter::once(&planned.node_index).chain(&planned.inside) {
            if let Some(item) = doc.items.get_mut(index) {
                item.is_hidden = true;
            }
        }
        return None;
    }
    let item = doc.items.get_mut(planned.node_index)?;
    let carry = evaluate::Carry::of(item, node);
    if let Some(look) = look {
        super::looks::apply_look(item, look);
    }
    evaluate::restyle(item, node);
    for &index in std::iter::once(&planned.node_index).chain(&planned.inside) {
        let Some(item) = doc.items.get_mut(index) else { continue };
        carry.apply(&mut item.transform);
    }
    Some(carry.anchor_shown())
}

/// The base revision and composition a [`PosedBoard`] was made from.
#[derive(Clone, Debug)]
struct PlanSource {
    revision: u64,
    composition: Composition,
    /// That composition with the animations its instances play (`instances.rs`), which the plan follows.
    expanded: Composition,
}

/// A posed copy of a board, kept between frames: [`Self::pose_at`] restores only what the last pose changed.
#[derive(Clone, Debug, Default)]
pub struct PosedBoard {
    /// The board as the composition shows it at the last `pose_at`.
    pub doc: Document,
    plan: PosePlan,
    /// What the copy and the plan were made from.
    source: Option<PlanSource>,
    /// Items the last pose changed, to restore from the base.
    dirty: Vec<usize>,
    last_pose: Pose,
    /// Where each posed layer's anchor shows in the last pose (`PosePlan::apply`).
    anchors: Vec<(Id, V2)>,
}

impl PosedBoard {
    /// Poses the copy at `time_ms`. `revision` names the version of `base`: a new one (or a changed composition)
    /// copies the board and plans again; otherwise only the animated items are restored and posed.
    pub fn pose_at(&mut self, base: &Document, revision: u64, composition: &Composition, time_ms: f32) -> &Pose {
        self.pose_sampled_at(base, revision, composition, time_ms, 0.0)
    }

    /// Like [`Self::pose_at`] for one instant of a blurred frame: the layers with their blur switch on are read
    /// `offset_ms` away from `time_ms` (see [`PosePlan::pose_sampled`]).
    pub fn pose_sampled_at(
        &mut self,
        base: &Document,
        revision: u64,
        composition: &Composition,
        time_ms: f32,
        offset_ms: f32,
    ) -> &Pose {
        self.refresh(base, revision, composition);
        let expanded = &self.source.as_ref().expect("the plan was just made").expanded;
        let pose = self.plan.pose_sampled(expanded, time_ms, offset_ms);
        self.restore_and_apply(base, pose)
    }

    /// The instants a blurred frame at `time_ms` is drawn at, `offsets_ms` away from it, with the ones that pose the
    /// blurred layers alike merged (a layer at rest, or one that doesn't move within the shutter, costs one
    /// picture, not sixteen). One sample left means the blurred layers look the same all through the shutter: draw
    /// that one picture as it is. Weights sum to `offsets_ms.len()`.
    pub fn blur_samples(
        &mut self,
        base: &Document,
        revision: u64,
        composition: &Composition,
        time_ms: f32,
        offsets_ms: &[f32],
    ) -> Vec<super::blur::BlurSample> {
        self.refresh(base, revision, composition);
        let expanded = &self.source.as_ref().expect("the plan was just made").expanded;
        let mut distinct: Vec<(Pose, super::blur::BlurSample)> = Vec::new();
        for &offset_ms in offsets_ms {
            let pose = self.plan.pose_sampled(expanded, time_ms, offset_ms);
            match distinct.iter_mut().find(|(seen, _)| *seen == pose) {
                Some((_, sample)) => sample.weight += 1,
                None => distinct.push((pose, super::blur::BlurSample { offset_ms, weight: 1 })),
            }
        }
        distinct.into_iter().map(|(_, sample)| sample).collect()
    }

    /// Copies the board and plans again when `base`, its `revision` or the composition changed.
    fn refresh(&mut self, base: &Document, revision: u64, composition: &Composition) {
        let is_current = self.source.as_ref().is_some_and(|source| {
            let is_same_board = source.revision == revision && self.doc.items.len() == base.items.len();
            is_same_board && source.composition == *composition
        });
        if !is_current {
            self.doc.clone_from(base);
            let expanded = super::instances::with_instances(base, composition).into_owned();
            self.plan = PosePlan::new(base, &expanded);
            self.source = Some(PlanSource { revision, composition: composition.clone(), expanded });
            self.dirty.clear();
        }
    }

    /// Puts back what the last pose changed, then writes `pose`.
    fn restore_and_apply(&mut self, base: &Document, pose: Pose) -> &Pose {
        for &index in &self.dirty {
            if let (Some(posed), Some(original)) = (self.doc.items.get_mut(index), base.items.get(index)) {
                posed.clone_from(original);
            }
        }
        self.plan.apply(&mut self.doc, &pose, &mut self.anchors);
        self.dirty.clear();
        self.dirty.extend_from_slice(self.plan.touched());
        self.last_pose = pose;
        &self.last_pose
    }

    /// Where `node`'s anchor shows in the last pose (board coordinates); `None` for a node that has no layer or is
    /// hidden, whose anchor is its centre.
    pub fn anchor_of(&self, node: Id) -> Option<V2> {
        self.anchors.iter().find(|(id, _)| *id == node).map(|(_, anchor)| *anchor)
    }

    /// Stretches items of the posed copy around `pivot` by `factor` along axes turned by `angle` radians (a scale
    /// drag the viewer previews before it is a command); the next [`Self::pose_at`] puts them back. Equal factors
    /// scale the items, as a `scale` key does; different ones stretch their boxes, as `scale_x` and `scale_y`.
    pub fn restretch(&mut self, indexes: &[usize], pivot: V2, angle: f32, factor: V2) {
        let stretch = |vector: V2| {
            let local = vector.rotate(-angle);
            crate::math::v2(local.x * factor.x, local.y * factor.y).rotate(angle)
        };
        for &index in indexes {
            let Some(item) = self.doc.items.get_mut(index) else { continue };
            let transform = &mut item.transform;
            if factor.x == factor.y {
                transform.scale *= factor.x;
            } else {
                let width = transform.size.x * stretch(crate::math::v2(1.0, 0.0).rotate(transform.rotation)).length();
                let height = transform.size.y * stretch(crate::math::v2(0.0, 1.0).rotate(transform.rotation)).length();
                transform.size = crate::math::v2(width, height);
            }
            transform.pos = pivot + stretch(transform.pos - pivot);
            self.dirty.push(index);
        }
    }

    /// Moves items of the posed copy by `delta` (a drag the viewer previews before it is a command); the next
    /// [`Self::pose_at`] puts them back.
    pub fn nudge(&mut self, indexes: &[usize], delta: crate::math::V2) {
        for &index in indexes {
            if let Some(item) = self.doc.items.get_mut(index) {
                item.transform.pos = item.transform.pos + delta;
                self.dirty.push(index);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::author::{Author, Stamp};
    use crate::command::{self, Command};
    use crate::design_tree::{DesignApply, DesignCommand};
    use crate::motion::{MotionApply, MotionCommand};
    use crate::workspace::Workspace;
    use serde_json::json;

    fn animated_board() -> (Document, Id) {
        let stamp = Stamp { by: Author::User, at_ms: 0 };
        let mut ws = Workspace::default();
        let board = ws.add_project("Pose");
        let design = json!({ "board": board, "ops": [{ "op": "insert", "node": { "type": "frame", "key": "screen",
            "width": 300, "height": 200, "children": [
                { "type": "frame", "key": "card", "x": 20, "y": 20, "width": 100, "height": 60, "children": [
                    { "type": "rect", "key": "dot", "x": 10, "y": 10, "width": 10, "height": 10 }] },
                { "type": "rect", "key": "still", "x": 200, "y": 20, "width": 40, "height": 40 }] } }] });
        let apply: DesignApply = serde_json::from_value(design).unwrap();
        let outcome = command::apply(&mut ws, &Command::Design(DesignCommand::Apply(apply)), &stamp).unwrap();
        let motion = json!({ "board": board, "ops": [
            { "op": "composition_create", "frame": "@screen" },
            { "op": "keys_set", "nodes": ["@card"], "property": "x", "keys": [
                { "time_ms": 0, "value": -40 }, { "time_ms": 1000, "value": 0 }] },
            { "op": "keys_set", "nodes": ["@card"], "property": "rotation", "keys": [
                { "time_ms": 0, "value": 30 }, { "time_ms": 1000, "value": 0 }] },
            { "op": "keys_set", "nodes": ["@dot"], "property": "opacity", "keys": [
                { "time_ms": 0, "value": 0 }, { "time_ms": 500, "value": 1 }] }] });
        let apply: MotionApply = serde_json::from_value(motion).unwrap();
        command::apply(&mut ws, &Command::Motion(MotionCommand::Apply(apply)), &stamp).unwrap();
        (ws.board(board).unwrap().doc.clone(), outcome.names["screen"])
    }

    #[test]
    fn a_posed_board_reused_across_frames_equals_frame_at_at_every_instant() {
        let (doc, frame) = animated_board();
        let composition = doc.timeline.composition(frame).unwrap().clone();
        let mut posed = PosedBoard::default();
        for time_ms in [0.0, 250.0, 800.0, 100.0, 2_000.0, 0.0] {
            posed.pose_at(&doc, 1, &composition, time_ms);
            let expected = evaluate::frame_at(&doc, frame, time_ms).unwrap();
            assert_eq!(posed.doc.items, expected.items, "at {time_ms} ms");
        }
    }

    #[test]
    fn a_plan_touches_only_the_animated_nodes_and_what_is_inside_them() {
        let (doc, frame) = animated_board();
        let composition = doc.timeline.composition(frame).unwrap();
        let plan = PosePlan::new(&doc, composition);
        let still = doc.items.iter().position(|item| item.name == "Rectangle" || item.name.starts_with("still"));
        assert_eq!(plan.touched().len(), 2, "the card and its dot, not the screen or the still rectangle");
        if let Some(still) = still {
            assert!(!plan.touched().contains(&still));
        }
    }
}

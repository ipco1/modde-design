//! `layer_anchor_set`: moves the point a node scales and turns around (Motion: the anchor tool, Y; MO2.1.4).
//!
//! The point is given where it shows on the frame, in pixels from its top-left corner (the numbers
//! `composition_pose_read` gives for a node's centre), at one instant (`at_ms`), so a person dragging a handle and
//! an agent reading a render ask for the same thing. By default the node doesn't move on screen at that instant
//! (After Effects' Pan Behind): the offset that makes up for the new pivot is written as `x` and `y` keys. Where
//! the node isn't scaled or turned at that instant the offset is zero, so a still anchor costs no keys.
//!
//! The anchor itself is the layer's still anchor (`TimeLayer::anchor_x`, `anchor_y`), or, on an axis whose
//! `anchor_x` / `anchor_y` track already has keys, a key at `at_ms` (MO10.2: a change to an animated property is
//! a key).

use super::{CopiedTrack, KeyInput, Result, Run, ValueInput, check_time};
use crate::design_tree::NodeRef;
use crate::math::{V2, v2};
use crate::model::Id;
use crate::motion::composition::{Property, TimeLayer};
use crate::motion::evaluate::{self, Carry};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A change smaller than this many pixels isn't written as a key.
const MIN_OFFSET_CHANGE: f32 = 0.01;

/// Moves the anchor of nodes: the point their scale and rotation pivot on (Motion: the anchor tool, Y).
/// `x` and `y` are where it goes, in pixels from the frame's top-left corner as the node looks at `at_ms`;
/// `is_centered: true` puts it back on the node's centre. By default the node stays where it is on screen at
/// `at_ms`: an `x` and `y` key at that instant makes up for the new pivot (only needed when the node is scaled or
/// turned there), so set the anchor before animating when you can. `keeps_in_place: false` moves only the anchor.
/// If the layer's `anchor_x` or `anchor_y` has keys, the new value is a key at `at_ms`; else it is the layer's still
/// anchor.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LayerAnchorSet {
    #[serde(default)]
    pub composition: Option<NodeRef>,
    pub nodes: Vec<NodeRef>,
    /// Pixels from the frame's left edge. Default: where the anchor shows now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f32>,
    /// Pixels from the frame's top edge. Default: where the anchor shows now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f32>,
    /// Puts the anchor on the node's centre (leave `x` and `y` out).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_centered: bool,
    /// The instant the node is looked at, and where keys go. Default 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_ms: Option<f32>,
    /// Default true: the node stays where it shows at `at_ms`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keeps_in_place: Option<bool>,
}

/// What `layer_anchor_set` works out for one node before it writes anything.
struct Placement {
    /// The new anchor, in pixels from the node's centre along its own axes.
    anchor: V2,
    /// The offset (`x` and `y` keys) that keeps the node where it was; `None`: the keys stay as they are.
    offset: Option<V2>,
}

impl Run<'_> {
    pub(super) fn layer_anchor_set(&mut self, set: &LayerAnchorSet) -> Result<()> {
        let at_ms = check_time(set.at_ms.unwrap_or(0.0), "at_ms")?;
        match (set.is_centered, set.x.is_some() || set.y.is_some()) {
            (true, true) => return Err("is_centered puts the anchor on the centre; leave out x and y".into()),
            (false, false) => return Err("give x and y (pixels from the frame's top-left corner) or is_centered".into()),
            _ => {}
        }
        for value in [set.x, set.y].into_iter().flatten() {
            check_time(value, "x and y")?;
        }
        let (index, nodes) = self.nodes(&set.composition, &set.nodes)?;
        for node in nodes {
            let placement = self.place_anchor(index, node, set, at_ms)?;
            self.write_anchor(index, node, &placement, at_ms)?;
        }
        Ok(())
    }

    /// Where `node`'s anchor goes and what the node's offset must become, from the node as it looks at `at_ms`.
    fn place_anchor(&self, index: usize, node: Id, set: &LayerAnchorSet, at_ms: f32) -> Result<Placement> {
        let composition = &self.compositions[index];
        let layer = composition.layer(node).cloned().unwrap_or_else(|| TimeLayer::new(node));
        // The node without its own layer's motion: what its Design placement and what carries it make of it.
        let mut at_rest = composition.clone();
        let rest_layer = at_rest.layer_mut(node);
        *rest_layer = TimeLayer { matte: None, parent: layer.parent, ..TimeLayer::new(node) };
        let rest_board = evaluate::posed_board(&self.doc, &at_rest, at_ms);
        let posed_board = evaluate::posed_board(&self.doc, composition, at_ms);
        let (Some(rest_item), Some(posed_item)) = (rest_board.item(node), posed_board.item(node)) else {
            return Err(format!("node {node} is gone"));
        };
        let Some(frame) = self.doc.item(composition.frame) else { return Err("the composition's frame is gone".into()) };
        let origin = frame.transform.aabb().min;
        let mut pose = evaluate::layer_pose(&layer, at_ms.clamp(0.0, composition.duration_ms));
        if pose.is_hidden {
            // A node that isn't shown there sits where Design puts it.
            pose = evaluate::layer_pose(&TimeLayer::new(node), 0.0);
            pose.anchor = v2(layer.anchor_x, layer.anchor_y);
        }
        let carry = Carry::of(rest_item, &pose);
        let centre = rest_item.transform.pos;
        let keeps_in_place = set.keeps_in_place.unwrap_or(true);
        let shown_at = posed_item.transform.pos;
        // Where the anchor shows now: its place before the pose, moved by the offset.
        let anchor_now = rest_item.transform.local_to_world(pose.anchor) + pose.offset;
        let wanted = if set.is_centered {
            None
        } else {
            let from_origin = v2(set.x.unwrap_or(anchor_now.x - origin.x), set.y.unwrap_or(anchor_now.y - origin.y));
            Some(origin + from_origin)
        };
        let pivot = match (wanted, keeps_in_place) {
            (None, _) => centre,
            (Some(wanted), true) => {
                let Some(back) = carry.unpose_vector(wanted - shown_at) else {
                    return Err(format!("node {node} is scaled to nothing at {at_ms} ms; look at another instant"));
                };
                centre + back
            }
            (Some(wanted), false) => wanted - pose.offset,
        };
        // The offset that puts the node where it shows now, with its anchor moved.
        let offset = keeps_in_place.then(|| shown_at - carry.around(pivot).point(centre));
        let anchor = rest_item.transform.world_to_local(pivot);
        Ok(Placement { anchor, offset })
    }

    /// Writes the anchor (still or keyed) and the offset keys.
    fn write_anchor(&mut self, index: usize, node: Id, placement: &Placement, at_ms: f32) -> Result<()> {
        let composition = &self.compositions[index];
        let layer = composition.layer(node);
        let current_offset = layer.map_or(V2::ZERO, |layer| {
            evaluate::layer_pose(layer, at_ms.clamp(0.0, composition.duration_ms)).offset
        });
        let is_keyed = |property: Property| layer.and_then(|layer| layer.track(property)).is_some_and(|track| !track.keys.is_empty());
        let (base_x, base_y) = layer.map_or((0.0, 0.0), |layer| (layer.anchor_x, layer.anchor_y));
        let mut keys: Vec<(Property, f32)> = Vec::new();
        let mut still = (base_x, base_y);
        if is_keyed(Property::AnchorX) {
            keys.push((Property::AnchorX, placement.anchor.x - base_x));
        } else {
            still.0 = placement.anchor.x;
        }
        if is_keyed(Property::AnchorY) {
            keys.push((Property::AnchorY, placement.anchor.y - base_y));
        } else {
            still.1 = placement.anchor.y;
        }
        if let Some(offset) = placement.offset {
            if (offset.x - current_offset.x).abs() > MIN_OFFSET_CHANGE {
                keys.push((Property::X, offset.x));
            }
            if (offset.y - current_offset.y).abs() > MIN_OFFSET_CHANGE {
                keys.push((Property::Y, offset.y));
            }
        }
        let layer = self.compositions[index].layer_mut(node);
        layer.anchor_x = still.0;
        layer.anchor_y = still.1;
        for (property, value) in keys {
            let key = KeyInput {
                time_ms: at_ms,
                value: ValueInput::Number(value),
                easing: None,
                length_ms: None,
                path_in: None,
                path_out: None,
            };
            let track = CopiedTrack { property, keys: vec![key] };
            self.write_keys(index, &[node], 0.0, 0.0, std::slice::from_ref(&track))?;
        }
        Ok(())
    }
}

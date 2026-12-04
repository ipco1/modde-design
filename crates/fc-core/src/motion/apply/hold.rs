//! What a property keeps in the design when its last key goes (MO9.5, MO10.7).

use super::Run;
use crate::Id;
use crate::motion::composition::{KeyValue, Property};
use crate::motion::evaluate::{self, MotionTree, NodePose, Pose};
use std::collections::BTreeMap;

impl Run<'_> {
    /// Writes each `(node, property, value)` into the design of composition `index`'s frame: the node ends up
    /// looking as the animation showed it with that value, and what is inside it moves, scales and turns with it,
    /// exactly as `frame_at` draws it. Without this a property whose keys are all removed would jump back to the
    /// design value.
    // ponytail: a node an auto layout places takes its place from the layout again on the next layout run, and
    // the instances of a main component aren't synced here; both follow the next Design edit of the board.
    pub(super) fn hold_values(&mut self, index: usize, held: Vec<(Id, Property, KeyValue)>) {
        if held.is_empty() {
            return;
        }
        let mut by_node: BTreeMap<Id, Vec<(Property, KeyValue)>> = BTreeMap::new();
        for (node, property, value) in held {
            by_node.entry(node).or_default().push((property, value));
        }
        let tree = MotionTree::of(&self.doc, &self.compositions[index]);
        let mut nodes: Vec<NodePose> =
            by_node.into_iter().map(|(node, values)| NodePose::holding(node, &values)).collect();
        // Outer nodes first, as the animation is drawn.
        nodes.sort_by_key(|pose| tree.chain(pose.node).count());
        let pose = Pose { nodes, looks: Vec::new() };
        if pose.is_at_rest() {
            return;
        }
        evaluate::apply_pose(self.doc.to_mut(), &pose, &tree);
    }
}

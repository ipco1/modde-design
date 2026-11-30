//! `flip` in `design_apply` (Design: Shift+H, Shift+V, the command palette's "Flip horizontal" / "Flip
//! vertical"): mirrors nodes and what is inside them across the centre of their joint box.
//!
//! Positions and rotations are mirrored, and so are the points of pen paths. Shapes that are symmetric (frames,
//! rectangles, ellipses, text boxes, icons, images) only move.
// ponytail: text, icons and images aren't drawn mirrored (the model has no flip flag), and what an auto layout
// frame holds is laid out again after the flip, as before it. Add a flip flag to `Transform` when a design needs
// mirrored pictures.

use super::spec::NodeRef;
use crate::math::{Aabb, V2};
use crate::model::{Document, Id, ItemKind};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The axis a flip mirrors across.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FlipAxis {
    /// Left becomes right.
    Horizontal,
    /// Top becomes bottom.
    Vertical,
}

/// Mirrors the nodes (with what is inside them) across the centre of their joint box.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FlipOp {
    pub nodes: Vec<NodeRef>,
    pub axis: FlipAxis,
}

/// Mirrors `roots` and their subtrees in `doc`.
pub(super) fn flip(doc: &mut Document, roots: &[Id], axis: FlipAxis) {
    let Some(bounds) = roots.iter().filter_map(|id| doc.item(*id)).map(|item| item.transform.aabb()).reduce(union)
    else {
        return;
    };
    let center = (bounds.min + bounds.max) * 0.5;
    let mut moved: Vec<Id> = Vec::new();
    for root in roots {
        for id in super::subtree(doc, *root) {
            if !moved.contains(&id) {
                moved.push(id);
            }
        }
    }
    for id in moved {
        let Some(item) = doc.item_mut(id) else { continue };
        let mirrored = mirror(item.transform.pos, center, axis);
        item.transform.pos = mirrored;
        item.transform.rotation = -item.transform.rotation;
        if let ItemKind::Path { points, .. } = &mut item.kind {
            for point in points.iter_mut() {
                point.p = mirror(point.p, V2::ZERO, axis);
                point.handle = mirror(point.handle, V2::ZERO, axis);
            }
        }
    }
}

fn mirror(point: V2, center: V2, axis: FlipAxis) -> V2 {
    match axis {
        FlipAxis::Horizontal => V2 { x: 2.0 * center.x - point.x, y: point.y },
        FlipAxis::Vertical => V2 { x: point.x, y: 2.0 * center.y - point.y },
    }
}

fn union(a: Aabb, b: Aabb) -> Aabb {
    Aabb { min: a.min.min(b.min), max: a.max.max(b.max) }
}

#[cfg(test)]
mod tests {
    use crate::author::{Author, Stamp};
    use crate::command::{self, Command};
    use crate::design_tree::{DesignApply, DesignCommand};
    use crate::workspace::Workspace;
    use serde_json::json;

    #[test]
    fn flipping_two_nodes_swaps_their_sides_and_keeps_their_joint_box() {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Design");
        let stamp = Stamp { by: Author::User, at_ms: 0 };
        let mut run = |ops: serde_json::Value| {
            let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).unwrap();
            command::apply(&mut workspace, &Command::Design(DesignCommand::Apply(apply)), &stamp).unwrap()
        };
        let names = run(json!([
            { "op": "insert", "node": { "type": "rect", "key": "a", "x": 0, "y": 0, "width": 10, "height": 10 } },
            { "op": "insert", "node": { "type": "rect", "key": "b", "x": 90, "y": 40, "width": 10, "height": 10 } }
        ]))
        .names;
        run(json!([{ "op": "flip", "nodes": [names["a"], names["b"]], "axis": "horizontal" }]));
        let doc = &workspace.board(board).unwrap().doc;
        let corner = |key: &str| {
            let item = doc.item(names[key]).unwrap();
            item.transform.pos - item.transform.size * 0.5
        };
        assert_eq!((corner("a").x, corner("a").y), (90.0, 0.0));
        assert_eq!((corner("b").x, corner("b").y), (0.0, 40.0));
    }
}

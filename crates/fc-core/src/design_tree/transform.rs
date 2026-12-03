//! `resize` and `rotate` in `design_apply`: a multi-selection's box dragged by a handle (Design: the selection's
//! corner and edge handles, and just outside a corner to rotate), as Figma does it.
//!
//! - **Resize** maps every node from one world box to another, per axis: positions and sizes stretch freely (Shift
//!   isn't needed to change the ratio). What is inside a resized frame follows by its constraints or its auto
//!   layout (reflow), and a group's members are mapped themselves. A text that gets a new width keeps it (fixed
//!   width), and a frame that hugged stops hugging on the axis that changed.
//! - **Rotate** turns every node, and what is inside it, around a centre by an angle.
//!
//! The angle and the boxes are carried in the command (computed by whoever issues it), so `apply` only does
//! arithmetic on saved values.

use super::spec::NodeRef;
use crate::auto_layout::FrameSizing;
use crate::kinds::frame::Frame;
use crate::math::{V2, v2};
use crate::model::{Document, Id, ItemKind};
use crate::typography::TextResize;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Boxes smaller than this on an axis aren't stretched on it (world units).
const MIN_BOX_SIDE: f32 = 0.01;

/// Maps nodes from the world box `from` to the world box `to` (each a top-left corner and a size).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ResizeOp {
    pub nodes: Vec<NodeRef>,
    pub from: super::WorldBox,
    pub to: super::WorldBox,
}

/// Turns nodes around the world point `center` by `angle` radians (clockwise on screen).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RotateOp {
    pub nodes: Vec<NodeRef>,
    pub center: V2,
    pub angle: f32,
}

pub(super) fn resize(
    doc: &mut Document,
    roots: &[Id],
    from: super::WorldBox,
    to: super::WorldBox,
) -> Result<(), String> {
    let numbers = [from.x, from.y, from.width, from.height, to.x, to.y, to.width, to.height];
    if numbers.iter().any(|number| !number.is_finite()) || to.width <= 0.0 || to.height <= 0.0 {
        return Err("resize needs finite boxes with a positive size".into());
    }
    let ratio = v2(
        if from.width > MIN_BOX_SIDE { to.width / from.width } else { 1.0 },
        if from.height > MIN_BOX_SIDE { to.height / from.height } else { 1.0 },
    );
    let map = |point: V2| v2(to.x + (point.x - from.x) * ratio.x, to.y + (point.y - from.y) * ratio.y);
    for id in mapped_nodes(doc, roots) {
        let Some(item) = doc.item_mut(id) else { continue };
        let corner = item.transform.pos - item.transform.size * 0.5;
        let size = v2(item.transform.size.x * ratio.x, item.transform.size.y * ratio.y).max(v2(1.0, 1.0));
        let is_wider = size.x != item.transform.size.x;
        let is_taller = size.y != item.transform.size.y;
        item.transform.size = size;
        item.transform.pos = map(corner) + size * 0.5;
        match &mut item.kind {
            ItemKind::Text { .. } if is_wider || is_taller => {
                let typeface = item.typeface.get_or_insert_with(Default::default);
                let fixed_height = is_taller || typeface.typography.resize == TextResize::Fixed;
                typeface.typography.resize = if fixed_height { TextResize::Fixed } else { TextResize::AutoHeight };
            }
            ItemKind::Frame(Frame { layout: Some(layout), .. }) => {
                if is_wider {
                    layout.width = FrameSizing::Fixed;
                }
                if is_taller {
                    layout.height = FrameSizing::Fixed;
                }
            }
            _ => {}
        }
    }
    Ok(())
}

pub(super) fn rotate(doc: &mut Document, roots: &[Id], center: V2, angle: f32) -> Result<(), String> {
    if !angle.is_finite() || !center.x.is_finite() || !center.y.is_finite() {
        return Err("rotate needs a finite centre and angle".into());
    }
    let mut turned: Vec<Id> = Vec::new();
    for root in roots {
        for id in super::subtree(doc, *root) {
            if !turned.contains(&id) {
                turned.push(id);
            }
        }
    }
    for id in turned {
        let Some(item) = doc.item_mut(id) else { continue };
        item.transform.pos = center + (item.transform.pos - center).rotate(angle);
        item.transform.rotation += angle;
    }
    Ok(())
}

/// The nodes a resize maps itself: the roots, with a group replaced by its members (a group has no box of its own
/// to stretch its content from). What is inside a mapped frame follows it by reflow.
fn mapped_nodes(doc: &Document, roots: &[Id]) -> Vec<Id> {
    let mut mapped = Vec::new();
    let mut pending: Vec<Id> = roots.to_vec();
    let mut visited = 0;
    while let Some(id) = pending.pop() {
        visited += 1;
        if visited > doc.items.len() + roots.len() {
            break;
        }
        let is_group = matches!(doc.item(id).map(|item| &item.kind), Some(ItemKind::Group(_)));
        if !is_group {
            if !mapped.contains(&id) {
                mapped.push(id);
            }
            continue;
        }
        pending.extend(doc.items.iter().filter(|item| item.group == Some(id)).map(|item| item.id));
    }
    mapped
}

#[cfg(test)]
mod tests {
    use crate::author::{Author, Stamp};
    use crate::command::{self, Command, Outcome};
    use crate::design_tree::{DesignApply, DesignCommand};
    use crate::workspace::{BoardId, Workspace};
    use serde_json::json;

    fn run(workspace: &mut Workspace, board: BoardId, ops: serde_json::Value) -> Outcome {
        let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).unwrap();
        let stamp = Stamp { by: Author::User, at_ms: 0 };
        command::apply(workspace, &Command::Design(DesignCommand::Apply(apply)), &stamp).unwrap()
    }

    #[test]
    fn resizing_a_selection_stretches_positions_and_sizes_per_axis() {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Design");
        let names = run(&mut workspace, board, json!([
            { "op": "insert", "node": { "type": "rect", "key": "a", "x": 0, "y": 0, "width": 50, "height": 50 } },
            { "op": "insert", "node": { "type": "rect", "key": "b", "x": 50, "y": 50, "width": 50, "height": 50 } }
        ]))
        .names;
        let ops = json!([{ "op": "resize", "nodes": [names["a"], names["b"]],
            "from": { "x": 0, "y": 0, "width": 100, "height": 100 },
            "to": { "x": 0, "y": 0, "width": 200, "height": 100 } }]);
        run(&mut workspace, board, ops);
        let doc = &workspace.board(board).unwrap().doc;
        let b = doc.item(names["b"]).unwrap();
        let corner = b.transform.pos - b.transform.size * 0.5;
        assert_eq!((corner, b.transform.size), (super::v2(100.0, 50.0), super::v2(100.0, 50.0)));
    }

    #[test]
    fn rotating_a_selection_turns_positions_around_the_centre() {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Design");
        let names = run(&mut workspace, board, json!([
            { "op": "insert", "node": { "type": "rect", "key": "a", "x": 90, "y": -10, "width": 20, "height": 20 } }
        ]))
        .names;
        let quarter = std::f32::consts::FRAC_PI_2;
        let ops = json!([{ "op": "rotate", "nodes": [names["a"]], "center": { "x": 0, "y": 0 }, "angle": quarter }]);
        run(&mut workspace, board, ops);
        let item = workspace.board(board).unwrap().doc.item(names["a"]).unwrap().clone();
        let pos = item.transform.pos;
        assert!(pos.x.abs() < 0.01 && (pos.y - 100.0).abs() < 0.01, "{pos:?}");
        assert!((item.transform.rotation - quarter).abs() < 0.001);
    }

    #[test]
    fn frame_geometry_preserves_children_even_when_the_fit_changes_only_the_center() {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Design");
        let names = run(&mut workspace, board, json!([
            { "op": "insert", "node": { "type": "rect", "key": "a", "x": -10, "y": 0, "width": 20, "height": 20 } },
            { "op": "frame_selection", "nodes": ["@a"], "key": "wrapper" },
        ])).names;
        let (child, wrapper) = (names["a"], names["wrapper"]);
        run(&mut workspace, board, json!([{ "op": "update", "node": child, "x": 75 }]));
        let before = workspace.board(board).unwrap().doc.item(child).unwrap().transform;
        run(&mut workspace, board, json!([{ "op": "fit_frame", "node": wrapper }]));
        let doc = &workspace.board(board).unwrap().doc;
        assert_eq!(doc.item(child).unwrap().transform, before);
        assert_eq!(doc.item(child).unwrap().frame, Some(wrapper));
        assert_eq!(doc.item(wrapper).unwrap().transform.aabb(), before.aabb());
    }
}

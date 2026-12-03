//! Motion's `radius` property on shapes with a radius per corner (C2.2): the keys still add to the design's radius.

use super::evaluate::frame_at;
use super::tests::{doc, motion, screen};
use crate::corners::CornerRadii;
use crate::design_tree::{DesignApply, DesignCommand};
use crate::model::ItemKind;
use crate::{Command, command};
use serde_json::json;

fn design(ws: &mut crate::Workspace, board: crate::BoardId, ops: serde_json::Value) {
    let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).unwrap();
    let stamp = crate::Stamp { by: crate::Author::User, at_ms: 0 };
    command::apply(ws, &Command::Design(DesignCommand::Apply(apply)), &stamp).unwrap();
}

fn animate_radius(ws: &mut crate::Workspace, board: crate::BoardId) {
    let ops = json!([
        { "op": "composition_create", "frame": "@screen" },
        { "op": "keys_set", "nodes": ["@logo"], "property": "radius",
          "keys": [{ "time_ms": 0, "value": 0 }, { "time_ms": 500, "value": 10 }] }
    ]);
    motion(ws, board, ops).unwrap();
}

#[test]
fn a_radius_key_still_grows_the_single_radius_of_a_rectangle() {
    let (mut ws, board, names) = screen();
    design(&mut ws, board, json!([{ "op": "update", "node": names["logo"], "radius": 6 }]));
    animate_radius(&mut ws, board);
    let posed = frame_at(doc(&ws, board), names["screen"], 500.0).unwrap();
    let logo = posed.item(names["logo"]).unwrap();
    assert_eq!(logo.kind, ItemKind::Rect { radius: 16.0 });
    assert_eq!(logo.corners, None);
}

#[test]
fn a_radius_key_grows_every_corner_of_a_rectangle_with_a_radius_per_corner() {
    let (mut ws, board, names) = screen();
    let corners = json!({ "top_left": 4, "bottom_right": 2 });
    design(&mut ws, board, json!([{ "op": "update", "node": names["logo"], "corner_radii": corners }]));
    animate_radius(&mut ws, board);
    let posed = frame_at(doc(&ws, board), names["screen"], 500.0).unwrap();
    let grown = CornerRadii { top_left: 14.0, top_right: 10.0, bottom_right: 12.0, bottom_left: 10.0 };
    assert_eq!(posed.item(names["logo"]).unwrap().corners, Some(grown));
    let at_rest = doc(&ws, board).item(names["logo"]).unwrap();
    assert_eq!(at_rest.corners.map(|corners| corners.top_left), Some(4.0), "the design is untouched");
}

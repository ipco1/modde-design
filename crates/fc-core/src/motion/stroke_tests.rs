//! Motion's `stroke_color`, `stroke_opacity` and `stroke_width` keys act on the node's first painted stroke.

use super::composition::Property;
use super::evaluate::frame_at;
use super::tests::{doc, motion, screen};
use crate::design_tree::{DesignApply, DesignCommand};
use crate::model::Rgba;
use crate::{Command, command};
use serde_json::json;

fn design(ws: &mut crate::Workspace, board: crate::BoardId, ops: serde_json::Value) {
    let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).unwrap();
    let stamp = crate::Stamp { by: crate::Author::User, at_ms: 0 };
    command::apply(ws, &Command::Design(DesignCommand::Apply(apply)), &stamp).unwrap();
}

#[test]
fn stroke_keys_change_the_weight_colour_and_opacity_of_the_first_stroke_only_while_they_play() {
    let (mut ws, board, names) = screen();
    design(&mut ws, board, json!([{ "op": "update", "node": names["logo"], "stroke": "#FF0000", "stroke_width": 4 }]));
    let ops = json!([
        { "op": "composition_create", "frame": "@screen" },
        { "op": "keys_set", "nodes": ["@logo"], "property": "stroke_width",
          "keys": [{ "time_ms": 0, "value": 0 }, { "time_ms": 500, "value": 6 }] },
        { "op": "keys_set", "nodes": ["@logo"], "property": "stroke_color",
          "keys": [{ "time_ms": 0, "value": "#FF0000" }, { "time_ms": 500, "value": "#0000FF" }] },
        { "op": "keys_set", "nodes": ["@logo"], "property": "stroke_opacity",
          "keys": [{ "time_ms": 0, "value": 1 }, { "time_ms": 500, "value": 0.5 }] }
    ]);
    motion(&mut ws, board, ops).unwrap();
    let posed = frame_at(doc(&ws, board), names["screen"], 500.0).unwrap();
    let logo = posed.item(names["logo"]).unwrap();
    assert_eq!(logo.style.stroke_width, 10.0, "the keys add to the design's weight");
    assert_eq!(logo.style.stroke, Rgba([0, 0, 255, 128]));
    let at_rest = doc(&ws, board).item(names["logo"]).unwrap();
    assert_eq!((at_rest.style.stroke, at_rest.style.stroke_width), (Rgba::rgb(255, 0, 0), 4.0));
}

#[test]
fn a_stroke_colour_key_takes_a_colour_and_a_stroke_width_key_takes_a_number() {
    assert!(Property::StrokeColor.check(&super::composition::KeyValue::Number(1.0)).is_err());
    assert!(Property::StrokeWidth.check(&super::composition::KeyValue::Color(Rgba::rgb(1, 2, 3))).is_err());
    assert!(Property::StrokeOpacity.check(&super::composition::KeyValue::Number(2.0)).is_err());
    assert!(Property::StrokeWidth.check(&super::composition::KeyValue::Number(f32::NAN)).is_err());
}

#[test]
fn stroke_keys_animate_the_bottom_extra_stroke_when_the_design_has_no_stroke_of_its_own() {
    let (mut ws, board, names) = screen();
    let strokes = json!([{ "color": [0, 255, 0, 255], "width": 2.0, "is_visible": true }]);
    design(&mut ws, board, json!([{ "op": "update", "node": names["logo"], "strokes": strokes }]));
    let ops = json!([
        { "op": "composition_create", "frame": "@screen" },
        { "op": "keys_set", "nodes": ["@logo"], "property": "stroke_width",
          "keys": [{ "time_ms": 0, "value": 0 }, { "time_ms": 500, "value": 8 }] }
    ]);
    motion(&mut ws, board, ops).unwrap();
    let posed = frame_at(doc(&ws, board), names["screen"], 500.0).unwrap();
    let widths: Vec<f32> = crate::paint::strokes(posed.item(names["logo"]).unwrap()).map(|stroke| stroke.width).collect();
    assert_eq!(widths, [10.0]);
}

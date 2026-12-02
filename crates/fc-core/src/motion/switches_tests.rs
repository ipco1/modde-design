//! Layer switches: orient along path and even speed (MO14.3, MOA10), track mattes and parents (MO8.9, MO8.10,
//! MOA11).

use super::composition::MatteMode;
use super::evaluate;
use super::read::{self, TimelineRead};
use super::tests::{doc, motion, stamp};
use crate::command::{self, Command};
use crate::design_tree::{DesignApply, DesignCommand};
use crate::model::{Document, Id};
use crate::workspace::{BoardId, Workspace};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// A 800 × 400 stage: a plane, a mark of a moon and a star side by side (not nested), a wordmark and a wipe.
fn stage() -> (Workspace, BoardId, BTreeMap<String, Id>) {
    let mut ws = Workspace::default();
    let board = ws.add_project("Switches");
    let ops = json!([{ "op": "insert", "node": { "type": "frame", "key": "stage", "name": "Stage", "width": 800,
        "height": 400, "fill": "#000000", "children": [
            { "type": "rect", "key": "plane", "name": "Plane", "x": 380, "y": 190, "width": 40, "height": 20 },
            { "type": "frame", "key": "mark", "name": "Mark", "x": 40, "y": 40, "width": 200, "height": 200,
              "fill": "none", "children": [
                { "type": "ellipse", "key": "moon", "name": "Moon", "x": 60, "y": 60, "width": 80, "height": 80 },
                { "type": "rect", "key": "star", "name": "Star", "x": 160, "y": 90, "width": 20, "height": 20 }] },
            { "type": "rect", "key": "word", "name": "Word", "x": 400, "y": 300, "width": 300, "height": 60 },
            { "type": "rect", "key": "wipe", "name": "Wipe", "x": 400, "y": 300, "width": 150, "height": 60 }] } }]);
    let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).unwrap();
    let outcome = command::apply(&mut ws, &Command::Design(DesignCommand::Apply(apply)), &stamp()).unwrap();
    (ws, board, outcome.names)
}

/// The plane flies an S from 300 px left and 150 px below its place to 300 px right and 150 px above, in 2 s.
fn flight() -> Value {
    json!([
        { "op": "composition_create", "frame": "@stage", "duration_ms": 2000, "fps": 30 },
        { "op": "keys_set", "nodes": ["@plane"], "property": "x", "keys": [
            { "time_ms": 0, "value": -300 }, { "time_ms": 2000, "value": 300 }] },
        { "op": "keys_set", "nodes": ["@plane"], "property": "y", "keys": [
            { "time_ms": 0, "value": 150 }, { "time_ms": 2000, "value": -150 }] },
        { "op": "motion_path_set", "nodes": ["@plane"], "points": [
            { "time_ms": 0, "path_out": [300, -260] }, { "time_ms": 2000, "path_in": [-300, 260] }] }
    ])
}

/// The node's centre and rotation (degrees) as the composition shows it at `time_ms`.
fn placed(doc: &Document, frame: Id, node: Id, time_ms: f32) -> (f32, f32, f32) {
    let posed = evaluate::frame_at(doc, frame, time_ms).unwrap();
    let item = posed.item(node).unwrap();
    (item.transform.pos.x, item.transform.pos.y, item.transform.rotation.to_degrees())
}

fn angle_gap(a: f32, b: f32) -> f32 {
    let gap = (a - b).rem_euclid(360.0);
    gap.min(360.0 - gap)
}

#[test]
fn an_oriented_layer_faces_its_paths_tangent_and_rotation_keys_add_to_it() {
    let (mut ws, board, names) = stage();
    motion(&mut ws, board, flight()).unwrap();
    motion(&mut ws, board, json!([{ "op": "layer_update", "nodes": ["@plane"], "orient_along_path": true }])).unwrap();
    let (frame, plane) = (names["stage"], names["plane"]);
    for time_ms in [0.0, 300.0, 1_000.0, 1_700.0, 2_000.0] {
        let before = placed(doc(&ws, board), frame, plane, (time_ms - 1.0f32).max(0.0));
        let after = placed(doc(&ws, board), frame, plane, (time_ms + 1.0f32).min(2_000.0));
        let tangent = (after.1 - before.1).atan2(after.0 - before.0).to_degrees();
        let (_, _, rotation) = placed(doc(&ws, board), frame, plane, time_ms);
        assert!(angle_gap(rotation, tangent) < 0.5, "at {time_ms} ms: {rotation} against {tangent}");
    }
    let (_, _, plain) = placed(doc(&ws, board), frame, plane, 1_000.0);
    motion(&mut ws, board, json!([{ "op": "keys_set", "nodes": ["@plane"], "property": "rotation", "keys": [
        { "time_ms": 0, "value": 30 }, { "time_ms": 2000, "value": 30 }] }])).unwrap();
    let (_, _, rolled) = placed(doc(&ws, board), frame, plane, 1_000.0);
    assert!(angle_gap(rolled, plain + 30.0) < 1e-3, "a rotation key turns it on top of the heading");
}

#[test]
fn a_bent_linear_path_covers_the_same_distance_every_frame() {
    let (mut ws, board, names) = stage();
    motion(&mut ws, board, flight()).unwrap();
    let positions: Vec<(f32, f32, f32)> = (0..=60)
        .map(|frame| placed(doc(&ws, board), names["stage"], names["plane"], frame as f32 * 2_000.0 / 60.0))
        .collect();
    let steps: Vec<f32> =
        positions.windows(2).map(|pair| ((pair[1].0 - pair[0].0).powi(2) + (pair[1].1 - pair[0].1).powi(2)).sqrt()).collect();
    let mean = steps.iter().sum::<f32>() / steps.len() as f32;
    assert!(steps.iter().all(|step| (step - mean).abs() / mean < 0.01), "{steps:?}");
}

#[test]
fn a_child_follows_its_parents_move_turn_and_scale_and_nothing_moves_at_rest() {
    let (mut ws, board, names) = stage();
    let design_star = doc(&ws, board).item(names["star"]).unwrap().transform.pos;
    let design_moon = doc(&ws, board).item(names["moon"]).unwrap().transform.pos;
    motion(&mut ws, board, json!([
        { "op": "composition_create", "frame": "@stage", "duration_ms": 1000 },
        { "op": "keys_set", "nodes": ["@moon"], "property": "rotation", "keys": [
            { "time_ms": 0, "value": 0 }, { "time_ms": 1000, "value": 90 }] },
        { "op": "keys_set", "nodes": ["@moon"], "property": "x", "keys": [
            { "time_ms": 0, "value": 0 }, { "time_ms": 1000, "value": 100 }] },
        { "op": "layer_update", "nodes": ["@star"], "parent": "@moon" }])).unwrap();
    let frame = names["stage"];
    let (x, y, _) = placed(doc(&ws, board), frame, names["star"], 0.0);
    assert_eq!((x, y), (design_star.x, design_star.y), "linking moves nothing at rest");
    let (x, y, rotation) = placed(doc(&ws, board), frame, names["star"], 1_000.0);
    let swung = (design_star - design_moon).rotate(90f32.to_radians());
    assert!((x - (design_moon.x + 100.0 + swung.x)).abs() < 0.01 && (y - (design_moon.y + swung.y)).abs() < 0.01);
    assert!((rotation - 90.0).abs() < 0.01, "and turns with it");
    let view = read::timeline(doc(&ws, board), &TimelineRead { board, ..Default::default() }).unwrap();
    let star = view.compositions[0].layers.iter().find(|layer| layer.node == names["star"]).unwrap();
    assert_eq!(star.parent.as_ref().unwrap().path, "Stage/Mark/Moon");
}

#[test]
fn a_linked_child_stops_following_what_holds_it_in_design() {
    let (mut ws, board, names) = stage();
    let design_star = doc(&ws, board).item(names["star"]).unwrap().transform.pos;
    motion(&mut ws, board, json!([
        { "op": "composition_create", "frame": "@stage", "duration_ms": 1000 },
        { "op": "keys_set", "nodes": ["@mark"], "property": "y", "keys": [
            { "time_ms": 0, "value": 0 }, { "time_ms": 1000, "value": 50 }] },
        { "op": "layer_update", "nodes": ["@star"], "parent": "@plane" }])).unwrap();
    let (x, y, _) = placed(doc(&ws, board), names["stage"], names["star"], 1_000.0);
    assert_eq!((x, y), (design_star.x, design_star.y), "the plane is still, so the star is");
    let (_, moon_y, _) = placed(doc(&ws, board), names["stage"], names["moon"], 1_000.0);
    let design_moon = doc(&ws, board).item(names["moon"]).unwrap().transform.pos;
    assert_eq!(moon_y, design_moon.y + 50.0, "the moon still moves with its frame");
}

#[test]
fn a_parent_loop_a_nodes_own_content_and_itself_are_refused() {
    let (mut ws, board, _) = stage();
    motion(&mut ws, board, json!([
        { "op": "composition_create", "frame": "@stage" },
        { "op": "layer_update", "nodes": ["@star"], "parent": "@moon" }])).unwrap();
    let error = motion(&mut ws, board, json!([{ "op": "layer_update", "nodes": ["@moon"], "parent": "@star" }]));
    assert!(error.unwrap_err().contains("loop"));
    let error = motion(&mut ws, board, json!([{ "op": "layer_update", "nodes": ["@mark"], "parent": "@moon" }]));
    assert!(error.unwrap_err().contains("inside node"), "the mark holds the moon");
    let error = motion(&mut ws, board, json!([{ "op": "layer_update", "nodes": ["@moon"], "parent": "@moon" }]));
    assert!(error.unwrap_err().contains("its own parent"));
    motion(&mut ws, board, json!([{ "op": "layer_update", "nodes": ["@star"], "parent": null }])).unwrap();
    motion(&mut ws, board, json!([{ "op": "layer_update", "nodes": ["@moon"], "parent": "@star" }])).unwrap();
}

#[test]
fn a_parent_loop_from_a_hand_edited_file_is_ignored_not_followed_forever() {
    let (mut ws, board, names) = stage();
    motion(&mut ws, board, json!([{ "op": "composition_create", "frame": "@stage" }])).unwrap();
    let composition = &mut ws.board_mut(board).unwrap().doc.timeline.compositions[0];
    composition.layer_mut(names["star"]).parent = Some(names["plane"]);
    composition.layer_mut(names["plane"]).parent = Some(names["star"]);
    let posed = evaluate::frame_at(doc(&ws, board), names["stage"], 500.0);
    assert!(posed.is_ok());
}

#[test]
fn a_matte_is_kept_read_back_and_refused_in_a_loop_or_on_itself() {
    let (mut ws, board, names) = stage();
    motion(&mut ws, board, json!([
        { "op": "composition_create", "frame": "@stage" },
        { "op": "layer_update", "nodes": ["@word"], "matte": { "source": "@wipe", "mode": "luma_inverted" } }]))
    .unwrap();
    let composition = &doc(&ws, board).timeline.compositions[0];
    let matte = composition.mattes()[&names["word"]];
    assert_eq!((matte.source, matte.mode), (names["wipe"], MatteMode::LumaInverted));
    let error = motion(&mut ws, board, json!([{ "op": "layer_update", "nodes": ["@wipe"], "matte": {
        "source": "@word" } }]));
    assert!(error.unwrap_err().contains("loop"));
    let error = motion(&mut ws, board, json!([{ "op": "layer_update", "nodes": ["@word"], "matte": {
        "source": "@word" } }]));
    assert!(error.unwrap_err().contains("its own matte"));
    let error = motion(&mut ws, board, json!([{ "op": "layer_update", "nodes": ["@mark"], "matte": {
        "source": "@moon" } }]));
    assert!(error.unwrap_err().contains("inside node"));
    motion(&mut ws, board, json!([{ "op": "layer_update", "nodes": ["@word"], "matte": null }])).unwrap();
    assert!(doc(&ws, board).timeline.compositions[0].mattes().is_empty());
}

#[test]
fn layer_update_and_layer_timing_update_refuse_fields_they_dont_have() {
    let (mut ws, board, _) = stage();
    motion(&mut ws, board, json!([{ "op": "composition_create", "frame": "@stage" }])).unwrap();
    let error = motion(&mut ws, board, json!([{ "op": "layer_timing_update", "nodes": ["@word"], "parent": "@wipe" }]));
    assert!(error.unwrap_err().contains("unknown field"));
    let error = motion(&mut ws, board, json!([{ "op": "layer_update", "nodes": ["@word"], "auto_orient": true }]));
    assert!(error.unwrap_err().contains("unknown field"));
    let error = motion(&mut ws, board, json!([{ "op": "layer_update", "nodes": ["@word"] }]));
    assert!(error.unwrap_err().contains("say what changes"));
}

#[test]
fn a_matted_frame_renders_only_through_its_moving_source() {
    let (mut ws, board, names) = stage();
    motion(&mut ws, board, json!([
        { "op": "composition_create", "frame": "@stage", "duration_ms": 1000 },
        { "op": "keys_set", "nodes": ["@wipe"], "property": "x", "keys": [
            { "time_ms": 0, "value": -150 }, { "time_ms": 1000, "value": 150 }] },
        { "op": "layer_update", "nodes": ["@word"], "matte": { "source": "@wipe" } }])).unwrap();
    let board_doc = doc(&ws, board);
    let composition = &board_doc.timeline.compositions[0];
    let posed = evaluate::frame_at(board_doc, names["stage"], 500.0).unwrap();
    let framing = crate::export::svg::Framing {
        area: Some(board_doc.item(names["stage"]).unwrap().transform.aabb()),
        mattes: evaluate::mattes(board_doc, composition),
        ..Default::default()
    };
    let svg = crate::export::svg::export_framed(&posed, &[names["stage"]], &|_| None, framing).unwrap().svg;
    assert_eq!(svg.matches("<mask").count(), 1);
    let mask = &svg[svg.find("<mask").unwrap()..svg.find("</mask>").unwrap()];
    assert!(mask.contains("translate(475 330)"), "the wipe sits in the mask where it is at 500 ms: {mask}");
}

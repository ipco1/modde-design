//! Motion blur (MO8.3.2, MO18.1, MO23.2): the switches and settings, and which instants a blurred frame is drawn at.

use super::blur::{self, MotionBlur};
use super::composition::Composition;
use super::output::{ExportFormat, NoteTopic};
use super::pose_cache::PosedBoard;
use super::tests::{doc, motion, stamp};
use crate::command::{self, Command};
use crate::design_tree::{DesignApply, DesignCommand};
use crate::model::{Document, Id};
use crate::workspace::{BoardId, Workspace};
use serde_json::json;
use std::collections::BTreeMap;

/// A 400 × 200 stage at 30 fps for one second: a ball that flies 300 px right and a box that stays put.
fn stage() -> (Workspace, BoardId, BTreeMap<String, Id>) {
    let mut ws = Workspace::default();
    let board = ws.add_project("Blur");
    let ops = json!([{ "op": "insert", "node": { "type": "frame", "key": "stage", "name": "Stage", "width": 400,
        "height": 200, "fill": "#000000", "children": [
            { "type": "ellipse", "key": "ball", "name": "Ball", "x": 20, "y": 80, "width": 40, "height": 40 },
            { "type": "rect", "key": "box", "name": "Box", "x": 300, "y": 20, "width": 40, "height": 40 }] } }]);
    let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).unwrap();
    let outcome = command::apply(&mut ws, &Command::Design(DesignCommand::Apply(apply)), &stamp()).unwrap();
    let setup = json!([
        { "op": "composition_create", "frame": "@stage", "duration_ms": 1000, "fps": 30 },
        { "op": "keys_set", "nodes": ["@ball"], "property": "x", "keys": [
            { "time_ms": 0, "value": 0 }, { "time_ms": 1000, "value": 300 }] },
        { "op": "keys_set", "nodes": ["@box"], "property": "x", "keys": [
            { "time_ms": 0, "value": 0 }, { "time_ms": 1000, "value": 300 }] }
    ]);
    let names = outcome.names;
    motion(&mut ws, board, setup).unwrap();
    (ws, board, names)
}

fn composition(ws: &Workspace, board: BoardId) -> &Composition {
    &doc(ws, board).timeline.compositions[0]
}

/// The blur offsets of the composition at its own shutter, as a render takes them.
fn render_offsets(composition: &Composition) -> Vec<f32> {
    composition.motion_blur.offsets_ms(composition.frame_ms(), composition.motion_blur.samples)
}

fn samples_at(doc: &Document, composition: &Composition, time_ms: f32) -> Vec<blur::BlurSample> {
    let offsets = render_offsets(composition);
    PosedBoard::default().blur_samples(doc, 0, composition, time_ms, &offsets)
}

#[test]
fn the_switches_and_the_shutter_are_set_by_layer_update_and_composition_update() {
    let (mut ws, board, _) = stage();
    assert!(composition(&ws, board).motion_blur.is_default(), "a new composition has no blur");
    motion(&mut ws, board, json!([
        { "op": "layer_update", "nodes": ["@ball"], "has_motion_blur": true },
        { "op": "composition_update", "has_motion_blur": true, "shutter_angle": 360, "shutter_phase": -180,
          "blur_samples": 8 }
    ])).unwrap();
    let blurred = composition(&ws, board);
    assert_eq!(blurred.layers.iter().filter(|layer| layer.has_motion_blur).count(), 1);
    assert_eq!(
        blurred.motion_blur,
        MotionBlur { is_on: true, shutter_angle: 360.0, shutter_phase: -180.0, samples: 8 }
    );
    motion(&mut ws, board, json!([{ "op": "layer_update", "nodes": ["@ball"], "has_motion_blur": false }])).unwrap();
    assert!(composition(&ws, board).layers.iter().all(|layer| !layer.has_motion_blur));
}

#[test]
fn timeline_read_shows_the_switches_and_the_shutter_only_when_they_are_set() {
    use super::read::{self, TimelineRead};
    let (mut ws, board, names) = stage();
    let read_back = |ws: &Workspace| {
        read::timeline(doc(ws, board), &TimelineRead { board, ..Default::default() }).unwrap()
    };
    let before = read_back(&ws);
    assert!(before.compositions[0].motion_blur.is_default());
    assert!(before.compositions[0].layers.iter().all(|layer| !layer.has_motion_blur));
    motion(&mut ws, board, json!([
        { "op": "layer_update", "nodes": ["@ball"], "has_motion_blur": true },
        { "op": "composition_update", "has_motion_blur": true, "shutter_angle": 90 }
    ])).unwrap();
    let after = read_back(&ws);
    assert_eq!(after.compositions[0].motion_blur.shutter_angle, 90.0);
    let ball = after.compositions[0].layers.iter().find(|layer| layer.node == names["ball"]).unwrap();
    assert!(ball.has_motion_blur);
}

#[test]
fn a_shutter_outside_its_range_is_refused_and_changes_nothing() {
    let (mut ws, board, _) = stage();
    for bad in [
        json!({ "shutter_angle": 721 }),
        json!({ "shutter_angle": -1 }),
        json!({ "shutter_phase": 400 }),
        json!({ "blur_samples": 1 }),
        json!({ "blur_samples": 65 }),
    ] {
        let mut op = json!({ "op": "composition_update", "has_motion_blur": true });
        op.as_object_mut().unwrap().extend(bad.as_object().unwrap().clone());
        let refused = motion(&mut ws, board, json!([op]));
        assert!(refused.is_err(), "{bad} should be refused");
        assert!(composition(&ws, board).motion_blur.is_default(), "{bad} left a change behind");
    }
}

#[test]
fn a_file_without_blur_loads_with_the_defaults_and_a_default_blur_is_not_written() {
    let (ws, board, _) = stage();
    let written = serde_json::to_value(composition(&ws, board)).unwrap();
    assert!(written.get("motion_blur").is_none(), "defaults stay out of the file");
    assert!(written["layers"][0].get("has_motion_blur").is_none());
    let read: Composition = serde_json::from_value(written).unwrap();
    assert!(read.motion_blur.is_default());
    let partial: MotionBlur = serde_json::from_value(json!({ "is_on": true })).unwrap();
    assert_eq!((partial.shutter_angle, partial.samples), (180.0, 16), "a missing setting takes its default");
}

#[test]
fn a_blurred_layer_is_drawn_at_several_instants_and_a_sharp_one_at_one() {
    let (mut ws, board, names) = stage();
    motion(&mut ws, board, json!([
        { "op": "layer_update", "nodes": ["@ball"], "has_motion_blur": true },
        { "op": "composition_update", "has_motion_blur": true, "blur_samples": 4 }
    ])).unwrap();
    let doc = doc(&ws, board);
    let composition = composition(&ws, board);
    assert!(composition.is_blurred(None));
    let samples = samples_at(doc, composition, 500.0);
    assert_eq!(samples.len(), 4, "the ball moves between the instants of the shutter");
    assert_eq!(samples.iter().map(|sample| sample.weight).sum::<u32>(), 4);
    // The ball sits further right at later instants; the box (switch off) is read at the frame's own instant.
    let mut posed = PosedBoard::default();
    let ball_at = |posed: &mut PosedBoard, offset_ms: f32| {
        posed.pose_sampled_at(doc, 0, composition, 500.0, offset_ms);
        let ball = posed.doc.item(names["ball"]).unwrap().transform.pos.x;
        let boxed = posed.doc.item(names["box"]).unwrap().transform.pos.x;
        (ball, boxed)
    };
    let (first_ball, first_box) = ball_at(&mut posed, samples[0].offset_ms);
    let (last_ball, last_box) = ball_at(&mut posed, samples[3].offset_ms);
    assert!(last_ball > first_ball + 1.0, "{first_ball} to {last_ball}");
    assert_eq!(first_box, last_box, "a layer without the switch doesn't blur");
    let (sharp_ball, _) = ball_at(&mut posed, 0.0);
    assert!(first_ball < sharp_ball && sharp_ball < last_ball, "the shutter is centred on the frame");
}

#[test]
fn nothing_blurs_while_the_composition_switch_is_off_or_no_layer_has_its_own() {
    let (mut ws, board, _) = stage();
    motion(&mut ws, board, json!([{ "op": "layer_update", "nodes": ["@ball"], "has_motion_blur": true }])).unwrap();
    assert!(!composition(&ws, board).is_blurred(None), "the composition's switch is off");
    assert!(composition(&ws, board).is_blurred(Some(true)), "a queue item can turn it on");
    motion(&mut ws, board, json!([
        { "op": "layer_update", "nodes": ["@ball"], "has_motion_blur": false },
        { "op": "composition_update", "has_motion_blur": true }
    ])).unwrap();
    assert!(!composition(&ws, board).is_blurred(None), "no layer has its switch");
    motion(&mut ws, board, json!([
        { "op": "layer_update", "nodes": ["@ball"], "has_motion_blur": true },
        { "op": "composition_update", "shutter_angle": 0 }
    ])).unwrap();
    assert!(!composition(&ws, board).is_blurred(None), "a shut shutter blurs nothing");
}

#[test]
fn a_blurred_layer_that_doesnt_move_costs_one_picture() {
    let (mut ws, board, _) = stage();
    motion(&mut ws, board, json!([
        { "op": "layer_update", "nodes": ["@ball"], "has_motion_blur": true },
        { "op": "composition_update", "has_motion_blur": true },
        { "op": "keys_set", "nodes": ["@ball"], "property": "x", "keys": [
            { "time_ms": 0, "value": 50 }, { "time_ms": 1000, "value": 50 }] }
    ])).unwrap();
    let samples = samples_at(doc(&ws, board), composition(&ws, board), 500.0);
    assert_eq!(samples.len(), 1);
    assert_eq!(samples[0].weight, 16, "all sixteen instants look the same");
}

#[test]
fn a_layer_is_there_or_not_by_the_frames_own_instant_not_the_shutters() {
    let (mut ws, board, names) = stage();
    motion(&mut ws, board, json!([
        { "op": "layer_update", "nodes": ["@ball"], "has_motion_blur": true },
        { "op": "composition_update", "has_motion_blur": true, "shutter_angle": 720, "shutter_phase": 0 },
        { "op": "layer_timing_update", "nodes": ["@ball"], "out_ms": 500 }
    ])).unwrap();
    let doc = doc(&ws, board);
    let composition = composition(&ws, board);
    let mut posed = PosedBoard::default();
    // Frame at 490 ms: the shutter reaches past the out point, but the layer is still shown for the frame.
    posed.pose_sampled_at(doc, 0, composition, 490.0, 40.0);
    assert!(!posed.doc.item(names["ball"]).unwrap().is_hidden);
    posed.pose_sampled_at(doc, 0, composition, 510.0, -40.0);
    assert!(posed.doc.item(names["ball"]).unwrap().is_hidden, "past the out point it stays gone");
}

#[test]
fn a_queue_items_choice_replaces_the_composition_switch_in_the_renders_copy_only() {
    let (mut ws, board, _) = stage();
    motion(&mut ws, board, json!([
        { "op": "composition_update", "has_motion_blur": true },
        { "op": "render_queue_add", "composition": "@stage" }
    ])).unwrap();
    let item_id = doc(&ws, board).timeline.render_queue[0].id;
    assert_eq!(doc(&ws, board).timeline.render_queue[0].has_motion_blur, None, "a new item follows the composition");
    motion(&mut ws, board, json!([{ "op": "render_queue_update", "id": item_id, "has_motion_blur": false }])).unwrap();
    let item = doc(&ws, board).timeline.render_queue[0].clone();
    assert_eq!(item.has_motion_blur, Some(false));
    let mut copy = doc(&ws, board).clone();
    item.apply_motion_blur_choice(&mut copy);
    assert!(!copy.timeline.compositions[0].motion_blur.is_on, "the render's copy is sharp");
    assert!(composition(&ws, board).motion_blur.is_on, "the board keeps its switch");
    motion(&mut ws, board, json!([{ "op": "render_queue_update", "id": item_id, "has_motion_blur": null }])).unwrap();
    assert_eq!(doc(&ws, board).timeline.render_queue[0].has_motion_blur, None, "null follows the composition again");
}

#[test]
fn a_lottie_export_says_it_leaves_motion_blur_out() {
    let (mut ws, board, _) = stage();
    motion(&mut ws, board, json!([
        { "op": "layer_update", "nodes": ["@ball"], "has_motion_blur": true },
        { "op": "composition_update", "has_motion_blur": true }
    ])).unwrap();
    let doc = doc(&ws, board);
    let notes = super::output::compatibility(doc, composition(&ws, board), ExportFormat::Lottie);
    assert!(notes.iter().any(|note| note.topic == NoteTopic::MotionBlurLeftOut));
    let video = super::output::compatibility(doc, composition(&ws, board), ExportFormat::Mp4);
    assert!(video.iter().all(|note| note.topic != NoteTopic::MotionBlurLeftOut));
}

use super::*;
use crate::author::{Author, Stamp};
use crate::command::{self, Command};
use crate::design_tree::{DesignApply, DesignCommand};
use crate::motion::evaluate::frame_at;
use crate::motion::{MotionApply, MotionCommand};
use crate::workspace::{BoardId, Workspace};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn stamp() -> Stamp {
    Stamp { by: Author::User, at_ms: 0 }
}

/// A 400 × 300 screen with no fill: a card (a clipping frame with a rounded corner) holding a dot and a label,
/// and a free rectangle.
fn board() -> (Workspace, BoardId, BTreeMap<String, Id>) {
    let mut ws = Workspace::default();
    let board = ws.add_project("Lottie");
    let ops = json!([{ "op": "insert", "node": { "type": "frame", "key": "screen", "name": "Screen", "width": 400,
        "height": 300, "fill": "none", "children": [
            { "type": "frame", "key": "card", "name": "Card", "x": 40, "y": 40, "width": 200, "height": 120,
              "fill": "#FFFFFF", "radius": 12, "children": [
                { "type": "ellipse", "key": "dot", "name": "Dot", "x": 10, "y": 10, "width": 20, "height": 20,
                  "fill": "#2563EB" },
                { "type": "text", "key": "label", "name": "Label", "x": 40, "y": 10, "text": "Customers",
                  "font_size": 14 }] },
            { "type": "rect", "key": "bar", "name": "Bar", "x": 40, "y": 200, "width": 300, "height": 20,
              "fill": "#10B981", "radius": 4 }] } }]);
    let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).unwrap();
    let outcome = command::apply(&mut ws, &Command::Design(DesignCommand::Apply(apply)), &stamp()).unwrap();
    (ws, board, outcome.names)
}

fn animate(ws: &mut Workspace, board: BoardId, ops: Value) {
    let apply: MotionApply = serde_json::from_value(json!({ "board": board, "ops": ops })).unwrap();
    command::apply(ws, &Command::Motion(MotionCommand::Apply(apply)), &stamp()).unwrap();
}

/// The card fades and rises in with a custom curve that overshoots; the bar slides in from the left.
fn entrance() -> Value {
    json!([
        { "op": "composition_create", "frame": "@screen", "duration_ms": 1000, "fps": 10 },
        { "op": "animate", "nodes": ["@card"], "style": ["fade_in", "slide_in"], "side": "bottom", "distance": 30,
          "duration_ms": 600, "easing": [0.3, 1.6, 0.6, 1.0] },
        { "op": "keys_set", "nodes": ["@bar"], "property": "x", "keys": [
            { "time_ms": 200, "value": -40, "easing": "ease_out" }, { "time_ms": 700, "value": 0 }] }
    ])
}

/// A tiny stand-in PNG for every picture, counting the calls.
fn export_with_counter(doc: &Document, frame: Id) -> (LottieExport, usize) {
    let mut drawn = 0;
    let mut draw = |_: &ItemPicture| {
        drawn += 1;
        Ok(b"PNG".to_vec())
    };
    let export = export(doc, frame, &|_| None, &mut draw).unwrap();
    (export, drawn)
}

fn json_of(export: &LottieExport) -> Value {
    serde_json::from_str(&export.json).unwrap()
}

/// Every layer, in the file and in precompositions, by name.
fn layers_by_name(file: &Value) -> BTreeMap<String, Value> {
    let mut found = BTreeMap::new();
    let lists = std::iter::once(&file["layers"])
        .chain(file["assets"].as_array().unwrap().iter().filter_map(|asset| asset.get("layers")));
    for list in lists {
        for layer in list.as_array().unwrap() {
            found.insert(layer["nm"].as_str().unwrap().to_owned(), layer.clone());
        }
    }
    found
}

/// A two-number property's value at `frame`: a still value, or the key at or before it moved linearly to the next.
fn value_at(property: &Value, frame: f64) -> Vec<f64> {
    let numbers = |value: &Value| value.as_array().unwrap().iter().map(|n| n.as_f64().unwrap()).collect::<Vec<_>>();
    if property["a"] == 0 {
        return numbers(&property["k"]);
    }
    let keys = property["k"].as_array().unwrap();
    let after = keys.iter().position(|key| key["t"].as_f64().unwrap() > frame).unwrap_or(keys.len());
    if after == 0 || after == keys.len() {
        return numbers(&keys[after.saturating_sub(1).min(keys.len() - 1)]["s"]);
    }
    let (from, to) = (&keys[after - 1], &keys[after]);
    let (start, end) = (from["t"].as_f64().unwrap(), to["t"].as_f64().unwrap());
    let progress = if from["h"] == 1 { 0.0 } else { (frame - start) / (end - start) };
    numbers(&from["s"]).iter().zip(numbers(&to["s"])).map(|(a, b)| a + (b - a) * progress).collect()
}

#[test]
fn the_file_has_the_lottie_basics_and_no_background_layer_when_the_composition_is_transparent() {
    let (mut ws, board, names) = board();
    animate(&mut ws, board, entrance());
    let (export, _) = export_with_counter(&ws.board(board).unwrap().doc, names["screen"]);
    let file = json_of(&export);
    assert_eq!((file["v"].as_str(), file["fr"].as_f64(), file["ip"].as_f64()), (Some("5.7.0"), Some(10.0), Some(0.0)));
    assert_eq!((file["op"].as_f64(), file["w"].as_u64(), file["h"].as_u64()), (Some(10.0), Some(400), Some(300)));
    let names: Vec<&str> =
        file["layers"].as_array().unwrap().iter().map(|layer| layer["nm"].as_str().unwrap()).collect();
    assert!(!names.contains(&"Background"), "{names:?}");
    assert_eq!(names.last(), Some(&"Screen"), "the frame is the bottom layer: {names:?}");
}

#[test]
fn a_background_colour_is_a_solid_under_everything() {
    let (mut ws, board, names) = board();
    animate(&mut ws, board, entrance());
    animate(&mut ws, board, json!([{ "op": "composition_update", "background": "#101010" }]));
    let (export, _) = export_with_counter(&ws.board(board).unwrap().doc, names["screen"]);
    let file = json_of(&export);
    let bottom = file["layers"].as_array().unwrap().last().unwrap().clone();
    assert_eq!((bottom["ty"].as_u64(), bottom["sc"].as_str()), (Some(1), Some("#101010")));
}

#[test]
fn every_frame_of_the_file_shows_what_the_evaluator_shows_whatever_the_easing() {
    let (mut ws, board, names) = board();
    animate(&mut ws, board, entrance());
    let doc = &ws.board(board).unwrap().doc;
    let (export, _) = export_with_counter(doc, names["screen"]);
    let layers = layers_by_name(&json_of(&export));
    let screen = doc.item(names["screen"]).unwrap().transform.aabb().min;
    for frame in 0..=10 {
        let posed = frame_at(doc, names["screen"], frame as f32 * 100.0).unwrap();
        for (name, id) in [("Bar", names["bar"]), ("Card", names["card"]), ("Dot", names["dot"])] {
            let expected = posed.item(id).unwrap().transform.pos - screen;
            let got = value_at(&layers[name]["ks"]["p"], f64::from(frame));
            let error = (got[0] - f64::from(expected.x)).abs().max((got[1] - f64::from(expected.y)).abs());
            assert!(error < 0.01, "{name} at frame {frame}: {got:?} vs {expected:?}");
        }
    }
}

#[test]
fn moves_on_a_straight_line_and_holds_keep_only_their_ends() {
    let (mut ws, board, names) = board();
    animate(&mut ws, board, json!([
        { "op": "composition_create", "frame": "@screen", "duration_ms": 1000, "fps": 10 },
        { "op": "keys_set", "nodes": ["@bar"], "property": "x", "keys": [
            { "time_ms": 200, "value": -40, "easing": "linear" }, { "time_ms": 700, "value": 0 }] }]));
    let (export, _) = export_with_counter(&ws.board(board).unwrap().doc, names["screen"]);
    let layers = layers_by_name(&json_of(&export));
    let keys = layers["Bar"]["ks"]["p"]["k"].as_array().unwrap();
    let times: Vec<f64> = keys.iter().map(|key| key["t"].as_f64().unwrap()).collect();
    assert_eq!(times, vec![0.0, 2.0, 7.0, 10.0]);
    assert_eq!(layers["Dot"]["ks"]["p"]["a"], 0, "a node that doesn't move is still");
}

#[test]
fn a_fading_frame_is_a_precomposition_so_its_content_fades_as_one() {
    let (mut ws, board, names) = board();
    animate(&mut ws, board, entrance());
    let (export, _) = export_with_counter(&ws.board(board).unwrap().doc, names["screen"]);
    let file = json_of(&export);
    let card = file["layers"].as_array().unwrap().iter().find(|layer| layer["nm"] == "Card").unwrap();
    assert_eq!(card["ty"], 0, "the card's layer in the file is a precomposition");
    assert_eq!(card["ks"]["o"]["a"], 1, "and it carries the fade");
    let assets = file["assets"].as_array().unwrap();
    let inside = &assets.iter().find(|asset| asset["id"] == card["refId"]).unwrap()["layers"];
    let inside: BTreeMap<String, Value> = inside
        .as_array()
        .unwrap()
        .iter()
        .map(|layer| (layer["nm"].as_str().unwrap().to_owned(), layer.clone()))
        .collect();
    assert_eq!(inside["Dot"]["ks"]["o"]["k"], 100.0, "what is inside doesn't fade on its own");
    assert_eq!(inside["Card"]["ty"], 4, "the card's own box is drawn inside");
}

#[test]
fn a_clipping_frame_masks_the_layers_inside_and_the_file_box_needs_no_mask() {
    let (mut ws, board, names) = board();
    animate(&mut ws, board, entrance());
    let (export, _) = export_with_counter(&ws.board(board).unwrap().doc, names["screen"]);
    let layers = layers_by_name(&json_of(&export));
    let dot = &layers["Dot"];
    assert_eq!(dot["hasMask"], true);
    let masks = dot["masksProperties"].as_array().unwrap();
    assert_eq!(masks.len(), 1, "the card's clip, not the screen's: {masks:?}");
    assert_eq!(masks[0]["pt"]["a"], 0, "the dot moves with its card, so the clip is still in its space");
    assert_eq!(masks[0]["pt"]["k"]["v"].as_array().unwrap().len(), 8, "the card's rounded corners");
    assert_eq!(masks[0]["x"]["k"], 0.0, "lottie-web builds no layer whose mask lacks its expansion");
    assert!(layers["Bar"].get("hasMask").is_none());
}

#[test]
fn a_text_is_a_picture_drawn_once_and_shapes_stay_vectors() {
    let (mut ws, board, names) = board();
    animate(&mut ws, board, entrance());
    let (export, drawn) = export_with_counter(&ws.board(board).unwrap().doc, names["screen"]);
    let file = json_of(&export);
    let layers = layers_by_name(&file);
    assert_eq!((drawn, export.picture_count), (1, 1));
    assert_eq!(layers["Label"]["ty"], 2);
    let assets = file["assets"].as_array().unwrap();
    let image = assets.iter().find(|asset| asset["id"] == layers["Label"]["refId"]).unwrap();
    assert!(image["p"].as_str().unwrap().starts_with("data:image/png;base64,"));
    assert_eq!(layers["Bar"]["shapes"][0]["it"][0]["ty"], "rc");
    assert_eq!(layers["Dot"]["shapes"][0]["it"][0]["ty"], "el");
    let topics: Vec<NoteTopic> = export.notes.iter().map(|note| note.topic).collect();
    assert_eq!(topics, vec![NoteTopic::TextAsPicture]);
}

#[test]
fn check_says_before_the_export_what_the_export_says_after() {
    let (mut ws, board, names) = board();
    animate(&mut ws, board, entrance());
    animate(&mut ws, board, json!([{ "op": "composition_update", "repeat": "once" }]));
    let doc = &ws.board(board).unwrap().doc;
    let (export, _) = export_with_counter(doc, names["screen"]);
    let composition = doc.timeline.composition(names["screen"]).unwrap();
    assert_eq!(check(doc, composition), export.notes);
    assert!(export.notes.iter().any(|note| note.topic == NoteTopic::PlaysOnce));
}

#[test]
fn a_picture_that_cant_be_drawn_is_left_out_and_said() {
    let (mut ws, board, names) = board();
    animate(&mut ws, board, entrance());
    let mut refuse = |_: &ItemPicture| Err("no fonts".to_owned());
    let export = export(&ws.board(board).unwrap().doc, names["screen"], &|_| None, &mut refuse).unwrap();
    let left_out = export.notes.iter().find(|note| note.topic == NoteTopic::LeftOut).unwrap();
    assert_eq!((left_out.count, left_out.items.clone()), (1, vec![names["label"]]));
    assert!(!layers_by_name(&json_of(&export)).contains_key("Label"));
}

#[test]
fn a_frame_without_a_composition_is_refused() {
    let (ws, board, names) = board();
    let mut draw = |_: &ItemPicture| Ok(Vec::new());
    let error = export(&ws.board(board).unwrap().doc, names["screen"], &|_| None, &mut draw).unwrap_err();
    assert!(error.0.contains("no composition"), "{}", error.0);
}

#[test]
fn a_range_starts_the_file_at_its_start_and_carries_the_markers_inside_it() {
    let (mut ws, board, names) = board();
    animate(&mut ws, board, entrance());
    animate(&mut ws, board, json!([
        { "op": "marker_add", "name": "Intro end", "time_ms": 300 },
        { "op": "marker_add", "name": "Loop", "time_ms": 400, "duration_ms": 300 },
        { "op": "marker_add", "name": "Too late", "time_ms": 900 }
    ]));
    let doc = &ws.board(board).unwrap().doc;
    let span = TimeSpan { start_ms: 300.0, end_ms: 800.0 };
    let mut draw = |_: &ItemPicture| Ok(b"PNG".to_vec());
    let export = export_range(doc, names["screen"], Some(span), &|_| None, &mut draw).unwrap();
    let file = json_of(&export);
    assert_eq!((file["ip"].as_f64(), file["op"].as_f64()), (Some(0.0), Some(5.0)), "0.5 s at 10 fps");
    assert_eq!(export.frame_count, 5);
    let markers: Vec<(String, f64, f64)> = file["markers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|marker| {
            let name = marker["cm"].as_str().unwrap().to_owned();
            (name, marker["tm"].as_f64().unwrap(), marker["dr"].as_f64().unwrap())
        })
        .collect();
    assert_eq!(markers, vec![("Intro end".into(), 0.0, 0.0), ("Loop".into(), 1.0, 3.0)]);
    // Frame 2 of the file is composition time 500 ms.
    let layers = layers_by_name(&file);
    let posed = frame_at(doc, names["screen"], 500.0).unwrap();
    let screen = doc.item(names["screen"]).unwrap().transform.aabb().min;
    let card = posed.item(names["card"]).unwrap().transform.pos - screen;
    let got = value_at(&layers["Card"]["ks"]["p"], 2.0);
    assert!((got[1] - f64::from(card.y)).abs() < 0.01, "{got:?} vs {card:?}");
}

#[test]
fn a_track_matte_becomes_a_td_layer_right_above_its_tt_layer_and_the_source_is_not_drawn_twice() {
    let (mut ws, board, names) = board();
    animate(&mut ws, board, json!([
        { "op": "composition_create", "frame": "@screen", "duration_ms": 1000, "fps": 10 },
        { "op": "keys_set", "nodes": ["@bar"], "property": "x", "keys": [
            { "time_ms": 0, "value": -300 }, { "time_ms": 1000, "value": 0 }] },
        { "op": "layer_update", "nodes": ["@card"], "matte": { "source": "@bar", "mode": "alpha_inverted" } }]));
    let doc = &ws.board(board).unwrap().doc;
    let (export, _) = export_with_counter(doc, names["screen"]);
    let file: Value = serde_json::from_str(&export.json).unwrap();
    let layers = file["layers"].as_array().unwrap();
    let matted = layers.iter().position(|layer| layer["tt"] == 2).expect("the card's precomposition is matted");
    assert_eq!(layers[matted]["nm"], "Card");
    assert_eq!(layers[matted - 1]["td"], 1, "the matte is the layer right above");
    assert_eq!(layers[matted - 1]["nm"], "Bar");
    let bars = layers.iter().filter(|layer| layer["nm"] == "Bar").count();
    assert_eq!(bars, 1, "the source only mattes");
    assert!(export.notes.iter().all(|note| note.topic != NoteTopic::MatteLeftOut));
}

#[test]
fn a_matte_whose_source_holds_layers_is_left_out_with_a_note() {
    let (mut ws, board, names) = board();
    animate(&mut ws, board, json!([
        { "op": "composition_create", "frame": "@screen", "duration_ms": 1000, "fps": 10 },
        { "op": "layer_update", "nodes": ["@bar"], "matte": { "source": "@card" } }]));
    let doc = &ws.board(board).unwrap().doc;
    let (export, _) = export_with_counter(doc, names["screen"]);
    let note = export.notes.iter().find(|note| note.topic == NoteTopic::MatteLeftOut).unwrap();
    assert_eq!(note.items, vec![names["bar"]]);
}

#[test]
fn a_heading_that_crosses_half_a_turn_keeps_turning_the_short_way_in_the_file() {
    let (mut ws, board, names) = board();
    // The bar flies a loop to the left, so its heading passes ±180°.
    animate(&mut ws, board, json!([
        { "op": "composition_create", "frame": "@screen", "duration_ms": 1000, "fps": 10 },
        { "op": "keys_set", "nodes": ["@bar"], "property": "x", "keys": [
            { "time_ms": 0, "value": 0 }, { "time_ms": 1000, "value": 0 }] },
        { "op": "keys_set", "nodes": ["@bar"], "property": "y", "keys": [
            { "time_ms": 0, "value": 0 }, { "time_ms": 1000, "value": -60 }] },
        { "op": "motion_path_set", "nodes": ["@bar"], "points": [
            { "time_ms": 0, "path_out": [-200, 0] }, { "time_ms": 1000, "path_in": [200, 0] }] },
        { "op": "layer_update", "nodes": ["@bar"], "orient_along_path": true }]));
    let doc = &ws.board(board).unwrap().doc;
    let (export, _) = export_with_counter(doc, names["screen"]);
    let file: Value = serde_json::from_str(&export.json).unwrap();
    let bar = file["layers"].as_array().unwrap().iter().find(|layer| layer["nm"] == "Bar").unwrap();
    let keys = bar["ks"]["r"]["k"].as_array().unwrap();
    let values: Vec<f64> = keys.iter().map(|key| key["s"][0].as_f64().unwrap()).collect();
    assert!(values.windows(2).all(|pair| (pair[1] - pair[0]).abs() < 180.0), "{values:?}");
}

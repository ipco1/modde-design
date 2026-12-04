//! Keys and styles (MO9.5, MO10.7, MO10.5.2, MO15): removing keys keeps a value, reversing keys, and the styles
//! rotate, bounce and blur with where they start.

use super::composition::Property;
use super::easing::{Easing, EasingPreset, Interpolation};
use super::evaluate::{frame_at, pose_at};
use super::tests::{doc, motion, screen};
use crate::model::Id;
use crate::workspace::{BoardId, Workspace};
use serde_json::json;

fn keys_of(ws: &Workspace, board: BoardId, frame: Id, node: Id, property: Property) -> Vec<(f32, f32)> {
    let composition = doc(ws, board).timeline.composition(frame).unwrap();
    let Some(track) = composition.layer(node).and_then(|layer| layer.track(property)) else { return Vec::new() };
    let number = |key: &super::composition::Key| match key.value {
        super::composition::KeyValue::Number(number) => number,
        super::composition::KeyValue::Color(_) => f32::NAN,
    };
    track.keys.iter().map(|key| (key.time_ms, number(key))).collect()
}

fn rotation_degrees(ws: &Workspace, board: BoardId, node: Id) -> f32 {
    doc(ws, board).item(node).unwrap().transform.rotation.to_degrees()
}

/// The screen with a rotation animation on the sidebar: 0° at 0 ms, 30° at 500 ms.
fn turning_sidebar() -> (Workspace, BoardId, std::collections::BTreeMap<String, Id>) {
    let (mut ws, board, names) = screen();
    let ops = json!([
        { "op": "composition_create", "frame": "@screen", "fps": 30 },
        { "op": "keys_set", "nodes": ["@sidebar"], "property": "rotation",
          "keys": [{ "time_ms": 0, "value": 0 }, { "time_ms": 500, "value": 30 }] }
    ]);
    motion(&mut ws, board, ops).unwrap();
    (ws, board, names)
}

#[test]
fn removing_every_key_keeps_the_last_keys_value_in_the_design() {
    let (mut ws, board, names) = turning_sidebar();
    let logo_before = doc(&ws, board).item(names["logo"]).unwrap().transform.pos;
    motion(&mut ws, board, json!([{ "op": "keys_remove", "nodes": ["@sidebar"] }])).unwrap();
    assert!((rotation_degrees(&ws, board, names["sidebar"]) - 30.0).abs() < 0.01);
    let composition = doc(&ws, board).timeline.composition(names["screen"]).unwrap();
    assert!(composition.layer(names["sidebar"]).is_none(), "the track is gone");
    let logo = doc(&ws, board).item(names["logo"]).unwrap();
    assert!((logo.transform.rotation.to_degrees() - 30.0).abs() < 0.01, "what is inside turns with it");
    assert_ne!(logo.transform.pos, logo_before, "and swings around the sidebar's centre");
}

#[test]
fn keep_value_at_ms_keeps_the_value_at_that_instant_instead() {
    let (mut ws, board, names) = turning_sidebar();
    let remove = json!([{ "op": "keys_remove", "nodes": ["@sidebar"], "keep_value_at_ms": 250 }]);
    motion(&mut ws, board, remove).unwrap();
    assert!((rotation_degrees(&ws, board, names["sidebar"]) - 15.0).abs() < 0.01, "halfway at 250 ms");
}

#[test]
fn removing_some_keys_changes_nothing_in_the_design() {
    let (mut ws, board, names) = turning_sidebar();
    let remove = json!([{ "op": "keys_remove", "nodes": ["@sidebar"], "end_ms": 100 }]);
    motion(&mut ws, board, remove).unwrap();
    assert_eq!(rotation_degrees(&ws, board, names["sidebar"]), 0.0);
    assert_eq!(keys_of(&ws, board, names["screen"], names["sidebar"], Property::Rotation), [(500.0, 30.0)]);
}

#[test]
fn removing_the_animation_of_one_property_leaves_the_others_animated() {
    let (mut ws, board, names) = turning_sidebar();
    let more = json!([{ "op": "keys_set", "nodes": ["@sidebar"], "property": "opacity",
        "keys": [{ "time_ms": 0, "value": 0.5 }, { "time_ms": 500, "value": 1 }] }]);
    motion(&mut ws, board, more).unwrap();
    let remove = json!([{ "op": "keys_remove", "nodes": ["@sidebar"], "property": "opacity", "keep_value_at_ms": 0 }]);
    motion(&mut ws, board, remove).unwrap();
    assert_eq!(doc(&ws, board).item(names["sidebar"]).unwrap().transform.opacity, 0.5);
    assert!(keys_of(&ws, board, names["screen"], names["sidebar"], Property::Opacity).is_empty());
    assert_eq!(keys_of(&ws, board, names["screen"], names["sidebar"], Property::Rotation).len(), 2);
}

#[test]
fn a_kept_scale_scales_what_is_inside_the_node() {
    let (mut ws, board, names) = screen();
    let ops = json!([
        { "op": "composition_create", "frame": "@screen" },
        { "op": "keys_set", "nodes": ["@sidebar"], "property": "scale",
          "keys": [{ "time_ms": 0, "value": 1 }, { "time_ms": 400, "value": 2 }] },
        { "op": "keys_remove", "nodes": ["@sidebar"] }
    ]);
    let before = doc(&ws, board).item(names["logo"]).unwrap().transform.scale;
    motion(&mut ws, board, ops).unwrap();
    let after = doc(&ws, board).item(names["logo"]).unwrap().transform.scale;
    assert_eq!(after, before * 2.0);
}

#[test]
fn keys_reverse_mirrors_times_and_swaps_the_easing_sides() {
    let (mut ws, board, names) = screen();
    let ops = json!([
        { "op": "composition_create", "frame": "@screen", "fps": 30 },
        { "op": "keys_set", "nodes": ["@sidebar"], "property": "x", "keys": [
            { "time_ms": 100, "value": 0, "easing": [0.1, 0.2, 0.3, 0.4] },
            { "time_ms": 300, "value": 40 }, { "time_ms": 700, "value": 90 }] },
        { "op": "keys_reverse", "nodes": ["@sidebar"] }
    ]);
    motion(&mut ws, board, ops).unwrap();
    let keys = keys_of(&ws, board, names["screen"], names["sidebar"], Property::X);
    assert_eq!(keys, [(100.0, 90.0), (500.0, 40.0), (700.0, 0.0)]);
    let composition = doc(&ws, board).timeline.composition(names["screen"]).unwrap();
    let track = composition.layer(names["sidebar"]).unwrap().track(Property::X).unwrap();
    // The 0 → 40 segment's curve [0.1, 0.2, 0.3, 0.4] now runs 40 → 0 as its mirror image.
    assert_eq!(track.keys[1].ease_out, Interpolation::Bezier([1.0 - 0.3, 1.0 - 0.4]));
    assert_eq!(track.keys[2].ease_in, Interpolation::Bezier([1.0 - 0.1, 1.0 - 0.2]));
    let reversed = Easing::of_sides(track.keys[1].ease_out, track.keys[2].ease_in);
    assert_eq!(reversed, Easing::Curve([1.0 - 0.3, 1.0 - 0.4, 1.0 - 0.1, 1.0 - 0.2]));
}

#[test]
fn reversing_twice_gives_the_keys_back() {
    let (mut ws, board, _) = screen();
    let ops = json!([
        { "op": "composition_create", "frame": "@screen" },
        { "op": "keys_set", "nodes": ["@sidebar"], "property": "y", "keys": [
            { "time_ms": 0, "value": 0, "easing": "ease_out" }, { "time_ms": 250, "value": 12 },
            { "time_ms": 900, "value": 30 }] }
    ]);
    motion(&mut ws, board, ops).unwrap();
    let before = doc(&ws, board).timeline.clone();
    let reverse = json!([{ "op": "keys_reverse", "nodes": ["@sidebar"] }]);
    motion(&mut ws, board, reverse.clone()).unwrap();
    assert_ne!(doc(&ws, board).timeline, before);
    motion(&mut ws, board, reverse).unwrap();
    assert_eq!(doc(&ws, board).timeline, before);
}

#[test]
fn keys_reverse_refuses_keys_at_one_instant_and_no_keys() {
    let (mut ws, board, _) = turning_sidebar();
    let one = json!([{ "op": "keys_reverse", "nodes": ["@sidebar"], "start_ms": 0, "end_ms": 0 }]);
    assert!(motion(&mut ws, board, one).unwrap_err().contains("one instant"));
    let none = json!([{ "op": "keys_reverse", "nodes": ["@sidebar"], "property": "x" }]);
    assert!(motion(&mut ws, board, none).unwrap_err().contains("no keys"));
}

#[test]
fn a_bezier_handle_outside_the_unit_square_is_refused() {
    let (mut ws, board, _) = turning_sidebar();
    for handle in [json!([1.5, 0.5]), json!([-0.1, 0.5]), json!([0.5, 40])] {
        let set = json!([{ "op": "keys_interpolation_set", "nodes": ["@sidebar"], "ease_out": { "bezier": handle } }]);
        assert!(motion(&mut ws, board, set).unwrap_err().contains("bezier handle"), "{handle}");
    }
    let fine = json!([{ "op": "keys_interpolation_set", "nodes": ["@sidebar"], "ease_out": { "bezier": [0.4, 1.4] } }]);
    motion(&mut ws, board, fine).unwrap();
}

#[test]
fn rotate_bounce_and_blur_styles_end_as_designed() {
    let (mut ws, board, names) = screen();
    let ops = json!([
        { "op": "composition_create", "frame": "@screen", "fps": 30 },
        { "op": "animate", "nodes": ["@sidebar"], "style": ["rotate_in", "blur_in"], "angle": 45, "blur": 8,
          "duration_ms": 400 },
        { "op": "animate", "nodes": ["Summary/*"], "style": "bounce_in", "duration_ms": 500 }
    ]);
    motion(&mut ws, board, ops).unwrap();
    let screen_id = names["screen"];
    assert_eq!(keys_of(&ws, board, screen_id, names["sidebar"], Property::Rotation), [(0.0, -45.0), (400.0, 0.0)]);
    assert_eq!(keys_of(&ws, board, screen_id, names["sidebar"], Property::Blur), [(0.0, 8.0), (400.0, 0.0)]);
    let composition = doc(&ws, board).timeline.composition(screen_id).unwrap();
    let card = composition.layers[1].node;
    for axis in [Property::ScaleX, Property::ScaleY] {
        assert_eq!(keys_of(&ws, board, screen_id, card, axis), [(0.0, 0.5), (500.0, 1.0)], "{axis:?}");
    }
    assert!(composition.layer(card).unwrap().track(Property::Scale).is_none(), "no track holds the proportional scale");
    let scale = composition.layer(card).unwrap().track(Property::ScaleX).unwrap();
    assert_eq!(Easing::of_sides(scale.keys[0].ease_out, scale.keys[1].ease_in), Easing::Preset(EasingPreset::SpringBouncy));
    assert!(pose_at(doc(&ws, board), composition, 1_000.0).is_at_rest(), "the last frame is the design");
}

#[test]
fn a_blur_style_blurs_the_posed_node_by_the_keys_value() {
    let (mut ws, board, names) = screen();
    let ops = json!([
        { "op": "composition_create", "frame": "@screen" },
        { "op": "animate", "nodes": ["@sidebar"], "style": "blur_in", "blur": 10, "duration_ms": 500,
          "easing": "linear" }
    ]);
    motion(&mut ws, board, ops).unwrap();
    let radius_at = |time_ms: f32| {
        let posed = frame_at(doc(&ws, board), names["screen"], time_ms).unwrap();
        let paint = posed.item(names["sidebar"]).unwrap().paint.clone().unwrap_or_default();
        paint.effects.iter().find_map(|effect| match effect.kind {
            crate::paint::EffectKind::LayerBlur { radius } => Some(radius),
            _ => None,
        })
    };
    assert_eq!(radius_at(0.0), Some(10.0));
    assert_eq!(radius_at(250.0), Some(5.0));
    assert_eq!(radius_at(500.0), None, "sharp again: no effect added");
    assert!(doc(&ws, board).item(names["sidebar"]).unwrap().paint.is_none(), "the design is untouched");
}

#[test]
fn a_style_can_start_at_the_layers_in_point_or_end_at_its_out_point() {
    let (mut ws, board, names) = screen();
    let ops = json!([
        { "op": "composition_create", "frame": "@screen", "duration_ms": 3000 },
        { "op": "layer_timing_update", "nodes": ["@sidebar"], "in_ms": 600, "out_ms": 2400 },
        { "op": "animate", "nodes": ["@sidebar"], "style": "fade_in", "duration_ms": 300, "anchor": "in_point" },
        { "op": "animate", "nodes": ["@sidebar"], "style": "fade_out", "duration_ms": 300, "anchor": "out_point" }
    ]);
    motion(&mut ws, board, ops).unwrap();
    let keys = keys_of(&ws, board, names["screen"], names["sidebar"], Property::Opacity);
    assert_eq!(keys, [(600.0, 0.0), (900.0, 1.0), (2100.0, 1.0), (2400.0, 0.0)]);
}

#[test]
fn a_chained_style_starts_where_the_nodes_keys_end() {
    let (mut ws, board, names) = screen();
    let ops = json!([
        { "op": "composition_create", "frame": "@screen", "duration_ms": 3000 },
        { "op": "animate", "nodes": ["@sidebar"], "style": "fade_in", "duration_ms": 400 },
        { "op": "animate", "nodes": ["@sidebar"], "style": "rotate_in", "angle": 20, "duration_ms": 300,
          "chain": true },
        { "op": "animate", "nodes": ["@logo"], "style": "scale_in", "duration_ms": 200, "start_ms": 700, "chain": true }
    ]);
    motion(&mut ws, board, ops).unwrap();
    let screen_id = names["screen"];
    assert_eq!(keys_of(&ws, board, screen_id, names["sidebar"], Property::Rotation), [(400.0, -20.0), (700.0, 0.0)]);
    assert_eq!(keys_of(&ws, board, screen_id, names["logo"], Property::ScaleX)[0].0, 700.0, "no keys yet: start_ms");
}

#[test]
fn bad_style_numbers_are_refused() {
    let (mut ws, board, _) = screen();
    motion(&mut ws, board, json!([{ "op": "composition_create", "frame": "@screen" }])).unwrap();
    for (field, value) in [("angle", json!(1e9)), ("blur", json!(-3)), ("blur", json!(9999))] {
        let style = if field == "angle" { "rotate_in" } else { "blur_in" };
        let mut op = json!({ "op": "animate", "nodes": ["@sidebar"], "style": style });
        op[field] = value;
        assert!(motion(&mut ws, board, json!([op])).is_err(), "{field}");
    }
}

#[test]
fn keys_reverse_around_a_shared_time_reverses_separate_picks_as_one_selection() {
    let (mut ws, board, names) = screen();
    let ops = json!([
        { "op": "composition_create", "frame": "@screen" },
        { "op": "keys_set", "nodes": ["@sidebar"], "property": "x", "keys": [
            { "time_ms": 0, "value": 0 }, { "time_ms": 400, "value": 40 }] },
        { "op": "keys_set", "nodes": ["@sidebar"], "property": "y", "keys": [
            { "time_ms": 100, "value": 0 }, { "time_ms": 300, "value": 20 }] },
        { "op": "keys_reverse", "nodes": ["@sidebar"], "property": "x", "around_ms": 200 },
        { "op": "keys_reverse", "nodes": ["@sidebar"], "property": "y", "around_ms": 200 }
    ]);
    motion(&mut ws, board, ops).unwrap();
    let screen_id = names["screen"];
    assert_eq!(keys_of(&ws, board, screen_id, names["sidebar"], Property::X), [(0.0, 40.0), (400.0, 0.0)]);
    assert_eq!(keys_of(&ws, board, screen_id, names["sidebar"], Property::Y), [(100.0, 20.0), (300.0, 0.0)]);
}

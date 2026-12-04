//! Position, scale and anchor as unified or separated rows (MO9.4): a layer remembers which pairs it separated, and
//! the keys of both axes are untouched by joining or splitting.

use super::composition::{DimensionPair, Property, TimeLayer};
use super::read::{self, TimelineRead};
use super::tests::{doc, motion, screen};
use serde_json::json;

#[test]
fn a_pair_is_found_from_either_of_its_properties() {
    assert_eq!(DimensionPair::of(Property::X), Some(DimensionPair::Position));
    assert_eq!(DimensionPair::of(Property::Y), Some(DimensionPair::Position));
    assert_eq!(DimensionPair::of(Property::ScaleY), Some(DimensionPair::Scale));
    assert_eq!(DimensionPair::of(Property::AnchorX), Some(DimensionPair::Anchor));
    assert_eq!(DimensionPair::of(Property::Scale), None, "the proportional scale has no pair");
    assert_eq!(DimensionPair::of(Property::Rotation), None);
    for pair in DimensionPair::ALL {
        assert!(pair.properties().iter().all(|property| DimensionPair::of(*property) == Some(pair)));
    }
}

#[test]
fn layers_are_unified_until_layer_update_separates_a_pair_and_the_keys_stay_as_they_are() {
    let (mut ws, board, names) = screen();
    motion(&mut ws, board, json!([
        { "op": "composition_create", "frame": "@screen", "duration_ms": 1000 },
        { "op": "keys_set", "nodes": ["@sidebar"], "property": "x", "keys": [
            { "time_ms": 0, "value": 0 }, { "time_ms": 1000, "value": 100 }] },
        { "op": "keys_set", "nodes": ["@sidebar"], "property": "y", "keys": [{ "time_ms": 400, "value": 20 }] }]))
    .unwrap();
    let layer = |ws: &crate::workspace::Workspace| -> TimeLayer {
        doc(ws, board).timeline.compositions[0].layer(names["sidebar"]).unwrap().clone()
    };
    let before = layer(&ws);
    assert!(before.separated.is_empty(), "a layer opens unified");
    assert!(!before.is_separated(DimensionPair::Position));

    motion(&mut ws, board, json!([{ "op": "layer_update", "nodes": ["@sidebar"],
        "separated_dimensions": ["position", "scale", "position"] }]))
    .unwrap();
    let separated = layer(&ws);
    assert_eq!(separated.separated, vec![DimensionPair::Position, DimensionPair::Scale], "sorted, each once");
    assert!(separated.is_separated(DimensionPair::Scale) && !separated.is_separated(DimensionPair::Anchor));
    assert_eq!(separated.tracks, before.tracks, "separating changes no key");

    // The other layers don't change.
    let other = doc(&ws, board).timeline.compositions[0].layer(names["summary"]);
    assert!(other.is_none_or(|layer| layer.separated.is_empty()));

    let view = read::timeline(doc(&ws, board), &TimelineRead { board, ..Default::default() }).unwrap();
    let read_layer = view.compositions[0].layers.iter().find(|layer| layer.node == names["sidebar"]).unwrap();
    assert_eq!(read_layer.separated_dimensions, vec![DimensionPair::Position, DimensionPair::Scale]);

    // Unifying again merges the axes' keys as they are: x at 0 and 1000, y at 400 all still there.
    motion(&mut ws, board, json!([{ "op": "layer_update", "nodes": ["@sidebar"], "separated_dimensions": [] }])).unwrap();
    let unified = layer(&ws);
    assert!(unified.separated.is_empty());
    assert_eq!(unified.tracks, before.tracks);
}

#[test]
fn separated_dimensions_alone_is_a_change_and_an_unknown_pair_is_refused() {
    let (mut ws, board, _) = screen();
    motion(&mut ws, board, json!([{ "op": "composition_create", "frame": "@screen" }])).unwrap();
    motion(&mut ws, board, json!([{ "op": "layer_update", "nodes": ["@sidebar"], "separated_dimensions": ["scale"] }]))
        .unwrap();
    let error = motion(&mut ws, board, json!([{ "op": "layer_update", "nodes": ["@sidebar"] }])).unwrap_err();
    assert!(error.contains("separated_dimensions"), "{error}");
    let error = motion(&mut ws, board, json!([{ "op": "layer_update", "nodes": ["@sidebar"],
        "separated_dimensions": ["rotation"] }]))
    .unwrap_err();
    assert!(error.contains("rotation") || error.contains("variant"), "{error}");
}

#[test]
fn an_old_file_without_the_field_loads_unified_and_a_unified_layer_writes_nothing() {
    let layer: TimeLayer = serde_json::from_value(json!({ "node": 7 })).unwrap();
    assert!(layer.separated.is_empty());
    assert!(serde_json::to_value(&layer).unwrap().get("separated").is_none(), "the default isn't stored");
    let mut separated = layer;
    separated.separated = vec![DimensionPair::Scale];
    let text = serde_json::to_string(&separated).unwrap();
    assert!(text.contains(r#""separated":["scale"]"#), "{text}");
    let back: TimeLayer = serde_json::from_str(&text).unwrap();
    assert_eq!(back.separated, vec![DimensionPair::Scale]);
}

#[test]
fn the_anchor_point_never_separates_and_layer_update_says_so() {
    let (mut ws, board, names) = screen();
    motion(&mut ws, board, json!([{ "op": "composition_create", "frame": "@screen" }])).unwrap();
    let error = motion(&mut ws, board, json!([{ "op": "layer_update", "nodes": ["@sidebar"],
        "separated_dimensions": ["position", "anchor"] }]))
    .unwrap_err();
    assert!(error.contains("anchor never separates"), "{error}");
    let composition = &doc(&ws, board).timeline.compositions[0];
    assert!(composition.layer(names["sidebar"]).is_none_or(|layer| layer.separated.is_empty()), "nothing changed");
    assert!(!DimensionPair::Anchor.can_separate());
}

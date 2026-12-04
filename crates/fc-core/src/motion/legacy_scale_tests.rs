//! One Scale row: the proportional `scale` is both axes. Tools write both, old files with keys, links or saved
//! styles on it load as the axes and look the same, and the anchor point never separates.

use super::composition::{DimensionPair, Key, KeyValue, Property};
use super::evaluate::pose_at;
use super::links::PropertyLink;
use super::tests::{doc, motion, screen};
use crate::model::{Document, Id};
use crate::workspace::{BoardId, Workspace};
use serde_json::json;

/// A board whose sidebar has a one-second composition, ready for the test to write old data into.
fn with_composition() -> (Workspace, BoardId, Id, Id) {
    let (mut ws, board, names) = screen();
    motion(&mut ws, board, json!([{ "op": "composition_create", "frame": "@screen", "duration_ms": 1000 }])).unwrap();
    (ws, board, names["screen"], names["sidebar"])
}

fn write_old_layer(ws: &mut Workspace, board: BoardId, frame: Id, node: Id, write: impl FnOnce(&mut super::composition::TimeLayer)) {
    let timeline = &mut ws.board_mut(board).unwrap().doc.timeline;
    let composition = timeline.compositions.iter_mut().find(|composition| composition.frame == frame).unwrap();
    write(composition.layer_mut(node));
}

fn number_keys(keys: &[(f32, f32)]) -> Vec<Key> {
    keys.iter().map(|(time_ms, value)| Key::new(*time_ms, KeyValue::Number(*value))).collect()
}

fn reload(ws: &Workspace) -> Workspace {
    Workspace::from_json(&ws.to_json()).unwrap()
}

fn keys_of(ws: &Workspace, board: BoardId, frame: Id, node: Id, property: Property) -> Vec<(f32, f32)> {
    let composition = doc(ws, board).timeline.composition(frame).unwrap();
    let Some(track) = composition.layer(node).and_then(|layer| layer.track(property)) else { return Vec::new() };
    let number = |key: &Key| match key.value {
        KeyValue::Number(number) => number,
        KeyValue::Color(_) => f32::NAN,
    };
    track.keys.iter().map(|key| (key.time_ms, number(key))).collect()
}

/// How much the node's width is scaled at `time_ms`, the way the render sees it.
fn horizontal_scale(ws: &Workspace, board: BoardId, frame: Id, node: Id, time_ms: f32) -> f32 {
    let composition = doc(ws, board).timeline.composition(frame).unwrap();
    let pose = pose_at(doc(ws, board), composition, time_ms);
    let node_pose = pose.nodes.iter().find(|pose| pose.node == node).unwrap();
    node_pose.scale * node_pose.axis_scale.x
}

#[test]
fn an_old_scale_track_loads_as_the_same_keys_on_both_axes_and_looks_the_same() {
    let (mut ws, board, frame, node) = with_composition();
    write_old_layer(&mut ws, board, frame, node, |layer| {
        layer.track_mut(Property::Scale).keys = number_keys(&[(0.0, 0.5), (1_000.0, 1.0)]);
    });
    let before = horizontal_scale(&ws, board, frame, node, 250.0);

    let loaded = reload(&ws);
    let expected = [(0.0, 0.5), (1_000.0, 1.0)];
    assert_eq!(keys_of(&loaded, board, frame, node, Property::ScaleX), expected);
    assert_eq!(keys_of(&loaded, board, frame, node, Property::ScaleY), expected);
    assert!(keys_of(&loaded, board, frame, node, Property::Scale).is_empty(), "no proportional track is left");
    assert_eq!(horizontal_scale(&loaded, board, frame, node, 250.0), before);
}

#[test]
fn an_old_scale_track_beside_axis_keys_becomes_their_product_at_every_instant() {
    let (mut ws, board, frame, node) = with_composition();
    write_old_layer(&mut ws, board, frame, node, |layer| {
        layer.track_mut(Property::Scale).keys = number_keys(&[(0.0, 0.5), (1_000.0, 1.0)]);
        layer.track_mut(Property::ScaleX).keys = number_keys(&[(500.0, 2.0)]);
    });
    let before: Vec<f32> = [0.0, 500.0, 1_000.0].iter().map(|time_ms| horizontal_scale(&ws, board, frame, node, *time_ms)).collect();

    let loaded = reload(&ws);
    let after: Vec<f32> = [0.0, 500.0, 1_000.0].iter().map(|time_ms| horizontal_scale(&loaded, board, frame, node, *time_ms)).collect();
    assert_eq!(after, before, "the keys' own instants keep their look");
    assert_eq!(keys_of(&loaded, board, frame, node, Property::ScaleX).len(), 3);
    assert_eq!(keys_of(&loaded, board, frame, node, Property::ScaleY), [(0.0, 0.5), (1_000.0, 1.0)], "no y keys: exact copy");
}

#[test]
fn an_old_link_on_scale_becomes_links_on_both_axes_and_one_that_follows_it_follows_scale_x() {
    let (mut ws, board, frame, node) = with_composition();
    let other = doc(&ws, board).timeline.composition(frame).unwrap().frame;
    write_old_layer(&mut ws, board, frame, node, |layer| {
        layer.links.push(PropertyLink {
            property: Property::Scale,
            source: other,
            source_property: Property::Scale,
            multiplier: 2.0,
            offset: 0.0,
        });
    });
    let loaded = reload(&ws);
    let layer = doc(&loaded, board).timeline.composition(frame).unwrap().layer(node).unwrap();
    let properties: Vec<_> = layer.links.iter().map(|link| (link.property, link.source_property, link.multiplier)).collect();
    assert_eq!(
        properties,
        [(Property::ScaleX, Property::ScaleX, 2.0), (Property::ScaleY, Property::ScaleX, 2.0)]
    );
}

#[test]
fn a_single_board_file_with_an_old_scale_track_loads_the_same_way() {
    let (mut ws, board, frame, node) = with_composition();
    write_old_layer(&mut ws, board, frame, node, |layer| {
        layer.track_mut(Property::Scale).keys = number_keys(&[(0.0, 2.0)]);
    });
    let loaded = Document::from_json(&doc(&ws, board).to_json()).unwrap();
    let layer = loaded.timeline.composition(frame).unwrap().layer(node).unwrap();
    assert!(layer.track(Property::Scale).is_none());
    assert_eq!(layer.track(Property::ScaleY).unwrap().keys.len(), 1);
}

#[test]
fn an_old_file_with_the_anchor_separated_loads_it_unified_and_keeps_the_other_pairs() {
    let (mut ws, board, frame, node) = with_composition();
    write_old_layer(&mut ws, board, frame, node, |layer| {
        layer.separated = vec![DimensionPair::Position, DimensionPair::Anchor];
    });
    let loaded = reload(&ws);
    let layer = doc(&loaded, board).timeline.composition(frame).unwrap().layer(node).unwrap();
    assert_eq!(layer.separated, vec![DimensionPair::Position]);
    assert!(!layer.is_separated(DimensionPair::Anchor));
}

#[test]
fn keys_set_on_scale_writes_both_axes_and_keys_remove_on_scale_removes_both() {
    let (mut ws, board, frame, node) = with_composition();
    motion(&mut ws, board, json!([{ "op": "keys_set", "nodes": ["@sidebar"], "property": "scale",
        "keys": [{ "time_ms": 0, "value": 0.5 }, { "time_ms": 500, "value": 1 }] }]))
    .unwrap();
    for axis in [Property::ScaleX, Property::ScaleY] {
        assert_eq!(keys_of(&ws, board, frame, node, axis), [(0.0, 0.5), (500.0, 1.0)], "{axis:?}");
    }
    assert!(keys_of(&ws, board, frame, node, Property::Scale).is_empty());

    motion(&mut ws, board, json!([{ "op": "keys_remove", "nodes": ["@sidebar"], "property": "scale" }])).unwrap();
    assert!(keys_of(&ws, board, frame, node, Property::ScaleX).is_empty());
    assert!(keys_of(&ws, board, frame, node, Property::ScaleY).is_empty());
}

#[test]
fn a_scale_key_outside_the_range_is_still_refused() {
    let (mut ws, board, _, _) = with_composition();
    let error = motion(&mut ws, board, json!([{ "op": "keys_set", "nodes": ["@sidebar"], "property": "scale",
        "keys": [{ "time_ms": 0, "value": -1 }] }]))
    .unwrap_err();
    assert!(error.contains("scale_x keys go from 0"), "{error}");
}

#[test]
fn a_link_on_the_proportional_scale_is_refused_with_the_axes_to_use() {
    let (mut ws, board, _, _) = with_composition();
    let error = motion(&mut ws, board, json!([{ "op": "link_set", "node": "@sidebar", "property": "scale",
        "source": "@logo", "source_property": "scale_x" }]))
    .unwrap_err();
    assert!(error.contains("scale_x and scale_y"), "{error}");
}

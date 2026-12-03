//! Layer edits (MO8.5.2, MO8.11): stagger order and easing, duplicating layers with their keys, and time layers
//! surviving the trash.

use super::composition::Property;
use super::tests::{doc, motion, screen, stamp};
use crate::command::{self, Command, ItemsDelete};
use crate::model::Id;
use crate::trash::{TrashCommand, TrashRestore};
use crate::workspace::{BoardId, Workspace};
use serde_json::json;

fn starts(ws: &Workspace, board: BoardId, frame: Id, nodes: &[Id]) -> Vec<f32> {
    let composition = doc(ws, board).timeline.composition(frame).unwrap();
    nodes.iter().map(|node| composition.layer(*node).unwrap().start_ms()).collect()
}

fn cards(ws: &Workspace, board: BoardId, frame: Id) -> Vec<Id> {
    let composition = doc(ws, board).timeline.composition(frame).unwrap();
    composition.layers.iter().map(|layer| layer.node).collect()
}

/// The screen with a fade on its three cards (so they are layers).
fn faded_cards() -> (Workspace, BoardId, Id, Vec<Id>) {
    let (mut ws, board, names) = screen();
    let ops = json!([
        { "op": "composition_create", "frame": "@screen" },
        { "op": "animate", "nodes": ["Summary/*"], "style": "fade_in", "duration_ms": 200 }
    ]);
    motion(&mut ws, board, ops).unwrap();
    let nodes = cards(&ws, board, names["screen"]);
    (ws, board, names["screen"], nodes)
}

#[test]
fn a_stagger_follows_the_order_asked_for() {
    let (mut ws, board, frame, nodes) = faded_cards();
    let top_down = json!([{ "op": "layers_stagger", "nodes": ["Summary/*"], "interval_ms": 100, "order": "top_down" }]);
    motion(&mut ws, board, top_down).unwrap();
    // The last card is in front, so the layers panel lists it first and it starts first.
    assert_eq!(starts(&ws, board, frame, &nodes), [200.0, 100.0, 0.0]);
    let right_to_left = json!([{ "op": "layers_stagger", "nodes": ["Summary/*"], "interval_ms": 50, "start_ms": 0,
        "order": "right_to_left" }]);
    motion(&mut ws, board, right_to_left).unwrap();
    assert_eq!(starts(&ws, board, frame, &nodes), [100.0, 50.0, 0.0], "the cards sit in a row, left to right");
}

#[test]
fn a_stagger_easing_spreads_the_starts_over_the_same_total_time() {
    let (mut ws, board, frame, nodes) = faded_cards();
    let eased = json!([{ "op": "layers_stagger", "nodes": ["Summary/*"], "interval_ms": 100, "start_ms": 0,
        "easing": "ease_in" }]);
    motion(&mut ws, board, eased).unwrap();
    let starts = starts(&ws, board, frame, &nodes);
    assert_eq!(starts[0], 0.0);
    assert!((starts[2] - 200.0).abs() < 0.01, "the last still starts after interval × (n − 1)");
    assert!(starts[1] < 100.0, "ease_in bunches the first ones: {starts:?}");
}

#[test]
fn a_stagger_refuses_a_hold_or_a_spring_as_its_easing() {
    let (mut ws, board, _, _) = faded_cards();
    for easing in [json!("hold"), json!("spring"), json!({ "spring": { "bounce": 0.3 } })] {
        let op = json!([{ "op": "layers_stagger", "nodes": ["Summary/*"], "interval_ms": 100, "easing": easing }]);
        assert!(motion(&mut ws, board, op).unwrap_err().contains("is a curve"), "{easing}");
    }
}

#[test]
fn layers_duplicate_copies_the_node_its_keys_and_what_is_inside() {
    let (mut ws, board, names) = screen();
    let ops = json!([
        { "op": "composition_create", "frame": "@screen" },
        { "op": "animate", "nodes": ["@sidebar", "@logo"], "style": "fade_in", "duration_ms": 300, "start_ms": 100 }
    ]);
    motion(&mut ws, board, ops).unwrap();
    let outcome = motion(&mut ws, board, json!([{ "op": "layers_duplicate", "nodes": ["@sidebar"] }])).unwrap();
    assert_eq!(outcome.items.len(), 1);
    let copy = outcome.items[0];
    let composition = doc(&ws, board).timeline.composition(names["screen"]).unwrap();
    let copied_keys = |node: Id| composition.layer(node).map(|layer| layer.key_count());
    assert_eq!(copied_keys(copy), copied_keys(names["sidebar"]));
    assert_eq!(composition.layers.len(), 4, "the copy of the logo has its layer too");
    assert_eq!(doc(&ws, board).item(copy).unwrap().name, "Sidebar copy");
    assert!(composition.layer(names["sidebar"]).is_some(), "the original keeps its layer");
}

#[test]
fn layers_duplicate_at_a_time_starts_the_copies_there() {
    let (mut ws, board, names) = screen();
    let ops = json!([
        { "op": "composition_create", "frame": "@screen" },
        { "op": "animate", "nodes": ["@sidebar", "@logo"], "style": "fade_in", "duration_ms": 300, "start_ms": 100 },
        { "op": "layers_duplicate", "nodes": ["@sidebar"], "at_ms": 1000 }
    ]);
    let outcome = motion(&mut ws, board, ops).unwrap();
    let composition = doc(&ws, board).timeline.composition(names["screen"]).unwrap();
    let copy = composition.layer(outcome.items[0]).unwrap();
    assert_eq!(copy.start_ms(), 1_000.0);
    assert_eq!(composition.layer(names["sidebar"]).unwrap().start_ms(), 100.0);
}

#[test]
fn layers_duplicate_refuses_the_frame_itself() {
    let (mut ws, board, _) = screen();
    motion(&mut ws, board, json!([{ "op": "composition_create", "frame": "@screen" }])).unwrap();
    let error = motion(&mut ws, board, json!([{ "op": "layers_duplicate", "nodes": ["@screen"] }]));
    assert!(error.unwrap_err().contains("composition itself"));
}

#[test]
fn a_deleted_layers_keys_come_back_with_it_from_the_trash() {
    let (mut ws, board, names) = screen();
    let ops = json!([
        { "op": "composition_create", "frame": "@screen" },
        { "op": "animate", "nodes": ["@sidebar"], "style": ["fade_in", "slide_in"], "duration_ms": 300 },
        { "op": "marker_add", "time_ms": 120, "name": "Hit", "layer": "@sidebar" }
    ]);
    motion(&mut ws, board, ops).unwrap();
    let before = doc(&ws, board).timeline.compositions.clone();
    let delete = Command::ItemsDelete(ItemsDelete { board, items: vec![names["sidebar"]] });
    command::apply(&mut ws, &delete, &stamp()).unwrap();
    let composition = doc(&ws, board).timeline.composition(names["screen"]).unwrap();
    assert!(composition.layer(names["sidebar"]).is_none() && composition.markers.is_empty());
    let entries = vec![ws.trash.last().unwrap().id];
    let restore = Command::Trash(TrashCommand::Restore(TrashRestore { entries }));
    command::apply(&mut ws, &restore, &stamp()).unwrap();
    let restored = &doc(&ws, board).timeline.composition(names["screen"]).unwrap();
    assert_eq!(restored.layer(names["sidebar"]), before[0].layer(names["sidebar"]));
    assert_eq!(restored.markers, before[0].markers);
    assert!(restored.layer(names["sidebar"]).unwrap().track(Property::Opacity).is_some());
}

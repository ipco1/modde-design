//! Design selection and arrangement tests through the public command path.

use super::selection::{SelectionRule, find};
use super::test_support::{arrange, board, item, top_left, user};
use super::tidy::{SmartReorder, smart_selection};
use super::{ArrangeCommand, ItemsTidy};
use crate::command::{Outcome, apply};
use crate::components;
use crate::design_tree::{DesignApply, DesignCommand};
use crate::journal::{Journal, TransactionKey};
use crate::{BoardId, Command, Rgba, Workspace, v2};
use serde_json::{Value, json};

fn design(board: BoardId, ops: Value) -> Command {
    let batch: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).unwrap();
    Command::Design(DesignCommand::Apply(batch))
}

fn insert(ws: &mut Workspace, board: BoardId, ops: Value) -> Outcome {
    apply(ws, &design(board, ops), &user()).unwrap()
}

#[test]
fn property_selection_and_inversion_do_not_cross_sibling_contexts() {
    let (mut ws, board) = board();
    let layers = insert(&mut ws, board, json!([
        { "op": "insert", "node": { "type": "frame", "key": "front", "children": [
            { "type": "rect", "key": "a", "width": 24, "fill": "#998877", "stroke": "#222222" },
            { "type": "rect", "key": "b", "width": 24, "fill": "#998877", "stroke": "#222222" },
            { "type": "rect", "key": "hidden", "fill": "#998877", "visible": false },
            { "type": "rect", "key": "contrast", "fill": "#998877", "stroke": "#111111" },
            { "type": "text", "key": "text_a", "text": "A" },
            { "type": "text", "key": "text_b", "text": "B" }
        ] } },
        { "op": "insert", "node": { "type": "frame", "key": "back", "children": [
            { "type": "rect", "key": "c", "width": 24, "fill": "#998877", "stroke": "#222222" }
        ] } }
    ])).names;
    let doc = &ws.board(board).unwrap().doc;
    let by = |rule| find(doc, &[layers["a"]], rule).unwrap();
    assert_eq!(by(SelectionRule::SameFill), [layers["a"], layers["b"], layers["contrast"]]);
    assert_eq!(by(SelectionRule::SameStroke), [layers["a"], layers["b"]]);
    assert_eq!(by(SelectionRule::MatchingObjects), [layers["a"], layers["b"]]);
    assert_eq!(find(doc, &[layers["text_a"]], SelectionRule::SameFont).unwrap(), [layers["text_a"], layers["text_b"]]);
    assert_eq!(by(SelectionRule::Invert), [layers["b"], layers["contrast"], layers["text_a"], layers["text_b"]]);
    assert!(find(doc, &[layers["a"], layers["b"]], SelectionRule::SameFill).is_err());
}

#[test]
fn page_matching_compares_relative_subtrees_only_in_visible_contexts() {
    let (mut ws, board) = board();
    let frame = |key, x, offset| json!({
        "type": "frame", "key": key, "x": x, "width": 100, "height": 80, "children": [
            { "type": "rect", "key": format!("{key}_badge"), "x": offset, "y": 12, "width": 24, "height": 18 },
            { "type": "text", "key": format!("{key}_label"), "x": 40, "y": 12, "text": "Trial" }
        ],
    });
    let layers = insert(&mut ws, board, json!([
        { "op": "insert", "node": frame("a", 0, 10) },
        { "op": "insert", "node": frame("b", 200, 10) },
        { "op": "insert", "node": frame("offset", 400, 11) },
        { "op": "insert", "node": { "type": "frame", "visible": false, "children": [frame("hidden", 600, 10)] } },
    ])).names;
    let doc = &ws.board(board).unwrap().doc;
    let matching = |key| find(doc, &[layers[key]], SelectionRule::MatchingPageObjects).unwrap();
    assert_eq!(matching("a"), [layers["a"], layers["b"]]);
    assert_eq!(matching("a_badge"), [layers["a_badge"], layers["b_badge"], layers["offset_badge"]]);
    assert_eq!(find(doc, &[layers["a_badge"]], SelectionRule::MatchingObjects).unwrap(), [layers["a_badge"]]);
}

#[test]
fn bulk_updates_refuse_a_bad_field_atomically_and_undo_both_layers_together() {
    let (mut ws, board) = board();
    let layers = insert(&mut ws, board, json!([
        { "op": "insert", "node": { "type": "rect", "key": "a", "width": 24 } },
        { "op": "insert", "node": { "type": "rect", "key": "b", "width": 48 } }
    ])).names;
    let before = ws.board(board).unwrap().doc.items.clone();
    let edit = |width| design(board, json!([
        { "op": "update", "node": layers["a"], "width": 64, "fill": "#123456", "stroke": "#111111" },
        { "op": "update", "node": layers["b"], "width": width, "fill": "#123456", "stroke": "#111111" }
    ]));
    assert!(apply(&mut ws, &edit(-1), &user()).is_err());
    assert_eq!(ws.board(board).unwrap().doc.items, before);
    let mut journal = Journal::new(&ws);
    journal.apply(&mut ws, &edit(64), &user(), TransactionKey::Gesture).unwrap();
    for id in layers.into_values() {
        let changed = item(&ws, board, id);
        assert_eq!(changed.transform.size.x, 64.0);
        assert_eq!(changed.style.fill, Rgba::rgb(0x12, 0x34, 0x56));
        assert_eq!(changed.style.stroke, Rgba::rgb(0x11, 0x11, 0x11));
    }
    assert!(journal.undo(&mut ws));
    assert_eq!(ws.board(board).unwrap().doc.items, before);
}

#[test]
fn bulk_variant_change_switches_instances_without_editing_the_mains() {
    let (mut ws, board) = board();
    let layers = insert(&mut ws, board, json!([
        { "op": "insert", "node": { "type": "component", "key": "ready", "variant": { "state": "ready" } } },
        { "op": "insert", "node": { "type": "component", "key": "busy", "variant": { "state": "busy" } } },
        { "op": "component_combine", "nodes": ["@ready", "@busy"], "key": "set" },
        { "op": "insert", "node": { "type": "instance", "key": "a", "component": "@ready" } },
        { "op": "insert", "node": { "type": "instance", "key": "b", "component": "@ready", "x": 400 } }
    ])).names;
    let main = item(&ws, board, layers["ready"]);
    let mut journal = Journal::new(&ws);
    let batch = design(board, json!([
        { "op": "instance_set", "node": layers["a"], "component": layers["busy"] },
        { "op": "instance_set", "node": layers["b"], "component": layers["busy"] }
    ]));
    journal.apply(&mut ws, &batch, &user(), TransactionKey::Gesture).unwrap();
    for key in ["a", "b"] {
        assert_eq!(components::instance(&item(&ws, board, layers[key])).unwrap().main, layers["busy"]);
    }
    assert_eq!(item(&ws, board, layers["ready"]), main);
    assert!(journal.undo(&mut ws));
    for key in ["a", "b"] {
        assert_eq!(components::instance(&item(&ws, board, layers[key])).unwrap().main, layers["ready"]);
    }
}

#[test]
fn matching_variant_layers_follow_their_relative_path_even_when_their_text_differs() {
    let (mut ws, board) = board();
    let layers = insert(&mut ws, board, json!([
        { "op": "insert", "node": { "type": "component", "key": "ready", "variant": { "state": "ready" },
            "children": [{ "type": "frame", "name": "Body", "children": [
                { "type": "text", "key": "ready_label", "name": "Label", "text": "Ready" }
            ] }] } },
        { "op": "insert", "node": { "type": "component", "key": "busy", "variant": { "state": "busy" },
            "children": [
                { "type": "text", "key": "outside_label", "name": "Label", "text": "Wrong depth" },
                { "type": "frame", "name": "Body", "children": [
                    { "type": "text", "key": "busy_label", "name": "Label", "text": "Busy" }
                ] }
            ] } },
        { "op": "component_combine", "nodes": ["@ready", "@busy"], "key": "set" }
    ])).names;
    let doc = &ws.board(board).unwrap().doc;
    let matched = find(doc, &[layers["ready/ready_label"]], SelectionRule::MatchingObjects).unwrap();
    assert_eq!(matched, [layers["ready/ready_label"], layers["busy/busy_label"]]);
    let ops: Vec<_> = matched.into_iter()
        .map(|node| json!({ "op": "update", "node": node, "font_size": 24 }))
        .collect();
    insert(&mut ws, board, json!(ops));
    for key in ["ready/ready_label", "busy/busy_label"] {
        assert!(matches!(item(&ws, board, layers[key]).kind, crate::ItemKind::Text { font_size: 24.0, .. }));
    }
    assert!(!matches!(item(&ws, board, layers["busy/outside_label"]).kind, crate::ItemKind::Text { font_size: 24.0, .. }));
}

#[test]
fn tidy_infers_grid_tracks_without_changing_parent_or_resizing() {
    let (mut ws, board) = board();
    let layers = insert(&mut ws, board, json!([
        { "op": "insert", "node": { "type": "frame", "key": "frame", "width": 500, "height": 500, "children": [
            { "type": "rect", "key": "nw", "x": 10, "y": 10, "width": 40, "height": 40 },
            { "type": "rect", "key": "ne", "x": 100, "y": 14, "width": 20, "height": 30 },
            { "type": "rect", "key": "sw", "x": 14, "y": 100, "width": 30, "height": 20 },
            { "type": "rect", "key": "se", "x": 120, "y": 105, "width": 20, "height": 30 }
        ] } }
    ])).names;
    let items = ["se", "sw", "ne", "nw"].map(|key| layers[key]).to_vec();
    arrange(&mut ws, ArrangeCommand::Tidy(ItemsTidy { board, items, gap: None, reorder: None })).unwrap();
    for (key, position) in [
        ("nw", v2(10.0, 10.0)), ("ne", v2(66.0, 10.0)), ("sw", v2(10.0, 66.0)), ("se", v2(66.0, 66.0)),
    ] {
        assert_eq!(top_left(&ws, board, layers[key]), position);
        assert_eq!(item(&ws, board, layers[key]).frame, Some(layers["frame"]));
    }
    assert_eq!(item(&ws, board, layers["sw"]).transform.size, v2(30.0, 20.0));
}

#[test]
fn smart_spacing_keeps_the_anchor_and_cross_axis_and_refuses_a_bad_gap() {
    let (mut ws, board) = board();
    let layers = insert(&mut ws, board, json!([
        { "op": "insert", "node": { "type": "rect", "key": "a", "x": 10, "y": 40, "width": 20, "height": 30 } },
        { "op": "insert", "node": { "type": "rect", "key": "b", "x": 80, "y": 39, "width": 50, "height": 30 } },
        { "op": "insert", "node": { "type": "rect", "key": "c", "x": 200, "y": 40, "width": 20, "height": 30 } }
    ])).names;
    let items = ["a", "b", "c"].map(|key| layers[key]).to_vec();
    let tidy = |gap| ArrangeCommand::Tidy(ItemsTidy { board, items: items.clone(), gap: Some(gap), reorder: None });
    assert_eq!(smart_selection(&ws.board(board).unwrap().doc, &items).unwrap().unwrap().gap, None);
    let before = ws.board(board).unwrap().doc.items.clone();
    assert!(arrange(&mut ws, tidy(f32::NAN)).is_err());
    assert_eq!(ws.board(board).unwrap().doc.items, before);
    arrange(&mut ws, tidy(12.0)).unwrap();
    assert_eq!(top_left(&ws, board, layers["a"]), v2(10.0, 40.0));
    assert_eq!(top_left(&ws, board, layers["b"]), v2(42.0, 39.0));
    assert_eq!(top_left(&ws, board, layers["c"]), v2(104.0, 40.0));
    assert_eq!(smart_selection(&ws.board(board).unwrap().doc, &items).unwrap().unwrap().gap, Some(12.0));
}

#[test]
fn smart_reorder_preserves_the_gap_at_each_slot_and_does_not_change_z_order() {
    let (mut ws, board) = board();
    let layers = insert(&mut ws, board, json!([
        { "op": "insert", "node": { "type": "rect", "key": "a", "x": 10, "y": 40, "width": 20, "height": 30 } },
        { "op": "insert", "node": { "type": "rect", "key": "b", "x": 50, "y": 40, "width": 40, "height": 30 } },
        { "op": "insert", "node": { "type": "rect", "key": "c", "x": 100, "y": 40, "width": 50, "height": 30 } }
    ])).names;
    let [a, b, c] = ["a", "b", "c"].map(|key| layers[key]);
    let reordering = |before| ArrangeCommand::Tidy(ItemsTidy {
        board, items: vec![a, b, c], gap: None, reorder: Some(SmartReorder { item: c, before }),
    });
    let before = ws.board(board).unwrap().doc.items.clone();
    assert!(arrange(&mut ws, reordering(Some(999_999))).is_err());
    assert_eq!(ws.board(board).unwrap().doc.items, before);
    arrange(&mut ws, reordering(Some(a))).unwrap();
    let doc = &ws.board(board).unwrap().doc;
    assert_eq!(doc.items.iter().map(|item| item.id).collect::<Vec<_>>(), [a, b, c]);
    assert_eq!(smart_selection(doc, &[a, b, c]).unwrap().unwrap().order, [c, a, b]);
    assert_eq!(top_left(&ws, board, c), v2(10.0, 40.0));
    assert_eq!(top_left(&ws, board, a), v2(80.0, 40.0));
    assert_eq!(top_left(&ws, board, b), v2(110.0, 40.0));
}

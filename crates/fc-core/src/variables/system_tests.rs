//! Collections, per-collection modes, aliases, boolean and string bindings, text styles and mode renames.

use super::*;
use crate::author::{Author, Stamp};
use crate::command::{self, Command, Outcome};
use crate::design_tree::{DesignApply, DesignCommand};
use serde_json::json;

fn stamp() -> Stamp {
    Stamp { by: Author::User, at_ms: 0 }
}

fn set(ws: &mut Workspace, board: BoardId, set: serde_json::Value) -> Result<Outcome, String> {
    let mut set = set;
    set["board"] = json!(board);
    let set: VariablesSet = serde_json::from_value(set).map_err(|error| error.to_string())?;
    command::apply(ws, &Command::Variables(VariablesCommand::Set(set)), &stamp()).map_err(|error| error.0)
}

fn design(ws: &mut Workspace, board: BoardId, ops: serde_json::Value) -> Result<Outcome, String> {
    let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).map_err(|e| e.to_string())?;
    command::apply(ws, &Command::Design(DesignCommand::Apply(apply)), &stamp()).map_err(|error| error.0)
}

/// Primitives (one mode) aliased by a semantic collection (light and dark).
fn system() -> (Workspace, BoardId) {
    let mut ws = Workspace::default();
    let board = ws.add_project("Design");
    set(&mut ws, board, json!({
        "collections": [
            { "name": "primitives", "modes": ["value"] },
            { "name": "semantic", "modes": ["light", "dark"] }
        ],
        "variables": [
            { "name": "blue/600", "collection": "primitives", "value": "#2563EB" },
            { "name": "blue/400", "collection": "primitives", "value": "#60A5FA" },
            { "name": "space/4", "collection": "primitives", "value": 16 },
            { "name": "accent", "collection": "semantic", "values": { "light": "$blue/600", "dark": "$blue/400" } },
            { "name": "gap", "collection": "semantic", "value": "$space/4" },
            { "name": "show-icon", "value": true },
            { "name": "font-sans", "value": "Inter" }
        ],
        "text_styles": [{ "name": "heading", "font_size": 24, "font_weight": 600, "line_height": 1.2 }]
    }))
    .unwrap();
    (ws, board)
}

#[test]
fn aliases_resolve_in_the_mode_each_collection_sees() {
    let (mut ws, board) = system();
    let names = design(&mut ws, board, json!([
        { "op": "insert", "node": { "type": "frame", "key": "light", "layout": "horizontal", "gap": "$gap",
          "children": [{ "type": "rect", "key": "chip", "fill": "$accent" }] }},
        { "op": "insert", "node": { "type": "frame", "key": "dark", "mode": "dark", "y": 300,
          "children": [{ "type": "rect", "key": "chip2", "fill": "$accent" }] }}
    ]))
    .unwrap()
    .names;
    let doc = &ws.board(board).unwrap().doc;
    assert_eq!(doc.item(names["chip"]).unwrap().style.fill, Rgba::rgb(0x25, 0x63, 0xEB));
    assert_eq!(doc.item(names["chip2"]).unwrap().style.fill, Rgba::rgb(0x60, 0xA5, 0xFA));
    let ItemKind::Frame(frame) = &doc.item(names["light"]).unwrap().kind else { panic!() };
    assert_eq!(frame.layout.as_ref().unwrap().gap, 16.0);
    set(&mut ws, board, json!({ "variables": [{ "name": "blue/600", "value": "#1D4ED8" }] })).unwrap();
    let doc = &ws.board(board).unwrap().doc;
    assert_eq!(doc.item(names["chip"]).unwrap().style.fill, Rgba::rgb(0x1D, 0x4E, 0xD8), "the alias follows");
}

#[test]
fn bad_aliases_and_unknown_collections_or_modes_are_refused() {
    let (mut ws, board) = system();
    let before = ws.clone();
    for bad in [
        json!({ "variables": [{ "name": "x", "value": "$missing" }] }),
        json!({ "variables": [{ "name": "x", "kind": "number", "value": "$accent" }] }),
        json!({ "variables": [
            { "name": "a", "value": "$b", "kind": "color" },
            { "name": "b", "value": "$a", "kind": "color" }
        ] }),
        json!({ "variables": [{ "name": "x", "collection": "nope", "value": 1 }] }),
        json!({ "variables": [{ "name": "x", "collection": "primitives", "values": { "dark": 1 } }] }),
    ] {
        assert!(set(&mut ws, board, bad.clone()).is_err(), "{bad}");
    }
    assert_eq!(ws, before);
}

#[test]
fn a_text_style_edit_reaches_every_text_and_a_font_set_by_hand_detaches_it() {
    let (mut ws, board) = system();
    let names = design(&mut ws, board, json!([
        { "op": "insert", "node": { "type": "frame", "layout": "vertical", "children": [
            { "type": "text", "key": "a", "text": "Customers", "text_style": "heading" },
            { "type": "text", "key": "b", "text": "Orders", "text_style": "heading" } ]}}
    ]))
    .unwrap()
    .names;
    let height_before = ws.board(board).unwrap().doc.item(names["a"]).unwrap().transform.size.y;
    design(&mut ws, board, json!([{ "op": "update", "node": names["b"], "font_weight": 400 }])).unwrap();
    set(&mut ws, board, json!({ "text_styles": [{ "name": "heading", "font_size": 32 }] })).unwrap();
    let doc = &ws.board(board).unwrap().doc;
    let size = |id: Id| match doc.item(id).unwrap().kind {
        ItemKind::Text { font_size, .. } => font_size,
        _ => 0.0,
    };
    assert_eq!(size(names["a"]), 32.0);
    assert!(doc.item(names["a"]).unwrap().transform.size.y > height_before, "the text was measured again");
    assert_eq!(size(names["b"]), 24.0, "detached by the hand-set weight");
}

#[test]
fn boolean_and_string_variables_bind_visibility_and_font_family() {
    let (mut ws, board) = system();
    let names = design(&mut ws, board, json!([
        { "op": "insert", "node": { "type": "frame", "children": [
            { "type": "icon", "key": "icon", "icon": "plus", "visible": "$show-icon" },
            { "type": "text", "key": "label", "text": "Add", "font_family": "$font-sans" } ]}}
    ]))
    .unwrap()
    .names;
    set(&mut ws, board, json!({ "variables": [{ "name": "show-icon", "value": false }] })).unwrap();
    let doc = &ws.board(board).unwrap().doc;
    assert!(doc.item(names["icon"]).unwrap().is_hidden);
    let tokens = doc.item(names["label"]).unwrap().tokens.clone().unwrap();
    assert_eq!(tokens.font_family.as_deref(), Some("font-sans"));
}

#[test]
fn renaming_a_mode_moves_its_values_and_the_frames_that_use_it() {
    let (mut ws, board) = system();
    let names = design(&mut ws, board, json!([
        { "op": "insert", "node": { "type": "frame", "key": "screen", "mode": "dark" } }
    ]))
    .unwrap()
    .names;
    let rename = json!({ "mode_renames": [{ "collection": "semantic", "from": "dark", "to": "night" }] });
    set(&mut ws, board, rename).unwrap();
    let info = ws.project_info(board);
    let accent = info.variables.iter().find(|variable| variable.name == "accent").unwrap();
    assert!(accent.values.contains_key("night"));
    let ItemKind::Frame(frame) = &ws.board(board).unwrap().doc.item(names["screen"]).unwrap().kind else { panic!() };
    assert_eq!(frame.variable_mode.as_deref(), Some("night"));
}

#[test]
fn a_new_mode_without_values_inherits_the_collections_default() {
    let (mut ws, board) = system();
    set(&mut ws, board, json!({ "collections": [{ "name": "semantic", "modes": ["light", "dark", "dim"] }] })).unwrap();
    let names = design(&mut ws, board, json!([
        { "op": "insert", "node": { "type": "frame", "mode": "dim", "children": [
            { "type": "rect", "key": "chip", "fill": "$accent" } ]}}
    ]))
    .unwrap()
    .names;
    let doc = &ws.board(board).unwrap().doc;
    assert_eq!(doc.item(names["chip"]).unwrap().style.fill, Rgba::rgb(0x25, 0x63, 0xEB));
}

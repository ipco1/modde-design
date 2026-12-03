//! Gradient stops and shadows that follow colour variables: they take the value of the item's mode, follow a
//! variable that changes or is renamed, and keep their last colour when the variable goes.

use super::*;
use crate::author::{Author, Stamp};
use crate::command::{self, Command, Outcome};
use crate::design_tree::{DesignApply, DesignCommand, DesignRead, ReadField};
use crate::paint::{EffectKind, FillKind};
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

/// A project with a `brand` colour (red in light, blue in dark) and a frame holding one rectangle that has an angular
/// gradient from `$brand` to black and a drop shadow that follows `$brand` too.
fn board_with_bound_paint() -> (Workspace, BoardId, Id, Id) {
    let mut ws = Workspace::default();
    let board = ws.add_project("Design");
    let brand = json!({ "name": "brand", "values": { "light": "#FF0000", "dark": "#0000FF" } });
    set(&mut ws, board, json!({ "variables": [brand] })).unwrap();
    let stops = json!([
        { "at": 0.0, "color": [1, 2, 3, 255], "variable": "$brand" },
        { "at": 1.0, "color": [0, 0, 0, 255] }
    ]);
    let shadow = json!({ "type": "drop_shadow", "offset": { "x": 0, "y": 4 }, "blur": 8, "color": [9, 9, 9, 64],
        "variable": "brand" });
    let names = design(&mut ws, board, json!([
        { "op": "insert", "node": { "type": "frame", "key": "page", "children": [
            { "type": "rect", "key": "card", "width": 80, "height": 40,
              "fills": [{ "kind": { "type": "angular", "angle_degrees": -90, "stops": stops } }],
              "effects": [{ "kind": shadow }] } ]}}
    ]))
    .unwrap()
    .names;
    (ws, board, names["page"], names["card"])
}

fn colors(ws: &Workspace, board: BoardId, card: Id) -> (Rgba, Rgba) {
    let paint = ws.board(board).unwrap().doc.item(card).unwrap().paint.clone().unwrap();
    let FillKind::Angular { stops, .. } = &paint.fills[0].kind else { panic!("an angular fill") };
    let EffectKind::DropShadow(shadow) = &paint.effects[0].kind else { panic!("a drop shadow") };
    (stops[0].color, shadow.color)
}

#[test]
fn a_bound_stop_and_shadow_take_the_variable_and_follow_a_mode_switch() {
    let (mut ws, board, page, card) = board_with_bound_paint();
    let paint = ws.board(board).unwrap().doc.item(card).unwrap().paint.clone().unwrap();
    assert_eq!(paint.variables().collect::<Vec<_>>(), ["brand", "brand"], "the `$` is dropped");
    assert_eq!(colors(&ws, board, card), (Rgba::rgb(255, 0, 0), Rgba::rgb(255, 0, 0)), "light mode at insert");
    let dark = VariableModeSet { board, item: Some(page), mode: Some("dark".into()) };
    command::apply(&mut ws, &Command::Variables(VariablesCommand::ModeSet(dark)), &stamp()).unwrap();
    assert_eq!(colors(&ws, board, card), (Rgba::rgb(0, 0, 255), Rgba::rgb(0, 0, 255)));
    let light = VariableModeSet { board, item: Some(page), mode: None };
    command::apply(&mut ws, &Command::Variables(VariablesCommand::ModeSet(light)), &stamp()).unwrap();
    set(&mut ws, board, json!({ "variables": [{ "name": "brand", "values": { "light": "#00FF00" } }] })).unwrap();
    assert_eq!(colors(&ws, board, card).0, Rgba::rgb(0, 255, 0), "a changed value reaches the stop");
}

#[test]
fn a_renamed_variable_keeps_its_stops_and_a_removed_one_leaves_their_last_colour() {
    let (mut ws, board, _, card) = board_with_bound_paint();
    let rename = json!({ "rename": [{ "from": "brand", "to": "accent" }] });
    set(&mut ws, board, rename).unwrap();
    let paint = ws.board(board).unwrap().doc.item(card).unwrap().paint.clone().unwrap();
    assert_eq!(paint.variables().collect::<Vec<_>>(), ["accent", "accent"]);
    set(&mut ws, board, json!({ "remove": ["accent"] })).unwrap();
    assert_eq!(colors(&ws, board, card), (Rgba::rgb(255, 0, 0), Rgba::rgb(255, 0, 0)));
}

#[test]
fn design_read_shows_the_paint_and_it_round_trips_through_design_apply() {
    let (mut ws, board, _, card) = board_with_bound_paint();
    let read = DesignRead { board, ids: Some(vec![card]), fields: vec![ReadField::Style], ..Default::default() };
    let tree = crate::design_tree::read(&ws.board(board).unwrap().doc, &read).unwrap();
    let paint = tree.nodes[0].style.as_ref().unwrap().paint.clone().expect("the node reports its paint");
    let json = serde_json::to_value(&paint).unwrap();
    assert_eq!(json["fills"][0]["kind"]["type"], "angular");
    assert_eq!(json["fills"][0]["kind"]["stops"][0]["variable"], "brand");
    let copy = design(&mut ws, board, json!([
        { "op": "insert", "node": {
            "type": "rect", "key": "copy", "fills": json["fills"], "effects": json["effects"] } }
    ]))
    .unwrap()
    .names["copy"];
    assert_eq!(ws.board(board).unwrap().doc.item(copy).unwrap().paint, Some(paint));
}

#[test]
fn paint_that_cannot_be_stored_is_refused_and_a_text_takes_fills_but_an_icon_does_not() {
    let (mut ws, board, _, card) = board_with_bound_paint();
    let long = "x".repeat(MAX_NAME_CHARS + 1);
    let stops = json!([{ "at": 0, "color": [0, 0, 0, 255], "variable": long }, { "at": 1, "color": [1, 1, 1, 255] }]);
    let bad = json!([{ "kind": { "type": "angular", "stops": stops } }]);
    assert!(design(&mut ws, board, json!([{ "op": "update", "node": card, "fills": bad }])).is_err());
    let insert = json!([{ "op": "insert", "node": { "type": "text", "key": "t", "text": "Hi" } },
        { "op": "insert", "node": { "type": "icon", "key": "i", "icon": "plus" } }]);
    let names = design(&mut ws, board, insert).unwrap().names;
    let fills = json!([{ "kind": { "type": "solid", "color": [1, 2, 3, 255] } }]);
    design(&mut ws, board, json!([{ "op": "update", "node": names["t"], "fills": fills }])).unwrap();
    assert!(design(&mut ws, board, json!([{ "op": "update", "node": names["i"], "fills": fills }])).is_err());
}

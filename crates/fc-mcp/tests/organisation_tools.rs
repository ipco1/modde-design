//! The organisation tools (labels, the Unsorted tray, reactions, favourites), called over MCP with the result checked
//! in the saved workspace or the tool's answer. Their rules are tested in fc-core (`labels/tests.rs`,
//! `tray/tests.rs`, `reactions.rs`, `favourites.rs`).

mod common;

use common::Session;
use fc_core::project;
use serde_json::json;

fn note(session: &mut Session, board: u64, text: &str) -> u64 {
    session.create(board, json!({ "Note": { "text": text } }))
}

#[test]
fn labels_are_created_assigned_counted_and_deleted_over_mcp() {
    let mut session = Session::new();
    let board = session.project();
    let item = note(&mut session, board, "fog");
    let fog = session.ok("label_create", json!({ "project": board, "name": "Fog" }))["labels"][0].as_u64().unwrap();
    session.ok("label_assign", json!({ "board": board, "items": [item], "labels": [fog] }));
    assert_eq!(session.item(board, item).labels.len(), 1);

    let usage = session.ok("label_usage", json!({ "board": board }));
    assert_eq!(usage["labels"][0]["count"], 1, "{usage}");
    let found = session.ok("label_items", json!({ "board": board, "label": fog }));
    assert_eq!(found["result"][0]["items"], json!([item]), "{found}");

    session.ok("label_update", json!({ "label": fog, "name": "Mist", "color": { "type": "palette", "name": "red" } }));
    session.ok("label_unassign", json!({ "board": board, "items": [item], "labels": [fog] }));
    assert!(session.item(board, item).labels.is_empty());
    let pack = session.ok("label_pack_add", json!({ "project": board, "pack": "status" }));
    assert_eq!(pack["labels"].as_array().unwrap().len(), 3);
    session.ok("label_delete", json!({ "label": fog }));
    let ws = project::load(session.root()).unwrap().unwrap();
    assert_eq!(ws.project_info(board).labels.len(), 3, "only the pack is left");
    let error = session.fail("label_assign", json!({ "board": board, "items": [item], "labels": [fog] }));
    assert!(error.contains("does not exist"), "{error}");
}

#[test]
fn items_go_to_the_tray_and_back_over_mcp() {
    let mut session = Session::new();
    let board = session.project();
    let item = note(&mut session, board, "fog");
    session.ok("tray_send", json!({ "board": board, "items": [item] }));
    assert_eq!(session.item_count(board), 0);
    let tray = session.ok("tray_read", json!({ "board": board }));
    assert_eq!(tray["count"], 1, "{tray}");
    assert_eq!(tray["entries"][0]["id"], item);

    session.ok("tray_place", json!({ "board": board, "items": [item], "at": { "x": 10, "y": 20 } }));

    assert_eq!(session.item(board, item).transform.pos, fc_core::v2(10.0, 20.0));
    assert_eq!(session.ok("tray_read", json!({ "board": board }))["count"], 0);
    assert!(session.fail("tray_place", json!({ "board": board, "items": [item] })).contains("not in the tray"));
}

#[test]
fn a_tray_entry_is_deleted_straight_from_the_tray_over_mcp_and_restored_into_it() {
    let mut session = Session::new();
    let board = session.project();
    let item = note(&mut session, board, "fog");
    let other = note(&mut session, board, "mist");
    session.ok("tray_send", json!({ "board": board, "items": [item, other] }));

    let deleted = session.ok("tray_delete", json!({ "board": board, "items": [item] }));

    assert_eq!(deleted["items"], json!([item]), "{deleted}");
    let tray = session.ok("tray_read", json!({ "board": board }));
    assert_eq!(tray["count"], 1, "{tray}");
    assert_eq!(session.item_count(board), 0, "it was never placed on the canvas");
    let rows = session.ok("trash_list", json!({}))["result"].clone();
    assert_eq!(rows[0]["from_tray"], true, "{rows}");
    assert_eq!(rows[0]["label"], "Note “fog”");

    session.ok("trash_restore", json!({ "entries": [rows[0]["entry"]] }));

    let tray = session.ok("tray_read", json!({ "board": board }));
    assert_eq!(tray["count"], 2, "it is back in the tray: {tray}");
    assert_eq!(session.item_count(board), 0, "and not on the canvas");
}

#[test]
fn deleting_from_the_tray_what_is_not_in_it_is_a_tool_error() {
    let mut session = Session::new();
    let board = session.project();
    let on_canvas = note(&mut session, board, "fog");
    assert!(session.fail("tray_delete", json!({ "board": board, "items": [on_canvas] })).contains("not in the tray"));
    assert!(session.fail("tray_delete", json!({ "board": board, "items": [] })).contains("no tray items"));
    assert!(session.fail("tray_delete", json!({ "board": 999, "items": [1] })).contains("does not exist"));
    assert_eq!(session.item_count(board), 1, "nothing changed");
}

#[test]
fn moving_items_to_a_board_without_a_point_fills_its_tray() {
    let mut session = Session::new();
    let board = session.project();
    let created = session.ok("board_create", json!({ "parent": board, "name": "Cellar" }));
    let cellar = created["boards"][0].as_u64().unwrap();
    let item = note(&mut session, board, "fog");
    session.ok("board_move_items", json!({ "from": board, "items": [item], "to": cellar }));
    assert_eq!(session.item_count(cellar), 0);
    assert_eq!(session.ok("tray_read", json!({ "board": cellar }))["count"], 1);
}

#[test]
fn a_reaction_is_set_and_taken_off_over_mcp() {
    let mut session = Session::new();
    let board = session.project();
    let item = note(&mut session, board, "fog");
    session.ok("reaction_set", json!({ "board": board, "item": item, "emoji": "👻" }));
    let reactions = session.item(board, item).reactions;
    assert_eq!((reactions[0].emoji.as_str(), reactions[0].people.len()), ("👻", 1));
    session.ok("reaction_set", json!({ "board": board, "item": item, "emoji": null }));
    assert!(session.item(board, item).reactions.is_empty());
    assert!(session.fail("reaction_set", json!({ "board": board, "item": item, "emoji": "yes" })).contains("emoji"));
}

#[test]
fn favourites_are_added_listed_and_removed_over_mcp() {
    let mut session = Session::new();
    let board = session.project();
    let item = note(&mut session, board, "fog");
    session.ok("favourite_add", json!({ "target": { "type": "board", "board": board } }));
    session.ok("favourite_add", json!({ "target": { "type": "item", "board": board, "item": item } }));
    let list = session.ok("favourite_list", json!({}));
    assert_eq!(list["result"].as_array().unwrap().len(), 2, "{list}");
    assert_eq!(list["result"][1]["kind"], "Note");
    session.ok("favourite_remove", json!({ "target": { "type": "board", "board": board } }));
    assert_eq!(session.ok("favourite_list", json!({}))["result"].as_array().unwrap().len(), 1);
}

#[test]
fn favourites_are_put_in_another_order_over_mcp() {
    let mut session = Session::new();
    let manor = session.project();
    let cellar = session.ok("board_create", json!({ "parent": manor, "name": "Cellar" }))["boards"][0].clone();
    let attic = session.ok("board_create", json!({ "parent": manor, "name": "Attic" }))["boards"][0].clone();
    for board in [json!(manor), cellar.clone(), attic.clone()] {
        session.ok("favourite_add", json!({ "target": { "type": "board", "board": board } }));
    }
    let names = |session: &mut Session| -> Vec<String> {
        let list = session.ok("favourite_list", json!({}));
        list["result"].as_array().unwrap().iter().map(|row| row["name"].as_str().unwrap().to_owned()).collect()
    };
    assert_eq!(names(&mut session), ["Manor", "Cellar", "Attic"]);

    session.ok(
        "favourite_move",
        json!({ "target": { "type": "board", "board": attic }, "before": { "type": "board", "board": manor } }),
    );
    assert_eq!(names(&mut session), ["Attic", "Manor", "Cellar"]);

    session.ok("favourite_move", json!({ "target": { "type": "board", "board": attic } }));
    assert_eq!(names(&mut session), ["Manor", "Cellar", "Attic"], "without `before` it goes last");

    let stranger = session.ok("board_create", json!({ "parent": manor, "name": "Crypt" }))["boards"][0].clone();
    let error = session.fail("favourite_move", json!({ "target": { "type": "board", "board": stranger } }));
    assert!(error.contains("not a favourite"), "{error}");
}

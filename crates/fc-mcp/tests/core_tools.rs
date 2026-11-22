//! The board and item tools that only the tool list mentioned (MCP parity: each Command has an MCP test), each
//! called once with its result checked in the saved workspace.

mod common;

use common::Session;
use fc_core::{ItemKind, project};
use serde_json::json;

fn board_exists(session: &Session, board: u64) -> bool {
    project::load(session.root()).unwrap().unwrap().board(board).is_some()
}

#[test]
fn boards_move_and_delete() {
    let mut session = Session::new();
    let project = session.project();
    let hall = session.ok("board_create", json!({ "parent": project, "name": "Hall" }))["boards"][0].clone();
    let attic = session.ok("board_create", json!({ "parent": project, "name": "Attic" }))["boards"][0].clone();
    session.ok("board_move", json!({ "board": attic, "parent": hall }));
    let ws = project::load(session.root()).unwrap().unwrap();
    assert_eq!(ws.board(attic.as_u64().unwrap()).unwrap().parent, hall.as_u64());
    let error = session.fail("board_move", json!({ "board": hall, "parent": attic }));
    assert!(error.contains("into itself"), "{error}");
    session.ok("board_delete", json!({ "board": hall }));
    assert!(!board_exists(&session, hall.as_u64().unwrap()));
    assert!(!board_exists(&session, attic.as_u64().unwrap()), "its boards go with it");
}

#[test]
fn items_are_drawn_transformed_duplicated_reordered_and_deleted() {
    let mut session = Session::new();
    let board = session.project();
    let points = json!([{ "p": { "x": 0, "y": 0 }, "handle": { "x": 0, "y": 0 } },
                        { "p": { "x": 50, "y": 20 }, "handle": { "x": 0, "y": 0 } }]);
    let path = session.ok("path_create", json!({ "board": board, "points": points }))["items"][0].as_u64().unwrap();
    assert!(matches!(session.item(board, path).kind, ItemKind::Path { .. }));

    let note = session.create(board, json!({ "Note": { "text": "fog" } }));
    let moved = json!({ "board": board, "item": note, "pos": { "x": 300, "y": 40 }, "rotation": 0.5 });
    session.ok("item_transform", moved);
    assert_eq!(session.item(board, note).transform.rotation, 0.5);

    let copy = session.ok("items_duplicate", json!({ "board": board, "items": [note] }))["items"][0].as_u64().unwrap();
    assert!(matches!(session.item(board, copy).kind, ItemKind::Note { .. }));
    session.ok("items_reorder", json!({ "board": board, "items": [path], "to": "front" }));
    let ws = project::load(session.root()).unwrap().unwrap();
    assert_eq!(ws.board(board).unwrap().doc.items.last().unwrap().id, path, "the path is in front");

    let before = session.item_count(board);
    session.ok("items_delete", json!({ "board": board, "items": [copy, path] }));
    assert_eq!(session.item_count(board), before - 2);
}

#[test]
fn cards_go_into_a_wall_and_out_again() {
    let mut session = Session::new();
    let board = session.project();
    let wall = session.create(board, json!({ "Wall": { "title": "Fog" } }));
    let note = session.create(board, json!({ "Note": { "text": "mist" } }));
    session.ok("wall_insert", json!({ "board": board, "wall": wall, "items": [note] }));
    assert_eq!(session.item(board, note).parent, Some(wall));
    session.ok("wall_detach", json!({ "board": board, "items": [note] }));
    assert_eq!(session.item(board, note).parent, None);
}

#[test]
fn links_are_relabelled_and_deleted() {
    let mut session = Session::new();
    let board = session.project();
    let from = session.create(board, json!({ "Note": { "text": "a" } }));
    let to = session.create(board, json!({ "Note": { "text": "b" } }));
    let link = session.ok("link_create", json!({ "board": board, "from": from, "to": to }))["links"][0].clone();
    session.ok("link_update", json!({ "board": board, "link": link, "label": "then" }));
    let ws = project::load(session.root()).unwrap().unwrap();
    assert_eq!(ws.board(board).unwrap().doc.links[0].label, "then");
    session.ok("link_delete", json!({ "board": board, "link": link }));
    assert!(project::load(session.root()).unwrap().unwrap().board(board).unwrap().doc.links.is_empty());
}

#[test]
fn keyframes_are_set_and_removed() {
    let mut session = Session::new();
    let board = session.project();
    let note = session.create(board, json!({ "Note": { "text": "ghost" } }));
    let key = json!({ "board": board, "item": note, "prop": "Opacity", "time": 1.0, "value": 0.2 });
    session.ok("key_set", key);
    let tracks = |session: &Session| {
        let ws = project::load(session.root()).unwrap().unwrap();
        ws.board(board).unwrap().doc.timeline.tracks.iter().map(|track| track.keys.len()).sum::<usize>()
    };
    assert_eq!(tracks(&session), 1);
    session.ok("key_remove", json!({ "board": board, "item": note, "prop": "Opacity", "time": 1.0 }));
    assert_eq!(tracks(&session), 0);
}

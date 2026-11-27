//! Mood board organisation and output over MCP: free walls (DR7.1), zone frames (DR7.6), project export and import
//! (DR14.4), checked in the saved workspace.

mod common;

use common::Session;
use serde_json::json;

fn note_at(session: &mut Session, board: u64, x: f64) -> u64 {
    let args = json!({
        "board": board,
        "kind": { "Note": { "text": "Ghost" } },
        "pos": { "x": x, "y": 0.0 },
        "size": { "x": 100.0, "y": 60.0 }
    });
    session.ok("item_create", args)["items"][0].as_u64().unwrap()
}

#[test]
fn free_wall_create_wraps_items_and_moving_it_moves_them() {
    let mut session = Session::new();
    let board = session.project();
    let note = note_at(&mut session, board, 0.0);
    let created = session.ok("free_wall_create", json!({ "board": board, "items": [note], "title": "Act 1" }));
    let wall = created["items"][0].as_u64().unwrap();
    let wall_item = session.item(board, wall);
    assert!(matches!(&wall_item.kind, fc_core::ItemKind::FreeWall(data) if data.title == "Act 1"));
    let target = json!({ "x": wall_item.transform.pos.x + 50.0, "y": wall_item.transform.pos.y });
    session.ok("items_move", json!({ "board": board, "moves": [{ "item": wall, "pos": target }] }));
    assert_eq!(session.item(board, note).transform.pos.x, 50.0);
}

#[test]
fn free_wall_collapse_theme_and_update_reach_the_saved_board() {
    let mut session = Session::new();
    let board = session.project();
    let note = note_at(&mut session, board, 0.0);
    let wall = session.ok("free_wall_create", json!({ "board": board, "items": [note] }))["items"][0].as_u64().unwrap();
    session.ok("free_wall_collapse", json!({ "board": board, "item": wall, "is_collapsed": true }));
    assert!(session.item(board, note).is_hidden);
    session.ok("free_wall_collapse", json!({ "board": board, "item": wall, "is_collapsed": false }));
    assert!(!session.item(board, note).is_hidden);
    session.ok("free_wall_theme", json!({ "board": board, "walls": [wall], "theme": "pumpkin" }));
    let pumpkin = fc_core::kinds::free_wall::WallTheme::Pumpkin.colors();
    assert_eq!(session.item(board, note).style.fill, pumpkin.note);
    session.ok("free_wall_update", json!({ "board": board, "item": wall, "header": "filled" }));
    let kind = session.item(board, wall).kind;
    let fc_core::ItemKind::FreeWall(data) = kind else { panic!("a free wall") };
    assert_eq!(data.header, fc_core::kinds::free_wall::HeaderStyle::Filled);
    assert_eq!(data.header_color, Some(pumpkin.header));
}

#[test]
fn zone_move_reorders_the_slides() {
    let mut session = Session::new();
    let board = session.project();
    let first = session.create(board, json!({ "Zone": {} }));
    let second = session.create(board, json!({ "Zone": {} }));
    session.ok("zone_move", json!({ "board": board, "item": second, "before": first }));
    let workspace = fc_core::project::load(session.root()).unwrap().unwrap();
    let slides = fc_core::kinds::zone::slides(&workspace.board(board).unwrap().doc);
    assert_eq!(slides, vec![second, first]);
}

#[test]
fn free_wall_tools_refuse_other_kinds() {
    let mut session = Session::new();
    let board = session.project();
    let note = note_at(&mut session, board, 0.0);
    let error = session.fail("free_wall_collapse", json!({ "board": board, "item": note, "is_collapsed": true }));
    assert!(error.contains("not a free wall"), "{error}");
}

#[test]
fn project_export_then_project_import_adds_a_copy_of_the_project() {
    let mut session = Session::new();
    let project = session.project();
    note_at(&mut session, project, 0.0);
    let out = tempfile::tempdir().unwrap();
    let file = out.path().join("manor.fcproject");
    let path = file.display().to_string();
    let summary = session.ok("project_export", json!({ "project": project, "path": path }));
    assert_eq!(summary["boards"], 1);
    assert!(file.is_file());
    let imported = session.ok("project_import", json!({ "path": path, "name": "Manor again" }));
    let new_project = imported["boards"][0].as_u64().unwrap();
    let workspace = fc_core::project::load(session.root()).unwrap().unwrap();
    assert_eq!(workspace.board(new_project).unwrap().name, "Manor again");
    assert_eq!(session.item_count(new_project), 1);
    assert_ne!(new_project, project);
}

#[test]
fn project_import_refuses_a_relative_path_and_a_broken_file() {
    let mut session = Session::new();
    session.project();
    assert!(session.fail("project_import", json!({ "path": "manor.fcproject" })).contains("absolute"));
    let out = tempfile::tempdir().unwrap();
    let file = out.path().join("broken.fcproject");
    std::fs::write(&file, b"not a zip").unwrap();
    session.fail("project_import", json!({ "path": file.display().to_string() }));
}

#[test]
fn present_and_board_export_need_the_running_app() {
    let mut session = Session::new();
    let board = session.project();
    session.fail("present", json!({ "mode": "board" }));
    let path = std::env::temp_dir().join("fc-never-written.png").display().to_string();
    session.fail("board_export", json!({ "board": board, "path": path }));
}

#[test]
fn board_card_remove_keeps_the_design_space_and_board_copy_items_fills_its_tray() {
    let mut session = Session::new();
    let project = session.project();
    let created = session.ok("board_create", json!({ "parent": project, "name": "Poster", "kind": "Design" }));
    let space = created["boards"][0].as_u64().unwrap();
    let card = created["items"][0].as_u64().unwrap();
    let note = note_at(&mut session, project, 900.0);
    let copied = session.ok("board_copy_items", json!({ "from": project, "items": [note], "to": space }));
    assert_eq!(copied["items"].as_array().unwrap().len(), 1);
    session.ok("board_card_remove", json!({ "board": project, "items": [card] }));
    let workspace = fc_core::project::load(session.root()).unwrap().unwrap();
    assert!(workspace.board(space).is_some(), "the space stays");
    assert_eq!(workspace.board(space).unwrap().doc.tray.count(), 1);
    assert_eq!(fc_core::space_card::card_count(&workspace, space), 0);
    assert!(workspace.board(project).unwrap().doc.item(note).is_some(), "the copied note stays");
}

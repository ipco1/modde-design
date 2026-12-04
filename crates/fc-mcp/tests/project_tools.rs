//! The project tools behind the projects dashboard (DR1), called over MCP. Their rules are tested in fc-core
//! (`project_info.rs`, `project_copy.rs`, `project_dashboard.rs`, `view_state.rs`).


use crate::common::Session;
use fc_core::ids::PersonId;
use fc_core::view_state::{BoardCamera, ViewState};
use fc_core::v2;
use fc_mcp::Server;
use serde_json::{Value, json};

#[test]
fn project_duplicate_copies_the_boards_and_returns_the_new_project_first() {
    let mut session = Session::new();
    let manor = session.project();
    let cellar = session.ok("board_create", json!({ "parent": manor, "name": "Cellar" }))["boards"][0].clone();
    let note = session.create(cellar.as_u64().unwrap(), json!({ "Note": { "text": "bones" } }));

    let outcome = session.ok("project_duplicate", json!({ "project": manor, "name": "Manor B" }));

    let copy = outcome["boards"][0].as_u64().unwrap();
    let copied_cellar = outcome["boards"][1].as_u64().unwrap();
    let tree = session.ok("workspace_tree", json!({}));
    let projects: Vec<(u64, &str)> = tree["result"]
        .as_array()
        .unwrap()
        .iter()
        .map(|node| (node["id"].as_u64().unwrap(), node["name"].as_str().unwrap()))
        .collect();
    assert_eq!(projects, vec![(manor, "Manor"), (copy, "Manor B")]);
    assert_eq!(tree["result"][1]["children"][0]["id"], json!(copied_cellar));
    assert!(matches!(session.item(copied_cellar, note).kind, fc_core::ItemKind::Note { text } if text == "bones"));
    assert_eq!(session.item_count(copied_cellar), 1);
    let error = session.fail("project_duplicate", json!({ "project": copied_cellar }));
    assert!(error.contains("not a project"), "{error}");
}

#[test]
fn project_import_sample_adds_the_built_in_project_each_time_it_is_called() {
    let mut session = Session::new();
    let first = session.ok("project_import_sample", json!({}));
    let second = session.ok("project_import_sample", json!({ "name": "Sample for the video" }));

    let first_project = first["boards"][0].as_u64().unwrap();
    let second_project = second["boards"][0].as_u64().unwrap();
    assert_ne!(first_project, second_project);
    let tree = session.ok("workspace_tree", json!({}));
    let projects: Vec<(u64, &str)> = tree["result"]
        .as_array()
        .unwrap()
        .iter()
        .map(|node| (node["id"].as_u64().unwrap(), node["name"].as_str().unwrap()))
        .collect();
    assert_eq!(projects.len(), 2, "{projects:?}");
    assert_eq!(projects[0].0, first_project);
    assert_eq!((projects[1].0, projects[1].1), (second_project, "Sample for the video"));
    // Every board the tool reports is in the workspace, so an agent can open each one.
    for board in first["boards"].as_array().unwrap().iter().chain(second["boards"].as_array().unwrap()) {
        let board = board.as_u64().unwrap();
        let read = session.ok("board_read", json!({ "board": board }));
        assert!(read.is_object(), "board {board}: {read}");
    }
}

#[test]
fn project_list_filters_by_status_and_sorts_like_the_dashboard() {
    let mut session = Session::new();
    let manor = session.project();
    session.ok("project_create", json!({ "name": "Attic" }));
    session.ok("project_update", json!({ "project": manor, "status": "in_progress" }));

    let by_name = session.ok("project_list", json!({ "sort": "name" }));
    let names: Vec<&str> = by_name["result"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap()).collect();
    assert_eq!(names, vec!["Attic", "Manor"]);

    let in_progress = session.ok("project_list", json!({ "statuses": ["in_progress"] }));
    let ids: Vec<u64> = in_progress["result"].as_array().unwrap().iter().map(|p| p["id"].as_u64().unwrap()).collect();
    assert_eq!(ids, vec![manor]);
}

#[test]
fn project_update_moves_a_project_between_drafts_and_projects() {
    let mut session = Session::new();
    let project = session.project();
    session.ok("project_update", json!({ "project": project, "is_draft": true, "status": "in_progress" }));
    let drafts = session.ok("project_list", json!({ "is_draft": true }));
    assert_eq!(drafts["result"][0]["id"], project);
    assert_eq!(drafts["result"][0]["status"], "in_progress");
    let projects = session.ok("project_list", json!({ "is_draft": false }));
    assert_eq!(projects["result"], json!([]));

    session.ok("project_update", json!({ "project": project, "is_draft": false }));
    let projects = session.ok("project_list", json!({ "is_draft": false }));
    assert_eq!(projects["result"][0]["id"], project);
    assert_eq!(projects["result"][0]["status"], "in_progress");
    let drafts = session.ok("project_list", json!({ "is_draft": true }));
    assert_eq!(drafts["result"], json!([]));
}

#[cfg(windows)]
#[test]
fn offline_project_tools_cannot_write_while_the_window_owns_the_lease() {
    let mut session = Session::new();
    let project = session.project();
    let root = session.root().to_owned();
    let mut view = ViewState::default();
    view.person_mut(PersonId::LOCAL).record_open(project, project, 1);
    fc_core::view_state::write(&root, &view.to_json()).unwrap();

    let writer = fc_core::project::WriterLease::acquire(&root).unwrap();
    let args = json!({ "project": project, "is_draft": true });

    let error = session.fail("project_update", args.clone());
    assert!(error.contains("Cannot acquire the workspace writer lease"), "{error}");
    let error = session.fail("recent_remove", json!({ "project": project }));
    assert!(error.contains("Cannot acquire the workspace writer lease"), "{error}");
    let workspace = fc_core::project::load(&root).unwrap().unwrap();
    assert!(!workspace.project_info(project).is_draft);
    assert_eq!(ViewState::load(&root), view);

    drop(writer);
    session.ok("project_update", args);
    session.ok("recent_remove", json!({ "project": project }));
    let workspace = fc_core::project::load(&root).unwrap().unwrap();
    assert!(workspace.project_info(project).is_draft);
}

#[test]
fn recent_remove_takes_a_project_off_the_recent_list_and_keeps_the_others() {
    let mut session = Session::new();
    let manor = session.project();
    let attic = session.ok("project_create", json!({ "name": "Attic" }))["boards"][0].as_u64().unwrap();
    let mut state = ViewState::default();
    let local = state.person_mut(PersonId::LOCAL);
    local.record_open(manor, manor, 1);
    local.record_open(attic, attic, 2);
    fc_core::view_state::write(session.root(), &state.to_json()).unwrap();

    let removed = session.ok("recent_remove", json!({ "project": manor }));

    assert_eq!(removed["removed"], json!(1));
    let read = session.ok("view_state_read", json!({}));
    assert_eq!(read["recent"].as_array().unwrap().len(), 1);
    assert_eq!(read["recent"][0]["target"], json!({ "type": "board", "board": attic }));
    assert_eq!(read["last_project"], json!(attic));
    let error = session.fail("recent_remove", json!({ "project": 9_999 }));
    assert!(error.contains("does not exist"), "{error}");
}

/// Calls a tool that must succeed on an offline server and returns its `structuredContent`.
fn call_ok(server: &mut Server, name: &str, args: Value) -> Value {
    let params = json!({ "name": name, "arguments": args });
    let message = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": params });
    let reply = server.handle(message).expect("a reply");
    assert_eq!(reply["result"]["isError"], false, "{name}: {reply}");
    reply["result"]["structuredContent"].clone()
}

#[test]
fn view_state_read_lists_the_boards_the_user_locked_and_an_agent_can_still_edit_them() {
    let mut session = Session::new();
    let board = session.project();
    let none = session.ok("view_state_read", json!({}));
    assert_eq!(none["locked_boards"], json!([]), "nothing is locked until the user locks a board");

    let mut state = ViewState::default();
    state.person_mut(PersonId::LOCAL).set_locked_boards([board + 40, board]);
    fc_core::view_state::write(session.root(), &state.to_json()).unwrap();

    let read = session.ok("view_state_read", json!({}));
    assert_eq!(read["locked_boards"], json!([board, board + 40]), "sorted, as the app saves them");
    session.create(board, json!({ "Note": { "text": "a lock stops the user's window, not an agent" } }));
    assert_eq!(session.item_count(board), 1);
}

#[test]
fn view_state_read_returns_where_the_user_left_each_project() {
    let dir = tempfile::tempdir().unwrap();
    let mut server = Server::new(dir.path().to_owned(), true);
    let empty = call_ok(&mut server, "view_state_read", json!({}));
    assert_eq!(empty["projects"], json!([]), "nothing saved yet");

    let manor = 7;
    let mut state = ViewState::default();
    let local = state.person_mut(PersonId::LOCAL);
    local.record_open(manor, manor, 5);
    local.set_camera(BoardCamera { board: manor, center: v2(100.0, 50.0), zoom: 0.5 });
    fc_core::view_state::write(dir.path(), &state.to_json()).unwrap();

    let read = call_ok(&mut server, "view_state_read", json!({}));
    assert_eq!(read["last_project"], json!(manor));
    assert_eq!(read["projects"][0]["last_board"], json!(manor));
    assert_eq!(read["cameras"][0]["zoom"], json!(0.5));
    assert_eq!(read["recent"][0]["target"], json!({ "type": "board", "board": manor }));
}

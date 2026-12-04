//! The history and version tools (`history_list`, `history_transaction_undo`, `version_*`), called over MCP with the
//! result checked in the saved project. Their rules are tested in fc-core (`journal/tests.rs`, `versions/tests.rs`).

mod common;

use common::Session;
use serde_json::json;

#[test]
fn history_list_shows_the_turns_and_history_transaction_undo_reverts_one() {
    let mut session = Session::new();
    let board = session.project();
    session.create(board, json!({ "Note": { "text": "first turn" } }));
    session.ok("history_checkpoint", json!({}));
    let second = session.create(board, json!({ "Note": { "text": "second turn" } }));
    session.ok("history_checkpoint", json!({}));

    let rows = session.ok("history_list", json!({}))["result"].clone();
    assert_eq!(rows[0]["author"], json!({ "type": "agent", "client": "kiro" }));
    assert_eq!(rows[0]["commands"][0], json!({ "name": "item_create", "count": 1 }));
    let older_turn = rows[1]["transaction"].clone();

    let report = session.ok("history_transaction_undo", json!({ "transaction": older_turn }));
    assert!(report["reverted"].as_u64().unwrap() > 0, "{report}");
    assert_eq!(session.item_count(board), 1);
    assert!(matches!(session.item(board, second).kind, fc_core::ItemKind::Note { .. }));
    let error = session.fail("history_transaction_undo", json!({ "transaction": 424_242 }));
    assert!(error.contains("isn't in the history"), "{error}");
}

#[test]
fn history_list_answers_for_earlier_sessions_and_filters_by_period_author_kind_and_board() {
    let mut session = Session::new();
    let board = session.project();
    let other = session.ok("board_create", json!({ "parent": board, "name": "Refs" }))["boards"][0].as_u64().unwrap();
    session.ok("history_checkpoint", json!({}));
    let note = session.create(board, json!({ "Note": { "text": "before the restart" } }));
    session.ok("history_checkpoint", json!({}));
    session.ok("items_move", json!({ "board": board, "moves": [{ "item": note, "pos": { "x": 300, "y": 0 } }] }));
    session.ok("history_checkpoint", json!({}));
    session.restart();

    let rows = session.ok("history_list", json!({}))["result"].clone();
    let names: Vec<&str> = rows.as_array().unwrap().iter().map(|row| row["commands"][0]["name"].as_str().unwrap()).collect();
    assert_eq!(names, vec!["items_move", "item_create", "board_create", "project_create"], "saved before the restart");
    assert_eq!(rows[0]["is_undoable"], false, "undo steps don't survive a restart");
    assert_eq!(rows[0]["items"][0], json!({ "board": board, "item": note }));

    let count = |session: &mut Session, filter: serde_json::Value| {
        session.ok("history_list", filter)["result"].as_array().unwrap().len()
    };
    assert_eq!(count(&mut session, json!({ "kinds": ["arrange"] })), 1);
    assert_eq!(count(&mut session, json!({ "kinds": ["create", "board"] })), 3);
    assert_eq!(count(&mut session, json!({ "author": { "type": "agents" } })), 4);
    assert_eq!(count(&mut session, json!({ "author": { "type": "user" } })), 0);
    assert_eq!(count(&mut session, json!({ "board": other })), 1, "board_create changed the new board");
    assert_eq!(count(&mut session, json!({ "since": "2000-01-01", "until": "2999-01-01" })), 4);
    assert_eq!(count(&mut session, json!({ "until": "2000-01-01T00:00" })), 0);
    assert_eq!(count(&mut session, json!({ "limit": 2 })), 2);
    let error = session.fail("history_list", json!({ "since": "last week" }));
    assert!(error.contains("not a time"), "{error}");

    // A new turn after the restart is listed first and can be undone.
    session.create(board, json!({ "Note": { "text": "after" } }));
    session.ok("history_checkpoint", json!({}));
    let rows = session.ok("history_list", json!({}))["result"].clone();
    assert_eq!((rows[0]["is_undoable"].clone(), rows.as_array().unwrap().len()), (json!(true), 5));
}

#[test]
fn an_agent_turn_still_open_when_the_server_stops_is_in_the_record_after_the_restart() {
    let mut session = Session::new();
    let board = session.project();
    session.create(board, json!({ "Note": { "text": "the last thing before the stop" } }));
    // No checkpoint: the turn is still open when the server stops, as when the host closes the connection.
    session.restart();

    let rows = session.ok("history_list", json!({}))["result"].clone();
    assert_eq!(rows[0]["commands"][0], json!({ "name": "item_create", "count": 1 }), "the open turn was saved");
    assert_eq!(rows[0]["author"], json!({ "type": "agent", "client": "kiro" }));
    assert_eq!(rows[0]["is_open"], false, "it is closed now, and can't be undone from a new session");
}

#[test]
fn a_command_that_fails_leaves_no_empty_turn_in_the_history() {
    let mut session = Session::new();
    let board = session.project();
    let before = session.ok("history_list", json!({}))["result"].as_array().unwrap().len();

    session.fail("item_create", json!({ "board": board + 1_000, "kind": { "Note": { "text": "nowhere" } } }));
    session.ok("history_checkpoint", json!({}));

    let after = session.ok("history_list", json!({}))["result"].as_array().unwrap().len();
    assert_eq!(after, before, "a refused command is not a turn");
}

#[test]
fn history_list_answers_what_changed_between_two_dates_from_the_saved_record() {
    use fc_core::Author;
    use fc_core::ids::TransactionId;
    use fc_core::journal::record::{self, RecordEntry, TimeArg, TimePoint};
    use fc_core::journal::{CommandCount, TransactionInfo};

    let mut session = Session::new();
    let board = session.project();
    // Three days of work that earlier sessions saved, each at noon (UTC), long before this test runs.
    let noon = |date: &str| TimePoint::try_from(TimeArg::Text(format!("{date}T12:00"))).unwrap().unix_ms;
    let saved = |id: u64, date: &str, command: &str| RecordEntry {
        info: TransactionInfo {
            transaction: TransactionId(1_000 + id),
            author: Author::Agent { client: "kiro".into() },
            started_ms: noon(date),
            ended_ms: noon(date) + 60_000,
            operation_count: 1,
            commands: vec![CommandCount { name: command.into(), count: 1 }],
            boards: vec![board],
            ..Default::default()
        },
        operations: Vec::new(),
        are_operations_dropped: false,
    };
    let entries = [
        saved(1, "2001-03-01", "item_create"),
        saved(2, "2001-03-02", "items_move"),
        saved(3, "2001-03-03", "items_delete"),
    ];
    record::append(session.root(), &entries).unwrap();
    session.restart();

    let names = |session: &mut Session, filter: serde_json::Value| -> Vec<String> {
        let rows = session.ok("history_list", filter)["result"].clone();
        rows.as_array().unwrap().iter().map(|row| row["commands"][0]["name"].as_str().unwrap().to_owned()).collect()
    };
    let between = names(&mut session, json!({ "since": "2001-03-02", "until": "2001-03-03" }));
    assert_eq!(between, vec!["items_move"], "the second day only");
    let first_two = names(&mut session, json!({ "until": "2001-03-03", "since": "2001-03-01" }));
    assert_eq!(first_two, vec!["items_move", "item_create"], "newest first");
    let after_noon = names(&mut session, json!({ "since": "2001-03-02T12:30", "until": "2001-03-04" }));
    assert_eq!(after_noon, vec!["items_delete"], "the second day's change ended at 12:01, before 12:30");
    let deletes = names(&mut session, json!({ "since": "2001-01-01", "until": "2002-01-01", "kinds": ["delete"] }));
    assert_eq!(deletes, vec!["items_delete"]);
    let on_the_board = names(&mut session, json!({ "until": "2002-01-01", "board": board }));
    assert_eq!(on_the_board.len(), 3, "all three changed this board; the project's own creation is later");
}

#[test]
fn a_saved_version_compares_with_now_and_restores_a_deleted_item() {
    let mut session = Session::new();
    let board = session.project();
    let note = session.create(board, json!({ "Note": { "text": "keep me" } }));
    let saved = session.ok("version_save", json!({ "name": "Before cleanup" }));
    assert_eq!(saved["name"], "Before cleanup");
    let version = saved["id"].clone();
    let listed = session.ok("version_list", json!({}))["result"].clone();
    assert_eq!(listed[0]["id"], version);

    session.ok("items_delete", json!({ "board": board, "items": [note] }));
    let diff = session.ok("version_compare", json!({ "version": version, "project": board }));
    assert_eq!(diff["items_removed"][0]["item"], json!(note));

    session.ok("version_restore", json!({ "version": version, "board": board, "item": note }));
    assert!(matches!(session.item(board, note).kind, fc_core::ItemKind::Note { text } if text == "keep me"));
    let reasons: Vec<String> = session.ok("version_list", json!({}))["result"]
        .as_array()
        .unwrap()
        .iter()
        .map(|version| version["reason"]["type"].as_str().unwrap().to_owned())
        .collect();
    assert!(reasons.contains(&"before_restore".to_owned()), "{reasons:?}");

    let error = session.fail("version_restore", json!({ "version": version }));
    assert!(error.contains("give"), "{error}");
    session.ok("version_delete", json!({ "version": version }));
    assert!(session.fail("version_compare", json!({ "version": version })).contains("does not exist"));
}

#[test]
fn a_version_of_one_board_lists_under_it_compares_there_and_restores_only_that_board() {
    let mut session = Session::new();
    let project = session.project();
    let created = session.ok("board_create", json!({ "parent": project, "name": "Cellar" }));
    let cellar = created["boards"][0].as_u64().unwrap();
    let barrels = session.create(cellar, json!({ "Note": { "text": "barrels" } }));
    let hall = session.create(project, json!({ "Note": { "text": "hall" } }));
    let saved = session.ok("version_save", json!({ "name": "Cellar as is", "board": cellar }));
    assert_eq!(saved["board"], json!(cellar));
    let version = saved["id"].clone();
    session.ok("version_save", json!({ "name": "Whole project" }));

    let of_cellar = session.ok("version_list", json!({ "board": cellar }))["result"].clone();
    assert_eq!(of_cellar.as_array().unwrap().len(), 1);
    assert_eq!(of_cellar[0]["id"], version);
    let whole = session.ok("version_list", json!({}))["result"].clone();
    assert_eq!(whole.as_array().unwrap().len(), 1, "the board's version isn't in the project's list");

    session.ok("items_delete", json!({ "board": cellar, "items": [barrels] }));
    session.ok("items_delete", json!({ "board": project, "items": [hall] }));
    let diff = session.ok("version_compare", json!({ "version": version, "board": cellar }));
    assert_eq!(diff["items_removed"][0]["item"], json!(barrels));
    assert_eq!(diff["items_removed"].as_array().unwrap().len(), 1, "only the Cellar is compared");

    session.ok("version_restore", json!({ "version": version, "board": cellar }));
    assert!(matches!(session.item(cellar, barrels).kind, fc_core::ItemKind::Note { text } if text == "barrels"));
    assert_eq!(session.item_count(project), 1, "the project's own board is untouched: only its Cellar card is left");
    let error = session.fail("version_save", json!({ "name": "x", "board": 99_999 }));
    assert!(error.contains("does not exist"), "{error}");
    let refused = session.fail("version_restore", json!({ "version": version, "project": project }));
    assert!(refused.contains("one board only") || refused.contains("isn't a project"), "{refused}");
}

#[test]
fn restoring_a_project_brings_it_back_after_a_delete() {
    let mut session = Session::new();
    let board = session.project();
    session.create(board, json!({ "Note": { "text": "bones" } }));
    let version = session.ok("version_save", json!({ "name": "Start" }))["id"].clone();
    session.ok("board_delete", json!({ "board": board }));
    session.ok("version_restore", json!({ "version": version, "project": board }));
    assert_eq!(session.item_count(board), 1);
}

#[test]
fn a_big_agent_turn_saves_a_version_of_the_project_before_it() {
    let mut session = Session::new();
    let board = session.project();
    for index in 0..fc_core::versions::BIG_TURN_OPERATIONS {
        session.create(board, json!({ "Note": { "text": format!("note {index}") } }));
    }
    let listed = session.ok("version_list", json!({}))["result"].clone();
    assert_eq!(listed.as_array().unwrap().len(), 1, "{listed}");
    assert_eq!(listed[0]["reason"], json!({ "type": "before_agent_turn", "client": "kiro" }));
    assert_eq!(listed[0]["item_count"], 0, "the project as it was before the turn");
}

#[test]
fn a_version_is_renamed_and_the_rename_keeps_an_automatic_one() {
    let mut session = Session::new();
    let board = session.project();
    session.create(board, json!({ "Note": { "text": "bones" } }));
    let version = session.ok("version_save", json!({ "name": "Start" }))["id"].clone();
    let renamed = session.ok("version_rename", json!({ "version": version, "name": "  Act one  " }));
    assert_eq!(renamed["name"], "Act one");
    let listed = session.ok("version_list", json!({}))["result"].clone();
    assert_eq!(listed[0]["name"], "Act one");
    assert!(session.fail("version_rename", json!({ "version": version, "name": " " })).contains("empty"));
    assert!(session.fail("version_rename", json!({ "version": 1, "name": "x" })).contains("does not exist"));
}

#[test]
fn version_duplicate_adds_the_old_board_beside_the_current_one() {
    let mut session = Session::new();
    let project = session.project();
    let created = session.ok("board_create", json!({ "parent": project, "name": "Cellar" }));
    let cellar = created["boards"][0].as_u64().unwrap();
    let barrels = session.create(cellar, json!({ "Note": { "text": "barrels" } }));
    let version = session.ok("version_save", json!({ "name": "Cellar as is", "board": cellar }))["id"].clone();
    session.ok("items_delete", json!({ "board": cellar, "items": [barrels] }));

    let copied = session.ok("version_duplicate", json!({ "version": version, "board": cellar, "name": "Cellar, old" }));
    let copy = copied["boards"][0].as_u64().unwrap();
    assert_ne!(copy, cellar);
    assert_eq!(session.item_count(cellar), 0, "the current cellar keeps the deletion");
    assert_eq!(session.item_count(copy), 1, "the copy has the barrels back");
    let tree = session.ok("workspace_tree", json!({}));
    assert!(tree.to_string().contains("Cellar, old"), "{tree}");

    let error = session.fail("version_duplicate", json!({ "version": version }));
    assert!(error.contains("give `project`"), "{error}");
    let refused = session.fail("version_duplicate", json!({ "version": version, "project": project }));
    assert!(refused.contains("one board only") || refused.contains("isn't a project"), "{refused}");
}

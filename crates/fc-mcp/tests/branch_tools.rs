//! The branch tools (`branch_*`), called over MCP with the result checked in the saved project. The rules of the
//! three-way comparison are tested in fc-core (`branch/tests.rs`).

mod common;

use common::Session;
use fc_core::ItemKind;
use serde_json::json;

fn is_text(session: &Session, board: u64, item: u64, expected: &str) -> bool {
    matches!(session.item(board, item).kind, ItemKind::Note { text } if text == expected)
}

fn branch_of(session: &mut Session, main: u64, name: &str) -> u64 {
    session.ok("branch_create", json!({ "project": main, "name": name }))["boards"][0].as_u64().unwrap()
}

#[test]
fn a_branch_is_made_changed_reviewed_and_merged() {
    let mut session = Session::new();
    let main = session.project();
    let note = session.create(main, json!({ "Note": { "text": "bones" } }));
    let branch = branch_of(&mut session, main, "Night mode");

    let listed = session.ok("branch_list", json!({}))["result"].clone();
    assert_eq!(listed[0]["name"], "Night mode");
    assert_eq!(listed[0]["main"], main);
    assert_eq!(listed[0]["state"], "open");
    assert_eq!(listed[0]["ahead"], 0);

    session.ok("item_update", json!({ "board": branch, "item": note, "text": "darker" }));
    let review = session.ok("branch_review", json!({ "branch": branch }));
    assert_eq!(review["rows"][0]["unit"], format!("item:{main}:{note}"));
    assert_eq!(review["rows"][0]["branch"], "changed");
    assert_eq!(review["rows"][0]["is_conflict"], false);
    assert_eq!(review["ahead"], 1);

    let merged = session.ok("branch_merge", json!({ "branch": branch }));
    assert!(merged["notes"][0].as_str().unwrap().starts_with("merged into main"), "{merged}");
    assert!(is_text(&session, main, note, "darker"));
    let after = session.ok("branch_list", json!({ "project": main }))["result"].clone();
    assert_eq!((after[0]["state"].as_str(), after[0]["ahead"].as_u64()), (Some("merged"), Some(0)));
}

#[test]
fn main_changes_come_into_the_branch_with_branch_update() {
    let mut session = Session::new();
    let main = session.project();
    let note = session.create(main, json!({ "Note": { "text": "bones" } }));
    let branch = branch_of(&mut session, main, "A");
    session.ok("item_update", json!({ "board": main, "item": note, "text": "main edit" }));
    assert_eq!(session.ok("branch_review", json!({ "branch": branch }))["behind"], 1);
    session.ok("branch_update", json!({ "branch": branch }));
    assert!(is_text(&session, branch, note, "main edit"));
}

#[test]
fn a_conflict_holds_the_merge_until_branch_resolve_and_branch_cancel_drops_it() {
    let mut session = Session::new();
    let main = session.project();
    let note = session.create(main, json!({ "Note": { "text": "bones" } }));
    let branch = branch_of(&mut session, main, "A");
    session.ok("item_update", json!({ "board": main, "item": note, "text": "main's" }));
    session.ok("item_update", json!({ "board": branch, "item": note, "text": "branch's" }));
    let unit = format!("item:{main}:{note}");

    let held = session.ok("branch_merge", json!({ "branch": branch }));
    assert!(held["notes"][0].as_str().unwrap().contains("held"), "{held}");
    assert!(is_text(&session, main, note, "main's"));
    let review = session.ok("branch_review", json!({ "branch": branch }));
    assert_eq!((review["pending"]["op"].as_str(), review["pending"]["missing"].as_u64()), (Some("merge"), Some(1)));
    assert_eq!(review["rows"][0]["is_conflict"], true);

    session.ok("branch_cancel", json!({ "branch": branch }));
    assert!(is_text(&session, main, note, "main's"));
    assert!(is_text(&session, branch, note, "branch's"));
    assert!(session.fail("branch_cancel", json!({ "branch": branch })).contains("nothing is held"));

    session.ok("branch_merge", json!({ "branch": branch }));
    session.ok("branch_resolve", json!({ "branch": branch, "choices": [{ "unit": unit, "keep": "branch" }] }));
    assert!(is_text(&session, main, note, "branch's"));
    assert!(session.fail("branch_resolve", json!({ "branch": branch, "choices": [] })).contains("nothing is held"));
}

#[test]
fn bad_unit_ids_and_non_branches_are_refused() {
    let mut session = Session::new();
    let main = session.project();
    assert!(session.fail("branch_merge", json!({ "branch": main })).contains("not a branch"));
    let branch = branch_of(&mut session, main, "A");
    let error = session.fail("branch_update", json!({ "branch": branch, "choices": [{ "unit": "nope", "keep": "main" }] }));
    assert!(error.contains("not a unit id"), "{error}");
    assert!(session.fail("branch_create", json!({ "project": branch })).contains("branched again"));
}

#[test]
fn rename_archive_and_delete_a_branch() {
    let mut session = Session::new();
    let main = session.project();
    let branch = branch_of(&mut session, main, "A");
    session.ok("branch_rename", json!({ "branch": branch, "name": "Dark" }));
    let listed = session.ok("branch_list", json!({}))["result"].clone();
    assert_eq!(listed[0]["name"], "Dark");

    session.ok("branch_archive", json!({ "branch": branch, "is_archived": true }));
    assert!(session.fail("branch_merge", json!({ "branch": branch })).contains("archived"));
    session.ok("branch_archive", json!({ "branch": branch, "is_archived": false }));

    session.ok("branch_delete", json!({ "branch": branch }));
    assert_eq!(session.ok("branch_list", json!({}))["result"], json!([]));
    let trash = session.ok("trash_list", json!({}))["result"].clone();
    assert!(!trash.as_array().unwrap().is_empty(), "the branch went to the trash");
}

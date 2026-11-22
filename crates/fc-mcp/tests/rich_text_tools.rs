//! The rich text tools over MCP (DR6): toggles by line, the read view, the hashtag setting, and Markdown written
//! with `item_update` read back as structure. The editing rules are tested in fc-core's `richtext`.

mod common;

use common::Session;
use serde_json::json;

fn note_text(session: &Session, board: u64, item: u64) -> String {
    match session.item(board, item).kind {
        fc_core::ItemKind::Note { text } => text,
        other => panic!("not a note: {other:?}"),
    }
}

#[test]
fn check_toggle_ticks_the_box_on_the_line_rich_text_read_names() {
    let mut session = Session::new();
    let board = session.project();
    let note = session.create(board, json!({ "Note": { "text": "# Props\n- [ ] candles" } }));
    let read = session.ok("rich_text_read", json!({ "board": board, "item": note }));
    assert_eq!(read["lines"][1]["kind"], "check");
    assert_eq!(read["lines"][1]["is_on"], false);
    assert_eq!(read["plain_text"], "Props\ncandles");

    session.ok("rich_text_check_toggle", json!({ "board": board, "item": note, "line": 1 }));
    assert_eq!(note_text(&session, board, note), "# Props\n- [x] candles");
    let read = session.ok("rich_text_read", json!({ "board": board, "item": note }));
    assert_eq!(read["lines"][1]["is_on"], true);
}

#[test]
fn fold_toggle_opens_a_toggle_and_a_wrong_line_is_a_tool_error() {
    let mut session = Session::new();
    let board = session.project();
    let note = session.create(board, json!({ "Note": { "text": "::: Secret\nboo\n:::" } }));
    session.ok("rich_text_fold_toggle", json!({ "board": board, "item": note, "line": 0 }));
    assert_eq!(note_text(&session, board, note), ":::+ Secret\nboo\n:::");
    let error = session.fail("rich_text_fold_toggle", json!({ "board": board, "item": note, "line": 1 }));
    assert!(error.contains("not a toggle"), "{error}");
}

#[test]
fn reading_an_item_without_rich_text_is_a_tool_error() {
    let mut session = Session::new();
    let board = session.project();
    let shape = session.create(board, json!("Ellipse"));
    let error = session.fail("rich_text_read", json!({ "board": board, "item": shape }));
    assert!(error.contains("no rich text"), "{error}");
    assert_eq!(session.item_count(board), 1, "reading changes nothing");
}

#[test]
fn project_update_turns_hashtags_on() {
    let mut session = Session::new();
    let project = session.project();
    session.ok("project_update", json!({ "project": project, "uses_hashtags": true }));
    let view = session.ok("board_read", json!({ "board": project }));
    assert_eq!(view["project"]["uses_hashtags"], true, "{view}");
}

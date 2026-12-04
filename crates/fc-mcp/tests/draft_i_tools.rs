//! Tools of Draft's preferences and text work: a note's own text size (`item_update`), the language and region
//! preferences (`prefs_set`, live only: checked through its schema and its offline refusal) and a picture block in a
//! page's text (`page_update`).

mod common;

use common::Session;
use fc_core::ItemKind;
use fc_mcp::NOT_RUNNING;
use serde_json::json;

fn schema_of(session: &mut Session, tool: &str) -> serde_json::Value {
    let listed = session.rpc("tools/list", json!({}));
    let found = listed["result"]["tools"].as_array().unwrap().iter().find(|listed| listed["name"] == tool).cloned();
    found.unwrap_or_else(|| panic!("{tool} is not listed"))["inputSchema"].clone()
}

#[test]
fn item_update_sets_a_notes_text_size_and_the_standard_size_clears_it() {
    let mut session = Session::new();
    let board = session.project();
    let note = session.create(board, json!({ "Note": { "text": "Fog on the moor" } }));
    assert_eq!(session.item(board, note).font_size, None);

    session.ok("item_update", json!({ "board": board, "item": note, "font_size": 28 }));
    assert_eq!(session.item(board, note).font_size, Some(28.0));
    let read = session.ok("board_read", json!({ "board": board, "ids": [note] }));
    assert_eq!(read["items"][0]["font_size"], json!(28.0), "an agent reads the size back: {read}");

    session.ok("item_update", json!({ "board": board, "item": note, "font_size": 14 }));
    assert_eq!(session.item(board, note).font_size, None, "14 is the standard size");
    let read = session.ok("board_read", json!({ "board": board, "ids": [note] }));
    assert!(read["items"][0].get("font_size").is_none(), "{read}");
}

#[test]
fn a_note_text_size_outside_the_range_is_a_tool_error_that_names_the_range() {
    let mut session = Session::new();
    let board = session.project();
    let note = session.create(board, json!({ "Note": { "text": "Fog" } }));
    session.ok("item_update", json!({ "board": board, "item": note, "font_size": 20 }));
    for size in [json!(2), json!(500), json!(-1), json!(0)] {
        let refusal = session.fail("item_update", json!({ "board": board, "item": note, "font_size": size }));
        assert!(refusal.contains("8") && refusal.contains("96"), "{refusal}");
    }
    assert_eq!(session.item(board, note).font_size, Some(20.0), "a refusal leaves the size as it was");
}

#[test]
fn a_text_label_keeps_its_own_font_size_rules_and_a_kind_without_one_refuses_it() {
    let mut session = Session::new();
    let board = session.project();
    let label = session.create(board, json!({ "Text": { "text": "Cellar", "font_size": 20.0 } }));
    session.ok("item_update", json!({ "board": board, "item": label, "font_size": 5000 }));
    let ItemKind::Text { font_size, .. } = session.item(board, label).kind else { panic!("not a text label") };
    assert_eq!(font_size, 1000.0, "a text label's size is clamped, as before");
    let wall = session.create(board, json!({ "Wall": { "title": "Walls" } }));
    let refusal = session.fail("item_update", json!({ "board": board, "item": wall, "font_size": 20 }));
    assert!(refusal.contains("font_size"), "{refusal}");
}

#[test]
fn item_update_describes_the_note_text_size_for_the_agent() {
    let mut session = Session::new();
    let schema = schema_of(&mut session, "item_update");
    let description = schema["properties"]["font_size"]["description"].as_str().unwrap_or_default();
    assert!(description.contains("note") && description.contains("8"), "{description}");
}

#[test]
fn prefs_set_offers_the_language_the_number_format_and_the_default_currency() {
    let mut session = Session::new();
    let schema = schema_of(&mut session, "prefs_set").to_string();
    for word in ["language", "spanish", "number_format", "point_decimal", "comma_decimal", "currency"] {
        assert!(schema.contains(word), "{word} in {schema}");
    }
    let args = json!({ "language": "spanish", "number_format": "comma_decimal", "currency": "COP" });
    assert_eq!(session.fail("prefs_set", args), NOT_RUNNING, "the preferences live in the running app");
}

#[test]
fn a_picture_block_is_part_of_a_pages_text_and_comes_back_as_written() {
    let mut session = Session::new();
    let board = session.project();
    let page = session.create(board, json!({ "Page": { "title": "Moor" } }));
    let content = "Before\n![Sunset on the moor](asset:ab12cd.png)\nAfter";
    session.ok("page_update", json!({ "board": board, "item": page, "content": content }));
    let ItemKind::Page(stored) = session.item(board, page).kind else { panic!("not a page") };
    assert_eq!(stored.content, content, "the picture line is kept as the agent wrote it");
}

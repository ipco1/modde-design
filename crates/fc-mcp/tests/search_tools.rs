//! The search tools over MCP (DR12): `search` across projects with filters and links, `item_describe` for images,
//! recents from the view state, and `search_open` needing the app. The ranking rules are tested in fc-core's
//! `search` module.

mod common;

use common::Session;
use serde_json::json;

#[test]
fn search_finds_item_text_with_its_board_path_and_snippet() {
    let mut session = Session::new();
    let board = session.project();
    let note = session.create(board, json!({ "Note": { "text": "The **fog machine** hums" } }));
    let found = session.ok("search", json!({ "query": "machine fog" }));
    assert_eq!(found["total"], 1, "{found}");
    let hit = &found["hits"][0];
    assert_eq!((hit["board"].as_u64(), hit["item"].as_u64()), (Some(board), Some(note)));
    assert_eq!(hit["kind"], "Note");
    assert_eq!(hit["path"][0]["name"], "Manor");
    assert_eq!(hit["snippet"], "The fog machine hums");
    assert_eq!(hit["highlights"][0], json!({ "start": 4, "end": 7 }));
    assert_eq!(hit["link"], format!("fc://item/{board}/{note}"));
    assert_eq!(found["link"], "fc://search?q=machine+fog");
}

#[test]
fn search_filters_by_kind_and_sorts_by_last_changed() {
    let mut session = Session::new();
    let board = session.project();
    let first = session.create(board, json!({ "Note": { "text": "ghost one" } }));
    let todo = session.create(board, json!({ "Todo": { "title": "Ghost list", "tasks": [{ "text": "call the ghost" }] } }));
    let notes = session.ok("search", json!({ "query": "ghost", "kinds": ["note"] }));
    assert_eq!(notes["hits"].as_array().unwrap().len(), 1, "{notes}");
    assert_eq!(notes["hits"][0]["item"].as_u64(), Some(first));
    let newest = session.ok("search", json!({ "query": "ghost", "sort": "last_changed" }));
    assert_eq!(newest["hits"][0]["item"].as_u64(), Some(todo), "{newest}");
}

#[test]
fn item_describe_lets_search_find_an_image_by_what_it_shows() {
    let mut session = Session::new();
    let board = session.project();
    let photo = session.create(board, json!({ "Media": { "asset": "abc.jpg", "media": "Image" } }));
    let undescribed = session.ok("search", json!({ "kinds": ["Image"], "is_described": false }));
    assert_eq!(undescribed["hits"][0]["item"].as_u64(), Some(photo));
    let args = json!({ "board": board, "item": photo, "text": "Children on a beach at sunset", "tags": ["#film"] });
    session.ok("item_describe", args);
    let stored = session.item(board, photo).description.unwrap();
    assert_eq!(stored.tags, vec!["film".to_owned()]);
    let found = session.ok("search", json!({ "query": "sunset beach" }));
    assert_eq!(found["hits"][0]["item"].as_u64(), Some(photo), "{found}");
    assert_eq!(found["hits"][0]["field"], "description");
    let too_long = json!({ "board": board, "item": photo, "text": "a".repeat(3_000) });
    assert!(session.fail("item_describe", too_long).contains("at most"));
    assert_eq!(session.item_count(board), 1, "describing adds nothing");
}

#[test]
fn an_empty_search_lists_recents_from_the_view_state() {
    let mut session = Session::new();
    let board = session.project();
    let state = json!({ "people": [{ "person": 0, "recent": [{ "target": { "type": "board", "board": board }, "at_ms": 7 }] }] });
    std::fs::write(session.root().join("view-state.json"), state.to_string()).unwrap();
    let recents = session.ok("search", json!({}));
    assert_eq!(recents["is_recent"], true, "{recents}");
    assert_eq!(recents["hits"][0]["board"].as_u64(), Some(board));
    assert_eq!(recents["hits"][0]["seen_at_ms"], 7);
}

#[test]
fn search_open_needs_the_running_app() {
    let mut session = Session::new();
    session.project();
    let error = session.fail("search_open", json!({ "query": "fog" }));
    assert!(error.contains("isn't running"), "{error}");
}

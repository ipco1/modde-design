//! `tray_add` and `tray_clip` over MCP (DR15.1): clips from the web go straight into a board's Unsorted tray. The
//! rules of the command are tested in fc-core (`tray/tests.rs`); the pages and pictures are fetched with fc-net, so
//! these tests clip without previews and refuse the one picture they ask for (an address on this computer).

mod common;

use common::Session;
use fc_core::project;
use serde_json::json;

/// The tray items of `board` as saved in the project.
fn tray_items(session: &Session, board: u64) -> Vec<fc_core::Item> {
    let ws = project::load(session.root()).unwrap().unwrap();
    ws.board(board).unwrap().doc.tray.items.clone()
}

#[test]
fn tray_add_makes_items_in_the_tray_with_their_credit_and_none_on_the_canvas() {
    let mut session = Session::new();
    let board = session.project();
    let origin = json!({ "url": "https://example.com/post", "site": "example.com" });
    let items = json!([
        { "kind": { "Note": { "text": "Fog" } }, "name": "Fog notes", "origin": origin },
        { "kind": { "Bookmark": { "url": "https://example.com/post" } } },
    ]);
    let outcome = session.ok("tray_add", json!({ "board": board, "items": items }));
    assert_eq!(outcome["items"].as_array().unwrap().len(), 2);
    assert_eq!(session.ok("tray_read", json!({ "board": board }))["count"], 2);
    assert_eq!(session.item_count(board), 0, "nothing was put on the canvas");
    let saved = tray_items(&session, board);
    assert_eq!(saved[0].name, "Fog notes");
    assert_eq!(saved[0].origin.as_ref().map(|origin| origin.site.as_str()), Some("example.com"));
}

#[test]
fn tray_add_refuses_a_bad_item_with_its_position_and_adds_none() {
    let mut session = Session::new();
    let board = session.project();
    let items = json!([
        { "kind": { "Note": { "text": "Fog" } } },
        { "kind": { "Media": { "asset": "../../workspace.json", "media": "Image" } } },
    ]);
    let error = session.fail("tray_add", json!({ "board": board, "items": items }));
    assert!(error.contains("item 2") && error.contains("not an asset id"), "{error}");
    assert_eq!(session.ok("tray_read", json!({ "board": board }))["count"], 0);
    let wall = json!([{ "kind": { "Wall": { "title": "Mood" } } }]);
    assert!(session.fail("tray_add", json!({ "board": board, "items": wall })).contains("can't be made in the tray"));
}

#[test]
fn tray_clip_puts_a_page_and_selected_text_in_the_tray_with_the_pages_title_and_credit() {
    let mut session = Session::new();
    let board = session.project();
    let clips = json!([
        { "type": "page", "url": "https://example.com/post", "title": "  Fog in the cellar  " },
        {
            "type": "text", "text": "Fog rolls in at dusk",
            "page_url": "https://example.com/post", "page_title": "Fog post",
        },
    ]);
    let clipped = session.ok("tray_clip", json!({ "board": board, "clips": clips, "fetch_previews": false }));
    assert_eq!(clipped["items"].as_array().unwrap().len(), 2, "{clipped}");
    assert!(clipped.get("skipped").is_none(), "{clipped}");

    let saved = tray_items(&session, board);
    let fc_core::ItemKind::Bookmark(bookmark) = &saved[0].kind else { panic!("{:?}", saved[0].kind) };
    assert_eq!((bookmark.url.as_str(), bookmark.title.as_str()), ("https://example.com/post", "Fog in the cellar"));
    assert!(matches!(&saved[1].kind, fc_core::ItemKind::Note { text } if text.contains("Fog rolls in")));
    assert_eq!(saved[1].name, "Fog post");
    assert_eq!(saved[1].origin.as_ref().map(|origin| origin.url.as_str()), Some("https://example.com/post"));
    assert_eq!(session.item_count(board), 0, "nothing was put on the canvas");
}

#[test]
fn a_clip_that_cannot_be_made_is_skipped_with_its_reason_and_the_others_are_added() {
    let mut session = Session::new();
    let board = session.project();
    let clips = json!([
        { "type": "text", "text": "   " },
        { "type": "page", "url": "ftp://example.com/file" },
        { "type": "image", "url": "http://127.0.0.1/a.png" },
        { "type": "text", "text": "Fog", "page_url": "javascript:alert(1)" },
        { "type": "text", "text": "Mist" },
    ]);
    let clipped = session.ok("tray_clip", json!({ "board": board, "clips": clips, "fetch_previews": false }));
    assert_eq!(clipped["items"].as_array().unwrap().len(), 1, "{clipped}");
    let skipped = clipped["skipped"].as_array().unwrap();
    let indexes: Vec<u64> = skipped.iter().map(|one| one["index"].as_u64().unwrap()).collect();
    assert_eq!(indexes, [0, 1, 2, 3]);
    assert!(skipped[0]["reason"].as_str().unwrap().contains("empty"));
    assert!(skipped[1]["reason"].as_str().unwrap().contains("not an http or https URL"));
    assert_eq!(skipped[2]["what"], "image http://127.0.0.1/a.png");
    assert!(skipped[3]["reason"].as_str().unwrap().contains("not an http or https URL"));
    assert_eq!(session.ok("tray_read", json!({ "board": board }))["count"], 1);
}

#[test]
fn a_clip_of_nothing_a_missing_board_or_too_many_clips_is_an_error() {
    let mut session = Session::new();
    let board = session.project();
    let nothing = session.fail("tray_clip", json!({ "board": board, "clips": [] }));
    assert!(nothing.contains("nothing to clip"), "{nothing}");
    let all_bad = json!([{ "type": "page", "url": "nope" }, { "type": "text", "text": "" }]);
    let error = session.fail("tray_clip", json!({ "board": board, "clips": all_bad }));
    assert!(error.contains("nothing was clipped"), "{error}");
    let page = json!([{ "type": "page", "url": "https://example.com" }]);
    assert!(session.fail("tray_clip", json!({ "board": 9999, "clips": page })).contains("does not exist"));
    let many: Vec<_> = (0..51).map(|n| json!({ "type": "text", "text": format!("note {n}") })).collect();
    assert!(session.fail("tray_clip", json!({ "board": board, "clips": many })).contains("at most 50"));
    assert_eq!(session.ok("tray_read", json!({ "board": board }))["count"], 0);
}

#[test]
fn hostile_clips_are_refused_without_a_crash() {
    let mut session = Session::new();
    let board = session.project();
    let hostile = json!([
        { "type": "text", "text": "x".repeat(150_000) },
        { "type": "page", "url": format!("https://example.com/{}", "a".repeat(10_000)) },
        { "type": "page", "url": "https://exa mple.com" },
        { "type": "image", "url": "file:///etc/passwd" },
        { "type": "text", "text": "ok", "page_url": "https://é.example/ü" },
    ]);
    let clipped = session.ok("tray_clip", json!({ "board": board, "clips": hostile, "fetch_previews": false }));
    // The text that is too long and the address that isn't a web one are refused; every clip is either made or
    // reported, none is lost and none crashes.
    let skipped = clipped["skipped"].as_array().unwrap();
    let skipped_indexes: Vec<u64> = skipped.iter().map(|one| one["index"].as_u64().unwrap()).collect();
    assert!(skipped_indexes.contains(&0) && skipped_indexes.contains(&3), "{clipped}");
    assert_eq!(clipped["items"].as_array().unwrap().len() + skipped.len(), 5, "{clipped}");
    let unknown = session.fail("tray_clip", json!({ "board": board, "clips": [{ "type": "script", "src": "x" }] }));
    assert!(!unknown.is_empty());
}

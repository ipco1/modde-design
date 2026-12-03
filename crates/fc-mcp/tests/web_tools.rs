//! `url_add`, `bookmark_preview_fetch`, `map_preview_fetch`, `media_import` from a URL, `item_update`'s origin and
//! the image bank (`image_bank_search`, `image_bank_add`), over MCP. These tests never reach the internet: previews are skipped or aimed at this computer, which
//! fc-net refuses. The real fetches are checked by fc-net's ignored test.

mod common;

use common::Session;
use fc_core::ItemKind;
use serde_json::json;

#[test]
fn url_add_makes_a_link_card_a_web_video_or_a_map_from_the_url() {
    let mut session = Session::new();
    let board = session.project();
    let add = |url: &str| json!({ "board": board, "url": url, "fetch_preview": false });

    let page = session.ok("url_add", add("https://www.example.com/post"));
    assert_eq!(page["kind"], "Link");
    let item = session.item(board, page["items"][0].as_u64().unwrap());
    assert!(matches!(item.kind, ItemKind::Bookmark(bookmark) if bookmark.domain == "example.com"));

    let video = session.ok("url_add", add("https://youtu.be/dQw4w9WgXcQ"));
    assert_eq!(video["kind"], "Web video");

    let url = "https://www.google.com/maps/place/Big+Ben/@51.5007,-0.1246,17z";
    let map = session.ok("url_add", add(url));
    assert_eq!((&map["kind"], &map["is_preview_fetched"]), (&json!("Map"), &json!(false)));
    let item = session.item(board, map["items"][0].as_u64().unwrap());
    let ItemKind::Map(place) = item.kind else { panic!("{:?}", item.kind) };
    assert_eq!(place.name, "Big Ben");
    assert_eq!(place.location.map(|point| point.latitude), Some(51.5007));

    let error = session.fail("url_add", add("javascript:alert(1)"));
    assert!(error.contains("not an http or https URL"), "{error}");
}

#[test]
fn a_preview_that_cant_be_fetched_leaves_the_bare_link_card() {
    let mut session = Session::new();
    let board = session.project();
    let added = session.ok("url_add", json!({ "board": board, "url": "http://127.0.0.1:9/page" }));
    assert_eq!(added["is_preview_fetched"], false);
    let reason = added["preview_error"].as_str().unwrap();
    assert!(reason.contains("this computer"), "{reason}");
    assert_eq!(session.item_count(board), 1);
}

#[test]
fn an_image_url_that_cant_be_downloaded_becomes_a_link_to_it() {
    let mut session = Session::new();
    let board = session.project();
    let added = session.ok("url_add", json!({ "board": board, "url": "http://127.0.0.1:9/cat.png" }));
    assert_eq!(added["kind"], "Link");
    assert!(added["preview_error"].as_str().unwrap().contains("this computer"), "{added}");
}

#[test]
fn media_import_skips_a_url_it_may_not_download() {
    let mut session = Session::new();
    let board = session.project();
    let files = json!([{ "url": "http://192.168.1.1/cat.png" }]);
    let error = session.fail("media_import", json!({ "board": board, "files": files }));
    assert!(error.contains("cat.png") && error.contains("local network"), "{error}");
}

#[test]
fn preview_fetches_check_the_card_kind_and_what_there_is_to_look_up() {
    let mut session = Session::new();
    let board = session.project();
    let note = session.create(board, json!({ "Note": { "text": "boo" } }));
    let error = session.fail("bookmark_preview_fetch", json!({ "board": board, "item": note }));
    assert!(error.contains("not a link card"), "{error}");

    let link = session.create(board, json!({ "Bookmark": { "url": "http://localhost:9/" } }));
    let error = session.fail("bookmark_preview_fetch", json!({ "board": board, "item": link }));
    assert!(error.contains("this computer"), "{error}");

    let map = session.create(board, json!({ "Map": { "name": "Somewhere" } }));
    let error = session.fail("map_preview_fetch", json!({ "board": board, "item": map }));
    assert!(error.contains("no link or coordinates"), "{error}");
}

#[test]
fn item_update_sets_where_an_item_came_from() {
    let mut session = Session::new();
    let board = session.project();
    let image = session.create(board, json!({ "Media": { "asset": "a.png", "media": "Image" } }));
    let origin = json!({ "url": "https://example.com/a.png", "site": "example.com" });
    session.ok("item_update", json!({ "board": board, "item": image, "origin": origin }));
    let found = session.item(board, image).origin.unwrap();
    assert_eq!(found.attribution(), "From example.com");
    session.ok("item_update", json!({ "board": board, "item": image, "origin": null }));
    assert_eq!(session.item(board, image).origin, None);
}

#[test]
fn the_image_bank_refuses_bad_searches_and_ids_before_reaching_the_web() {
    let mut session = Session::new();
    let board = session.project();
    let error = session.fail("image_bank_search", json!({ "query": "   " }));
    assert!(error.contains("type what to search for"), "{error}");
    let error = session.fail("image_bank_search", json!({ "query": "fog", "page": 99 }));
    assert!(error.contains("page must be between"), "{error}");
    let error = session.fail("image_bank_add", json!({ "board": board, "image": "../etc/passwd" }));
    assert!(error.contains("not an image bank id"), "{error}");
    let error = session.fail("image_bank_add", json!({ "board": 999, "image": "64258c79" }));
    assert!(error.contains("board 999 does not exist"), "{error}");
    assert_eq!(session.item_count(board), 0);
}

#[test]
fn the_image_bank_search_schema_offers_the_licence_and_shape_filters() {
    let mut session = Session::new();
    let tools = session.rpc("tools/list", json!({}));
    let search = tools["result"]["tools"].as_array().unwrap().iter().find(|tool| tool["name"] == "image_bank_search");
    let schema = &search.expect("the tool is listed")["inputSchema"];
    assert_eq!(schema["properties"]["commercial_use"]["type"], "boolean");
    assert!(schema["properties"]["orientation"].is_object());
    let shapes = schema["$defs"]["BankOrientation"].to_string();
    for shape in ["landscape", "portrait", "square"] {
        assert!(shapes.contains(shape), "{shape} missing from {shapes}");
    }
}

#[test]
fn the_image_bank_refuses_an_unknown_shape_and_still_checks_the_search_with_filters_on() {
    let mut session = Session::new();
    let error = session.fail("image_bank_search", json!({ "query": "fog", "orientation": "diagonal" }));
    assert!(error.contains("diagonal") || error.contains("variant"), "{error}");
    let filtered = json!({ "query": "   ", "commercial_use": true, "orientation": "portrait" });
    let error = session.fail("image_bank_search", filtered);
    assert!(error.contains("type what to search for"), "{error}");
}

/// Real search and add, for a manual check: `cargo test -p fc-mcp --test web_tools -- --ignored`.
#[test]
#[ignore = "needs the internet"]
fn an_image_from_the_bank_lands_on_the_board_with_its_credit() {
    let mut session = Session::new();
    let board = session.project();
    let found = session.ok("image_bank_search", json!({ "query": "haunted house" }));
    let commercial = session.ok("image_bank_search", json!({ "query": "haunted house", "commercial_use": true }));
    for image in commercial["images"].as_array().unwrap() {
        assert!(!image["license"].as_str().unwrap().contains("NC"), "{image}");
    }
    let id = found["images"][0]["id"].as_str().unwrap().to_owned();
    let added = session.ok("image_bank_add", json!({ "board": board, "image": id }));
    assert!(added["attribution"].as_str().unwrap().contains("via Openverse"), "{added}");
    let item = session.item(board, added["items"][0].as_u64().unwrap());
    assert!(matches!(item.kind, ItemKind::Media { .. }));
    assert!(item.origin.unwrap().site.ends_with("via Openverse"));
}

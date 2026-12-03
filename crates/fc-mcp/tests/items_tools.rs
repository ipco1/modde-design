//! The copy and paste and synced-copy tools (`items_copy`, `items_paste`, `items_paste_text`, `items_paste_style`,
//! `items_synced_copy`, `items_unsync`), called over MCP with the result checked in the saved workspace. Their
//! rules are tested in fc-core (`items/tests.rs`).

mod common;

use common::Session;
use fc_core::ItemKind;
use serde_json::json;

fn note_text(session: &Session, board: u64, item: u64) -> String {
    match session.item(board, item).kind {
        ItemKind::Note { text } => text,
        other => panic!("not a note: {other:?}"),
    }
}

#[test]
fn items_copy_then_items_paste_puts_a_copy_on_another_board() {
    let mut session = Session::new();
    let board = session.project();
    let cellar = session.ok("board_create", json!({ "parent": board, "name": "Cellar" }))["boards"][0].as_u64().unwrap();
    let note = session.create(board, json!({ "Note": { "text": "bones" } }));

    let clip = session.ok("items_copy", json!({ "board": board, "items": [note] }));
    assert_eq!(clip["items"].as_array().unwrap().len(), 1, "{clip}");
    let outcome = session.ok("items_paste", json!({ "board": cellar, "clip": clip, "at": { "x": 0, "y": 0 } }));

    let pasted = outcome["items"][0].as_u64().unwrap();
    assert_eq!(session.item_count(cellar), 1);
    assert_eq!(note_text(&session, cellar, pasted), "bones");
    assert_eq!(session.item(cellar, pasted).transform.pos, fc_core::v2(0.0, 0.0));
    assert_eq!(note_text(&session, board, note), "bones", "copying leaves the original");
    let error = session.fail("items_copy", json!({ "board": board, "items": [999] }));
    assert!(error.contains("does not exist"), "{error}");
}

#[test]
fn items_paste_text_turns_a_maps_link_into_a_map_card() {
    let mut session = Session::new();
    let board = session.project();
    let url = "https://www.google.com/maps/place/Bran+Castle/@45.5149,25.3672,17z";
    let outcome = session.ok("items_paste_text", json!({ "board": board, "text": url }));
    let item = session.item(board, outcome["items"][0].as_u64().unwrap());
    assert!(matches!(item.kind, ItemKind::Map(place) if place.name == "Bran Castle"));
}

#[test]
fn items_paste_style_copies_a_fill_onto_other_items() {
    let mut session = Session::new();
    let board = session.project();
    let source = session.create(board, json!({ "Note": { "text": "red" } }));
    let target = session.create(board, json!("Ellipse"));
    session.ok("item_style", json!({ "board": board, "item": source, "fill": [200, 30, 30, 255] }));
    let style = serde_json::to_value(session.item(board, source).style).unwrap();
    session.ok("items_paste_style", json!({ "board": board, "items": [target], "style": style }));
    assert_eq!(session.item(board, target).style.fill, fc_core::Rgba([200, 30, 30, 255]));
}

#[test]
fn design_clipboard_paste_and_properties_round_trip_their_payloads() {
    let mut session = Session::new();
    let project = session.project();
    let board = session.ok("board_create", json!({
        "parent": project, "name": "Screens", "kind": "Design",
    }))["boards"][0].as_u64().unwrap();
    let fixture = session.ok("design_apply", json!({
        "board": board, "ops": [
            {"op": "insert", "node": {"type": "rect", "key": "badge", "width": 80, "height": 40, "fill": "#264CB2"}},
            {"op": "insert", "node": {"type": "rect", "key": "target", "x": 400, "width": 44, "height": 32}},
        ],
    }));
    let badge = fixture["names"]["badge"].as_u64().unwrap();
    let target = fixture["names"]["target"].as_u64().unwrap();
    let clip = session.ok("items_copy", json!({"board": board, "items": [badge]}));
    let pasted = session.ok("items_design_paste", json!({
        "board": board, "source_board": board, "clip": clip, "placement": {"type": "over", "items": [target]},
    }));
    let pasted = pasted["items"][0].as_u64().unwrap();
    assert_ne!(pasted, target);
    let before = session.item(board, target);
    assert_eq!(session.item(board, pasted).transform.pos, before.transform.pos);
    session.ok("history_checkpoint", json!({}));
    let properties = session.ok("items_copy_properties", json!({"board": board, "item": badge}));
    session.ok("items_paste_properties", json!({
        "board": board, "items": [target], "properties": properties, "section": "paint",
    }));
    let after = session.item(board, target);
    assert_eq!(after.style.fill, fc_core::Rgba([38, 76, 178, 255]));
    assert_eq!(after.transform, before.transform);
    session.ok("history_undo", json!({}));
    assert_eq!(session.item(board, target).style, before.style);
}

#[test]
fn items_synced_copy_shares_edits_until_items_unsync() {
    let mut session = Session::new();
    let board = session.project();
    let original = session.create(board, json!({ "Note": { "text": "shared" } }));
    let copy = session.ok("items_synced_copy", json!({ "board": board, "items": [original] }))["items"][0].clone();
    let copy = copy.as_u64().unwrap();

    session.ok("item_update", json!({ "board": board, "item": copy, "text": "edited in the copy" }));
    assert_eq!(note_text(&session, board, original), "edited in the copy");

    session.ok("items_unsync", json!({ "board": board, "items": [copy] }));
    session.ok("item_update", json!({ "board": board, "item": copy, "text": "only mine" }));
    assert_eq!(note_text(&session, board, original), "edited in the copy");
    assert!(session.item(board, original).synced.is_none());
}

#[test]
fn items_paste_text_turns_svg_markup_into_the_sanitised_image_card_a_file_makes() {
    let mut session = Session::new();
    let board = session.project();
    let markup = r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20" onload="x()"><script>x()</script><rect width="40" height="20"/></svg>"#;
    let pasted = session.ok("items_paste_text", json!({ "board": board, "text": markup, "at": { "x": 10, "y": 20 } }));
    let card = pasted["items"][0].as_u64().expect("the new card");
    let item = session.item(board, card);
    let fc_core::ItemKind::Media { asset, media } = item.kind else { panic!("not an image card") };
    assert_eq!(media, fc_core::MediaKind::Image);
    let stored = std::fs::read_to_string(session.root().join("assets").join(&asset)).unwrap();
    assert!(stored.contains("<rect") && !stored.contains("script") && !stored.contains("onload"), "{stored}");
    let note = session.ok("items_paste_text", json!({ "board": board, "text": "<svg is not closed" }));
    let note = note["items"][0].as_u64().unwrap();
    assert!(matches!(session.item(board, note).kind, fc_core::ItemKind::Note { .. }), "other text is still a note");
}

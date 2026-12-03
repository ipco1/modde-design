//! Text styles made from a text, deleted, and a missing font replaced across a board (E12.2, H1.2, H1.5, H1.7,
//! E7.5), through `variables_set`, `design_apply`, `variables_read` and `variables_replace_font`. The rules are
//! tested in fc-core (`variables/text_style_tests.rs`).

mod common;

use common::Session;
use serde_json::json;

fn design_space(session: &mut Session) -> u64 {
    let project = session.project();
    let space = session.ok("board_create", json!({ "parent": project, "name": "App", "kind": "Design" }));
    space["boards"][0].as_u64().unwrap()
}

#[test]
fn a_style_made_from_a_text_follows_edits_and_deleting_it_keeps_the_texts_look() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let ops = json!([
        { "op": "insert", "node": { "type": "text", "key": "title", "text": "Hello", "font_size": 30,
          "font_weight": 700 } },
        { "op": "insert", "node": { "type": "text", "key": "copy", "text": "World" } }
    ]);
    let applied = session.ok("design_apply", json!({ "board": space, "ops": ops }));
    let (title, copy) = (applied["names"]["title"].as_u64().unwrap(), applied["names"]["copy"].as_u64().unwrap());
    session.ok("variables_set", json!({ "board": space, "text_styles": [{ "name": "heading", "from_item": title }] }));
    let read = session.ok("variables_read", json!({ "board": space }));
    let style = &read["text_styles"][0];
    assert_eq!(style["name"], "heading");
    assert_eq!((style["font_size"].as_f64(), style["font_weight"].as_u64()), (Some(30.0), Some(700)));

    let bind = json!([{ "op": "update", "node": copy, "text_style": "heading" }]);
    session.ok("design_apply", json!({ "board": space, "ops": bind }));
    session.ok("variables_set", json!({ "board": space, "text_styles": [{ "name": "heading", "font_size": 44 }] }));
    let tree = session.ok("design_read", json!({ "board": space, "fields": ["text"] }));
    let size_of = |id: u64| {
        let node = tree["nodes"].as_array().unwrap().iter().find(|node| node["id"] == id).unwrap();
        node["text"]["font_size"].as_f64().unwrap()
    };
    assert_eq!(size_of(copy), 44.0, "edited style reaches the bound text");

    session.ok("variables_set", json!({ "board": space, "remove_text_styles": ["heading"] }));
    session.ok("variables_set", json!({ "board": space, "text_styles": [{ "name": "heading", "font_size": 10 }] }));
    let tree = session.ok("design_read", json!({ "board": space, "fields": ["text"] }));
    let node = tree["nodes"].as_array().unwrap().iter().find(|node| node["id"] == copy).unwrap();
    assert_eq!(node["text"]["font_size"].as_f64(), Some(44.0), "the deleted style's values stay");
}

#[test]
fn variables_replace_font_swaps_a_font_in_one_call_and_refuses_one_nobody_uses() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let node = |key: &str, family: &str| {
        json!({ "op": "insert", "node": { "type": "text", "key": key, "text": key, "font_family": family } })
    };
    let ops = json!([node("a", "Fraunces"), node("b", "Fraunces"), node("c", "Geist")]);
    let applied = session.ok("design_apply", json!({ "board": space, "ops": ops }));
    session.ok("variables_replace_font", json!({ "board": space, "from": "Fraunces", "to": "Geist Mono" }));
    let family = |key: &str| session.item(space, applied["names"][key].as_u64().unwrap()).typeface.unwrap().family;
    assert_eq!(family("a").as_deref(), Some("Geist Mono"));
    assert_eq!(family("b").as_deref(), Some("Geist Mono"));
    assert_eq!(family("c").as_deref(), Some("Geist"));
    let unused = json!({ "board": space, "from": "Fraunces", "to": "Geist" });
    let message = session.fail("variables_replace_font", unused);
    assert!(message.contains("no text or text style"), "{message}");
}

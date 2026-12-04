//! A Design text with spans in their own size and weight (E12.1, E3.3), through `design_apply`, `design_read` and
//! `design_render`. The markup rules are tested in fc-core (`richtext/`, `design_tree/rich_text_tests.rs`).

mod common;

use common::Session;
use serde_json::json;

fn design_space(session: &mut Session) -> u64 {
    let project = session.project();
    let space = session.ok("board_create", json!({ "parent": project, "name": "App", "kind": "Design" }));
    space["boards"][0].as_u64().unwrap()
}

#[test]
fn a_heading_with_one_bigger_bolder_word_is_built_read_back_and_rendered() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let source = "Spring [sale]{color=red size=48 weight=800} starts today";
    let plain_text = "Spring sale starts today";
    let ops = json!([
        { "op": "insert", "node": { "type": "text", "key": "plain", "text": plain_text, "font_size": 20 } },
        { "op": "insert", "node": { "type": "text", "key": "rich", "rich_text": source, "font_size": 20 } }
    ]);
    let applied = session.ok("design_apply", json!({ "board": space, "ops": ops }));
    assert_eq!(applied["problems"], json!([]));
    let (plain, rich) = (applied["names"]["plain"].as_u64().unwrap(), applied["names"]["rich"].as_u64().unwrap());

    let tree = session.ok("design_read", json!({ "board": space, "fields": ["text"] }));
    let nodes = tree["nodes"].as_array().unwrap();
    let node = |id: u64| nodes.iter().find(|node| node["id"] == id).unwrap();
    assert_eq!(node(rich)["text"]["rich_text"], source);
    assert_eq!(node(rich)["text"]["text"], "Spring sale starts today");
    assert!(node(plain)["text"].get("rich_text").is_none());
    assert!(node(rich)["height"].as_f64().unwrap() > node(plain)["height"].as_f64().unwrap() * 1.8, "{tree}");

    let path = session.root().join("rich.png");
    let args = json!({ "board": space, "items": [rich], "save_to": path.display().to_string() });
    let reply = session.rpc("tools/call", json!({ "name": "design_render", "arguments": args }));
    assert_eq!(reply["result"]["isError"], false, "{reply}");
    assert_eq!(&std::fs::read(&path).unwrap()[1..4], b"PNG");
}

#[test]
fn text_and_rich_text_together_are_refused_and_change_nothing() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let before = session.item_count(space);
    let node = json!({ "type": "text", "text": "a", "rich_text": "b" });
    let message = session.fail("design_apply", json!({ "board": space, "ops": [{ "op": "insert", "node": node }] }));
    assert!(message.contains("not both"), "{message}");
    assert_eq!(session.item_count(space), before);
}

#[test]
fn a_word_in_another_family_with_letter_spacing_is_built_read_back_and_exported() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let source = "A [fancy]{family=\"Geist Mono\" spacing=10} word";
    let node = json!({ "type": "text", "key": "rich", "rich_text": source, "font_size": 20 });
    let applied = session.ok("design_apply", json!({ "board": space, "ops": [{ "op": "insert", "node": node }] }));
    assert_eq!(applied["problems"], json!([]));
    let rich = applied["names"]["rich"].as_u64().unwrap();

    let tree = session.ok("design_read", json!({ "board": space, "fields": ["text"] }));
    let node = tree["nodes"].as_array().unwrap().iter().find(|node| node["id"] == rich).unwrap();
    assert_eq!(node["text"]["rich_text"], source);

    let exported = session.ok("export_svg", json!({ "board": space, "items": [rich] }));
    let svg = exported["svg"].as_str().unwrap();
    assert!(svg.contains(r#"font-family="Geist Mono" letter-spacing="2""#), "{svg}");
}

//! Components over MCP: `design_apply`'s `component` / `component_set` / `instance` nodes and its
//! `component_create`, `component_combine`, `instance_set`, `detach` and `reset_overrides` operations, and what
//! `design_read` says about them. The rules are tested in fc-core (`design_tree/apply/components/tests.rs`).


use crate::common::Session;
use serde_json::{Value, json};

fn design_space(session: &mut Session) -> u64 {
    let project = session.project();
    let space = session.ok("board_create", json!({ "parent": project, "name": "App", "kind": "Design" }));
    space["boards"][0].as_u64().unwrap()
}

fn node(tree: &Value, id: u64) -> Value {
    tree["nodes"].as_array().unwrap().iter().find(|node| node["id"] == id).unwrap().clone()
}

#[test]
fn an_instance_follows_its_main_and_keeps_its_overrides() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let applied = session.ok("design_apply", json!({ "board": space, "ops": [
        { "op": "insert", "node": { "type": "frame", "key": "tag", "layout": "horizontal", "padding": 8, "children": [
            { "type": "text", "key": "label", "text": "Tag" } ]}},
        { "op": "component_create", "node": "@tag" },
        { "op": "insert", "node": { "type": "instance", "key": "copy", "component": "@tag", "y": 100,
          "overrides": { "label": { "text": "Sale" } } }}
    ]}));
    let copy = applied["names"]["copy"].as_u64().unwrap();
    let label = applied["names"]["label"].as_u64().unwrap();
    session.ok("design_apply", json!({ "board": space, "ops": [
        { "op": "update", "node": label, "font_weight": 600 } ]}));
    let tree = session.ok("design_read", json!({ "board": space, "ids": [copy], "fields": ["text"] }));
    let instance = node(&tree, copy);
    assert_eq!(instance["type"], "instance");
    assert_eq!(instance["component"]["main"], applied["names"]["tag"]);
    let part = node(&tree, instance["children"][0].as_u64().unwrap());
    assert_eq!(part["component"]["overridden"], json!(["text", "name"]), "the part says which groups it changed");
    assert_eq!(part["text"]["text"], "Sale");
    assert_eq!(part["text"]["font_weight"], 600);
    assert_eq!(part["component"]["role"], "part");

    session.ok("design_apply", json!({ "board": space, "ops": [{ "op": "reset_overrides", "node": copy }]}));
    let tree = session.ok("design_read", json!({ "board": space, "ids": [copy], "fields": ["text"] }));
    assert_eq!(node(&tree, instance["children"][0].as_u64().unwrap())["text"]["text"], "Tag");
    session.ok("design_apply", json!({ "board": space, "ops": [{ "op": "detach", "node": copy }]}));
    let tree = session.ok("design_read", json!({ "board": space, "ids": [copy] }));
    assert_eq!(node(&tree, copy)["type"], "frame");
    assert!(session.item(space, copy).component.is_none());
    assert_eq!(session.item_count(space), 4);
}

#[test]
fn variants_combine_and_an_instance_picks_one() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let button = |key: &str, kind: &str| json!({ "op": "insert", "node": { "type": "component", "key": key,
        "variant": { "type": kind }, "layout": "horizontal", "padding": 8,
        "children": [{ "type": "text", "key": "label", "text": kind }] }});
    let applied = session.ok("design_apply", json!({ "board": space, "ops": [
        button("primary", "primary"), button("secondary", "secondary"),
        { "op": "component_combine", "nodes": ["@primary", "@secondary"], "key": "set", "name": "Button" },
        { "op": "insert", "node": { "type": "instance", "key": "ok", "component": "@primary", "y": 300 } },
        { "op": "instance_set", "node": "@ok", "variant": { "type": "secondary" } }
    ]}));
    let tree = session.ok("design_read", json!({ "board": space, "fields": ["text"] }));
    let set = node(&tree, applied["names"]["set"].as_u64().unwrap());
    assert_eq!(set["type"], "component_set");
    assert_eq!(set["component"]["variants"]["type"], json!(["primary", "secondary"]));
    let ok = node(&tree, applied["names"]["ok"].as_u64().unwrap());
    assert_eq!(ok["component"]["main"], applied["names"]["secondary"]);
    assert_eq!(node(&tree, ok["children"][0].as_u64().unwrap())["text"]["text"], "secondary");
    let error = session.fail("design_apply", json!({ "board": space, "ops": [
        { "op": "instance_set", "node": ok["id"], "variant": { "type": "ghost" } } ]}));
    assert!(error.contains("type=primary"), "{error}");
}

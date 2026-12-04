//! Slots and component descriptions over MCP: a frame of a main marked as a slot, an instance filling its copy of it,
//! the content kept through changes to the main, and the description `design_read` returns. The rules are tested in
//! fc-core (`design_tree/apply/components/slot_tests.rs`).

mod common;

use common::Session;
use serde_json::{Value, json};

fn design_space(session: &mut Session) -> u64 {
    let project = session.project();
    let space = session.ok("board_create", json!({ "parent": project, "name": "App", "kind": "Design" }));
    space["boards"][0].as_u64().unwrap()
}

fn node(tree: &Value, id: u64) -> Value {
    tree["nodes"].as_array().unwrap().iter().find(|node| node["id"] == id).unwrap().clone()
}

/// The words of every text inside `root`, in tree order.
fn texts_in(tree: &Value, root: u64) -> Vec<String> {
    let mut found = Vec::new();
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        let current = node(tree, id);
        if let Some(text) = current["text"]["text"].as_str() {
            found.push(text.to_owned());
        }
        stack.extend(current["children"].as_array().unwrap_or(&Vec::new()).iter().rev().map(|id| id.as_u64().unwrap()));
    }
    found
}

#[test]
fn a_slot_is_marked_filled_in_an_instance_and_kept_when_the_main_changes() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let made = session.ok(
        "design_apply",
        json!({ "board": space, "ops": [
            { "op": "insert", "node": { "type": "component", "key": "card", "name": "Card",
              "description": "A titled box. Put the content in its slot.", "layout": "vertical", "gap": 8, "children": [
                { "type": "text", "key": "title", "text": "Title" },
                { "type": "frame", "key": "body", "layout": "vertical", "width": "fill" } ] } },
            { "op": "slot", "node": "@card/body", "slot": true },
            { "op": "insert", "node": { "type": "instance", "key": "use", "component": "@card", "y": 400 } }
        ]}),
    );
    let names = &made["names"];
    let used = names["use"].as_u64().unwrap();
    let tree = session.ok("design_read", json!({ "board": space, "fields": ["text"] }));
    assert_eq!(node(&tree, names["card/body"].as_u64().unwrap())["slot"], true);
    assert_eq!(node(&tree, names["card"].as_u64().unwrap())["component"]["description"],
        "A titled box. Put the content in its slot.");
    let instance = node(&tree, used);
    assert_eq!(instance["component"]["description"], "A titled box. Put the content in its slot.");
    let slot = instance["children"][1].as_u64().unwrap();
    assert_eq!(node(&tree, slot)["slot"], true, "the instance's copy of the slot says so too");

    session.ok(
        "design_apply",
        json!({ "board": space, "ops": [{ "op": "slot", "node": slot, "children": [
            { "type": "text", "text": "Hello" }, { "type": "text", "text": "World" } ] }]}),
    );
    session.ok(
        "design_apply",
        json!({ "board": space, "ops": [
            { "op": "update", "node": names["card/title"], "text": "Heading" },
            { "op": "update", "node": names["card/body"], "gap": 12 } ]}),
    );
    let tree = session.ok("design_read", json!({ "board": space, "fields": ["text", "layout"] }));
    assert_eq!(texts_in(&tree, used), ["Heading", "Hello", "World"]);
    assert_eq!(node(&tree, slot)["layout"]["gap"], 12.0, "the slot's own layout follows the main");

    let error = session.fail(
        "design_apply",
        json!({ "board": space, "ops": [{ "op": "update", "node": slot, "gap": 2 }] }),
    );
    assert!(error.contains("follow the main component"), "{error}");
    let error = session.fail(
        "design_apply",
        json!({ "board": space, "ops": [
            { "op": "insert", "parent": names["card/body"], "node": { "type": "text", "text": "No" } }] }),
    );
    assert!(error.contains("is a slot"), "{error}");

    session.ok("history_checkpoint", json!({}));
    session.ok(
        "design_apply",
        json!({ "board": space, "ops": [{ "op": "slot", "node": slot, "children": [] }] }),
    );
    let tree = session.ok("design_read", json!({ "board": space, "fields": ["text"] }));
    assert_eq!(texts_in(&tree, used), ["Heading"], "an empty `children` clears the slot");
    session.ok("history_checkpoint", json!({}));
    session.ok("history_undo", json!({}));
    let tree = session.ok("design_read", json!({ "board": space, "fields": ["text"] }));
    assert_eq!(texts_in(&tree, used), ["Heading", "Hello", "World"], "one undo brings the content back");
}

#[test]
fn a_description_is_set_changed_and_removed_with_component_properties() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let made = session.ok(
        "design_apply",
        json!({ "board": space, "ops": [
            { "op": "insert", "node": { "type": "component", "key": "pill", "children": [
                { "type": "text", "text": "Active" } ] } }
        ]}),
    );
    let pill = made["names"]["pill"].as_u64().unwrap();
    let description = |session: &mut Session| {
        let tree = session.ok("design_read", json!({ "board": space }));
        node(&tree, pill)["component"]["description"].clone()
    };
    assert_eq!(description(&mut session), Value::Null);
    session.ok(
        "design_apply",
        json!({ "board": space, "ops": [
            { "op": "component_properties", "node": pill, "description": "A status tag." }] }),
    );
    assert_eq!(description(&mut session), "A status tag.");
    session.ok(
        "design_apply",
        json!({ "board": space, "ops": [{ "op": "component_properties", "node": pill, "description": "" }] }),
    );
    assert_eq!(description(&mut session), Value::Null);
}

//! Authoring components over MCP: variants made and extended, properties added to an existing main, components
//! from another page. The rules are tested in fc-core (`design_tree/apply/components/authoring_tests.rs`).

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

fn button(key: &str, label: &str) -> Value {
    json!({ "op": "insert", "node": { "type": "frame", "key": key, "layout": "horizontal", "padding": 8, "children": [
        { "type": "ellipse", "name": "icon", "width": 12, "height": 12 },
        { "type": "text", "name": "label", "text": label } ] }})
}

#[test]
fn frames_combine_into_variants_a_variant_is_added_and_an_instance_swaps() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let made = session.ok(
        "design_apply",
        json!({ "board": space, "ops": [
            button("one", "One"), button("two", "Two"),
            { "op": "component_combine", "nodes": ["@one", "@two"], "key": "set", "name": "Button" },
            { "op": "variant_add", "node": "@two", "key": "three" },
            { "op": "variant_rename", "node": "@set", "property": "Property 1", "to": "Kind" },
            { "op": "insert", "node": { "type": "instance", "key": "use", "component": "@one", "y": 300 } },
            { "op": "instance_set", "node": "@use", "component": "@three" }
        ]}),
    );
    let tree = session.ok("design_read", json!({ "board": space, "fields": ["text"] }));
    let set = node(&tree, made["names"]["set"].as_u64().unwrap());
    assert_eq!(set["component"]["variants"]["Kind"], json!(["Default", "Variant2", "Variant3"]));
    let used = node(&tree, made["names"]["use"].as_u64().unwrap());
    assert_eq!(used["component"]["main"], made["names"]["three"]);
    assert_eq!(node(&tree, used["children"][1].as_u64().unwrap())["text"]["text"], "Two");
    let error = session.fail(
        "design_apply",
        json!({ "board": space, "ops": [
        { "op": "variant_set", "node": made["names"]["three"], "values": { "Kind": "Default" } } ]}),
    );
    assert!(error.contains("exists already"), "{error}");
}

#[test]
fn properties_are_defined_on_an_existing_component_and_instances_get_the_controls() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let made = session.ok(
        "design_apply",
        json!({ "board": space, "ops": [
            button("main", "Button"),
            { "op": "component_create", "node": "@main" },
            { "op": "insert", "node": { "type": "instance", "key": "use", "component": "@main", "y": 200 } },
            { "op": "component_properties", "node": "@main", "add": [
                { "name": "Has icon", "kind": "boolean", "target": "icon", "default": true },
                { "name": "Label", "kind": "text", "target": "label", "default": "Button" } ] },
            { "op": "instance_set", "node": "@use", "properties": { "Label": "Save", "Has icon": false } }
        ]}),
    );
    let main = made["names"]["main"].as_u64().unwrap();
    let used = made["names"]["use"].as_u64().unwrap();
    let tree = session.ok("design_read", json!({ "board": space, "fields": ["text"] }));
    assert_eq!(node(&tree, main)["component"]["definitions"].as_array().unwrap().len(), 2);
    let instance = node(&tree, used);
    assert_eq!(instance["component"]["properties"]["Label"], "Save");
    assert_eq!(node(&tree, instance["children"][1].as_u64().unwrap())["text"]["text"], "Save");
    session.ok(
        "design_apply",
        json!({ "board": space, "ops": [{ "op": "component_properties", "node": main,
        "update": [{ "name": "Label", "rename": "Text" }], "delete": ["Has icon"] }]}),
    );
    let tree = session.ok("design_read", json!({ "board": space }));
    assert_eq!(node(&tree, used)["component"]["properties"], json!({ "Text": "Save" }));
    let error = session.fail(
        "design_apply",
        json!({ "board": space, "ops": [
        { "op": "component_properties", "node": main, "delete": ["Ghost"] } ]}),
    );
    assert!(error.contains("no property"), "{error}");
}

#[test]
fn a_component_from_another_page_is_linked_used_and_followed() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let page = session.ok("design_page_create", json!({ "board": space, "name": "Components" }))["boards"][0]
        .as_u64()
        .unwrap();
    let library = session.ok(
        "design_apply",
        json!({ "board": page, "ops": [
        button("pill", "Active"), { "op": "component_create", "node": "@pill" } ]}),
    );
    let pill = library["names"]["pill"].as_u64().unwrap();
    let used = session.ok(
        "design_apply",
        json!({ "board": space, "ops": [
        { "op": "component_link", "page": page, "node": pill, "key": "pill" },
        { "op": "insert", "node": { "type": "instance", "key": "tag", "component": "@pill", "y": 200 } } ]}),
    );
    let tag = used["names"]["tag"].as_u64().unwrap();
    let tree = session.ok("design_read", json!({ "board": space, "fields": ["text"] }));
    let copy = node(&tree, used["names"]["pill"].as_u64().unwrap());
    assert_eq!(copy["component"]["linked"], json!({ "page": page, "source": pill }));
    assert_eq!(copy["hidden"], true);
    let label = node(&tree, tag)["children"][1].as_u64().unwrap();
    assert_eq!(node(&tree, label)["text"]["text"], "Active");

    session.ok("history_checkpoint", json!({}));
    let source_tree = session.ok("design_read", json!({ "board": page }));
    let source_label = node(&source_tree, pill)["children"][1].as_u64().unwrap();
    session.ok(
        "design_apply",
        json!({ "board": page, "ops": [
        { "op": "update", "node": source_label, "text": "Done" } ]}),
    );
    let tree = session.ok("design_read", json!({ "board": space, "fields": ["text"] }));
    assert_eq!(node(&tree, label)["text"]["text"], "Done");

    session.ok("history_checkpoint", json!({}));
    session.ok("history_undo", json!({}));
    let tree = session.ok("design_read", json!({ "board": space, "fields": ["text"] }));
    assert_eq!(node(&tree, label)["text"]["text"], "Active", "one undo takes back both pages");
    let error = session.fail(
        "design_apply",
        json!({ "board": space, "ops": [
        { "op": "component_link", "page": space, "node": pill } ]}),
    );
    assert!(error.contains("this page"), "{error}");
}

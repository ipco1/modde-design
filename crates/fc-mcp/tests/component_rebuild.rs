//! The component operations added by the overrides rebuild, over MCP: `component_create_multiple`,
//! `property_bind`, `instance_reset`, `instance_push`, `main_restore`, `variant_add` beside, `variant_set`
//! `make_default`, `instance_set` `exposed`, slot `preferred`, and the `component_instances` read. The rules are
//! tested in fc-core (`design_tree/apply/components/rules_tests.rs`).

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

/// A `chip` component (a label and a dot) and two instances `a` and `b`.
fn chip_space(session: &mut Session) -> (u64, Value) {
    let space = design_space(session);
    let applied = session.ok("design_apply", json!({ "board": space, "ops": [
        { "op": "insert", "node": { "type": "component", "key": "chip", "layout": "horizontal", "gap": 4, "children": [
            { "type": "text", "key": "label", "text": "Save" },
            { "type": "rect", "key": "dot", "width": 8, "height": 8, "fill": "#FFFFFF" } ]}},
        { "op": "insert", "node": { "type": "instance", "key": "a", "component": "@chip", "y": 200 } },
        { "op": "insert", "node": { "type": "instance", "key": "b", "component": "@chip", "x": 300, "y": 200 } }
    ]}));
    (space, applied["names"].clone())
}

fn part(session: &mut Session, space: u64, instance: u64, index: usize) -> Value {
    let tree = session.ok("design_read", json!({ "board": space, "ids": [instance], "fields": ["text", "style"] }));
    let parent = node(&tree, instance);
    node(&tree, parent["children"][index].as_u64().unwrap())
}

#[test]
fn several_frames_become_components_at_once() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let made = session.ok("design_apply", json!({ "board": space, "ops": [
        { "op": "insert", "node": { "type": "frame", "key": "one", "width": 40, "height": 40 } },
        { "op": "insert", "node": { "type": "frame", "key": "two", "x": 100, "width": 40, "height": 40 } },
        { "op": "component_create_multiple", "nodes": ["@one", "@two"] }
    ]}));
    for key in ["one", "two"] {
        let id = made["names"][key].as_u64().unwrap();
        assert!(matches!(session.item(space, id).component, Some(fc_core::components::ComponentRole::Main(_))));
    }
    let error = session.fail("design_apply", json!({ "board": space, "ops": [
        { "op": "component_create_multiple", "nodes": [] } ]}));
    assert!(error.contains("empty"), "{error}");
}

#[test]
fn a_layer_is_bound_to_a_property_and_unbound_again() {
    let mut session = Session::new();
    let (space, names) = chip_space(&mut session);
    let chip = names["chip"].as_u64().unwrap();
    session.ok("design_apply", json!({ "board": space, "ops": [
        { "op": "property_bind", "node": names["chip/label"], "field": "text", "property": "label" },
        { "op": "property_bind", "node": names["chip/dot"], "field": "visible", "property": "has_dot" }
    ]}));
    let tree = session.ok("design_read", json!({ "board": space, "ids": [chip] }));
    let definitions = node(&tree, chip)["component"]["definitions"].clone();
    assert_eq!(definitions.as_array().unwrap().len(), 2, "{definitions}");
    session.ok("design_apply", json!({ "board": space, "ops": [
        { "op": "instance_set", "node": names["a"], "properties": { "label": "Send", "has_dot": false } } ]}));
    assert_eq!(part(&mut session, space, names["a"].as_u64().unwrap(), 0)["text"]["text"], "Send");
    assert_eq!(part(&mut session, space, names["a"].as_u64().unwrap(), 1)["hidden"], true);
    session.ok("design_apply", json!({ "board": space, "ops": [
        { "op": "property_bind", "node": names["chip/label"], "field": "text", "property": "label", "unbind": true } ]}));
    let tree = session.ok("design_read", json!({ "board": space, "ids": [chip] }));
    assert_eq!(node(&tree, chip)["component"]["definitions"].as_array().unwrap().len(), 1);
    let error = session.fail("design_apply", json!({ "board": space, "ops": [
        { "op": "property_bind", "node": names["chip/dot"], "field": "text", "property": "x" } ]}));
    assert!(error.contains("text node"), "{error}");
}

#[test]
fn reset_clears_groups_and_push_writes_them_into_the_main() {
    let mut session = Session::new();
    let (space, names) = chip_space(&mut session);
    let a = names["a"].as_u64().unwrap();
    let dot = part(&mut session, space, a, 1)["id"].as_u64().unwrap();
    session.ok("design_apply", json!({ "board": space, "ops": [
        { "op": "update", "node": dot, "fill": "#FF0000", "opacity": 0.5 } ]}));
    let tree = session.ok("design_read", json!({ "board": space, "ids": [dot] }));
    assert_eq!(node(&tree, dot)["component"]["overridden"], json!(["fill", "opacity"]));

    session.ok("design_apply", json!({ "board": space, "ops": [
        { "op": "instance_reset", "node": dot, "groups": ["fill"] } ]}));
    let tree = session.ok("design_read", json!({ "board": space, "ids": [dot] }));
    assert_eq!(node(&tree, dot)["component"]["overridden"], json!(["opacity"]));

    session.ok("design_apply", json!({ "board": space, "ops": [{ "op": "instance_push", "node": a }] }));
    let main_dot = names["chip/dot"].as_u64().unwrap();
    let tree = session.ok("design_read", json!({ "board": space, "ids": [main_dot], "fields": ["style"] }));
    assert_eq!(node(&tree, main_dot)["style"]["opacity"], 0.5, "the main has the pushed opacity");
    let tree = session.ok("design_read", json!({ "board": space, "ids": [dot] }));
    assert!(node(&tree, dot)["component"].get("overridden").is_none(), "and the instance has nothing left to reset");
    let error = session.fail("design_apply", json!({ "board": space, "ops": [{ "op": "instance_push", "node": a }] }));
    assert!(error.contains("nothing to push"), "{error}");
}

#[test]
fn a_deleted_main_is_restored_and_instances_are_listed() {
    let mut session = Session::new();
    let (space, names) = chip_space(&mut session);
    let chip = names["chip"].as_u64().unwrap();
    let listed = session.ok("component_instances", json!({ "board": space, "node": names["a"] }));
    assert_eq!(listed["component"], chip);
    assert_eq!(listed["instance_count"], 2);
    session.ok("design_apply", json!({ "board": space, "ops": [{ "op": "delete", "node": chip }] }));
    let error = session.fail("design_apply", json!({ "board": space, "ops": [
        { "op": "main_restore", "node": names["a"] },
        { "op": "main_restore", "node": names["a"] } ]}));
    assert!(error.contains("nothing to restore"), "{error}");
    session.ok("design_apply", json!({ "board": space, "ops": [{ "op": "main_restore", "node": names["a"] }] }));
    let listed = session.ok("component_instances", json!({ "board": space, "node": chip }));
    assert_eq!(listed["instance_count"], 2, "both instances follow the restored main");
    let error = session.fail("component_instances", json!({ "board": space, "node": names["chip/dot"] }));
    assert!(error.contains("not a component"), "{error}");
}

#[test]
fn variants_are_added_beside_and_one_becomes_the_default() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let variant = |key: &str, state: &str| json!({ "op": "insert", "node": { "type": "component", "key": key,
        "variant": { "state": state }, "children": [{ "type": "text", "key": "label", "text": state }] }});
    let made = session.ok("design_apply", json!({ "board": space, "ops": [
        variant("one", "default"), variant("two", "hover"),
        { "op": "component_combine", "nodes": ["@one", "@two"], "key": "set" },
        { "op": "variant_add", "node": "@one", "property": "state", "beside": "@two", "key": "third" },
        { "op": "variant_set", "node": "@two", "make_default": true }
    ]}));
    let tree = session.ok("design_read", json!({ "board": space, "ids": [made["names"]["set"]] }));
    let set = node(&tree, made["names"]["set"].as_u64().unwrap());
    assert_eq!(set["children"], json!([made["names"]["two"], made["names"]["one"], made["names"]["third"]]));
    assert_eq!(set["component"]["variants"]["state"], json!(["hover", "default", "default 2"]));
}

#[test]
fn an_exposed_nested_instance_takes_its_properties_from_the_outer_instance() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let made = session.ok("design_apply", json!({ "board": space, "ops": [
        { "op": "insert", "node": { "type": "component", "key": "pill", "name": "Pill",
          "property_definitions": [{ "name": "label", "kind": "text", "target": "label", "default": "Active" }],
          "children": [{ "type": "text", "key": "label", "text": "Active" }] }},
        { "op": "insert", "node": { "type": "component", "key": "row", "name": "Row", "y": 100, "children": [
            { "type": "instance", "key": "status", "component": "@pill" } ]}},
        { "op": "insert", "node": { "type": "instance", "key": "r", "component": "@row", "y": 300 } }
    ]}));
    let r = made["names"]["r"].as_u64().unwrap();
    let error = session.fail("design_apply", json!({ "board": space, "ops": [
        { "op": "instance_set", "node": r, "properties": { "Pill/label": "Paused" } } ]}));
    assert!(error.contains("exposed"), "{error}");
    session.ok("design_apply", json!({ "board": space, "ops": [
        { "op": "instance_set", "node": made["names"]["row/status"], "exposed": true },
        { "op": "instance_set", "node": r, "properties": { "Pill/label": "Paused" } } ]}));
    let nested = part(&mut session, space, r, 0);
    assert_eq!(part(&mut session, space, nested["id"].as_u64().unwrap(), 0)["text"]["text"], "Paused");
}

#[test]
fn a_slot_lists_the_components_its_picker_shows_first() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let made = session.ok("design_apply", json!({ "board": space, "ops": [
        { "op": "insert", "node": { "type": "component", "key": "card", "layout": "vertical", "children": [
            { "type": "frame", "key": "body", "width": 100, "height": 40 } ]}},
        { "op": "insert", "node": { "type": "component", "key": "tag", "y": 300, "children": [
            { "type": "text", "text": "Tag" } ]}},
        { "op": "slot", "node": "@card/body", "slot": true },
        { "op": "slot", "node": "@card/body", "preferred": ["@tag"] }
    ]}));
    let card = session.item(space, made["names"]["card"].as_u64().unwrap());
    let Some(fc_core::components::ComponentRole::Main(main)) = card.component else { panic!("a main") };
    assert_eq!(main.slot_preferred[&made["names"]["card/body"].as_u64().unwrap()], [made["names"]["tag"].as_u64().unwrap()]);
}

#[test]
fn a_component_that_would_hold_itself_is_refused_with_the_loop_named() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let made = session.ok("design_apply", json!({ "board": space, "ops": [
        { "op": "insert", "node": { "type": "component", "key": "button", "name": "Button", "children": [
            { "type": "rect", "width": 10, "height": 10 } ]}},
        { "op": "insert", "node": { "type": "component", "key": "card", "name": "Card", "y": 100, "children": [
            { "type": "instance", "component": "@button" } ]}}
    ]}));
    let error = session.fail("design_apply", json!({ "board": space, "ops": [
        { "op": "insert", "parent": made["names"]["button"], "node": { "type": "instance",
          "component": made["names"]["card"] } } ]}));
    assert!(error.contains("Button → Card → Button"), "{error}");
}

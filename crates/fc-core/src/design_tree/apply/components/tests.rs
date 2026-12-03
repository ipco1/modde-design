use crate::author::{Author, Stamp};
use crate::command::{self, Command, ItemStyle, Outcome};
use crate::design_tree::{self, DesignApply, DesignCommand, DesignRead, DesignTree, Node, NodeType};
use crate::model::Id;
use crate::workspace::{BoardId, Workspace};
use serde_json::json;

fn stamp() -> Stamp {
    Stamp { by: Author::User, at_ms: 0 }
}

fn apply_ops(ws: &mut Workspace, board: BoardId, ops: serde_json::Value) -> Result<Outcome, String> {
    let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).map_err(|e| e.to_string())?;
    command::apply(ws, &Command::Design(DesignCommand::Apply(apply)), &stamp()).map_err(|error| error.0)
}

fn tree(ws: &Workspace, board: BoardId) -> DesignTree {
    let read = DesignRead { board, fields: vec![design_tree::ReadField::All], ..Default::default() };
    design_tree::read(&ws.board(board).unwrap().doc, &read).unwrap()
}

fn node(tree: &DesignTree, id: Id) -> &Node {
    tree.nodes.iter().find(|node| node.id == id).unwrap()
}

/// The text nodes inside `root`, in tree order.
fn texts_in(tree: &DesignTree, root: Id) -> Vec<String> {
    let mut found = Vec::new();
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        let current = node(tree, id);
        if let Some(text) = &current.text {
            found.push(text.text.clone());
        }
        stack.extend(current.children.iter().rev());
    }
    found
}

/// A `Pill` component, a `Row` component holding a name, an email and a pill instance, and a table with two rows.
fn table() -> (Workspace, BoardId, Outcome) {
    let mut ws = Workspace::default();
    let board = ws.add_project("Design");
    let ops = json!([
        { "op": "insert", "node": { "type": "component", "key": "pill", "name": "Pill", "layout": "horizontal",
          "gap": 4, "padding": [2, 8], "radius": 99, "fill": "#DCFCE7", "children": [
            { "type": "ellipse", "key": "dot", "width": 6, "height": 6, "fill": "#16A34A" },
            { "type": "text", "key": "label", "text": "Active", "font_size": 12 }
        ]}},
        { "op": "insert", "node": { "type": "component", "key": "row", "name": "Row", "y": 100, "width": 600,
          "layout": "horizontal", "gap": 16, "padding": [12, 18], "children": [
            { "type": "text", "key": "name", "text": "Name", "width": 160 },
            { "type": "text", "key": "email", "text": "email@example.com", "width": "fill" },
            { "type": "instance", "key": "status", "component": "@pill" }
        ]}},
        { "op": "insert", "node": { "type": "frame", "key": "table", "y": 300, "width": 600, "layout": "vertical",
          "children": [
            { "type": "instance", "key": "ada", "component": "@row", "width": "fill",
              "overrides": { "name": { "text": "Ada Byron" }, "status/label": { "text": "Paused" } } },
            { "type": "instance", "key": "alan", "component": "@row", "width": "fill",
              "overrides": { "name": { "text": "Alan Turing" } } }
        ]}}
    ]);
    let outcome = apply_ops(&mut ws, board, ops).unwrap();
    (ws, board, outcome)
}

#[test]
fn instances_show_the_main_with_their_overrides_reaching_nested_instances() {
    let (ws, board, outcome) = table();
    let tree = tree(&ws, board);
    let ada = outcome.names["ada"];
    assert_eq!(node(&tree, ada).node_type, NodeType::Instance);
    assert_eq!(texts_in(&tree, ada), ["Ada Byron", "email@example.com", "Paused"]);
    assert_eq!(texts_in(&tree, outcome.names["alan"]), ["Alan Turing", "email@example.com", "Active"]);
    assert_eq!(node(&tree, ada).width, 600.0);
    let problems = design_tree::check::problems(&ws.board(board).unwrap().doc, None);
    assert!(problems.is_empty(), "{problems:?}");
}

#[test]
fn a_change_to_the_main_reaches_every_instance_and_keeps_their_overrides() {
    let (mut ws, board, outcome) = table();
    let names = &outcome.names;
    let row_tree = tree(&ws, board);
    let main_name = node(&row_tree, names["row"]).children[0];
    let ops = json!([
        { "op": "update", "node": names["row"], "padding": [20, 18] },
        { "op": "update", "node": main_name, "font_weight": 600 },
        { "op": "update", "node": "@dot", "visible": false }
    ]);
    let dot = node(&row_tree, names["pill"]).children[0].to_string();
    let ops = serde_json::to_string(&ops).unwrap().replace("\"@dot\"", &dot);
    apply_ops(&mut ws, board, serde_json::from_str(&ops).unwrap()).unwrap();
    let tree = tree(&ws, board);
    for (row, name) in [(names["ada"], "Ada Byron"), (names["alan"], "Alan Turing")] {
        let row_node = node(&tree, row);
        assert_eq!(row_node.layout.as_ref().unwrap().padding[0], 20.0);
        let name_node = node(&tree, row_node.children[0]);
        assert_eq!(name_node.text.as_ref().unwrap().text, name);
        assert_eq!(name_node.text.as_ref().unwrap().font_weight, 600);
        let pill = node(&tree, row_node.children[2]);
        assert!(node(&tree, pill.children[0]).hidden, "the dot follows the pill's main");
    }
}

#[test]
fn an_edit_inside_an_instance_by_any_command_is_kept_as_an_override() {
    let (mut ws, board, outcome) = table();
    let names = &outcome.names;
    let before = tree(&ws, board);
    let alan_email = node(&before, names["alan"]).children[1];
    let style = ItemStyle {
        board,
        item: alan_email,
        text_color: Some(crate::model::Rgba::rgb(200, 0, 0)),
        ..Default::default()
    };
    command::apply(&mut ws, &Command::ItemStyle(style), &stamp()).unwrap();
    let main_email = node(&before, names["row"]).children[1];
    apply_ops(&mut ws, board, json!([{ "op": "update", "node": main_email, "text": "someone@shop.com" }])).unwrap();
    let tree = tree(&ws, board);
    let email = node(&tree, alan_email);
    assert_eq!(email.text.as_ref().unwrap().text, "someone@shop.com");
    assert_eq!(email.text.as_ref().unwrap().color, "#C80000");
}

#[test]
fn reset_and_detach() {
    let (mut ws, board, outcome) = table();
    let names = &outcome.names;
    apply_ops(&mut ws, board, json!([{ "op": "reset_overrides", "node": names["ada"] }])).unwrap();
    assert_eq!(texts_in(&tree(&ws, board), names["ada"]), ["Name", "email@example.com", "Active"]);
    apply_ops(&mut ws, board, json!([{ "op": "detach", "node": names["alan"] }])).unwrap();
    let main_name = node(&tree(&ws, board), names["row"]).children[0];
    apply_ops(&mut ws, board, json!([{ "op": "update", "node": main_name, "text": "Customer" }])).unwrap();
    let tree = tree(&ws, board);
    assert_eq!(node(&tree, names["alan"]).node_type, NodeType::Frame);
    assert_eq!(texts_in(&tree, names["alan"]), ["Alan Turing", "email@example.com", "Active"]);
    assert_eq!(texts_in(&tree, names["ada"])[0], "Customer");
    let pill = node(&tree, node(&tree, names["alan"]).children[2]);
    assert_eq!(pill.node_type, NodeType::Instance, "a nested instance stays one after a detach");
}

#[test]
fn nodes_inside_an_instance_cant_be_moved_deleted_or_given_children() {
    let (mut ws, board, outcome) = table();
    let tree = tree(&ws, board);
    let part = node(&tree, outcome.names["ada"]).children[0];
    for op in [
        json!({ "op": "delete", "node": part }),
        json!({ "op": "move", "node": part, "parent": null }),
        json!({ "op": "insert", "parent": outcome.names["ada"], "node": { "type": "rect" } }),
    ] {
        let error = apply_ops(&mut ws, board, json!([op])).unwrap_err();
        assert!(error.contains("instance"), "{error}");
    }
}

#[test]
fn variants_and_component_properties() {
    let mut ws = Workspace::default();
    let board = ws.add_project("Design");
    let button = |kind: &str, fill: &str| {
        json!({ "type": "component", "variant": { "type": kind }, "layout": "horizontal", "gap": 6,
            "padding": [8, 14], "fill": fill, "children": [
                { "type": "icon", "key": "icon", "icon": "plus" },
                { "type": "text", "key": "label", "text": "Button" }
            ]})
    };
    let definitions = json!([
        { "name": "label", "kind": "text", "target": "label", "default": "Button" },
        { "name": "has_icon", "kind": "boolean", "target": "icon", "default": true }
    ]);
    let ops = json!([
        { "op": "insert", "node": { "type": "component_set", "key": "button", "name": "Button",
          "property_definitions": definitions,
          "children": [button("primary", "#0C0A09"), button("secondary", "#FFFFFF")] }},
        { "op": "insert", "node": { "type": "instance", "key": "save", "y": 200,
          "component": "@button", "variant": { "type": "secondary" },
          "properties": { "label": "Save", "has_icon": false } }}
    ]);
    let mut from_the_set = ws.clone();
    let outcome = apply_ops(&mut from_the_set, board, ops.clone()).unwrap();
    let main = tree(&from_the_set, board).nodes.iter().find(|node| node.id == outcome.names["save"]).unwrap().clone();
    assert!(main.component.unwrap().main.is_some(), "an instance of a set shows one of its variants");
    let tree_before = {
        let first = json!([ops[0].clone()]);
        apply_ops(&mut ws, board, first).unwrap();
        tree(&ws, board)
    };
    let set = tree_before.nodes.iter().find(|node| node.node_type == NodeType::ComponentSet).unwrap();
    let primary = set.children[0];
    assert_eq!(node(&tree_before, primary).name, "type=primary");
    let ops = json!([
        { "op": "insert", "node": { "type": "instance", "key": "save", "y": 200, "component": primary,
          "variant": { "type": "secondary" }, "properties": { "label": "Save", "has_icon": false } }}
    ]);
    let outcome = apply_ops(&mut ws, board, ops).unwrap();
    let save = outcome.names["save"];
    let tree = tree(&ws, board);
    let save_node = node(&tree, save);
    assert_eq!(save_node.component.as_ref().unwrap().main, Some(set.children[1]));
    assert_eq!(save_node.style.as_ref().unwrap().fill, "#FFFFFF");
    assert!(node(&tree, save_node.children[0]).hidden);
    assert_eq!(texts_in(&tree, save), ["Save"]);
    let primary = json!([{ "op": "instance_set", "node": save, "variant": { "type": "primary" } }]);
    apply_ops(&mut ws, board, primary).unwrap();
    let tree = self::tree(&ws, board);
    assert_eq!(node(&tree, save).style.as_ref().unwrap().fill, "#0C0A09");
    assert_eq!(texts_in(&tree, save), ["Save"], "property values survive a variant switch");
}

#[test]
fn variant_axis_batch_keeps_other_axes_and_rolls_back_an_incomplete_combination() {
    let mut ws = Workspace::default();
    let board = ws.add_project("Design");
    let variant = |key, size, state| json!({"type": "component", "key": key, "variant": {"size": size, "state": state}});
    let setup = apply_ops(&mut ws, board, json!([
        {"op": "insert", "node": {"type": "component_set", "children": [
            variant("small_idle", "Small", "Idle"),
            variant("large_idle", "Large", "Idle"),
            variant("small_hover", "Small", "Hover"),
            variant("large_hover", "Large", "Hover"),
            variant("small_active", "Small", "Active"),
        ]}},
        {"op": "insert", "node": {"type": "instance", "key": "small", "component": "@small_idle"}},
        {"op": "insert", "node": {"type": "instance", "key": "large", "component": "@large_idle"}},
    ])).unwrap();
    let id = |key| setup.names[key];
    let edit_axis = |state| json!([
        {"op": "instance_set", "node": id("small"), "variant": {"state": state}},
        {"op": "instance_set", "node": id("large"), "variant": {"state": state}},
    ]);
    let main = |ws: &Workspace, key| {
        let doc = &ws.board(board).unwrap().doc;
        crate::components::instance(doc.item(id(key)).unwrap()).unwrap().main
    };
    apply_ops(&mut ws, board, edit_axis("Hover")).unwrap();
    assert_eq!(main(&ws, "small"), id("small_hover"));
    assert_eq!(main(&ws, "large"), id("large_hover"));
    assert!(apply_ops(&mut ws, board, edit_axis("Active")).unwrap_err().to_string().contains("no variant"));
    assert_eq!(main(&ws, "small"), id("small_hover"));
    assert_eq!(main(&ws, "large"), id("large_hover"));
}

#[test]
fn copy_overrides_reach_descendants() {
    let (mut ws, board, outcome) = table();
    let names = &outcome.names;
    let ops = json!([
        { "op": "copy", "node": names["ada"], "key": "grace", "overrides": { "name": { "text": "Grace Hopper" } } },
        { "op": "copy", "node": names["table"], "key": "table2", "y": 700,
          "overrides": { "ada/name": { "text": "Edsger" } } }
    ]);
    let outcome = apply_ops(&mut ws, board, ops).unwrap();
    let tree = tree(&ws, board);
    assert_eq!(texts_in(&tree, outcome.names["grace"])[0], "Grace Hopper");
    assert_eq!(texts_in(&tree, outcome.names["grace"])[2], "Paused");
    let table2 = node(&tree, outcome.names["table2"]);
    assert_eq!(texts_in(&tree, table2.children[0])[0], "Edsger");
}

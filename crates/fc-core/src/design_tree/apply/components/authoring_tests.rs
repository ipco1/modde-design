//! Variant authoring, component properties after creation, and components from another page.

use crate::author::{Author, Stamp};
use crate::command::{self, Command, Outcome};
use crate::components::{self, ComponentRole, PropertyValue};
use crate::design_pages::{CreatePage, PagesCommand};
use crate::design_tree::{self, DesignApply, DesignCommand, DesignRead, DesignTree, Node};
use crate::math::V2;
use crate::model::Id;
use crate::workspace::{BoardId, BoardKind, Workspace};
use serde_json::json;

fn stamp() -> Stamp {
    Stamp { by: Author::User, at_ms: 0 }
}

fn apply_ops(ws: &mut Workspace, board: BoardId, ops: serde_json::Value) -> Result<Outcome, String> {
    let apply: DesignApply =
        serde_json::from_value(json!({ "board": board, "ops": ops })).map_err(|e| e.to_string())?;
    command::apply(ws, &Command::Design(DesignCommand::Apply(apply)), &stamp()).map_err(|error| error.0)
}

fn tree(ws: &Workspace, board: BoardId) -> DesignTree {
    let read = DesignRead { board, fields: vec![design_tree::ReadField::All], ..Default::default() };
    design_tree::read(&ws.board(board).unwrap().doc, &read).unwrap()
}

fn node(tree: &DesignTree, id: Id) -> &Node {
    tree.nodes.iter().find(|node| node.id == id).unwrap()
}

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

fn variant_of(ws: &Workspace, board: BoardId, id: Id) -> std::collections::BTreeMap<String, String> {
    match ws.board(board).unwrap().doc.item(id).unwrap().component.as_ref() {
        Some(ComponentRole::Main(main)) => main.variant.clone(),
        other => panic!("not a main: {other:?}"),
    }
}

fn button(key: &str, label: &str) -> serde_json::Value {
    json!({ "op": "insert", "node": { "type": "frame", "key": key, "layout": "horizontal", "padding": 8, "gap": 4,
        "children": [
            { "type": "ellipse", "name": "icon", "width": 12, "height": 12 },
            { "type": "text", "name": "label", "text": label }
        ] }})
}

#[test]
fn combining_plain_frames_gives_them_default_variant_values() {
    let mut ws = Workspace::default();
    let board = ws.add_project("Design");
    let outcome = apply_ops(
        &mut ws,
        board,
        json!([
            button("one", "One"), button("two", "Two"), button("three", "Three"),
            { "op": "component_combine", "nodes": ["@one", "@two", "@three"], "key": "set", "name": "Button" }
        ]),
    )
    .unwrap();
    let names = &outcome.names;
    assert_eq!(variant_of(&ws, board, names["one"])["Property 1"], "Default");
    assert_eq!(variant_of(&ws, board, names["two"])["Property 1"], "Variant2");
    assert_eq!(variant_of(&ws, board, names["three"])["Property 1"], "Variant3");
    let item = ws.board(board).unwrap().doc.item(names["two"]).unwrap();
    assert_eq!(item.name, "Property 1=Variant2");
    assert_eq!(item.frame, Some(names["set"]));
}

#[test]
fn a_variant_is_added_set_renamed_and_never_duplicated() {
    let mut ws = Workspace::default();
    let board = ws.add_project("Design");
    let names = apply_ops(
        &mut ws,
        board,
        json!([
            button("one", "One"), button("two", "Two"),
            { "op": "component_combine", "nodes": ["@one", "@two"], "key": "set" },
            { "op": "variant_add", "node": "@two", "key": "third" }
        ]),
    )
    .unwrap()
    .names;
    assert_eq!(variant_of(&ws, board, names["third"])["Property 1"], "Variant3");
    let third = ws.board(board).unwrap().doc.item(names["third"]).unwrap();
    assert_eq!(third.frame, Some(names["set"]), "the copy joins the set");
    let tree = tree(&ws, board);
    assert_eq!(texts_in(&tree, names["third"]), ["Two"], "the copy has the variant's content");

    let fourth = apply_ops(
        &mut ws,
        board,
        json!([
            { "op": "variant_set", "node": names["third"], "values": { "Size": "Large" } },
            { "op": "variant_add", "node": names["set"], "variant": { "Property 1": "Disabled", "Size": "Large" },
              "key": "fourth" }
        ]),
    )
    .unwrap()
    .names["fourth"];
    assert_eq!(variant_of(&ws, board, names["third"])["Size"], "Large");

    let error = apply_ops(
        &mut ws,
        board,
        json!([
            { "op": "variant_set", "node": names["one"], "values": { "Property 1": "Variant2" } }
        ]),
    )
    .unwrap_err();
    assert!(error.contains("exists already"), "{error}");
    let error = apply_ops(
        &mut ws,
        board,
        json!([
            { "op": "variant_add", "node": names["third"], "variant": { "Property 1": "Disabled", "Size": "Large" } }
        ]),
    )
    .unwrap_err();
    assert!(error.contains("exists already"), "{error}");

    apply_ops(
        &mut ws,
        board,
        json!([
            { "op": "variant_rename", "node": names["set"], "property": "Property 1", "to": "State",
              "values": { "Disabled": "Off" } }
        ]),
    )
    .unwrap();
    assert_eq!(variant_of(&ws, board, fourth)["State"], "Off");
    assert!(!variant_of(&ws, board, names["one"]).contains_key("Property 1"));
    assert_eq!(ws.board(board).unwrap().doc.item(fourth).unwrap().name, "Size=Large, State=Off");
    let error = apply_ops(
        &mut ws,
        board,
        json!([
            { "op": "variant_rename", "node": names["set"], "property": "State", "to": "Size" }
        ]),
    )
    .unwrap_err();
    assert!(error.contains("already"), "{error}");
}

#[test]
fn an_instance_swaps_to_a_main_of_another_set() {
    let mut ws = Workspace::default();
    let board = ws.add_project("Design");
    let names = apply_ops(
        &mut ws,
        board,
        json!([
            button("one", "One"), button("two", "Two"),
            { "op": "component_combine", "nodes": ["@one", "@two"], "key": "set" },
            button("link", "Link"),
            { "op": "component_create", "node": "@link" },
            { "op": "insert", "node": { "type": "instance", "key": "use", "component": "@one", "y": 300 } },
            { "op": "instance_set", "node": "@use", "component": "@link" }
        ]),
    )
    .unwrap()
    .names;
    let doc = &ws.board(board).unwrap().doc;
    assert_eq!(components::instance(doc.item(names["use"]).unwrap()).unwrap().main, names["link"]);
    assert_eq!(texts_in(&tree(&ws, board), names["use"]), ["Link"]);
}

fn definitions() -> serde_json::Value {
    json!([
        { "name": "Has icon", "kind": "boolean", "target": "icon", "default": true },
        { "name": "Label", "kind": "text", "target": "label", "default": "Button" }
    ])
}

#[test]
fn properties_are_added_renamed_defaulted_and_deleted_on_an_existing_main() {
    let mut ws = Workspace::default();
    let board = ws.add_project("Design");
    let names = apply_ops(
        &mut ws,
        board,
        json!([
            button("main", "Button"),
            { "op": "component_create", "node": "@main" },
            { "op": "insert", "node": { "type": "instance", "key": "one", "component": "@main", "y": 200 } },
            { "op": "insert", "node": { "type": "instance", "key": "two", "component": "@main", "y": 300 } },
        ]),
    )
    .unwrap()
    .names;
    apply_ops(
        &mut ws,
        board,
        json!([
            { "op": "component_properties", "node": names["main"], "add": definitions() },
            { "op": "instance_set", "node": names["one"], "properties": { "Label": "Save", "Has icon": false } }
        ]),
    )
    .unwrap();
    let tree_now = tree(&ws, board);
    assert_eq!(texts_in(&tree_now, names["one"]), ["Save"]);
    assert!(node(&tree_now, node(&tree_now, names["one"]).children[0]).hidden, "the boolean hides the icon");
    assert!(!node(&tree_now, node(&tree_now, names["two"]).children[0]).hidden, "the default shows it");
    let summary = node(&tree_now, names["main"]).component.as_ref().unwrap();
    assert_eq!(summary.definitions.len(), 2);

    apply_ops(
        &mut ws,
        board,
        json!([{ "op": "component_properties", "node": names["main"], "update": [
        { "name": "Label", "rename": "Text", "default": "Press" } ] }]),
    )
    .unwrap();
    let doc = &ws.board(board).unwrap().doc;
    let one = components::instance(doc.item(names["one"]).unwrap()).unwrap();
    assert_eq!(one.properties.get("Text"), Some(&PropertyValue::Text("Save".into())), "the value follows the rename");
    assert!(!one.properties.contains_key("Label"));
    assert_eq!(texts_in(&tree(&ws, board), names["one"]), ["Save"]);
    assert_eq!(texts_in(&tree(&ws, board), names["two"]), ["Press"], "a new default reaches instances without a value");

    apply_ops(&mut ws, board, json!([{ "op": "component_properties", "node": names["main"], "delete": ["Has icon"] }]))
        .unwrap();
    let tree_now = tree(&ws, board);
    assert!(!node(&tree_now, node(&tree_now, names["one"]).children[0]).hidden);
    let doc = &ws.board(board).unwrap().doc;
    assert!(!components::instance(doc.item(names["one"]).unwrap()).unwrap().properties.contains_key("Has icon"));
}

#[test]
fn bad_property_changes_leave_the_board_alone() {
    let mut ws = Workspace::default();
    let board = ws.add_project("Design");
    let names = apply_ops(
        &mut ws,
        board,
        json!([
            button("main", "Button"),
            { "op": "component_create", "node": "@main", "property_definitions": definitions() },
        ]),
    )
    .unwrap()
    .names;
    let before = ws.clone();
    for (ops, expected) in [
        (json!([{ "op": "component_properties", "node": names["main"], "add": [definitions()[0].clone()] }]), "unique"),
        (json!([{ "op": "component_properties", "node": names["main"], "delete": ["Ghost"] }]), "no property"),
        (
            json!([{ "op": "component_properties", "node": names["main"], "update": [
            { "name": "Label", "default": true }] }]),
            "default",
        ),
        (
            json!([{ "op": "component_properties", "node": names["main"], "add": [
            { "name": "Where", "kind": "text", "target": "nowhere", "default": "x" }] }]),
            "no node",
        ),
    ] {
        let error = apply_ops(&mut ws, board, ops).unwrap_err();
        assert!(error.contains(expected), "{error}");
        assert_eq!(ws, before);
    }
}

#[test]
fn properties_of_a_set_are_shared_by_its_variants() {
    let mut ws = Workspace::default();
    let board = ws.add_project("Design");
    let names = apply_ops(
        &mut ws,
        board,
        json!([
            button("one", "One"), button("two", "Two"),
            { "op": "component_combine", "nodes": ["@one", "@two"], "key": "set" },
            { "op": "component_properties", "node": "@two", "add": definitions() },
            { "op": "insert", "node": { "type": "instance", "key": "use", "component": "@one", "y": 300,
              "properties": { "Label": "Hi" } } },
        ]),
    )
    .unwrap()
    .names;
    let doc = &ws.board(board).unwrap().doc;
    let Some(ComponentRole::Set(set)) = &doc.item(names["set"]).unwrap().component else { panic!("not a set") };
    assert_eq!(set.properties.len(), 2);
    assert_eq!(texts_in(&tree(&ws, board), names["use"]), ["Hi"]);
}

#[test]
fn a_file_from_before_linked_copies_and_properties_loads_unchanged() {
    let old = r#"{"role":"main","variant":{"state":"hover"},"properties":[]}"#;
    let role: ComponentRole = serde_json::from_str(old).unwrap();
    let ComponentRole::Main(main) = role else { panic!("not a main") };
    assert!(main.linked.is_none());
    assert_eq!(
        serde_json::to_string(&ComponentRole::Main(main)).unwrap(),
        r#"{"role":"main","variant":{"state":"hover"}}"#
    );
}

/// A Design space with its first page and a second page called "Components".
fn space() -> (Workspace, BoardId, BoardId) {
    let mut ws = Workspace::default();
    let project = ws.add_project("Site");
    let space = ws.add_child(project, "Design", BoardKind::Design, V2::ZERO).unwrap();
    let request = PagesCommand::Create(CreatePage { board: space, name: Some("Components".into()) });
    let page = command::apply(&mut ws, &Command::DesignPages(request), &stamp()).unwrap().boards[0];
    (ws, space, page)
}

fn library(ws: &mut Workspace, page: BoardId) -> Outcome {
    apply_ops(
        ws,
        page,
        json!([
            { "op": "insert", "node": { "type": "component", "key": "pill", "layout": "horizontal", "padding": 4,
              "fill": "#DCFCE7", "children": [{ "type": "text", "key": "label", "text": "Active" }] } },
            { "op": "insert", "node": { "type": "component_set", "key": "button", "name": "Button", "x": 400,
              "children": [
                { "type": "component", "key": "primary", "variant": { "kind": "primary" }, "layout": "horizontal",
                  "padding": 8, "fill": "#000000", "children": [
                    { "type": "text", "key": "label", "text": "Primary" },
                    { "type": "instance", "key": "badge", "component": "@pill" } ] },
                { "type": "component", "key": "ghost", "variant": { "kind": "ghost" }, "layout": "horizontal",
                  "padding": 8, "fill": "#FFFFFF", "children": [{ "type": "text", "key": "label", "text": "Ghost" }] }
              ] } },
        ]),
    )
    .unwrap()
}

#[test]
fn an_instance_of_a_component_from_another_page_follows_its_main() {
    let (mut ws, space, page) = space();
    let names = library(&mut ws, page).names;
    let used = apply_ops(
        &mut ws,
        space,
        json!([
            { "op": "component_link", "page": page, "node": names["pill"], "key": "pill" },
            { "op": "insert", "node": { "type": "instance", "key": "tag", "component": "@pill", "y": 200,
              "overrides": { "label": { "text": "Paused" } } } },
        ]),
    )
    .unwrap()
    .names;
    let here = tree(&ws, space);
    assert_eq!(texts_in(&here, used["tag"]), ["Paused"]);
    let copy = node(&here, used["pill"]);
    assert!(copy.hidden, "the linked copy is hidden");
    let link = copy.component.as_ref().unwrap().linked.unwrap();
    assert_eq!((link.page, link.source), (page, names["pill"]));
    let problems = design_tree::check::problems(&ws.board(space).unwrap().doc, None);
    assert!(problems.is_empty(), "{problems:?}");

    // A change to the main reaches the instance on the other page, in the same undo step.
    let before = ws.clone();
    let label = node(&tree(&ws, page), names["pill"]).children[0];
    apply_ops(
        &mut ws,
        page,
        json!([
            { "op": "update", "node": names["pill"], "fill": "#FEE2E2", "padding": 12 },
            { "op": "update", "node": label, "text": "Late", "font_weight": 700 },
            { "op": "insert", "parent": names["pill"], "node": { "type": "text", "key": "extra", "text": "!" } },
        ]),
    )
    .unwrap();
    let here = tree(&ws, space);
    let tag = node(&here, used["tag"]);
    assert_eq!(tag.style.as_ref().unwrap().fill, "#FEE2E2");
    assert_eq!(tag.layout.as_ref().unwrap().padding[0], 12.0);
    assert_eq!(texts_in(&here, used["tag"]), ["Paused", "!"], "the override stays, the new node arrives");
    let changes = crate::history::diff(&before, &ws);
    assert!(changes.boards().contains(&space) && changes.boards().contains(&page));
    crate::history::revert(&mut ws, &changes);
    assert_eq!(texts_in(&tree(&ws, space), used["tag"]), ["Paused"]);
    assert_eq!(node(&tree(&ws, space), used["tag"]).style.as_ref().unwrap().fill, "#DCFCE7");
}

#[test]
fn linking_a_variant_brings_its_set_and_the_nested_components() {
    let (mut ws, space, page) = space();
    let names = library(&mut ws, page).names;
    let used = apply_ops(
        &mut ws,
        space,
        json!([
            { "op": "component_link", "page": page, "node": names["primary"], "key": "primary" },
            { "op": "component_link", "page": page, "node": names["primary"], "key": "again" },
            { "op": "insert", "node": { "type": "instance", "key": "go", "component": "@primary", "y": 200 } },
            { "op": "instance_set", "node": "@go", "variant": { "kind": "ghost" } },
        ]),
    )
    .unwrap()
    .names;
    assert_eq!(used["primary"], used["again"], "a second link reuses the copy");
    assert_eq!(texts_in(&tree(&ws, space), used["go"]), ["Ghost"]);
    apply_ops(&mut ws, space, json!([{ "op": "instance_set", "node": used["go"], "variant": { "kind": "primary" } }]))
        .unwrap();
    let here = tree(&ws, space);
    assert_eq!(texts_in(&here, used["go"]), ["Primary", "Active"], "the nested pill came along");
    let doc = &ws.board(space).unwrap().doc;
    let sets = doc.items.iter().filter(|item| matches!(item.component, Some(ComponentRole::Set(_)))).count();
    assert_eq!(sets, 1);
    // The nested instance follows the pill on the components page too.
    let pill_label = node(&tree(&ws, page), names["pill"]).children[0];
    apply_ops(&mut ws, page, json!([{ "op": "update", "node": pill_label, "text": "Done" }])).unwrap();
    assert_eq!(texts_in(&tree(&ws, space), used["go"]), ["Primary", "Done"]);
}

#[test]
fn linking_refuses_other_spaces_and_non_components_without_changing_anything() {
    let (mut ws, space, page) = space();
    let names = library(&mut ws, page).names;
    let other_project = ws.add_project("Other");
    let other_space = ws.add_child(other_project, "Design", BoardKind::Design, V2::ZERO).unwrap();
    let before = ws.clone();
    let text = node(&tree(&ws, page), names["pill"]).children[0];
    for (board, link, expected) in [
        (space, json!({ "page": page, "node": text }), "not a main"),
        (space, json!({ "page": other_space, "node": 1 }), "not a page of this Design space"),
        (space, json!({ "page": space, "node": 1 }), "this page"),
        (other_space, json!({ "page": page, "node": names["pill"] }), "not a page of this Design space"),
    ] {
        let mut op = link;
        op["op"] = json!("component_link");
        let error = apply_ops(&mut ws, board, json!([op])).unwrap_err();
        assert!(error.contains(expected), "{error}");
        assert_eq!(ws, before);
    }
    // A later failing operation takes the copies made for the link back too.
    let error = apply_ops(
        &mut ws,
        space,
        json!([
            { "op": "component_link", "page": page, "node": names["pill"] },
            { "op": "delete", "node": 9999 },
        ]),
    )
    .unwrap_err();
    assert!(error.contains("op 1"), "{error}");
    assert_eq!(ws, before);
}

#[test]
fn exporters_skip_the_hidden_linked_copy_and_what_is_inside_it() {
    let (mut ws, space, page) = space();
    let names = library(&mut ws, page).names;
    let used = apply_ops(
        &mut ws,
        space,
        json!([
            { "op": "component_link", "page": page, "node": names["pill"], "key": "pill" },
            { "op": "insert", "node": { "type": "frame", "key": "screen", "name": "Screen", "width": 200, "height": 100,
              "children": [{ "type": "instance", "key": "tag", "component": "@pill",
                "overrides": { "label": { "text": "Paused" } } }] } },
        ]),
    )
    .unwrap()
    .names;
    let doc = &ws.board(space).unwrap().doc;
    assert!(doc.items.iter().any(|item| components::linked(item).is_some()), "the copy exists");
    let everything: Vec<Id> = doc.items.iter().map(|item| item.id).collect();
    let svg = crate::export::svg::export(doc, &everything, &|_| None).unwrap().svg;
    assert!(svg.contains("Paused") && !svg.contains("Active"), "{svg}");
    use crate::export::board_picture::{BoardPlan, Facts, Options, Pictures};
    let plan = BoardPlan::new(doc.clone(), Facts::default(), Options::default()).unwrap();
    let picture = plan.draw(&Pictures::default(), 1.0).svg;
    assert!(picture.contains("Paused") && !picture.contains("Active"), "{picture}");
    let words = crate::export::board_document::markdown_body(doc);
    assert!(words.contains("Paused") && !words.contains("Active"), "{words}");
    let palette = crate::variables::Palette::of(&ws, space);
    let code = crate::export::code::export(doc, &palette, &[], used["screen"]).unwrap();
    assert!(code.html.contains("Paused") && !code.html.contains("Active"), "{}", code.html);
}

/// The world box of an item on the board.
fn world_box(ws: &Workspace, board: BoardId, id: Id) -> crate::math::Aabb {
    ws.board(board).unwrap().doc.item(id).unwrap().transform.aabb()
}

#[test]
fn adding_a_variant_to_a_lone_main_makes_a_set_of_two_side_by_side() {
    let mut ws = Workspace::default();
    let board = ws.add_project("Design");
    let names = apply_ops(
        &mut ws,
        board,
        json!([
            button("main", "Buy"),
            { "op": "component_create", "node": "@main" },
            { "op": "variant_add", "node": "@main", "key": "copy" }
        ]),
    )
    .unwrap()
    .names;
    let doc = &ws.board(board).unwrap().doc;
    let set = doc.item(names["main"]).unwrap().frame.expect("the main went into a set");
    assert!(matches!(doc.item(set).unwrap().component, Some(ComponentRole::Set(_))));
    assert_eq!(doc.item(names["copy"]).unwrap().frame, Some(set), "the copy joins the same set");
    assert_eq!(variant_of(&ws, board, names["main"])["Property 1"], "Default");
    assert_ne!(variant_of(&ws, board, names["copy"]), variant_of(&ws, board, names["main"]));
    let (main, copy) = (world_box(&ws, board, names["main"]), world_box(&ws, board, names["copy"]));
    assert!(copy.min.x >= main.max.x, "the copy sits beside the main, not on it: {main:?} {copy:?}");
}

#[test]
fn in_a_set_without_auto_layout_the_new_variant_goes_right_of_the_one_it_copies() {
    let mut ws = Workspace::default();
    let board = ws.add_project("Design");
    let names = apply_ops(
        &mut ws,
        board,
        json!([
            button("one", "One"), button("two", "Two"),
            { "op": "component_combine", "nodes": ["@one", "@two"], "key": "set" }
        ]),
    )
    .unwrap()
    .names;
    let doc = &mut ws.board_mut(board).unwrap().doc;
    let crate::model::ItemKind::Frame(data) = &mut doc.item_mut(names["set"]).unwrap().kind else { panic!("a frame") };
    data.layout = None;
    let added = apply_ops(&mut ws, board, json!([{ "op": "variant_add", "node": names["one"], "key": "added" }]))
        .unwrap()
        .names["added"];
    let (one, copy) = (world_box(&ws, board, names["one"]), world_box(&ws, board, added));
    assert!((copy.min.x - (one.max.x + 16.0)).abs() < 0.01, "right of the variant, one gap away: {one:?} {copy:?}");
    assert!((copy.min.y - one.min.y).abs() < 0.01, "on the same row: {one:?} {copy:?}");
}

#[test]
fn a_lone_main_inside_an_auto_layout_frame_becomes_a_set_there_with_both_variants_side_by_side() {
    let mut ws = Workspace::default();
    let board = ws.add_project("Design");
    let names = apply_ops(
        &mut ws,
        board,
        json!([
            { "op": "insert", "node": { "type": "frame", "key": "page", "layout": "vertical", "padding": 24, "gap": 16,
              "width": 600, "children": [
                { "type": "text", "key": "title", "text": "Checkout" },
                { "type": "frame", "key": "pay", "layout": "horizontal", "padding": 8, "children": [
                    { "type": "text", "name": "label", "text": "Pay" } ] },
                { "type": "text", "key": "terms", "text": "Terms" }
            ] } },
            { "op": "component_create", "node": "@pay" },
            { "op": "variant_add", "node": "@pay", "key": "copy" }
        ]),
    )
    .unwrap()
    .names;
    let doc = &ws.board(board).unwrap().doc;
    let set = doc.item(names["pay"]).unwrap().frame.expect("in a set");
    assert_eq!(doc.item(set).unwrap().frame, Some(names["page"]), "the set takes the main's place in the page");
    assert_eq!(doc.item(names["copy"]).unwrap().frame, Some(set));
    assert_eq!(doc.item(names["terms"]).unwrap().frame, Some(names["page"]), "the other layers stay in the page");
    let (main, copy) = (world_box(&ws, board, names["pay"]), world_box(&ws, board, names["copy"]));
    assert!(copy.min.x >= main.max.x, "side by side: {main:?} {copy:?}");
    let (set_box, terms) = (world_box(&ws, board, set), world_box(&ws, board, names["terms"]));
    assert!(terms.min.y >= set_box.max.y, "the page makes room for the set: {set_box:?} {terms:?}");
}

#[test]
fn a_variant_dragged_out_of_its_set_stays_in_it_and_a_move_out_is_refused() {
    let mut ws = Workspace::default();
    let board = ws.add_project("Design");
    let names = apply_ops(
        &mut ws,
        board,
        json!([
            button("one", "One"), button("two", "Two"),
            { "op": "component_combine", "nodes": ["@one", "@two"], "key": "set" },
            { "op": "insert", "node": { "type": "frame", "key": "page", "x": 0, "y": 600, "width": 800, "height": 400 } },
            { "op": "insert", "node": { "type": "rect", "key": "box", "x": 900, "y": 0, "width": 40, "height": 40 } }
        ]),
    )
    .unwrap()
    .names;
    let (set, two, page) = (names["set"], names["two"], names["page"]);
    // A drag drops the variant far away, onto the page frame.
    let drag = crate::command::ItemsMove {
        board,
        moves: vec![crate::command::ItemPos { item: two, pos: crate::math::v2(200.0, 700.0) }],
        time: 0.0,
        record: false,
    };
    command::apply(&mut ws, &Command::ItemsMove(drag), &stamp()).unwrap();
    let doc = &ws.board(board).unwrap().doc;
    assert_eq!(doc.item(two).unwrap().frame, Some(set), "the variant stays in its set");
    let error = apply_ops(&mut ws, board, json!([{ "op": "move", "node": two, "parent": page }])).unwrap_err();
    assert!(error.contains("stays in the set"), "{error}");
    let error = apply_ops(&mut ws, board, json!([{ "op": "move", "node": names["box"], "parent": set }])).unwrap_err();
    assert!(error.contains("only main components"), "{error}");
    // Reordering inside the set still works.
    apply_ops(&mut ws, board, json!([{ "op": "move", "node": two, "parent": set, "index": 0 }])).unwrap();
}

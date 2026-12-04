//! Slots (G9.1, G9.5, G9.6, G3.4) and a component's description (G10.3): marking a frame of a main, the content an
//! instance puts in its copy of it and what keeps that content, the rule for the slot's own layout, and the slot
//! content through undo, copy and paste.

use crate::author::{Author, Stamp};
use crate::command::{self, Command, Outcome};
use crate::components;
use crate::design_tree::{self, DesignApply, DesignCommand, DesignRead, DesignTree, Node};
use crate::items::ItemsCommand;
use crate::items::clip::Clip;
use crate::items::clip::design::{DesignPaste, Placement};
use crate::journal::{Journal, TransactionKey};
use crate::math::v2;
use crate::model::Id;
use crate::workspace::{BoardId, Workspace};
use serde_json::json;

const DESCRIPTION: &str = "A titled box. Put the content in its slot.";

fn stamp() -> Stamp {
    Stamp { by: Author::User, at_ms: 0 }
}

fn design(board: BoardId, ops: serde_json::Value) -> Command {
    let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).unwrap();
    Command::Design(DesignCommand::Apply(apply))
}

fn apply_ops(ws: &mut Workspace, board: BoardId, ops: serde_json::Value) -> Result<Outcome, String> {
    command::apply(ws, &design(board, ops), &stamp()).map_err(|error| error.0)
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

/// The instance's copy of the slot.
fn slot_in(tree: &DesignTree, instance: Id) -> Id {
    tree.nodes.iter().find(|node| node.slot && node.parent == Some(instance)).expect("the instance has a slot").id
}

/// A `Card` with a title and a slot (`body`), a `Pill`, and two instances of the card.
fn card() -> (Workspace, BoardId, std::collections::BTreeMap<String, Id>) {
    let mut ws = Workspace::default();
    let project = ws.add_project("Design");
    let board = ws.add_child(project, "Screens", crate::workspace::BoardKind::Design, crate::math::V2::ZERO).unwrap();
    let names = apply_ops(
        &mut ws,
        board,
        json!([
            { "op": "insert", "node": { "type": "component", "key": "card", "name": "Card", "description": DESCRIPTION,
              "width": 300, "layout": "vertical", "gap": 8, "padding": 16, "children": [
                { "type": "text", "key": "title", "text": "Title" },
                { "type": "frame", "key": "body", "layout": "vertical", "gap": 8, "width": "fill" }
            ]}},
            { "op": "insert", "node": { "type": "component", "key": "pill", "name": "Pill", "y": 600, "children": [
                { "type": "text", "key": "label", "text": "Active" }
            ]}},
            { "op": "slot", "node": "@card/body", "slot": true },
            { "op": "insert", "node": { "type": "instance", "key": "one", "component": "@card", "y": 400 } },
            { "op": "insert", "node": { "type": "instance", "key": "two", "component": "@card", "x": 400, "y": 400 } }
        ]),
    )
    .unwrap()
    .names;
    (ws, board, names)
}

fn fill(ws: &mut Workspace, board: BoardId, slot: Id, children: serde_json::Value) {
    apply_ops(ws, board, json!([{ "op": "slot", "node": slot, "children": children }])).unwrap();
}

#[test]
fn a_slot_is_marked_in_the_main_and_every_instance_has_its_copy() {
    let (ws, board, names) = card();
    let read = tree(&ws, board);
    assert!(node(&read, names["card/body"]).slot);
    for instance in [names["one"], names["two"]] {
        let copy = node(&read, slot_in(&read, instance));
        assert_eq!(copy.component.as_ref().unwrap().role, "part");
        assert!(copy.children.is_empty(), "a slot starts empty");
    }
    let doc = &ws.board(board).unwrap().doc;
    let nodes = components::Tree::of(doc);
    assert_eq!(components::slots(doc, &nodes, names["card"]), [names["card/body"]]);
    let copy = slot_in(&read, names["one"]);
    assert_eq!(components::slots(doc, &nodes, names["one"]), [copy]);
    assert_eq!(components::slot_of(doc, &nodes, copy), Some(copy));
    assert_eq!(components::slot_of(doc, &nodes, names["card/title"]), None);
}

#[test]
fn only_an_empty_frame_inside_a_main_can_be_a_slot_and_a_slot_stays_empty_in_the_main() {
    let (mut ws, board, names) = card();
    let outside = apply_ops(
        &mut ws,
        board,
        json!([
            { "op": "insert", "node": { "type": "frame", "key": "loose", "y": 900 } },
            { "op": "slot", "node": "@loose", "slot": true }
        ]),
    )
    .unwrap_err();
    assert!(outside.contains("not inside a main component"), "{outside}");
    let not_a_frame = apply_ops(&mut ws, board, json!([{ "op": "slot", "node": names["card/title"], "slot": true }]));
    assert!(not_a_frame.unwrap_err().contains("not a frame"));
    let held = apply_ops(
        &mut ws,
        board,
        json!([
            { "op": "insert", "node": { "type": "component", "key": "box", "y": 1200, "children": [
                { "type": "frame", "key": "inner", "children": [ { "type": "text", "text": "Busy" } ] } ] } },
            { "op": "slot", "node": "@box/inner", "slot": true }
        ]),
    )
    .unwrap_err();
    assert!(held.contains("has content"), "{held}");
    let into_slot = apply_ops(
        &mut ws,
        board,
        json!([{ "op": "insert", "parent": names["card/body"], "node": { "type": "text", "text": "No" } }]),
    )
    .unwrap_err();
    assert!(into_slot.contains("is a slot"), "{into_slot}");
    let fill_the_main = apply_ops(
        &mut ws,
        board,
        json!([{ "op": "slot", "node": names["card/body"], "children": [] }]),
    )
    .unwrap_err();
    assert!(fill_the_main.contains("stays empty"), "{fill_the_main}");
    let both = apply_ops(
        &mut ws,
        board,
        json!([{ "op": "slot", "node": names["card/body"], "slot": true, "children": [] }]),
    )
    .unwrap_err();
    assert!(both.contains("not both"), "{both}");
}

#[test]
fn an_instance_fills_its_slot_and_the_content_survives_changes_to_the_main() {
    let (mut ws, board, names) = card();
    let one_slot = slot_in(&tree(&ws, board), names["one"]);
    fill(&mut ws, board, one_slot, json!([{ "type": "text", "text": "Hello" }, { "type": "text", "text": "World" }]));
    let read = tree(&ws, board);
    assert_eq!(texts_in(&read, names["one"]), ["Title", "Hello", "World"]);
    assert_eq!(texts_in(&read, names["two"]), ["Title"], "another instance keeps its own, empty slot");
    let content = node(&read, one_slot).children.clone();
    assert_eq!(content.len(), 2);

    // The main changes its title and the slot's own layout: both follow, the content stays with its ids.
    apply_ops(
        &mut ws,
        board,
        json!([
            { "op": "update", "node": names["card/title"], "text": "Heading" },
            { "op": "update", "node": names["card/body"], "gap": 20 }
        ]),
    )
    .unwrap();
    let read = tree(&ws, board);
    assert_eq!(texts_in(&read, names["one"]), ["Heading", "Hello", "World"]);
    assert_eq!(node(&read, one_slot).children, content);
    assert_eq!(node(&read, one_slot).layout.as_ref().unwrap().gap, 20.0);
}

#[test]
fn slot_content_is_free_per_instance_but_the_slots_layout_follows_the_main() {
    let (mut ws, board, names) = card();
    let read = tree(&ws, board);
    let (one_slot, two_slot) = (slot_in(&read, names["one"]), slot_in(&read, names["two"]));
    let added = apply_ops(
        &mut ws,
        board,
        json!([
            { "op": "insert", "parent": one_slot, "node": { "type": "text", "key": "a", "text": "A" } },
            { "op": "insert", "parent": one_slot, "node": { "type": "text", "key": "b", "text": "B" } },
            { "op": "insert", "parent": one_slot, "node": { "type": "text", "key": "c", "text": "C" } }
        ]),
    )
    .unwrap()
    .names;
    assert_eq!(texts_in(&tree(&ws, board), names["one"]), ["Title", "A", "B", "C"]);
    apply_ops(
        &mut ws,
        board,
        json!([
            { "op": "delete", "node": added["a"] },
            { "op": "move", "node": added["b"], "parent": two_slot },
            { "op": "replace", "node": added["c"], "with": { "type": "text", "text": "Swapped" } }
        ]),
    )
    .unwrap();
    let read = tree(&ws, board);
    assert_eq!(texts_in(&read, names["one"]), ["Title", "Swapped"]);
    assert_eq!(texts_in(&read, names["two"]), ["Title", "B"]);

    // Nodes outside the slots stay the main's: still no replace, move or delete.
    let title_part = node(&read, names["one"]).children[0];
    for op in [
        json!({ "op": "delete", "node": title_part }),
        json!({ "op": "move", "node": title_part, "parent": two_slot }),
        json!({ "op": "replace", "node": title_part, "with": { "type": "text", "text": "No" } }),
    ] {
        let error = apply_ops(&mut ws, board, json!([op])).unwrap_err();
        assert!(error.contains("inside an instance"), "{error}");
    }

    // The slot's place, size and auto layout are the main's; its look can change per instance.
    let layout = apply_ops(&mut ws, board, json!([{ "op": "update", "node": one_slot, "gap": 2 }])).unwrap_err();
    assert!(layout.contains("follow the main component"), "{layout}");
    let through_override = apply_ops(
        &mut ws,
        board,
        json!([{ "op": "instance_set", "node": names["one"], "overrides": { "body": { "padding": 4 } } }]),
    )
    .unwrap_err();
    assert!(through_override.contains("follow the main component"), "{through_override}");
    apply_ops(&mut ws, board, json!([{ "op": "update", "node": one_slot, "fill": "#FF0000" }])).unwrap();
    assert_eq!(texts_in(&tree(&ws, board), names["one"]), ["Title", "Swapped"], "the content stays through the sync");
}

#[test]
fn an_instance_put_in_a_slot_follows_its_own_main_and_the_card_around_it() {
    let (mut ws, board, names) = card();
    let one_slot = slot_in(&tree(&ws, board), names["one"]);
    fill(&mut ws, board, one_slot, json!([
        { "type": "instance", "component": names["pill"] },
        { "type": "text", "text": "After" }
    ]));
    assert_eq!(texts_in(&tree(&ws, board), names["one"]), ["Title", "Active", "After"]);
    apply_ops(&mut ws, board, json!([{ "op": "update", "node": names["pill/label"], "text": "Done" }])).unwrap();
    assert_eq!(texts_in(&tree(&ws, board), names["one"]), ["Title", "Done", "After"]);
    apply_ops(&mut ws, board, json!([{ "op": "update", "node": names["card/title"], "text": "Heading" }])).unwrap();
    assert_eq!(texts_in(&tree(&ws, board), names["one"]), ["Heading", "Done", "After"]);
    let error = apply_ops(
        &mut ws,
        board,
        json!([{ "op": "insert", "parent": one_slot, "node": { "type": "component", "key": "nope" } }]),
    )
    .unwrap_err();
    assert!(error.contains("inside an instance's slot"), "{error}");
}

#[test]
fn slot_content_goes_through_undo_detach_copy_and_paste() {
    let (mut ws, board, names) = card();
    let one_slot = slot_in(&tree(&ws, board), names["one"]);

    let mut journal = Journal::new(&ws);
    let before = ws.board(board).unwrap().doc.items.clone();
    let fill_slot = design(board, json!([{ "op": "slot", "node": one_slot, "children": [
        { "type": "text", "text": "Hello" }, { "type": "text", "text": "World" } ] }]));
    journal.apply(&mut ws, &fill_slot, &stamp(), TransactionKey::Gesture).unwrap();
    assert_eq!(texts_in(&tree(&ws, board), names["one"]), ["Title", "Hello", "World"]);
    assert!(journal.undo(&mut ws));
    assert_eq!(ws.board(board).unwrap().doc.items, before, "one undo step takes the content back");
    journal.redo(&mut ws);
    assert_eq!(texts_in(&tree(&ws, board), names["one"]), ["Title", "Hello", "World"]);

    // Copy and paste the instance: the copy has its own copy of the content, and keeps it too.
    let doc = &ws.board(board).unwrap().doc;
    let paste = ItemsCommand::DesignPaste(DesignPaste {
        board,
        source_board: board,
        clip: Clip::copy(doc, &[names["one"]]),
        placement: Placement::Here { at: v2(1500.0, 1500.0) },
    });
    let pasted = command::apply(&mut ws, &Command::Items(paste), &stamp()).unwrap().items[0];
    apply_ops(&mut ws, board, json!([{ "op": "update", "node": names["card/title"], "text": "Heading" }])).unwrap();
    let read = tree(&ws, board);
    assert_eq!(texts_in(&read, pasted), ["Heading", "Hello", "World"]);
    assert_eq!(texts_in(&read, names["one"]), ["Heading", "Hello", "World"]);

    // A layer pasted into the slot joins its content; pasting into the instance itself is still refused.
    let loose = apply_ops(&mut ws, board, json!([{ "op": "insert", "node": { "type": "text", "key": "t", "text": "Pasted", "y": 2000 } }]))
        .unwrap()
        .names["t"];
    let doc = &ws.board(board).unwrap().doc;
    let into = |target: Id| {
        Command::Items(ItemsCommand::DesignPaste(DesignPaste {
            board,
            source_board: board,
            clip: Clip::copy(doc, &[loose]),
            placement: Placement::IntoFrames { frames: vec![target] },
        }))
    };
    let (into_instance, into_slot) = (into(names["one"]), into(one_slot));
    assert!(command::apply(&mut ws.clone(), &into_instance, &stamp()).is_err());
    command::apply(&mut ws, &into_slot, &stamp()).unwrap();
    assert_eq!(texts_in(&tree(&ws, board), names["one"]), ["Heading", "Hello", "World", "Pasted"]);

    // Detach: the slot's copy and its content are plain frames and text.
    apply_ops(&mut ws, board, json!([{ "op": "detach", "node": names["one"] }])).unwrap();
    let read = tree(&ws, board);
    assert!(!node(&read, one_slot).slot);
    assert_eq!(texts_in(&read, names["one"]), ["Heading", "Hello", "World", "Pasted"]);
}

#[test]
fn a_main_and_its_instances_carry_a_description_that_can_be_changed() {
    let (mut ws, board, names) = card();
    let description = |ws: &Workspace, id: Id| node(&tree(ws, board), id).component.as_ref().unwrap().description.clone();
    assert_eq!(description(&ws, names["card"]).as_deref(), Some(DESCRIPTION));
    assert_eq!(description(&ws, names["one"]).as_deref(), Some(DESCRIPTION), "an instance gives its main's");
    assert_eq!(description(&ws, names["pill"]), None);
    apply_ops(
        &mut ws,
        board,
        json!([{ "op": "component_properties", "node": names["card"], "description": "  Use it for settings.  " }]),
    )
    .unwrap();
    assert_eq!(description(&ws, names["card"]).as_deref(), Some("Use it for settings."));
    apply_ops(&mut ws, board, json!([{ "op": "component_properties", "node": names["card"], "description": "" }])).unwrap();
    assert_eq!(description(&ws, names["card"]), None);
    let long = "x".repeat(components::MAX_DESCRIPTION_CHARS + 1);
    let error =
        apply_ops(&mut ws, board, json!([{ "op": "component_properties", "node": names["card"], "description": long }]))
            .unwrap_err();
    assert!(error.contains("at most"), "{error}");
}

//! The acceptance tests of the components spec (section 11, rows 1–29), one per rule. Each name says the rule and
//! each test cites its row (`C2.2` …). Row 30 is the bench in `bench.rs`.

use super::sync::{FORCE_STRUCTURAL, REBUILT};
use crate::author::{Author, Stamp};
use crate::command::{self, Command, ItemStyle, ItemTransform, ItemsDelete, ItemsReorder, Order, Outcome};
use crate::components::{self, ComponentRole, Group, Tree, definitions};
use crate::design_tree::{DesignApply, DesignCommand};
use crate::journal::{Journal, TransactionKey};
use crate::math::v2;
use crate::model::{Document, Id, Item, ItemKind, Rgba};
use crate::workspace::{BoardId, Workspace};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub(super) fn stamp() -> Stamp {
    Stamp { by: Author::User, at_ms: 0 }
}

pub(super) fn apply_ops(ws: &mut Workspace, board: BoardId, ops: Value) -> Result<Outcome, String> {
    let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).map_err(|e| e.to_string())?;
    command::apply(ws, &Command::Design(DesignCommand::Apply(apply)), &stamp()).map_err(|error| error.0)
}

pub(super) fn update(ws: &mut Workspace, board: BoardId, node: Id, props: Value) -> Result<Outcome, String> {
    let mut op = props;
    op["op"] = json!("update");
    op["node"] = json!(node);
    apply_ops(ws, board, json!([op]))
}

pub(super) fn doc(ws: &Workspace, board: BoardId) -> &Document {
    &ws.board(board).unwrap().doc
}

pub(super) fn item(ws: &Workspace, board: BoardId, id: Id) -> &Item {
    doc(ws, board).item(id).unwrap_or_else(|| panic!("item {id} exists"))
}

/// The node below `root` that carries `key`, in tree order.
pub(super) fn by_key(ws: &Workspace, board: BoardId, root: Id, key: &str) -> Id {
    let document = doc(ws, board);
    let tree = Tree::of(document);
    tree.descendants(root)
        .into_iter()
        .find(|id| document.item(*id).is_some_and(|item| item.key.as_deref() == Some(key)))
        .unwrap_or_else(|| panic!("no node `{key}` below {root}"))
}

pub(super) fn groups(ws: &Workspace, board: BoardId, id: Id) -> Vec<Group> {
    components::watch::overridden_of(item(ws, board, id)).iter().copied().collect()
}

pub(super) fn fill(ws: &Workspace, board: BoardId, id: Id) -> Rgba {
    item(ws, board, id).style.fill
}

pub(super) fn words(ws: &Workspace, board: BoardId, id: Id) -> String {
    match &item(ws, board, id).kind {
        ItemKind::Text { text, .. } => crate::richtext::plain_text(text),
        other => panic!("{other:?} is not a text"),
    }
}

pub(super) fn variant(ws: &Workspace, board: BoardId, id: Id) -> BTreeMap<String, String> {
    match &item(ws, board, id).component {
        Some(ComponentRole::Main(main)) => main.variant.clone(),
        other => panic!("{other:?} is not a main"),
    }
}

pub(super) const BLUE: Rgba = Rgba::rgb(0x25, 0x63, 0xEB);
pub(super) const RED: Rgba = Rgba::rgb(255, 0, 0);
pub(super) const GREEN: Rgba = Rgba::rgb(0, 255, 0);

/// A `Button` main (a label and a dot) and two instances of it, `a` and `b`.
pub(super) fn button_board() -> (Workspace, BoardId, BTreeMap<String, Id>) {
    let mut ws = Workspace::default();
    let board = ws.add_project("Design");
    let names = apply_ops(
        &mut ws,
        board,
        json!([
            { "op": "insert", "node": { "type": "component", "key": "button", "name": "Button", "layout": "horizontal",
              "gap": 8, "padding": 12, "radius": 6, "fill": "#2563EB", "children": [
                { "type": "text", "key": "label", "name": "label", "text": "Save", "font_size": 14, "color": "#FFFFFF" },
                { "type": "ellipse", "key": "dot", "name": "dot", "width": 8, "height": 8, "fill": "#FFFFFF" }
            ]}},
            { "op": "insert", "node": { "type": "instance", "key": "a", "component": "@button", "y": 200 } },
            { "op": "insert", "node": { "type": "instance", "key": "b", "component": "@button", "x": 300, "y": 200 } }
        ]),
    )
    .unwrap()
    .names;
    (ws, board, names)
}

// ------------------------------------------------------------------ recording (C2)

#[test]
fn an_edit_to_a_parts_fill_opacity_effect_or_text_survives_a_later_value_edit_in_the_main() {
    // Row 1 (C2.1, C4.4).
    let (mut ws, board, names) = button_board();
    let (a, b) = (names["a"], names["b"]);
    let dot = by_key(&ws, board, a, "dot");
    let label = by_key(&ws, board, a, "label");
    let blur = |radius: f32| json!([{ "kind": { "type": "layer_blur", "radius": radius } }]);
    update(&mut ws, board, dot, json!({ "fill": "#FF0000", "opacity": 0.5, "effects": blur(4.0) })).unwrap();
    update(&mut ws, board, label, json!({ "text": "Hi" })).unwrap();
    assert_eq!(groups(&ws, board, dot), [Group::Fill, Group::Effects, Group::Opacity]);
    assert!(groups(&ws, board, label).contains(&Group::Text));

    let (main_dot, main_label) = (names["button/dot"], names["button/label"]);
    update(&mut ws, board, main_dot, json!({ "fill": "#00FF00", "opacity": 0.25, "effects": blur(9.0) })).unwrap();
    update(&mut ws, board, main_label, json!({ "text": "Main" })).unwrap();

    let effect = |ws: &Workspace, id: Id| item(ws, board, id).paint.as_ref().unwrap().effects.clone();
    assert_eq!(fill(&ws, board, dot), RED);
    assert_eq!(item(&ws, board, dot).transform.opacity, 0.5);
    assert_eq!(effect(&ws, dot)[0].kind, crate::paint::EffectKind::LayerBlur { radius: 4.0 });
    assert_eq!(words(&ws, board, label), "Hi");
    let (dot_b, label_b) = (by_key(&ws, board, b, "dot"), by_key(&ws, board, b, "label"));
    assert_eq!(fill(&ws, board, dot_b), GREEN);
    assert_eq!(item(&ws, board, dot_b).transform.opacity, 0.25);
    assert_eq!(effect(&ws, dot_b)[0].kind, crate::paint::EffectKind::LayerBlur { radius: 9.0 });
    assert_eq!(words(&ws, board, label_b), "Main");
}

#[test]
fn an_unrelated_main_edit_still_reaches_an_overridden_part() {
    // Row 2 (C4.4).
    let (mut ws, board, names) = button_board();
    let dot = by_key(&ws, board, names["a"], "dot");
    update(&mut ws, board, dot, json!({ "fill": "#FF0000" })).unwrap();
    update(&mut ws, board, names["button/dot"], json!({ "opacity": 0.3 })).unwrap();
    assert_eq!(fill(&ws, board, dot), RED, "the override stays");
    assert_eq!(item(&ws, board, dot).transform.opacity, 0.3, "another group follows the main");
    assert_eq!(groups(&ws, board, dot), [Group::Fill]);
}

#[test]
fn setting_a_parts_fill_back_to_the_mains_clears_the_override() {
    // Row 3 (C2.2).
    let (mut ws, board, names) = button_board();
    let dot = by_key(&ws, board, names["a"], "dot");
    update(&mut ws, board, dot, json!({ "fill": "#FF0000" })).unwrap();
    assert_eq!(groups(&ws, board, dot), [Group::Fill]);
    update(&mut ws, board, dot, json!({ "fill": "#FFFFFF" })).unwrap();
    assert!(groups(&ws, board, dot).is_empty());
    // The same through another command (the style section).
    let style = ItemStyle { board, item: dot, fill: Some(RED), ..Default::default() };
    command::apply(&mut ws, &Command::ItemStyle(style), &stamp()).unwrap();
    assert_eq!(groups(&ws, board, dot), [Group::Fill]);
    let back = ItemStyle { board, item: dot, fill: Some(Rgba::rgb(255, 255, 255)), ..Default::default() };
    command::apply(&mut ws, &Command::ItemStyle(back), &stamp()).unwrap();
    assert!(groups(&ws, board, dot).is_empty());
}

#[test]
fn renaming_a_layer_in_the_main_keeps_the_instances_overrides_on_it() {
    // Row 4 (C4.3).
    let (mut ws, board, names) = button_board();
    let label = by_key(&ws, board, names["a"], "label");
    update(&mut ws, board, label, json!({ "text": "Hi" })).unwrap();
    update(&mut ws, board, names["button/label"], json!({ "name": "caption" })).unwrap();
    assert_eq!(by_key(&ws, board, names["a"], "label"), label, "the part keeps its id");
    assert_eq!(words(&ws, board, label), "Hi");
    assert!(groups(&ws, board, label).contains(&Group::Text));
}

#[test]
fn two_layers_with_the_same_name_keep_their_overrides_on_the_right_one() {
    // Row 5 (C4.3): by source while the main stays, by name path and place among equal names after a swap.
    let mut ws = Workspace::default();
    let board = ws.add_project("Design");
    let twin = |key: &str| {
        json!({ "op": "insert", "node": { "type": "component", "key": key, "name": key, "layout": "vertical", "children": [
            { "type": "text", "name": "Item", "text": "Item" },
            { "type": "text", "name": "Item", "text": "Item" }
        ]}})
    };
    let names = apply_ops(
        &mut ws,
        board,
        json!([twin("one"), twin("two"), { "op": "insert", "node": { "type": "instance", "key": "i", "component": "@one" } }]),
    )
    .unwrap()
    .names;
    let instance = names["i"];
    let parts = |ws: &Workspace| Tree::of(doc(ws, board)).children_of(instance).to_vec();
    let second = parts(&ws)[1];
    update(&mut ws, board, second, json!({ "text": "Second" })).unwrap();
    update(&mut ws, board, names["one"], json!({ "gap": 3 })).unwrap();
    assert_eq!((words(&ws, board, parts(&ws)[0]), words(&ws, board, parts(&ws)[1])), ("Item".into(), "Second".into()));

    apply_ops(&mut ws, board, json!([{ "op": "instance_set", "node": instance, "component": names["two"] }])).unwrap();
    assert_eq!((words(&ws, board, parts(&ws)[0]), words(&ws, board, parts(&ws)[1])), ("Item".into(), "Second".into()));
    assert!(groups(&ws, board, parts(&ws)[1]).contains(&Group::Text));
    assert!(groups(&ws, board, parts(&ws)[0]).is_empty());
}

#[test]
fn a_mode_switch_on_a_part_bound_to_a_variable_is_not_an_override() {
    // Row 6 (C2.3).
    let mut ws = Workspace::default();
    let board = ws.add_project("Design");
    let set: crate::variables::VariablesSet = serde_json::from_value(json!({
        "board": board, "variables": [{ "name": "brand", "values": { "light": "#FF0000", "dark": "#0000FF" } }]
    }))
    .unwrap();
    command::apply(&mut ws, &Command::Variables(crate::variables::VariablesCommand::Set(set)), &stamp()).unwrap();
    let names = apply_ops(
        &mut ws,
        board,
        json!([
            { "op": "insert", "node": { "type": "component", "key": "chip", "children": [
                { "type": "rect", "key": "bg", "width": 40, "height": 20, "fill": "$brand" } ]}},
            { "op": "insert", "node": { "type": "frame", "key": "screen", "y": 400, "width": 200, "height": 100, "children": [
                { "type": "instance", "key": "i", "component": "@chip" } ]}}
        ]),
    )
    .unwrap()
    .names;
    let bg = by_key(&ws, board, names["i"], "bg");
    assert_eq!(fill(&ws, board, bg), RED);
    let dark = crate::variables::VariableModeSet { board, item: Some(names["screen"]), mode: Some("dark".into()) };
    command::apply(&mut ws, &Command::Variables(crate::variables::VariablesCommand::ModeSet(dark)), &stamp()).unwrap();
    assert_eq!(fill(&ws, board, bg), Rgba::rgb(0, 0, 255), "the instance resolves in its frame's mode");
    update(&mut ws, board, names["chip/bg"], json!({ "radius": 3 })).unwrap();
    assert!(groups(&ws, board, bg).is_empty(), "a resolved value that differs by mode is not a change");
    assert_eq!(fill(&ws, board, bg), Rgba::rgb(0, 0, 255), "and a main edit keeps the mode's value");
}

#[test]
fn resizing_an_instance_does_not_record_size_overrides_on_laid_out_parts() {
    // Row 7 (C2.4).
    let mut ws = Workspace::default();
    let board = ws.add_project("Design");
    let names = apply_ops(
        &mut ws,
        board,
        json!([
            { "op": "insert", "node": { "type": "component", "key": "panel", "width": 200, "layout": "vertical",
              "padding": 10, "gap": 4, "children": [
                { "type": "text", "key": "title", "text": "Hello", "width": "fill" },
                { "type": "rect", "key": "bar", "height": 20, "width": "fill", "fill": "#999999" } ]}},
            { "op": "insert", "node": { "type": "instance", "key": "i", "component": "@panel", "y": 300 } }
        ]),
    )
    .unwrap()
    .names;
    let instance = names["i"];
    update(&mut ws, board, instance, json!({ "width": 300 })).unwrap();
    let (title, bar) = (by_key(&ws, board, instance, "title"), by_key(&ws, board, instance, "bar"));
    assert_eq!(item(&ws, board, bar).transform.size.x, 280.0, "the layout resized the part");
    assert!(groups(&ws, board, bar).is_empty() && groups(&ws, board, title).is_empty());
    update(&mut ws, board, title, json!({ "text": "A much longer title for this panel" })).unwrap();
    assert!(!groups(&ws, board, title).contains(&Group::Size), "text sizing itself is not an override");
    assert!(groups(&ws, board, title).contains(&Group::Text));
}

// ------------------------------------------------------------------ what can't be changed (C3)

#[test]
fn adding_reordering_and_reparenting_inside_an_instance_is_refused_with_the_message() {
    // Row 8 (C3.1).
    let (mut ws, board, names) = button_board();
    let a = names["a"];
    let label = by_key(&ws, board, a, "label");
    let before = ws.clone();
    for op in [
        json!({ "op": "insert", "parent": a, "node": { "type": "rect" } }),
        json!({ "op": "move", "node": label, "parent": null }),
        json!({ "op": "move", "node": label, "index": 1 }),
    ] {
        let error = apply_ops(&mut ws, board, json!([op])).unwrap_err();
        assert!(error.contains(components::watch::LOCKED_STRUCTURE), "{error}");
    }
    let reorder = ItemsReorder { board, items: vec![label], to: Order::Front };
    let error = command::apply(&mut ws, &Command::ItemsReorder(reorder), &stamp()).unwrap_err();
    assert!(error.0.contains(components::watch::LOCKED_STRUCTURE), "{}", error.0);
    let drag = ItemTransform { board, item: label, pos: Some(v2(500.0, 500.0)), ..Default::default() };
    let error = command::apply(&mut ws, &Command::ItemTransform(drag), &stamp()).unwrap_err();
    assert!(error.0.contains(components::watch::LOCKED_STRUCTURE), "{}", error.0);
    assert_eq!(ws, before, "a refused command changes nothing");
    let error = update(&mut ws, board, label, json!({ "x": 5 })).unwrap_err();
    assert!(error.contains(components::watch::LOCKED_STRUCTURE), "{error}");
}

#[test]
fn delete_on_a_part_hides_it_and_delete_on_the_root_deletes_the_instance() {
    // Row 9 (C3.3).
    let (mut ws, board, names) = button_board();
    let (a, b) = (names["a"], names["b"]);
    let dot = by_key(&ws, board, a, "dot");
    apply_ops(&mut ws, board, json!([{ "op": "delete", "node": dot }])).unwrap();
    assert!(item(&ws, board, dot).is_hidden);
    assert_eq!(groups(&ws, board, dot), [Group::Visible]);
    let label = by_key(&ws, board, a, "label");
    let delete = ItemsDelete { board, items: vec![label] };
    command::apply(&mut ws, &Command::ItemsDelete(delete), &stamp()).unwrap();
    assert!(item(&ws, board, label).is_hidden, "the Delete key hides it too");
    assert!(!item(&ws, board, by_key(&ws, board, b, "dot")).is_hidden, "other instances are untouched");
    apply_ops(&mut ws, board, json!([{ "op": "delete", "node": a }])).unwrap();
    assert!(doc(&ws, board).item(a).is_none() && doc(&ws, board).item(dot).is_none());
}

#[test]
fn copying_a_main_pastes_an_instance_and_duplicating_a_variant_in_its_set_adds_a_variant() {
    // Row 10 (C3.5).
    let (mut ws, board, names) = button_board();
    let copied = apply_ops(&mut ws, board, json!([{ "op": "copy", "node": names["button"], "key": "c" }]))
        .unwrap()
        .names["c"];
    let instance = components::instance(item(&ws, board, copied)).expect("a copy of a main is an instance");
    assert_eq!(instance.main, names["button"]);

    let (mut ws, board, names) = variants_board();
    let before = Tree::of(doc(&ws, board)).children_of(names["set"]).len();
    let added = apply_ops(&mut ws, board, json!([{ "op": "copy", "node": names["v1"], "key": "dup" }]))
        .unwrap()
        .names["dup"];
    let tree = Tree::of(doc(&ws, board));
    assert_eq!(tree.children_of(names["set"]).len(), before + 1, "it joined the set");
    assert_eq!(variant(&ws, board, added)["state"], "default 2", "with a new value");
}

#[test]
fn a_cycle_through_a_nested_instance_and_through_an_instance_swap_default_are_both_refused() {
    // Row 11 (C3.6).
    let mut ws = Workspace::default();
    let board = ws.add_project("Design");
    let names = apply_ops(
        &mut ws,
        board,
        json!([
            { "op": "insert", "node": { "type": "component", "key": "button", "name": "Button", "children": [
                { "type": "rect", "key": "bg", "width": 10, "height": 10 } ]}},
            { "op": "insert", "node": { "type": "component", "key": "card", "name": "Card", "y": 100, "children": [
                { "type": "instance", "key": "inner", "component": "@button" } ]}}
        ]),
    )
    .unwrap()
    .names;
    let error = apply_ops(
        &mut ws,
        board,
        json!([{ "op": "insert", "parent": names["button"], "node": { "type": "instance", "component": names["card"] } }]),
    )
    .unwrap_err();
    assert!(error.contains("Button → Card → Button"), "{error}");

    // Through an instance-swap property whose default is the component that holds the nested instance.
    let error = apply_ops(
        &mut ws,
        board,
        json!([{ "op": "component_properties", "node": names["card"], "add": [
            { "name": "icon", "kind": "instance_swap", "target": "inner", "default": names["card"] } ] }]),
    )
    .unwrap_err();
    assert!(error.contains("Card → Card"), "{error}");
}

// ------------------------------------------------------------------ sync (C4)

#[test]
fn a_command_on_a_board_without_components_and_a_plain_layer_drag_run_no_component_sync() {
    // Row 12 (C4.2).
    let mut plain = Workspace::default();
    let board = plain.add_project("Design");
    let names =
        apply_ops(&mut plain, board, json!([{ "op": "insert", "node": { "type": "rect", "key": "r", "width": 10, "height": 10 } }]))
            .unwrap()
            .names;
    REBUILT.with(|count| count.set(0));
    let drag = ItemTransform { board, item: names["r"], pos: Some(v2(50.0, 50.0)), ..Default::default() };
    command::apply(&mut plain, &Command::ItemTransform(drag), &stamp()).unwrap();
    assert_eq!(REBUILT.with(std::cell::Cell::get), 0);

    let (mut ws, board, _) = button_board();
    let free = apply_ops(&mut ws, board, json!([{ "op": "insert", "node": { "type": "rect", "key": "free", "x": 900,
        "width": 20, "height": 20 } }]))
    .unwrap()
    .names["free"];
    REBUILT.with(|count| count.set(0));
    let drag = ItemTransform { board, item: free, pos: Some(v2(950.0, 60.0)), ..Default::default() };
    command::apply(&mut ws, &Command::ItemTransform(drag), &stamp()).unwrap();
    assert_eq!(REBUILT.with(std::cell::Cell::get), 0, "dragging a plain layer rebuilds no instance");
    update(&mut ws, board, free, json!({ "fill": "#123456" })).unwrap();
    assert_eq!(REBUILT.with(std::cell::Cell::get), 0, "nor does editing it");
    let main_dot = free_main_dot(&ws, board);
    update(&mut ws, board, main_dot, json!({ "fill": "#654321" })).unwrap();
    assert_eq!(REBUILT.with(std::cell::Cell::get), 2, "a main edit rebuilds its two instances and no others");
}

fn free_main_dot(ws: &Workspace, board: BoardId) -> Id {
    let main = doc(ws, board).items.iter().find(|item| components::is_main(item)).unwrap().id;
    by_key(ws, board, main, "dot")
}

#[test]
fn add_remove_and_reorder_in_the_main_propagate_and_matched_parts_keep_ids_and_overrides() {
    // Row 13 (C4.5).
    let (mut ws, board, names) = button_board();
    let (a, b) = (names["a"], names["b"]);
    let label = by_key(&ws, board, a, "label");
    let dot = by_key(&ws, board, a, "dot");
    update(&mut ws, board, label, json!({ "text": "Hi" })).unwrap();
    apply_ops(
        &mut ws,
        board,
        json!([
            { "op": "insert", "parent": names["button"], "index": 0, "node": { "type": "text", "key": "extra", "text": "Extra" } },
            { "op": "move", "node": names["button/label"], "index": 2 },
            { "op": "delete", "node": names["button/dot"] }
        ]),
    )
    .unwrap();
    let keys = |instance: Id| -> Vec<Option<String>> {
        let document = doc(&ws, board);
        Tree::of(document).children_of(instance).iter().map(|id| document.item(*id).unwrap().key.clone()).collect()
    };
    let expected: Vec<Option<String>> = vec![Some("extra".into()), Some("label".into())];
    assert_eq!(keys(a), expected);
    assert_eq!(keys(b), expected);
    assert_eq!(by_key(&ws, board, a, "label"), label, "the matched part keeps its id");
    assert_eq!(words(&ws, board, label), "Hi", "and its override");
    assert!(groups(&ws, board, label).contains(&Group::Text));
    assert!(doc(&ws, board).item(dot).is_none(), "a removed node's part is gone");
}

#[test]
fn the_value_path_equals_a_full_rebuild_over_a_seeded_sequence_of_random_edits() {
    // Row 14 (C4.6).
    let (base, board, names) = button_board();
    let run = |structural: bool| -> Vec<Vec<Item>> {
        FORCE_STRUCTURAL.with(|forced| forced.set(structural));
        let mut ws = base.clone();
        let mut seed: u64 = 20_241_204;
        let mut next = move || {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            seed >> 33
        };
        let mut states = Vec::new();
        let part = |ws: &Workspace, instance: Id, key: &str| by_key(ws, board, instance, key);
        for step in 0..80_u64 {
            let colour = format!("#{:06X}", next() % 0x1_000_000);
            let ops = match next() % 10 {
                0 => json!([{ "op": "update", "node": names["button/dot"], "fill": colour }]),
                1 => json!([{ "op": "update", "node": names["button/label"], "text": format!("Main {step}") }]),
                2 => json!([{ "op": "update", "node": names["button/dot"], "opacity": (next() % 100) as f32 / 100.0 }]),
                3 => json!([{ "op": "update", "node": part(&ws, names["a"], "dot"), "fill": colour }]),
                4 => json!([{ "op": "update", "node": part(&ws, names["b"], "label"), "text": format!("B {step}") }]),
                5 => json!([{ "op": "update", "node": names["button"], "radius": (next() % 20) as f32 }]),
                6 => json!([{ "op": "update", "node": names["button"], "padding": (next() % 24) as f32 }]),
                7 => json!([{ "op": "update", "node": names["button/dot"], "visible": next() % 2 == 0 }]),
                8 => json!([{ "op": "instance_reset", "node": part(&ws, names["a"], "dot"), "groups": ["fill"] }]),
                _ => json!([{ "op": "update", "node": names["a"], "fill": colour }]),
            };
            let _ = apply_ops(&mut ws, board, ops);
            states.push(doc(&ws, board).items.clone());
        }
        FORCE_STRUCTURAL.with(|forced| forced.set(false));
        states
    };
    let (fast, full) = (run(false), run(true));
    for (step, (fast, full)) in fast.iter().zip(&full).enumerate() {
        assert_eq!(fast, full, "the two paths differ after step {step}");
    }
}

#[test]
fn one_undo_takes_back_an_edit_and_every_instance_it_changed() {
    // Row 15 (C4.7).
    let (mut ws, board, names) = button_board();
    let mut journal = Journal::new(&ws);
    let before = ws.clone();
    let apply = |ws: &mut Workspace, journal: &mut Journal, ops: Value| {
        let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).unwrap();
        journal.apply(ws, &Command::Design(DesignCommand::Apply(apply)), &stamp(), TransactionKey::Gesture).unwrap();
    };
    apply(&mut ws, &mut journal, json!([{ "op": "update", "node": names["button/dot"], "fill": "#FF0000" }]));
    assert_eq!(fill(&ws, board, by_key(&ws, board, names["a"], "dot")), RED);
    assert_eq!(fill(&ws, board, by_key(&ws, board, names["b"], "dot")), RED);
    assert!(journal.undo(&mut ws));
    assert_eq!(doc(&ws, board).items, doc(&before, board).items, "the main and both instances are back");
}

// ------------------------------------------------------------------ variants and properties (C5)

/// A `state` set with two variants (`default`, `hover`) that differ in their dot, and an instance `i` of the first.
pub(super) fn variants_board() -> (Workspace, BoardId, BTreeMap<String, Id>) {
    let mut ws = Workspace::default();
    let board = ws.add_project("Design");
    let variant = |key: &str, state: &str, dot: &str| {
        json!({ "op": "insert", "node": { "type": "component", "key": key, "variant": { "state": state },
          "layout": "horizontal", "gap": 4, "padding": 8, "fill": "#2563EB", "children": [
            { "type": "text", "key": "label", "name": "label", "text": "Save", "color": "#FFFFFF" },
            { "type": "rect", "key": "dot", "name": "dot", "width": 8, "height": 8, "fill": dot },
            { "type": "frame", "key": "body", "name": "body", "layout": "vertical", "width": 60, "height": 20 }
        ]}})
    };
    let names = apply_ops(
        &mut ws,
        board,
        json!([
            variant("v1", "default", "#FFFFFF"),
            variant("v2", "hover", "#FF0000"),
            { "op": "component_combine", "nodes": ["@v1", "@v2"], "key": "set" },
            { "op": "slot", "node": "@v1/body", "slot": true },
            { "op": "slot", "node": "@v2/body", "slot": true },
            { "op": "insert", "node": { "type": "instance", "key": "i", "component": "@v1", "y": 300 } }
        ]),
    )
    .unwrap()
    .names;
    (ws, board, names)
}

#[test]
fn a_variant_switch_keeps_overrides_where_the_variants_agree_and_drops_the_others_but_text_always() {
    // Row 16 (C5.2).
    let (mut ws, board, names) = variants_board();
    let i = names["i"];
    let (label, dot) = (by_key(&ws, board, i, "label"), by_key(&ws, board, i, "dot"));
    update(&mut ws, board, label, json!({ "text": "Hi", "color": "#00FF00" })).unwrap();
    update(&mut ws, board, dot, json!({ "fill": "#0000FF" })).unwrap();
    apply_ops(&mut ws, board, json!([{ "op": "instance_set", "node": i, "variant": { "state": "hover" } }])).unwrap();
    let ComponentRole::Instance(inner) = item(&ws, board, i).component.clone().unwrap() else { panic!() };
    assert_eq!(inner.main, names["v2"]);
    assert_eq!(words(&ws, board, label), "Hi", "text always survives");
    assert_eq!(item(&ws, board, label).style.text_color, GREEN, "the variants agree on the colour: kept");
    assert_eq!(fill(&ws, board, dot), RED, "the variants differ on the dot's fill: the override is dropped");
    assert!(!groups(&ws, board, dot).contains(&Group::Fill));
    assert!(groups(&ws, board, label).contains(&Group::TextColor));
}

#[test]
fn adding_a_variant_beside_makes_a_new_value_and_keeps_the_sets_combinations_unique() {
    // Row 17 (C5.3).
    let (mut ws, board, names) = variants_board();
    let set = names["set"];
    let added = apply_ops(
        &mut ws,
        board,
        json!([{ "op": "variant_add", "node": names["v1"], "beside": names["v2"], "property": "state", "key": "n" }]),
    )
    .unwrap()
    .names["n"];
    assert_eq!(variant(&ws, board, added)["state"], "default 2");
    let order = Tree::of(doc(&ws, board)).children_of(set).to_vec();
    assert_eq!(order, [names["v1"], names["v2"], added], "it sits right after the variant it was put beside");
    let again = apply_ops(&mut ws, board, json!([{ "op": "variant_add", "node": names["v1"], "key": "m" }]))
        .unwrap()
        .names["m"];
    assert_eq!(variant(&ws, board, again)["state"], "default 3");
    let combinations: Vec<_> = Tree::of(doc(&ws, board))
        .children_of(set)
        .iter()
        .map(|id| variant(&ws, board, *id))
        .collect();
    let unique: std::collections::BTreeSet<_> = combinations.iter().collect();
    assert_eq!(unique.len(), combinations.len(), "no repeated combination");
}

#[test]
fn picking_a_default_variant_moves_it_to_the_top_left() {
    // Row 18 (C5.4).
    let (mut ws, board, names) = variants_board();
    apply_ops(&mut ws, board, json!([{ "op": "variant_set", "node": names["v2"], "make_default": true }])).unwrap();
    let order = Tree::of(doc(&ws, board)).children_of(names["set"]).to_vec();
    assert_eq!(order, [names["v2"], names["v1"]]);
    let fresh = apply_ops(&mut ws, board, json!([{ "op": "insert", "node": { "type": "instance", "key": "n",
        "component": names["set"], "y": 600 } }]))
    .unwrap()
    .names["n"];
    assert_eq!(components::instance(item(&ws, board, fresh)).unwrap().main, names["v2"], "a new instance shows it");
}

fn chip_definitions() -> Value {
    json!([
        { "name": "has_dot", "kind": "boolean", "target": "dot", "default": true },
        { "name": "label", "kind": "text", "target": "label", "default": "Save" }
    ])
}

#[test]
fn a_boolean_default_follows_hiding_the_bound_node_in_the_main() {
    // Row 19 (C5.7).
    let mut ws = Workspace::default();
    let board = ws.add_project("Design");
    let names = apply_ops(
        &mut ws,
        board,
        json!([
            { "op": "insert", "node": { "type": "component", "key": "chip", "property_definitions": chip_definitions(),
              "layout": "horizontal", "children": [
                { "type": "text", "key": "label", "text": "Save" },
                { "type": "ellipse", "key": "dot", "width": 8, "height": 8 } ]}},
            { "op": "insert", "node": { "type": "instance", "key": "i", "component": "@chip", "y": 200 } }
        ]),
    )
    .unwrap()
    .names;
    let main = names["chip"];
    update(&mut ws, board, names["chip/dot"], json!({ "visible": false })).unwrap();
    let default = |ws: &Workspace, name: &str| {
        definitions(doc(ws, board), main).into_iter().find(|definition| definition.name == name).unwrap().default
    };
    assert_eq!(default(&ws, "has_dot"), components::PropertyValue::Bool(false));
    assert!(item(&ws, board, by_key(&ws, board, names["i"], "dot")).is_hidden, "an instance with no value follows");
    update(&mut ws, board, names["chip/label"], json!({ "text": "Send" })).unwrap();
    assert_eq!(default(&ws, "label"), components::PropertyValue::Text("Send".into()), "a text default follows the text");
    assert_eq!(words(&ws, board, by_key(&ws, board, names["i"], "label")), "Send");
}

/// A `Pill` with a `label` text property, a `Row` that holds a pill instance, and an instance of each.
pub(super) fn row_board() -> (Workspace, BoardId, BTreeMap<String, Id>) {
    let mut ws = Workspace::default();
    let board = ws.add_project("Design");
    let names = apply_ops(
        &mut ws,
        board,
        json!([
            { "op": "insert", "node": { "type": "component", "key": "pill", "name": "Pill", "layout": "horizontal",
              "property_definitions": [{ "name": "label", "kind": "text", "target": "label", "default": "Active" }],
              "children": [ { "type": "text", "key": "label", "text": "Active" } ]}},
            { "op": "insert", "node": { "type": "component", "key": "row", "name": "Row", "y": 100, "layout": "horizontal",
              "children": [ { "type": "text", "key": "name", "text": "Name" },
                            { "type": "instance", "key": "status", "component": "@pill" } ]}},
            { "op": "insert", "node": { "type": "instance", "key": "r", "component": "@row", "y": 300 } },
            { "op": "insert", "node": { "type": "instance", "key": "p", "component": "@pill", "y": 400 } }
        ]),
    )
    .unwrap()
    .names;
    (ws, board, names)
}

#[test]
fn exposed_nested_properties_are_set_from_the_outer_instance() {
    // Row 20 (C5.8).
    let (mut ws, board, names) = row_board();
    let error = apply_ops(&mut ws, board, json!([{ "op": "instance_set", "node": names["r"],
        "properties": { "Pill/label": "Paused" } }]))
    .unwrap_err();
    assert!(error.contains("exposed"), "{error}");
    apply_ops(&mut ws, board, json!([{ "op": "instance_set", "node": names["row/status"], "exposed": true }])).unwrap();
    apply_ops(&mut ws, board, json!([{ "op": "instance_set", "node": names["r"],
        "properties": { "Pill/label": "Paused" } }]))
    .unwrap();
    let nested = by_key(&ws, board, names["r"], "status");
    let label = by_key(&ws, board, nested, "label");
    assert_eq!(words(&ws, board, label), "Paused");
    assert!(groups(&ws, board, nested).contains(&Group::Props));
    assert!(components::instance(item(&ws, board, nested)).unwrap().exposed, "the flag reaches every instance");
}

#[test]
fn renaming_a_property_keeps_the_values_instances_and_nested_ones_have() {
    // Row 21 (C5.9).
    let (mut ws, board, names) = row_board();
    apply_ops(&mut ws, board, json!([{ "op": "instance_set", "node": names["row/status"], "exposed": true }])).unwrap();
    apply_ops(&mut ws, board, json!([
        { "op": "instance_set", "node": names["p"], "properties": { "label": "Solo" } },
        { "op": "instance_set", "node": names["r"], "properties": { "Pill/label": "Nested" } }
    ]))
    .unwrap();
    apply_ops(&mut ws, board, json!([{ "op": "component_properties", "node": names["pill"],
        "update": [{ "name": "label", "rename": "caption" }] }]))
    .unwrap();
    let standalone = components::instance(item(&ws, board, names["p"])).unwrap();
    assert_eq!(standalone.properties["caption"], components::PropertyValue::Text("Solo".into()));
    assert!(!standalone.properties.contains_key("label"));
    let nested = by_key(&ws, board, names["r"], "status");
    assert_eq!(
        components::instance(item(&ws, board, nested)).unwrap().properties["caption"],
        components::PropertyValue::Text("Nested".into())
    );
    assert_eq!(words(&ws, board, by_key(&ws, board, nested, "label")), "Nested");
}

// ------------------------------------------------------------------ swap, reset, detach, main (C6)

#[test]
fn a_swap_carries_same_named_properties_and_name_matched_overrides() {
    // Row 22 (C6.1).
    let mut ws = Workspace::default();
    let board = ws.add_project("Design");
    let card = |key: &str, y: i32| {
        json!({ "op": "insert", "node": { "type": "component", "key": key, "name": key, "y": y, "layout": "vertical",
          "property_definitions": [{ "name": "label", "kind": "text", "target": "label", "default": "Hello" },
                                   { "name": "only_here", "kind": "boolean", "target": "bg", "default": true }],
          "children": [ { "type": "rect", "key": "bg", "name": "bg", "width": 20, "height": 20, "fill": "#CCCCCC" },
                        { "type": "text", "key": "label", "name": "label", "text": "Hello" } ]}})
    };
    let other = json!({ "op": "insert", "node": { "type": "component", "key": "cb", "name": "cb", "y": 400,
        "layout": "vertical",
        "property_definitions": [{ "name": "label", "kind": "text", "target": "label", "default": "Hello" }],
        "children": [ { "type": "rect", "key": "bg", "name": "bg", "width": 30, "height": 30, "fill": "#DDDDDD" },
                      { "type": "text", "key": "label", "name": "label", "text": "Hello" } ]}});
    let names = apply_ops(
        &mut ws,
        board,
        json!([card("ca", 0), other, { "op": "insert", "node": { "type": "instance", "key": "i", "component": "@ca",
            "y": 700, "properties": { "label": "Hi", "only_here": false } } }]),
    )
    .unwrap()
    .names;
    let i = names["i"];
    let bg_part = by_key(&ws, board, i, "bg");
    update(&mut ws, board, bg_part, json!({ "fill": "#FF0000" })).unwrap();
    apply_ops(&mut ws, board, json!([{ "op": "instance_set", "node": i, "component": names["cb"] }])).unwrap();
    let swapped = components::instance(item(&ws, board, i)).unwrap();
    assert_eq!(swapped.main, names["cb"]);
    assert_eq!(swapped.properties.get("label"), Some(&components::PropertyValue::Text("Hi".into())));
    assert!(!swapped.properties.contains_key("only_here"), "a property the new main lacks is dropped");
    let bg = by_key(&ws, board, i, "bg");
    assert_eq!(fill(&ws, board, bg), RED, "the override moved to the part with the same name path");
    assert_eq!(item(&ws, board, bg).transform.size.x, 30.0, "while the size follows the new main");
    assert_eq!(words(&ws, board, by_key(&ws, board, i, "label")), "Hi");
}

#[test]
fn reset_clears_one_group_or_everything_and_works_when_only_the_root_changed() {
    // Row 23 (C6.2).
    let (mut ws, board, names) = button_board();
    let a = names["a"];
    let dot = by_key(&ws, board, a, "dot");
    update(&mut ws, board, dot, json!({ "fill": "#FF0000", "opacity": 0.5 })).unwrap();
    apply_ops(&mut ws, board, json!([{ "op": "instance_reset", "node": dot, "groups": ["fill"] }])).unwrap();
    assert_eq!(groups(&ws, board, dot), [Group::Opacity], "only the fill was reset");
    assert_eq!(fill(&ws, board, dot), Rgba::rgb(255, 255, 255));
    assert_eq!(item(&ws, board, dot).transform.opacity, 0.5);

    let label_part = by_key(&ws, board, a, "label");
    update(&mut ws, board, label_part, json!({ "text": "Hi" })).unwrap();
    apply_ops(&mut ws, board, json!([{ "op": "instance_reset", "node": a }])).unwrap();
    assert!(groups(&ws, board, dot).is_empty());
    assert_eq!(words(&ws, board, by_key(&ws, board, a, "label")), "Save");

    update(&mut ws, board, a, json!({ "fill": "#FF0000" })).unwrap();
    assert_eq!(groups(&ws, board, a), [Group::Fill], "the root's own change is listed");
    apply_ops(&mut ws, board, json!([{ "op": "instance_reset", "node": a }])).unwrap();
    assert!(groups(&ws, board, a).is_empty());
    assert_eq!(fill(&ws, board, a), BLUE);
}

#[test]
fn detach_keeps_the_current_values_and_nested_instances_stand_alone() {
    // Row 24 (C6.3).
    let (mut ws, board, names) = row_board();
    let r = names["r"];
    let name = by_key(&ws, board, r, "name");
    update(&mut ws, board, name, json!({ "text": "Ada" })).unwrap();
    let nested = by_key(&ws, board, r, "status");
    let nested_label = by_key(&ws, board, nested, "label");
    update(&mut ws, board, nested_label, json!({ "text": "Paused" })).unwrap();
    apply_ops(&mut ws, board, json!([{ "op": "detach", "node": r }])).unwrap();
    assert!(item(&ws, board, r).component.is_none() && item(&ws, board, name).component.is_none());
    assert_eq!(words(&ws, board, name), "Ada", "the current values stay");
    let standing = components::instance(item(&ws, board, nested)).expect("a nested instance stays an instance");
    assert!(standing.source.is_none() && standing.overridden.is_empty());
    assert_eq!(words(&ws, board, nested_label), "Paused");
    update(&mut ws, board, names["row/name"], json!({ "text": "Changed" })).unwrap();
    assert_eq!(words(&ws, board, name), "Ada", "a detached instance no longer follows the main");
    update(&mut ws, board, names["pill/label"], json!({ "text": "Fresh" })).unwrap();
    assert_eq!(words(&ws, board, nested_label), "Paused", "an override the nested instance had stays on it");
}

#[test]
fn push_writes_the_overrides_into_the_main_and_clears_them_on_the_instance() {
    // Row 25 (C6.5).
    let (mut ws, board, names) = button_board();
    let (a, b) = (names["a"], names["b"]);
    let dot = by_key(&ws, board, a, "dot");
    let error = apply_ops(&mut ws, board, json!([{ "op": "instance_push", "node": a }])).unwrap_err();
    assert!(error.contains("nothing to push"), "{error}");
    update(&mut ws, board, dot, json!({ "fill": "#FF0000", "width": 20 })).unwrap();
    assert!(groups(&ws, board, dot).contains(&Group::Size));
    apply_ops(&mut ws, board, json!([{ "op": "instance_push", "node": a }])).unwrap();
    assert_eq!(fill(&ws, board, names["button/dot"]), RED, "the main has it now");
    assert!(!groups(&ws, board, dot).contains(&Group::Fill), "and the instance no longer overrides it");
    assert_eq!(fill(&ws, board, by_key(&ws, board, b, "dot")), RED, "so the other instance follows");
    assert_eq!(item(&ws, board, names["button/dot"]).transform.size.x, 8.0, "a size is not pushed");
}

#[test]
fn a_deleted_main_is_restored_from_an_instance_and_every_other_instance_relinks() {
    // Row 26 (C6.6).
    let (mut ws, board, names) = button_board();
    let (a, b, main) = (names["a"], names["b"], names["button"]);
    let (dot_a, dot_b) = (by_key(&ws, board, a, "dot"), by_key(&ws, board, b, "dot"));
    update(&mut ws, board, dot_a, json!({ "fill": "#FF0000" })).unwrap();
    apply_ops(&mut ws, board, json!([{ "op": "delete", "node": main }])).unwrap();
    assert!(doc(&ws, board).item(main).is_none());
    assert_eq!(fill(&ws, board, dot_a), RED, "the instances keep their content");
    apply_ops(&mut ws, board, json!([{ "op": "main_restore", "node": a }])).unwrap();
    assert!(doc(&ws, board).item(main).is_some_and(components::is_main), "the main is back with its old id");
    assert_eq!(by_key(&ws, board, a, "dot"), dot_a, "the parts keep their ids");
    let ComponentRole::Part(part) = item(&ws, board, dot_a).component.clone().unwrap() else { panic!("a part") };
    update(&mut ws, board, part.source, json!({ "fill": "#00FF00" })).unwrap();
    assert_eq!(fill(&ws, board, dot_b), GREEN, "another instance follows the restored main");
}

// ------------------------------------------------------------------ slots (C7)

#[test]
fn slot_content_survives_a_main_edit_and_a_variant_switch_and_reset_slot_clears_it() {
    // Row 27 (C7.1, C7.2).
    let (mut ws, board, names) = variants_board();
    let i = names["i"];
    let slot = by_key(&ws, board, i, "body");
    apply_ops(&mut ws, board, json!([{ "op": "slot", "node": slot,
        "children": [{ "type": "text", "text": "Inside" }] }]))
    .unwrap();
    assert_eq!(groups(&ws, board, slot), [Group::Slot]);
    let content = |ws: &Workspace| -> Vec<String> {
        let slot = by_key(ws, board, i, "body");
        Tree::of(doc(ws, board)).children_of(slot).iter().map(|id| words(ws, board, *id)).collect()
    };
    assert_eq!(content(&ws), ["Inside"]);
    update(&mut ws, board, names["v1"], json!({ "padding": 20 })).unwrap();
    assert_eq!(content(&ws), ["Inside"], "a main edit keeps the content");
    apply_ops(&mut ws, board, json!([{ "op": "instance_set", "node": i, "variant": { "state": "hover" } }])).unwrap();
    assert_eq!(content(&ws), ["Inside"], "a variant switch keeps it while the new main has a slot of that name");
    let slot_part = by_key(&ws, board, i, "body");
    apply_ops(&mut ws, board, json!([{ "op": "instance_reset", "node": slot_part, "groups": ["slot"] }])).unwrap();
    assert!(content(&ws).is_empty());
    assert!(groups(&ws, board, by_key(&ws, board, i, "body")).is_empty());
}

// ------------------------------------------------------------------ opening files (C9, C1.5)

#[test]
fn a_file_with_path_overrides_opens_with_the_groups_they_named() {
    // Row 28 (C9.1).
    let (mut ws, board, names) = button_board();
    let a = names["a"];
    let label = by_key(&ws, board, a, "label");
    // The state an old build saved: the part held the patched value and the instance kept the patch map.
    {
        let document = &mut ws.board_mut(board).unwrap().doc;
        if let ItemKind::Text { text, .. } = &mut document.item_mut(label).unwrap().kind {
            *text = "Old".into();
        }
        document.item_mut(a).unwrap().style.fill = RED;
    }
    let mut value = serde_json::to_value(&ws).unwrap();
    value["version"] = json!(7);
    let items = value["boards"][board.to_string()]["doc"]["items"].as_array_mut().unwrap();
    for entry in items.iter_mut() {
        if entry["id"] == json!(a) {
            let role = &mut entry["component"];
            role["own"] = json!({ "fill": "#FF0000" });
            role["overrides"] = json!({ "label": { "text": "Old" }, "no_such_layer": { "text": "x" } });
        }
    }
    let opened = Workspace::from_json(&value.to_string()).unwrap();
    assert!(groups(&opened, board, label).contains(&Group::Text), "the path that found its part named `text`");
    assert_eq!(groups(&opened, board, a), [Group::Fill], "and the instance's own patch named `fill`");
    assert!(opened.open_notes.iter().any(|note| note.contains("1 component override")), "{:?}", opened.open_notes);
    let mut opened = opened;
    update(&mut opened, board, names["button/label"], json!({ "text": "Main" })).unwrap();
    assert_eq!(words(&opened, board, label), "Old", "the override still shows after a main edit");
    assert_eq!(fill(&opened, board, a), RED);
}

#[test]
fn every_item_field_is_in_a_group_or_in_the_never_an_override_list() {
    // Row 29 (C1.5). Destructuring `Item` without `..` stops compiling when a field is added.
    let (ws, board, names) = button_board();
    let sample = item(&ws, board, names["button"]).clone();
    let Item {
        id: _,
        name: _,
        kind: _,
        transform: _,
        style: _,
        parent: _,
        caption: _,
        is_locked: _,
        is_hidden: _,
        labels: _,
        reactions: _,
        created: _,
        edited: _,
        synced: _,
        origin: _,
        image: _,
        description: _,
        typeface: _,
        font_size: _,
        group: _,
        frame: _,
        corners: _,
        tokens: _,
        paint: _,
        projection: _,
        key: _,
        component: _,
    } = sample;
    let fields = [
        "id", "name", "kind", "transform", "style", "parent", "caption", "is_locked", "is_hidden", "labels",
        "reactions", "created", "edited", "synced", "origin", "image", "description", "typeface", "font_size",
        "group", "frame", "corners", "tokens", "paint", "projection", "key", "component",
    ];
    for field in fields {
        let is_grouped = components::ALL_GROUPS
            .iter()
            .any(|group| components::group_fields(*group).iter().any(|name| name.split('.').next() == Some(field)));
        let is_never = components::NEVER_OVERRIDDEN.contains(&field);
        assert!(is_grouped || is_never || components::NEVER_OVERRIDDEN.iter().any(|name| name.starts_with(&format!("{field}."))),
            "field `{field}` is in no group and not in the never-an-override list");
        assert!(!(is_grouped && is_never), "field `{field}` is in a group and in the never list");
    }
    // A field's sub-fields: the group list and the never list never name one twice.
    let mut seen = std::collections::BTreeSet::new();
    for group in components::ALL_GROUPS {
        for name in components::group_fields(group) {
            assert!(seen.insert(*name) || *name == "component", "`{name}` is in two groups");
            assert!(!components::NEVER_OVERRIDDEN.contains(name), "`{name}` is also never an override");
        }
    }
}

#[test]
fn a_file_that_already_holds_a_component_loop_opens_with_one_instance_detached_and_says_so() {
    // Row 11 (C3.6): the repair on open.
    let mut ws = Workspace::default();
    let board = ws.add_project("Design");
    let names = apply_ops(
        &mut ws,
        board,
        json!([
            { "op": "insert", "node": { "type": "component", "key": "button", "name": "Button", "children": [
                { "type": "rect", "width": 10, "height": 10 } ]}},
            { "op": "insert", "node": { "type": "component", "key": "card", "name": "Card", "y": 100, "children": [
                { "type": "instance", "key": "inner", "component": "@button" } ]}}
        ]),
    )
    .unwrap()
    .names;
    // What an older build could save: the button also holds an instance of the card.
    {
        let document = &mut ws.board_mut(board).unwrap().doc;
        let id = document.add_item(ItemKind::Frame(Default::default()), v2(0.0, 0.0), v2(20.0, 20.0));
        let looped = document.item_mut(id).unwrap();
        looped.frame = Some(names["button"]);
        looped.component = Some(ComponentRole::Instance(Box::new(components::Instance {
            main: names["card"],
            ..Default::default()
        })));
    }
    let opened = Workspace::from_json(&ws.to_json()).unwrap();
    assert!(
        opened.open_notes.iter().any(|note| note.contains("loop") && note.contains("Button")),
        "{:?}",
        opened.open_notes
    );
    let mut document = doc(&opened, board).clone();
    assert!(super::repair_cycles(&mut document).is_empty(), "no loop is left");
}

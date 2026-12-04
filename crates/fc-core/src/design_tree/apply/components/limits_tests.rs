//! Spec rules that sit beside the numbered acceptance tests: the override limit (`C2.7`), what a part copied out of
//! an instance becomes (`C3.4`) and one change applied to several instances at once (`C5.10`).

use super::rules_tests::{apply_ops, by_key, doc, groups, item, row_board, stamp, update, variant, variants_board, words};
use crate::command::Command;
use crate::components::{self, MAX_OVERRIDES, PropertyValue};
use crate::design_tree::{DesignApply, DesignCommand};
use crate::journal::{Journal, TransactionKey};
use crate::workspace::Workspace;
use serde_json::json;

#[test]
fn an_instance_refuses_the_edit_that_would_pass_the_override_limit_and_leaves_the_board_as_it_was() {
    // C2.7. Each part takes three groups (fill, opacity, visibility), so the limit is reached part by part.
    let mut ws = Workspace::default();
    let board = ws.add_project("Design");
    let parts = MAX_OVERRIDES / 3 + 2;
    let children: Vec<_> = (0..parts)
        .map(|index| json!({ "type": "rect", "key": format!("r{index}"), "width": 4, "height": 4, "fill": "#CCCCCC" }))
        .collect();
    let names = apply_ops(
        &mut ws,
        board,
        json!([
            { "op": "insert", "node": { "type": "component", "key": "grid", "children": children } },
            { "op": "insert", "node": { "type": "instance", "key": "i", "component": "@grid", "y": 400 } }
        ]),
    )
    .unwrap()
    .names;
    let instance = names["i"];
    let mut refused = None;
    for index in 0..parts {
        let part = by_key(&ws, board, instance, &format!("r{index}"));
        let props = json!({ "fill": "#FF0000", "opacity": 0.5, "visible": false });
        match update(&mut ws, board, part, props) {
            Ok(_) => {}
            Err(error) => {
                refused = Some((part, error));
                break;
            }
        }
    }
    let (part, error) = refused.expect("the limit is reached before every part is edited");
    assert!(error.contains(&MAX_OVERRIDES.to_string()), "{error}");
    assert!(groups(&ws, board, part).is_empty(), "the refused edit recorded nothing");
    assert_eq!(item(&ws, board, part).style.fill, crate::model::Rgba::rgb(0xCC, 0xCC, 0xCC), "and changed nothing");
}

#[test]
fn a_part_copied_out_of_an_instance_is_a_plain_node_and_a_nested_instance_stays_an_instance_of_its_main() {
    // C3.4.
    let (mut ws, board, names) = row_board();
    let row = names["r"];
    let name = by_key(&ws, board, row, "name");
    let status = by_key(&ws, board, row, "status");
    let copies = apply_ops(&mut ws, board, json!([
        { "op": "copy", "node": name, "parent": null, "key": "plain" },
        { "op": "copy", "node": status, "parent": null, "key": "nested" }
    ]))
    .unwrap()
    .names;
    let plain = item(&ws, board, copies["plain"]);
    assert!(plain.component.is_none(), "a text copied out of an instance is a plain node");
    assert_eq!(words(&ws, board, plain.id), "Name");
    let nested = components::instance(item(&ws, board, copies["nested"])).expect("a nested instance copied out");
    assert_eq!(nested.main, names["pill"], "it is an instance of its own main");
    assert_eq!(nested.source, None, "and stands on its own");
}

#[test]
fn one_apply_sets_a_property_on_several_instances_in_one_undo_step_or_on_none() {
    // C5.10 (the core part): the inspector sends one `instance_set` per selected instance in one `design_apply`.
    let (mut ws, board, names) = row_board();
    let more = apply_ops(&mut ws, board, json!([
        { "op": "insert", "node": { "type": "instance", "key": "p2", "component": names["pill"], "y": 500 } },
        { "op": "insert", "node": { "type": "instance", "key": "p3", "component": names["pill"], "y": 600 } }
    ]))
    .unwrap()
    .names;
    let all = [names["p"], more["p2"], more["p3"]];

    let mut journal = Journal::new(&ws);
    let before = ws.clone();
    let ops: Vec<_> = all
        .iter()
        .map(|id| json!({ "op": "instance_set", "node": id, "properties": { "label": "Shared" } }))
        .collect();
    let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).unwrap();
    journal.apply(&mut ws, &Command::Design(DesignCommand::Apply(apply)), &stamp(), TransactionKey::Gesture).unwrap();
    for id in all {
        let label = by_key(&ws, board, id, "label");
        assert_eq!(words(&ws, board, label), "Shared");
        assert_eq!(
            components::instance(item(&ws, board, id)).unwrap().properties["label"],
            PropertyValue::Text("Shared".into())
        );
    }
    assert!(journal.undo(&mut ws));
    assert_eq!(doc(&ws, board).items, doc(&before, board).items, "one undo takes back all three");

    let mut ops: Vec<_> = all
        .iter()
        .map(|id| json!({ "op": "instance_set", "node": id, "properties": { "label": "Never" } }))
        .collect();
    ops.push(json!({ "op": "instance_set", "node": all[2], "properties": { "no_such": "x" } }));
    let before = ws.clone();
    assert!(apply_ops(&mut ws, board, json!(ops)).is_err());
    assert_eq!(doc(&ws, board).items, doc(&before, board).items, "a bad op in the list changes none of them");
}

#[test]
fn a_set_whose_variants_repeat_a_combination_is_warned_about_and_not_refused() {
    // C5.4: `variant_set` refuses a repeat, so the set comes from a file that already holds one.
    let (mut ws, board, names) = variants_board();
    assert!(
        crate::design_tree::check::problems(doc(&ws, board), None)
            .iter()
            .all(|problem| problem.kind != crate::design_tree::check::ProblemKind::DuplicateVariant),
        "a set with distinct variants has no warning"
    );
    let first = variant(&ws, board, names["v1"]);
    let second = ws.board_mut(board).unwrap().doc.item_mut(names["v2"]).unwrap();
    if let Some(components::ComponentRole::Main(main)) = &mut second.component {
        main.variant = first;
    }
    let problems = crate::design_tree::check::problems(doc(&ws, board), None);
    let warning = problems
        .iter()
        .find(|problem| problem.kind == crate::design_tree::check::ProblemKind::DuplicateVariant)
        .expect("the repeated combination is reported");
    assert_eq!(warning.node, names["set"], "on the set");
    assert!(warning.message.contains("state=default"), "{}", warning.message);
}

//! Pasting Design layers into another project brings the variables they are bound to, by name.

use super::*;
use fc_core::design_tree::apply::UpdateOp;
use fc_core::design_tree::spec::ColorValue;
use fc_core::design_tree::{DesignApply, DesignCommand, DesignOp, NodeProps, NodeRef};
use fc_core::variables::{VariableSpec, VariableValue, VariablesCommand, VariablesSet};
use fc_core::{BoardId, BoardKind, ItemKind, Rgba, command, v2};

/// A project with one design space; returns the space.
fn design_space(app: &mut FrankApp, name: &str) -> BoardId {
    let project = app.dispatch(Command::ProjectCreate(command::ProjectCreate { name: name.into() })).unwrap();
    let space = command::BoardCreate {
        parent: project.boards[0],
        name: "Space".into(),
        kind: BoardKind::Design,
        at: None,
        wall: None,
        index: None,
    };
    app.dispatch(Command::BoardCreate(space)).unwrap().boards[0]
}

#[test]
fn a_paste_into_another_project_keeps_a_fill_bound_to_a_variable_of_the_same_name() {
    let dir = std::env::temp_dir().join(format!("fc-clipboard-test-{}-variables", std::process::id()));
    let mut app = FrankApp::new(Some(dir));
    let ctx = egui::Context::default();
    let first = design_space(&mut app, "First");
    let second = design_space(&mut app, "Second");
    app.open_board(first);
    let create = command::ItemCreate {
        board: first,
        kind: ItemKind::Rect { radius: 0.0 },
        pos: Some(v2(0.0, 0.0)),
        size: Some(v2(40.0, 40.0)),
        name: None,
        wall: None,
        index: None,
    };
    let rect = app.dispatch(Command::ItemCreate(create)).unwrap().items[0];
    let brand = VariableSpec {
        name: "brand".into(),
        value: Some(VariableValue::Text("#F25B02".into())),
        ..VariableSpec::default()
    };
    let set = VariablesSet { board: first, variables: vec![brand], ..VariablesSet::default() };
    app.dispatch(Command::Variables(VariablesCommand::Set(set))).unwrap();
    let props = NodeProps { fill: Some(ColorValue::Text("$brand".into())), ..NodeProps::default() };
    let update = DesignOp::Update(UpdateOp { node: NodeRef::Id(rect), props });
    app.dispatch(Command::Design(DesignCommand::Apply(DesignApply { board: first, ops: vec![update] }))).unwrap();

    app.sel.set(rect);
    assert!(copy_selection(&mut app, &ctx));
    app.open_board(second);
    assert!(app.ws.project_info(second).variables.is_empty());
    design::paste_here(&mut app, v2(0.0, 0.0));

    assert!(app.ws.project_info(second).variables.iter().any(|variable| variable.name == "brand"));
    let pasted = app.sel.single().expect("the pasted layer is selected");
    let item = app.doc.item(pasted).unwrap();
    assert_eq!(item.tokens.as_ref().and_then(|tokens| tokens.fill.as_deref()), Some("brand"));
    assert_eq!(item.style.fill, Rgba::rgb(0xF2, 0x5B, 0x02));
}

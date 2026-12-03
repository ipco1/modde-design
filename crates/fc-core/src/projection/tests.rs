use crate::author::{Author, Stamp};
use crate::command::{self, Command, CommandError, Outcome};
use crate::design_tree::{DesignApply, DesignCommand};
use crate::workspace::{BoardId, Workspace};
use serde_json::{Value, json};

fn apply(ws: &mut Workspace, board: BoardId, ops: Value) -> Result<Outcome, CommandError> {
    let update: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).unwrap();
    command::apply(ws, &Command::Design(DesignCommand::Apply(update)), &Stamp { by: Author::User, at_ms: 0 })
}

#[test]
fn projection_command_persists_typed_settings_atomically_and_can_clear_them() {
    let mut ws = Workspace::default();
    let board = ws.add_project("Cover");
    let names = apply(&mut ws, board, json!([
        {"op": "insert", "node": {"type": "frame", "key": "parent", "width": 640, "height": 480,
            "children": [{"type": "rect", "key": "child", "width": 300, "height": 220}]}},
        {"op": "update", "node": "@parent",
            "projection": {"rotation_x_deg": 12, "distance": 800, "pivot": {"x": 0.25, "y": 0.75}, "nested": "flatten"}},
        {"op": "update", "node": "@child", "projection": {"rotation_y_deg": -38, "z": 12}}
    ])).unwrap().names;
    let doc = &ws.board(board).unwrap().doc;
    let parent = doc.item(names["parent"]).unwrap().projection.unwrap();
    assert_eq!(parent.nested, super::NestedDepth::Flatten);
    assert_eq!(parent.distance, Some(800.0));
    assert_eq!(parent.pivot, crate::v2(0.25, 0.75));
    let child = doc.item(names["child"]).unwrap().projection.unwrap();
    assert_eq!((child.rotation_y_deg, child.z), (-38.0, 12.0));
    assert_eq!(crate::Document::from_json(&doc.to_json()).unwrap(), *doc);

    let before = ws.clone();
    let error = apply(&mut ws, board, json!([
        {"op": "update", "node": names["parent"], "projection": null},
        {"op": "update", "node": names["child"], "projection": {"distance": 0}}
    ])).unwrap_err();
    assert!(error.0.contains("perspective distance"), "{error}");
    assert_eq!(before, ws);
    assert!(apply(&mut ws, board, json!([
        {"op": "update", "node": names["child"], "projection": {"nested": "flatten"}}
    ])).unwrap_err().0.contains("only a frame or group"));

    apply(&mut ws, board, json!([
        {"op": "update", "node": names["parent"], "projection": null},
        {"op": "update", "node": names["child"], "projection": null}
    ])).unwrap();
    let doc = &ws.board(board).unwrap().doc;
    assert!(super::Scopes::new(doc).is_empty());
    assert!(!doc.to_json().contains("\"projection\""));
}

//! The Motion pen and the viewer's view aids over MCP (MO2.3.4, MO4.3.1, MO4.4, MO4.5, MO2.5): `motion_path_draw`
//! writes the position keys a person's clicks would, and `view_set` takes `motion_viewer`.


use crate::common::Session;
use fc_mcp::Server;
use serde_json::{Value, json};

fn screen(session: &mut Session) -> u64 {
    let project = session.project();
    let space = session.ok("board_create", json!({ "parent": project, "name": "App", "kind": "Design" }));
    let board = space["boards"][0].as_u64().unwrap();
    let ops = json!([{ "op": "insert", "node": { "type": "frame", "key": "screen", "name": "Screen", "width": 400,
        "height": 300, "fill": "#FAFAF9", "children": [
            { "type": "rect", "key": "dot", "name": "Dot", "x": 20, "y": 20, "width": 40, "height": 40, "fill": "#E0533D" }
        ]}}]);
    session.ok("design_apply", json!({ "board": board, "ops": ops }));
    session.ok("history_checkpoint", json!({}));
    board
}

#[test]
fn motion_path_draw_writes_position_keys_through_the_points_and_undoes_as_one_step() {
    let mut session = Session::new();
    let board = screen(&mut session);
    session.ok("composition_create", json!({ "board": board, "frame": "@screen", "duration_ms": 3000 }));
    session.ok("history_checkpoint", json!({}));
    let draw = json!({ "board": board, "nodes": ["@dot"], "start_ms": 100, "step_ms": 400, "points": [
        { "x": 100, "y": 100 }, { "x": 300, "y": 60, "path_in": [-40, 0], "path_out": [40, 0] }, { "x": 250, "y": 220 }] });
    session.ok("motion_path_draw", draw);
    session.ok("history_checkpoint", json!({}));
    let timeline = session.ok("timeline_read", json!({ "board": board, "nodes": ["@dot"], "properties": ["x", "y"] }));
    let tracks = &timeline["compositions"][0]["layers"][0]["tracks"];
    let times: Vec<f64> = tracks[0]["keys"].as_array().unwrap().iter().map(|key| key["time_ms"].as_f64().unwrap()).collect();
    assert_eq!(times, [100.0, 500.0, 900.0]);
    assert_eq!(tracks[0]["keys"][1]["path_out"], 40.0, "the middle point's handle");
    let error = session.fail("motion_path_draw", json!({ "board": board, "nodes": ["@dot"], "points": [{ "x": 1, "y": 1 }] }));
    assert!(error.contains("at least two points"), "{error}");
    session.ok("history_undo", json!({}));
    let after = session.ok("timeline_read", json!({ "board": board, "nodes": ["@dot"] }));
    let layers = after["compositions"][0].get("layers").and_then(Value::as_array);
    assert!(layers.is_none_or(|layers| layers.is_empty()), "one undo takes the path away: {after}");
}

#[test]
fn view_set_lists_the_motion_viewer_fields() {
    let dir = tempfile::tempdir().unwrap();
    let mut server = Server::new(dir.path().join("proj"), false);
    let reply = server.handle(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {} })).unwrap();
    let tools = reply["result"]["tools"].as_array().unwrap().clone();
    let view = tools.iter().find(|tool| tool["name"] == "view_set").unwrap();
    let schema = view["inputSchema"].to_string();
    assert!(schema.contains("motion_viewer"), "view_set has no motion_viewer");
    for field in ["preview_resolution", "safe_areas", "onion_before", "show_outside_frame", "snap_to_guides", "show_paths"] {
        assert!(schema.contains(field), "{field} missing from view_set's schema");
    }
    let draw = tools.iter().find(|tool| tool["name"] == "motion_path_draw").expect("a motion_path_draw tool");
    assert!(draw["inputSchema"].to_string().contains("path_out"));
    let _: Value = draw.clone();
}

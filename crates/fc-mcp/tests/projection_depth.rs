mod common;

use common::Session;
use serde_json::json;

#[test]
fn design_projection_updates_read_and_png_share_one_persisted_model() {
    let mut session = Session::new();
    let project = session.project();
    let board = session.ok("board_create", json!({"parent": project, "name": "Cover", "kind": "Design"}))["boards"][0]
        .as_u64().unwrap();
    let ids = session.ok("design_apply", json!({"board": board, "ops": [{
        "op": "insert", "node": {"type": "frame", "key": "cover", "fill": "none", "clip": true,
        "width": 160, "height": 120, "children": [
            {"type": "rect", "key": "paper", "x": 40, "y": 30, "width": 80, "height": 60, "fill": "#eb4070"}
        ]}
    }]}))["names"].clone();
    let (cover, paper) = (ids["cover"].as_u64().unwrap(), ids["paper"].as_u64().unwrap());
    let dir = tempfile::tempdir().unwrap();
    let render = |session: &mut Session, label: &str| {
        let path = dir.path().join(format!("{label}.png"));
        let reply = session.ok("design_render", json!({"board": board, "items": [cover], "save_to": path}));
        assert_eq!((reply["width"].as_u64(), reply["height"].as_u64()), (Some(160), Some(120)));
        std::fs::read(path).unwrap()
    };
    let before = render(&mut session, "before");
    session.ok("design_apply", json!({"board": board, "ops": [
        {"op": "update", "node": cover, "projection": {"distance": 240, "nested": "flatten"}},
        {"op": "update", "node": paper, "projection": {"rotation_y_deg": -38, "z": 12}}
    ]}));
    assert_eq!(session.item(board, cover).projection.unwrap().distance, Some(240.0));
    assert_eq!(session.item(board, paper).projection.unwrap().rotation_y_deg, -38.0);
    let read = session.ok("design_read", json!({"board": board, "ids": [paper]}));
    assert_eq!(read["nodes"][0]["projection"]["z"], 12.0);
    assert_ne!(before, render(&mut session, "projected"));
    let svg = session.fail("export_svg", json!({"board": board, "items": [cover]}));
    assert!(svg.contains("export a PNG"), "{svg}");
    let html = session.fail("design_export_code", json!({"board": board, "item": cover}));
    assert!(html.contains("export a PNG"), "{html}");
    session.ok("design_apply", json!({"board": board, "ops": [
        {"op": "update", "node": cover, "projection": null},
        {"op": "update", "node": paper, "projection": null}
    ]}));
    assert_eq!(before, render(&mut session, "cleared"));
}

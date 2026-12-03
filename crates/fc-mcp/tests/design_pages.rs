mod common;

use common::Session;
use serde_json::json;

#[test]
fn design_pages_tools_share_order_and_preserve_the_design_space_name() {
    let mut session = Session::new();
    let project = session.project();
    let space = session.ok("board_create", json!({"parent": project, "name": "Design", "kind": "Design"}))
        ["boards"][0].as_u64().unwrap();
    let page = session.ok("design_page_create", json!({"board": space}))["boards"][0].as_u64().unwrap();
    session.ok("design_page_rename", json!({"board": space, "name": "Screens"}));
    session.ok("design_page_set_separator", json!({"board": page, "separator_before": true}));
    session.ok("design_page_move", json!({"board": page, "before": space}));
    assert_eq!(session.ok("design_pages_read", json!({"board": page})), json!({"pages": [
        {"board": page, "name": "Page 2", "separator_before": true}, {"board": space, "name": "Screens"},
    ]}));
    session.ok("design_page_set_separator", json!({"board": page, "separator_before": false}));
    assert_eq!(session.ok("design_pages_read", json!({"board": page})), json!({"pages": [
        {"board": page, "name": "Page 2"}, {"board": space, "name": "Screens"},
    ]}));
    assert_eq!(session.item_count(space), 0);
    assert!(session.fail("design_page_move", json!({"board": page, "before": project})).contains("not a page"));
}

#[test]
fn design_apply_arrow_creates_a_named_vector_and_rejects_a_click() {
    let mut session = Session::new();
    let board = session.project();
    let args = |end_x| json!({"board": board, "ops": [
        {"op": "arrow", "start": {"x": 0, "y": 0}, "end": {"x": end_x, "y": 0}, "key": "arrow"}
    ]});
    let result = session.ok("design_apply", args(60));
    let arrow = result["names"]["arrow"].as_u64().unwrap();
    assert_eq!(session.item(board, arrow).name, "Arrow");
    assert!(matches!(session.item(board, arrow).kind, fc_core::ItemKind::Path { points, closed: false, .. } if points.len() == 5));
    assert!(session.fail("design_apply", args(0)).contains("2 units apart"));
    assert_eq!(session.item_count(board), 1);
}

#[test]
fn design_apply_section_nests_free_placed_frames_without_rendering_its_box() {
    let mut session = Session::new();
    let board = session.project();
    let section = session.ok("design_apply", json!({"board": board, "ops": [
        {"op": "insert", "node": {"type": "section", "key": "section", "width": 200, "height": 150,
            "children": [{"type": "frame", "key": "screen", "x": 40, "y": 20, "width": 30, "height": 40}]}}
    ]}));
    let root = section["names"]["section"].as_u64().unwrap();
    let screen = section["names"]["screen"].as_u64().unwrap();
    assert_eq!(session.item(board, screen).frame, Some(root));
    assert!(matches!(session.item(board, root).kind, fc_core::ItemKind::Frame(frame) if frame.role == fc_core::kinds::frame::FrameRole::Section && !frame.clips_content));
    assert_eq!(section["nodes"].as_array().unwrap().iter().find(|node| node["id"] == root).unwrap()["type"], "section");
    let export = session.ok("export_svg", json!({"board": board, "items": [root]}));
    assert_eq!(export["width"], 30.0);
    assert_eq!(export["height"], 40.0);
}

#[test]
fn design_apply_slice_exports_only_its_viewport_without_becoming_artwork() {
    let mut session = Session::new();
    let board = session.project();
    let made = session.ok("design_apply", json!({"board": board, "ops": [
        {"op": "insert", "node": {"type": "rect", "key": "art", "x": 0, "y": 0, "width": 100, "height": 80}},
        {"op": "insert", "node": {"type": "slice", "key": "slice", "x": 40, "y": 10, "width": 72, "height": 45}}
    ]}));
    let slice = made["names"]["slice"].as_u64().unwrap();
    let art = made["names"]["art"].as_u64().unwrap();
    let export = session.ok("export_svg", json!({"board": board, "items": [slice]}));
    assert_eq!(export["width"], 72.0);
    assert_eq!(export["height"], 45.0);
    let svg = export["svg"].as_str().unwrap();
    assert!(svg.contains(r#"viewBox="40 10 72 45""#));
    assert_eq!(svg.matches("<rect").count(), 1);
    assert!(session.fail("design_apply", json!({"board": board, "ops": [
        {"op": "move", "node": art, "parent": slice}
    ]})).contains("hold nodes"));
    let whole = session.ok("design_render", json!({"board": board}));
    assert_eq!(whole["width"], 100);
    let cropped = session.ok("design_render", json!({"board": board, "items": [slice]}));
    assert_eq!(cropped["width"], 72);
}

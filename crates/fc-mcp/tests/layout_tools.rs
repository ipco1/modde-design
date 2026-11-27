//! Design's text settings and auto layout over MCP: `text_typography`, `layout_set`, `layout_child`,
//! `layout_wrap` and `layout_remove`, checked in the saved workspace.

mod common;

use common::Session;
use fc_core::ItemKind;
use serde_json::json;

fn design_space(session: &mut Session) -> u64 {
    let project = session.project();
    let created = session.ok("board_create", json!({ "parent": project, "name": "Screens", "kind": "Design" }));
    created["boards"][0].as_u64().unwrap()
}

fn rect_at(session: &mut Session, board: u64, x: f32) -> u64 {
    let args = json!({
        "board": board,
        "kind": { "Rect": { "radius": 0.0 } },
        "pos": { "x": x, "y": 0.0 },
        "size": { "x": 100.0, "y": 50.0 }
    });
    session.ok("item_create", args)["items"][0].as_u64().unwrap()
}

#[test]
fn text_typography_sets_a_labels_text_settings_and_refuses_bad_values() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let label = session.create(space, json!({ "Text": { "text": "Title", "font_size": 32.0 } }));
    let args = json!({
        "board": space,
        "item": label,
        "line_height_percent": 120.0,
        "letter_spacing_percent": -2.0,
        "align": "justify",
        "resize": "auto_height",
        "case": "upper",
        "max_lines": 2
    });
    session.ok("text_typography", args);
    let typography = session.item(space, label).typeface.unwrap().typography;
    assert_eq!(typography.line_height_percent, Some(120.0));
    assert_eq!(typography.align, fc_core::typography::TextAlign::Justify);
    assert_eq!(typography.max_lines, Some(2));
    let error = session.fail("text_typography", json!({ "board": space, "item": label, "line_height_percent": 9000.0 }));
    assert!(error.contains("line height"), "{error}");
}

#[test]
fn layout_wrap_then_layout_set_and_layout_child_lay_out_the_frame() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let left = rect_at(&mut session, space, 0.0);
    let right = rect_at(&mut session, space, 200.0);
    let wrapped = session.ok("layout_wrap", json!({ "board": space, "items": [right, left] }));
    let frame = wrapped["items"][0].as_u64().unwrap();
    let padding = json!({ "top": 10.0, "right": 10.0, "bottom": 10.0, "left": 10.0 });
    session.ok("layout_set", json!({ "board": space, "item": frame, "gap": 20.0, "padding": padding }));
    let size = session.item(space, frame).transform.size;
    assert_eq!((size.x, size.y), (240.0, 70.0));
    session.ok("layout_set", json!({ "board": space, "item": frame, "width": "fixed", "direction": "vertical" }));
    session.ok("layout_child", json!({ "board": space, "item": left, "width": "fill" }));
    assert_eq!(session.item(space, left).transform.size.x, 220.0);
    let ItemKind::Frame(data) = session.item(space, frame).kind else { panic!("not a frame") };
    assert!(data.layout.is_some());
    session.ok("layout_remove", json!({ "board": space, "item": frame }));
    let error = session.fail("layout_set", json!({ "board": space, "item": left }));
    assert!(error.contains("frames"), "{error}");
}

//! Auto layout flow over MCP: space-around, space-evenly and baseline alignment (`layout_set`, `design_apply`,
//! `design_read`, `design_render`), reordering a child with a slot (`design_move`), and duplicating inside a flow
//! (`items_duplicate`), checked in the saved workspace.

mod common;

use common::Session;
use fc_core::ItemKind;
use serde_json::{Value, json};

fn design_space(session: &mut Session) -> u64 {
    let project = session.project();
    let created = session.ok("board_create", json!({ "parent": project, "name": "Screens", "kind": "Design" }));
    created["boards"][0].as_u64().unwrap()
}

/// A 400 × 100 horizontal frame holding three 80 × 40 rects, keyed `a`, `b`, `c`; returns their ids.
fn row_of_three(session: &mut Session, board: u64, extra: Value) -> (u64, [u64; 3]) {
    let mut frame = json!({ "type": "frame", "key": "row", "layout": "horizontal", "width": 400, "height": 100,
        "gap": 10, "padding": 0, "children": [
            { "type": "rect", "key": "a", "width": 80, "height": 40, "fill": "#2563EB" },
            { "type": "rect", "key": "b", "width": 80, "height": 40, "fill": "#DC2626" },
            { "type": "rect", "key": "c", "width": 80, "height": 40, "fill": "#16A34A" } ]});
    frame.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    let applied = session.ok("design_apply", json!({ "board": board, "ops": [{ "op": "insert", "node": frame }] }));
    let names = &applied["names"];
    let id = |key: &str| names[key].as_u64().unwrap();
    (id("row"), [id("a"), id("b"), id("c")])
}

fn left_edges(session: &Session, board: u64, items: &[u64]) -> Vec<f32> {
    items.iter().map(|item| session.item(board, *item).transform.aabb().min.x).collect()
}

fn render(session: &mut Session, board: u64, frame: u64, name: &str) -> Vec<u8> {
    let path = session.root().join(format!("{name}.png"));
    session.ok("design_render", json!({ "board": board, "items": [frame], "save_to": path.display().to_string() }));
    std::fs::read(path).unwrap()
}

#[test]
fn layout_set_spreads_children_with_space_around_and_space_evenly_and_design_render_shows_it() {
    let mut session = Session::new();
    let board = design_space(&mut session);
    let (frame, items) = row_of_three(&mut session, board, json!({}));
    let packed = left_edges(&session, board, &items);
    let packed_render = render(&mut session, board, frame, "packed");
    session.ok("layout_set", json!({ "board": board, "item": frame, "distribution": "space_around" }));
    let around = left_edges(&session, board, &items);
    // 400 - 240 = 160 free minus two gaps of 10 is 140; 46.67 each, 23.33 at the ends.
    assert!((around[0] - packed[0] - 140.0 / 6.0).abs() < 0.01, "{around:?}");
    assert!((around[1] - around[0] - 80.0 - 10.0 - 140.0 / 3.0).abs() < 0.01, "{around:?}");
    session.ok("layout_set", json!({ "board": board, "item": frame, "distribution": "space_evenly" }));
    let evenly = left_edges(&session, board, &items);
    assert!((evenly[0] - packed[0] - 35.0).abs() < 0.01, "{evenly:?}");
    assert!((evenly[2] - evenly[1] - 80.0 - 10.0 - 35.0).abs() < 0.01, "{evenly:?}");
    assert_ne!(packed_render, render(&mut session, board, frame, "evenly"));
    let read = session.ok("design_read", json!({ "board": board, "ids": [frame], "fields": ["layout"] }));
    assert_eq!(read["nodes"][0]["layout"]["justify"], "space_evenly");
}

#[test]
fn design_apply_justify_takes_space_around_and_space_evenly() {
    let mut session = Session::new();
    let board = design_space(&mut session);
    let (frame, items) = row_of_three(&mut session, board, json!({ "justify": "space_around" }));
    let read = session.ok("design_read", json!({ "board": board, "ids": [frame], "fields": ["layout"] }));
    assert_eq!(read["nodes"][0]["layout"]["justify"], "space_around");
    let first = left_edges(&session, board, &items)[0];
    session.ok("design_apply", json!({ "board": board, "ops": [{ "op": "update", "node": frame, "justify": "start" }] }));
    assert!(left_edges(&session, board, &items)[0] < first);
}

#[test]
fn align_baseline_lines_a_big_and_a_small_text_up_and_reads_back_and_exports_as_baseline() {
    let mut session = Session::new();
    let board = design_space(&mut session);
    let ops = json!([{ "op": "insert", "node": { "type": "frame", "key": "price", "layout": "horizontal",
        "align": "baseline", "gap": 8, "children": [
            { "type": "text", "key": "amount", "text": "$49", "font_size": 40 },
            { "type": "text", "key": "unit", "text": "per month", "font_size": 14 } ]}}]);
    let names = session.ok("design_apply", json!({ "board": board, "ops": ops }))["names"].clone();
    let (amount, unit) = (names["amount"].as_u64().unwrap(), names["unit"].as_u64().unwrap());
    let top = |session: &Session, item: u64| session.item(board, item).transform.aabb().min.y;
    assert!(top(&session, unit) > top(&session, amount), "the small text sits below the big one's top");
    let read = session.ok("design_read", json!({ "board": board, "ids": [names["price"]], "fields": ["layout"] }));
    assert_eq!(read["nodes"][0]["layout"]["align"], "baseline");
    let frame = names["price"].as_u64().unwrap();
    session.ok("layout_set", json!({ "board": board, "item": frame, "is_baseline_aligned": false }));
    assert_eq!(top(&session, unit), top(&session, amount));
    let css_of = |session: &mut Session| {
        let code = session.ok("design_export_code", json!({ "board": board, "item": frame }));
        code["css"].as_str().unwrap().to_owned()
    };
    let css = css_of(&mut session);
    assert!(css.contains("align-items: flex-start") && !css.contains("baseline"), "{css}");
    session.ok("layout_set", json!({ "board": board, "item": frame, "is_baseline_aligned": true }));
    assert!(css_of(&mut session).contains("align-items: baseline"));
}

#[test]
fn design_move_with_a_slot_reorders_a_child_in_the_flow_and_the_layout_follows() {
    let mut session = Session::new();
    let board = design_space(&mut session);
    let (_, [a, b, c]) = row_of_three(&mut session, board, json!({}));
    session.ok("design_move", json!({ "board": board, "items": [c], "slot": { "behind": a } }));
    let edges = left_edges(&session, board, &[c, a, b]);
    assert!(edges[0] < edges[1] && edges[1] < edges[2], "{edges:?}");
    let op = json!({ "op": "move", "node": c, "slot": { "in_front_of": b } });
    session.ok("design_apply", json!({ "board": board, "ops": [op] }));
    let edges = left_edges(&session, board, &[a, b, c]);
    assert!(edges[0] < edges[1] && edges[1] < edges[2], "{edges:?}");
}

#[test]
fn items_duplicate_puts_the_copy_right_after_its_original_in_the_flow() {
    let mut session = Session::new();
    let board = design_space(&mut session);
    let (frame, [a, b, _]) = row_of_three(&mut session, board, json!({ "width": "hug" }));
    let copy = session.ok("items_duplicate", json!({ "board": board, "items": [a] }))["items"][0].as_u64().unwrap();
    let edges = left_edges(&session, board, &[a, copy, b]);
    assert!(edges[0] < edges[1] && edges[1] < edges[2], "{edges:?}");
    let ItemKind::Frame(data) = session.item(board, frame).kind else { panic!("a frame") };
    assert!(data.layout.is_some());
    assert_eq!(session.item(board, copy).frame, Some(frame));
}

#[test]
fn baseline_and_spread_settings_are_refused_on_something_that_is_not_a_frame() {
    let mut session = Session::new();
    let board = design_space(&mut session);
    let (_, [a, ..]) = row_of_three(&mut session, board, json!({}));
    let set = json!({ "board": board, "item": a, "is_baseline_aligned": true, "distribution": "space_evenly" });
    let error = session.fail("layout_set", set);
    assert!(error.contains("frames"), "{error}");
}

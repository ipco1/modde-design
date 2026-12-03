//! Corner radius per corner and stroke width per side over MCP (C2.2, D6.2, D5.3): `design_apply` sets them,
//! `design_read` and `board_read` give them back, `paint_update` takes the sides, and `design_render` draws them.

mod common;

use common::Session;
use fc_core::corners::CornerRadii;
use serde_json::json;

fn design_space(session: &mut Session) -> u64 {
    let project = session.project();
    let space = session.ok("board_create", json!({ "parent": project, "name": "App", "kind": "Design" }));
    space["boards"][0].as_u64().unwrap()
}

#[test]
fn design_apply_sets_four_corners_and_design_read_gives_them_back_in_one_undo_step() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let insert = json!([{ "op": "insert", "node": { "type": "rect", "key": "card", "width": 120, "height": 80 } }]);
    let card = session.ok("design_apply", json!({ "board": space, "ops": insert }))["names"]["card"].as_u64().unwrap();
    session.ok("history_checkpoint", json!({}));
    let corners = json!({ "top_left": 24, "top_right": 24 });
    let update = json!([{ "op": "update", "node": card, "corner_radii": corners }]);
    session.ok("design_apply", json!({ "board": space, "ops": update }));
    let expected = CornerRadii { top_left: 24.0, top_right: 24.0, bottom_right: 0.0, bottom_left: 0.0 };
    assert_eq!(session.item(space, card).corners, Some(expected));
    let tree = session.ok("design_read", json!({ "board": space, "fields": ["style"] }));
    let style = &tree["nodes"][0]["style"];
    assert_eq!(style["corner_radii"]["top_left"], 24.0);
    assert_eq!(style["corner_radii"]["bottom_left"], 0.0);
    session.ok("history_undo", json!({}));
    assert_eq!(session.item(space, card).corners, None, "the whole edit is one undo step");
}

#[test]
fn design_render_draws_the_rounded_corner_and_the_bottom_only_border() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let insert = json!([{ "op": "insert", "node": { "type": "rect", "key": "card", "width": 100, "height": 60,
        "fill": "#FF0000", "stroke": "#0000FF", "corner_radii": { "top_left": 30 },
        "stroke_widths": { "bottom": 6 } } }]);
    let card = session.ok("design_apply", json!({ "board": space, "ops": insert }))["names"]["card"].clone();
    let path = session.root().join("corners.png");
    let args = json!({ "board": space, "items": [card], "scale": 1, "save_to": path.display().to_string() });
    session.ok("design_render", args);
    let picture = image::open(&path).unwrap().to_rgba8();
    assert_eq!(picture.dimensions(), (100, 60));
    let pixel = |x: u32, y: u32| picture.get_pixel(x, y).0;
    assert_eq!(pixel(0, 0)[3], 0, "the rounded top left corner is cut away");
    assert_eq!(pixel(99, 0), [255, 0, 0, 255], "the other corners stay square");
    assert_eq!(pixel(50, 30), [255, 0, 0, 255]);
    assert_eq!(pixel(50, 57), [0, 0, 255, 255], "the bottom border is inside the box");
    assert_eq!(pixel(50, 52), [255, 0, 0, 255], "the border is 6 wide, not more");
    assert_eq!(pixel(1, 30), [255, 0, 0, 255], "no border on the left");
}

#[test]
fn paint_update_sets_the_sides_and_a_rectangle_reads_them_back() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let insert = json!([{ "op": "insert", "node": { "type": "frame", "key": "page", "width": 100, "height": 60,
        "stroke": "#000000" } }]);
    let page = session.ok("design_apply", json!({ "board": space, "ops": insert }))["names"]["page"].as_u64().unwrap();
    let stroke = json!({ "sides": { "top": 0, "right": 0, "bottom": 3, "left": 0 } });
    session.ok("paint_update", json!({ "board": space, "item": page, "stroke": stroke }));
    let tree = session.ok("design_read", json!({ "board": space, "fields": ["style"] }));
    assert_eq!(tree["nodes"][0]["style"]["stroke_widths"]["bottom"], 3.0);
    assert_eq!(tree["nodes"][0]["style"]["stroke_width"], 3.0);
    let message = session.fail("paint_update", json!({ "board": space, "item": page, "stroke": { "sides":
        { "top": -1, "right": 0, "bottom": 0, "left": 0 } } }));
    assert!(message.contains("stroke widths"), "{message}");
}

#[test]
fn an_image_takes_a_radius_through_design_apply() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let image = session.create(space, json!({ "Media": { "asset": "a.png", "media": "Image" } }));
    let update = json!([{ "op": "update", "node": image, "radius": 14 }]);
    session.ok("design_apply", json!({ "board": space, "ops": update }));
    assert_eq!(session.item(space, image).corners, Some(CornerRadii::uniform(14.0)));
}

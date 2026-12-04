//! Several strokes per shape, each with its own weight, and the eye of the first fill and stroke over MCP:
//! `paint_update` and `design_apply` set them, `design_read` gives them back, `design_render` draws them stacked, and
//! Motion's `stroke_*` properties animate the first stroke.

use crate::common::Session;
use serde_json::json;

fn design_space(session: &mut Session) -> u64 {
    let project = session.project();
    let space = session.ok("board_create", json!({ "parent": project, "name": "App", "kind": "Design" }));
    space["boards"][0].as_u64().unwrap()
}

fn card(session: &mut Session, space: u64) -> u64 {
    let insert = json!([{ "op": "insert", "node": { "type": "rect", "key": "card", "width": 100, "height": 100,
        "fill": "#D9D9D9", "stroke": "#FF0000", "stroke_width": 8 } }]);
    session.ok("design_apply", json!({ "board": space, "ops": insert }))["names"]["card"].as_u64().unwrap()
}

#[test]
fn paint_update_stacks_strokes_with_their_own_weights_and_design_read_gives_them_back() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let card = card(&mut session, space);
    let blue = json!({ "color": [0, 0, 255, 255], "width": 20.0 });
    session.ok("paint_update", json!({ "board": space, "item": card, "strokes": [blue],
        "stroke": { "align": "outside" } }));
    let tree = session.ok("design_read", json!({ "board": space, "fields": ["style"] }));
    let paint = &tree["nodes"][0]["style"]["paint"];
    assert_eq!(paint["strokes"][0]["width"], 20.0);
    assert_eq!(tree["nodes"][0]["style"]["stroke_width"], 8.0, "the first stroke keeps its own weight");
    let message = session.fail("paint_update", json!({ "board": space, "item": card,
        "strokes": [{ "color": [0, 0, 0, 255], "width": -3.0 }] }));
    assert!(message.contains("weight"), "{message}");
}

#[test]
fn design_apply_sets_strokes_and_the_top_stroke_covers_the_one_below_in_the_render() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let card = card(&mut session, space);
    // The first stroke becomes the wide blue one under; the narrow red one is over it, as in Figma's stack.
    let wide = json!([{ "op": "update", "node": card, "stroke": "#0000FF", "stroke_width": 20,
        "strokes": [{ "color": [255, 0, 0, 255], "width": 8.0 }] }]);
    session.ok("design_apply", json!({ "board": space, "ops": wide }));
    session.ok("paint_update", json!({ "board": space, "item": card, "stroke": { "align": "outside" } }));
    let path = session.root().join("strokes.png");
    let args = json!({ "board": space, "items": [card], "scale": 1, "save_to": path.display().to_string() });
    session.ok("design_render", args);
    let picture = image::open(&path).unwrap().to_rgba8();
    let pixel = |x: u32, y: u32| picture.get_pixel(x, y).0;
    let (width, height) = picture.dimensions();
    assert_eq!((width, height), (140, 140), "the render has room for the widest outside stroke");
    let middle = height / 2;
    assert_eq!(pixel(width / 2, middle), [217, 217, 217, 255], "the fill shows inside");
    assert_eq!(pixel(2, middle), [0, 0, 255, 255], "the wide stroke's excess shows outside the narrow one");
    assert_eq!(pixel(16, middle), [255, 0, 0, 255], "the narrow stroke over it covers the wide one next to the shape");
}

#[test]
fn the_eye_of_the_first_fill_and_stroke_hides_them_and_item_style_removes_them() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let card = card(&mut session, space);
    let hide = json!({ "board": space, "item": card, "is_fill_visible": false, "is_stroke_visible": false });
    session.ok("paint_update", hide);
    let hidden = session.item(space, card);
    assert_eq!(hidden.style.fill.0[3], 0);
    assert_eq!(hidden.style.stroke.0[3], 0);
    let show = json!({ "board": space, "item": card, "is_fill_visible": true, "is_stroke_visible": true });
    session.ok("paint_update", show);
    let shown = session.item(space, card);
    assert_eq!(shown.style.fill.0, [217, 217, 217, 255]);
    assert_eq!(shown.style.stroke.0, [255, 0, 0, 255]);
    session.ok("item_style", json!({ "board": space, "item": card, "fill": [0, 0, 0, 0], "stroke_width": 0 }));
    let removed = session.item(space, card);
    assert_eq!((removed.style.fill.0[3], removed.style.stroke_width), (0, 0.0));
}

#[test]
fn motion_stroke_keys_grow_the_weight_of_the_first_stroke() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let insert = json!([{ "op": "insert", "node": { "type": "frame", "key": "screen", "width": 200, "height": 200,
        "children": [{ "type": "rect", "key": "card", "width": 50, "height": 50, "stroke": "#FF0000",
        "stroke_width": 4 }] } }]);
    let names = session.ok("design_apply", json!({ "board": space, "ops": insert }))["names"].clone();
    let ops = json!([
        { "op": "composition_create", "frame": names["screen"] },
        { "op": "keys_set", "nodes": [names["card"]], "property": "stroke_width",
          "keys": [{ "time_ms": 0, "value": 0 }, { "time_ms": 500, "value": 6 }] }
    ]);
    session.ok("motion_apply", json!({ "board": space, "ops": ops }));
    let read = session.ok("timeline_read", json!({ "board": space, "composition": names["screen"] }));
    assert!(read.to_string().contains("stroke_width"), "{read}");
}

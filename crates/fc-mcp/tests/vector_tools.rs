//! Design shapes over MCP: groups and masks, polygons and stars, paint (fills, gradients, stroke style, effects,
//! blend), and vector edits (points, flatten, booleans, outline stroke), checked in the saved workspace.

mod common;

use common::Session;
use serde_json::{Value, json};

fn design_space(session: &mut Session) -> u64 {
    let project = session.project();
    let created = session.ok("board_create", json!({ "parent": project, "name": "Shapes", "kind": "Design" }));
    created["boards"][0].as_u64().unwrap()
}

fn rect(session: &mut Session, board: u64, x: f32, size: [f32; 2]) -> u64 {
    let args = json!({
        "board": board,
        "kind": { "Rect": { "radius": 0.0 } },
        "pos": { "x": x, "y": 0.0 },
        "size": { "x": size[0], "y": size[1] }
    });
    let item = session.ok("item_create", args)["items"][0].as_u64().unwrap();
    // New shapes have no stroke; these tests outline and dash one.
    session.ok("item_style", json!({ "board": board, "item": item, "stroke": [24, 20, 32, 255], "stroke_width": 2.0 }));
    item
}

fn ids(value: &Value) -> Vec<u64> {
    value["items"].as_array().unwrap().iter().map(|id| id.as_u64().unwrap()).collect()
}

#[test]
fn group_create_moves_with_its_members_and_group_ungroup_frees_them() {
    let mut session = Session::new();
    let board = design_space(&mut session);
    let first = rect(&mut session, board, 0.0, [20.0, 20.0]);
    let second = rect(&mut session, board, 100.0, [20.0, 20.0]);
    let group = ids(&session.ok("group_create", json!({ "board": board, "items": [first, second] })))[0];
    assert_eq!(session.item(board, first).group, Some(group));
    let moves = json!([{ "item": group, "pos": { "x": 150.0, "y": 0.0 } }]);
    session.ok("items_move", json!({ "board": board, "moves": moves }));
    assert_eq!(session.item(board, first).transform.pos.x, 100.0);
    let freed = ids(&session.ok("group_ungroup", json!({ "board": board, "groups": [group] })));
    assert_eq!(freed, vec![first, second]);
    assert_eq!(session.item(board, first).group, None);
    assert_eq!(session.item_count(board), 2, "the group is gone");
    session.fail("group_ungroup", json!({ "board": board, "groups": [first] }));
}

#[test]
fn a_star_is_created_and_polygon_update_changes_its_points() {
    let mut session = Session::new();
    let board = design_space(&mut session);
    let star = session.create(board, json!({ "Polygon": { "corners": 5, "star_ratio": 0.4 } }));
    session.ok("polygon_update", json!({ "board": board, "item": star, "corners": 8, "is_star": false }));
    let kind = serde_json::to_value(session.item(board, star).kind).unwrap();
    assert_eq!(kind, json!({ "Polygon": { "corners": 8 } }));
    session.fail("polygon_update", json!({ "board": board, "item": star, "corners": 100 }));
}

#[test]
fn paint_update_sets_a_gradient_a_dashed_stroke_a_shadow_and_a_blend_mode() {
    let mut session = Session::new();
    let board = design_space(&mut session);
    let shape = rect(&mut session, board, 0.0, [100.0, 100.0]);
    let args = json!({
        "board": board,
        "item": shape,
        "fills": [{ "kind": { "type": "linear", "angle_degrees": 90.0, "stops": [
            { "at": 0.0, "color": [255, 0, 0, 255] },
            { "at": 1.0, "color": [0, 0, 255, 255] }
        ] } }],
        "stroke": { "align": "outside", "dashes": [6.0, 3.0], "cap": "round", "join": "bevel" },
        "effects": [{ "kind": {
            "type": "drop_shadow", "offset": { "x": 0.0, "y": 4.0 }, "blur": 8.0, "color": [0, 0, 0, 64]
        } }],
        "blend": "multiply"
    });
    session.ok("paint_update", args);
    let paint = session.item(board, shape).paint.unwrap();
    assert_eq!(paint.fills.len(), 1);
    assert_eq!(paint.stroke.dashes, vec![6.0, 3.0]);
    assert_eq!(paint.blend, fc_core::paint::BlendMode::Multiply);
    let svg = session.ok("export_svg", json!({ "board": board, "items": [shape] }));
    let text = svg["svg"].as_str().unwrap();
    assert!(
        text.contains("linearGradient") && text.contains("stroke-dasharray") && text.contains("<feMerge>"),
        "{text}"
    );
    let bad =
        json!({ "board": board, "item": shape, "effects": [{ "kind": { "type": "layer_blur", "radius": -1.0 } }] });
    session.fail("paint_update", bad);
}

#[test]
fn vector_tools_edit_flatten_combine_and_outline() {
    let mut session = Session::new();
    let board = design_space(&mut session);
    let wide = rect(&mut session, board, 0.0, [100.0, 40.0]);
    let tall = rect(&mut session, board, 50.0, [40.0, 100.0]);
    session.ok("vector_flatten", json!({ "board": board, "items": [wide] }));
    assert!(matches!(session.item(board, wide).kind, fc_core::ItemKind::Path { .. }));
    let points = json!([
        { "p": { "x": -50.0, "y": -20.0 }, "handle": { "x": 0.0, "y": 0.0 } },
        { "p": { "x": 50.0, "y": -20.0 }, "handle": { "x": 0.0, "y": 0.0 } },
        { "p": { "x": 50.0, "y": 20.0 }, "handle": { "x": 0.0, "y": 0.0 } },
        { "p": { "x": -60.0, "y": 20.0 }, "handle": { "x": 0.0, "y": 0.0 } }
    ]);
    session.ok("vector_edit", json!({ "board": board, "item": wide, "points": points }));
    assert_eq!(session.item(board, wide).transform.size.x, 110.0);
    let union = ids(&session.ok("vector_boolean", json!({ "board": board, "items": [wide, tall], "op": "union" })))[0];
    assert!(matches!(session.item(board, union).kind, fc_core::ItemKind::Path { closed: true, .. }));
    let outlined = ids(&session.ok("vector_outline", json!({ "board": board, "items": [union] })));
    assert_eq!(outlined.len(), 1);
    assert_eq!(session.item(board, union).style.stroke_width, 0.0);
    session.fail("vector_boolean", json!({ "board": board, "items": [union], "op": "union" }));
}

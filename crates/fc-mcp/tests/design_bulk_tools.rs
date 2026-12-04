//! Editing many layers at once over MCP (B5.1, B5.2, E1.3): one `design_apply` call with an update per layer is
//! one undo step, as the panel's multi-selection edit is. Three rectangles and two texts.

mod common;

use common::Session;
use fc_core::corners::CornerRadii;
use serde_json::{Value, json};

struct Layers {
    space: u64,
    rects: [u64; 3],
    texts: [u64; 2],
}

fn five_layers(session: &mut Session) -> Layers {
    let project = session.project();
    let space = session.ok("board_create", json!({ "parent": project, "name": "App", "kind": "Design" }));
    let space = space["boards"][0].as_u64().unwrap();
    let ops = json!([
        { "op": "insert", "node": { "type": "rect", "key": "a", "width": 40, "height": 40, "radius": 4 } },
        { "op": "insert", "node": { "type": "rect", "key": "b", "x": 60, "width": 40, "height": 40, "radius": 4 } },
        { "op": "insert", "node": { "type": "rect", "key": "c", "x": 120, "width": 40, "height": 40, "radius": 8 } },
        { "op": "insert", "node": { "type": "text", "key": "d", "y": 80, "text": "One", "font_size": 16 } },
        { "op": "insert", "node": { "type": "text", "key": "e", "x": 80, "y": 80, "text": "Two", "font_size": 20 } }
    ]);
    let names = session.ok("design_apply", json!({ "board": space, "ops": ops }))["names"].clone();
    session.ok("history_checkpoint", json!({}));
    let id = |key: &str| names[key].as_u64().unwrap();
    Layers { space, rects: [id("a"), id("b"), id("c")], texts: [id("d"), id("e")] }
}

fn update(node: u64, props: Value) -> Value {
    let mut op = json!({ "op": "update", "node": node });
    op.as_object_mut().unwrap().extend(props.as_object().unwrap().clone());
    op
}

#[test]
fn one_design_apply_edits_opacity_corners_and_fonts_of_five_layers_and_undoes_in_one_step() {
    let mut session = Session::new();
    let layers = five_layers(&mut session);
    let mut ops = Vec::new();
    for node in layers.rects.iter().chain(&layers.texts) {
        ops.push(update(*node, json!({ "opacity": 0.4 })));
    }
    for node in layers.rects {
        ops.push(update(node, json!({ "corner_radii": { "top_left": 0, "bottom_right": 16 } })));
    }
    for node in layers.texts {
        let font = json!({ "font_family": "Geist", "font_weight": 500, "font_size": 18, "color": "#0070D6" });
        ops.push(update(node, font));
    }
    session.ok("design_apply", json!({ "board": layers.space, "ops": ops }));
    let first = session.item(layers.space, layers.rects[0]);
    assert_eq!(first.corners, Some(CornerRadii { top_left: 0.0, top_right: 4.0, bottom_right: 16.0, bottom_left: 4.0 }));
    assert!((first.transform.opacity - 0.4).abs() < 1e-6);
    let text = session.item(layers.space, layers.texts[1]);
    let typeface = text.typeface.clone().unwrap();
    assert_eq!((typeface.family.as_deref(), typeface.weight), (Some("Geist"), 500));
    assert!(matches!(text.kind, fc_core::ItemKind::Text { font_size, .. } if font_size == 18.0));

    session.ok("history_undo", json!({}));
    for node in layers.rects.iter().chain(&layers.texts) {
        assert_eq!(session.item(layers.space, *node).transform.opacity, 1.0, "layer {node} is back");
    }
    assert_eq!(session.item(layers.space, layers.rects[2]).corners, None);
    assert_eq!(session.item(layers.space, layers.texts[1]).typeface.and_then(|typeface| typeface.family), None);
}

#[test]
fn a_radius_sent_to_a_text_refuses_the_whole_call_and_changes_nothing() {
    let mut session = Session::new();
    let layers = five_layers(&mut session);
    let mut ops: Vec<Value> = layers.rects.iter().map(|node| update(*node, json!({ "radius": 12 }))).collect();
    ops.push(update(layers.texts[0], json!({ "radius": 12 })));
    let message = session.fail("design_apply", json!({ "board": layers.space, "ops": ops }));
    assert!(message.contains("radius"), "{message}");
    assert_eq!(session.item(layers.space, layers.rects[0]).kind, fc_core::ItemKind::Rect { radius: 4.0 });
}

#[test]
fn one_design_apply_gives_three_rectangles_a_gradient_a_shadow_and_a_border_side_and_undoes_in_one_step() {
    let mut session = Session::new();
    let layers = five_layers(&mut session);
    let stops = vec![
        fc_core::paint::GradientStop::new(0.0, fc_core::Rgba::rgb(255, 0, 0)),
        fc_core::paint::GradientStop::new(1.0, fc_core::Rgba::rgb(0, 0, 255)),
    ];
    let kind = fc_core::paint::FillKind::Linear { angle_degrees: 90.0, stops };
    let gradient = serde_json::to_value(fc_core::paint::Fill { kind, opacity: 1.0, is_visible: true }).unwrap();
    let drop_shadow = fc_core::paint::EffectKind::DropShadow(fc_core::paint::Shadow::new_drop());
    let shadow = serde_json::to_value(fc_core::paint::Effect { kind: drop_shadow, is_visible: true }).unwrap();
    let mut ops = Vec::new();
    for node in layers.rects {
        let props = json!({
            "fills": [gradient], "effects": [shadow], "stroke": "#000000",
            "stroke_widths": { "top": 0, "right": 0, "bottom": 2, "left": 0 }
        });
        ops.push(update(node, props));
    }
    let applied = session.ok("design_apply", json!({ "board": layers.space, "ops": ops }));
    assert_eq!(applied["problems"], json!([]), "{applied}");
    for node in layers.rects {
        let item = session.item(layers.space, node);
        let paint = item.paint.clone().expect("paint");
        assert_eq!(paint.fills.len(), 1, "layer {node}");
        assert_eq!(paint.effects.len(), 1, "layer {node}");
        let sides = paint.stroke.sides.expect("a border per side");
        assert_eq!((sides.top, sides.bottom), (0.0, 2.0));
    }

    session.ok("history_undo", json!({}));
    for node in layers.rects {
        let item = session.item(layers.space, node);
        assert!(item.paint.is_none_or(|paint| paint.fills.is_empty() && paint.effects.is_empty()), "layer {node}");
    }
}

//! Design mode over MCP: a design space, a frame from a preset, frame settings, the layers panel's hide and reorder,
//! the typeface on `item_style`, and `export_svg`, checked in the saved workspace.

mod common;

use common::Session;
use serde_json::{Value, json};

/// A design space inside a new project, and a phone frame with a rectangle drawn over it.
fn design_space_with_a_frame(session: &mut Session) -> (u64, u64, u64) {
    let project = session.project();
    let created = session.ok("board_create", json!({ "parent": project, "name": "Screens", "kind": "Design" }));
    let space = created["boards"][0].as_u64().unwrap();
    let frame_args = json!({
        "board": space,
        "kind": { "Frame": {} },
        "pos": { "x": 0.0, "y": 0.0 },
        "size": { "x": 390.0, "y": 844.0 },
        "name": "Home"
    });
    let frame = session.ok("item_create", frame_args)["items"][0].as_u64().unwrap();
    let rect_args = json!({
        "board": space,
        "kind": { "Rect": { "radius": 12.0 } },
        "pos": { "x": 0.0, "y": -300.0 },
        "size": { "x": 300.0, "y": 100.0 }
    });
    let rect = session.ok("item_create", rect_args)["items"][0].as_u64().unwrap();
    (space, frame, rect)
}

fn workspace(session: &Session) -> fc_core::Workspace {
    fc_core::project::load(session.root()).unwrap().unwrap()
}

#[test]
fn board_create_with_the_design_kind_makes_a_design_space() {
    let mut session = Session::new();
    let (space, _, _) = design_space_with_a_frame(&mut session);
    assert_eq!(workspace(&session).board(space).unwrap().kind, fc_core::workspace::BoardKind::Design);
}

#[test]
fn frame_update_and_moving_a_frame_reach_the_saved_board() {
    let mut session = Session::new();
    let (space, frame, rect) = design_space_with_a_frame(&mut session);
    session.ok("frame_update", json!({ "board": space, "item": frame, "clips_content": false }));
    let kind = serde_json::to_value(session.item(space, frame).kind).unwrap();
    assert_eq!(kind, json!({ "Frame": { "clips_content": false } }));
    let moves = json!([{ "item": frame, "pos": { "x": 100.0, "y": 0.0 } }]);
    session.ok("items_move", json!({ "board": space, "moves": moves }));
    assert_eq!(session.item(space, rect).transform.pos.x, 100.0);
}

#[test]
fn layer_hide_and_layer_move_change_the_layers() {
    let mut session = Session::new();
    let (space, frame, rect) = design_space_with_a_frame(&mut session);
    session.ok("layer_hide", json!({ "board": space, "items": [rect], "is_hidden": true }));
    assert!(session.item(space, rect).is_hidden);
    let other_args = json!({ "board": space, "kind": "Ellipse", "pos": { "x": 900.0, "y": 0.0 } });
    let other = session.ok("item_create", other_args)["items"][0].as_u64().unwrap();
    session.ok("layer_move", json!({ "board": space, "items": [frame], "slot": { "in_front_of": other } }));
    let order: Vec<u64> = workspace(&session).board(space).unwrap().doc.items.iter().map(|item| item.id).collect();
    assert_eq!(order, vec![other, frame, rect]);
    let error = session.fail("layer_move", json!({ "board": space, "items": [frame], "slot": { "behind": rect } }));
    assert!(error.contains("inside"), "{error}");
}

#[test]
fn item_style_sets_a_text_labels_font_and_refuses_it_on_a_shape() {
    let mut session = Session::new();
    let (space, _, rect) = design_space_with_a_frame(&mut session);
    let label = session.create(space, json!({ "Text": { "text": "Title", "font_size": 32.0 } }));
    session.ok("item_style", json!({ "board": space, "item": label, "font_family": "Geist Mono", "font_weight": 700 }));
    let typeface = session.item(space, label).typeface.unwrap();
    assert_eq!((typeface.family.as_deref(), typeface.weight), (Some("Geist Mono"), 700));
    let error = session.fail("item_style", json!({ "board": space, "item": rect, "font_weight": 700 }));
    assert!(error.contains("text labels"), "{error}");
    session.fail("item_style", json!({ "board": space, "item": label, "font_weight": 650 }));
}

#[test]
fn export_svg_returns_the_frame_as_svg_and_changes_nothing() {
    let mut session = Session::new();
    let (space, frame, _) = design_space_with_a_frame(&mut session);
    let note = session.create(space, json!({ "Note": { "text": "hi" } }));
    let before = workspace(&session);
    let item_count = session.item_count(space);
    let exported = session.ok("export_svg", json!({ "board": space, "items": [frame, note] }));
    let svg = exported["svg"].as_str().unwrap();
    assert!(svg.starts_with("<svg"), "{svg}");
    assert_eq!((exported["width"].clone(), exported["height"].clone()), (json!(390.0), json!(844.0)));
    assert_eq!(exported["skipped"][0]["item"], Value::from(note));
    assert!(fc_core::svg::sanitize(svg.as_bytes()).is_ok());
    assert_eq!(workspace(&session).boards, before.boards);
    assert_eq!(session.item_count(space), item_count);
    session.fail("export_svg", json!({ "board": space, "items": [] }));
}

#[test]
fn frame_create_adds_a_preset_frame_with_its_name_and_a_custom_one_with_its_fill() {
    let mut session = Session::new();
    let project = session.project();
    let created = session.ok("board_create", json!({ "parent": project, "name": "Screens", "kind": "Design" }));
    let space = created["boards"][0].as_u64().unwrap();
    let phone = session.ok("frame_create", json!({ "board": space, "preset": "Phone" }))["items"][0].as_u64().unwrap();
    let custom_args = json!({
        "board": space,
        "size": { "x": 320.0, "y": 200.0 },
        "name": "Card",
        "fill": [250, 240, 230, 255],
        "clips_content": false
    });
    let card = session.ok("frame_create", custom_args)["items"][0].as_u64().unwrap();

    let ws = workspace(&session);
    let doc = &ws.board(space).unwrap().doc;
    let phone = doc.item(phone).unwrap();
    assert_eq!(phone.name, "Phone");
    assert_eq!(phone.transform.size, fc_core::v2(390.0, 844.0));
    let card = doc.item(card).unwrap();
    assert_eq!(card.name, "Card");
    assert_eq!(card.style.fill, fc_core::Rgba([250, 240, 230, 255]));
    assert!(matches!(&card.kind, fc_core::ItemKind::Frame(frame) if !frame.clips_content));
}

#[test]
fn frame_create_with_an_unknown_preset_is_a_tool_error() {
    let mut session = Session::new();
    let project = session.project();
    let created = session.ok("board_create", json!({ "parent": project, "name": "Screens", "kind": "Design" }));
    let space = created["boards"][0].as_u64().unwrap();
    let message = session.fail("frame_create", json!({ "board": space, "preset": "Watch" }));
    assert!(message.contains("no frame preset"), "{message}");
}

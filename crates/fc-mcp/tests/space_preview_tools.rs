//! Draft partials over MCP: a design space's preview with and without a cover frame (`space_preview_read`,
//! `frame_update` `is_cover`, DR5.21.4 and DR5.21.16) and an image with its drawings baked in (`image_export`,
//! DR5.17.6).

mod common;

use common::Session;
use serde_json::{Value, json};

/// A design space with a phone frame and a desktop frame: (space, phone, desktop).
fn space_with_two_frames(session: &mut Session) -> (u64, u64, u64) {
    let project = session.project();
    let created = session.ok("board_create", json!({ "parent": project, "name": "Screens", "kind": "Design" }));
    let space = created["boards"][0].as_u64().unwrap();
    let phone = session.ok("frame_create", json!({ "board": space, "preset": "Phone" }))["items"][0].as_u64().unwrap();
    let desktop = session.ok("frame_create", json!({ "board": space, "preset": "Desktop" }))["items"][0].as_u64();
    (space, phone, desktop.unwrap())
}

fn call(session: &mut Session, name: &str, arguments: Value) -> Value {
    let reply = session.rpc("tools/call", json!({ "name": name, "arguments": arguments }));
    assert_eq!(reply["result"]["isError"], false, "{reply}");
    reply["result"].clone()
}

#[test]
fn space_preview_read_shows_the_whole_space_then_the_cover_frame() {
    let mut session = Session::new();
    let (space, _, desktop) = space_with_two_frames(&mut session);
    let whole = call(&mut session, "space_preview_read", json!({ "board": space, "side": 256 }));
    assert_eq!(whole["content"][0]["type"], "image");
    assert_eq!(whole["content"][0]["mimeType"], "image/png");
    assert_eq!(whole["structuredContent"]["items"].as_array().unwrap().len(), 2);
    assert_eq!(whole["structuredContent"]["width"], 256, "the two frames side by side are wider than tall");

    session.ok("frame_update", json!({ "board": space, "item": desktop, "is_cover": true }));
    let kind = serde_json::to_value(session.item(space, desktop).kind).unwrap();
    assert_eq!(kind["Frame"]["is_cover"], true);
    let cover = call(&mut session, "space_preview_read", json!({ "board": space, "side": 256 }));
    let read = &cover["structuredContent"];
    assert_eq!(read["cover"], desktop);
    assert_eq!((read["width"].clone(), read["height"].clone()), (json!(256), json!(182)), "1440 × 1024");
}

#[test]
fn space_preview_read_refuses_a_draft_board_and_a_bad_side_and_reports_an_empty_space() {
    let mut session = Session::new();
    let project = session.project();
    let error = session.fail("space_preview_read", json!({ "board": project }));
    assert!(error.contains("not a design space"), "{error}");
    let created = session.ok("board_create", json!({ "parent": project, "name": "Empty", "kind": "Design" }));
    let space = created["boards"][0].as_u64().unwrap();
    let empty = session.ok("space_preview_read", json!({ "board": space }));
    assert_eq!(empty["is_empty"], true);
    session.fail("space_preview_read", json!({ "board": space, "side": 100_000 }));
}

/// A real 40 × 20 PNG, white.
fn white_png() -> Vec<u8> {
    let svg = concat!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20">"##,
        r##"<rect width="40" height="20" fill="#fff"/></svg>"##
    );
    fc_render::png(svg, fc_core::v2(40.0, 20.0), 1.0).unwrap().bytes
}

#[test]
fn image_export_saves_the_picture_with_its_drawing_at_the_pictures_size() {
    let mut session = Session::new();
    let board = session.project();
    std::fs::create_dir_all(session.root()).unwrap();
    let source = session.root().join("white.png");
    std::fs::write(&source, white_png()).unwrap();
    let files = json!([{ "path": source.display().to_string() }]);
    let image = session.ok("media_import", json!({ "board": board, "files": files }))["items"][0].as_u64().unwrap();
    let card = session.item(board, image).transform;
    let save_to = session.root().join("out").join("drawn.png");
    let args = json!({ "board": board, "item": image, "save_to": save_to.display().to_string() });
    let error = session.fail("image_export", args.clone());
    assert!(error.contains("nothing to draw"), "{error}");

    let drawing = session.create(board, json!({ "Drawing": { "attached_to": image } }));
    let (left, right) = (card.pos.x - card.size.x * 0.25, card.pos.x + card.size.x * 0.25);
    let points = json!([{ "x": left, "y": card.pos.y }, { "x": right, "y": card.pos.y }]);
    let stroke = json!({ "points": points, "color": [255, 0, 0, 255], "width": 4.0 });
    session.ok("drawing_stroke_add", json!({ "board": board, "item": drawing, "stroke": stroke }));

    let exported = call(&mut session, "image_export", args);
    assert_eq!(exported["content"][0]["type"], "image");
    assert_eq!(exported["structuredContent"]["width"], 40, "the picture's own size, not the card's");
    let bytes = std::fs::read(&save_to).unwrap();
    assert_eq!(&bytes[1..4], b"PNG");
}

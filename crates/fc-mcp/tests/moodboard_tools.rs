//! `moodboard_read`: a Draft board's colours, images and fonts, read from a design space's point of view, and an
//! image node that uses one of its assets by reference. The read's rules are in fc-core (`moodboard.rs`).

mod common;

use common::Session;
use serde_json::json;

/// A 1x1 RGBA PNG as base64.
const PNG_1X1_BASE64: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAACklEQVR4nGMAAQAABQABDQottAAAAABJRU5ErkJggg==";

#[test]
fn a_mood_boards_colours_images_and_fonts_reach_a_design_by_reference() {
    let mut session = Session::new();
    let board = session.project();
    let swatches = json!([{ "hex": "#2B1D3A", "name": "Night plum" }, { "hex": "#E8C07D", "name": "Candle" }]);
    session.ok("swatch_create", json!({ "board": board, "colors": swatches }));
    let file = json!({ "base64": PNG_1X1_BASE64, "name": "fog.png" });
    session.ok("media_import", json!({ "board": board, "files": [file] }));
    let font = session.ok("project_font_create", json!({ "project": board, "family": "Inter", "weights": [400, 600] }));
    let font_id = font["fonts"][0].clone();
    session.create(board, json!({ "Font": { "font": font_id } }));

    let read = session.ok("moodboard_read", json!({ "board": board }));
    assert_eq!(read["colors"].as_array().unwrap().len(), 2);
    assert_eq!(read["colors"][0]["token"], "night-plum");
    assert_eq!(read["colors"][1]["hex"], "#E8C07D");
    assert_eq!(read["fonts"][0]["family"], "Inter");
    assert_eq!(read["fonts"][0]["weights"], json!([400, 600]));
    let asset = read["images"][0]["asset"].as_str().unwrap().to_owned();

    let space = session.ok("board_create", json!({ "parent": board, "name": "Poster", "kind": "Design" }));
    let space = space["boards"][0].as_u64().unwrap();
    let applied = session.ok("design_apply", json!({ "board": space, "ops": [
        { "op": "insert", "node": { "type": "image", "key": "hero", "asset": asset, "width": 200, "height": 200 } }
    ]}));
    let hero = applied["names"]["hero"].as_u64().unwrap();
    match session.item(space, hero).kind {
        fc_core::ItemKind::Media { asset: used, .. } => assert_eq!(used, asset),
        other => panic!("not an image: {other:?}"),
    }
    assert_eq!(session.item_count(space), 1);
    assert!(session.root().join("assets").is_dir());
    let error = session.fail("moodboard_read", json!({ "board": 999 }));
    assert!(error.contains("999"), "{error}");
}

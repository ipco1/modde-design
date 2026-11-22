//! Swatch and font card tools over MCP (DR5.11, DR5.12), checked in the saved workspace.

mod common;

use common::Session;
use fc_core::ItemKind;
use serde_json::{Value, json};

const INTER: &[u8] = include_bytes!("../../fc-app/assets/fonts/Inter-SemiBold.ttf");

/// A PNG of two vertical bands: `left` on 3/4 of the width, `right` on the rest.
fn two_band_png(path: &std::path::Path, left: [u8; 3], right: [u8; 3]) {
    let image = image::RgbImage::from_fn(40, 10, |x, _| image::Rgb(if x < 30 { left } else { right }));
    image.save(path).unwrap();
}

fn project_colors(session: &mut Session, board: u64) -> Vec<Value> {
    let view = session.ok("board_read", json!({ "board": board }));
    view["project"]["colors"].as_array().cloned().unwrap_or_default()
}

#[test]
fn swatch_create_adds_named_project_colours_and_their_cards() {
    let mut session = Session::new();
    let board = session.project();
    let colors = json!([{ "hex": "#2563EB" }, { "hex": "#16A34A", "name": "Moss" }]);
    let created = session.ok("swatch_create", json!({ "board": board, "colors": colors, "style": "chip" }));
    assert_eq!(created["items"].as_array().unwrap().len(), 2);
    let names: Vec<Value> = project_colors(&mut session, board).iter().map(|c| c["name"].clone()).collect();
    assert_eq!(names, [json!("Royal Blue"), json!("Moss")]);
    let card = session.item(board, created["items"][0].as_u64().unwrap());
    let ItemKind::Swatch(swatch) = card.kind else { panic!("not a swatch") };
    assert_eq!(serde_json::to_value(swatch.style).unwrap(), "chip");
    assert!(session.fail("swatch_create", json!({ "board": board, "colors": [{ "hex": "boo" }] })).contains("boo"));
}

#[test]
fn a_palette_from_an_image_lands_under_it_with_its_main_colours() {
    let mut session = Session::new();
    let board = session.project();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bands.png");
    two_band_png(&path, [200, 30, 40], [20, 40, 200]);
    let imported = session.ok("media_import", json!({ "board": board, "files": [{ "path": path }] }));
    let image = imported["items"][0].as_u64().unwrap();

    let palette = session.ok("swatch_palette_from_image", json!({ "board": board, "item": image }));
    let items: Vec<u64> = palette["items"].as_array().unwrap().iter().map(|id| id.as_u64().unwrap()).collect();
    assert_eq!(items.len(), 2, "two bands, two colours");
    let hexes: Vec<Value> = project_colors(&mut session, board).iter().map(|c| c["value"].clone()).collect();
    assert_eq!(hexes.len(), 2);
    let image_bottom = session.item(board, image).transform.aabb().max.y;
    let first = session.item(board, items[0]).transform.aabb();
    assert!(first.min.y > image_bottom, "the palette sits under the image");

    assert_eq!(session.item_count(board), 3);
    let note = session.create(board, json!({ "Note": { "text": "hi" } }));
    let error = session.fail("swatch_palette_from_image", json!({ "board": board, "item": note }));
    assert!(error.contains("not an image"), "{error}");
    let error = session.fail("swatch_palette_from_image", json!({ "board": board, "item": image, "count": 12 }));
    assert!(error.contains("5–8"), "{error}");
}

#[test]
fn font_import_copies_the_file_and_adds_a_project_font_and_its_card() {
    let mut session = Session::new();
    let board = session.project();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Inter-SemiBold.ttf");
    std::fs::write(&path, INTER).unwrap();
    let imported = session.ok("font_import", json!({ "board": board, "file": { "path": path }, "sample": "Boo" }));
    assert_eq!(imported["family"], "Inter");
    assert_eq!(imported["weight"], 600);
    let view = session.ok("board_read", json!({ "board": board }));
    let font = &view["project"]["fonts"][0];
    assert_eq!(font["source"]["type"], "uploaded");
    assert_eq!(font["weights"], json!([600]));
    let card = session.item(board, imported["items"][0].as_u64().unwrap());
    let ItemKind::Font(sample) = card.kind else { panic!("not a font card") };
    assert_eq!(sample.sample, "Boo");

    let text = dir.path().join("notes.txt");
    std::fs::write(&text, "hello").unwrap();
    session.fail("font_import", json!({ "board": board, "file": { "path": text } }));
}

#[test]
fn font_update_sets_the_weights_a_card_shows() {
    let mut session = Session::new();
    let board = session.project();
    let create = json!({ "project": board, "family": "Inter", "weights": [400, 600] });
    let font = session.ok("project_font_create", create)["fonts"][0].clone();
    let card = session.create(board, json!({ "Font": { "font": font } }));
    session.ok("font_update", json!({ "board": board, "item": card, "weights": [600] }));
    let ItemKind::Font(sample) = session.item(board, card).kind else { panic!("not a font card") };
    assert_eq!(sample.weights, [600]);
    session.fail("font_update", json!({ "board": board, "item": card, "weights": [0] }));
}

#[test]
fn the_system_font_list_answers_even_on_a_machine_without_fonts() {
    let mut session = Session::new();
    let listed = session.ok("font_system_list", json!({ "query": "", "limit": 3 }));
    assert!(listed["families"].as_array().is_some_and(|families| families.len() <= 3), "{listed}");
}

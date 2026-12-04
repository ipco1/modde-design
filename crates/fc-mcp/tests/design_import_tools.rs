//! `design_import_file`: a Sketch file on disk becomes Design pages, and files that aren't one are refused.

mod common;

use common::Session;
use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};

/// A valid 1x1 RGBA PNG.
const PNG_1X1: [u8; 67] = [
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00,
    0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49,
    0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00,
    0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

fn zip_of(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in entries {
        writer.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        writer.write_all(bytes).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

/// A Sketch file with two pages: "Screens" (an artboard with a rectangle and a text) and "Extras" (an oval and a
/// picture).
fn write_sketch(dir: &Path) -> PathBuf {
    let black = json!({"red": 0.0, "green": 0.0, "blue": 0.0, "alpha": 1.0});
    let screens = json!({"name": "Screens", "layers": [{
        "_class": "artboard", "name": "Phone", "frame": {"x": 0, "y": 0, "width": 375, "height": 812},
        "layers": [
            {"_class": "rectangle", "name": "Card", "frame": {"x": 20, "y": 40, "width": 100, "height": 50}},
            {"_class": "text", "name": "Title", "frame": {"x": 20, "y": 120, "width": 120, "height": 24},
             "attributedString": {"string": "Hello", "attributes": [{"attributes": {
                "MSAttributedStringFontAttribute": {"attributes": {"name": "Inter-Bold", "size": 18}},
                "MSAttributedStringColorAttribute": black
             }}]}}
        ]
    }]});
    let extras = json!({"name": "Extras", "layers": [
        {"_class": "oval", "name": "Dot", "frame": {"x": 0, "y": 0, "width": 20, "height": 20}},
        {"_class": "bitmap", "name": "Photo", "frame": {"x": 40, "y": 0, "width": 64, "height": 64},
         "image": {"_ref": "images/p.png"}}
    ]});
    let document = json!({"pages": [{"_ref": "pages/A"}, {"_ref": "pages/B"}]});
    let bytes = zip_of(&[
        ("document.json", document.to_string().into_bytes()),
        ("pages/A.json", screens.to_string().into_bytes()),
        ("pages/B.json", extras.to_string().into_bytes()),
        ("images/p.png", PNG_1X1.to_vec()),
    ]);
    let path = dir.join("design.sketch");
    std::fs::write(&path, bytes).unwrap();
    path
}

fn design_space(session: &mut Session, project: u64) -> u64 {
    session.ok("board_create", json!({"parent": project, "name": "Design", "kind": "Design"}))["boards"][0]
        .as_u64()
        .unwrap()
}

fn ids(value: &Value) -> Vec<u64> {
    value.as_array().unwrap().iter().map(|id| id.as_u64().unwrap()).collect()
}

#[test]
fn a_sketch_file_becomes_the_pages_of_a_design_space() {
    let mut session = Session::new();
    let project = session.project();
    let space = design_space(&mut session, project);
    let dir = tempfile::tempdir().unwrap();
    let path = write_sketch(dir.path());
    let result = session.ok("design_import_file", json!({"board": space, "path": path.to_str().unwrap()}));

    // The empty space takes the first page and a second one is added.
    let pages = ids(&result["boards"]);
    assert_eq!(pages.len(), 2);
    assert_eq!(pages[0], space);
    let read = session.ok("design_pages_read", json!({"board": space}));
    let names: Vec<&str> = read["pages"].as_array().unwrap().iter().map(|page| page["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["Screens", "Extras"]);

    // Artboard, rectangle and text; oval and picture.
    assert_eq!(session.item_count(pages[0]), 3);
    assert_eq!(session.item_count(pages[1]), 2);
    let notes = result["notes"].as_array().unwrap();
    assert_eq!(notes[0], "imported 2 pages and 5 layers from a Sketch file");
}

#[test]
fn a_page_can_be_asked_for_by_name_and_is_added_beside_the_existing_ones() {
    let mut session = Session::new();
    let project = session.project();
    let space = design_space(&mut session, project);
    session.ok("design_apply", json!({"board": space, "ops": [
        {"op": "insert", "node": {"type": "rect", "width": 10, "height": 10}}
    ]}));
    let dir = tempfile::tempdir().unwrap();
    let path = write_sketch(dir.path());
    let args = json!({"board": space, "path": path.to_str().unwrap(), "pages": ["extras"]});
    let result = session.ok("design_import_file", args);
    let pages = ids(&result["boards"]);
    // The space had a layer, so the page is a new one.
    assert_eq!(pages.len(), 1);
    assert_ne!(pages[0], space);
    assert_eq!(session.item_count(space), 1);
    assert_eq!(session.item_count(pages[0]), 2);
    let read = session.ok("design_pages_read", json!({"board": space}));
    assert_eq!(read["pages"].as_array().unwrap().len(), 2);

    let missing = json!({"board": space, "path": path.to_str().unwrap(), "pages": ["Nope"]});
    assert!(session.fail("design_import_file", missing).contains("Screens, Extras"));
}

#[test]
fn files_that_are_not_importable_are_refused_with_a_reason() {
    let mut session = Session::new();
    let project = session.project();
    let space = design_space(&mut session, project);
    let dir = tempfile::tempdir().unwrap();
    let call = |session: &mut Session, path: &str| session.fail("design_import_file", json!({"board": space, "path": path}));

    assert!(call(&mut session, "design.sketch").contains("absolute"));
    let missing = dir.path().join("missing.sketch");
    assert!(call(&mut session, missing.to_str().unwrap()).contains("missing.sketch"));
    let text = dir.path().join("notes.fig");
    std::fs::write(&text, b"just some text").unwrap();
    assert!(call(&mut session, text.to_str().unwrap()).contains("not a Sketch or Figma file"));
    let truncated = dir.path().join("cut.sketch");
    std::fs::write(&truncated, b"PK\x03\x04 truncated").unwrap();
    assert!(call(&mut session, truncated.to_str().unwrap()).contains("can't be read"));
    let jam = dir.path().join("board.fig");
    std::fs::write(&jam, b"fig-jam.\x0f\x00\x00\x00").unwrap();
    assert!(call(&mut session, jam.to_str().unwrap()).contains("FigJam"));

    // A page of the file can't go into a board that isn't a design page, and nothing changes.
    let path = write_sketch(dir.path());
    let message = session.fail("design_import_file", json!({"board": project, "path": path.to_str().unwrap()}));
    assert!(message.contains("not a design page"), "{message}");
    assert_eq!(session.item_count(space), 0);
}

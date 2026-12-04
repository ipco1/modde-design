//! Tests of the Sketch and Figma importers: a Sketch zip and a fig-kiwi canvas built in memory, imported into a
//! Design space, and broken or hostile files refused without a panic. The kiwi writer below is only for these tests;
//! it writes the same format `kiwi.rs` reads.

use super::*;
use crate::author::{Author, Stamp};
use crate::command::{self, Command};
use crate::design_pages::{self, PagesCommand};
use crate::math::{V2, v2};
use crate::model::{ItemKind, Rgba};
use crate::workspace::{BoardKind, Workspace};
use serde_json::{Value, json};
use std::io::Write;
use std::path::PathBuf;

/// A valid 1x1 RGBA PNG.
const PNG_1X1: [u8; 67] = [
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00,
    0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49,
    0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00,
    0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

fn stamp() -> Stamp {
    Stamp { by: Author::User, at_ms: 0 }
}

/// A workspace with a project and an empty Design space in it.
fn design_space() -> (Workspace, BoardId) {
    let mut workspace = Workspace::default();
    let project = workspace.add_project("Manor");
    let space = workspace.add_child(project, "Design", BoardKind::Design, V2::ZERO).unwrap();
    (workspace, space)
}

fn import(workspace: &mut Workspace, import: DesignImport) -> Result<crate::command::Outcome, crate::CommandError> {
    command::apply(workspace, &Command::DesignPages(PagesCommand::Import(import)), &stamp())
}

fn write_file(dir: &std::path::Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

fn zip_of(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in entries {
        writer.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        writer.write_all(bytes).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

fn find<'a>(workspace: &'a Workspace, board: BoardId, name: &str) -> &'a crate::model::Item {
    let items = &workspace.board(board).unwrap().doc.items;
    items.iter().find(|item| item.name == name).unwrap_or_else(|| panic!("no layer named {name}"))
}

// ---------------------------------------------------------------------------------------------------------------
// Sketch.

fn color(red: f64, green: f64, blue: f64, alpha: f64) -> Value {
    json!({"_class": "color", "red": red, "green": green, "blue": blue, "alpha": alpha})
}

fn home_page() -> Value {
    let black = color(0.0, 0.0, 0.0, 1.0);
    json!({
        "_class": "page",
        "name": "Home",
        "layers": [
            {
                "_class": "artboard", "name": "Phone", "frame": {"x": 0, "y": 0, "width": 375, "height": 812},
                "hasBackgroundColor": true, "backgroundColor": color(1.0, 1.0, 1.0, 1.0),
                "layers": [
                    {
                        "_class": "rectangle", "name": "Card", "fixedRadius": 8,
                        "frame": {"x": 20, "y": 40, "width": 100, "height": 50},
                        "style": {
                            "fills": [{"isEnabled": true, "fillType": 0, "color": color(1.0, 0.0, 0.0, 1.0)}],
                            "borders": [{"isEnabled": true, "color": black, "thickness": 2, "position": 1}],
                            "shadows": [{
                                "isEnabled": true, "blurRadius": 4, "offsetX": 0, "offsetY": 2, "spread": 0,
                                "color": color(0.0, 0.0, 0.0, 0.25)
                            }]
                        }
                    },
                    {
                        "_class": "text", "name": "Hello", "textBehaviour": 1,
                        "frame": {"x": 20, "y": 120, "width": 120, "height": 24},
                        "attributedString": {"string": "Hello", "attributes": [{"location": 0, "length": 5, "attributes": {
                            "MSAttributedStringFontAttribute": {
                                "_class": "fontDescriptor", "attributes": {"name": "Helvetica-Bold", "size": 20}
                            },
                            "MSAttributedStringColorAttribute": black,
                            "paragraphStyle": {"_class": "paragraphStyle", "alignment": 2}
                        }}]}
                    },
                    {
                        "_class": "symbolInstance", "name": "Use button", "symbolID": "S1",
                        "frame": {"x": 20, "y": 200, "width": 100, "height": 40}, "overrideValues": [{"value": "x"}]
                    },
                    {"_class": "slice", "name": "Export", "frame": {"x": 0, "y": 0, "width": 10, "height": 10}},
                    {
                        "_class": "rectangle", "name": "Mask", "hasClippingMask": true,
                        "frame": {"x": 0, "y": 0, "width": 10, "height": 10}
                    }
                ]
            },
            {
                "_class": "group", "name": "Dots", "frame": {"x": 10, "y": 900, "width": 80, "height": 80},
                "layers": [
                    {"_class": "oval", "name": "Dot", "frame": {"x": 5, "y": 5, "width": 20, "height": 20}},
                    {
                        "_class": "shapePath", "name": "Zig", "isClosed": false,
                        "frame": {"x": 0, "y": 40, "width": 60, "height": 30},
                        "points": [
                            {"point": "{0, 0}", "hasCurveFrom": false, "hasCurveTo": false},
                            {"point": "{1, 1}", "hasCurveFrom": true, "curveFrom": "{1, 0.5}", "hasCurveTo": false}
                        ],
                        "style": {"borders": [{"isEnabled": true, "color": black, "thickness": 1, "position": 0}]}
                    }
                ]
            },
            {
                "_class": "bitmap", "name": "Photo", "frame": {"x": 400, "y": 0, "width": 64, "height": 64},
                "image": {"_class": "MSJSONFileReference", "_ref_class": "MSImageData", "_ref": "images/p.png"}
            },
            {"_class": "rectangle", "name": "Broken", "rotation": "not a number"}
        ]
    })
}

fn symbols_page() -> Value {
    json!({
        "_class": "page",
        "name": "Symbols",
        "layers": [{
            "_class": "symbolMaster", "name": "Button", "symbolID": "S1",
            "frame": {"x": 0, "y": 0, "width": 100, "height": 40},
            "hasBackgroundColor": true, "backgroundColor": color(0.1, 0.4, 0.9, 1.0),
            "layers": [{
                "_class": "rectangle", "name": "Fill", "fixedRadius": 6,
                "frame": {"x": 0, "y": 0, "width": 100, "height": 40}
            }]
        }]
    })
}

fn sketch_file(dir: &std::path::Path) -> PathBuf {
    let document = json!({
        "_class": "document",
        "pages": [
            {"_class": "MSJSONFileReference", "_ref_class": "MSImmutablePage", "_ref": "pages/AAA"},
            {"_class": "MSJSONFileReference", "_ref_class": "MSImmutablePage", "_ref": "pages/BBB"}
        ],
        "layerStyles": {"objects": [{"name": "Shared"}]},
        "foreignSymbols": [{"name": "Library symbol"}]
    });
    let bytes = zip_of(&[
        ("document.json", document.to_string().into_bytes()),
        ("pages/AAA.json", home_page().to_string().into_bytes()),
        ("pages/BBB.json", symbols_page().to_string().into_bytes()),
        ("images/p.png", PNG_1X1.to_vec()),
    ]);
    write_file(dir, "design.sketch", &bytes)
}

#[test]
fn a_sketch_file_becomes_pages_with_its_layers() {
    let dir = tempfile::tempdir().unwrap();
    let assets = dir.path().join("assets");
    let (mut workspace, space) = design_space();
    let file = sketch_file(dir.path());
    let read = read(space, &file, &assets, &[]).unwrap();
    assert_eq!(read.format, ImportFormat::Sketch);
    assert_eq!(read.pages.iter().map(|page| page.name.as_str()).collect::<Vec<_>>(), ["Home", "Symbols"]);

    let outcome = import(&mut workspace, read).unwrap();
    // The empty space takes the first page; the second is a new page of the same space.
    assert_eq!(outcome.boards.len(), 2);
    assert_eq!(outcome.boards[0], space);
    let pages = design_pages::read(&workspace, space).unwrap();
    assert_eq!(pages.iter().map(|page| page.name.as_str()).collect::<Vec<_>>(), ["Home", "Symbols"]);

    let home = outcome.boards[0];
    let card = find(&workspace, home, "Card");
    assert!(matches!(card.kind, ItemKind::Rect { .. }));
    assert_eq!(card.style.fill, Rgba([255, 0, 0, 255]));
    assert_eq!(card.style.stroke_width, 2.0);
    // The artboard is at the origin, so the card's centre is its frame's corner plus half its size.
    assert_eq!(card.transform.pos, v2(70.0, 65.0));
    assert_eq!(card.paint.as_ref().map(|paint| paint.effects.len()), Some(1));

    let hello = find(&workspace, home, "Hello");
    assert!(matches!(&hello.kind, ItemKind::Text { text, font_size } if text == "Hello" && *font_size == 20.0));
    let typeface = hello.typeface.as_ref().unwrap();
    assert_eq!((typeface.family.as_deref(), typeface.weight), (Some("Helvetica"), 700));

    // A group doesn't move the origin: the dot is at its own frame plus the group's.
    assert_eq!(find(&workspace, home, "Dot").transform.pos, v2(25.0, 915.0));
    let zig = find(&workspace, home, "Zig");
    assert!(matches!(&zig.kind, ItemKind::Path { closed: false, points } if points.len() == 2));
    let photo = find(&workspace, home, "Photo");
    let ItemKind::Media { asset, .. } = &photo.kind else { panic!("the bitmap is not an image") };
    assert!(crate::assets::asset_path(&assets, asset).is_file());

    let doc = &workspace.board(home).unwrap().doc;
    assert!(
        doc.items.iter().any(|item| crate::components::instance(item).is_some()),
        "an instance of Button; notes: {:?}",
        outcome.notes
    );
    let symbols = &workspace.board(outcome.boards[1]).unwrap().doc;
    assert!(symbols.items.iter().any(crate::components::is_main), "Button is a component");

    let notes = outcome.notes.join("\n");
    for dropped in
        ["slice layers", "clipping masks", "shared layer styles", "symbols from libraries", "could not be read"]
    {
        assert!(notes.contains(dropped), "{dropped} is listed: {notes}");
    }
    assert!(notes.contains("curves with unequal handles"), "{notes}");
    assert!(notes.contains("symbol overrides"), "{notes}");
}

#[test]
fn a_sketch_import_can_name_the_pages_it_wants() {
    let dir = tempfile::tempdir().unwrap();
    let (_workspace, space) = design_space();
    let file = sketch_file(dir.path());
    let only = read(space, &file, &dir.path().join("assets"), &["symbols".to_owned()]).unwrap();
    assert_eq!(only.pages.len(), 1);
    assert_eq!(only.pages[0].name, "Symbols");
    let error = read(space, &file, &dir.path().join("assets"), &["Nope".to_owned()]).unwrap_err();
    assert!(matches!(&error, ImportError::NoSuchPage { available, .. } if available == "Home, Symbols"));
}

#[test]
fn an_instance_whose_component_is_not_in_the_file_becomes_an_empty_frame() {
    let dir = tempfile::tempdir().unwrap();
    let (mut workspace, space) = design_space();
    let page = json!({"_class": "page", "name": "Only", "layers": [{
        "_class": "symbolInstance", "name": "Lost", "symbolID": "GONE", "frame": {"x": 0, "y": 0, "width": 30, "height": 20}
    }]});
    let document = json!({"pages": [{"_ref": "pages/A"}]});
    let bytes = zip_of(&[
        ("document.json", document.to_string().into_bytes()),
        ("pages/A.json", page.to_string().into_bytes()),
    ]);
    let file = write_file(dir.path(), "lost.sketch", &bytes);
    let read = read(space, &file, &dir.path().join("assets"), &[]).unwrap();
    let outcome = import(&mut workspace, read).unwrap();
    let lost = find(&workspace, outcome.boards[0], "Lost");
    assert!(matches!(lost.kind, ItemKind::Frame(_)));
    assert!(crate::components::instance(lost).is_none());
    assert!(outcome.notes.join("\n").contains("not in the file"));
}

#[test]
fn an_import_into_something_that_is_not_a_design_page_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (mut workspace, space) = design_space();
    let project = workspace.board(space).unwrap().parent.unwrap();
    let file = sketch_file(dir.path());
    let read = read(project, &file, &dir.path().join("assets"), &[]).unwrap();
    let before = workspace.to_json();
    assert!(import(&mut workspace, read).is_err());
    assert_eq!(workspace.to_json(), before);
}

#[test]
fn broken_sketch_files_are_refused_not_panicked_on() {
    let dir = tempfile::tempdir().unwrap();
    let assets = dir.path().join("assets");
    let (_workspace, space) = design_space();
    let truncated = write_file(dir.path(), "truncated.sketch", b"PK\x03\x04 truncated");
    assert!(matches!(read(space, &truncated, &assets, &[]), Err(ImportError::Unreadable(_))));

    let empty_zip = write_file(dir.path(), "empty.sketch", &zip_of(&[("readme.txt", b"hello".to_vec())]));
    assert!(matches!(read(space, &empty_zip, &assets, &[]), Err(ImportError::NotSupported(_))));

    let text = write_file(dir.path(), "notes.sketch", b"just some text");
    assert!(matches!(read(space, &text, &assets, &[]), Err(ImportError::NotSupported(_))));

    let missing = dir.path().join("missing.sketch");
    assert!(matches!(read(space, &missing, &assets, &[]), Err(ImportError::Io(_))));

    // A page that isn't UTF-8 JSON is an error, not a panic.
    let document = json!({"pages": [{"_ref": "pages/A"}]});
    let bytes = zip_of(&[("document.json", document.to_string().into_bytes()), ("pages/A.json", vec![0xFF, 0xFE, 0x00])]);
    let bad_page = write_file(dir.path(), "bad-page.sketch", &bytes);
    assert!(matches!(read(space, &bad_page, &assets, &[]), Err(ImportError::Unreadable(_))));

    // A document that isn't JSON at all.
    let bytes = zip_of(&[("document.json", vec![0xFF, 0xFE])]);
    let bad_document = write_file(dir.path(), "bad-document.sketch", &bytes);
    assert!(matches!(read(space, &bad_document, &assets, &[]), Err(ImportError::Unreadable(_))));
}

#[test]
fn layers_nested_past_the_limit_are_dropped_and_counted() {
    let dir = tempfile::tempdir().unwrap();
    let (mut workspace, space) = design_space();
    let mut layer = json!({"_class": "rectangle", "name": "Deep", "frame": {"x": 0, "y": 0, "width": 5, "height": 5}});
    for _ in 0..(MAX_DEPTH + 4) {
        layer = json!({"_class": "group", "name": "Level", "frame": {"x": 0, "y": 0, "width": 5, "height": 5}, "layers": [layer]});
    }
    let page = json!({"name": "Nest", "layers": [layer]});
    let document = json!({"pages": [{"_ref": "pages/A"}]});
    let bytes = zip_of(&[
        ("document.json", document.to_string().into_bytes()),
        ("pages/A.json", page.to_string().into_bytes()),
    ]);
    let file = write_file(dir.path(), "deep.sketch", &bytes);
    let read = read(space, &file, &dir.path().join("assets"), &[]).unwrap();
    assert!(read.dropped.iter().any(|line| line.contains("nested deeper")), "{:?}", read.dropped);
    // What was kept still applies: the serialised command stays within serde_json's depth.
    let json = serde_json::to_string(&read).unwrap();
    assert!(serde_json::from_str::<DesignImport>(&json).is_ok());
    assert!(import(&mut workspace, read).is_ok());
}

#[test]
fn an_import_command_survives_a_json_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let (mut workspace, space) = design_space();
    let file = sketch_file(dir.path());
    let read = read(space, &file, &dir.path().join("assets"), &[]).unwrap();
    let json = serde_json::to_string(&Command::DesignPages(PagesCommand::Import(read.clone()))).unwrap();
    let back: Command = serde_json::from_str(&json).unwrap();
    assert_eq!(back, Command::DesignPages(PagesCommand::Import(read)));
    assert!(command::apply(&mut workspace, &back, &stamp()).is_ok());
}

// ---------------------------------------------------------------------------------------------------------------
// Figma: a kiwi writer for the tests, and a canvas of a frame, a rectangle and a text.

fn var_uint(out: &mut Vec<u8>, mut value: u64) {
    loop {
        let byte = (value & 0x7F) as u8;
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

fn var_int(out: &mut Vec<u8>, value: i32) {
    var_uint(out, u64::from(((value << 1) ^ (value >> 31)) as u32));
}

fn text(out: &mut Vec<u8>, value: &[u8]) {
    out.extend_from_slice(value);
    out.push(0);
}

fn float(out: &mut Vec<u8>, value: f32) {
    if value == 0.0 {
        out.push(0);
    } else {
        out.extend_from_slice(&value.to_bits().rotate_right(23).to_le_bytes());
    }
}

/// A field of the test schema: its name, type code (negative: native), whether it is an array, and its id.
type SchemaField = (&'static str, i32, bool, u32);

const BOOL: i32 = -1;
const FLOAT: i32 = -5;
const STRING: i32 = -6;
const UINT: i32 = -4;

/// The test schema's definitions in index order. Types name each other by that index.
fn schema_definitions() -> Vec<(&'static str, u8, Vec<SchemaField>)> {
    let fields = |names: &[(&'static str, i32)]| -> Vec<SchemaField> {
        names.iter().enumerate().map(|(index, (name, code))| (*name, *code, false, index as u32 + 1)).collect()
    };
    vec![
        ("GUID", 1, fields(&[("sessionID", UINT), ("localID", UINT)])),
        ("Vector", 1, fields(&[("x", FLOAT), ("y", FLOAT)])),
        (
            "Matrix",
            1,
            fields(&[("m00", FLOAT), ("m01", FLOAT), ("m02", FLOAT), ("m10", FLOAT), ("m11", FLOAT), ("m12", FLOAT)]),
        ),
        ("Color", 1, fields(&[("r", FLOAT), ("g", FLOAT), ("b", FLOAT), ("a", FLOAT)])),
        (
            "NodeType",
            0,
            vec![
                ("NONE", 0, false, 0),
                ("DOCUMENT", 0, false, 1),
                ("CANVAS", 0, false, 2),
                ("FRAME", 0, false, 3),
                ("RECTANGLE", 0, false, 4),
                ("TEXT", 0, false, 5),
            ],
        ),
        ("PaintType", 0, vec![("SOLID", 0, false, 0)]),
        ("Paint", 2, vec![("type", 5, false, 1), ("color", 3, false, 2), ("opacity", FLOAT, false, 3), ("visible", BOOL, false, 4)]),
        ("ParentIndex", 2, vec![("guid", 0, false, 1), ("position", STRING, false, 2)]),
        ("TextData", 2, vec![("characters", STRING, false, 1)]),
        ("FontName", 2, vec![("family", STRING, false, 1), ("style", STRING, false, 2)]),
        (
            "NodeChange",
            2,
            vec![
                ("guid", 0, false, 1),
                ("parentIndex", 7, false, 2),
                ("type", 4, false, 3),
                ("name", STRING, false, 4),
                ("size", 1, false, 5),
                ("transform", 2, false, 6),
                ("fillPaints", 6, true, 7),
                ("cornerRadius", FLOAT, false, 8),
                ("textData", 8, false, 9),
                ("fontSize", FLOAT, false, 10),
                ("fontName", 9, false, 11),
                ("visible", BOOL, false, 12),
                ("opacity", FLOAT, false, 13),
            ],
        ),
        ("Message", 2, vec![("nodeChanges", 10, true, 1)]),
    ]
}

fn schema_bytes() -> Vec<u8> {
    let definitions = schema_definitions();
    let mut out = Vec::new();
    var_uint(&mut out, definitions.len() as u64);
    for (name, kind, fields) in definitions {
        text(&mut out, name.as_bytes());
        out.push(kind);
        var_uint(&mut out, fields.len() as u64);
        for (field, code, is_array, value) in fields {
            text(&mut out, field.as_bytes());
            var_int(&mut out, code);
            out.push(u8::from(is_array));
            var_uint(&mut out, u64::from(value));
        }
    }
    out
}

/// What a test node has.
struct TestNode {
    guid: (u64, u64),
    parent: Option<(u64, u64)>,
    kind: u64,
    name: Vec<u8>,
    size: (f32, f32),
    at: (f32, f32),
    fill: Option<[f32; 4]>,
    corner_radius: f32,
    words: Option<&'static str>,
}

fn node_bytes(node: &TestNode) -> Vec<u8> {
    let mut out = Vec::new();
    var_uint(&mut out, 1);
    var_uint(&mut out, node.guid.0);
    var_uint(&mut out, node.guid.1);
    if let Some(parent) = node.parent {
        var_uint(&mut out, 2);
        var_uint(&mut out, 1);
        var_uint(&mut out, parent.0);
        var_uint(&mut out, parent.1);
        var_uint(&mut out, 2);
        text(&mut out, b"a");
        var_uint(&mut out, 0);
    }
    var_uint(&mut out, 3);
    var_uint(&mut out, node.kind);
    var_uint(&mut out, 4);
    text(&mut out, &node.name);
    var_uint(&mut out, 5);
    float(&mut out, node.size.0);
    float(&mut out, node.size.1);
    var_uint(&mut out, 6);
    for value in [1.0, 0.0, node.at.0, 0.0, 1.0, node.at.1] {
        float(&mut out, value);
    }
    if let Some([r, g, b, a]) = node.fill {
        var_uint(&mut out, 7);
        var_uint(&mut out, 1);
        var_uint(&mut out, 1);
        var_uint(&mut out, 0);
        var_uint(&mut out, 2);
        for channel in [r, g, b, a] {
            float(&mut out, channel);
        }
        var_uint(&mut out, 0);
    }
    if node.corner_radius != 0.0 {
        var_uint(&mut out, 8);
        float(&mut out, node.corner_radius);
    }
    if let Some(words) = node.words {
        var_uint(&mut out, 9);
        var_uint(&mut out, 1);
        text(&mut out, words.as_bytes());
        var_uint(&mut out, 0);
        var_uint(&mut out, 10);
        float(&mut out, 16.0);
        var_uint(&mut out, 11);
        var_uint(&mut out, 1);
        text(&mut out, b"Inter");
        var_uint(&mut out, 2);
        text(&mut out, b"Semi Bold");
        var_uint(&mut out, 0);
    }
    var_uint(&mut out, 0);
    out
}

fn message_bytes(nodes: &[TestNode]) -> Vec<u8> {
    let mut out = Vec::new();
    var_uint(&mut out, 1);
    var_uint(&mut out, nodes.len() as u64);
    for node in nodes {
        out.extend_from_slice(&node_bytes(node));
    }
    var_uint(&mut out, 0);
    out
}

fn deflated(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap()
}

/// A fig-kiwi canvas from already compressed chunks.
fn container(chunks: &[Vec<u8>]) -> Vec<u8> {
    let mut out = b"fig-kiwi".to_vec();
    out.extend_from_slice(&15u32.to_le_bytes());
    for chunk in chunks {
        out.extend_from_slice(&(chunk.len() as u32).to_le_bytes());
        out.extend_from_slice(chunk);
    }
    out
}

fn test_nodes(frame_name: &[u8]) -> Vec<TestNode> {
    let node = |guid, parent, kind, name: &[u8], size, at| TestNode {
        guid,
        parent,
        kind,
        name: name.to_vec(),
        size,
        at,
        fill: None,
        corner_radius: 0.0,
        words: None,
    };
    vec![
        node((0, 0), None, 1, b"Document", (0.0, 0.0), (0.0, 0.0)),
        node((0, 1), Some((0, 0)), 2, b"Page A", (0.0, 0.0), (0.0, 0.0)),
        TestNode {
            fill: Some([1.0, 1.0, 1.0, 1.0]),
            corner_radius: 12.0,
            ..node((0, 2), Some((0, 1)), 3, frame_name, (200.0, 100.0), (10.0, 20.0))
        },
        TestNode {
            fill: Some([1.0, 0.0, 0.0, 1.0]),
            ..node((0, 3), Some((0, 2)), 4, b"Box", (50.0, 30.0), (5.0, 5.0))
        },
        TestNode { words: Some("Hi"), ..node((0, 4), Some((0, 2)), 5, b"Label", (100.0, 20.0), (8.0, 60.0)) },
    ]
}

fn fig_file(dir: &std::path::Path, frame_name: &[u8]) -> PathBuf {
    let chunks = [deflated(&schema_bytes()), deflated(&message_bytes(&test_nodes(frame_name)))];
    write_file(dir, "design.fig", &container(&chunks))
}

#[test]
fn a_fig_file_becomes_a_page_of_frames_rectangles_and_text() {
    let dir = tempfile::tempdir().unwrap();
    let (mut workspace, space) = design_space();
    let file = fig_file(dir.path(), b"Screen");
    let read = read(space, &file, &dir.path().join("assets"), &[]).unwrap();
    assert_eq!(read.format, ImportFormat::Figma);
    assert_eq!(read.pages.len(), 1);
    assert_eq!(read.pages[0].name, "Page A");

    let outcome = import(&mut workspace, read).unwrap();
    let page = outcome.boards[0];
    let screen = find(&workspace, page, "Screen");
    assert!(matches!(screen.kind, ItemKind::Frame(_)));
    assert_eq!(screen.style.fill, Rgba([255, 255, 255, 255]));
    assert_eq!(screen.transform.size, v2(200.0, 100.0));
    // The box is 50 x 30 at (5, 5) in a frame whose corner is (10, 20): its centre is (40, 40).
    let boxed = find(&workspace, page, "Box");
    assert_eq!(boxed.transform.pos, v2(40.0, 40.0));
    assert_eq!(boxed.style.fill, Rgba([255, 0, 0, 255]));
    assert_eq!(boxed.frame, Some(screen.id));
    let label = find(&workspace, page, "Label");
    assert!(matches!(&label.kind, ItemKind::Text { text, font_size } if text == "Hi" && *font_size == 16.0));
    let typeface = label.typeface.as_ref().unwrap();
    assert_eq!((typeface.family.as_deref(), typeface.weight), (Some("Inter"), 600));
}

#[test]
fn a_fig_name_that_is_not_utf_8_is_read_as_replacement_characters() {
    let dir = tempfile::tempdir().unwrap();
    let (mut workspace, space) = design_space();
    let file = fig_file(dir.path(), &[0xFF, 0xFE, b'!']);
    let read = read(space, &file, &dir.path().join("assets"), &[]).unwrap();
    assert!(import(&mut workspace, read).is_ok());
}

#[test]
fn broken_fig_files_are_refused_not_panicked_on() {
    let dir = tempfile::tempdir().unwrap();
    let assets = dir.path().join("assets");
    let (_workspace, space) = design_space();
    let good = std::fs::read(fig_file(dir.path(), b"Screen")).unwrap();

    // Cut off anywhere, it is an error (or, for a few cut points inside a chunk's tail, a refusal), never a panic.
    for length in [0, 4, 8, 11, 12, 15, 20, good.len() / 2, good.len() - 1] {
        let path = write_file(dir.path(), "cut.fig", &good[..length]);
        assert!(read(space, &path, &assets, &[]).is_err(), "cut at {length}");
    }

    // Chunks that don't inflate.
    let junk = container(&[vec![1, 2, 3, 4], vec![5, 6, 7, 8]]);
    let path = write_file(dir.path(), "junk.fig", &junk);
    assert!(matches!(read(space, &path, &assets, &[]), Err(ImportError::Unreadable(_))));

    // A chunk length that points past the end.
    let mut lying = b"fig-kiwi".to_vec();
    lying.extend_from_slice(&15u32.to_le_bytes());
    lying.extend_from_slice(&u32::MAX.to_le_bytes());
    lying.extend_from_slice(&[1, 2, 3]);
    let path = write_file(dir.path(), "lying.fig", &lying);
    assert!(matches!(read(space, &path, &assets, &[]), Err(ImportError::Unreadable(_))));

    // zstd data is refused by name, and a FigJam board too.
    let zstd = container(&[vec![0x28, 0xB5, 0x2F, 0xFD, 0, 0], vec![0x28, 0xB5, 0x2F, 0xFD, 0, 0]]);
    let path = write_file(dir.path(), "zstd.fig", &zstd);
    assert!(matches!(read(space, &path, &assets, &[]), Err(ImportError::Unsupported(_))));
    let path = write_file(dir.path(), "jam.fig", b"fig-jam.\x0f\x00\x00\x00");
    assert!(matches!(read(space, &path, &assets, &[]), Err(ImportError::Unsupported(_))));
}

#[test]
fn a_kiwi_array_that_claims_more_elements_than_the_data_has_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (_workspace, space) = design_space();
    let mut message = Vec::new();
    var_uint(&mut message, 1);
    var_uint(&mut message, u64::from(u32::MAX));
    let chunks = [deflated(&schema_bytes()), deflated(&message)];
    let path = write_file(dir.path(), "huge.fig", &container(&chunks));
    assert!(matches!(read(space, &path, &dir.path().join("assets"), &[]), Err(ImportError::Unreadable(_))));
}

#[test]
fn a_kiwi_schema_with_a_type_that_is_not_there_is_refused() {
    let mut schema = Vec::new();
    var_uint(&mut schema, 1);
    text(&mut schema, b"Message");
    schema.push(2);
    var_uint(&mut schema, 1);
    text(&mut schema, b"nodeChanges");
    // Type 5 of a schema with one definition.
    var_int(&mut schema, 5);
    schema.push(1);
    var_uint(&mut schema, 1);
    assert!(kiwi::Schema::decode(&schema).is_err());
    // Counts past the cap, and bytes that end inside a number.
    let mut many = Vec::new();
    var_uint(&mut many, 1 << 40);
    assert!(kiwi::Schema::decode(&many).is_err());
    assert!(kiwi::Schema::decode(&[0x80]).is_err());
}

#[test]
fn kiwi_numbers_round_trip() {
    let mut out = Vec::new();
    float(&mut out, 0.0);
    float(&mut out, -12.5);
    float(&mut out, 3.25e10);
    var_int(&mut out, -7);
    var_int(&mut out, 300);
    var_uint(&mut out, 1 << 35);
    // Read them back through a one-field struct schema per kind would be heavy; the reader's own number routines are
    // checked through a message instead.
    let mut schema = Vec::new();
    var_uint(&mut schema, 1);
    text(&mut schema, b"Message");
    schema.push(1);
    var_uint(&mut schema, 6);
    for (name, code) in [("a", FLOAT), ("b", FLOAT), ("c", FLOAT), ("d", -3), ("e", -3), ("f", -8)] {
        text(&mut schema, name.as_bytes());
        var_int(&mut schema, code);
        schema.push(0);
        var_uint(&mut schema, 1);
    }
    let parsed = kiwi::Schema::decode(&schema).unwrap();
    let message = parsed.decode_message("Message", &out).unwrap();
    assert_eq!(message.get("a").and_then(kiwi::Value::as_f32), Some(0.0));
    assert_eq!(message.get("b").and_then(kiwi::Value::as_f32), Some(-12.5));
    assert_eq!(message.get("c").and_then(kiwi::Value::as_f32), Some(3.25e10));
    assert_eq!(message.get("d"), Some(&kiwi::Value::Int(-7)));
    assert_eq!(message.get("e"), Some(&kiwi::Value::Int(300)));
    assert_eq!(message.get("f"), Some(&kiwi::Value::Uint(1 << 35)));
}

#[test]
fn rotated_layers_are_boxed_by_their_centre() {
    // A 100 x 20 box turned a quarter turn about its centre, with the matrix Figma stores: its translation is the
    // rotated box's own origin, not the corner of the unrotated box. The box's centre (50, 10) goes to
    // x' = 0*50 + -1*10 + 60 = 50 and y' = 1*50 + 0*10 + 10 = 60, so the unrotated box's corner is (50 - 50, 60 - 10).
    let (x, y, angle) = fig::geometry_for_tests(100.0, 20.0, [0.0, -1.0, 60.0, 1.0, 0.0, 10.0]);
    assert_eq!((x, y), (0.0, 50.0));
    assert!((angle - 90.0).abs() < 0.01);
}

//! `notion_import` over MCP (DR14.3.4): a small Notion Markdown & CSV export becomes pages, a table, a picture and a
//! board per page with sub-pages, as one undo step, and exports that can't be read say what to do.

mod common;

use common::Session;
use fc_core::ItemKind;
use serde_json::json;
use std::io::Write;

const ID_A: &str = "0123456789abcdef0123456789abcdef";
const ID_B: &str = "fedcba9876543210fedcba9876543210";

/// A valid 1x1 RGBA PNG.
const PNG_1X1: [u8; 67] = [
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00,
    0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49,
    0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00,
    0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

fn write_zip(path: &std::path::Path, files: &[(String, Vec<u8>)]) {
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    for (name, bytes) in files {
        zip.start_file(name.as_str(), zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap();
}

fn sample() -> Vec<(String, Vec<u8>)> {
    let text = |name: String, body: &str| (name, body.as_bytes().to_vec());
    vec![
        text(format!("Mood {ID_A}.md"), &format!("# Mood\n\nLook at [Props](Props%20{ID_B}.md)\n\n![x](Mood%20{ID_A}/dot.png)\n")),
        (format!("Mood {ID_A}/dot.png"), PNG_1X1.to_vec()),
        text(format!("Mood {ID_A}/Fog {ID_B}.md"), "# Fog\n\nThick"),
        text(format!("Props {ID_B}.md"), "# Props\n\nSkull"),
        text(format!("Shots {ID_A}.csv"), "Shot,Takes\nWide,3\n"),
    ]
}

#[test]
fn a_notion_export_becomes_boards_pages_a_table_and_a_picture_in_one_undo_step() {
    let mut session = Session::new();
    let board = session.project();
    let folder = tempfile::tempdir().unwrap();
    let zip = folder.path().join("Export.zip");
    write_zip(&zip, &sample());

    let answer = session.ok("notion_import", json!({ "board": board, "file": { "path": zip.to_str().unwrap() }, "at": { "x": 0, "y": 0 } }));
    assert_eq!((&answer["pages"], &answer["tables"], &answer["files"]), (&json!(3), &json!(1), &json!(1)), "{answer}");
    assert_eq!(answer["skipped"], json!([]));
    assert_eq!(answer["failed"], json!([]));
    let boards = answer["boards"].as_array().unwrap();
    assert_eq!(boards.len(), 1, "only Mood has sub-pages: {answer}");
    let mood = boards[0].as_u64().unwrap();
    assert_eq!(answer["items"].as_array().unwrap().len(), 3, "the Mood board card, Props and the table: {answer}");

    assert_eq!(session.item_count(board), 3);
    assert_eq!(session.item_count(mood), 3, "the Mood page, its picture and the Fog page");
    let mut labels: Vec<&str> = Vec::new();
    for id in answer["items"].as_array().unwrap() {
        labels.push(session.item(board, id.as_u64().unwrap()).kind.label());
    }
    labels.sort_unstable();
    assert_eq!(labels, ["Board", "Page", "Table"]);
    let ItemKind::Page(mood_page) = session.item(mood, first_page(&session, mood)).kind else { panic!("no page") };
    assert_eq!(mood_page.title, "Mood");
    assert!(mood_page.content.contains("Look at Props"), "page links keep their text: {}", mood_page.content);

    session.ok("history_undo", json!({}));
    assert_eq!(session.item_count(board), 0, "one undo takes the whole import back");
}

fn first_page(session: &Session, board: u64) -> u64 {
    let ws = fc_core::project::load(session.root()).unwrap().unwrap();
    ws.board(board).unwrap().doc.items.iter().find(|item| matches!(item.kind, ItemKind::Page(_))).unwrap().id
}

#[test]
fn a_base64_zip_works_and_a_wrong_file_says_what_to_do() {
    let mut session = Session::new();
    let board = session.project();
    let folder = tempfile::tempdir().unwrap();
    let zip = folder.path().join("Export.zip");
    write_zip(&zip, &[("Only.md".to_owned(), b"# Only\n\nhere".to_vec())]);
    let bytes = std::fs::read(&zip).unwrap();
    let base64 = {
        use std::fmt::Write as _;
        const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut encoded = String::new();
        for chunk in bytes.chunks(3) {
            let triple = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
            let number = u32::from(triple[0]) << 16 | u32::from(triple[1]) << 8 | u32::from(triple[2]);
            for position in 0..4 {
                if position <= chunk.len() {
                    write!(encoded, "{}", char::from(ALPHABET[(number >> (18 - 6 * position) & 63) as usize])).unwrap();
                } else {
                    encoded.push('=');
                }
            }
        }
        encoded
    };
    let answer = session.ok("notion_import", json!({ "board": board, "file": { "base64": base64, "name": "Export.zip" } }));
    assert_eq!(answer["pages"], 1);

    let html = folder.path().join("Html.zip");
    write_zip(&html, &[(format!("Page {ID_A}.html"), b"<p>x</p>".to_vec())]);
    let error = session.fail("notion_import", json!({ "board": board, "file": { "path": html.to_str().unwrap() } }));
    assert!(error.contains("Markdown & CSV"), "{error}");
    let not_zip = folder.path().join("notes.md");
    std::fs::write(&not_zip, "# x").unwrap();
    let error = session.fail("notion_import", json!({ "board": board, "file": { "path": not_zip.to_str().unwrap() } }));
    assert!(error.contains("not a .zip"), "{error}");
}

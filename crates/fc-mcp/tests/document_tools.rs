//! `document_import` over MCP (DR14.3.1, DR14.3.2): Markdown and Word files become formatted pages or cards split
//! by headings, a file card's document imports beside it, and a PDF's pages need poppler. Also the web video stills
//! of `video_frame_grab` (DR5.8.3) that need no network.

mod common;

use common::Session;
use fc_core::ItemKind;
use serde_json::json;
use std::io::Write;
use std::process::{Command, Stdio};

fn ids(outcome: &serde_json::Value) -> Vec<u64> {
    outcome["items"].as_array().unwrap().iter().map(|id| id.as_u64().unwrap()).collect()
}

/// Standard base64 of `bytes`, for `{"base64": ...}` files.
fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut encoded = String::new();
    for chunk in bytes.chunks(3) {
        let triple = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let number = u32::from(triple[0]) << 16 | u32::from(triple[1]) << 8 | u32::from(triple[2]);
        for position in 0..4 {
            if position <= chunk.len() {
                encoded.push(char::from(ALPHABET[(number >> (18 - 6 * position) & 63) as usize]));
            } else {
                encoded.push('=');
            }
        }
    }
    encoded
}

/// A Word file whose body is `body` (WordprocessingML paragraphs).
fn docx(body: &str) -> Vec<u8> {
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}</w:body></w:document>"#
    );
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    zip.start_file("word/document.xml", zip::write::SimpleFileOptions::default()).unwrap();
    zip.write_all(xml.as_bytes()).unwrap();
    zip.finish().unwrap().into_inner()
}

fn page_of(session: &Session, board: u64, item: u64) -> fc_core::kinds::Page {
    let ItemKind::Page(page) = session.item(board, item).kind else { panic!("item {item} is not a page") };
    page
}

#[test]
fn a_markdown_file_becomes_a_formatted_page_titled_by_its_first_heading() {
    let mut session = Session::new();
    let board = session.project();
    let file = json!({ "base64": base64(b"# Haunted house\n- fog\n- **bones**"), "name": "brief.md" });
    let outcome = session.ok("document_import", json!({ "board": board, "file": file, "at": { "x": 0, "y": 0 } }));
    let page = page_of(&session, board, ids(&outcome)[0]);
    assert_eq!(page.title, "Haunted house");
    assert_eq!(page.content, "- fog\n- **bones**");
}

#[test]
fn a_word_file_becomes_a_page_and_into_cards_splits_it_by_headings() {
    let mut session = Session::new();
    let board = session.project();
    let paragraph = |style: &str, text: &str| {
        format!(r#"<w:p><w:pPr><w:pStyle w:val="{style}"/></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#)
    };
    let title = paragraph("Title", "Pitch");
    let intro = paragraph("Normal", "Intro");
    let heading = paragraph("Heading1", "Look");
    let body = [title, intro, heading, paragraph("Normal", "Dark.")];
    let body = body.concat();
    let source = tempfile::tempdir().unwrap();
    let path = source.path().join("pitch.docx");
    std::fs::write(&path, docx(&body)).unwrap();
    let file = json!({ "path": path.to_str().unwrap() });
    let page = ids(&session.ok("document_import", json!({ "board": board, "file": file })))[0];
    assert_eq!(page_of(&session, board, page).content, "Intro\n\n# Look\n\nDark.");

    let cards = session.ok("document_import", json!({ "board": board, "file": file, "into": "cards" }));
    let cards = ids(&cards);
    assert_eq!(cards.len(), 2, "the intro under the title, then the Look section");
    assert!(cards.iter().all(|card| matches!(session.item(board, *card).kind, ItemKind::Note { .. })));
}

#[test]
fn a_file_cards_document_imports_as_a_page_right_of_the_card() {
    let mut session = Session::new();
    let board = session.project();
    let file = json!({ "base64": base64(b"Notes about the attic"), "name": "attic.md" });
    let card = ids(&session.ok("file_import", json!({ "board": board, "files": [file] })))[0];
    let page = ids(&session.ok("document_import", json!({ "board": board, "item": card })))[0];
    let card_bounds = session.item(board, card).transform.aabb();
    let page_bounds = session.item(board, page).transform.aabb();
    assert!(page_bounds.min.x > card_bounds.max.x, "the page is right of its file card");
    assert_eq!(page_bounds.min.y, card_bounds.min.y, "top-aligned with it");
    assert_eq!(page_of(&session, board, page).title, "attic");
}

#[test]
fn bad_documents_and_bad_requests_are_tool_errors() {
    let mut session = Session::new();
    let board = session.project();
    let text = json!({ "base64": base64(b"hello"), "name": "notes.txt" });
    assert!(session.fail("document_import", json!({ "board": board, "file": text })).contains("not a PDF"));
    let broken_word = json!({ "base64": base64(b"not a zip"), "name": "x.docx" });
    let refused = session.fail("document_import", json!({ "board": board, "file": broken_word }));
    assert!(refused.contains("not a Word document"), "{refused}");
    let markdown = json!({ "base64": base64(b"# A"), "name": "a.md" });
    let images = json!({ "board": board, "file": markdown, "into": "images" });
    assert!(session.fail("document_import", images).contains("only a PDF"));
    assert!(session.fail("document_import", json!({ "board": board })).contains("pass the document"));
    let note = session.create(board, json!({ "Note": { "text": "hi" } }));
    assert!(session.fail("document_import", json!({ "board": board, "item": note })).contains("not a file card"));
    assert_eq!(session.item_count(board), 1, "nothing was added");
}

fn has_poppler() -> bool {
    let status = Command::new("pdftotext").arg("-v").stdout(Stdio::null()).stderr(Stdio::null()).status();
    status.is_ok()
}

#[test]
fn a_pdf_without_poppler_says_what_to_install_and_adds_nothing() {
    if has_poppler() {
        eprintln!("skipping: poppler is installed, so the PDF is read");
        return;
    }
    let mut session = Session::new();
    let board = session.project();
    let pdf = json!({ "base64": base64(b"%PDF-1.4"), "name": "deck.pdf" });
    let refused = session.fail("document_import", json!({ "board": board, "file": pdf.clone() }));
    assert!(refused.contains("poppler"), "{refused}");
    let images = json!({ "board": board, "file": pdf, "into": "images" });
    assert!(session.fail("document_import", images).contains("poppler"));
    assert_eq!(session.item_count(board), 0);
}

#[test]
fn a_vimeo_card_has_only_its_cover_as_a_still() {
    let mut session = Session::new();
    let board = session.project();
    let url_add = json!({ "board": board, "url": "https://vimeo.com/76979871", "fetch_preview": false });
    let added = session.ok("url_add", url_add);
    let video = ids(&added)[0];
    let middle = json!({ "board": board, "item": video, "still": "middle" });
    let refused = session.fail("video_frame_grab", middle);
    assert!(refused.contains("only a cover"), "{refused}");
    let page = session.create(board, json!({ "Note": { "text": "not a video" } }));
    let refused = session.fail("video_frame_grab", json!({ "board": board, "item": page }));
    assert!(refused.contains("not a video"), "{refused}");
}

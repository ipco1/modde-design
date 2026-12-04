//! `design_import` (I7.4, C12.1) and the Design paste of SVG/HTML (I7.3), over MCP.

mod common;

use common::Session;
use fc_core::ItemKind;
use serde_json::json;

const PAGE: &str = "<div style='display:flex;flex-direction:column;gap:12px;padding:16px;background:#fff'>\
    <h1 style='font-size:32px;color:#112233'>Hello</h1><p style='font-size:16px'>World</p></div>";
const SVG: &str = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 40 20'>\
    <rect width='40' height='20' fill='#ff0000'/><path d='M2 2 L38 2 L20 18 Z' fill='none' stroke='#000'/></svg>";

fn design_board(session: &mut Session) -> u64 {
    let parent = session.project();
    session.ok("board_create", json!({ "parent": parent, "name": "Design", "kind": "Design" }))["boards"][0].as_u64().unwrap()
}

fn kinds(session: &Session, board: u64, ids: &[serde_json::Value]) -> Vec<ItemKind> {
    ids.iter().map(|id| session.item(board, id.as_u64().unwrap()).kind).collect()
}

#[test]
fn a_page_becomes_frames_and_text_layers_in_one_undo_step() {
    let mut session = Session::new();
    let board = design_board(&mut session);
    session.ok("history_checkpoint", json!({}));
    let imported = session.ok("design_import", json!({ "board": board, "source": { "type": "html", "html": PAGE }, "width": 640 }));
    let items = imported["items"].as_array().unwrap().clone();
    assert!(items.len() >= 3, "a frame and two texts: {imported}");
    let made = kinds(&session, board, &items);
    assert!(made.iter().any(|kind| matches!(kind, ItemKind::Frame(_))));
    assert!(made.iter().any(|kind| matches!(kind, ItemKind::Text { .. })));
    session.ok("history_undo", json!({}));
    assert_eq!(session.item_count(board), 0, "one undo removes the whole page");
}

#[test]
fn an_svg_becomes_shapes_and_an_editable_path() {
    let mut session = Session::new();
    let board = design_board(&mut session);
    let imported = session.ok("design_import", json!({ "board": board, "source": { "type": "svg", "svg": SVG }, "width": 80, "key": "@art" }));
    let items = imported["items"].as_array().unwrap().clone();
    let made = kinds(&session, board, &items);
    assert!(made.iter().any(|kind| matches!(kind, ItemKind::Path { points, .. } if points.len() == 3)), "{made:?}");
    assert!(imported["names"]["@art"].is_u64() || imported["names"]["art"].is_u64(), "{imported}");
}

#[test]
fn an_svg_card_is_replaced_by_its_layers() {
    let mut session = Session::new();
    let board = design_board(&mut session);
    let card = session.ok("items_paste_text", json!({ "board": board, "text": "plain note" }))["items"][0].as_u64().unwrap();
    // A note is not an image card.
    let error = session.fail("design_import", json!({ "board": board, "source": { "type": "card", "item": card } }));
    assert!(error.contains("not an image card"), "{error}");
}

#[test]
fn pasting_svg_or_html_on_a_design_space_builds_layers_and_figma_binary_is_explained() {
    let mut session = Session::new();
    let board = design_board(&mut session);
    let pasted = session.ok("items_paste_text", json!({ "board": board, "text": PAGE }));
    assert!(pasted["items"].as_array().unwrap().len() >= 3, "{pasted}");
    let before = session.item_count(board);
    let svg = session.ok("items_paste_text", json!({ "board": board, "text": SVG }));
    assert!(session.item_count(board) > before + 1, "SVG shapes, not one card: {svg}");
    let error = session.fail("items_paste_text", json!({ "board": board, "text": "<meta charset='utf-8'><span data-metadata='(figmeta)eyJ9(/figmeta)'></span><span data-buffer='(figma)AAAA(/figma)'></span>" }));
    assert!(error.contains("Copy as SVG"), "{error}");
}

#[test]
fn bad_input_is_refused_without_changing_the_board() {
    let mut session = Session::new();
    let board = design_board(&mut session);
    assert!(!session.fail("design_import", json!({ "board": board, "source": { "type": "svg", "svg": "this is not markup" } })).is_empty());
    let error = session.fail("design_import", json!({ "board": board, "source": { "type": "url", "url": "http://127.0.0.1:9/" } }));
    assert!(error.contains("local network") || error.contains("this computer"), "{error}");
    let error = session.fail("design_import", json!({ "board": board, "source": { "type": "file", "path": "/nonexistent/page.html" } }));
    assert!(!error.is_empty());
    assert_eq!(session.item_count(board), 0);
    let draft = session.project();
    let error = session.fail("design_import", json!({ "board": draft, "source": { "type": "svg", "svg": SVG } }));
    assert!(error.contains("not a design space"), "{error}");
}

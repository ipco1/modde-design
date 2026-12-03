//! MCP tests for the agent tools of Draft (DR16.5): batch create, placing near an item, replacing a page section,
//! the graph layouts and the image view. Each tool is called over JSON-RPC on an offline project, and the result is
//! checked in the saved workspace or the tool's answer.

mod common;

use common::Session;
use fc_core::ItemKind;
use serde_json::{Value, json};

/// A 1x1 RGBA PNG as base64.
const PNG_1X1_BASE64: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAACklEQVR4nGMAAQAABQABDQottAAAAABJRU5ErkJggg==";

fn ids(list: &Value) -> Vec<u64> {
    list.as_array().unwrap().iter().map(|id| id.as_u64().unwrap()).collect()
}

/// A tool call's whole reply, for its content blocks.
fn call(session: &mut Session, name: &str, args: Value) -> Value {
    let reply = session.rpc("tools/call", json!({ "name": name, "arguments": args }));
    assert_eq!(reply["result"]["isError"], false, "{name}: {reply}");
    reply["result"].clone()
}

#[test]
fn items_create_makes_a_wall_with_its_cards_and_links_in_one_undo_step() {
    let mut session = Session::new();
    let board = session.project();
    let args = json!({ "board": board, "items": [
        { "key": "mood", "kind": { "Wall": { "title": "Mood" } } },
        { "key": "fog", "kind": { "Note": { "text": "Fog" } }, "wall": "mood" },
        { "kind": { "Note": { "text": "Candles" } }, "wall": "mood" },
        { "kind": { "Note": { "text": "Lost" } }, "wall": "nowhere" },
        { "key": "idea", "kind": { "Note": { "text": "Idea" } }, "near": "mood", "side": "below" },
    ], "links": [ { "from": "idea", "to": "fog", "label": "why" } ] });
    let created = session.ok("items_create", args);
    let items = ids(&created["items"]);
    assert_eq!(items.len(), 4, "{created}");
    assert_eq!(ids(&created["links"]).len(), 1);
    assert_eq!(created["skipped"], json!([{ "part": "item", "index": 3, "reason": "no item with key \"nowhere\" before this one" }]));
    let wall = created["names"]["mood"].as_u64().unwrap();
    assert_eq!(session.item(board, items[1]).parent, Some(wall));
    let wall_box = session.item(board, wall).transform.aabb();
    let idea_box = session.item(board, created["names"]["idea"].as_u64().unwrap()).transform.aabb();
    assert!(idea_box.min.y > wall_box.max.y, "below the wall, clear of it");
    session.ok("history_undo", json!({}));
    assert_eq!(session.item_count(board), 0, "one undo removes the whole batch");
}

#[test]
fn items_create_fails_when_nothing_can_be_made() {
    let mut session = Session::new();
    let board = session.project();
    let args = json!({ "board": board, "items": [{ "kind": { "Note": { "text": "x" } }, "wall": 999 }] });
    let error = session.fail("items_create", args);
    assert!(error.contains("nothing was created"), "{error}");
}

#[test]
fn place_find_space_answers_a_free_spot_beside_an_item() {
    let mut session = Session::new();
    let board = session.project();
    let args = json!({ "board": board, "kind": { "Note": { "text": "" } }, "pos": { "x": 0.0, "y": 0.0 }, "size": { "x": 100.0, "y": 40.0 } });
    let anchor = session.ok("item_create", args)["items"][0].as_u64().unwrap();
    let spot = session.ok("place_find_space", json!({ "board": board, "near": anchor, "size": { "x": 50.0, "y": 50.0 }, "side": "left" }));
    assert_eq!(spot["top_left"], json!({ "x": -50.0 - 24.0 - 50.0, "y": -20.0 }));
    assert_eq!(session.item_count(board), 1, "finding space changes nothing");
}

#[test]
fn image_view_and_board_render_return_pictures_as_image_content() {
    let mut session = Session::new();
    let board = session.project();
    let import = json!({ "board": board, "files": [{ "base64": PNG_1X1_BASE64, "name": "dot.png" }] });
    let image = ids(&session.ok("media_import", import)["items"])[0];
    session.create(board, json!({ "Note": { "text": "Fog on the moor" } }));
    let viewed = call(&mut session, "image_view", json!({ "board": board, "item": image }));
    assert_eq!(viewed["content"][0]["type"], "image", "{viewed}");
    assert_eq!(viewed["content"][0]["mimeType"], "image/png", "the dot has transparency");
    assert_eq!(viewed["structuredContent"]["files"][0]["shown_size"], json!([1, 1]));
    let rendered = call(&mut session, "board_render", json!({ "board": board, "max_side": 256 }));
    assert_eq!(rendered["content"][0]["type"], "image");
    let size = &rendered["structuredContent"];
    assert!(size["width"].as_u64().unwrap().max(size["height"].as_u64().unwrap()) <= 256, "{size}");
    assert_eq!(size["missing_images"], json!([]));
    let note = session.create(board, json!({ "Note": { "text": "not an image" } }));
    let error = session.fail("image_view", json!({ "board": board, "item": note }));
    assert!(error.contains("not an image"), "{error}");
}

#[test]
fn page_section_replace_rewrites_one_section_and_keeps_the_rest() {
    let mut session = Session::new();
    let board = session.project();
    let content = "# Plot\nIntro\n## Cast\nThe butler\n## Places\nThe hall\n";
    let page = session.create(board, json!({ "Page": { "title": "Manor", "content": content } }));
    let args = json!({ "board": board, "item": page, "heading": "Cast", "content": "- The maid" });
    session.ok("page_section_replace", args);
    let ItemKind::Page(saved) = session.item(board, page).kind else { panic!("not a page") };
    assert_eq!(saved.content, "# Plot\nIntro\n## Cast\n- The maid\n\n## Places\nThe hall\n");
    let error = session.fail("page_section_replace", json!({ "board": board, "item": page, "heading": "End", "content": "" }));
    assert!(error.contains("\"Places\""), "the error lists the headings: {error}");
}

#[test]
fn arrange_layout_tree_and_flow_follow_the_links() {
    let mut session = Session::new();
    let board = session.project();
    let note = |session: &mut Session, x: f32, y: f32| {
        let args = json!({ "board": board, "kind": { "Note": { "text": "" } }, "pos": { "x": x, "y": y }, "size": { "x": 100.0, "y": 40.0 } });
        session.ok("item_create", args)["items"][0].as_u64().unwrap()
    };
    let root = note(&mut session, 0.0, 0.0);
    let left = note(&mut session, -500.0, 300.0);
    let right = note(&mut session, 500.0, -300.0);
    session.ok("link_create", json!({ "board": board, "from": root, "to": left }));
    session.ok("link_create", json!({ "board": board, "from": root, "to": right }));
    session.ok("arrange_layout", json!({ "board": board, "items": [root, left, right], "shape": "tree", "center": root }));
    let x = |session: &Session, id| session.item(board, id).transform.pos.x;
    assert!(x(&session, left) > x(&session, root) && x(&session, left) == x(&session, right), "children in one column");
    session.ok("arrange_layout", json!({ "board": board, "items": [root, left, right], "shape": "flow" }));
    let y = |session: &Session, id| session.item(board, id).transform.pos.y;
    assert!(y(&session, left) > y(&session, root) && y(&session, left) == y(&session, right), "children in one row");
}

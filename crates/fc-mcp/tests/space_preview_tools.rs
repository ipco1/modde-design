//! Draft partials over MCP: a design space's preview with and without a cover frame (`space_preview_read`,
//! `frame_update` `is_cover`, DR5.21.4 and DR5.21.16), the list of a project's spaces (`space_list`, DR5.21.15) and
//! an image with its drawings baked in (`image_export`, DR5.17.6).

mod common;

use common::Session;
use serde_json::{Value, json};

/// A new project with a design space "Screens" holding a phone frame and a desktop frame:
/// (project, space, phone, desktop).
fn project_with_two_screens(session: &mut Session) -> (u64, u64, u64, u64) {
    let project = session.project();
    let created = session.ok("board_create", json!({ "parent": project, "name": "Screens", "kind": "Design" }));
    let space = created["boards"][0].as_u64().unwrap();
    let phone = session.ok("frame_create", json!({ "board": space, "preset": "Phone" }))["items"][0].as_u64().unwrap();
    let desktop = session.ok("frame_create", json!({ "board": space, "preset": "Desktop" }))["items"][0].as_u64();
    (project, space, phone, desktop.unwrap())
}

/// A design space with a phone frame and a desktop frame: (space, phone, desktop).
fn space_with_two_frames(session: &mut Session) -> (u64, u64, u64) {
    let (_, space, phone, desktop) = project_with_two_screens(session);
    (space, phone, desktop)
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

#[test]
fn space_preview_read_gives_a_version_that_follows_the_layers() {
    let mut session = Session::new();
    let (space, phone, _) = space_with_two_frames(&mut session);
    let first = session.ok("space_preview_read", json!({ "board": space, "side": 128 }));
    let again = session.ok("space_preview_read", json!({ "board": space, "side": 256 }));
    let version = first["version"].as_str().unwrap().to_owned();
    assert_eq!(version.len(), 16);
    assert_eq!(again["version"], version, "the same layers, whatever the size asked for");

    session.ok("item_transform", json!({ "board": space, "item": phone, "pos": { "x": -900.0, "y": 0.0 } }));
    let moved = session.ok("space_preview_read", json!({ "board": space, "side": 128 }));
    assert_ne!(moved["version"], version, "a moved frame is a new picture");
}

#[test]
fn space_preview_read_pictures_a_space_with_a_3d_layer_instead_of_failing() {
    let mut session = Session::new();
    let project = session.project();
    let space = session.ok("board_create", json!({ "parent": project, "name": "Cover", "kind": "Design" }));
    let space = space["boards"][0].as_u64().unwrap();
    let names = session.ok("design_apply", json!({ "board": space, "ops": [{
        "op": "insert", "node": { "type": "frame", "key": "cover", "fill": "none", "width": 160, "height": 120,
        "children": [
            { "type": "rect", "key": "paper", "x": 40, "y": 30, "width": 80, "height": 60, "fill": "#eb4070" }
        ] }
    }] }))["names"]
        .clone();
    let (cover, paper) = (names["cover"].as_u64().unwrap(), names["paper"].as_u64().unwrap());
    session.ok("design_apply", json!({ "board": space, "ops": [
        { "op": "update", "node": cover, "projection": { "distance": 240, "nested": "flatten" } },
        { "op": "update", "node": paper, "projection": { "rotation_y_deg": -38, "z": 12 } }
    ] }));
    let reply = call(&mut session, "space_preview_read", json!({ "board": space, "side": 160 }));
    assert_eq!(reply["content"][0]["type"], "image");
    assert_eq!(reply["structuredContent"]["is_empty"], false);
    assert_eq!(reply["structuredContent"]["items"], json!([cover]));
}

/// The rows of `space_list`, by space name.
fn listed(session: &mut Session, args: Value) -> std::collections::BTreeMap<String, Value> {
    let reply = session.ok("space_list", args);
    let spaces = reply["spaces"].as_array().unwrap();
    spaces.iter().map(|row| (row["name"].as_str().unwrap().to_owned(), row.clone())).collect()
}

#[test]
fn space_list_says_how_many_cards_show_each_space_its_screens_and_its_cover() {
    let mut session = Session::new();
    let (project, space, _, desktop) = project_with_two_screens(&mut session);
    let blank = session.ok("board_create", json!({ "parent": project, "name": "Blank", "kind": "Design" }));
    let blank = blank["boards"][0].as_u64().unwrap();
    session.ok("frame_update", json!({ "board": space, "item": desktop, "is_cover": true }));
    let moodboard = session.ok("board_create", json!({ "parent": project, "name": "Mood", "kind": "Board" }));
    let moodboard = moodboard["boards"][0].as_u64().unwrap();
    session.create(moodboard, json!({ "BoardShortcut": { "board": space } }));

    let rows = listed(&mut session, json!({}));
    assert_eq!(rows.len(), 2, "only design spaces, not the project or the Draft board: {rows:?}");
    let screens = &rows["Screens"];
    assert_eq!(screens["board"], space);
    assert_eq!(screens["project"], project);
    assert_eq!(screens["cards"], 2, "its own card and a shortcut");
    assert_eq!(screens["frames"], 2);
    assert_eq!((screens["is_empty"].clone(), screens["cover"].clone()), (json!(false), json!(desktop)));
    let empty = &rows["Blank"];
    assert_eq!(empty["board"], blank);
    assert_eq!((empty["cards"].clone(), empty["frames"].clone()), (json!(1), json!(0)));
    assert_eq!(empty["is_empty"], true);
    assert!(empty.get("cover").is_none(), "no cover, no field");
}

#[test]
fn space_list_marks_a_space_whose_cards_were_all_removed() {
    let mut session = Session::new();
    let project = session.project();
    let created = session.ok("board_create", json!({ "parent": project, "name": "Logo", "kind": "Design" }));
    let (space, card) = (created["boards"][0].as_u64().unwrap(), created["items"][0].as_u64().unwrap());
    assert_eq!(listed(&mut session, json!({ "project": project }))["Logo"]["cards"], 1);
    let tree = session.ok("workspace_tree", json!({}));
    assert_eq!(tree["result"][0]["children"][0]["space"]["cards"], 1, "workspace_tree carries the same summary");

    session.ok("board_card_remove", json!({ "board": project, "items": [card] }));
    let rows = listed(&mut session, json!({ "project": space }));
    assert_eq!(rows["Logo"]["cards"], 0, "no card in Draft any more; a board inside a project finds the project");
    assert_eq!(rows["Logo"]["board"], space, "the space is still listed, though no card opens it");

    // The tree follows the cards, so it no longer reaches the space; the project lists it apart.
    let tree = session.ok("workspace_tree", json!({}));
    assert!(tree["result"][0]["children"].as_array().is_none_or(Vec::is_empty), "{tree}");
    assert_eq!(tree["result"][0]["cardless_spaces"][0]["id"], space);
    assert_eq!(tree["result"][0]["cardless_spaces"][0]["space"]["cards"], 0);
}

#[test]
fn space_list_leaves_out_a_spaces_pages_other_projects_and_unknown_boards() {
    let mut session = Session::new();
    let (project, space, _, _) = project_with_two_screens(&mut session);
    session.ok("design_page_create", json!({ "board": space }));
    let elsewhere = session.ok("project_create", json!({ "name": "Elsewhere" }))["boards"][0].as_u64().unwrap();
    session.ok("board_create", json!({ "parent": elsewhere, "name": "Other space", "kind": "Design" }));

    let everything = listed(&mut session, json!({}));
    assert_eq!(everything.keys().collect::<Vec<_>>(), ["Other space", "Screens"], "the page is not a space");
    let one_project = listed(&mut session, json!({ "project": project }));
    assert_eq!(one_project.keys().collect::<Vec<_>>(), ["Screens"]);
    assert_eq!(one_project["Screens"]["project"], project);
    let error = session.fail("space_list", json!({ "project": 99_999 }));
    assert!(error.contains("does not exist"), "{error}");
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

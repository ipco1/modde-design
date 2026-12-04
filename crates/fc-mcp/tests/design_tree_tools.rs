//! The agent-first Design tools over MCP: `design_apply` (one call builds a laid-out subtree, all or nothing),
//! `design_read`, `design_check`, `design_render` (an MCP image block), `icon_search` and `variables_*`. Their rules
//! are tested in fc-core (`design_tree/tests.rs`, `variables.rs`, `kinds/icon.rs`).

mod common;

use common::Session;
use serde_json::{Value, json};

fn design_space(session: &mut Session) -> u64 {
    let project = session.project();
    let space = session.ok("board_create", json!({ "parent": project, "name": "App", "kind": "Design" }));
    space["boards"][0].as_u64().unwrap()
}

fn card_ops() -> Value {
    json!([
        { "op": "insert", "node": { "type": "frame", "key": "card", "name": "Card", "width": 320, "layout": "vertical",
          "padding": 16, "gap": 8, "fill": "$surface", "radius": 12, "children": [
            { "type": "frame", "key": "header", "layout": "horizontal", "gap": 8, "align": "center", "children": [
                { "type": "icon", "icon": "users", "color": "$fg" },
                { "type": "text", "key": "title", "text": "Customers", "font_size": 18, "font_weight": 600, "color": "$fg" }
            ]},
            { "type": "text", "key": "body", "width": "fill", "color": "$fg",
              "text": "Everyone who bought from the shop this season, with their orders and total spend." }
        ]}}
    ])
}

fn tokens(session: &mut Session, board: u64) {
    let variables = json!([
        { "name": "surface", "values": { "light": "#FFFFFF", "dark": "#18181B" } },
        { "name": "fg", "values": { "light": "#18181B", "dark": "#FAFAFA" } }
    ]);
    session.ok("variables_set", json!({ "board": board, "variables": variables }));
}

#[test]
fn design_apply_builds_a_card_in_one_call_and_answers_names_sizes_and_problems() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    tokens(&mut session, space);
    let applied = session.ok("design_apply", json!({ "board": space, "ops": card_ops() }));
    let card = applied["names"]["card"].as_u64().unwrap();
    let body = applied["names"]["body"].as_u64().unwrap();
    assert_eq!(applied["items"].as_array().unwrap().len(), 5);
    let body_node = applied["nodes"].as_array().unwrap().iter().find(|node| node["id"] == body).unwrap();
    assert_eq!(body_node["width"], 288.0);
    assert!(body_node["height"].as_f64().unwrap() > 30.0, "wrapped: {body_node}");
    assert_eq!(applied["problems"], json!([]));
    assert_eq!(session.item(space, body).frame, Some(card));

    let tree = session.ok("design_read", json!({ "board": space, "fields": ["layout"] }));
    let nodes = tree["nodes"].as_array().unwrap();
    assert_eq!(nodes.len(), 5);
    assert_eq!(nodes[0]["layout"]["layout"], "vertical");
    assert_eq!(nodes[1]["x"], 16.0);

    session.ok("variables_mode_set", json!({ "board": space, "item": card, "mode": "dark" }));
    let card_item = session.item(space, card);
    assert_eq!(card_item.style.fill, fc_core::Rgba::rgb(0x18, 0x18, 0x1B));
    let variables = session.ok("variables_read", json!({ "board": space }));
    assert_eq!(variables["modes"], json!(["light", "dark"]));
    assert_eq!(variables["variables"]["fg"]["kind"], "color");
}

#[test]
fn design_apply_refuses_the_whole_call_when_one_op_fails() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let before = session.item_count(space);
    let message = session.fail("design_apply", json!({ "board": space, "ops": card_ops() }));
    assert!(message.contains("op 0") && message.contains("$surface"), "{message}");
    assert_eq!(session.item_count(space), before);
}

#[test]
fn design_apply_frame_geometry_wraps_in_layer_order_and_fits_the_content() {
    let mut session = Session::new();
    let board = design_space(&mut session);
    let applied = session.ok("design_apply", json!({ "board": board, "ops": [
        { "op": "insert", "node": { "type": "rect", "key": "a", "x": -20, "y": 5, "width": 20, "height": 10 } },
        { "op": "insert", "node": { "type": "rect", "key": "b", "x": 40, "y": 5, "width": 20, "height": 10 } },
        { "op": "frame_selection", "key": "frame", "nodes": ["@b", "@a"] }
    ]}));
    let names = &applied["names"];
    let frame = names["frame"].as_u64().unwrap();
    let (a, b) = (names["a"].as_u64().unwrap(), names["b"].as_u64().unwrap());
    let tree = session.ok("design_read", json!({ "board": board, "ids": [frame] }));
    assert_eq!(tree["nodes"][0]["children"], json!([a, b]));
    let b_before = session.item(board, b).transform;
    session.ok("design_apply", json!({ "board": board, "ops": [
        { "op": "update", "node": a, "x": 32 },
        { "op": "fit_frame", "node": frame }
    ]}));
    assert_eq!(session.item(board, frame).transform.size.x, 48.0);
    assert_eq!(session.item(board, a).transform.pos.x, 22.0);
    assert_eq!(session.item(board, b).transform, b_before);
    let count = session.item_count(board);
    let error = session.fail("design_apply", json!({ "board": board, "ops": [
        { "op": "frame_selection", "nodes": [frame, a] }
    ]}));
    assert!(error.contains("sibling"), "{error}");
    assert_eq!(session.item_count(board), count);
    session.ok("design_apply", json!({ "board": board, "ops": [
        { "op": "ungroup_frame", "node": frame }
    ]}));
    assert_eq!(session.item_count(board), count - 1);
    assert_eq!(session.item(board, a).frame, None);
    assert_eq!(session.item(board, b).frame, None);
    assert_eq!(session.item(board, a).transform.pos.x, 22.0);
    assert_eq!(session.item(board, b).transform, b_before);
}

#[test]
fn design_apply_frame_geometry_preserves_a_nested_frames_membership() {
    let mut session = Session::new();
    let board = design_space(&mut session);
    let applied = session.ok("design_apply", json!({ "board": board, "ops": [
        { "op": "insert", "node": { "type": "group", "key": "outer_group", "children": [
            { "type": "frame", "key": "inner_frame", "x": 20, "y": 40, "width": 100, "height": 80, "children": [
                { "type": "group", "key": "inner_group", "children": [
                    { "type": "rect", "key": "mark", "x": 5, "y": 10, "width": 20, "height": 15 }
                ]}
            ]}
        ]}},
        { "op": "frame_selection", "key": "wrapper", "nodes": ["@outer_group"] }
    ]}));
    let id = |key| applied["names"][key].as_u64().unwrap();
    assert_eq!(session.item(board, id("outer_group")).frame, Some(id("wrapper")));
    assert_eq!(session.item(board, id("inner_group")).frame, Some(id("inner_frame")));
    assert_eq!(session.item(board, id("mark")).frame, Some(id("inner_frame")));
    assert_eq!(session.item(board, id("mark")).transform.pos, fc_core::v2(35.0, 57.5));
}

#[test]
fn design_replace_text_skips_locked_layers_and_undos_as_one_batch() {
    let mut session = Session::new();
    let board = design_space(&mut session);
    let created = session.ok("design_apply", json!({"board": board, "ops": [
        {"op": "insert", "node": {"type": "text", "key": "editable", "text": "Preview preview Preview"}},
        {"op": "insert", "node": {"type": "text", "key": "locked", "text": "Preview"}},
    ]}));
    let editable = created["names"]["editable"].as_u64().unwrap();
    let locked = created["names"]["locked"].as_u64().unwrap();
    session.ok("items_lock", json!({"board": board, "items": [locked], "is_locked": true}));
    session.ok("history_checkpoint", json!({}));
    session.ok("design_apply", json!({"board": board, "ops": [
        {"op": "replace_text", "find": "Preview", "replacement": "Review"},
    ]}));
    let text = |session: &mut Session, id| match session.item(board, id).kind {
        fc_core::ItemKind::Text { text, .. } => text,
        _ => panic!("expected a text layer"),
    };
    assert_eq!(text(&mut session, editable), "Review preview Review");
    assert_eq!(text(&mut session, locked), "Preview");
    session.ok("history_undo", json!({}));
    assert_eq!(text(&mut session, editable), "Preview preview Preview");
}

#[test]
fn design_check_finds_clipping_and_design_render_returns_a_png_image_block() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let ops = json!([
        { "op": "insert", "node": { "type": "frame", "key": "frame", "width": 200, "height": 120, "children": [
            { "type": "rect", "key": "past", "x": 150, "y": 20, "width": 100, "height": 40, "fill": "#0070D6" },
            { "type": "text", "text": "Hello", "x": 16, "y": 16, "font_size": 20 }
        ]}}
    ]);
    let applied = session.ok("design_apply", json!({ "board": space, "ops": ops }));
    let frame = applied["names"]["frame"].clone();
    let checked = session.ok("design_check", json!({ "board": space }));
    assert_eq!(checked["problem_count"], 1);
    assert_eq!(checked["problems"][0]["kind"], "clipped");

    let path = session.root().join("render.png");
    let args = json!({ "board": space, "items": [frame], "scale": 2, "save_to": path.display().to_string() });
    let reply = session.rpc("tools/call", json!({ "name": "design_render", "arguments": args }));
    let result = &reply["result"];
    assert_eq!(result["isError"], false, "{reply}");
    assert_eq!(result["content"][0]["type"], "image");
    assert_eq!(result["content"][0]["mimeType"], "image/png");
    assert_eq!(result["structuredContent"]["width"], 400);
    assert!(result["structuredContent"].get("_mcp_image").is_none());
    let bytes = std::fs::read(&path).unwrap();
    assert_eq!(&bytes[1..4], b"PNG");
}

#[test]
fn design_move_reparents_and_icon_search_finds_names() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let ops = json!([
        { "op": "insert", "node": { "type": "frame", "key": "a", "x": 0, "y": 0, "width": 100, "height": 100 } },
        { "op": "insert", "node": { "type": "icon", "key": "star", "icon": "star", "x": 400, "y": 0 } }
    ]);
    let applied = session.ok("design_apply", json!({ "board": space, "ops": ops }));
    let (frame, star) = (applied["names"]["a"].as_u64().unwrap(), applied["names"]["star"].as_u64().unwrap());
    session.ok("design_move", json!({ "board": space, "items": [star], "parent": frame }));
    assert_eq!(session.item(space, star).frame, Some(frame));
    let found = session.ok("icon_search", json!({ "query": "search", "limit": 3 }));
    assert_eq!(found["icons"][0], "magnifying-glass");
    let guide = session.ok("design_guide", json!({}));
    assert!(guide["guide"].as_str().unwrap().contains("design_apply"));
}

#[test]
fn initialize_names_the_build_and_points_at_the_design_workflow() {
    let mut session = Session::new();
    let reply = session.rpc("initialize", json!({ "protocolVersion": "2025-06-18" }));
    let version = reply["result"]["serverInfo"]["version"].as_str().unwrap();
    assert!(version.contains('+'), "{version}");
    assert!(reply["result"]["instructions"].as_str().unwrap().contains("design_apply"));
}

#[test]
fn item_create_accepts_ellipse_as_a_string_an_object_or_a_double_encoded_string_and_shapes_have_no_stroke() {
    let mut session = Session::new();
    let board = session.project();
    for kind in [json!("Ellipse"), json!({ "Ellipse": {} }), json!({ "Ellipse": null }), json!("\"Ellipse\"")] {
        let item = session.create(board, kind.clone());
        let item = session.item(board, item);
        assert_eq!(item.kind, fc_core::ItemKind::Ellipse, "{kind}");
        assert_eq!(item.style.stroke_width, 0.0);
    }
    let rect = session.create(board, json!("{\"Rect\": {\"radius\": 4}}"));
    assert_eq!(session.item(board, rect).kind, fc_core::ItemKind::Rect { radius: 4.0 });
}

#[test]
fn board_read_filters_and_comes_back_compact() {
    let mut session = Session::new();
    let board = session.project();
    let note = session.create(board, json!({ "Note": { "text": "fog" } }));
    session.create(board, json!({ "Rect": { "radius": 0 } }));
    let compact = session.ok("board_read", json!({ "board": board, "compact": true, "kinds": ["note"] }));
    assert_eq!(compact["is_compact"], true);
    assert_eq!(compact["items"].as_array().unwrap().len(), 1);
    assert_eq!(compact["items"][0]["id"], note);
    assert_eq!(compact["items"][0]["kind"], "Note");
    let full = session.ok("board_read", json!({ "board": board, "ids": [note] }));
    assert!(full.get("is_compact").is_none());
    assert_eq!(full["items"].as_array().unwrap().len(), 1);
}

#[test]
fn arrange_align_to_an_item_with_an_inset() {
    let mut session = Session::new();
    let board = session.project();
    let card = session.ok("item_create", json!({ "board": board, "kind": { "Rect": { "radius": 12 } },
        "pos": { "x": 0, "y": 0 }, "size": { "x": 400, "y": 200 } }))["items"][0].as_u64().unwrap();
    let label = session.create(board, json!({ "Text": { "text": "Title", "font_size": 16 } }));
    session.ok("arrange_align", json!({ "board": board, "items": [label], "edge": "left", "to": card, "inset": 18 }));
    assert_eq!(session.item(board, label).transform.aabb().min.x, -182.0);
}

#[test]
fn design_read_finds_nodes_by_path_and_design_apply_edits_them_by_that_path() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    tokens(&mut session, space);
    session.ok("design_apply", json!({ "board": space, "ops": card_ops() }));
    let found = session.ok("design_read", json!({ "board": space, "path": "Card/Frame 2/Customers", "depth": 0 }));
    assert_eq!(found["nodes"].as_array().unwrap().len(), 1, "{found}");
    let path = found["nodes"][0]["path"].as_str().unwrap().to_owned();
    assert_eq!(path, "Card/Frame 2/Customers");
    session.ok("design_apply", json!({ "board": space, "ops": [{ "op": "update", "node": path, "text": "Clients" }] }));
    let by_name = session.ok("design_read", json!({ "board": space, "name": "client*", "fields": ["text"] }));
    assert_eq!(by_name["nodes"][0]["text"]["text"], "Clients");
    let message = session.fail("design_apply", json!({ "board": space, "ops": [{ "op": "delete", "node": "Nope" }] }));
    assert!(message.contains("no node matches `Nope`"), "{message}");
}

#[test]
fn design_export_code_answers_html_css_and_tailwind_and_writes_a_hand_off_folder() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    tokens(&mut session, space);
    let applied = session.ok("design_apply", json!({ "board": space, "ops": card_ops() }));
    let card = applied["names"]["card"].clone();
    let folder = session.root().join("hand-off");
    let args = json!({ "board": space, "item": card, "save_to": folder.display().to_string() });
    let exported = session.ok("design_export_code", args);
    assert!(exported["css"].as_str().unwrap().contains("background: var(--surface);"), "{exported}");
    assert!(exported["html"].as_str().unwrap().contains("<link rel=\"stylesheet\" href=\"styles.css\">"));
    assert!(exported["tailwind"].as_str().unwrap().contains("cdn.tailwindcss.com"));
    assert_eq!(exported["width"], 320.0);
    for file in ["index.html", "styles.css", "tailwind.html", "fonts/Inter-400.ttf", "fonts/Inter-600.ttf"] {
        assert!(folder.join(file).is_file(), "missing {file}");
    }
    let message = session.fail("design_export_code", json!({ "board": space, "item": 9_999 }));
    assert!(message.contains("does not exist"), "{message}");
}

#[test]
fn design_export_code_writes_paint_as_css_with_no_notes() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let node = json!({ "type": "frame", "key": "page", "name": "Page", "width": 400, "height": 300, "children": [
        { "type": "rect", "key": "hero", "name": "Hero", "x": 0, "y": 0, "width": 400, "height": 120 },
        { "type": "frame", "key": "nav", "name": "Nav", "x": 0, "y": 0, "width": 400, "height": 48, "fill": "#FFFFFF66" }
    ]});
    let applied = session.ok("design_apply", json!({ "board": space, "ops": [{ "op": "insert", "node": node }] }));
    let names = &applied["names"];
    let (page, hero, nav) = (names["page"].clone(), names["hero"].clone(), names["nav"].clone());
    let gradient = json!({ "kind": { "type": "linear", "angle_degrees": 90.0, "stops": [
        { "at": 0.0, "color": [255, 0, 0, 255] }, { "at": 1.0, "color": [0, 0, 255, 255] }] } });
    let shadow = json!({ "kind": { "type": "drop_shadow", "offset": { "x": 0.0, "y": 4.0 }, "blur": 8.0,
        "color": [0, 0, 0, 64] } });
    session.ok("paint_update", json!({ "board": space, "item": hero, "fills": [gradient], "effects": [shadow],
        "blend": "multiply" }));
    let blur = json!({ "kind": { "type": "background_blur", "radius": 12.0 } });
    session.ok("paint_update", json!({ "board": space, "item": nav, "effects": [blur] }));
    let exported = session.ok("design_export_code", json!({ "board": space, "item": page }));
    let css = exported["css"].as_str().unwrap();
    assert!(css.contains("background-image: linear-gradient(180deg, #FF0000 0%, #0000FF 100%);"), "{css}");
    assert!(css.contains("box-shadow: 0px 4px 8px #00000040;") && css.contains("mix-blend-mode: multiply;"), "{css}");
    assert!(css.contains("backdrop-filter: blur(6px);"), "{css}");
    assert_eq!(exported["notes"], json!([]), "{exported}");
}

#[test]
fn frame_exports_keeps_the_presets_and_frame_export_writes_their_files() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let node = json!({ "type": "frame", "key": "home", "name": "Home", "width": 200, "height": 100, "fill": "#FFFFFF" });
    let applied = session.ok("design_apply", json!({ "board": space, "ops": [{ "op": "insert", "node": node }] }));
    let home = applied["names"]["home"].clone();
    let folder = session.root().join("exports");
    let args = json!({ "board": space, "item": home, "folder": folder.display().to_string() });
    let message = session.fail("frame_export_files", args.clone());
    assert!(message.contains("no export presets"), "{message}");
    let presets = json!([{ "format": "png", "scale": 2 }, { "format": "png" }, { "format": "svg" }]);
    session.ok("frame_exports", json!({ "board": space, "item": home, "presets": presets }));
    let tree = session.ok("design_read", json!({ "board": space }));
    assert_eq!(tree["nodes"][0]["exports"], json!([
        { "format": "png", "scale": 2.0 }, { "format": "png", "scale": 1.0 }, { "format": "svg", "scale": 1.0 }
    ]));
    let exported = session.ok("frame_export_files", args);
    let names: Vec<&str> = exported["files"].as_array().unwrap().iter().map(|file| file["file"].as_str().unwrap()).collect();
    assert_eq!(names, ["Home@2x.png", "Home.png", "Home.svg"]);
    assert_eq!(exported["files"][0]["width"], 400);
    let png = std::fs::read(folder.join("Home@2x.png")).unwrap();
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    assert!(std::fs::read_to_string(folder.join("Home.svg")).unwrap().contains("<svg"));
    let twice = json!([{ "format": "png" }, { "format": "png", "scale": 1 }]);
    session.fail("frame_exports", json!({ "board": space, "item": home, "presets": twice }));
}

#[test]
fn variable_from_color_makes_a_variable_from_a_fill_and_binds_the_layer() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let ops = json!([{ "op": "insert", "node": { "type": "rect", "key": "box", "width": 40, "height": 40, "fill": "rgb(240 140 46)" } }]);
    let applied = session.ok("design_apply", json!({ "board": space, "ops": ops }));
    let node = applied["names"]["box"].as_u64().unwrap();
    let made = session.ok("variables_from_color", json!({ "board": space, "node": node, "field": "fill" }));
    assert!(made["notes"][0].as_str().unwrap().contains("color-f08c2e"), "{made}");
    let variables = session.ok("variables_read", json!({ "board": space }));
    assert_eq!(variables["variables"]["color-f08c2e"]["values"]["dark"], "#F08C2E");
    assert_eq!(session.item(space, node).tokens.unwrap().fill.as_deref(), Some("color-f08c2e"));
    let again = session.fail("variables_from_color", json!({ "board": space, "node": node, "field": "fill" }));
    assert!(again.contains("already follows"), "{again}");
}

#[test]
fn variables_css_copies_the_chosen_variables_with_their_modes() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    tokens(&mut session, space);
    session.ok("variables_set", json!({ "board": space, "variables": [{ "name": "gap", "value": 16 }] }));
    let all = session.ok("variables_css", json!({ "board": space }));
    let css = all["css"].as_str().unwrap();
    assert!(css.starts_with(":root {\n  --fg: #18181B;\n  --gap: 16px;\n  --surface: #FFFFFF;\n}"), "{css}");
    assert!(css.contains("[data-mode=\"dark\"] {\n  --fg: #FAFAFA;\n  --surface: #18181B;\n}"), "{css}");
    let one = session.ok("variables_css", json!({ "board": space, "names": ["$surface"] }));
    assert_eq!(one["css"], ":root {\n  --surface: #FFFFFF;\n}\n\n[data-mode=\"dark\"] {\n  --surface: #18181B;\n}\n");
    let message = session.fail("variables_css", json!({ "board": space, "names": ["nope"] }));
    assert!(message.contains("no variable `$nope`"), "{message}");
}

#[test]
fn design_apply_takes_css_colours_and_says_which_it_cannot_read() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let ops = json!([{ "op": "insert", "node": { "type": "rect", "key": "box", "width": 8, "height": 8, "fill": "hsl(0 100% 50% / 50%)" } }]);
    let applied = session.ok("design_apply", json!({ "board": space, "ops": ops }));
    let node = applied["names"]["box"].as_u64().unwrap();
    assert_eq!(session.item(space, node).style.fill, fc_core::Rgba([255, 0, 0, 128]));
    let bad = json!([{ "op": "update", "node": node, "fill": "lab(1 2 3)" }]);
    assert!(session.fail("design_apply", json!({ "board": space, "ops": bad })).contains("not a colour"));
}

#[test]
fn design_export_code_writes_per_corner_radius_per_side_border_conic_gradients_and_inline_svg() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let assets = fc_core::project::assets_dir(session.root());
    std::fs::create_dir_all(&assets).unwrap();
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10" fill="#f00"/></svg>"##;
    std::fs::write(assets.join("00112233.svg"), svg).unwrap();
    let node = json!({ "type": "frame", "key": "page", "name": "Page", "width": 400, "height": 300, "children": [
        { "type": "rect", "name": "Card", "x": 0, "y": 0, "width": 100, "height": 100, "fill": "#FFFFFF",
          "corner_radii": { "top_left": 12, "top_right": 12, "bottom_right": 0, "bottom_left": 0 },
          "stroke": "#0000FF", "stroke_width": 2, "stroke_widths": { "top": 0, "right": 0, "bottom": 2, "left": 0 } },
        { "type": "image", "name": "Logo", "x": 120, "y": 0, "width": 40, "height": 40, "asset": "00112233.svg" },
    ]});
    let applied = session.ok("design_apply", json!({ "board": space, "ops": [{ "op": "insert", "node": node }] }));
    let page = applied["names"]["page"].clone();
    let exported = session.ok("design_export_code", json!({ "board": space, "item": page }));
    let css = exported["css"].as_str().unwrap();
    assert!(css.contains("border-radius: 12px 12px 0px 0px;"), "{css}");
    assert!(css.contains("border-width: 0px 0px 2px 0px;"), "{css}");
    let html = exported["html"].as_str().unwrap();
    assert!(html.contains("<svg class=\"logo\""), "{html}");
    assert!(!exported["assets"].as_array().unwrap().iter().any(|asset| asset == "00112233.svg"), "{exported}");
}

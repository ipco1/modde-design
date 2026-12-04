//! Motion's P1 output over MCP (MO22.4, MO22.4.2, MO22.5, MO22.7, MO23.3.1, MO23.3.2, MO23.6.1): MOV, APNG and
//! animated WebP, codec and colour settings, output templates, the name template with the item's fps, import into
//! Draft and the render log. A format whose encoder this computer's ffmpeg lacks reports `encoder_missing` and the
//! test for it skips.


use crate::common::Session;
use serde_json::{Value, json};

/// A design space with a 64 × 32 frame, as a 500 ms composition at 10 fps (5 frames).
fn short_screen(session: &mut Session) -> (u64, u64) {
    let project = session.project();
    let space = session.ok("board_create", json!({ "parent": project, "name": "App", "kind": "Design" }));
    let board = space["boards"][0].as_u64().unwrap();
    let ops = json!([{ "op": "insert", "node": { "type": "frame", "key": "screen", "name": "Screen", "width": 64,
        "height": 32, "children": [
            { "type": "rect", "key": "box", "x": 4, "y": 8, "width": 16, "height": 16, "fill": "#FF0000" }] } }]);
    session.ok("design_apply", json!({ "board": board, "ops": ops }));
    session.ok("motion_apply", json!({ "board": board, "ops": [
        { "op": "composition_create", "frame": "@screen", "duration_ms": 500, "fps": 10 },
        { "op": "keys_set", "nodes": ["@box"], "property": "x", "keys": [
            { "time_ms": 0, "value": 0 }, { "time_ms": 500, "value": 40 }] }] }));
    session.ok("history_checkpoint", json!({}));
    (board, project)
}

fn item_of(rendered: &Value, id: u64) -> &Value {
    rendered["items"].as_array().unwrap().iter().find(|item| item["id"] == id).unwrap()
}

/// Whether the item rendered; `false` (with a note on stderr) when the computer lacks the encoder.
fn rendered(item: &Value, what: &str) -> bool {
    if item["state"] == "failed" && item["error"].as_str().is_some_and(|error| error.contains("encoder")) {
        eprintln!("skipped {what}: {}", item["error"]);
        return false;
    }
    assert_eq!(item["state"], "done", "{what}: {item}");
    true
}

#[test]
fn mov_apng_and_animated_webp_render_from_one_item_with_alpha() {
    let mut session = Session::new();
    let (board, _project) = short_screen(&mut session);
    session.ok("render_queue_add", json!({ "board": board, "format": "mov", "extra_formats": ["apng", "webp"],
        "overwrite": "replace" }));
    let done = session.ok("render_queue_render", json!({ "board": board }));
    let item = item_of(&done, 1);
    if !rendered(item, "mov + apng + webp") {
        return;
    }
    let files = item["files"].as_array().unwrap();
    let formats: Vec<_> = files.iter().map(|file| file["format"].as_str().unwrap()).collect();
    assert_eq!(formats, ["mov", "apng", "webp"], "{done}");
    for file in files {
        assert!(file["bytes"].as_u64().unwrap() > 100 && file["has_alpha"] == true, "{file}");
        assert_eq!(file["frames"], 5);
    }
    let dir = session.root().join("renders");
    for name in ["Screen.mov", "Screen.png", "Screen.webp"] {
        assert!(dir.join(name).metadata().unwrap().len() > 0, "{name}");
    }
    // The alpha switch turns the transparent formats opaque, and the file says so.
    session.ok("render_queue_update", json!({ "board": board, "id": 1, "settings": { "alpha": false } }));
    let opaque = session.ok("render_queue_render", json!({ "board": board }));
    let files = item_of(&opaque, 1)["files"].as_array().unwrap().clone();
    assert!(files.iter().all(|file| file["has_alpha"] != true), "{opaque}");
}

#[test]
fn codec_settings_and_a_template_round_trip_through_the_tools_and_timeline_read() {
    let mut session = Session::new();
    let (board, _project) = short_screen(&mut session);
    session.ok("render_queue_add", json!({ "board": board, "format": "gif",
        "settings": { "gif_colors": 16, "gif_dither": "none", "loops": 2, "colour": "display_p3" },
        "after": "import_to_draft", "name": "{composition}-{fps}fps", "fps": 5, "overwrite": "replace" }));
    let timeline = session.ok("timeline_read", json!({ "board": board }));
    let row = &timeline["render_queue"][0];
    assert_eq!(row["settings"]["gif_colors"], 16);
    assert_eq!(row["settings"]["colour"], "display_p3");
    assert_eq!(row["after"], "import_to_draft");
    session.ok("render_template_save", json!({ "board": board, "name": "Web GIF", "item": 1, "is_default": true }));
    session.ok("render_queue_add", json!({ "board": board }));
    let timeline = session.ok("timeline_read", json!({ "board": board }));
    assert_eq!(timeline["default_template"], "Web GIF");
    assert_eq!(timeline["output_templates"][0]["name"], "Web GIF");
    assert_eq!(timeline["render_queue"][1]["format"], "gif", "a new item starts from the default template");
    assert_eq!(timeline["render_queue"][1]["settings"]["gif_colors"], 16);
    let bad = session.fail("render_queue_update", json!({ "board": board, "id": 1, "settings": { "gif_colors": 1 } }));
    assert!(bad.contains("palette"), "{bad}");
    session.ok("render_template_delete", json!({ "board": board, "name": "web gif" }));
    let timeline = session.ok("timeline_read", json!({ "board": board }));
    assert!(timeline["output_templates"].is_null() && timeline["default_template"].is_null(), "{timeline}");
}

#[test]
fn the_name_template_uses_the_items_fps_the_log_records_the_render_and_import_adds_a_draft_card() {
    let mut session = Session::new();
    let (board, project) = short_screen(&mut session);
    session.ok("render_queue_add", json!({ "board": board, "format": "gif", "fps": 5, "name": "{composition}-{fps}fps",
        "after": "import_to_draft", "overwrite": "replace" }));
    let done = session.ok("render_queue_render", json!({ "board": board }));
    let item = item_of(&done, 1);
    assert_eq!(item["state"], "done", "{done}");
    assert!(session.root().join("renders/Screen-5fps.gif").is_file(), "the item's 5 fps, not the composition's 10: {done}");
    let card = item["draft_item"].as_u64().unwrap_or_else(|| panic!("a card was made: {done}"));
    let board_text = session.ok("board_read", json!({ "board": project })).to_string();
    assert!(board_text.contains("Screen-5fps") && board_text.contains("Media"), "card {card}: {board_text}");

    let log = session.ok("render_queue_log", json!({ "id": 1 }));
    let text = log["log"].as_str().unwrap();
    assert!(text.contains("Render started") && text.contains("Done in") && text.contains("Screen-5fps.gif"), "{text}");
    assert!(text.contains("GIF") && text.contains("5 fps"), "the settings are in it: {text}");
    session.ok("render_queue_render", json!({ "board": board }));
    let twice = session.ok("render_queue_log", json!({ "id": 1, "clear": true }));
    assert_eq!(twice["log"].as_str().unwrap().matches("Render started").count(), 2);
    let empty = session.ok("render_queue_log", json!({ "id": 1 }));
    assert_eq!(empty["log"], "");
}

#[test]
fn composition_export_takes_codec_settings_and_refuses_a_bad_one() {
    let mut session = Session::new();
    let (board, _project) = short_screen(&mut session);
    let exported = session.ok("composition_export", json!({ "board": board, "formats": ["gif"],
        "settings": { "gif_colors": 8, "colour": "display_p3" } }));
    let file = &exported["files"][0];
    assert!(file["bytes"].as_u64().unwrap() > 0, "{exported}");
    let notes = file["notes"].as_array().unwrap();
    assert!(notes.iter().any(|note| note["topic"] == "colour_not_tagged"), "a GIF can't carry P3: {exported}");
    let bad = session.fail("composition_export", json!({ "board": board, "formats": ["gif"], "settings": { "loops": 99999 } }));
    assert!(bad.contains("loops"), "{bad}");
}

#[test]
fn the_new_tools_and_fields_are_in_the_schemas() {
    let mut session = Session::new();
    let list = session.rpc("tools/list", json!({}));
    let tools = list["result"]["tools"].as_array().unwrap();
    let schema = |name: &str| tools.iter().find(|tool| tool["name"] == name).unwrap_or_else(|| panic!("{name} missing"));
    for name in ["render_template_save", "render_template_delete", "render_template_default", "render_queue_log"] {
        schema(name);
    }
    let update = schema("render_queue_update")["inputSchema"].to_string();
    for field in ["settings", "after", "template", "bitrate_kbps", "gif_dither", "display_p3"] {
        assert!(update.contains(field), "{field} missing from render_queue_update");
    }
    let prefs = schema("prefs_set")["inputSchema"].to_string();
    assert!(prefs.contains("notifies_render_finished"));
}

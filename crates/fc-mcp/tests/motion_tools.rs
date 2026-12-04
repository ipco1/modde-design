//! The Motion tools over MCP: `motion_apply` (a composition and staggered styles in one call, one undo step), the
//! tools of single operations, `timeline_read`, `composition_list`, `keys_copy` and `composition_frame_render`
//! (one MCP image per instant). Their rules are tested in fc-core (`motion/tests.rs`).


use crate::common::Session;
use serde_json::{Value, json};

/// A design space with a 400 × 300 screen: a sidebar and a strip of three cards.
fn screen(session: &mut Session) -> (u64, Value) {
    let project = session.project();
    let space = session.ok("board_create", json!({ "parent": project, "name": "App", "kind": "Design" }));
    let board = space["boards"][0].as_u64().unwrap();
    let card = |name: &str| json!({ "type": "frame", "name": name, "width": "fill", "height": 60, "fill": "#FFFFFF" });
    let ops = json!([{ "op": "insert", "node": { "type": "frame", "key": "screen", "name": "Screen", "width": 400,
        "height": 300, "layout": "horizontal", "fill": "#FAFAF9", "children": [
            { "type": "frame", "key": "sidebar", "name": "Sidebar", "width": 100, "height": "fill", "fill": "#E7E5E4" },
            { "type": "frame", "name": "Summary", "width": "fill", "layout": "horizontal", "gap": 8, "padding": 8,
              "fill": "none", "children": [card("One"), card("Two"), card("Three")] }
        ]}}]);
    let applied = session.ok("design_apply", json!({ "board": board, "ops": ops }));
    session.ok("history_checkpoint", json!({}));
    (board, applied["names"].clone())
}

fn entrance(board: u64) -> Value {
    json!({ "board": board, "ops": [
        { "op": "composition_create", "frame": "@screen", "duration_ms": 2000, "fps": 30 },
        { "op": "animate", "nodes": ["@sidebar"], "style": ["fade_in", "slide_in"], "side": "left", "distance": 24,
          "duration_ms": 500 },
        { "op": "animate", "nodes": ["Summary/*"], "style": ["fade_in", "slide_in"], "distance": 12,
          "start_ms": 300, "duration_ms": 500, "stagger_ms": 100 }
    ]})
}

#[test]
fn motion_apply_animates_a_screen_in_one_call_and_answers_the_timing() {
    let mut session = Session::new();
    let (board, names) = screen(&mut session);
    let applied = session.ok("motion_apply", entrance(board));
    let composition = &applied["compositions"][0];
    assert_eq!(composition["frame"], names["screen"]);
    assert_eq!((composition["frame_count"].clone(), composition["layer_count"].clone()), (json!(60), json!(4)));
    let layers = composition["layers"].as_array().unwrap();
    let starts: Vec<f64> = layers.iter().map(|layer| layer["start_ms"].as_f64().unwrap()).collect();
    assert_eq!(starts, [0.0, 300.0, 400.0, 500.0]);
    assert_eq!(composition["layers"][1]["path"], "Screen/Summary/One");

    let timeline = session.ok("timeline_read", json!({ "board": board, "nodes": ["@sidebar"], "properties": ["x"] }));
    let keys = &timeline["compositions"][0]["layers"][0]["tracks"][0]["keys"];
    let expected = json!([{ "time_ms": 0.0, "value": -24.0, "easing": "ease_out" }, { "time_ms": 500.0, "value": 0.0 }]);
    assert_eq!(keys, &expected);
    let list = session.ok("composition_list", json!({ "board": board }));
    assert_eq!(list["compositions"][0]["key_count"], 16);
}

#[test]
fn one_motion_apply_undoes_as_one_step() {
    let mut session = Session::new();
    let (board, _) = screen(&mut session);
    session.ok("motion_apply", entrance(board));
    session.ok("history_checkpoint", json!({}));
    session.ok("history_undo", json!({}));
    let list = session.ok("composition_list", json!({ "board": board }));
    assert_eq!(list["compositions"], json!([]));
    let design = session.ok("design_read", json!({ "board": board, "depth": 0 }));
    assert_eq!(design["nodes"].as_array().unwrap().len(), 1, "the design itself stays");
}

#[test]
fn single_operation_tools_take_the_board_and_the_operations_fields() {
    let mut session = Session::new();
    let (board, names) = screen(&mut session);
    session.ok("composition_create", json!({ "board": board, "frame": names["screen"], "fps": 24 }));
    session.ok("animation_style_apply", json!({ "board": board, "nodes": ["Summary/*"], "style": "fade_in" }));
    session.ok("layers_stagger", json!({ "board": board, "nodes": ["Summary/*"], "interval_ms": 120 }));
    session.ok("keys_move", json!({ "board": board, "nodes": ["Summary/One"], "by_ms": 40 }));
    let curve = json!([0.2, 0.8, 0.2, 1]);
    session.ok("keys_interpolation_set", json!({ "board": board, "nodes": ["Summary/*"], "easing": curve }));
    session.ok("keys_quantize", json!({ "board": board }));
    session.ok("layer_timing_update", json!({ "board": board, "nodes": ["@sidebar"], "in_ms": 100 }));
    session.ok("layers_sequence", json!({ "board": board, "nodes": ["Summary/Two", "Summary/Three"] }));
    session.ok("composition_update", json!({ "board": board, "duration_ms": 3000, "repeat": "ping_pong" }));
    let copied = session.ok("keys_copy", json!({ "board": board, "node": "Summary/One" }));
    let paste = json!({ "board": board, "nodes": ["@sidebar"], "at_ms": 1000, "tracks": copied["tracks"] });
    session.ok("keys_paste", paste);
    session.ok("keys_set", json!({ "board": board, "nodes": ["@sidebar"], "property": "fill",
        "keys": [{ "time_ms": 0, "value": "#000000" }, { "time_ms": 400, "value": "#E7E5E4" }] }));
    session.ok("keys_remove", json!({ "board": board, "nodes": ["@sidebar"], "property": "fill" }));
    let timeline = session.ok("timeline_read", json!({ "board": board, "include_keys": false }));
    let composition = &timeline["compositions"][0];
    assert_eq!(composition["duration_ms"], 3000.0);
    assert_eq!(composition["repeat"], "ping_pong");
    session.ok("composition_update", json!({ "board": board, "background": "#101820", "speed": 0.5,
        "poster_ms": 1500 }));
    let settings = &session.ok("composition_list", json!({ "board": board }))["compositions"][0];
    assert_eq!((settings["background"].clone(), settings["speed"].clone()), (json!("#101820"), json!(0.5)));
    assert_eq!(settings["poster_ms"], 1500.0);
    let error = session.fail("composition_update", json!({ "board": board, "speed": 0 }));
    assert!(error.contains("speed"), "a speed of 0 is a tool error: {error}");
    let layers = composition["layers"].as_array().unwrap();
    let sidebar = layers.iter().find(|layer| layer["node"] == names["sidebar"]).unwrap();
    assert_eq!(sidebar["properties"], json!(["opacity"]));
    assert_eq!(sidebar["in_ms"], 100.0);
    session.ok("composition_delete", json!({ "board": board, "composition": "Screen" }));
    assert_eq!(session.ok("composition_list", json!({ "board": board }))["compositions"], json!([]));
}

#[test]
fn composition_frame_render_returns_one_image_per_instant_and_knows_the_static_design() {
    let mut session = Session::new();
    let (board, _) = screen(&mut session);
    session.ok("motion_apply", entrance(board));
    let folder = session.root().join("renders");
    let save_to = folder.join("shot.png");
    let reply = session.rpc("tools/call", json!({ "name": "composition_frame_render", "arguments": {
        "board": board, "time_ms": [0, 1000, 2000], "save_to": save_to.to_str().unwrap() } }));
    let result = &reply["result"];
    assert_eq!(result["isError"], false, "{reply}");
    let content = result["content"].as_array().unwrap();
    let images: Vec<&Value> = content.iter().filter(|block| block["type"] == "image").collect();
    assert_eq!(images.len(), 3);
    let frames = result["structuredContent"]["frames"].as_array().unwrap();
    let summary: Vec<(u64, u64, u64, bool)> = frames
        .iter()
        .map(|frame| {
            let number = |key: &str| frame[key].as_u64().unwrap();
            (number("frame"), number("width"), number("height"), frame["is_static_design"].as_bool().unwrap())
        })
        .collect();
    assert_eq!(summary, [(0, 400, 300, false), (30, 400, 300, true), (60, 400, 300, true)]);
    assert!(folder.join("shot-1000ms.png").exists());
    assert!(result["structuredContent"].get("_mcp_images").is_none(), "images go in content blocks only");
}

#[test]
fn bad_motion_calls_are_tool_errors_that_change_nothing() {
    let mut session = Session::new();
    let (board, _) = screen(&mut session);
    let fade = json!({ "board": board, "nodes": ["@sidebar"], "style": "fade_in" });
    let no_composition = session.fail("animation_style_apply", fade);
    assert!(no_composition.contains("no composition"), "{no_composition}");
    let bad = json!({ "board": board, "ops": [
        { "op": "composition_create", "frame": "@screen" },
        { "op": "animate", "nodes": ["Nowhere/*"], "style": "fade_in" }] });
    let error = session.fail("motion_apply", bad);
    assert!(error.starts_with("op 2 (animation_style_apply)"), "{error}");
    assert_eq!(session.ok("composition_list", json!({ "board": board }))["compositions"], json!([]));
    let render = session.fail("composition_frame_render", json!({ "board": board }));
    assert!(render.contains("no composition"), "{render}");
    let guide = session.ok("motion_guide", json!({}));
    assert!(guide["guide"].as_str().unwrap().contains("composition_frame_render"));
}

#[test]
fn composition_export_writes_an_mp4_a_gif_and_a_png_sequence_from_one_call() {
    let mut session = Session::new();
    let (board, _) = screen(&mut session);
    let mut entrance = entrance(board);
    entrance["ops"][0]["duration_ms"] = json!(500);
    entrance["ops"][0]["fps"] = json!(10);
    session.ok("motion_apply", entrance);
    let exported = session.ok("composition_export", json!({ "board": board, "formats": ["mp4", "gif", "png_sequence"],
        "scale": 0.5 }));
    let files = exported["files"].as_array().unwrap();
    assert_eq!(files.len(), 3, "{exported}");
    for file in files {
        assert_eq!(file["frames"], 5, "{file}");
        assert!(file["bytes"].as_u64().unwrap() > 0, "{file}");
        assert!(std::path::Path::new(file["path"].as_str().unwrap()).exists());
    }
    assert_eq!((files[0]["width"].as_u64(), files[0]["height"].as_u64()), (Some(200), Some(150)));
    // The path is the system's own (backslashes on Windows), as every tool reports it; compared by components.
    assert!(std::path::Path::new(files[0]["path"].as_str().unwrap()).ends_with("renders/Screen.mp4"));
    assert!(session.root().join("renders/Screen-png/frame-00005.png").exists());
}

#[test]
fn composition_export_writes_a_transparent_webm_and_a_lottie_file_with_their_notes() {
    let mut session = Session::new();
    let (board, _) = screen(&mut session);
    // A see-through screen: no fill on the frame and no background on the composition.
    let clear = json!({ "board": board, "ops": [{ "op": "update", "node": "Screen", "fill": "none" }] });
    session.ok("design_apply", clear);
    let mut entrance = entrance(board);
    entrance["ops"][0]["duration_ms"] = json!(500);
    entrance["ops"][0]["fps"] = json!(10);
    session.ok("motion_apply", entrance);
    let exported = session.ok("composition_export", json!({ "board": board, "formats": ["webm", "lottie"] }));
    let files = exported["files"].as_array().unwrap();
    assert_eq!((files[0]["format"].as_str(), files[1]["format"].as_str()), (Some("webm"), Some("lottie")));
    assert!(files.iter().all(|file| file["has_alpha"] == true), "{exported}");
    let webm = std::path::Path::new(files[0]["path"].as_str().unwrap());
    assert!(webm.ends_with("renders/Screen.webm") && webm.metadata().unwrap().len() > 0);
    assert_eq!(files[0]["notes"][0]["topic"], "safari_transparency", "{exported}");
    let lottie: Value = serde_json::from_slice(&std::fs::read(files[1]["path"].as_str().unwrap()).unwrap()).unwrap();
    let basics = (lottie["fr"].as_f64(), lottie["op"].as_f64(), lottie["w"].as_u64());
    assert_eq!(basics, (Some(10.0), Some(5.0), Some(400)));
    assert!(lottie["layers"].as_array().unwrap().len() >= 4, "{lottie}");
    assert_eq!(files[1]["frames"], 5);
    let mp4 = session.ok("composition_export", json!({ "board": board, "formats": ["mp4"] }));
    assert_eq!(mp4["files"][0]["notes"][0]["topic"], "no_transparency", "{mp4}");
    assert_eq!(mp4["files"][0]["has_alpha"], false);
}

#[test]
fn render_queue_items_render_with_their_own_format_and_a_missing_composition_is_reported() {
    let mut session = Session::new();
    let (board, _) = screen(&mut session);
    let mut entrance = entrance(board);
    entrance["ops"][0]["duration_ms"] = json!(200);
    entrance["ops"][0]["fps"] = json!(10);
    session.ok("motion_apply", entrance);
    let added = session.ok("render_queue_add", json!({ "board": board, "format": "gif", "scale": 0.25 }));
    assert!(added["compositions"][0]["frame"].as_u64().is_some(), "{added}");
    let rendered = session.ok("render_queue_render", json!({ "board": board }));
    let items = rendered["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["file"]["format"], "gif", "{rendered}");
    assert!(session.root().join("renders/Screen.gif").exists());
    session.ok("composition_delete", json!({ "board": board, "composition": "@screen" }));
    let rendered = session.ok("render_queue_render", json!({ "board": board }));
    assert!(rendered["items"][0]["error"].as_str().unwrap().contains("missing"), "{rendered}");
    session.ok("render_queue_remove", json!({ "board": board, "ids": [1] }));
    assert!(session.fail("render_queue_render", json!({ "board": board })).contains("nothing to render"));
}

#[test]
fn frame_send_to_draft_puts_a_linked_preview_card_on_the_project_board() {
    let mut session = Session::new();
    let (board, names) = screen(&mut session);
    session.ok("motion_apply", entrance(board));
    let sent = session.ok("frame_send_to_draft", json!({ "board": board, "frame": "@screen" }));
    let project = sent["board"].as_u64().unwrap();
    assert_ne!(project, board, "the card goes on the Draft board, not in the design space");
    assert_eq!(sent["is_animated"], true);
    let card = session.item(project, sent["item"].as_u64().unwrap());
    let fc_core::ItemKind::FramePreview(preview) = card.kind else { panic!("not a preview: {:?}", card.kind) };
    assert_eq!((preview.board, preview.frame), (board, names["screen"].as_u64().unwrap()));
    assert_eq!(card.name, "Screen");
    let nested = session.fail("frame_send_to_draft", json!({ "board": board, "frame": "@sidebar" }));
    assert!(nested.contains("top-level"), "{nested}");
}

#[test]
fn keys_scale_and_extend_ms_slow_a_strip_down_and_hold_the_end_by_name() {
    let mut session = Session::new();
    let (board, _) = screen(&mut session);
    session.ok("motion_apply", entrance(board));
    let edit = json!({ "board": board, "ops": [
        { "op": "keys_scale", "composition": "Screen", "nodes": ["Summary/*"], "factor": 1.5 },
        { "op": "composition_update", "extend_ms": 500 }
    ]});
    let applied = session.ok("motion_apply", edit);
    let composition = &applied["compositions"][0];
    assert_eq!(composition["duration_ms"], 2_500.0);
    let spans: Vec<(f64, f64)> = composition["layers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|layer| (layer["start_ms"].as_f64().unwrap(), layer["end_ms"].as_f64().unwrap()))
        .collect();
    assert_eq!(spans, [(0.0, 500.0), (300.0, 1050.0), (450.0, 1200.0), (600.0, 1350.0)]);
    let one = session.ok("keys_scale", json!({ "board": board, "nodes": ["@sidebar"], "duration_ms": 1000 }));
    assert_eq!(one["compositions"][0]["layers"][0]["end_ms"], 1_000.0);
    let error = session.fail("keys_scale", json!({ "board": board, "nodes": ["@sidebar"] }));
    assert!(error.contains("factor"), "{error}");
}

#[test]
fn a_main_components_animation_plays_in_every_instance_and_follows_the_main() {
    let mut session = Session::new();
    let project = session.project();
    let space = session.ok("board_create", json!({ "parent": project, "name": "System", "kind": "Design" }));
    let board = space["boards"][0].as_u64().unwrap();
    session.ok("variables_set", json!({ "board": board, "variables": [
        { "name": "ink", "value": "#0C0A09" }, { "name": "ink-hover", "value": "#3F3B37" }] }));
    let ops = json!([
        { "op": "insert", "node": { "type": "component", "key": "button", "name": "Button", "layout": "horizontal",
          "padding": [8, 12], "fill": "$ink", "children": [{ "type": "text", "text": "Button" }] } },
        { "op": "insert", "node": { "type": "frame", "key": "bar", "name": "Bar", "y": 200, "width": 400,
          "height": 60, "layout": "horizontal", "gap": 16, "padding": 12, "fill": "#FFFFFF", "children": [
            { "type": "instance", "key": "save", "component": "@button" },
            { "type": "instance", "key": "send", "component": "@button" }] } }
    ]);
    session.ok("design_apply", json!({ "board": board, "ops": ops }));
    let hover = json!({ "board": board, "ops": [
        { "op": "composition_create", "frame": "Button", "name": "Hover", "duration_ms": 150 },
        { "op": "keys_set", "nodes": ["Button"], "property": "fill", "keys": [
            { "time_ms": 0, "value": "$ink", "easing": "ease_out" }, { "time_ms": 150, "value": "$ink-hover" }] },
        { "op": "keys_set", "nodes": ["Button"], "property": "scale", "keys": [
            { "time_ms": 0, "value": 1, "easing": "ease_out" }, { "time_ms": 150, "value": 1.03 }] },
        { "op": "composition_create", "frame": "Bar", "duration_ms": 600 },
        { "op": "layer_timing_update", "nodes": ["@send"], "shift_ms": 300 }
    ]});
    let applied = session.ok("motion_apply", hover);
    let bar = &applied["compositions"][1];
    assert_eq!(bar["key_count"], 0, "no key is copied onto the instances");
    let plays: Vec<(f64, f64)> = bar["instances"]
        .as_array()
        .unwrap()
        .iter()
        .map(|play| (play["start_ms"].as_f64().unwrap(), play["end_ms"].as_f64().unwrap()))
        .collect();
    assert_eq!(plays, [(0.0, 150.0), (300.0, 450.0)]);
    assert_eq!(applied["compositions"][0]["instance_count"], 2);

    let longer = json!({ "board": board, "ops": [
        { "op": "keys_scale", "composition": "Button", "nodes": ["Button"], "duration_ms": 250 },
        { "op": "composition_update", "duration_ms": 250 }]});
    let applied = session.ok("motion_apply", longer);
    let instances = applied["compositions"][1]["instances"].as_array().unwrap();
    let ends: Vec<f64> = instances.iter().map(|play| play["end_ms"].as_f64().unwrap()).collect();
    assert_eq!(ends, [250.0, 550.0], "both instances follow the main");
    let render = session.ok("composition_frame_render", json!({ "board": board, "composition": "Bar",
        "time_ms": [0, 250] }));
    let frames = render["frames"].as_array().unwrap();
    assert!(!frames[1]["is_static_design"].as_bool().unwrap(), "the hover shows at 250 ms");
}

#[test]
fn a_spring_and_motion_path_set_bounce_a_node_in_along_a_curve() {
    let mut session = Session::new();
    let (board, _) = screen(&mut session);
    let flight = json!({ "board": board, "ops": [
        { "op": "composition_create", "frame": "@screen", "duration_ms": 1200 },
        { "op": "keys_set", "nodes": ["@sidebar"], "property": "x", "keys": [
            { "time_ms": 0, "value": -300, "easing": "spring_bouncy" }, { "time_ms": 900, "value": 0 }] },
        { "op": "keys_set", "nodes": ["@sidebar"], "property": "y", "keys": [
            { "time_ms": 0, "value": 200, "easing": { "spring": { "bounce": 0.5 } } },
            { "time_ms": 900, "value": 0 }] },
        { "op": "motion_path_set", "nodes": ["@sidebar"], "points": [
            { "time_ms": 0, "path_out": [0, -240] }, { "time_ms": 900, "path_in": [-160, 0] }] }
    ]});
    session.ok("motion_apply", flight);
    let timeline = session.ok("timeline_read", json!({ "board": board, "nodes": ["@sidebar"] }));
    let tracks = &timeline["compositions"][0]["layers"][0]["tracks"];
    assert_eq!(tracks[0]["keys"][0]["easing"], "spring_bouncy");
    assert_eq!(tracks[1]["keys"][0]["easing"], "spring_bouncy", "a bounce of 0.5 reads back as its name");
    assert_eq!(tracks[1]["keys"][0]["path_out"], -240.0);
    let straight = json!({ "board": board, "nodes": ["@sidebar"], "points": [{ "time_ms": 0, "path_out": null }] });
    session.ok("motion_path_set", straight);
    let error = session.fail("motion_path_set", json!({ "board": board, "nodes": ["@sidebar"],
        "points": [{ "time_ms": 450, "path_out": [10, 0] }] }));
    assert!(error.contains("no x key at 450 ms"), "{error}");
    let boing = json!({ "board": board, "nodes": ["@sidebar"], "easing": "boing" });
    let error = session.fail("keys_interpolation_set", boing);
    assert!(error.contains("spring_bouncy"), "{error}");
}

#[test]
fn composition_nest_puts_scenes_in_a_film_that_plays_them_in_order_and_undoes_as_one_step() {
    let mut session = Session::new();
    let project = session.project();
    let space = session.ok("board_create", json!({ "parent": project, "name": "Trailer", "kind": "Design" }));
    let board = space["boards"][0].as_u64().unwrap();
    let scene = |name: &str, x: f32| json!({ "op": "insert", "node": { "type": "frame", "name": name, "x": x,
        "y": 0, "width": 320, "height": 180, "fill": "#1C1917",
        "children": [{ "type": "text", "name": "Title", "text": name }] } });
    let film = json!({ "op": "insert", "node": { "type": "frame", "name": "Film", "y": 400, "width": 320,
        "height": 180 } });
    let ops = json!([scene("Intro", 0.0), scene("Outro", 400.0), film]);
    session.ok("design_apply", json!({ "board": board, "ops": ops }));
    let scenes = json!({ "board": board, "ops": [
        { "op": "composition_create", "frame": "Intro", "duration_ms": 800 },
        { "op": "animate", "nodes": ["Intro/*"], "style": "fade_in" },
        { "op": "composition_create", "frame": "Outro", "duration_ms": 600 },
        { "op": "animate", "nodes": ["Outro/*"], "style": "fade_in" },
        { "op": "composition_create", "frame": "Film" }] });
    session.ok("motion_apply", scenes);
    session.ok("history_checkpoint", json!({}));

    let nest = json!({ "board": board, "composition": "Film", "nested": ["Intro", "Outro"] });
    session.ok("composition_nest", nest);
    let chain = json!({ "board": board, "ops": [
        { "op": "layers_sequence", "composition": "Film", "nodes": ["Intro", "Outro"] },
        { "op": "composition_update", "fit_to_content": true }] });
    let applied = session.ok("motion_apply", chain);
    let film = applied["compositions"].as_array().unwrap().iter().find(|view| view["name"] == "Film").unwrap();
    assert_eq!(film["duration_ms"], 1400.0, "fitted to 800 + 600 ms: {applied}");
    let timeline = session.ok("timeline_read", json!({ "board": board, "composition": "Film" }));
    let instances = timeline["compositions"][0]["instances"].as_array().unwrap();
    let bars: Vec<(String, f64, f64)> = instances
        .iter()
        .map(|play| (play["path"].as_str().unwrap().to_owned(), play["in_ms"].as_f64().unwrap(),
            play["out_ms"].as_f64().unwrap()))
        .collect();
    assert_eq!(bars, vec![("Film/Intro".to_owned(), 0.0, 800.0), ("Film/Outro".to_owned(), 800.0, 1400.0)]);
    let error = session.fail("composition_nest", json!({ "board": board, "composition": "Intro",
        "nested": ["Film"] }));
    assert!(error.contains("holds composition"), "{error}");

    session.ok("history_checkpoint", json!({}));
    let before = session.ok("design_read", json!({ "board": board, "path": "Film" })).to_string();
    assert!(before.contains("instance"), "{before}");
    session.ok("history_undo", json!({ "board": board }));
    let read = session.ok("design_read", json!({ "board": board, "path": "Film" }));
    let text = read.to_string();
    assert!(!text.contains("instance"), "one undo takes the nest and the chain out again: {text}");
}

/// A design space with a 240 × 64 button: an icon square and a label in a centred row.
fn button(session: &mut Session) -> u64 {
    let project = session.project();
    let space = session.ok("board_create", json!({ "parent": project, "name": "Buttons", "kind": "Design" }));
    let board = space["boards"][0].as_u64().unwrap();
    let ops = json!([{ "op": "insert", "node": { "type": "frame", "name": "Button", "width": 240, "height": 64,
        "fill": "#2563EB", "layout": "horizontal", "align": "center", "justify": "center", "gap": 10, "children": [
            { "type": "rect", "name": "Icon", "width": 24, "height": 24, "fill": "#FFFFFF" },
            { "type": "text", "name": "Label", "text": "Trick or treat", "color": "#FFFFFF" }] } }]);
    session.ok("design_apply", json!({ "board": board, "ops": ops }));
    session.ok("history_checkpoint", json!({}));
    board
}

#[test]
fn a_frame_gets_named_compositions_that_render_and_list_on_their_own() {
    let mut session = Session::new();
    let board = button(&mut session);
    let ops = json!({ "board": board, "ops": [
        { "op": "composition_create", "frame": "Button", "name": "Intro", "duration_ms": 600 },
        { "op": "animate", "nodes": ["Button/*"], "style": "fade_in" },
        { "op": "composition_create", "frame": "Button", "name": "Hover", "duration_ms": 200 },
        { "op": "keys_set", "nodes": ["Button/Label"], "property": "scale", "keys": [
            { "time_ms": 0, "value": 1 }, { "time_ms": 200, "value": 1.1 }] }] });
    session.ok("motion_apply", ops);
    session.ok("composition_duplicate", json!({ "board": board, "composition": "Intro", "name": "Outro" }));
    session.ok("composition_update", json!({ "board": board, "composition": "Hover", "is_default": true }));
    let list = session.ok("composition_list", json!({ "board": board }));
    let rows: Vec<(String, bool, f64)> = list["compositions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|view| (view["name"].as_str().unwrap().to_owned(), view["is_default"] == true,
            view["duration_ms"].as_f64().unwrap()))
        .collect();
    let expected = [("Hover", true, 200.0), ("Intro", false, 600.0), ("Outro", false, 600.0)];
    let expected: Vec<(String, bool, f64)> =
        expected.iter().map(|(name, is_default, ms)| ((*name).to_owned(), *is_default, *ms)).collect();
    assert_eq!(rows, expected);
    let rendered = session.ok("composition_frame_render", json!({ "board": board, "composition": "Button/Intro",
        "time_ms": [0, 600] }));
    assert_eq!(rendered["name"], "Intro");
    assert_eq!(rendered["frames"][0]["is_static_design"], false, "the Intro starts faded out");
    let default = session.ok("composition_frame_render", json!({ "board": board, "composition": "Button",
        "time_ms": 0 }));
    assert_eq!(default["name"], "Hover", "a frame names its default");
    let both = session.ok("composition_frame_render", json!({ "board": board,
        "compositions": ["Button/Intro", "Hover"] }));
    let renders = both["renders"].as_array().unwrap();
    let instants: Vec<(String, Vec<f64>)> = renders
        .iter()
        .map(|render| (render["name"].as_str().unwrap().to_owned(),
            render["frames"].as_array().unwrap().iter().map(|frame| frame["time_ms"].as_f64().unwrap()).collect()))
        .collect();
    assert_eq!(instants, vec![("Intro".to_owned(), vec![0.0, 300.0, 600.0]), ("Hover".to_owned(),
        vec![0.0, 100.0, 200.0])], "each at its own start, middle and end");
    let too_many = session.fail("composition_frame_render", json!({ "board": board,
        "compositions": ["Intro", "Hover", "Outro"], "time_ms": [0, 1, 2, 3, 4] }));
    assert!(too_many.contains("1 to 12"), "{too_many}");
}

#[test]
fn a_deleted_composition_goes_to_the_trash_and_trash_restore_brings_it_and_its_queue_item_back() {
    let mut session = Session::new();
    let board = button(&mut session);
    let ops = json!({ "board": board, "ops": [
        { "op": "composition_create", "frame": "Button", "name": "Intro", "duration_ms": 200, "fps": 10 },
        { "op": "composition_create", "frame": "Button", "name": "Hover", "duration_ms": 200, "fps": 10 },
        { "op": "keys_set", "nodes": ["Button/Label"], "property": "scale", "keys": [
            { "time_ms": 0, "value": 1 }, { "time_ms": 200, "value": 1.1 }] }] });
    session.ok("motion_apply", ops);
    let before = session.ok("composition_list", json!({ "board": board }));
    session.ok("render_queue_add", json!({ "board": board, "composition": "Hover", "format": "gif", "scale": 0.25 }));
    session.ok("composition_delete", json!({ "board": board, "composition": "Hover" }));
    let rendered = session.ok("render_queue_render", json!({ "board": board }));
    assert!(rendered["items"][0]["error"].as_str().unwrap().contains("missing"), "{rendered}");

    let rows = session.ok("trash_list", json!({}))["result"].clone();
    assert_eq!(rows[0]["kind"], "composition", "{rows}");
    assert_eq!(rows[0]["label"], "Composition “Hover” of “Button”");
    session.ok("trash_restore", json!({ "entries": [rows[0]["entry"]] }));
    assert_eq!(session.ok("composition_list", json!({ "board": board })), before, "back with its id, keys and place");
    let rendered = session.ok("render_queue_render", json!({ "board": board }));
    assert_eq!(rendered["items"][0]["file"]["format"], "gif", "the queue item works again: {rendered}");
}

#[test]
fn layers_precompose_moves_the_label_and_icon_into_a_scene_every_composition_plays() {
    let mut session = Session::new();
    let board = button(&mut session);
    let ops = json!({ "board": board, "ops": [
        { "op": "composition_create", "frame": "Button", "name": "Intro", "duration_ms": 600 },
        { "op": "animate", "nodes": ["Button/*"], "style": ["fade_in", "slide_in"], "stagger_ms": 100 },
        { "op": "composition_create", "frame": "Button", "name": "Outro", "duration_ms": 400 },
        { "op": "animate", "nodes": ["Button/*"], "style": "fade_out" }] });
    session.ok("motion_apply", ops);
    session.ok("history_checkpoint", json!({}));
    let precomposed = session.ok("layers_precompose", json!({ "board": board, "composition": "Button",
        "nodes": ["Button/Icon", "Button/Label"], "name": "Content" }));
    let names: Vec<String> = precomposed["compositions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|view| format!("{}:{}", view["frame"], view["name"].as_str().unwrap()))
        .collect();
    assert_eq!(names.len(), 4, "Button's Intro and Outro, Content's Intro and Outro: {names:?}");
    let ambiguous = session.fail("timeline_read", json!({ "board": board, "composition": "Intro" }));
    assert!(ambiguous.contains("Button/Intro, Content/Intro"), "{ambiguous}");
    let outro = session.ok("timeline_read", json!({ "board": board, "composition": "Button/Outro" }));
    let instances = outro["compositions"][0]["instances"].as_array().unwrap();
    assert_eq!((instances[0]["path"].clone(), instances[0]["animation"].clone()), (json!("Button/Content"),
        json!("Outro")));
    session.ok("history_checkpoint", json!({}));
    session.ok("history_undo", json!({ "board": board }));
    let list = session.ok("composition_list", json!({ "board": board }));
    assert_eq!(list["compositions"].as_array().unwrap().len(), 2, "one undo takes the precompose out");
}

#[test]
fn markers_by_name_set_the_work_area_and_a_queue_item_renders_only_between_them() {
    let mut session = Session::new();
    let (board, _) = screen(&mut session);
    let mut entrance = entrance(board);
    entrance["ops"][0]["duration_ms"] = json!(1000);
    entrance["ops"][0]["fps"] = json!(10);
    session.ok("motion_apply", entrance);
    let added = session.ok("marker_add", json!({ "board": board, "name": "Intro end", "time_ms": 300 }));
    assert_eq!(added["compositions"][0]["markers"][0]["name"], "Intro end", "{added}");
    session.ok("marker_add", json!({ "board": board, "name": "Loop end", "time_ms": 800, "color": "purple" }));
    session.ok("marker_update", json!({ "board": board, "marker": "Loop end", "note": "back to the intro end" }));
    let between = json!({ "board": board, "from_marker": "Intro end", "to_marker": "Loop end" });
    let set = session.ok("work_area_set", between);
    assert_eq!(set["compositions"][0]["work_area"], json!({ "start_ms": 300.0, "end_ms": 800.0 }));
    let range = json!({ "from_marker": "Intro end", "to_marker": "Loop end" });
    session.ok("render_queue_add", json!({ "board": board, "format": "png_sequence", "scale": 0.25, "range": range }));
    session.ok("render_queue_add", json!({ "board": board, "format": "lottie" }));
    session.ok("render_queue_update", json!({ "board": board, "id": 2, "range": "work_area" }));

    let timeline = session.ok("timeline_read", json!({ "board": board, "include_keys": false }));
    let queue = timeline["render_queue"].as_array().unwrap();
    assert_eq!(queue[0]["range"], json!({ "markers": { "from": 1, "to": 2 } }), "{timeline}");
    assert_eq!(queue[0]["range_label"], "Between markers Intro end → Loop end");
    assert_eq!((queue[1]["range"].as_str(), queue[1]["frames"].as_u64()), (Some("work_area"), Some(5)));
    assert_eq!(timeline["compositions"][0]["markers"][1]["note"], "back to the intro end");

    let rendered = session.ok("render_queue_render", json!({ "board": board }));
    let items = rendered["items"].as_array().unwrap();
    assert_eq!((items[0]["start_ms"].as_f64(), items[0]["end_ms"].as_f64()), (Some(300.0), Some(800.0)));
    assert_eq!(items[0]["file"]["frames"], 5, "0.5 s at 10 fps: {rendered}");
    assert!(session.root().join("renders/Screen-png/frame-00005.png").exists());
    assert!(!session.root().join("renders/Screen-png/frame-00006.png").exists());
    let lottie_path = items[1]["file"]["path"].as_str().unwrap();
    let lottie: Value = serde_json::from_slice(&std::fs::read(lottie_path).unwrap()).unwrap();
    assert_eq!((lottie["ip"].as_f64(), lottie["op"].as_f64()), (Some(0.0), Some(5.0)));
    assert_eq!(lottie["markers"][0]["cm"], "Intro end");

    let exported = session.ok("composition_export", json!({ "board": board, "formats": ["gif"], "scale": 0.25,
        "range": { "start_ms": 0, "end_ms": 300 } }));
    assert_eq!(exported["files"][0]["frames"], 3, "{exported}");
    session.ok("marker_delete", json!({ "board": board, "markers": ["Loop end"] }));
    let rendered = session.ok("render_queue_render", json!({ "board": board, "ids": [1] }));
    assert!(rendered["items"][0]["error"].as_str().unwrap().contains("marker 2"), "{rendered}");
    session.ok("work_area_set", json!({ "board": board, "clear": true }));
    let refused = session.fail("composition_export", json!({ "board": board, "range": "work_area" }));
    assert!(refused.contains("no work area"), "{refused}");
}

#[test]
fn markers_work_area_and_render_ranges_address_a_frames_second_composition_by_name() {
    let mut session = Session::new();
    let board = button(&mut session);
    let ops = json!({ "board": board, "ops": [
        { "op": "composition_create", "frame": "Button", "name": "Intro", "duration_ms": 600, "fps": 10 },
        { "op": "animate", "nodes": ["Button/*"], "style": "fade_in" },
        { "op": "composition_create", "frame": "Button", "name": "Hover", "duration_ms": 1000, "fps": 10 },
        { "op": "keys_set", "nodes": ["Button/Label"], "property": "scale", "keys": [
            { "time_ms": 0, "value": 1 }, { "time_ms": 1000, "value": 1.1 }] }] });
    session.ok("motion_apply", ops);
    session.ok("marker_add", json!({ "board": board, "composition": "Button/Hover", "name": "Peak", "time_ms": 200 }));
    session.ok("marker_add", json!({ "board": board, "composition": "Hover", "name": "Settle", "time_ms": 700 }));
    let between = json!({ "board": board, "composition": "Hover", "from_marker": "Peak", "to_marker": "Settle" });
    session.ok("work_area_set", between);
    session.ok("render_queue_add", json!({ "board": board, "composition": "Hover", "format": "png_sequence",
        "scale": 0.25, "range": "work_area", "id": 7 }));
    let queued = 7;

    let read = session.ok("timeline_read", json!({ "board": board, "composition": "Button/Hover", "include_keys": false }));
    let hover = &read["compositions"][0];
    assert_eq!((hover["name"].as_str(), hover["markers"].as_array().map(Vec::len)), (Some("Hover"), Some(2)), "{read}");
    assert_eq!(hover["work_area"], json!({ "start_ms": 200.0, "end_ms": 700.0 }));
    let intro = session.ok("timeline_read", json!({ "board": board, "composition": "Intro", "include_keys": false }));
    assert!(intro["compositions"][0].get("markers").is_none_or(|markers| markers.as_array().unwrap().is_empty()));
    let row = &read["render_queue"][0];
    assert_eq!((row["composition"].as_u64(), row["frames"].as_u64()), (hover["id"].as_u64(), Some(5)), "{read}");

    let rendered = session.ok("render_queue_render", json!({ "board": board, "ids": [queued] }));
    let item = &rendered["items"][0];
    assert_eq!((item["start_ms"].as_f64(), item["end_ms"].as_f64()), (Some(200.0), Some(700.0)), "{rendered}");
    assert_eq!(item["file"]["frames"], 5, "0.5 s of Hover at 10 fps: {rendered}");
    let update = json!({ "board": board, "id": queued, "range": { "from_marker": "Settle", "to_marker": "Peak" } });
    let updated = session.ok("render_queue_update", update);
    let row = &updated["render_queue"][0];
    assert_eq!(row["range_label"], "Between markers Settle → Peak", "Hover's markers, found by name: {updated}");
    assert_eq!((row["start_ms"].as_f64(), row["end_ms"].as_f64()), (Some(200.0), Some(700.0)));

    let exported = session.ok("composition_export", json!({ "board": board, "composition": "Hover",
        "formats": ["gif"], "scale": 0.25, "range": { "from_marker": "Peak", "to_marker": "Settle" } }));
    assert_eq!((exported["name"].as_str(), exported["composition"].as_u64()), (Some("Hover"), hover["id"].as_u64()));
    assert_eq!(exported["files"][0]["frames"], 5, "{exported}");
    assert!(exported["files"][0]["path"].as_str().unwrap().ends_with("Hover.gif"), "{exported}");
    let refused = session.fail("composition_export", json!({ "board": board, "composition": "Intro",
        "range": "work_area" }));
    assert!(refused.contains("no work area"), "Intro has none of its own: {refused}");
}

#[test]
fn variant_transition_keys_a_set_from_its_variants_and_says_what_it_could_not_animate() {
    let mut session = Session::new();
    let project = session.project();
    let space = session.ok("board_create", json!({ "parent": project, "name": "System", "kind": "Design" }));
    let board = space["boards"][0].as_u64().unwrap();
    session.ok("variables_set", json!({ "board": board, "variables": [
        { "name": "ink", "value": "#0C0A09" }, { "name": "ink-hover", "value": "#3F3B37" }] }));
    let button = |state: &str, fill: &str, color: &str| json!({ "type": "component", "variant": { "state": state },
        "layout": "horizontal", "padding": [8, 12], "fill": fill,
        "children": [{ "type": "text", "key": "label", "text": "Save", "color": color }] });
    let ops = json!([{ "op": "insert", "node": { "type": "component_set", "name": "Button", "children": [
        button("default", "$ink", "#FFFFFF"), button("hover", "$ink-hover", "#FFFF00")] } }]);
    session.ok("design_apply", json!({ "board": board, "ops": ops }));
    let applied = session.ok("variant_transition", json!({ "board": board, "component": "Button",
        "from": { "state": "default" }, "steps": [{ "to": { "state": "hover" }, "duration_ms": 150 }] }));
    let composition = &applied["compositions"][0];
    let made = (composition["name"].clone(), composition["duration_ms"].clone());
    assert_eq!(made, (json!("default → hover"), json!(150.0)));
    let notes = applied["notes"].as_array().unwrap();
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].as_str().unwrap().contains("text colour differs"), "{notes:?}");
    let timeline = session.ok("timeline_read", json!({ "board": board, "properties": ["fill"] }));
    let keys = &timeline["compositions"][0]["layers"][0]["tracks"][0]["keys"];
    assert_eq!(keys, &json!([{ "time_ms": 0.0, "value": "$ink", "easing": "ease_out" },
        { "time_ms": 150.0, "value": "$ink-hover" }]));
    let error = session.fail("variant_transition", json!({ "board": board, "component": "Button",
        "from": { "state": "default" }, "steps": [{ "to": { "state": "pressed" } }] }));
    assert!(error.contains("its variants are: state=default; state=hover"), "{error}");
}

#[test]
fn changing_a_duration_and_an_easing_variable_changes_every_animation_bound_to_them() {
    let (mut session, board) = {
        let mut session = Session::new();
        let (board, _) = screen(&mut session);
        (session, board)
    };
    session.ok("variables_set", json!({ "board": board, "variables": [
        { "name": "fast", "kind": "duration", "value": 150 },
        { "name": "smooth", "kind": "easing", "value": "cubic-bezier(0.2, 0, 0, 1)" }] }));
    session.ok("motion_apply", json!({ "board": board, "ops": [
        { "op": "composition_create", "frame": "Screen", "duration_ms": 2000 },
        { "op": "animate", "nodes": ["Summary/*"], "style": "fade_in", "duration_ms": "$fast", "easing": "$smooth",
          "stagger_ms": 100 }] }));
    session.ok("variables_set", json!({ "board": board, "variables": [
        { "name": "fast", "value": 200 }, { "name": "smooth", "value": "ease_in_out" }] }));
    let timeline = session.ok("timeline_read", json!({ "board": board, "nodes": ["Summary/*"] }));
    let layers = timeline["compositions"][0]["layers"].as_array().unwrap();
    let spans: Vec<(f64, f64)> = layers
        .iter()
        .map(|layer| (layer["start_ms"].as_f64().unwrap(), layer["end_ms"].as_f64().unwrap()))
        .collect();
    assert_eq!(spans, [(0.0, 200.0), (100.0, 300.0), (200.0, 400.0)]);
    let first = &layers[0]["tracks"][0]["keys"][0];
    assert_eq!((first["easing"].clone(), first["length_ms"].clone()), (json!("$smooth"), json!("$fast")));
    let wrong = json!({ "board": board, "nodes": ["Summary/*"], "length_ms": "$smooth" });
    let error = session.fail("keys_length_set", wrong);
    assert!(error.contains("not a duration"), "{error}");
}

#[test]
fn layer_update_orients_a_node_along_its_path_and_composition_pose_read_gives_its_heading() {
    let mut session = Session::new();
    let (board, names) = screen(&mut session);
    session.ok("motion_apply", json!({ "board": board, "ops": [
        { "op": "composition_create", "frame": "@screen", "duration_ms": 1000, "fps": 30 },
        { "op": "keys_set", "nodes": ["@sidebar"], "property": "x", "keys": [
            { "time_ms": 0, "value": 0 }, { "time_ms": 1000, "value": 200 }] },
        { "op": "keys_set", "nodes": ["@sidebar"], "property": "y", "keys": [
            { "time_ms": 0, "value": 0 }, { "time_ms": 1000, "value": 200 }] }] }));
    session.ok("layer_update", json!({ "board": board, "nodes": ["@sidebar"], "orient_along_path": true }));
    let read = session.ok("composition_pose_read", json!({ "board": board, "time_ms": [500] }));
    let sidebar = &read["frames"][0]["nodes"][0];
    assert_eq!(sidebar["node"], names["sidebar"]);
    assert_eq!(sidebar["rotation"], 45.0, "a diagonal path heads 45° down to the right");
    assert_eq!((sidebar["x"].clone(), sidebar["y"].clone()), (json!(150.0), json!(250.0)));
    let timeline = session.ok("timeline_read", json!({ "board": board, "include_keys": false }));
    assert_eq!(timeline["compositions"][0]["layers"][0]["orient_along_path"], true);
}

#[test]
fn layer_update_mattes_and_parents_nodes_and_refuses_a_loop() {
    let mut session = Session::new();
    let (board, names) = screen(&mut session);
    session.ok("composition_create", json!({ "board": board, "frame": "@screen" }));
    session.ok("layer_update", json!({ "board": board, "nodes": ["Summary/Two"], "matte": {
        "source": "Summary/One", "mode": "luma" }, "parent": "@sidebar" }));
    let timeline = session.ok("timeline_read", json!({ "board": board, "nodes": ["Summary/Two"] }));
    let layer = &timeline["compositions"][0]["layers"][0];
    assert_eq!(layer["matte"]["source"]["path"], "Screen/Summary/One");
    assert_eq!(layer["matte"]["mode"], "luma");
    assert_eq!(layer["parent"]["node"], names["sidebar"]);
    let error = session.fail("layer_update", json!({ "board": board, "nodes": ["@sidebar"], "parent": "Summary/Two" }));
    assert!(error.contains("loop"), "{error}");
    let error = session.fail("layer_update", json!({ "board": board, "nodes": ["Summary/One"], "matte": {
        "source": "Summary/Two" } }));
    assert!(error.contains("loop"), "{error}");
    let render = session.ok("composition_frame_render", json!({ "board": board, "time_ms": 0 }));
    assert_eq!(render["frames"][0]["is_static_design"], false, "a matte changes how the design looks");
}

/// The screen as a 600 ms composition at 10 fps (6 frames).
fn short_screen(session: &mut Session) -> u64 {
    let (board, _) = screen(session);
    let mut entrance = entrance(board);
    entrance["ops"][0]["duration_ms"] = json!(600);
    entrance["ops"][0]["fps"] = json!(10);
    session.ok("motion_apply", entrance);
    board
}

/// What `render_queue_render` answered for item `id`.
fn item_of(rendered: &Value, id: u64) -> &Value {
    rendered["items"].as_array().unwrap().iter().find(|item| item["id"] == id).unwrap()
}

#[test]
fn one_queue_item_writes_an_mp4_and_a_gif_in_its_own_folder_at_its_own_size_and_fps() {
    let mut session = Session::new();
    let board = short_screen(&mut session);
    session.ok("render_queue_add", json!({ "board": board, "format": "mp4", "extra_formats": ["gif"],
        "folder": "renders/ads", "name": "{composition}-{size}-{fps}fps", "fps": 5, "quality": "draft",
        "fixed_size": { "width": 64, "height": 64, "mode": "crop" }, "overwrite": "replace" }));
    let rendered = session.ok("render_queue_render", json!({ "board": board }));
    let item = item_of(&rendered, 1);
    assert_eq!(item["state"], "done", "{rendered}");
    let files = item["files"].as_array().unwrap();
    assert_eq!(files.len(), 2, "{rendered}");
    let dir = session.root().join("renders/ads");
    assert!(dir.join("Screen-64x64-5fps.mp4").metadata().unwrap().len() > 0, "{rendered}");
    assert!(dir.join("Screen-64x64-5fps.gif").metadata().unwrap().len() > 0, "{rendered}");
    assert_eq!((files[0]["format"].as_str(), files[1]["format"].as_str()), (Some("mp4"), Some("gif")));
    assert_eq!((files[0]["width"].as_u64(), files[0]["height"].as_u64()), (Some(64), Some(64)));
    assert_eq!(files[0]["frames"], 3, "0.6 s at the item's 5 fps: {rendered}");
    assert_eq!(item["file"]["format"], "mp4", "`file` is still the first module's");
}

#[test]
fn the_overwrite_rule_asks_keeps_both_skips_or_replaces_when_a_file_exists() {
    let mut session = Session::new();
    let board = short_screen(&mut session);
    session.ok("render_queue_add", json!({ "board": board, "format": "gif", "scale": 0.25 }));
    let first = session.ok("render_queue_render", json!({ "board": board }));
    assert_eq!(item_of(&first, 1)["state"], "done", "{first}");

    let asked = session.ok("render_queue_render", json!({ "board": board }));
    let item = item_of(&asked, 1);
    assert_eq!(item["state"], "needs_decision", "{asked}");
    assert!(item["existing"][0].as_str().unwrap().ends_with("Screen.gif"), "{asked}");

    let renamed = session.ok("render_queue_render", json!({ "board": board, "on_exists": "rename" }));
    assert_eq!(item_of(&renamed, 1)["state"], "done", "{renamed}");
    assert!(session.root().join("renders/Screen-2.gif").exists(), "the first file stays");
    let skipped = session.ok("render_queue_render", json!({ "board": board, "on_exists": "skip" }));
    assert_eq!(item_of(&skipped, 1)["state"], "skipped", "{skipped}");
    let replaced = session.ok("render_queue_render", json!({ "board": board, "on_exists": "replace" }));
    assert_eq!(item_of(&replaced, 1)["state"], "done", "{replaced}");
    session.ok("render_queue_update", json!({ "board": board, "id": 1, "overwrite": "replace" }));
    let own_rule = session.ok("render_queue_render", json!({ "board": board }));
    assert_eq!(item_of(&own_rule, 1)["state"], "done", "the item's own rule applies without on_exists");
}

#[test]
fn render_queue_render_skips_unchecked_items_unless_they_are_named() {
    let mut session = Session::new();
    let board = short_screen(&mut session);
    session.ok("render_queue_add", json!({ "board": board, "format": "gif", "scale": 0.25, "name": "kept" }));
    session.ok("render_queue_add", json!({ "board": board, "format": "gif", "scale": 0.25, "name": "off",
        "enabled": false }));
    let rendered = session.ok("render_queue_render", json!({ "board": board }));
    assert_eq!(rendered["items"].as_array().unwrap().len(), 1, "{rendered}");
    assert!(session.root().join("renders/kept.gif").exists() && !session.root().join("renders/off.gif").exists());
    let named = session.ok("render_queue_render", json!({ "board": board, "ids": [2] }));
    assert_eq!(item_of(&named, 2)["state"], "done", "a named item renders even when unchecked");
    session.ok("render_queue_update", json!({ "board": board, "id": 1, "enabled": false }));
    let nothing = session.fail("render_queue_render", json!({ "board": board, "ids": null }));
    assert!(nothing.contains("unchecked"), "{nothing}");
}

#[test]
fn queue_items_are_reordered_and_duplicated_through_their_tools() {
    let mut session = Session::new();
    let board = short_screen(&mut session);
    for name in ["a", "b", "c"] {
        session.ok("render_queue_add", json!({ "board": board, "format": "gif", "name": name }));
    }
    session.ok("render_queue_move", json!({ "board": board, "id": 3, "before": 1 }));
    session.ok("render_queue_duplicate", json!({ "board": board, "ids": [3] }));
    let read = session.ok("timeline_read", json!({ "board": board, "include_keys": false }));
    let order: Vec<u64> = read["render_queue"].as_array().unwrap().iter().map(|row| row["id"].as_u64().unwrap()).collect();
    assert_eq!(order, [3, 4, 1, 2], "{read}");
    assert_eq!(read["render_queue"][1]["name"], "c", "the copy has the same settings");
}

#[test]
fn a_long_render_runs_in_the_background_and_can_pause_and_stop() {
    let mut session = Session::new();
    let board = short_screen(&mut session);
    session.ok("composition_update", json!({ "board": board, "duration_ms": 30_000, "fps": 30 }));
    session.ok("render_queue_add", json!({ "board": board, "format": "png_sequence", "scale": 0.5 }));
    let started = session.ok("render_queue_render", json!({ "board": board, "wait_seconds": 0 }));
    assert_eq!(started["running"], true, "{started}");
    let second = session.fail("render_queue_render", json!({ "board": board, "wait_seconds": 0 }));
    assert!(second.contains("already running"), "{second}");

    let paused = session.ok("render_queue_pause", json!({}));
    assert_eq!(paused["paused"], true, "{paused}");
    std::thread::sleep(std::time::Duration::from_millis(1_500));
    let held = session.ok("render_queue_status", json!({}))["items"][0]["frames_done"].as_u64().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(500));
    let still = session.ok("render_queue_status", json!({}));
    assert_eq!(still["items"][0]["frames_done"].as_u64(), Some(held), "a paused render draws no frame: {still}");
    assert_eq!(still["items"][0]["state"], "rendering");
    session.ok("render_queue_pause", json!({ "paused": false }));

    let stopped = session.ok("render_queue_stop", json!({}));
    assert_eq!((stopped["running"].clone(), stopped["items"][0]["state"].clone()), (json!(false), json!("stopped")));
    assert!(!session.root().join("renders/Screen-png").exists(), "a stopped render leaves no files");
    let again = session.ok("render_queue_status", json!({}));
    assert_eq!(again["items"][0]["state"], "stopped");
}

#[test]
fn motion_blur_is_set_by_layer_update_and_composition_update_and_timeline_read_shows_it() {
    let mut session = Session::new();
    let (board, names) = screen(&mut session);
    session.ok("motion_apply", json!({ "board": board, "ops": [
        { "op": "composition_create", "frame": "@screen", "duration_ms": 1000, "fps": 30 },
        { "op": "keys_set", "nodes": ["@sidebar"], "property": "x", "keys": [
            { "time_ms": 0, "value": 0 }, { "time_ms": 1000, "value": 200 }] }] }));
    session.ok("layer_update", json!({ "board": board, "nodes": ["@sidebar"], "has_motion_blur": true }));
    session.ok("composition_update", json!({ "board": board, "has_motion_blur": true, "shutter_angle": 270,
        "shutter_phase": -135, "blur_samples": 12 }));
    let timeline = session.ok("timeline_read", json!({ "board": board, "include_keys": false }));
    let composition = &timeline["compositions"][0];
    assert_eq!(composition["motion_blur"], json!({
        "is_on": true, "shutter_angle": 270.0, "shutter_phase": -135.0, "samples": 12 }));
    let sidebar = composition["layers"].as_array().unwrap().iter()
        .find(|layer| layer["node"] == names["sidebar"]).unwrap();
    assert_eq!(sidebar["has_motion_blur"], true);
    let refused = session.fail("composition_update", json!({ "board": board, "blur_samples": 100 }));
    assert!(refused.contains("samples"), "{refused}");
    let refused = session.fail("composition_update", json!({ "board": board, "shutter_angle": 1000 }));
    assert!(refused.contains("shutter angle"), "{refused}");
}

#[test]
fn the_motion_blur_fields_are_in_the_tools_schemas_and_a_queue_item_can_override_the_switch() {
    let mut session = Session::new();
    let (board, _) = screen(&mut session);
    let listed = session.rpc("tools/list", json!({}));
    let tools = listed["result"]["tools"].as_array().unwrap().clone();
    let schema_of = |name: &str| {
        tools.iter().find(|tool| tool["name"] == name).unwrap_or_else(|| panic!("no tool {name}"))["inputSchema"]
            .to_string()
    };
    assert!(schema_of("layer_update").contains("has_motion_blur"), "layer_update lacks has_motion_blur");
    for field in ["has_motion_blur", "shutter_angle", "shutter_phase", "blur_samples"] {
        assert!(schema_of("composition_update").contains(field), "composition_update lacks {field}");
    }
    assert!(schema_of("render_queue_update").contains("has_motion_blur"));
    session.ok("motion_apply", json!({ "board": board, "ops": [
        { "op": "composition_create", "frame": "@screen", "duration_ms": 1000, "fps": 30 },
        { "op": "render_queue_add" }] }));
    session.ok("render_queue_update", json!({ "board": board, "id": 1, "has_motion_blur": false }));
    let timeline = session.ok("timeline_read", json!({ "board": board, "include_keys": false }));
    assert_eq!(timeline["render_queue"][0]["has_motion_blur"], false);
}

#[test]
fn composition_frame_render_draws_motion_blur_when_the_switches_are_on() {
    let mut session = Session::new();
    let (board, _) = screen(&mut session);
    session.ok("motion_apply", entrance(board));
    let render = |session: &mut Session| {
        let reply = session.rpc("tools/call", json!({ "name": "composition_frame_render", "arguments": {
            "board": board, "time_ms": [150] } }));
        assert_eq!(reply["result"]["isError"], false, "{reply}");
        let content = reply["result"]["content"].as_array().unwrap();
        content.iter().find(|block| block["type"] == "image").unwrap()["data"].clone()
    };
    let sharp = render(&mut session);
    session.ok("layer_update", json!({ "board": board, "nodes": ["@sidebar"], "has_motion_blur": true }));
    assert_eq!(render(&mut session), sharp, "the composition's switch is still off");
    session.ok("composition_update", json!({ "board": board, "has_motion_blur": true }));
    assert_ne!(render(&mut session), sharp, "the sliding sidebar is smeared");
}

#[test]
fn keys_velocity_read_and_keys_interpolation_set_speak_speed_and_influence_and_css() {
    let mut session = Session::new();
    let (board, _) = screen(&mut session);
    session.ok("composition_create", json!({ "board": board, "frame": "@screen", "duration_ms": 2500 }));
    session.ok("keys_set", json!({ "board": board, "nodes": ["@sidebar"], "property": "x", "keys": [
        { "time_ms": 0, "value": 0, "easing": "linear" }, { "time_ms": 1000, "value": 300, "easing": "linear" },
        { "time_ms": 2000, "value": 100 }] }));
    let read = session.ok("keys_velocity_read", json!({ "board": board, "nodes": ["@sidebar"], "property": "x" }));
    let keys = read["keys"].as_array().unwrap();
    assert_eq!(keys.len(), 3);
    assert_eq!(keys[0]["velocity_in"], Value::Null, "a first key has no in side");
    assert_eq!(keys[0]["velocity_out"]["speed"].as_f64().map(|speed| speed.round()), Some(300.0));
    assert_eq!(keys[0]["css_to_next"], "cubic-bezier(0, 0, 1, 1)");
    assert_eq!(keys[2]["css_to_next"], Value::Null);
    // Type a speed and influence on the middle key's out side, joined: its in side follows.
    session.ok("keys_interpolation_set", json!({ "board": board, "nodes": ["@sidebar"], "property": "x",
        "start_ms": 1000, "end_ms": 1000, "velocity_out": { "speed": -400, "influence": 25 }, "handles": "joined" }));
    let read = session.ok("keys_velocity_read", json!({ "board": board, "nodes": ["@sidebar"], "property": "x",
        "start_ms": 1000, "end_ms": 1000 }));
    let middle = &read["keys"][0];
    let near = |value: &Value, wanted: f64| (value.as_f64().unwrap() - wanted).abs() < 2.0;
    assert!(near(&middle["velocity_out"]["speed"], -400.0) && near(&middle["velocity_out"]["influence"], 25.0), "{middle}");
    assert!(near(&middle["velocity_in"]["speed"], -400.0), "joined: {middle}");
    assert_eq!(middle["is_broken"], false);
    let broken = session.ok("keys_interpolation_set", json!({ "board": board, "nodes": ["@sidebar"], "property": "x",
        "start_ms": 1000, "end_ms": 1000, "velocity_in": { "speed": 50, "influence": 40 }, "handles": "broken" }));
    assert!(broken["compositions"].is_array());
    let read = session.ok("keys_velocity_read", json!({ "board": board, "nodes": ["@sidebar"], "property": "x",
        "start_ms": 1000, "end_ms": 1000 }));
    assert!(near(&read["keys"][0]["velocity_in"]["speed"], 50.0) && near(&read["keys"][0]["velocity_out"]["speed"], -400.0));
    assert_eq!(read["keys"][0]["is_broken"], true);
    // A staircase, and what a bad influence says.
    session.ok("keys_interpolation_set", json!({ "board": board, "nodes": ["@sidebar"], "property": "x",
        "start_ms": 0, "end_ms": 0, "easing": { "steps": { "count": 4 } } }));
    let read = session.ok("keys_velocity_read", json!({ "board": board, "nodes": ["@sidebar"], "property": "x",
        "start_ms": 0, "end_ms": 0 }));
    assert_eq!(read["keys"][0]["css_to_next"], "steps(4, end)");
    assert_eq!(read["keys"][0]["velocity_out"], Value::Null);
    let error = session.fail("keys_interpolation_set", json!({ "board": board, "nodes": ["@sidebar"], "property": "x",
        "start_ms": 1000, "end_ms": 1000, "velocity_out": { "speed": 1, "influence": 500 } }));
    assert!(error.contains("influence"), "{error}");
}

#[test]
fn layer_update_separates_position_and_timeline_read_shows_it_while_the_keys_stay() {
    let mut session = Session::new();
    let (board, names) = screen(&mut session);
    session.ok("motion_apply", json!({ "board": board, "ops": [
        { "op": "composition_create", "frame": "@screen", "duration_ms": 1000, "fps": 30 },
        { "op": "keys_set", "nodes": ["@sidebar"], "property": "x", "keys": [
            { "time_ms": 0, "value": 0 }, { "time_ms": 1000, "value": 200 }] },
        { "op": "keys_set", "nodes": ["@sidebar"], "property": "y", "keys": [{ "time_ms": 500, "value": 40 }] }] }));
    let read = |session: &mut Session| {
        let timeline = session.ok("timeline_read", json!({ "board": board }));
        timeline["compositions"][0]["layers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|layer| layer["node"] == names["sidebar"])
            .unwrap()
            .clone()
    };
    let unified = read(&mut session);
    assert!(unified.get("separated_dimensions").is_none(), "a layer opens unified: {unified}");
    session.ok("layer_update", json!({ "board": board, "nodes": ["@sidebar"], "separated_dimensions": ["position", "scale"] }));
    let separated = read(&mut session);
    assert_eq!(separated["separated_dimensions"], json!(["position", "scale"]));
    assert_eq!(separated["tracks"], unified["tracks"], "separating changes no key");
    let anchor = session.fail("layer_update", json!({ "board": board, "nodes": ["@sidebar"], "separated_dimensions": ["position", "anchor"] }));
    assert!(anchor.contains("anchor never separates"), "{anchor}");
    assert_eq!(read(&mut session)["separated_dimensions"], json!(["position", "scale"]), "a refused call changes nothing");
    let error = session.fail("layer_update", json!({ "board": board, "nodes": ["@sidebar"], "separated_dimensions": ["rotation"] }));
    assert!(!error.is_empty());
    session.ok("layer_update", json!({ "board": board, "nodes": ["@sidebar"], "separated_dimensions": [] }));
    assert!(read(&mut session).get("separated_dimensions").is_none());
}

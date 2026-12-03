//! Motion's view state and the shortcut sets over MCP (MO26): `playhead_set`, `shortcut_preset_save`, the Motion
//! fields of `view_set` and the new `prefs_set` fields reach a running app as typed requests, and an agent without
//! the app is told so.

use fc_mcp::Server;
use serde_json::{Value, json};

fn rpc(server: &mut Server, method: &str, params: Value) -> Value {
    let reply = server.handle(json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }));
    reply.expect("a reply")["result"].clone()
}

fn tool_properties(tool: &str) -> Value {
    let dir = tempfile::tempdir().unwrap();
    let mut server = Server::new(dir.path().join("proj"), false);
    let tools = rpc(&mut server, "tools/list", json!({}));
    let found = tools["tools"].as_array().unwrap().iter().find(|found| found["name"] == tool).cloned();
    found.unwrap_or_else(|| panic!("no tool {tool}"))["inputSchema"]["properties"].clone()
}

#[test]
fn the_schemas_list_the_motion_view_and_shortcut_set_fields() {
    let playhead = tool_properties("playhead_set");
    for field in ["time_ms", "entry", "composition"] {
        assert!(playhead.get(field).is_some(), "{field} missing from playhead_set: {playhead}");
    }
    assert!(tool_properties("shortcut_preset_save").get("name").is_some());
    let view = tool_properties("view_set");
    for field in [
        "motion_open_composition",
        "motion_close_composition",
        "motion_time_zoom_px_per_second",
        "motion_time_fit",
        "motion_focus",
    ] {
        assert!(view.get(field).is_some(), "{field} missing from view_set: {view}");
    }
    let prefs = tool_properties("prefs_set");
    for field in [
        "time_units",
        "default_composition_duration_ms",
        "default_composition_fps",
        "snaps_in_time",
        "active_shortcut_set",
        "saves_shortcut_set_as",
        "renames_shortcut_set",
        "deletes_shortcut_set",
        "custom_shortcuts",
        "shortcuts_on",
        "lists_shortcuts",
    ] {
        assert!(prefs.get(field).is_some(), "{field} missing from prefs_set");
    }
}

/// A fake app on the live socket of `root`: it answers one request with `answer` and hands the request back.
#[cfg(unix)]
fn fake_app(root: &std::path::Path, answer: Value) -> std::thread::JoinHandle<fc_core::remote::Request> {
    use fc_core::remote::{Request, Response, socket_path};
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixListener;

    let listener = UnixListener::bind(socket_path(root)).unwrap();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut line = String::new();
        BufReader::new(&stream).read_line(&mut line).unwrap();
        let request: Request = serde_json::from_str(&line).unwrap();
        writeln!(stream, "{}", serde_json::to_string(&Response::ok(answer)).unwrap()).unwrap();
        request
    })
}

/// Calls `tool` with `args` against a fake app that answers `answer`; returns what the app received and the tool's
/// result.
#[cfg(unix)]
fn call_live(tool: &str, args: Value, answer: Value) -> (fc_core::remote::Request, Value) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let app = fake_app(&root, answer);
    let mut server = Server::new(root, false);
    let result = rpc(&mut server, "tools/call", json!({ "name": tool, "arguments": args }));
    assert_eq!(result["isError"], false, "{result}");
    (app.join().unwrap(), result)
}

#[cfg(unix)]
#[test]
fn playhead_set_sends_a_time_or_a_typed_entry_to_the_running_app_and_returns_its_answer() {
    use fc_core::remote::{PlayheadSet, Request, ViewCommand};

    let state =
        json!({ "composition": 4, "time_ms": 1500.0, "frame": 90, "label": "0:00:01:30", "duration_ms": 2000.0 });
    let (received, result) = call_live("playhead_set", json!({ "time_ms": 1500.0 }), state.clone());
    let expected = PlayheadSet { time_ms: Some(1_500.0), ..Default::default() };
    assert_eq!(received, Request::View { view: ViewCommand::PlayheadSet(expected) });
    assert!(result["content"][0]["text"].as_str().unwrap().contains("0:00:01:30"), "{result}");

    let args = json!({ "entry": "-0.5s", "composition": 4 });
    let (received, _) = call_live("playhead_set", args, state);
    let expected = PlayheadSet { entry: Some("-0.5s".to_owned()), composition: Some(4), ..Default::default() };
    assert_eq!(received, Request::View { view: ViewCommand::PlayheadSet(expected) });
}

#[cfg(unix)]
#[test]
fn shortcut_preset_save_sends_save_as_to_the_running_app() {
    use fc_core::remote::{PrefsSet, Request, ViewCommand};

    let (received, _) = call_live("shortcut_preset_save", json!({ "name": "Compact" }), json!({}));
    let expected = PrefsSet { saves_shortcut_set_as: Some("Compact".to_owned()), ..Default::default() };
    assert_eq!(received, Request::View { view: ViewCommand::PrefsSet(expected) });
}

#[cfg(unix)]
#[test]
fn view_set_sends_the_motion_fields_to_the_running_app() {
    use fc_core::remote::{MotionFocus, Request, ViewCommand, ViewSet};

    let args = json!({
        "motion_open_composition": 7,
        "motion_close_composition": 3,
        "motion_time_zoom_px_per_second": 240.0,
        "motion_time_fit": true,
        "motion_focus": "timeline",
    });
    let (received, _) = call_live("view_set", args, json!({}));
    let expected = ViewSet {
        motion_open_composition: Some(7),
        motion_close_composition: Some(3),
        motion_time_zoom_px_per_second: Some(240.0),
        motion_time_fit: true,
        motion_focus: Some(MotionFocus::Timeline),
        ..Default::default()
    };
    assert_eq!(received, Request::View { view: ViewCommand::ViewSet(expected) });
}

#[cfg(unix)]
#[test]
fn prefs_set_sends_the_shortcut_set_and_motion_preferences() {
    use fc_core::motion::time_entry::TimeUnits;
    use fc_core::remote::{PrefsSet, Request, ViewCommand};

    let args = json!({
        "time_units": "frames",
        "default_composition_duration_ms": 3000.0,
        "default_composition_fps": 24.0,
        "snaps_in_time": true,
        "active_shortcut_set": "Compact",
        "renames_shortcut_set": "Daily",
        "deletes_shortcut_set": "Old",
    });
    let (received, _) = call_live("prefs_set", args, json!({}));
    let expected = PrefsSet {
        time_units: Some(TimeUnits::Frames),
        default_composition_duration_ms: Some(3_000.0),
        default_composition_fps: Some(24.0),
        snaps_in_time: Some(true),
        active_shortcut_set: Some("Compact".to_owned()),
        renames_shortcut_set: Some("Daily".to_owned()),
        deletes_shortcut_set: Some("Old".to_owned()),
        ..Default::default()
    };
    assert_eq!(received, Request::View { view: ViewCommand::PrefsSet(expected) });
}

#[test]
fn without_a_running_app_the_motion_tools_say_so_and_bad_arguments_are_tool_errors() {
    let dir = tempfile::tempdir().unwrap();
    let mut server = Server::new(dir.path().join("proj"), false);
    for (tool, args) in
        [("playhead_set", json!({ "time_ms": 100.0 })), ("shortcut_preset_save", json!({ "name": "Compact" }))]
    {
        let result = rpc(&mut server, "tools/call", json!({ "name": tool, "arguments": args }));
        assert_eq!(result["isError"], true, "{tool}: {result}");
        let text = result["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("app"), "{tool} says the app is not running: {text}");
    }
    for (tool, args) in [
        ("playhead_set", json!({ "time_ms": "soon" })),
        ("playhead_set", json!({ "composition": -1 })),
        ("shortcut_preset_save", json!({})),
        ("shortcut_preset_save", json!({ "name": 5 })),
    ] {
        let result = rpc(&mut server, "tools/call", json!({ "name": tool, "arguments": args }));
        assert_eq!(result["isError"], true, "{tool} {args}: {result}");
    }
}

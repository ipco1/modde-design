//! The canvas view over MCP (DR3): `view_set`'s fit-selection, minimap, double-click, theme and hide-interface
//! fields reach a running app, and the tool's schema shows them to the agent.

use fc_mcp::Server;
use serde_json::{Value, json};

fn rpc(server: &mut Server, method: &str, params: Value) -> Value {
    let reply = server.handle(json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }));
    reply.expect("a reply")["result"].clone()
}

#[test]
fn the_view_set_schema_lists_the_canvas_view_fields() {
    let dir = tempfile::tempdir().unwrap();
    let mut server = Server::new(dir.path().join("proj"), false);
    let tools = rpc(&mut server, "tools/list", json!({}));
    let view_set = tools["tools"].as_array().unwrap().iter().find(|tool| tool["name"] == "view_set").unwrap();
    let properties = &view_set["inputSchema"]["properties"];
    let fields = [
        "fit_selection",
        "minimap",
        "double_click_creates_note",
        "avoids_overlaps",
        "zoom",
        "center",
        "fit",
        "theme",
        "interface_hidden",
        "editing_locked",
        "comments_hidden",
    ];
    for field in fields {
        assert!(properties.get(field).is_some(), "{field} missing from {properties}");
    }
}

#[test]
fn prefs_set_exposes_the_design_view_controls_and_keyboard_layout() {
    let dir = tempfile::tempdir().unwrap();
    let mut server = Server::new(dir.path().join("proj"), false);
    let tools = rpc(&mut server, "tools/list", json!({}));
    let prefs_set = tools["tools"].as_array().unwrap().iter().find(|tool| tool["name"] == "prefs_set").unwrap();
    let properties = &prefs_set["inputSchema"]["properties"];
    for field in [
        "shows_pixel_grid",
        "shows_pixel_preview",
        "shows_design_outlines",
        "snaps_to_pixels",
        "highlights_design_layers",
        "opens_context_menu_on_ctrl_click",
        "keyboard_layout",
        "double_press_ms",
    ] {
        assert!(properties.get(field).is_some(), "{field} missing from prefs_set");
    }
}

/// A fake app on the live socket of `root`: it answers one request with `ok` and hands the request back.
#[cfg(unix)]
fn fake_app(root: &std::path::Path) -> std::thread::JoinHandle<fc_core::remote::Request> {
    use fc_core::remote::{Request, Response, socket_path};
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixListener;

    let listener = UnixListener::bind(socket_path(root)).unwrap();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut line = String::new();
        BufReader::new(&stream).read_line(&mut line).unwrap();
        let request: Request = serde_json::from_str(&line).unwrap();
        writeln!(stream, "{}", serde_json::to_string(&Response::ok(json!({}))).unwrap()).unwrap();
        request
    })
}

/// Calls `view_set` with `args` against a fake app and returns the view request the app received.
#[cfg(unix)]
fn view_set_received(args: Value) -> fc_core::remote::Request {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let app = fake_app(&root);
    let mut server = Server::new(root, false);
    let result = rpc(&mut server, "tools/call", json!({ "name": "view_set", "arguments": args }));
    assert_eq!(result["isError"], false, "{result}");
    app.join().unwrap()
}

#[cfg(unix)]
#[test]
fn view_set_sends_the_canvas_view_fields_to_the_running_app() {
    use fc_core::remote::{Request, ViewCommand, ViewSet};

    let args =
        json!({ "fit_selection": true, "minimap": false, "double_click_creates_note": false, "avoids_overlaps": false });
    let expected = ViewSet {
        fit_selection: true,
        minimap: Some(false),
        double_click_creates_note: Some(false),
        avoids_overlaps: Some(false),
        ..Default::default()
    };
    assert_eq!(view_set_received(args), Request::View { view: ViewCommand::ViewSet(expected) });
}

/// The theme toggle over MCP: `view_set` with `theme` reaches the running app as the typed mode.
#[cfg(unix)]
#[test]
fn view_set_sends_the_theme_to_the_running_app() {
    use fc_core::remote::{Request, ThemeMode, ViewCommand, ViewSet};

    let expected = ViewSet { theme: Some(ThemeMode::Dark), ..Default::default() };
    let received = view_set_received(json!({ "theme": "dark" }));
    assert_eq!(received, Request::View { view: ViewCommand::ViewSet(expected) });
}

/// Hide interface (Ctrl+\) over MCP: `view_set` with `interface_hidden` reaches the running app.
#[cfg(unix)]
#[test]
fn view_set_sends_interface_hidden_to_the_running_app() {
    use fc_core::remote::{Request, ViewCommand, ViewSet};

    let expected = ViewSet { interface_hidden: Some(true), ..Default::default() };
    let received = view_set_received(json!({ "interface_hidden": true }));
    assert_eq!(received, Request::View { view: ViewCommand::ViewSet(expected) });
}

#[cfg(unix)]
#[test]
fn prefs_set_sends_pixel_preview_without_changing_other_view_preferences() {
    use fc_core::remote::{PrefsSet, Request, ViewCommand};

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let app = fake_app(&root);
    let mut server = Server::new(root, false);
    let result = rpc(&mut server, "tools/call", json!({
        "name": "prefs_set",
        "arguments": { "shows_pixel_preview": true }
    }));
    assert_eq!(result["isError"], false, "{result}");
    let expected = PrefsSet { shows_pixel_preview: Some(true), ..Default::default() };
    assert_eq!(app.join().unwrap(), Request::View { view: ViewCommand::PrefsSet(expected) });
}

#[cfg(unix)]
#[test]
fn view_set_sends_hide_comments_to_the_running_app() {
    use fc_core::remote::{Request, ViewCommand, ViewSet};

    let expected = ViewSet { comments_hidden: Some(true), ..Default::default() };
    let received = view_set_received(json!({ "comments_hidden": true }));
    assert_eq!(received, Request::View { view: ViewCommand::ViewSet(expected) });
}

#[test]
fn a_theme_that_is_not_light_or_dark_is_a_tool_error() {
    let dir = tempfile::tempdir().unwrap();
    let mut server = Server::new(dir.path().join("proj"), false);
    let result = rpc(&mut server, "tools/call", json!({ "name": "view_set", "arguments": { "theme": "sepia" } }));
    assert_eq!(result["isError"], true, "{result}");
}

#[test]
fn link_open_refuses_bad_links_and_never_opens_a_workspace_offline() {
    let dir = tempfile::tempdir().unwrap();
    let mut server = Server::new(dir.path().join("proj"), true);
    for (url, message) in [
        ("fc://item/1/5?path=C:\\elsewhere", "Expected a Modde link (board, item, page or search)"),
        ("fc://item/1/5", fc_mcp::NOT_RUNNING),
    ] {
        let result = rpc(&mut server, "tools/call", json!({ "name": "link_open", "arguments": { "url": url } }));
        assert_eq!(result["isError"], true, "{result}");
        assert_eq!(result["content"][0]["text"], message);
    }
}

#[test]
fn document_tabs_rejects_an_unknown_operation() {
    let dir = tempfile::tempdir().unwrap();
    let mut server = Server::new(dir.path().join("proj"), true);
    let args = json!({ "name": "document_tabs", "arguments": { "op": "replace_workspace", "board": 8 } });
    let result = rpc(&mut server, "tools/call", args);
    assert_eq!(result["isError"], true, "{result}");
    assert!(result["content"][0]["text"].as_str().unwrap().contains("unknown variant"));
}

#[cfg(windows)]
#[test]
fn offline_project_create_cannot_write_while_the_editor_holds_its_lease() {
    let dir = tempfile::tempdir().unwrap();
    let writer = fc_core::project::WriterLease::acquire(dir.path()).unwrap();
    let mut server = Server::new(dir.path().to_path_buf(), true);
    let create = json!({ "name": "project_create", "arguments": { "name": "No offline writer" } });
    let denied = rpc(&mut server, "tools/call", create.clone());
    assert_eq!(denied["isError"], true, "{denied}");
    assert!(denied["content"][0]["text"].as_str().unwrap().contains("writer lease"));
    assert!(!fc_core::project::workspace_path(dir.path()).exists());
    drop(writer);
    assert_eq!(rpc(&mut server, "tools/call", create)["isError"], false);
}

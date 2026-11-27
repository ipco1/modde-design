//! The canvas view over MCP (DR3): `view_set`'s fit-selection, minimap and double-click fields reach a running
//! app, and the tool's schema shows them to the agent.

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
    for field in ["fit_selection", "minimap", "double_click_creates_note", "avoids_overlaps", "zoom", "center", "fit", "theme"] {
        assert!(properties.get(field).is_some(), "{field} missing from {properties}");
    }
}

/// A fake app on the live socket answers one request and hands it back.
#[cfg(unix)]
#[test]
fn view_set_sends_the_canvas_view_fields_to_the_running_app() {
    use fc_core::remote::{Request, Response, ViewCommand, ViewSet, socket_path};
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixListener;

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let listener = UnixListener::bind(socket_path(&root)).unwrap();
    let app = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut line = String::new();
        BufReader::new(&stream).read_line(&mut line).unwrap();
        let request: Request = serde_json::from_str(&line).unwrap();
        writeln!(stream, "{}", serde_json::to_string(&Response::ok(json!({}))).unwrap()).unwrap();
        request
    });

    let mut server = Server::new(root, false);
    let args =
        json!({ "fit_selection": true, "minimap": false, "double_click_creates_note": false, "avoids_overlaps": false });
    let result = rpc(&mut server, "tools/call", json!({ "name": "view_set", "arguments": args }));
    assert_eq!(result["isError"], false, "{result}");
    let expected = ViewSet {
        fit_selection: true,
        minimap: Some(false),
        double_click_creates_note: Some(false),
        avoids_overlaps: Some(false),
        ..Default::default()
    };
    assert_eq!(app.join().unwrap(), Request::View { view: ViewCommand::ViewSet(expected) });
}

/// The theme toggle over MCP: `view_set` with `theme` reaches the running app as the typed mode.
#[cfg(unix)]
#[test]
fn view_set_sends_the_theme_to_the_running_app() {
    use fc_core::remote::{Request, Response, ThemeMode, ViewCommand, ViewSet, socket_path};
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixListener;

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let listener = UnixListener::bind(socket_path(&root)).unwrap();
    let app = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut line = String::new();
        BufReader::new(&stream).read_line(&mut line).unwrap();
        let request: Request = serde_json::from_str(&line).unwrap();
        writeln!(stream, "{}", serde_json::to_string(&Response::ok(json!({}))).unwrap()).unwrap();
        request
    });

    let mut server = Server::new(root, false);
    let result = rpc(&mut server, "tools/call", json!({ "name": "view_set", "arguments": { "theme": "dark" } }));
    assert_eq!(result["isError"], false, "{result}");
    let expected = ViewSet { theme: Some(ThemeMode::Dark), ..Default::default() };
    assert_eq!(app.join().unwrap(), Request::View { view: ViewCommand::ViewSet(expected) });
}

#[test]
fn a_theme_that_is_not_light_or_dark_is_a_tool_error() {
    let dir = tempfile::tempdir().unwrap();
    let mut server = Server::new(dir.path().join("proj"), false);
    let result = rpc(&mut server, "tools/call", json!({ "name": "view_set", "arguments": { "theme": "sepia" } }));
    assert_eq!(result["isError"], true, "{result}");
}

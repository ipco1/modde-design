//! The app's own executable is also the MCP server (`modde-design mcp`) and the room server (`modde-design serve`),
//! and neither opens a window.

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

#[test]
fn modde_mcp_answers_initialize_over_stdio_and_exits_when_stdin_closes() {
    let project = std::env::temp_dir().join(format!("fc-mcp-mode-{}", std::process::id()));
    let mut server = Command::new(env!("CARGO_BIN_EXE_modde-design"))
        .args(["mcp", "--offline", "--project"])
        .arg(&project)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("modde starts");
    let mut stdin = server.stdin.take().expect("piped stdin");
    let initialize = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}"#;
    writeln!(stdin, "{initialize}").expect("the request is written");
    let mut stdout = BufReader::new(server.stdout.take().expect("piped stdout"));
    let mut reply = String::new();
    stdout.read_line(&mut reply).expect("a reply line");
    drop(stdin);
    let status = server.wait().expect("modde exits");
    let _ = std::fs::remove_dir_all(&project); // The folder may never have been created; nothing else uses it.

    let reply: serde_json::Value = serde_json::from_str(&reply).expect("the reply is JSON");
    assert_eq!(reply["id"], 1);
    assert_eq!(reply["result"]["protocolVersion"], "2025-06-18");
    assert!(reply["result"]["serverInfo"]["name"].is_string());
    assert!(status.success(), "modde-design mcp exits cleanly once stdin closes: {status}");
}

#[test]
fn modde_serve_runs_the_room_server_and_stops_when_stdin_closes() {
    let data = std::env::temp_dir().join(format!("fc-serve-mode-{}", std::process::id()));
    let mut server = Command::new(env!("CARGO_BIN_EXE_modde-design"))
        .args(["serve", "--bind", "127.0.0.1:0", "--exit-when-stdin-closes", "--data"])
        .arg(&data)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("modde-design starts");
    let stdin = server.stdin.take().expect("piped stdin");
    let mut stdout = BufReader::new(server.stdout.take().expect("piped stdout"));
    let mut line = String::new();
    stdout.read_line(&mut line).expect("the listening line");
    drop(stdin);
    let status = server.wait().expect("modde-design exits");
    let _ = std::fs::remove_dir_all(&data); // A throwaway folder; nothing else uses it.

    let listening: serde_json::Value = serde_json::from_str(&line).expect("the first line is JSON");
    assert_eq!(listening["event"], "listening");
    assert!(listening["port"].as_u64().is_some_and(|port| port > 0), "{line}");
    assert!(status.success(), "serve exits cleanly once stdin closes: {status}");
}

#[test]
fn modde_mcp_with_a_bad_argument_fails_without_opening_a_window() {
    let output = Command::new(env!("CARGO_BIN_EXE_modde-design"))
        .args(["mcp", "--no-such-flag"])
        .stdin(Stdio::null())
        .output()
        .expect("modde runs");
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("unknown argument"), "the error goes to stderr: {stderr}");
}

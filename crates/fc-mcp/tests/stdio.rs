//! End-to-end: spawn the real binary and talk MCP over its stdin/stdout.

use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

#[test]
fn stdio_session() {
    let dir = tempfile::tempdir().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_fc-mcp"))
        .args(["--project", dir.path().to_str().unwrap(), "--offline"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();

    let msgs = [
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "t", "version": "0" } } }),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
        json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "project_create", "arguments": { "name": "Haunted" } } }),
        json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": { "name": "board_read", "arguments": { "board": 999 } } }),
    ];
    {
        let mut stdin = child.stdin.take().unwrap();
        for m in &msgs {
            writeln!(stdin, "{m}").unwrap();
        }
    } // Closing stdin ends the session.

    let out = BufReader::new(child.stdout.take().unwrap());
    let replies: Vec<Value> = out.lines().map(|l| serde_json::from_str(&l.unwrap()).expect("stdout carries only JSON lines")).collect();
    assert!(child.wait().unwrap().success());

    // Four requests → four replies, in order; the notification got none.
    assert_eq!(replies.iter().map(|r| r["id"].clone()).collect::<Vec<_>>(), vec![json!(1), json!(2), json!(3), json!(4)]);
    assert_eq!(replies[0]["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(replies[0]["result"]["serverInfo"]["name"], "frankencanvas");
    let tools = replies[1]["result"]["tools"].as_array().unwrap();
    assert!(tools.iter().any(|t| t["name"] == "media_import"));
    let created = &replies[2]["result"];
    assert_eq!(created["isError"], false, "{created}");
    let p = created["structuredContent"]["boards"][0].as_u64().unwrap();
    assert_eq!(replies[3]["result"]["isError"], true);

    let ws = fc_core::project::load(dir.path()).unwrap().unwrap();
    assert_eq!(ws.board(p).unwrap().name, "Haunted");
}

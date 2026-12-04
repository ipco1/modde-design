//! The browser extension's native messaging host as the browser runs it (DR15.1): the real `fc-clip-host` process,
//! a pipe in each direction, the browser's own extra arguments, and a project folder that an MCP session reads back.
//! The host's rules are tested in `fc_mcp::native_host`.

mod common;

use common::Session;
use fc_mcp::native_host::{read_message, write_message};
use serde_json::{Value, json};
use std::process::{Command, Stdio};

/// Starts the host on `project` the way Chrome does, with the extension's address as an argument of its own.
fn start_host(project: &std::path::Path) -> std::process::Child {
    Command::new(env!("CARGO_BIN_EXE_fc-clip-host"))
        .args(["chrome-extension://aaaabbbbccccddddeeeeffffgggghhhh/", "--parent-window=0"])
        .arg("--project")
        .arg(project)
        .arg("--offline")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("the host starts")
}

fn ask(child: &mut std::process::Child, request: &Value) -> Value {
    let stdin = child.stdin.as_mut().unwrap();
    write_message(stdin, request.to_string().as_bytes()).unwrap();
    let stdout = child.stdout.as_mut().unwrap();
    let reply = read_message(stdout).unwrap().expect("the host answers");
    serde_json::from_slice(&reply).unwrap()
}

#[test]
fn the_host_process_lists_boards_and_puts_a_clip_in_the_tray_of_the_project() {
    let mut session = Session::new();
    let board = session.project();
    let mut host = start_host(session.root());

    let ping = ask(&mut host, &json!({ "op": "ping" }));
    assert_eq!(ping["ok"], json!(true), "{ping}");

    let boards = ask(&mut host, &json!({ "op": "boards" }));
    assert_eq!(boards["boards"][0]["id"], json!(board), "{boards}");

    let clips = json!([
        { "type": "page", "url": "https://example.com/post", "title": "A post" },
        {
            "type": "text", "text": "Fog rolls in at dusk",
            "page_url": "https://example.com/post", "page_title": "A post",
        },
    ]);
    let clipped = ask(&mut host, &json!({ "op": "clip", "board": board, "clips": clips, "fetch_previews": false }));
    assert_eq!(clipped["ok"], json!(true), "{clipped}");
    assert_eq!(clipped["items"].as_array().unwrap().len(), 2);

    // The browser closes the pipe when it is done; the host ends by itself.
    drop(host.stdin.take());
    let status = host.wait().unwrap();
    assert!(status.success());

    // The clips are in the project, in the board's tray, and not on its canvas.
    let tray = session.ok("tray_read", json!({ "board": board }));
    assert_eq!(tray["count"], 2, "{tray}");
    assert_eq!(session.item_count(board), 0);
    // The same tool refuses an empty clip over MCP, so an agent and the extension get the same rules.
    assert!(session.fail("tray_clip", json!({ "board": board, "clips": [] })).contains("nothing to clip"));
}

#[test]
fn a_garbled_request_gets_an_error_answer_and_the_host_keeps_serving() {
    let session = Session::new();
    let mut host = start_host(session.root());
    let stdin = host.stdin.as_mut().unwrap();
    write_message(stdin, b"this is not json").unwrap();
    let stdout = host.stdout.as_mut().unwrap();
    let reply: Value = serde_json::from_slice(&read_message(stdout).unwrap().unwrap()).unwrap();
    assert_eq!(reply["ok"], json!(false));
    let ping = ask(&mut host, &json!({ "op": "ping" }));
    assert_eq!(ping["ok"], json!(true));
    drop(host.stdin.take());
    assert!(host.wait().unwrap().success());
}

#[test]
fn a_message_that_is_too_large_ends_the_host_with_an_error_instead_of_allocating() {
    let session = Session::new();
    let mut host = start_host(session.root());
    use std::io::Write;
    host.stdin.as_mut().unwrap().write_all(&u32::MAX.to_ne_bytes()).unwrap();
    let status = host.wait().unwrap();
    assert!(!status.success());
}

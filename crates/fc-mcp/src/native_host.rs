//! The native messaging host of the browser extension (DR15.1, `extension/web-clipper/`).
//!
//! A browser extension can't open the app's local socket, so the browser starts `fc-clip-host`
//! (`src/bin/fc-clip-host.rs`) and talks to it over stdin and stdout, the way browsers do for native messaging: each
//! message is 4 bytes of length in the machine's byte order, then that many bytes of JSON. [`run`] answers them one
//! by one until the browser closes the pipe.
//!
//! The host is a thin front for two tools of this server, so it works live (through the app's socket, the user sees the
//! clip arrive) or offline (straight into the project folder) like every other fc-mcp client, and nothing it does
//! is a second code path:
//!
//! | Request | Does |
//! |:--|:--|
//! | `{"op": "ping"}` | says it is there, its version and the project it writes to |
//! | `{"op": "boards"}` | the boards a clip can go to (`workspace_tree`) |
//! | `{"op": "clip", "board": 3, "clips": [...]}` | `tray_clip` (the clips are `tray_clip`'s own) |
//!
//! Every answer is `{"ok": true, ...}` or `{"ok": false, "error": "..."}`. The browser decides who may talk to the
//! host (the host manifest lists the extension's id), and the host runs only these three requests: it is not an
//! MCP session an extension could use for anything else. What reaches it is outside data: messages are capped, and
//! `tray_clip` checks every field of a clip.

use crate::Server;
use fc_core::query::TreeNode;
use fc_core::workspace::BoardKind;
use fc_core::BoardId;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::{self, Read, Write};

/// The name the host is registered under in the browser (`design.modde.clipper.json`).
pub const HOST_NAME: &str = "design.modde.clipper";
/// Largest request read from the browser (bytes). A clip is a few kilobytes of addresses and text, so this only
/// bounds what a page's script can make the host hold.
pub const MAX_REQUEST_BYTES: usize = 8 * 1024 * 1024;
/// Chrome drops a message from a host past 1 MiB, so an answer is kept below that.
const MAX_REPLY_BYTES: usize = 1024 * 1024 - 1024;
/// The name changes carry in the app (Settings › Agent and MCP).
pub const CLIENT_NAME: &str = "Web clipper";

/// The arguments of `fc-clip-host` among what the browser passes it: `--project <dir>` (or `--project=<dir>`, or `-p`)
/// and `--offline`. The browser adds its own: the extension's address (Chrome), the host manifest's path and the
/// extension's id (Firefox) or `--parent-window=…` (Chrome on Windows), and `parse_args` refuses what it doesn't know.
pub fn own_arguments(arguments: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut own = Vec::new();
    let mut arguments = arguments.into_iter();
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--project" | "-p" => {
                own.push(argument);
                own.extend(arguments.next());
            }
            "--offline" => own.push(argument),
            _ if argument.starts_with("--project=") => own.push(argument),
            _ => {}
        }
    }
    own
}

/// What the extension asks.
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum Request {
    /// Is the host there, and which project does it write to.
    Ping,
    /// The boards a clip can go to.
    Boards,
    /// Clips for a board's tray.
    Clip {
        board: BoardId,
        /// `tray_clip`'s clips, passed on as they are: that tool checks each one.
        clips: Vec<Value>,
        #[serde(default)]
        fetch_previews: Option<bool>,
    },
}

/// A board of the `boards` answer.
#[derive(Serialize)]
struct BoardChoice {
    id: BoardId,
    /// Project and board names joined: "Manor › Cellar".
    name: String,
    /// How deep it sits: 0 for a project.
    depth: usize,
}

/// Reads one message from the browser. `None` when the browser closed the pipe between messages. A message over
/// [`MAX_REQUEST_BYTES`] is an error: nothing is allocated for it.
pub fn read_message(input: &mut impl Read) -> io::Result<Option<Vec<u8>>> {
    let mut length = [0_u8; 4];
    if input.read(&mut length[..1])? == 0 {
        return Ok(None);
    }
    input.read_exact(&mut length[1..])?;
    let length = usize::try_from(u32::from_ne_bytes(length)).unwrap_or(usize::MAX);
    if length > MAX_REQUEST_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidData, format!("a message of {length} bytes is too large")));
    }
    let mut body = vec![0; length];
    input.read_exact(&mut body)?;
    Ok(Some(body))
}

/// Writes one message to the browser: its length, then the JSON.
pub fn write_message(output: &mut impl Write, body: &[u8]) -> io::Result<()> {
    let length = u32::try_from(body.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "message too large"))?;
    output.write_all(&length.to_ne_bytes())?;
    output.write_all(body)?;
    output.flush()
}

/// Answers messages from `input` on `output` until the browser closes the pipe.
pub fn run(server: &mut Server, input: &mut impl Read, output: &mut impl Write) -> io::Result<()> {
    while let Some(body) = read_message(input)? {
        let reply = answer(server, &body);
        let mut bytes = serde_json::to_vec(&reply).map_err(io::Error::other)?;
        if bytes.len() > MAX_REPLY_BYTES {
            bytes = serde_json::to_vec(&failure("the answer is too large to send to the browser".to_owned()))
                .map_err(io::Error::other)?;
        }
        write_message(output, &bytes)?;
    }
    Ok(())
}

/// The answer to one request.
pub fn answer(server: &mut Server, body: &[u8]) -> Value {
    let request: Request = match serde_json::from_slice(body) {
        Ok(request) => request,
        Err(error) => return failure(format!("not a request this host knows: {error}")),
    };
    match request {
        Request::Ping => json!({
            "ok": true,
            "host": HOST_NAME,
            "version": env!("CARGO_PKG_VERSION"),
            "project": server.root().display().to_string(),
        }),
        Request::Boards => match boards(server) {
            Ok(boards) => json!({ "ok": true, "boards": boards }),
            Err(error) => failure(error),
        },
        Request::Clip { board, clips, fetch_previews } => {
            let mut arguments = json!({ "board": board, "clips": clips });
            if let Some(fetch_previews) = fetch_previews {
                arguments["fetch_previews"] = json!(fetch_previews);
            }
            match call_tool(server, "tray_clip", arguments) {
                Ok(mut report) => {
                    report["ok"] = json!(true);
                    report
                }
                Err(error) => failure(error),
            }
        }
    }
}

fn failure(error: String) -> Value {
    json!({ "ok": false, "error": error })
}

/// The boards a clip can go to: every board and folder of every project, with its path.
fn boards(server: &mut Server) -> Result<Vec<BoardChoice>, String> {
    let tree = call_tool(server, "workspace_tree", json!({}))?;
    let nodes: Vec<TreeNode> = serde_json::from_value(tree["result"].clone()).map_err(|error| error.to_string())?;
    let mut choices = Vec::new();
    for node in &nodes {
        collect(node, &mut Vec::new(), &mut choices);
    }
    Ok(choices)
}

fn collect(node: &TreeNode, path: &mut Vec<String>, choices: &mut Vec<BoardChoice>) {
    path.push(node.name.clone());
    let has_tray = matches!(node.kind, BoardKind::Board | BoardKind::Folder);
    if has_tray {
        choices.push(BoardChoice { id: node.id, name: path.join(" › "), depth: path.len() - 1 });
    }
    for child in &node.children {
        collect(child, path, choices);
    }
    path.pop();
}

/// Calls one tool of `server` as the "Web clipper" client and returns what it answered, or why it refused.
fn call_tool(server: &mut Server, name: &str, arguments: Value) -> Result<Value, String> {
    let initialize = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-06-18",
            "clientInfo": { "name": CLIENT_NAME, "version": env!("CARGO_PKG_VERSION") },
        },
    });
    server.handle(initialize);
    let call = json!({
        "jsonrpc": "2.0", "id": 2, "method": "tools/call",
        "params": { "name": name, "arguments": arguments },
    });
    let reply = server.handle(call).ok_or("the server gave no answer")?;
    let result = &reply["result"];
    if result["isError"] == json!(true) {
        let message = result["content"][0]["text"].as_str().unwrap_or("the server refused the request");
        return Err(message.to_owned());
    }
    if let Some(error) = reply["error"]["message"].as_str() {
        return Err(error.to_owned());
    }
    Ok(result["structuredContent"].clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn framed(body: &str) -> Vec<u8> {
        let mut bytes = (body.len() as u32).to_ne_bytes().to_vec();
        bytes.extend_from_slice(body.as_bytes());
        bytes
    }

    #[test]
    fn a_message_is_its_length_in_native_order_then_the_json() {
        let mut pipe = Cursor::new(framed(r#"{"op":"ping"}"#));
        assert_eq!(read_message(&mut pipe).unwrap().as_deref(), Some(br#"{"op":"ping"}"#.as_slice()));
        assert_eq!(read_message(&mut pipe).unwrap(), None, "the browser closed the pipe between messages");
        let mut written = Vec::new();
        write_message(&mut written, b"{}").unwrap();
        assert_eq!(written, framed("{}"));
    }

    #[test]
    fn only_the_project_and_offline_arguments_are_the_hosts_own() {
        let args = |list: &[&str]| own_arguments(list.iter().map(|argument| (*argument).to_owned()));
        assert_eq!(args(&["chrome-extension://abc/", "--parent-window=0"]), Vec::<String>::new());
        assert_eq!(args(&["/m/manifest.json", "clipper@modde.design", "--project", "/p", "--offline"]), [
            "--project", "/p", "--offline"
        ]);
        assert_eq!(args(&["-p", "/p", "--project=/q"]), ["-p", "/p", "--project=/q"]);
        assert_eq!(args(&["--project"]), ["--project"], "a missing folder is for parse_args to refuse");
    }

    #[test]
    fn a_truncated_or_oversized_message_is_an_error_and_allocates_nothing() {
        let mut cut_header = Cursor::new(vec![5, 0]);
        assert!(read_message(&mut cut_header).is_err());
        let mut cut_body = Cursor::new(framed(r#"{"op":"ping"}"#)[..8].to_vec());
        assert!(read_message(&mut cut_body).is_err());
        let huge = u32::MAX.to_ne_bytes().to_vec();
        let error = read_message(&mut Cursor::new(huge)).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(read_message(&mut Cursor::new((MAX_REQUEST_BYTES as u32 + 1).to_ne_bytes().to_vec())).is_err());
    }

    fn offline_server() -> (Server, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        (Server::new(dir.path().join("project"), true), dir)
    }

    #[test]
    fn requests_the_host_does_not_know_are_refused_with_a_reason() {
        let (mut server, _dir) = offline_server();
        for body in [r#"{"op":"delete_everything"}"#, "not json", r#"{"op":"clip"}"#, r#"[]"#, ""] {
            let reply = answer(&mut server, body.as_bytes());
            assert_eq!(reply["ok"], json!(false), "{body}: {reply}");
            assert!(reply["error"].as_str().is_some_and(|error| !error.is_empty()), "{reply}");
        }
    }

    #[test]
    fn the_host_says_it_is_there_and_which_project_it_writes_to() {
        let (mut server, dir) = offline_server();
        let reply = answer(&mut server, br#"{"op":"ping"}"#);
        assert_eq!(reply["ok"], json!(true));
        assert_eq!(reply["host"], HOST_NAME);
        assert_eq!(reply["project"], dir.path().join("project").display().to_string());
    }

    #[test]
    fn the_boards_list_has_the_boards_and_folders_with_their_path_and_depth_but_not_design_spaces() {
        let (mut server, _dir) = offline_server();
        let create = |server: &mut Server, name: &str, parent: Option<u64>, kind: &str| -> u64 {
            let mut arguments = json!({ "name": name, "kind": kind });
            if let Some(parent) = parent {
                arguments["parent"] = json!(parent);
            }
            let reply = call_tool(server, "board_create", arguments).unwrap();
            reply["boards"][0].as_u64().unwrap()
        };
        let project = call_tool(&mut server, "project_create", json!({ "name": "Manor" })).unwrap()["boards"][0]
            .as_u64()
            .unwrap();
        let cellar = create(&mut server, "Cellar", Some(project), "Board");
        create(&mut server, "Stairs", Some(cellar), "Folder");
        create(&mut server, "Layouts", Some(project), "Design");
        let reply = answer(&mut server, br#"{"op":"boards"}"#);
        let boards = reply["boards"].as_array().unwrap();
        let names: Vec<&str> = boards.iter().map(|b| b["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["Manor", "Manor › Cellar", "Manor › Cellar › Stairs"], "{reply}");
        assert_eq!(reply["boards"][2]["depth"], json!(2));
    }

    #[test]
    fn a_clip_request_runs_tray_clip_and_reports_what_it_added_and_skipped() {
        let (mut server, _dir) = offline_server();
        let board = call_tool(&mut server, "project_create", json!({ "name": "Manor" })).unwrap()["boards"][0].clone();
        let request = json!({
            "op": "clip",
            "board": board,
            "fetch_previews": false,
            "clips": [
                { "type": "page", "url": "https://example.com/post", "title": "A post" },
                { "type": "text", "text": "Fog", "page_url": "https://example.com/post" },
                { "type": "image", "url": "http://127.0.0.1/a.png" },
            ],
        });
        let reply = answer(&mut server, request.to_string().as_bytes());
        assert_eq!(reply["ok"], json!(true), "{reply}");
        assert_eq!(reply["items"].as_array().unwrap().len(), 2);
        assert_eq!(reply["skipped"][0]["index"], json!(2));
        let refused = answer(&mut server, json!({ "op": "clip", "board": board, "clips": [] }).to_string().as_bytes());
        assert_eq!(refused["ok"], json!(false));
        assert!(refused["error"].as_str().unwrap().contains("nothing to clip"), "{refused}");
    }

    #[test]
    fn run_answers_each_message_in_order_and_stops_when_the_browser_closes_the_pipe() {
        let (mut server, _dir) = offline_server();
        let mut input = framed(r#"{"op":"ping"}"#);
        input.extend(framed(r#"{"op":"boards"}"#));
        let mut output = Vec::new();
        run(&mut server, &mut Cursor::new(input), &mut output).unwrap();
        let mut replies = Cursor::new(output);
        let first: Value = serde_json::from_slice(&read_message(&mut replies).unwrap().unwrap()).unwrap();
        let second: Value = serde_json::from_slice(&read_message(&mut replies).unwrap().unwrap()).unwrap();
        assert_eq!((first["ok"].clone(), second["ok"].clone()), (json!(true), json!(true)));
        assert_eq!(second["boards"], json!([]));
        assert!(read_message(&mut replies).unwrap().is_none());
    }
}

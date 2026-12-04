//! Live collaboration over MCP (slice 5): every `collab_*` tool reaches a running app as a typed request, the ones
//! that start network work wait for the app's status, and an agent without the app can't write a copy of a room.

use crate::common::Session;
use fc_core::remote::{CollabJoin, CollabRequest, Request, Response, ShareStart, ViewCommand, socket_path};
use fc_mcp::Server;
use serde_json::{Value, json};

fn rpc(server: &mut Server, method: &str, params: Value) -> Value {
    let reply = server.handle(json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }));
    reply.expect("a reply")["result"].clone()
}

#[test]
fn every_collab_tool_is_listed_with_its_arguments() {
    let dir = tempfile::tempdir().unwrap();
    let mut server = Server::new(dir.path().join("proj"), false);
    let tools = rpc(&mut server, "tools/list", json!({}));
    let tools = tools["tools"].as_array().unwrap();
    let find = |name: &str| tools.iter().find(|tool| tool["name"] == name).unwrap_or_else(|| panic!("no tool {name}"));
    for name in [
        "collab_share_start",
        "collab_join",
        "collab_leave",
        "collab_status",
        "collab_members_list",
        "collab_member_role_set",
        "collab_member_remove",
        "collab_invite_link_create",
        "collab_invite_link_revoke",
        "collab_presence_list",
        "collab_host_start",
        "collab_host_stop",
    ] {
        find(name);
    }
    assert!(find("collab_join")["inputSchema"]["properties"].get("link").is_some());
    assert!(find("collab_member_role_set")["inputSchema"]["properties"].get("role").is_some());
    assert!(find("collab_share_start")["inputSchema"]["properties"].get("server").is_some());
}

/// A fake app on the live socket: answers each request with the next answer and hands the requests back.
#[cfg(unix)]
fn fake_app(root: &std::path::Path, answers: Vec<Value>) -> std::thread::JoinHandle<Vec<Request>> {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixListener;

    let listener = UnixListener::bind(socket_path(root)).unwrap();
    std::thread::spawn(move || {
        let mut seen = Vec::new();
        for answer in answers {
            let (mut stream, _) = listener.accept().unwrap();
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            seen.push(serde_json::from_str(&line).unwrap());
            writeln!(stream, "{}", serde_json::to_string(&Response::ok(answer)).unwrap()).unwrap();
        }
        seen
    })
}

/// Calls `tool` against a fake app that gives `answers` in turn; returns what the app received and the tool's result.
#[cfg(unix)]
fn call(tool: &str, args: Value, answers: Vec<Value>) -> (Vec<Request>, Value) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let app = fake_app(&root, answers);
    let mut server = Server::new(root, false);
    let result = rpc(&mut server, "tools/call", json!({ "name": tool, "arguments": args }));
    (app.join().unwrap(), result)
}

fn collab(request: CollabRequest) -> Request {
    Request::View { view: ViewCommand::Collab(request) }
}

fn text(result: &Value) -> String {
    result["content"][0]["text"].as_str().unwrap_or_default().to_owned()
}

#[cfg(unix)]
#[test]
fn the_plain_tools_send_their_request_and_return_the_apps_answer() {
    let members = json!({ "you": 3, "role": "owner", "members": [{ "person": 3, "name": "Ana", "role": "owner", "online": true }] });
    let (seen, result) = call("collab_members_list", json!({}), vec![members]);
    assert_eq!(seen, vec![collab(CollabRequest::MembersList)]);
    assert_eq!(result["isError"], false, "{result}");
    assert!(text(&result).contains("Ana"));

    let (seen, _) = call("collab_member_role_set", json!({ "person": 4, "role": "viewer" }), vec![json!({ "requested": true })]);
    assert_eq!(
        seen,
        vec![collab(CollabRequest::MemberRoleSet { person: fc_core::ids::PersonId(4), role: fc_core::access::Role::Viewer })]
    );
    let (seen, _) = call("collab_member_remove", json!({ "person": 4 }), vec![json!({})]);
    assert_eq!(seen, vec![collab(CollabRequest::MemberRemove { person: fc_core::ids::PersonId(4) })]);
    let (seen, _) = call("collab_invite_link_revoke", json!({ "role": "editor" }), vec![json!({})]);
    assert_eq!(seen, vec![collab(CollabRequest::InviteLinkRevoke { role: fc_core::access::Role::Editor })]);
    for (tool, request) in [
        ("collab_leave", CollabRequest::Leave),
        ("collab_status", CollabRequest::Status),
        ("collab_presence_list", CollabRequest::PresenceList),
        ("collab_host_stop", CollabRequest::HostStop),
    ] {
        let (seen, result) = call(tool, json!({}), vec![json!({ "state": "none" })]);
        assert_eq!(seen, vec![collab(request)], "{tool}");
        assert_eq!(result["isError"], false, "{tool}: {result}");
    }
}

#[cfg(unix)]
#[test]
fn starting_a_session_waits_until_the_app_is_live_and_reports_a_failure() {
    let live = json!({ "state": "live", "connected": true, "room": "r1", "invite_links": {} });
    let starting = json!({ "state": "none", "share": { "stage": "uploading" } });
    let (seen, result) = call(
        "collab_share_start",
        json!({ "server": "this_computer" }),
        vec![json!({ "started": true }), starting, live],
    );
    assert_eq!(
        seen[0],
        collab(CollabRequest::ShareStart(ShareStart { server: fc_core::remote::ShareServer::ThisComputer, project: None }))
    );
    assert_eq!(seen[1], collab(CollabRequest::Status));
    assert_eq!(result["isError"], false, "{result}");
    assert!(text(&result).contains("r1"));

    let failed = json!({ "state": "none", "share": { "stage": "failed", "error": "the server isn't reachable" } });
    let (_, result) = call("collab_share_start", json!({}), vec![json!({ "started": true }), failed]);
    assert_eq!(result["isError"], true);
    assert!(text(&result).contains("isn't reachable"));
}

#[cfg(unix)]
#[test]
fn joining_sends_the_link_and_name_and_hosting_waits_for_the_server() {
    let link = "fc://join?server=http%3A%2F%2F127.0.0.1%3A9&room=r1&invite=tok";
    let live = json!({ "state": "live", "connected": true });
    let (seen, result) = call("collab_join", json!({ "link": link, "name": "Ben" }), vec![json!({ "started": true }), live]);
    assert_eq!(seen[0], collab(CollabRequest::Join(CollabJoin { link: link.into(), name: "Ben".into(), color: None })));
    assert_eq!(result["isError"], false, "{result}");

    let up = json!({ "state": "none", "hosting": { "running": true, "public_url": "https://x.trycloudflare.com" } });
    let (seen, result) = call("collab_host_start", json!({}), vec![json!({ "started": true }), up]);
    assert_eq!(seen[0], collab(CollabRequest::HostStart));
    assert!(text(&result).contains("trycloudflare"), "{result}");
}

#[cfg(unix)]
#[test]
fn an_invite_link_is_answered_once_the_room_has_made_it() {
    let before = json!({ "requested": true, "previous_link": null });
    let waiting = json!({ "state": "live", "invite_links": {} });
    let made = json!({ "state": "live", "invite_links": { "editor": "fc://join?server=x&room=r&invite=t" } });
    let (seen, result) = call("collab_invite_link_create", json!({ "role": "editor" }), vec![before, waiting, made]);
    assert_eq!(seen[0], collab(CollabRequest::InviteLinkCreate { role: fc_core::access::Role::Editor }));
    assert!(text(&result).contains("fc://join?"), "{result}");
}

#[test]
fn without_the_app_the_collab_tools_say_to_open_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut server = Server::new(dir.path().join("proj"), false);
    let result = rpc(&mut server, "tools/call", json!({ "name": "collab_status", "arguments": {} }));
    assert_eq!(result["isError"], true);
    assert!(text(&result).contains("open the app"), "{result}");
}

#[test]
fn a_copy_of_a_live_room_is_not_written_without_the_app() {
    let mut session = Session::new();
    let board = session.project();
    session.ok("board_create", json!({ "parent": board, "name": "Before" }));
    // The folder becomes a replica: it has `.collab.json`.
    std::fs::write(session.root().join(fc_core::remote::REPLICA_FILE), "{}").unwrap();
    let before = std::fs::read_to_string(fc_core::project::workspace_path(session.root())).unwrap();
    let error = session.fail("board_create", json!({ "parent": board, "name": "After" }));
    assert!(error.contains("live collaboration room") && error.contains("Open Modde"), "{error}");
    let error = session.fail("history_undo", json!({}));
    assert!(error.contains("live collaboration room"), "{error}");
    assert_eq!(std::fs::read_to_string(fc_core::project::workspace_path(session.root())).unwrap(), before);
    // Reads still work, and ending a turn is quiet.
    session.ok("workspace_tree", json!({}));
    session.ok("history_checkpoint", json!({}));
}

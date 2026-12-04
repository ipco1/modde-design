//! What keeps a long agent session safe: `board_read` pages a board too big for one answer, an import reaches
//! the running app as one request, `history_undo` and `history_redo` say whether anything changed back, and the
//! live socket works for a project in a deep folder.

mod common;

use common::Session;
use fc_core::remote::{Request, Response};
use fc_core::{Command, Outcome};
use fc_mcp::Server;
use serde_json::{Value, json};

fn ids(answer: &Value) -> Vec<u64> {
    answer["items"].as_array().unwrap().iter().map(|item| item["id"].as_u64().unwrap()).collect()
}

/// A board with `count` notes, made by `items_create` in calls of at most 500.
fn board_with_notes(session: &mut Session, count: usize) -> u64 {
    let board = session.project();
    let mut made = 0;
    while made < count {
        let batch = (count - made).min(500);
        let note = |number: usize| json!({ "kind": { "Note": { "text": format!("n{number}") } } });
        let items: Vec<Value> = (made..made + batch).map(note).collect();
        session.ok("items_create", json!({ "board": board, "items": items }));
        made += batch;
    }
    board
}

#[test]
fn a_board_too_big_for_one_answer_comes_back_a_page_at_a_time_and_the_pages_cover_it() {
    let mut session = Session::new();
    let board = board_with_notes(&mut session, 800);

    let first = session.ok("board_read", json!({ "board": board }));
    assert_eq!(first["is_compact"], true, "800 full cards are far over what one answer holds");
    assert_eq!(first["has_more"], true);
    assert_eq!(first["item_count"], 800);
    let text = serde_json::to_string(&first).unwrap();
    assert!(text.len() <= fc_core::query::AUTO_COMPACT_CHARS, "the answer is {} characters", text.len());

    let mut seen = ids(&first);
    let mut next = first["next_after"].as_u64();
    while let Some(after) = next {
        let page = session.ok("board_read", json!({ "board": board, "after": after }));
        seen.extend(ids(&page));
        next = page["next_after"].as_u64();
    }
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen.len(), 800, "every note, once");
}

#[test]
fn a_limit_picks_the_page_size_and_full_cards_page_too() {
    let mut session = Session::new();
    let board = board_with_notes(&mut session, 25);
    let page = session.ok("board_read", json!({ "board": board, "limit": 10 }));
    assert_eq!(ids(&page).len(), 10);
    assert_eq!((page["has_more"].as_bool(), page["item_count"].as_u64()), (Some(true), Some(25)));
    assert!(page.get("is_compact").is_none(), "10 full notes fit, so they are full cards");
    let next = session.ok("board_read", json!({ "board": board, "limit": 10, "after": page["next_after"] }));
    assert_eq!(ids(&next).len(), 10);
    let last = session.ok("board_read", json!({ "board": board, "limit": 10, "after": next["next_after"] }));
    assert_eq!(ids(&last).len(), 5);
    assert!(last.get("has_more").is_none() && last.get("next_after").is_none());
    let refused = session.fail("board_read", json!({ "board": board, "limit": 0 }));
    assert!(refused.contains("`limit` must be at least 1"), "{refused}");
}

#[test]
fn a_small_board_is_answered_whole_as_before() {
    let mut session = Session::new();
    let board = board_with_notes(&mut session, 5);
    let answer = session.ok("board_read", json!({ "board": board }));
    assert_eq!(ids(&answer).len(), 5);
    for key in ["has_more", "next_after", "item_count", "is_compact"] {
        assert!(answer.get(key).is_none(), "{key} appears only for a page or a compact answer");
    }
}

#[test]
fn board_read_lists_limit_and_after_and_board_info_lists_only_the_board() {
    let mut session = Session::new();
    let list = session.rpc("tools/list", json!({}));
    let tools = list["result"]["tools"].as_array().unwrap();
    let schema = |name: &str| tools.iter().find(|tool| tool["name"] == name).unwrap()["inputSchema"].clone();
    for field in ["limit", "after", "compact", "ids"] {
        assert!(schema("board_read")["properties"].get(field).is_some(), "board_read has {field}");
    }
    let info = schema("board_info");
    let fields: Vec<&String> = info["properties"].as_object().unwrap().keys().collect();
    assert_eq!(fields, ["board", "idempotency_key"], "board_info reads one board and nothing else");
}

#[test]
fn history_undo_and_redo_say_whether_anything_changed_back() {
    let mut session = Session::new();
    let board = session.project();
    session.create(board, json!({ "Note": { "text": "fog" } }));
    session.ok("history_checkpoint", json!({}));
    let undone = session.ok("history_undo", json!({}));
    assert_eq!(undone["changed"], true);
    assert!(undone["reverted"].as_u64().unwrap() > 0);
    let redone = session.ok("history_redo", json!({}));
    assert_eq!(redone["changed"], true);
    let nothing_to_redo = session.ok("history_redo", json!({}));
    assert_eq!((nothing_to_redo["changed"].as_bool(), nothing_to_redo["reverted"].as_u64()), (Some(false), Some(0)));
    // Undo goes back through the project's creation too, then has nothing left.
    let mut last = session.ok("history_undo", json!({}));
    for _ in 0..5 {
        if last["changed"] == false {
            break;
        }
        last = session.ok("history_undo", json!({}));
    }
    assert_eq!(last["changed"], false, "{last}");
}

// ------------------------------------------------------------------------------------------------ live mode

/// A fake app on the live socket of `root` that answers `requests` requests with `answer` and hands them back.
#[cfg(unix)]
fn fake_app(
    root: &std::path::Path,
    requests: usize,
    mut answer: impl FnMut(&Request) -> Response + Send + 'static,
) -> std::thread::JoinHandle<Vec<Request>> {
    use std::io::{BufRead, BufReader, Write};
    let listener = fc_core::remote::bind_socket(root).unwrap();
    std::thread::spawn(move || {
        let mut seen = Vec::new();
        for stream in listener.incoming().take(requests) {
            let mut stream = stream.unwrap();
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            let request: Request = serde_json::from_str(&line).unwrap();
            let response = answer(&request);
            writeln!(stream, "{}", serde_json::to_string(&response).unwrap()).unwrap();
            seen.push(request);
        }
        seen
    })
}

/// A project with one board and the view of it the fake app answers a read with.
#[cfg(unix)]
fn board_and_its_view() -> (u64, fc_core::query::BoardView) {
    let mut workspace = fc_core::Workspace::default();
    let board = workspace.add_project("Manor");
    (board, fc_core::query::board_read(&workspace, board).unwrap())
}

/// `count` small different pictures in `folder`, as `{"path": ...}` files.
#[cfg(unix)]
fn pictures(folder: &std::path::Path, count: u8) -> Vec<Value> {
    (0..count)
        .map(|number| {
            let path = folder.join(format!("picture-{number}.png"));
            image::RgbaImage::from_pixel(4, 4, image::Rgba([number * 40, 20, 90, 255])).save(&path).unwrap();
            json!({ "path": path })
        })
        .collect()
}

#[cfg(unix)]
fn call(server: &mut Server, name: &str, args: Value) -> Value {
    let params = json!({ "name": name, "arguments": args });
    let message = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": params });
    server.handle(message).unwrap()["result"].clone()
}

#[cfg(unix)]
fn one_outcome_per_command(commands: &[Command]) -> Vec<Outcome> {
    (0..commands.len()).map(|index| Outcome { items: vec![100 + index as u64], ..Default::default() }).collect()
}

#[cfg(unix)]
#[test]
fn a_live_import_sends_all_its_cards_to_the_app_in_one_request() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("proj");
    std::fs::create_dir_all(&root).unwrap();
    let (board, view) = board_and_its_view();
    let app = fake_app(&root, 2, move |request| match request {
        Request::Read { .. } => Response::ok(&view),
        Request::ApplyBatch { commands, .. } => Response::ok(one_outcome_per_command(commands)),
        other => Response::err(format!("unexpected {other:?}")),
    });
    let mut server = Server::new(root, false);
    let result = call(&mut server, "media_import", json!({ "board": board, "files": pictures(dir.path(), 3) }));
    assert_eq!(result["isError"], false, "{result}");
    assert_eq!(result["structuredContent"]["items"], json!([100, 101, 102]));

    let seen = app.join().unwrap();
    assert!(matches!(seen[0], Request::Read { .. }));
    let Request::ApplyBatch { commands, agent } = &seen[1] else { panic!("not a batch: {:?}", seen[1]) };
    assert_eq!(commands.len(), 3);
    assert!(commands.iter().all(|command| matches!(command, Command::ItemCreate(_))));
    assert_eq!(agent.client, "mcp-client");
}

#[cfg(unix)]
#[test]
fn an_app_from_before_batches_gets_the_cards_one_by_one() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("proj");
    std::fs::create_dir_all(&root).unwrap();
    let (board, view) = board_and_its_view();
    let mut next_item = 200;
    let app = fake_app(&root, 4, move |request| match request {
        Request::Read { .. } => Response::ok(&view),
        Request::ApplyBatch { .. } => Response::err("invalid request: unknown variant `apply_batch`"),
        Request::Apply { .. } => {
            next_item += 1;
            Response::ok(Outcome { items: vec![next_item], ..Default::default() })
        }
        other => Response::err(format!("unexpected {other:?}")),
    });
    let mut server = Server::new(root, false);
    let result = call(&mut server, "media_import", json!({ "board": board, "files": pictures(dir.path(), 2) }));
    assert_eq!(result["isError"], false, "{result}");
    assert_eq!(result["structuredContent"]["items"], json!([201, 202]));
    let seen = app.join().unwrap();
    let kinds: Vec<&str> = seen
        .iter()
        .map(|request| match request {
            Request::Read { .. } => "read",
            Request::ApplyBatch { .. } => "batch",
            Request::Apply { .. } => "apply",
            _ => "other",
        })
        .collect();
    assert_eq!(kinds, ["read", "batch", "apply", "apply"]);
}

#[cfg(unix)]
#[test]
fn a_refused_batch_is_an_error_and_nothing_was_made() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("proj");
    std::fs::create_dir_all(&root).unwrap();
    let (board, view) = board_and_its_view();
    let app = fake_app(&root, 2, move |request| match request {
        Request::Read { .. } => Response::ok(&view),
        _ => Response::err("board 9 does not exist"),
    });
    let mut server = Server::new(root, false);
    let result = call(&mut server, "media_import", json!({ "board": board, "files": pictures(dir.path(), 2) }));
    assert_eq!(result["isError"], true);
    assert!(result["content"][0]["text"].as_str().unwrap().contains("board 9 does not exist"), "{result}");
    app.join().unwrap();
}

#[cfg(unix)]
#[test]
fn history_undo_live_says_changed_from_the_apps_report_and_null_means_nothing_changed() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("proj");
    std::fs::create_dir_all(&root).unwrap();
    let app = fake_app(&root, 3, |request| match request {
        Request::UndoOwn { .. } => Response::ok(json!({ "transaction": 5, "reverted": 3 })),
        Request::RedoOwn { .. } => Response::ok(()),
        Request::UndoTransaction { .. } => Response::ok(json!({ "reverted": 0 })),
        other => Response::err(format!("unexpected {other:?}")),
    });
    let mut server = Server::new(root, false);
    let undone = call(&mut server, "history_undo", json!({}))["structuredContent"].clone();
    assert_eq!((undone["changed"].as_bool(), undone["reverted"].as_u64()), (Some(true), Some(3)));
    let redone = call(&mut server, "history_redo", json!({}))["structuredContent"].clone();
    assert_eq!(redone["changed"], false);
    let by_id = call(&mut server, "history_transaction_undo", json!({ "transaction": 5 }));
    let transaction = by_id["structuredContent"].clone();
    assert_eq!(transaction["changed"], false);
    app.join().unwrap();
}

/// A project in a folder too deep for a socket address still reaches the running app.
#[cfg(any(target_os = "linux", target_os = "android"))]
#[test]
fn live_mode_works_for_a_project_folder_deeper_than_a_socket_address_allows() {
    let dir = tempfile::tempdir().unwrap();
    let mut root = dir.path().to_path_buf();
    while fc_core::remote::socket_path(&root).as_os_str().len() <= 140 {
        root.push("a-folder-name-with-twenty-chars");
    }
    std::fs::create_dir_all(&root).unwrap();
    let app = fake_app(&root, 1, |request| match request {
        Request::Status => Response::ok(json!({ "current_board": 4, "selection": [9], "zoom": 1.0 })),
        other => Response::err(format!("unexpected {other:?}")),
    });
    let mut server = Server::new(root.clone(), false);
    let status = call(&mut server, "app_status", json!({}));
    assert_eq!(status["isError"], false, "{status}");
    assert_eq!(status["structuredContent"]["selection"], json!([9]));
    app.join().unwrap();
    assert!(fc_core::project::load(&root).unwrap().is_none(), "the call never edited the folder behind the app");
}

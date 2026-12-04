//! MCP tests for the page (DR5.3) and comment card (DR5.18) tools: each tool called over JSON-RPC on an offline
//! project, with the result checked in the saved workspace or the tool's answer.

mod common;

use common::Session;
use fc_core::ItemKind;
use fc_mcp::NOT_RUNNING;
use serde_json::json;

#[test]
fn page_update_writes_side_notes_apart_from_the_text() {
    let mut session = Session::new();
    let board = session.project();
    let page = session.create(board, json!({ "Page": { "title": "Plot", "content": "One two" } }));
    session.ok("page_update", json!({ "board": board, "item": page, "side_notes": "- check dates" }));
    let ItemKind::Page(saved) = session.item(board, page).kind else { panic!("not a page") };
    assert_eq!((saved.content.as_str(), saved.side_notes.as_str()), ("One two", "- check dates"));
}

#[test]
fn page_read_reports_the_outline_analysis_and_link() {
    let mut session = Session::new();
    let board = session.project();
    let content = "# Act I\nThe hall was dark. Nobody came.\n## The **cellar**";
    let page = session.create(board, json!({ "Page": { "title": "Plot", "content": content } }));
    let report = session.ok("page_read", json!({ "board": board, "item": page }));
    assert_eq!(report["word_count"], 10);
    assert_eq!(report["link"], format!("fc://item/{board}/{page}"));
    assert_eq!(report["outline"][1], json!({ "level": "two", "text": "The cellar", "line": 2, "start_byte": 40 }));
    assert_eq!(report["analysis"]["sentences"], 4);
    assert!(report["analysis"]["readability"]["score"].is_number(), "{report}");
}

#[test]
fn page_read_refuses_an_item_that_is_not_a_page() {
    let mut session = Session::new();
    let board = session.project();
    let note = session.create(board, json!({ "Note": { "text": "hi" } }));
    let error = session.fail("page_read", json!({ "board": board, "item": note }));
    assert!(error.contains("not a page"), "{error}");
    assert_eq!(session.item_count(board), 1, "reading changes nothing");
}

#[test]
fn page_export_returns_markdown_or_plain_text_with_a_file_name() {
    let mut session = Session::new();
    let board = session.project();
    let page = session.create(board, json!({ "Page": { "title": "Act I", "content": "**Dark** hall" } }));
    let markdown = session.ok("page_export", json!({ "board": board, "item": page }));
    assert_eq!(markdown, json!({ "file_name": "Act I.md", "text": "# Act I\n\n**Dark** hall\n", "bytes": 23 }));
    let plain = session.ok("page_export", json!({ "board": board, "item": page, "format": "plain_text" }));
    assert_eq!(plain, json!({ "file_name": "Act I.txt", "text": "Act I\n\nDark hall\n", "bytes": 17 }));
}

#[test]
fn page_open_needs_the_running_app() {
    let mut session = Session::new();
    let board = session.project();
    let page = session.create(board, json!({ "Page": {} }));
    let error = session.fail("page_open", json!({ "board": board, "item": page, "layout": "full_screen" }));
    assert_eq!(error, NOT_RUNNING);
}

#[test]
fn a_comment_thread_is_answered_resolved_and_reopened_over_mcp() {
    let mut session = Session::new();
    let board = session.project();
    let thread = session.create(board, json!({ "Comment": { "messages": [{ "text": "Too bright?" }] } }));
    session.ok("comment_add", json!({ "board": board, "item": thread, "text": "Darker, then" }));
    session.ok("comment_resolve", json!({ "board": board, "item": thread, "is_resolved": true }));
    let ItemKind::Comment(saved) = session.item(board, thread).kind else { panic!("not a comment") };
    assert!(saved.is_resolved);
    assert_eq!(saved.messages.len(), 2);
    assert_eq!(saved.messages[1].posted.by, fc_core::Author::Agent { client: "kiro".into() });
    session.ok("comment_resolve", json!({ "board": board, "item": thread, "is_resolved": false }));
    let ItemKind::Comment(saved) = session.item(board, thread).kind else { panic!("not a comment") };
    assert!(!saved.is_resolved, "reopened");
}

#[test]
fn an_agent_review_comment_is_anchored_to_an_item_signed_and_follows_it() {
    let mut session = Session::new();
    let board = session.project();
    let image = session.create(board, json!({ "Note": { "text": "Hero shot" } }));
    let text = "Too dark for the cover?";
    let started = session.ok("comment_start", json!({ "board": board, "item": image, "text": text }));
    let thread = started["items"][0].as_u64().unwrap();
    let ItemKind::Comment(saved) = session.item(board, thread).kind else { panic!("not a comment") };
    assert_eq!(saved.anchor, Some(image));
    assert_eq!(saved.messages[0].posted.by, fc_core::Author::Agent { client: "kiro".into() }, "marked as the agent's");

    let before = session.item(board, thread).transform.pos;
    session.ok("items_move", json!({ "board": board, "moves": [{ "item": image, "pos": { "x": 500, "y": 40 } }] }));
    let after = session.item(board, thread).transform.pos;
    assert_ne!(before, after, "the thread follows its item");

    session.ok("comment_anchor", json!({ "board": board, "item": thread }));
    let ItemKind::Comment(saved) = session.item(board, thread).kind else { panic!("not a comment") };
    assert_eq!(saved.anchor, None, "detached");
    let error = session.fail("comment_start", json!({ "board": board, "item": thread, "text": "x" }));
    assert!(error.contains("another comment"), "{error}");
}

#[test]
fn comment_list_answers_threads_per_item_with_open_counts_and_who_started_them() {
    let mut session = Session::new();
    let board = session.project();
    let image = session.create(board, json!({ "Note": { "text": "Hero shot" } }));
    let other = session.create(board, json!({ "Note": { "text": "Palette" } }));
    let first = session.ok("comment_start", json!({ "board": board, "item": image, "text": "Too dark, @Me?" }));
    let first = first["items"][0].as_u64().unwrap();
    session.ok("comment_start", json!({ "board": board, "item": image, "text": "Crop tighter" }));
    session.ok("comment_start", json!({ "board": board, "item": other, "text": "Warmer" }));
    session.ok("comment_resolve", json!({ "board": board, "item": first, "is_resolved": true }));

    let all = session.ok("comment_list", json!({ "board": board }));
    assert_eq!(all["threads"].as_array().unwrap().len(), 3);
    assert_eq!(all["open_counts"], json!({ image.to_string(): 1, other.to_string(): 1 }));
    let on_image = session.ok("comment_list", json!({ "board": board, "item": image, "open_only": true }));
    let threads = on_image["threads"].as_array().unwrap();
    assert_eq!(threads.len(), 1);
    assert_eq!(threads[0]["first_message"], "Crop tighter");
    assert_eq!(threads[0]["started"]["by"], json!({ "type": "agent", "client": "kiro" }), "marked as the agent's");
    let resolved = session.ok("comment_list", json!({ "board": board, "item": image }));
    assert_eq!(resolved["threads"][0]["mentions"], json!(["Me"]));
    let error = session.fail("comment_list", json!({ "board": 99_999 }));
    assert!(error.contains("does not exist"), "{error}");
}
#[test]
fn comment_list_with_project_scope_reads_every_board_of_the_project_and_names_each_board() {
    let mut session = Session::new();
    let project = session.project();
    let hero = session.ok("board_create", json!({ "parent": project, "name": "Hero" }))["boards"][0].as_u64().unwrap();
    let footer = session.ok("board_create", json!({ "parent": project, "name": "Footer" }))["boards"][0].as_u64().unwrap();
    let on_hero = session.create(hero, json!({ "Note": { "text": "Hero shot" } }));
    let on_footer = session.create(footer, json!({ "Note": { "text": "Links" } }));
    session.ok("comment_start", json!({ "board": hero, "item": on_hero, "text": "Too dark?" }));
    session.ok("comment_start", json!({ "board": footer, "item": on_footer, "text": "Smaller" }));

    // Asked from any board of the project the answer is the same, and each thread says where it is.
    let from_footer = session.ok("comment_list", json!({ "board": footer, "scope": "project" }));
    let threads = from_footer["threads"].as_array().unwrap();
    assert_eq!(threads.len(), 2);
    let places: Vec<(u64, &str, &str)> = threads
        .iter()
        .map(|thread| {
            let first = thread["first_message"].as_str().unwrap();
            (thread["board"].as_u64().unwrap(), thread["board_name"].as_str().unwrap(), first)
        })
        .collect();
    assert_eq!(places, vec![(hero, "Hero", "Too dark?"), (footer, "Footer", "Smaller")]);
    assert!(threads[0]["link"].as_str().unwrap().starts_with(&format!("fc://item/{hero}/")));
    let from_project = session.ok("comment_list", json!({ "board": project, "scope": "project" }));
    assert_eq!(from_project, from_footer);

    // The filters work across boards: reading one thread leaves the other as the only unread one.
    let hero_thread = threads[0]["thread"].as_u64().unwrap();
    session.ok("comment_read", json!({ "board": hero, "threads": [hero_thread] }));
    let unread = session.ok("comment_list", json!({ "board": project, "scope": "project", "filter": "unread" }));
    assert_eq!(unread["threads"].as_array().unwrap().len(), 1);
    assert_eq!(unread["threads"][0]["board"], footer);

    // An item id means nothing across boards, and the default scope is still the one board.
    let error = session.fail("comment_list", json!({ "board": hero, "scope": "project", "item": on_hero }));
    assert!(error.contains("scope"), "{error}");
    let only_hero = session.ok("comment_list", json!({ "board": hero }));
    assert_eq!(only_hero["threads"].as_array().unwrap().len(), 1);
    assert!(only_hero["threads"][0].get("board_name").is_none());
}

#[test]
fn a_comment_thread_takes_a_colour_through_item_style() {
    let mut session = Session::new();
    let board = session.project();
    let note = session.create(board, json!({ "Note": { "text": "Hero shot" } }));
    let started = session.ok("comment_start", json!({ "board": board, "item": note, "text": "Warmer?" }));
    let thread = started["items"][0].as_u64().unwrap();
    session.ok("item_style", json!({ "board": board, "item": thread, "fill": [255, 224, 130, 255] }));
    assert_eq!(session.item(board, thread).style.fill, fc_core::Rgba([255, 224, 130, 255]));
}
#[test]
fn comment_react_puts_an_emoji_on_one_message_and_repeating_it_changes_nothing() {
    let mut session = Session::new();
    let board = session.project();
    let note = session.create(board, json!({ "Note": { "text": "Hero shot" } }));
    let started = session.ok("comment_start", json!({ "board": board, "item": note, "text": "Warmer?" }));
    let thread = started["items"][0].as_u64().unwrap();
    session.ok("comment_add", json!({ "board": board, "item": thread, "text": "Yes" }));
    let react = json!({ "board": board, "item": thread, "comment": 2, "emoji": "👍" });
    session.ok("comment_react", react.clone());
    session.ok("comment_react", react);
    let ItemKind::Comment(saved) = session.item(board, thread).kind else { panic!("not a comment") };
    assert!(saved.messages[0].reactions.is_empty());
    assert_eq!(saved.messages[1].reactions.len(), 1);
    assert_eq!(saved.messages[1].reactions[0].people.len(), 1);
    let off = json!({ "board": board, "item": thread, "comment": 2, "emoji": "👍", "is_on": false });
    session.ok("comment_react", off);
    let ItemKind::Comment(saved) = session.item(board, thread).kind else { panic!("not a comment") };
    assert!(saved.messages[1].reactions.is_empty());
    let error = session.fail("comment_react", json!({ "board": board, "item": thread, "comment": 2, "emoji": "x" }));
    assert!(error.contains("not an emoji"), "{error}");
}

#[test]
fn comment_attach_adds_and_removes_images_on_your_own_message() {
    let mut session = Session::new();
    let board = session.project();
    let note = session.create(board, json!({ "Note": { "text": "Hero shot" } }));
    let started = session.ok("comment_start", json!({ "board": board, "item": note, "text": "See" }));
    let thread = started["items"][0].as_u64().unwrap();
    let add = session.ok(
        "comment_add",
        json!({ "board": board, "item": thread, "text": "", "attachments": ["ref.png"] }),
    );
    let message = add["parts"][0].as_u64().unwrap();
    session.ok(
        "comment_attach",
        json!({ "board": board, "item": thread, "comment": message, "add": ["other.png"], "remove": ["ref.png"] }),
    );
    let ItemKind::Comment(saved) = session.item(board, thread).kind else { panic!("not a comment") };
    assert_eq!(saved.messages[1].attachments, vec!["other.png".to_owned()]);
    let bad = json!({ "board": board, "item": thread, "text": "x", "attachments": ["../secret"] });
    assert!(session.fail("comment_add", bad).contains("not an asset id"));
}

#[test]
fn unread_threads_are_listed_until_comment_read_marks_them_and_the_mark_survives_a_restart() {
    let mut session = Session::new();
    let board = session.project();
    let note = session.create(board, json!({ "Note": { "text": "Hero shot" } }));
    let started = session.ok("comment_start", json!({ "board": board, "item": note, "text": "Warmer?" }));
    let thread = started["items"][0].as_u64().unwrap();
    let unread = session.ok("comment_list", json!({ "board": board, "filter": "unread" }));
    assert_eq!(unread["threads"][0]["unread_count"], 1);
    assert_eq!(unread["threads"][0]["link"], format!("fc://item/{board}/{thread}"));
    let marked = session.ok("comment_read", json!({ "board": board, "threads": [thread] }));
    assert_eq!(marked["marked"], 1);
    session.restart();
    let unread = session.ok("comment_list", json!({ "board": board, "filter": "unread" }));
    assert!(unread["threads"].as_array().unwrap().is_empty(), "read stays read after a restart");
    session.ok("comment_add", json!({ "board": board, "item": thread, "text": "And again" }));
    let unread = session.ok("comment_list", json!({ "board": board, "filter": "unread" }));
    assert_eq!(unread["threads"][0]["unread_count"], 1, "a newer message is unread");
    let error = session.fail("comment_read", json!({ "board": board, "threads": [note] }));
    assert!(error.contains("not a comment card"), "{error}");
}

#[test]
fn comment_list_says_when_the_anchored_layer_was_deleted() {
    let mut session = Session::new();
    let board = session.project();
    let note = session.create(board, json!({ "Note": { "text": "Hero shot" } }));
    session.ok("comment_start", json!({ "board": board, "item": note, "text": "Warmer?" }));
    session.ok("items_delete", json!({ "board": board, "items": [note] }));
    let list = session.ok("comment_list", json!({ "board": board }));
    assert_eq!(list["threads"][0]["anchor_is_deleted"], true);
}

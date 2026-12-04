//! MCP tests for the page (DR5.3) and comment card (DR5.18) tools: each tool called over JSON-RPC on an offline
//! project, with the result checked in the saved workspace or the tool's answer.

use crate::common;

use crate::common::Session;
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

// ------------------------------------------------------------------ a thread about words or a place (DR10.5.1)

fn thread_of(session: &common::Session, board: u64, thread: u64) -> fc_core::kinds::CommentThread {
    match session.item(board, thread).kind {
        ItemKind::Comment(saved) => saved,
        other => panic!("not a comment: {other:?}"),
    }
}

#[test]
fn an_agent_review_comment_quotes_some_words_and_comment_list_says_when_they_are_edited_away() {
    let mut session = Session::new();
    let board = session.project();
    let note = session.create(board, json!({ "Note": { "text": "Moody light, too dark for the cover" } }));
    let args = json!({
        "board": board, "item": note, "text": "Lift the shadows?", "quote": { "text": "too dark", "start": 0 }
    });
    let started = session.ok("comment_start", args);
    let thread = started["items"][0].as_u64().unwrap();
    let saved = thread_of(&session, board, thread);
    assert_eq!(saved.anchor, Some(note));
    let quote = saved.quote.expect("the thread quotes the words");
    assert_eq!((quote.text.as_str(), quote.start), ("too dark", 13), "the place the words really begin at");
    assert_eq!(saved.messages[0].posted.by, fc_core::Author::Agent { client: "kiro".into() }, "marked as the agent's");

    let listed = session.ok("comment_list", json!({ "board": board, "item": note }));
    assert_eq!(listed["threads"][0]["quote"], json!({ "text": "too dark", "start": 13 }));
    assert_eq!(listed["threads"][0]["is_quote_in_text"], true);

    let edit = json!({ "board": board, "item": note, "text": "Moody light, far too bright" });
    session.ok("item_update", edit);
    let listed = session.ok("comment_list", json!({ "board": board, "item": note }));
    assert_eq!(listed["threads"][0]["is_quote_in_text"], false, "the words were edited away");
    assert_eq!(listed["threads"][0]["quote"]["text"], "too dark", "the thread keeps them");
    assert_eq!(listed["open_counts"][note.to_string()], 1, "it still counts on its item");
}

#[test]
fn a_review_comment_on_words_that_are_not_there_or_on_an_item_with_no_text_is_a_tool_error_that_creates_nothing() {
    let mut session = Session::new();
    let board = session.project();
    let note = session.create(board, json!({ "Note": { "text": "Moody light" } }));
    let wall = session.create(board, json!({ "Wall": { "title": "Refs" } }));
    let before = session.item_count(board);
    let missing = json!({ "board": board, "item": note, "text": "x", "quote": { "text": "too dark" } });
    let error = session.fail("comment_start", missing);
    assert!(error.contains("not in item") && error.contains("Markdown marks included"), "{error}");
    let no_text = json!({ "board": board, "item": wall, "text": "x", "quote": { "text": "Refs" } });
    assert!(session.fail("comment_start", no_text).contains("no text to quote"));
    let both = json!({
        "board": board, "item": note, "text": "x",
        "quote": { "text": "Moody" }, "spot": { "x": 0.5, "y": 0.5 }
    });
    assert!(session.fail("comment_start", both).contains("not both"));
    assert_eq!(session.item_count(board), before, "refused calls change nothing");
}

#[test]
fn a_review_comment_points_at_a_place_on_an_item_and_a_place_off_the_item_is_refused() {
    let mut session = Session::new();
    let board = session.project();
    let image = session.create(board, json!({ "Note": { "text": "Hero shot" } }));
    let args = json!({ "board": board, "item": image, "text": "Blown highlights here", "spot": { "x": 0.8, "y": 0.2 } });
    let thread = session.ok("comment_start", args)["items"][0].as_u64().unwrap();
    let saved = thread_of(&session, board, thread);
    assert_eq!(saved.spot, Some(fc_core::kinds::comment::Spot { x: 0.8, y: 0.2 }));
    assert_eq!(saved.quote, None);
    let listed = session.ok("comment_list", json!({ "board": board }));
    // The answer is JSON numbers made from f32, so 0.8 comes back as 0.800000011920929.
    let spot = &listed["threads"][0]["spot"];
    assert!((spot["x"].as_f64().unwrap() - 0.8).abs() < 1e-6 && (spot["y"].as_f64().unwrap() - 0.2).abs() < 1e-6);
    assert!(listed["threads"][0].get("quote").is_none(), "no quote key for a thread about a place");

    let off = json!({ "board": board, "item": image, "text": "x", "spot": { "x": 1.4, "y": 0.2 } });
    assert!(session.fail("comment_start", off).contains("between 0 and 1"));
}

#[test]
fn comment_anchor_changes_what_a_thread_is_about_and_detaching_clears_it() {
    let mut session = Session::new();
    let board = session.project();
    let note = session.create(board, json!({ "Note": { "text": "Moody light, too dark" } }));
    let started = session.ok("comment_start", json!({ "board": board, "item": note, "text": "Hm" }));
    let thread = started["items"][0].as_u64().unwrap();

    let quote = json!({ "text": "too dark" });
    session.ok("comment_anchor", json!({ "board": board, "item": thread, "target": note, "quote": quote }));
    assert_eq!(thread_of(&session, board, thread).quote.map(|quote| quote.start), Some(13));
    let place = json!({ "x": 0.1, "y": 0.9 });
    session.ok("comment_anchor", json!({ "board": board, "item": thread, "target": note, "spot": place }));
    let saved = thread_of(&session, board, thread);
    assert_eq!((saved.quote, saved.spot.is_some()), (None, true), "a place replaces the words");
    session.ok("comment_anchor", json!({ "board": board, "item": thread, "target": note }));
    let saved = thread_of(&session, board, thread);
    assert_eq!((saved.anchor, saved.spot), (Some(note), None), "no words and no place: the whole item");

    let detach_with_words = json!({ "board": board, "item": thread, "quote": { "text": "too dark" } });
    assert!(session.fail("comment_anchor", detach_with_words).contains("send `target`"));
    session.ok("comment_anchor", json!({ "board": board, "item": thread }));
    assert_eq!(thread_of(&session, board, thread).anchor, None, "detached");
}

#[test]
fn item_create_checks_the_shape_of_a_thread_made_with_words_or_a_place() {
    let mut session = Session::new();
    let board = session.project();
    let note = session.create(board, json!({ "Note": { "text": "Moody light" } }));
    let free = json!({ "Comment": { "quote": { "text": "Moody" } } });
    let error = session.fail("item_create", json!({ "board": board, "kind": free }));
    assert!(error.contains("set `anchor`"), "{error}");
    let both = json!({ "Comment": { "anchor": note, "quote": { "text": "Moody" }, "spot": { "x": 0.5, "y": 0.5 } } });
    assert!(session.fail("item_create", json!({ "board": board, "kind": both })).contains("not both"));
    let fine = json!({ "Comment": { "anchor": note, "spot": { "x": 0.5, "y": 0.5 } } });
    session.ok("item_create", json!({ "board": board, "kind": fine }));
}

#[test]
fn the_comment_tools_describe_quote_and_spot_to_the_agent() {
    let mut session = Session::new();
    let list = session.rpc("tools/list", json!({}));
    let tools = list["result"]["tools"].as_array().unwrap();
    for name in ["comment_start", "comment_anchor"] {
        let tool = tools.iter().find(|tool| tool["name"] == name).unwrap();
        let properties = &tool["inputSchema"]["properties"];
        assert!(properties.get("quote").is_some() && properties.get("spot").is_some(), "{name} takes quote and spot");
    }
    let schema = tools.iter().find(|tool| tool["name"] == "comment_start").unwrap()["inputSchema"].to_string();
    assert!(schema.contains("Markdown marks included") && schema.contains("top-left"), "{schema}");
}

#[test]
fn the_guide_and_the_instructions_tell_an_agent_how_to_review_with_comments() {
    let mut session = Session::new();
    let init = session.rpc("initialize", json!({ "protocolVersion": "2025-06-18" }));
    let instructions = init["result"]["instructions"].as_str().unwrap();
    for rule in ["comment_start", "quote", "spot", "comment_list"] {
        assert!(instructions.contains(rule), "the instructions say {rule:?}");
    }
    let guide = session.ok("draft_guide", json!({}));
    let guide = guide["guide"].as_str().unwrap();
    for rule in ["## 7. Review with comments", "`quote`", "`spot`", "`comment_list`", "`comment_add`", "marked as yours"] {
        assert!(guide.contains(rule), "the guide says {rule:?}");
    }
}

// ------------------------------------------------------------------ pin threads, moving, deleting, unread, search

fn frame_on(session: &mut Session, board: u64) -> u64 {
    let args = json!({
        "board": board, "kind": { "Frame": {} }, "pos": { "x": 0, "y": 0 }, "size": { "x": 400, "y": 200 }
    });
    session.ok("item_create", args)["items"][0].as_u64().unwrap()
}

fn pos_of(session: &Session, board: u64, item: u64) -> (f32, f32) {
    let pos = session.item(board, item).transform.pos;
    (pos.x, pos.y)
}

#[test]
fn an_agent_pins_a_comment_free_or_on_an_item_and_comment_list_says_where_it_is() {
    let mut session = Session::new();
    let board = session.project();
    let frame = frame_on(&mut session, board);
    let free = session.ok(
        "comment_start",
        json!({ "board": board, "presentation": "pin", "at": { "x": 50, "y": 60 }, "text": "Look here" }),
    )["items"][0]
        .as_u64()
        .unwrap();
    let tied = session.ok(
        "comment_start",
        json!({ "board": board, "item": frame, "presentation": "pin", "spot": { "x": 0.75, "y": 0.5 }, "text": "And here" }),
    )["items"][0]
        .as_u64()
        .unwrap();
    assert_eq!(pos_of(&session, board, free), (50.0, 60.0));
    assert_eq!(pos_of(&session, board, tied), (100.0, 0.0), "three quarters across the 400-wide frame");
    assert!(thread_of(&session, board, tied).is_pin());

    session.ok("items_move", json!({ "board": board, "moves": [{ "item": frame, "pos": { "x": 1000, "y": 0 } }] }));
    assert_eq!(pos_of(&session, board, tied), (1100.0, 0.0), "the pin follows its frame and has no card beside it");

    let listed = session.ok("comment_list", json!({ "board": board }));
    let threads = listed["threads"].as_array().unwrap();
    assert_eq!(threads[0]["presentation"], "pin");
    assert_eq!(threads[0]["at"], json!({ "x": 50.0, "y": 60.0 }));
    assert_eq!(threads[1]["anchor"], frame);
    assert_eq!(threads[1]["at"], json!({ "x": 1100.0, "y": 0.0 }));
}

#[test]
fn a_pin_about_an_area_and_a_pin_that_asks_for_too_much_is_a_tool_error() {
    let mut session = Session::new();
    let board = session.project();
    let frame = frame_on(&mut session, board);
    let area = json!({ "x": 0.25, "y": 0.5, "width": 0.5, "height": 0.25 });
    let started = session.ok("comment_start", json!({
        "board": board, "item": frame, "presentation": "pin", "area": area, "text": "This part"
    }));
    let pin = started["items"][0].as_u64().unwrap();
    let saved = thread_of(&session, board, pin);
    assert_eq!(saved.spot, Some(fc_core::kinds::comment::Spot { x: 0.25, y: 0.5 }), "the corner is the spot");
    let listed = session.ok("comment_list", json!({ "board": board }));
    assert_eq!(listed["threads"][0]["area"], area);

    let before = session.item_count(board);
    let too_wide = json!({ "x": 0.8, "y": 0.0, "width": 0.5, "height": 0.5 });
    let error = session.fail("comment_start", json!({
        "board": board, "item": frame, "presentation": "pin", "area": too_wide
    }));
    assert!(error.contains("inside"), "{error}");
    let error = session.fail("comment_start", json!({ "board": board, "presentation": "pin", "text": "x" }));
    assert!(error.contains("needs `at`"), "{error}");
    let error = session.fail("comment_start", json!({ "board": board, "text": "x" }));
    assert!(error.contains("send `item`"), "{error}");
    assert_eq!(session.item_count(board), before, "nothing was created");
}

#[test]
fn comment_move_drags_a_pin_between_a_frame_and_the_canvas_and_one_undo_puts_it_back() {
    let mut session = Session::new();
    let board = session.project();
    let frame = frame_on(&mut session, board);
    let started = session.ok(
        "comment_start",
        json!({ "board": board, "presentation": "pin", "at": { "x": 50, "y": 60 }, "text": "Look" }),
    );
    let pin = started["items"][0].as_u64().unwrap();
    session.ok("history_checkpoint", json!({}));

    let to = json!({ "kind": "anchored", "item": frame, "spot": { "x": 1.0, "y": 1.0 } });
    session.ok("comment_move", json!({ "board": board, "item": pin, "to": to }));
    assert_eq!(thread_of(&session, board, pin).anchor, Some(frame));
    assert_eq!(pos_of(&session, board, pin), (200.0, 100.0), "the frame's bottom-right corner");
    session.ok("history_undo", json!({}));
    assert_eq!(thread_of(&session, board, pin).anchor, None, "one undo step");
    assert_eq!(pos_of(&session, board, pin), (50.0, 60.0));

    session.ok("comment_move", json!({ "board": board, "item": pin, "to": { "kind": "free", "at": { "x": -5, "y": -6 } } }));
    assert_eq!(pos_of(&session, board, pin), (-5.0, -6.0));

    let card = session.ok("comment_start", json!({ "board": board, "item": frame, "text": "A card" }));
    let card = card["items"][0].as_u64().unwrap();
    let error = session.fail("comment_move", json!({ "board": board, "item": card, "to": { "kind": "free", "at": { "x": 0, "y": 0 } } }));
    assert!(error.contains("only a pin"), "{error}");
}

#[test]
fn comment_delete_thread_removes_the_whole_thread_and_so_does_deleting_a_pin_s_first_message() {
    let mut session = Session::new();
    let board = session.project();
    let first = session.ok(
        "comment_start",
        json!({ "board": board, "presentation": "pin", "at": { "x": 1, "y": 1 }, "text": "One" }),
    )["items"][0]
        .as_u64()
        .unwrap();
    session.ok("comment_add", json!({ "board": board, "item": first, "text": "Reply" }));
    let before = session.item_count(board);
    session.ok("comment_delete_thread", json!({ "board": board, "item": first }));
    assert_eq!(session.item_count(board), before - 1);

    let second = session.ok(
        "comment_start",
        json!({ "board": board, "presentation": "pin", "at": { "x": 2, "y": 2 }, "text": "Two" }),
    )["items"][0]
        .as_u64()
        .unwrap();
    session.ok("comment_delete", json!({ "board": board, "item": second, "comment": 1 }));
    assert_eq!(session.item_count(board), before - 1, "deleting the first message deleted the thread");

    let note = session.create(board, json!({ "Note": { "text": "n" } }));
    let error = session.fail("comment_delete_thread", json!({ "board": board, "item": note }));
    assert!(error.contains("comment"), "{error}");
}

#[test]
fn comment_read_unread_makes_a_read_thread_unread_again_and_survives_a_restart() {
    let mut session = Session::new();
    let board = session.project();
    let note = session.create(board, json!({ "Note": { "text": "Hero shot" } }));
    let started = session.ok("comment_start", json!({ "board": board, "item": note, "text": "Warmer?" }));
    let thread = started["items"][0].as_u64().unwrap();
    session.ok("comment_read", json!({ "board": board, "threads": [thread] }));
    let unread = session.ok("comment_list", json!({ "board": board, "filter": "unread" }));
    assert!(unread["threads"].as_array().unwrap().is_empty());

    let marked = session.ok("comment_read", json!({ "board": board, "threads": [thread], "unread": true }));
    assert_eq!(marked["marked"], 1);
    session.restart();
    let unread = session.ok("comment_list", json!({ "board": board, "filter": "unread" }));
    assert_eq!(unread["threads"][0]["thread"], thread, "unread again, also after a restart");

    let error = session.fail("comment_read", json!({ "board": board, "unread": true }));
    assert!(error.contains("needs `threads`"), "{error}");
}

#[test]
fn comment_list_searches_by_text_or_person_and_sorts() {
    let mut session = Session::new();
    let board = session.project();
    let note = session.create(board, json!({ "Note": { "text": "Hero shot" } }));
    let warm = session.ok("comment_start", json!({ "board": board, "item": note, "text": "Warm tones" }));
    let warm = warm["items"][0].as_u64().unwrap();
    session.ok("comment_start", json!({ "board": board, "item": note, "text": "Crop tighter" }));

    let found = session.ok("comment_list", json!({ "board": board, "query": "WARM" }));
    assert_eq!(found["threads"].as_array().unwrap().len(), 1);
    assert_eq!(found["threads"][0]["thread"], warm);
    let by_agent = session.ok("comment_list", json!({ "board": board, "query": "@kiro" }));
    assert_eq!(by_agent["threads"].as_array().unwrap().len(), 2, "both were written through kiro");
    let mine = session.ok("comment_list", json!({ "board": board, "query": "@me" }));
    assert!(mine["threads"].as_array().unwrap().is_empty(), "the agent's threads are not yours");
    let sorted = session.ok("comment_list", json!({ "board": board, "sort": "unread" }));
    assert_eq!(sorted["threads"].as_array().unwrap().len(), 2);
    let project = session.ok("comment_list", json!({ "board": board, "scope": "project", "query": "crop", "sort": "newest" }));
    assert_eq!(project["threads"].as_array().unwrap().len(), 1);
    session.fail("comment_list", json!({ "board": board, "sort": "sideways" }));
}

#[test]
fn a_thread_saved_before_pins_still_answers_comment_list_as_a_card() {
    let mut session = Session::new();
    let board = session.project();
    let thread = session.create(board, json!({ "Comment": { "messages": [{ "text": "Old thread" }] } }));
    let listed = session.ok("comment_list", json!({ "board": board }));
    assert_eq!(listed["threads"][0]["presentation"], "card");
    assert!(listed["threads"][0].get("at").is_none(), "{listed}");
    assert!(!thread_of(&session, board, thread).is_pin());
}

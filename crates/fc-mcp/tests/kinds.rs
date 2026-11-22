//! MCP tests for the item kinds, project fields and agent turns: every kind can be created over MCP
//! with full data, its tools reach it, and an agent's turn undoes in one step.

mod common;

use common::Session;
use fc_core::ItemKind;
use fc_core::author::Author;
use serde_json::json;

#[test]
fn an_agent_turn_is_one_undo_step_and_checkpoint_ends_it() {
    let mut session = Session::new();
    let board = session.project();
    for text in ["a", "b", "c"] {
        session.create(board, json!({ "Note": { "text": text } }));
    }
    session.ok("history_checkpoint", json!({}));
    session.create(board, json!({ "Note": { "text": "d" } }));
    assert_eq!(session.item_count(board), 4);
    session.ok("history_undo", json!({}));
    assert_eq!(session.item_count(board), 3, "the second turn");
    session.ok("history_undo", json!({}));
    assert_eq!(session.item_count(board), 0, "the whole first turn at once");
}

#[test]
fn changes_are_signed_by_the_client() {
    let mut session = Session::new();
    let board = session.project();
    let note = session.create(board, json!({ "Note": { "text": "boo" } }));
    let created = session.item(board, note).created.unwrap();
    assert_eq!(created.by, Author::Agent { client: "kiro".into() });
    assert!(created.at_ms > 0);
    let view = session.ok("board_read", json!({ "board": board }));
    assert_eq!(view["items"][0]["created"]["by"], json!({ "type": "agent", "client": "kiro" }));
}

#[test]
fn every_kind_can_be_created_over_mcp() {
    let mut session = Session::new();
    let board = session.project();
    let color = session.ok("project_color_create", json!({ "project": board, "hex": "#7C3AED", "name": "Violet" }))["colors"][0].clone();
    let font = session.ok("project_font_create", json!({ "project": board, "family": "Inter", "weights": [400, 600] }))["fonts"][0].clone();
    let kinds = [
        json!({ "Page": { "title": "Plot", "content": "# Act I" } }),
        json!({ "Bookmark": { "url": "https://vimeo.com/76979871" } }),
        json!({ "Map": { "name": "Manor", "location": { "latitude": 51.5, "longitude": -0.1 } } }),
        json!({ "File": { "file_name": "script.pdf" } }),
        json!({ "ImageStack": { "images": [{ "asset": "a.png", "media": "Image", "size": { "x": 100, "y": 80 } }] } }),
        json!({ "Swatch": { "color": color } }),
        json!({ "Font": { "font": font, "sample": "Boo" } }),
        json!({ "Todo": { "title": "Props", "tasks": [{ "text": "Candles", "assignees": [0] }] } }),
        json!({ "Table": { "columns": [{ "name": "Shot" }], "rows": [{ "cells": { "0": "Wide" } }] } }),
        json!({ "Kanban": { "columns": [{ "name": "To do" }], "tickets": [{ "column": 0, "title": "Cast" }] } }),
        json!({ "Drawing": { "strokes": [{ "points": [{ "x": 0, "y": 0 }], "color": [0, 0, 0, 255], "width": 2 }] } }),
        json!({ "Comment": { "messages": [{ "text": "Too bright?" }] } }),
        json!({ "Audio": { "url": "https://example.com/howl.mp3", "title": "Howl" } }),
    ];
    for kind in kinds {
        let label = kind.as_object().unwrap().keys().next().unwrap().clone();
        let item = session.create(board, kind);
        let found = session.item(board, item);
        assert_eq!(serde_json::to_value(&found.kind).unwrap().as_object().unwrap().keys().next(), Some(&label));
    }
    let view = session.ok("board_read", json!({ "board": board }));
    assert_eq!(view["project"]["colors"][0]["name"], "Violet");
    assert_eq!(view["people"][0]["id"], 0);
}

#[test]
fn kind_tools_edit_their_kind() {
    let mut session = Session::new();
    let board = session.project();
    let todo = session.create(board, json!({ "Todo": {} }));
    let task = session.ok("todo_task_add", json!({ "board": board, "item": todo, "text": "Fog" }))["parts"][0].clone();
    session.ok("todo_task_update", json!({ "board": board, "item": todo, "task": task, "is_done": true, "due_date": "2026-10-31" }));
    let ItemKind::Todo(list) = session.item(board, todo).kind else { panic!() };
    assert!(list.tasks[0].is_done);
    assert!(session.fail("todo_task_update", json!({ "board": board, "item": todo, "task": task, "due_date": "soon" })).contains("YYYY-MM-DD"));

    let comment = session.create(board, json!({ "Comment": {} }));
    session.ok("comment_add", json!({ "board": board, "item": comment, "text": "Darker" }));
    let ItemKind::Comment(thread) = session.item(board, comment).kind else { panic!() };
    assert_eq!(thread.messages[0].posted.by, Author::Agent { client: "kiro".into() });

    let error = session.fail("table_cell_set", json!({ "board": board, "item": todo, "row": 1, "column": 1, "value": "x" }));
    assert!(error.contains("not a table"), "{error}");
}

#[test]
fn project_fields_board_settings_and_lines() {
    let mut session = Session::new();
    let board = session.project();
    session.ok("project_update", json!({ "project": board, "status": "in_progress", "description": "A haunted manor" }));
    session.ok("board_update", json!({ "board": board, "grid_shown": true, "color": { "type": "palette", "name": "purple" } }));
    let tree = session.ok("workspace_tree", json!({}));
    assert_eq!(tree["result"][0]["status"], "in_progress");
    let view = session.ok("board_read", json!({ "board": board }));
    assert_eq!(view["settings"]["grid"]["is_shown"], true);
    assert_eq!(view["project"]["description"], "A haunted manor");

    let note = session.create(board, json!({ "Note": { "text": "hall" } }));
    let line = json!({ "board": board, "from": { "point": { "x": -100, "y": 0 } }, "to": { "item": note } });
    let link = session.ok("line_create", line)["links"][0].clone();
    session.ok("link_style", json!({ "board": board, "link": link, "style": "dotted", "end_head": "diamond" }));
    let view = session.ok("board_read", json!({ "board": board }));
    assert_eq!(view["links"][0]["style"], "dotted");
    assert_eq!(view["links"][0]["from"], json!({ "point": { "x": -100.0, "y": 0.0 } }));
}

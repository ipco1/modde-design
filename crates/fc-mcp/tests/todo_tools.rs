//! To-do tools over MCP (DR5.13): what the card's keyboard, checkbox, drag handle and menus do, checked in the
//! saved workspace. The list rules themselves are tested in fc-core's `kinds/todo.rs`.

mod common;

use common::Session;
use fc_core::ItemKind;
use fc_core::kinds::TodoList;
use serde_json::json;

fn list(session: &Session, board: u64, item: u64) -> TodoList {
    match session.item(board, item).kind {
        ItemKind::Todo(list) => list,
        other => panic!("not a to-do list: {other:?}"),
    }
}

/// The list as (text, indent).
fn shape(list: &TodoList) -> Vec<(&str, u8)> {
    list.tasks.iter().map(|task| (task.text.as_str(), task.indent)).collect()
}

#[test]
fn dragging_a_task_moves_it_with_its_subtasks_in_its_list() {
    let mut session = Session::new();
    let board = session.project();
    let tasks = json!([{ "text": "Party" }, { "text": "Cake", "indent": 1 }, { "text": "Music" }]);
    let todo = session.create(board, json!({ "Todo": { "tasks": tasks } }));
    let party = list(&session, board, todo).tasks[0].id.0;
    session.ok("todo_task_move", json!({ "board": board, "item": todo, "task": party, "index": 1, "indent": 1 }));
    assert_eq!(shape(&list(&session, board, todo)), [("Music", 0), ("Party", 1), ("Cake", 2)]);
}

#[test]
fn dragging_a_task_onto_another_list_moves_it_there_with_new_ids() {
    let mut session = Session::new();
    let board = session.project();
    let from = session.create(board, json!({ "Todo": { "tasks": [{ "text": "Fog" }, { "text": "Bats" }] } }));
    let to = session.create(board, json!({ "Todo": { "tasks": [{ "text": "Candles" }] } }));
    let fog = list(&session, board, from).tasks[0].id.0;
    let transfer = json!({ "board": board, "item": from, "task": fog, "to": to, "index": 0 });
    let outcome = session.ok("todo_task_transfer", transfer);
    assert_eq!(outcome["parts"], json!([2]));
    assert_eq!(shape(&list(&session, board, from)), [("Bats", 0)]);
    assert_eq!(shape(&list(&session, board, to)), [("Fog", 0), ("Candles", 0)]);
    assert_eq!(session.item_count(board), 2, "moving a task adds no item");
    let error = session.fail("todo_task_transfer", json!({ "board": board, "item": to, "task": 2, "to": to }));
    assert!(error.contains("todo_task_move"), "{error}");
}

#[test]
fn a_list_with_several_tasks_and_no_title_has_a_suggested_title() {
    let mut session = Session::new();
    let board = session.project();
    let tasks = json!([{ "text": "Buy candles" }, { "text": "Buy pumpkins" }, { "text": "Carve pumpkins" }]);
    let todo = session.create(board, json!({ "Todo": { "tasks": tasks } }));
    let suggestion = session.ok("todo_suggest_title", json!({ "board": board, "item": todo }));
    assert_eq!(suggestion["title"], "Pumpkins");
    session.ok("todo_update", json!({ "board": board, "item": todo, "title": "Pumpkins" }));
    assert_eq!(session.ok("todo_suggest_title", json!({ "board": board, "item": todo })), json!({}));
    let note = session.create(board, json!({ "Note": { "text": "" } }));
    assert!(session.fail("todo_suggest_title", json!({ "board": board, "item": note })).contains("not a to-do list"));
}

#[test]
fn due_date_reminder_and_assignee_come_from_the_task_menu() {
    let mut session = Session::new();
    let board = session.project();
    let todo = session.create(board, json!({ "Todo": { "tasks": [{ "text": "Fog" }] } }));
    let update = json!({
        "board": board, "item": todo, "task": 1,
        "due_date": "2026-10-31", "due_time": "18:00", "reminder": "2026-10-30T09:00", "assignees": [0],
    });
    session.ok("todo_task_update", update);
    let task = list(&session, board, todo).tasks[0].clone();
    assert_eq!(task.due_time.as_deref(), Some("18:00"));
    assert_eq!(task.reminder.as_deref(), Some("2026-10-30T09:00"));
    assert_eq!(task.assignees.len(), 1);
    let unknown = json!({ "board": board, "item": todo, "task": 1, "assignees": [99] });
    assert!(session.fail("todo_task_update", unknown).contains("people list"));
    let clear = json!({ "board": board, "item": todo, "task": 1, "due_date": null, "reminder": null });
    session.ok("todo_task_update", clear);
    assert_eq!(list(&session, board, todo).tasks[0].due_date, None);
}

#[test]
fn a_removed_person_comes_off_their_tasks_and_the_local_user_cannot_be_removed() {
    let mut session = Session::new();
    let board = session.project();
    let todo = session.create(board, json!({ "Todo": { "tasks": [{ "text": "Dig" }] } }));
    let task = list(&session, board, todo).tasks[0].id.0;
    let ana = session.ok("people_add", json!({ "name": "Ana" }))["people"][0].clone();
    session.ok("todo_task_update", json!({ "board": board, "item": todo, "task": task, "assignees": [ana] }));
    assert_eq!(list(&session, board, todo).tasks[0].assignees.len(), 1);

    session.ok("people_remove", json!({ "person": ana }));
    assert!(list(&session, board, todo).tasks[0].assignees.is_empty(), "the task let go of them");
    let read = session.ok("board_read", json!({ "board": board }));
    let names: Vec<&str> = read["people"].as_array().unwrap().iter().filter_map(|p| p["name"].as_str()).collect();
    assert_eq!(names, ["Me"]);

    let again = session.fail("people_remove", json!({ "person": ana }));
    assert!(again.contains("not in the people list"), "{again}");
    let local = session.fail("people_remove", json!({ "person": 0 }));
    assert!(local.contains("renamed"), "{local}");
}

#[test]
fn a_person_added_to_the_people_list_can_be_assigned_and_renamed() {
    let mut session = Session::new();
    let board = session.project();
    let todo = session.create(board, json!({ "Todo": { "tasks": [{ "text": "Dig" }] } }));
    let task = list(&session, board, todo).tasks[0].id.0;
    let stranger = json!({ "board": board, "item": todo, "task": task, "assignees": [7] });
    let unknown = session.fail("todo_task_update", stranger);
    assert!(unknown.contains("not in the people list"), "{unknown}");

    let ana = session.ok("people_add", json!({ "name": "Ana" }))["people"][0].clone();
    session.ok("todo_task_update", json!({ "board": board, "item": todo, "task": task, "assignees": [ana] }));
    assert_eq!(list(&session, board, todo).tasks[0].assignees.len(), 1);
    session.ok("people_rename", json!({ "person": ana, "name": "Ana Ruiz" }));
    let read = session.ok("board_read", json!({ "board": board }));
    let names: Vec<&str> = read["people"].as_array().unwrap().iter().filter_map(|p| p["name"].as_str()).collect();
    assert_eq!(names, ["Me", "Ana Ruiz"]);
}

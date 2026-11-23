//! Task tools over MCP (DR8): what My tasks, the calendar and a task's menu do, checked in the saved workspace. The
//! rules themselves are tested in fc-core's `tasks/tests.rs`.

mod common;

use common::Session;
use fc_core::ItemKind;
use fc_core::kinds::{Kanban, TodoList};
use serde_json::{Value, json};

fn list(session: &Session, board: u64, item: u64) -> TodoList {
    match session.item(board, item).kind {
        ItemKind::Todo(list) => list,
        other => panic!("not a to-do list: {other:?}"),
    }
}

fn kanban(session: &Session, board: u64, item: u64) -> Kanban {
    match session.item(board, item).kind {
        ItemKind::Kanban(kanban) => kanban,
        other => panic!("not a kanban: {other:?}"),
    }
}

fn titles(listed: &Value) -> Vec<&str> {
    listed["tasks"].as_array().unwrap().iter().map(|task| task["title"].as_str().unwrap()).collect()
}

/// A board with a to-do list (Fog, Bats) and a kanban (To do, Done) with a ticket (Script).
fn board_with_tasks(session: &mut Session) -> (u64, u64, u64) {
    let board = session.project();
    let todo = session.create(board, json!({ "Todo": { "tasks": [{ "text": "Fog" }, { "text": "Bats" }] } }));
    let columns = json!([{ "name": "To do" }, { "name": "Done" }]);
    let tickets = json!([{ "column": 0, "title": "Script" }]);
    let kanban = session.create(board, json!({ "Kanban": { "columns": columns, "tickets": tickets } }));
    (board, todo, kanban)
}

#[test]
fn task_list_shows_my_tasks_and_tickets_grouped_by_date() {
    let mut session = Session::new();
    let (board, todo, kanban) = board_with_tasks(&mut session);
    let fog = json!({ "kind": "todo", "board": board, "item": todo, "task": 1 });
    let script = json!({ "kind": "ticket", "board": board, "item": kanban, "ticket": 1 });
    session.ok("task_update", json!({ "task": fog, "assignees": [0], "due_date": "2026-11-25", "due_time": "18:00" }));
    session.ok("task_update", json!({ "task": script, "assignees": [0], "due_date": "2026-11-24" }));

    let listed = session.ok("task_list", json!({ "today": "2026-11-25" }));
    assert_eq!(titles(&listed), ["Script", "Fog"]);
    assert_eq!(listed["tasks"][0]["group"], "overdue");
    assert_eq!(listed["tasks"][0]["state"], "To do");
    assert_eq!(listed["tasks"][1]["group"], "today");
    assert_eq!(listed["tasks"][1]["task"], fog);
    let everyone = session.ok("task_list", json!({ "today": "2026-11-25", "everyone": true }));
    assert_eq!(titles(&everyone), ["Script", "Fog", "Bats"]);
    assert!(session.fail("task_list", json!({ "from": "soon" })).contains("YYYY-MM-DD"));
    // Without `today`, the server counts from its own date.
    assert!(session.ok("task_list", json!({}))["today"].as_str().unwrap().len() == 10);
}

#[test]
fn task_update_marks_a_ticket_done_by_moving_it_to_the_last_column() {
    let mut session = Session::new();
    let (board, _, kanban_item) = board_with_tasks(&mut session);
    let script = json!({ "kind": "ticket", "board": board, "item": kanban_item, "ticket": 1 });
    session.ok("task_update", json!({ "task": script, "is_done": true, "reminder": "2026-11-24T09:00" }));
    let saved = kanban(&session, board, kanban_item);
    assert_eq!(saved.tickets[0].column, saved.columns[1].id);
    assert_eq!(saved.tickets[0].reminder.as_deref(), Some("2026-11-24T09:00"));
}

#[test]
fn task_assign_new_adds_a_person_and_assigns_them() {
    let mut session = Session::new();
    let (board, todo, _) = board_with_tasks(&mut session);
    let fog = json!({ "kind": "todo", "board": board, "item": todo, "task": 1 });
    let outcome = session.ok("task_assign_new", json!({ "task": fog, "name": "Igor" }));
    let igor = outcome["people"][0].as_u64().unwrap();
    assert_eq!(list(&session, board, todo).tasks[0].assignees[0].0, igor);
    assert!(session.fail("task_assign_new", json!({ "task": fog, "name": "" })).contains("name"));
}

#[test]
fn a_linked_task_follows_its_ticket_and_unlinking_stops_it() {
    let mut session = Session::new();
    let (board, todo, kanban_item) = board_with_tasks(&mut session);
    let bats = json!({ "board": board, "item": todo, "task": 2 });
    let outcome = session.ok("task_link", json!({ "task": bats, "kanban": kanban_item }));
    let ticket = outcome["parts"][0].as_u64().unwrap();
    assert_eq!(session.item_count(board), 2, "sharing adds a ticket to the kanban, not a card");
    let done = kanban(&session, board, kanban_item).columns[1].id.0;
    session.ok("kanban_ticket_move", json!({ "board": board, "item": kanban_item, "ticket": ticket, "column": done }));
    assert!(list(&session, board, todo).tasks[1].is_done, "the ticket's move ticked the task");
    let listed = session.ok("task_list", json!({ "everyone": true, "include_done": true, "today": "2026-11-25" }));
    assert_eq!(titles(&listed), ["Fog", "Bats", "Script"], "the shared ticket is listed once, as its task");

    let task = json!({ "kind": "todo", "board": board, "item": todo, "task": 2 });
    session.ok("task_unlink", json!({ "task": task }));
    assert_eq!(list(&session, board, todo).tasks[1].ticket, None);
}

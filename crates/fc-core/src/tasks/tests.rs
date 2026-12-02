use super::*;
use crate::author::{Author, Stamp};
use crate::command::{self, Command, CommandError, ItemCreate, Outcome};
use crate::ids::{ColumnId, PersonId, TaskId};
use crate::kinds::kanban::{KanbanTicketDetach, KanbanTicketMove, KanbanTicketUpdate};
use crate::kinds::todo::TodoTaskUpdate;
use crate::kinds::{KanbanCommand, TodoCommand, TodoList};
use crate::math::V2;
use crate::model::ItemKind;
use crate::remote::WeekStart;
use crate::workspace::Workspace;
use serde_json::json;

const TODAY: &str = "2026-11-25"; // a Wednesday

fn run(ws: &mut Workspace, cmd: Command) -> Result<Outcome, CommandError> {
    command::apply(ws, &cmd, &Stamp::new(Author::User, 1_000))
}

fn create(ws: &mut Workspace, board: BoardId, kind: serde_json::Value) -> Id {
    let kind: ItemKind = serde_json::from_value(kind).unwrap();
    let create = ItemCreate { board, kind, pos: Some(V2::ZERO), size: None, name: None, wall: None, index: None };
    run(ws, Command::ItemCreate(create)).unwrap().items[0]
}

fn todo(ws: &Workspace, board: BoardId, item: Id) -> TodoList {
    match &ws.board(board).unwrap().doc.item(item).unwrap().kind {
        ItemKind::Todo(list) => list.clone(),
        other => panic!("{other:?}"),
    }
}

fn kanban(ws: &Workspace, board: BoardId, item: Id) -> Kanban {
    match &ws.board(board).unwrap().doc.item(item).unwrap().kind {
        ItemKind::Kanban(kanban) => kanban.clone(),
        other => panic!("{other:?}"),
    }
}

fn titles(list: &TaskList) -> Vec<&str> {
    list.tasks.iter().map(|task| task.entry.title.as_str()).collect()
}

fn mine(ws: &Workspace) -> TaskList {
    task_list(ws, None, &TaskListArgs::default(), TODAY).unwrap()
}

/// A project with a to-do list (Fog, Bats) and a kanban (To do, Doing, Done) with one ticket (Script).
struct Fixture {
    ws: Workspace,
    board: BoardId,
    list: Id,
    kanban: Id,
    columns: Vec<ColumnId>,
}

impl Fixture {
    fn new() -> Self {
        let mut ws = Workspace::default();
        let board = ws.add_project("Manor");
        let list = create(&mut ws, board, json!({ "Todo": { "tasks": [{ "text": "Fog" }, { "text": "Bats" }] } }));
        let columns = json!([{ "name": "To do" }, { "name": "Doing" }, { "name": "Done" }]);
        let tickets = json!([{ "column": 0, "title": "Script" }]);
        let kanban_item = create(&mut ws, board, json!({ "Kanban": { "columns": columns, "tickets": tickets } }));
        let columns = kanban(&ws, board, kanban_item).columns.iter().map(|column| column.id).collect();
        Fixture { ws, board, list, kanban: kanban_item, columns }
    }

    fn task(&self, index: usize) -> TodoTaskAt {
        let task = todo(&self.ws, self.board, self.list).tasks[index].id;
        TodoTaskAt { board: self.board, item: self.list, task }
    }

    fn ticket(&self, index: usize) -> TicketAt {
        let ticket = kanban(&self.ws, self.board, self.kanban).tickets[index].id;
        TicketAt { board: self.board, item: self.kanban, ticket }
    }

    fn update(&mut self, update: TaskUpdate) -> Result<Outcome, CommandError> {
        run(&mut self.ws, Command::Task(TaskCommand::Update(update)))
    }

    fn link_first_task(&mut self) -> TicketAt {
        let link = TaskLink { task: self.task(0), kanban_board: None, kanban: self.kanban, column: None };
        let outcome = run(&mut self.ws, Command::Task(TaskCommand::Link(link))).unwrap();
        TicketAt { board: self.board, item: self.kanban, ticket: TicketId(outcome.parts[0]) }
    }

    fn column_of(&self, ticket: TicketAt) -> ColumnId {
        kanban(&self.ws, self.board, self.kanban).ticket(ticket.ticket).unwrap().column
    }
}

fn assign_me(task: TaskRef) -> TaskUpdate {
    TaskUpdate { assignees: Some(vec![PersonId::LOCAL]), ..TaskUpdate::new(task) }
}

#[test]
fn date_groups_count_from_today_and_weeks_end_on_sunday() {
    assert_eq!(weekday(TODAY), Some(2));
    assert_eq!(date_group(Some("2026-11-24"), false, TODAY, WeekStart::Monday), DateGroup::Overdue);
    assert_eq!(date_group(Some("2026-11-24"), true, TODAY, WeekStart::Monday), DateGroup::Earlier);
    assert_eq!(date_group(Some(TODAY), false, TODAY, WeekStart::Monday), DateGroup::Today);
    assert_eq!(date_group(Some("2026-11-29"), false, TODAY, WeekStart::Monday), DateGroup::ThisWeek);
    assert_eq!(date_group(Some("2026-11-30"), false, TODAY, WeekStart::Monday), DateGroup::Later);
    assert_eq!(date_group(None, false, TODAY, WeekStart::Monday), DateGroup::NoDate);
    assert_eq!(date_group(Some("soon"), false, TODAY, WeekStart::Monday), DateGroup::NoDate);
    // On a Sunday the week has no days left.
    assert_eq!(date_group(Some("2026-11-30"), false, "2026-11-29", WeekStart::Monday), DateGroup::Later);
}

#[test]
fn this_week_ends_the_day_before_the_users_first_day_of_the_week() {
    // TODAY is Wednesday 2026-11-25.
    let saturday = "2026-11-28";
    let sunday = "2026-11-29";
    assert_eq!(date_group(Some(saturday), false, TODAY, WeekStart::Sunday), DateGroup::ThisWeek);
    assert_eq!(date_group(Some(sunday), false, TODAY, WeekStart::Sunday), DateGroup::Later, "Sunday starts the next");
    assert_eq!(date_group(Some("2026-11-27"), false, TODAY, WeekStart::Saturday), DateGroup::ThisWeek);
    assert_eq!(date_group(Some(saturday), false, TODAY, WeekStart::Saturday), DateGroup::Later);
    // On the first day of the week, the whole week is ahead.
    assert_eq!(date_group(Some("2026-12-05"), false, sunday, WeekStart::Sunday), DateGroup::ThisWeek);
}

#[test]
fn task_list_groups_by_the_week_start_its_caller_passes() {
    let mut fixture = Fixture::new();
    let script = TaskRef::Ticket(fixture.ticket(0));
    fixture.update(TaskUpdate { due_date: Some(Some("2026-11-29".into())), ..assign_me(script) }).unwrap();
    let group = |week_start| {
        let args = TaskListArgs { week_start, ..Default::default() };
        task_list(&fixture.ws, None, &args, TODAY).unwrap().tasks[0].group
    };
    assert_eq!(group(None), DateGroup::ThisWeek, "Monday weeks end on that Sunday");
    assert_eq!(group(Some(WeekStart::Sunday)), DateGroup::Later, "a Sunday week starts on it");
}

#[test]
fn my_tasks_lists_open_tasks_and_tickets_assigned_to_me_across_projects_by_date() {
    let mut fixture = Fixture::new();
    let other_project = fixture.ws.add_project("Crypt");
    let other_list = create(&mut fixture.ws, other_project, json!({ "Todo": { "tasks": [{ "text": "Candles" }] } }));
    let candles = TodoTaskAt { board: other_project, item: other_list, task: TaskId(1) };
    let candles_due = TaskUpdate { due_date: Some(Some("2026-11-24".into())), ..assign_me(TaskRef::Todo(candles)) };
    fixture.update(candles_due).unwrap();
    let script = TaskRef::Ticket(fixture.ticket(0));
    fixture.update(TaskUpdate { due_date: Some(Some(TODAY.into())), ..assign_me(script) }).unwrap();
    fixture.update(assign_me(TaskRef::Todo(fixture.task(1)))).unwrap();

    let list = mine(&fixture.ws);
    assert_eq!(titles(&list), ["Candles", "Script", "Bats"], "Fog is nobody's");
    let groups: Vec<DateGroup> = list.tasks.iter().map(|task| task.group).collect();
    assert_eq!(groups, [DateGroup::Overdue, DateGroup::Today, DateGroup::NoDate]);
    assert_eq!(list.tasks[0].entry.project_name, "Crypt");
    assert_eq!(list.tasks[1].entry.state.as_deref(), Some("To do"));

    let everyone = TaskListArgs { everyone: true, ..Default::default() };
    assert_eq!(task_list(&fixture.ws, None, &everyone, TODAY).unwrap().tasks.len(), 4);
    let crypt_only = TaskListArgs { project: Some(other_project), ..Default::default() };
    assert_eq!(titles(&task_list(&fixture.ws, None, &crypt_only, TODAY).unwrap()), ["Candles"]);
}

#[test]
fn done_tasks_are_listed_only_on_request_and_a_range_keeps_dated_tasks() {
    let mut fixture = Fixture::new();
    let fog = TaskRef::Todo(fixture.task(0));
    let bats = TaskRef::Todo(fixture.task(1));
    let fog_done = TaskUpdate { is_done: Some(true), due_date: Some(Some("2026-11-20".into())), ..assign_me(fog) };
    fixture.update(fog_done).unwrap();
    fixture.update(TaskUpdate { due_date: Some(Some("2026-12-02".into())), ..assign_me(bats) }).unwrap();
    assert_eq!(titles(&mine(&fixture.ws)), ["Bats"]);
    let with_done = TaskListArgs { include_done: true, ..Default::default() };
    let list = task_list(&fixture.ws, None, &with_done, TODAY).unwrap();
    assert_eq!(titles(&list), ["Bats", "Fog"]);
    assert_eq!(list.tasks[1].group, DateGroup::Earlier);

    let december = TaskListArgs { from: Some("2026-12-01".into()), to: Some("2026-12-31".into()), ..with_done };
    assert_eq!(titles(&task_list(&fixture.ws, None, &december, TODAY).unwrap()), ["Bats"]);
    let bad = TaskListArgs { from: Some("December".into()), ..Default::default() };
    assert!(task_list(&fixture.ws, None, &bad, TODAY).unwrap_err().contains("YYYY-MM-DD"));
}

#[test]
fn the_open_board_is_read_from_the_document_the_app_holds() {
    let mut fixture = Fixture::new();
    fixture.update(assign_me(TaskRef::Todo(fixture.task(0)))).unwrap();
    let open_doc = std::mem::take(&mut fixture.ws.board_mut(fixture.board).unwrap().doc);
    assert!(mine(&fixture.ws).tasks.is_empty());
    let list = task_list(&fixture.ws, Some((fixture.board, &open_doc)), &TaskListArgs::default(), TODAY).unwrap();
    assert_eq!(titles(&list), ["Fog"]);
}

#[test]
fn a_task_update_edits_a_to_do_task_like_its_menu() {
    let mut fixture = Fixture::new();
    let fog = fixture.task(0);
    let update = TaskUpdate {
        is_done: Some(true),
        due_date: Some(Some("2026-12-01".into())),
        due_time: Some(Some("18:00".into())),
        reminder: Some(Some("2026-11-30T09:00".into())),
        ..assign_me(TaskRef::Todo(fog))
    };
    fixture.update(update).unwrap();
    let task = &todo(&fixture.ws, fixture.board, fixture.list).tasks[0];
    assert!(task.is_done);
    assert_eq!((task.due_date.as_deref(), task.due_time.as_deref()), (Some("2026-12-01"), Some("18:00")));
    assert_eq!(task.reminder.as_deref(), Some("2026-11-30T09:00"));
    assert_eq!(task.assignees, [PersonId::LOCAL]);
    let bad_time = TaskUpdate { due_time: Some(Some("6pm".into())), ..TaskUpdate::new(TaskRef::Todo(fog)) };
    assert!(fixture.update(bad_time).unwrap_err().0.contains("HH:MM"));
    let stranger = TaskUpdate { assignees: Some(vec![PersonId(99)]), ..TaskUpdate::new(TaskRef::Todo(fog)) };
    assert!(fixture.update(stranger).is_err());
}

#[test]
fn marking_a_ticket_done_moves_it_to_the_last_column_and_back_to_the_first() {
    let mut fixture = Fixture::new();
    let script = fixture.ticket(0);
    let doing = fixture.columns[1];
    fixture.update(TaskUpdate { state: Some(doing), ..TaskUpdate::new(TaskRef::Ticket(script)) }).unwrap();
    assert_eq!(fixture.column_of(script), doing);
    fixture.update(TaskUpdate { is_done: Some(true), ..TaskUpdate::new(TaskRef::Ticket(script)) }).unwrap();
    assert_eq!(fixture.column_of(script), fixture.columns[2]);
    let everyone = TaskListArgs { everyone: true, include_done: true, ..Default::default() };
    let list = task_list(&fixture.ws, None, &everyone, TODAY).unwrap();
    assert!(list.tasks.iter().any(|task| task.entry.title == "Script" && task.entry.is_done));
    fixture.update(TaskUpdate { is_done: Some(false), ..TaskUpdate::new(TaskRef::Ticket(script)) }).unwrap();
    assert_eq!(fixture.column_of(script), fixture.columns[0]);

    let ticket_card = create(&mut fixture.ws, fixture.board, json!({ "Ticket": { "title": "Hearse" } }));
    let card = TaskRef::Ticket(TicketAt { board: fixture.board, item: ticket_card, ticket: TicketId::default() });
    let error = fixture.update(TaskUpdate { is_done: Some(true), ..TaskUpdate::new(card) }).unwrap_err();
    assert!(error.0.contains("kanban_ticket_attach"), "{error}");
    fixture.update(TaskUpdate { due_time: Some(Some("21:00".into())), ..TaskUpdate::new(card) }).unwrap();
}

#[test]
fn assigning_someone_new_adds_them_and_assigns_the_task_in_one_command() {
    let mut fixture = Fixture::new();
    let fog = TaskRef::Todo(fixture.task(0));
    let assign = TaskAssignNew { task: fog, name: " Igor ".into() };
    let outcome = run(&mut fixture.ws, Command::Task(TaskCommand::AssignNew(assign))).unwrap();
    let igor = outcome.people[0];
    assert!(fixture.ws.people.iter().any(|person| person.id == igor && person.name == "Igor"));
    assert_eq!(todo(&fixture.ws, fixture.board, fixture.list).tasks[0].assignees, [igor]);

    let people_before = fixture.ws.people.len();
    let nameless = TaskAssignNew { task: fog, name: "  ".into() };
    assert!(run(&mut fixture.ws, Command::Task(TaskCommand::AssignNew(nameless))).is_err());
    let no_task = TaskRef::Todo(TodoTaskAt { task: TaskId(99), ..fixture.task(0) });
    let missing = TaskAssignNew { task: no_task, name: "Ygor".into() };
    assert!(run(&mut fixture.ws, Command::Task(TaskCommand::AssignNew(missing))).is_err());
    assert_eq!(fixture.ws.people.len(), people_before, "a refused command adds nobody");
}

#[test]
fn a_shared_task_and_its_ticket_copy_their_edits_both_ways() {
    let mut fixture = Fixture::new();
    let fog = fixture.task(0);
    fixture.update(TaskUpdate { due_date: Some(Some("2026-12-01".into())), ..assign_me(TaskRef::Todo(fog)) }).unwrap();
    let ticket = fixture.link_first_task();
    let shared = kanban(&fixture.ws, fixture.board, fixture.kanban).ticket(ticket.ticket).unwrap().clone();
    assert_eq!((shared.title.as_str(), shared.due_date.as_deref()), ("Fog", Some("2026-12-01")));
    assert_eq!(shared.column, fixture.columns[0]);

    // Ticking the task on its card moves the ticket to Done.
    let (board, list, kanban_item) = (fixture.board, fixture.list, fixture.kanban);
    let tick = TodoTaskUpdate { board, item: list, task: fog.task, is_done: Some(true), ..Default::default() };
    run(&mut fixture.ws, Command::Todo(TodoCommand::TaskUpdate(tick))).unwrap();
    assert_eq!(fixture.column_of(ticket), fixture.columns[2]);

    // Dragging the ticket back to Doing un-ticks the task; renaming it renames the task.
    let doing = fixture.columns[1];
    let drag = KanbanTicketMove { board, item: kanban_item, ticket: ticket.ticket, column: doing, index: None };
    run(&mut fixture.ws, Command::Kanban(KanbanCommand::TicketMove(drag))).unwrap();
    let title = Some("Thick fog".to_owned());
    let rename = KanbanTicketUpdate { board, item: kanban_item, ticket: ticket.ticket, title, ..Default::default() };
    run(&mut fixture.ws, Command::Kanban(KanbanCommand::TicketUpdate(rename))).unwrap();
    let task = todo(&fixture.ws, fixture.board, fixture.list).tasks[0].clone();
    assert!(!task.is_done);
    assert_eq!(task.text, "Thick fog");

    // Listed once, as the task with the ticket's column as its state.
    let list = mine(&fixture.ws);
    assert_eq!(titles(&list), ["Thick fog"]);
    assert_eq!(list.tasks[0].entry.state.as_deref(), Some("Doing"));
    assert!(matches!(list.tasks[0].entry.task, TaskRef::Todo(_)));

    // The task's state is the ticket's column.
    fixture.update(TaskUpdate { state: Some(fixture.columns[2]), ..TaskUpdate::new(TaskRef::Todo(fog)) }).unwrap();
    assert_eq!(fixture.column_of(ticket), fixture.columns[2]);
    assert!(todo(&fixture.ws, fixture.board, fixture.list).tasks[0].is_done);
}

#[test]
fn sharing_survives_a_ticket_dragged_out_of_its_kanban() {
    let mut fixture = Fixture::new();
    let fog = fixture.task(0);
    let ticket = fixture.link_first_task();
    let (board, kanban_item) = (fixture.board, fixture.kanban);
    let detach = KanbanTicketDetach { board, item: kanban_item, ticket: ticket.ticket, pos: V2::ZERO };
    let card = run(&mut fixture.ws, Command::Kanban(KanbanCommand::TicketDetach(detach))).unwrap().items[0];
    let card_at = TicketAt { board: fixture.board, item: card, ticket: TicketId::default() };
    assert_eq!(todo(&fixture.ws, fixture.board, fixture.list).tasks[0].ticket, Some(card_at));
    let rename = KanbanTicketUpdate { board, item: card, title: Some("Mist".into()), ..Default::default() };
    run(&mut fixture.ws, Command::Kanban(KanbanCommand::TicketUpdate(rename))).unwrap();
    assert_eq!(todo(&fixture.ws, fixture.board, fixture.list).tasks[0].text, "Mist");
    assert_eq!(super::command::shared_ticket(&fixture.ws, fog), Some(card_at));
}

#[test]
fn unlinking_keeps_both_sides_and_stops_the_copies() {
    let mut fixture = Fixture::new();
    let fog = fixture.task(0);
    let ticket = fixture.link_first_task();
    let again = TaskLink { task: fog, kanban_board: None, kanban: fixture.kanban, column: None };
    assert!(run(&mut fixture.ws, Command::Task(TaskCommand::Link(again))).unwrap_err().0.contains("task_unlink"));
    run(&mut fixture.ws, Command::Task(TaskCommand::Unlink(TaskUnlink { task: TaskRef::Ticket(ticket) }))).unwrap();
    assert_eq!(todo(&fixture.ws, fixture.board, fixture.list).tasks[0].ticket, None);
    fixture.update(TaskUpdate { is_done: Some(true), ..TaskUpdate::new(TaskRef::Todo(fog)) }).unwrap();
    assert_eq!(fixture.column_of(ticket), fixture.columns[0], "no longer shared");
    let state = TaskUpdate { state: Some(fixture.columns[1]), ..TaskUpdate::new(TaskRef::Todo(fog)) };
    assert!(fixture.update(state).unwrap_err().0.contains("task_link"));
}

#[test]
fn a_new_due_date_moves_a_preset_reminder_and_clearing_it_clears_time_and_reminder() {
    let task = TaskRef::Todo(TodoTaskAt { board: 1, item: 2, task: TaskId(3) });
    let moved = TaskUpdate::due_change(task, Some("2026-11-26"), Some("2026-11-25T09:00"), Some("2026-12-03".into()));
    assert_eq!(moved.due_date, Some(Some("2026-12-03".into())));
    assert_eq!(moved.reminder, Some(Some("2026-12-02T09:00".into())));
    let custom = TaskUpdate::due_change(task, Some("2026-11-26"), Some("2026-11-25T17:15"), Some("2026-12-03".into()));
    assert_eq!(custom.reminder, None, "a custom reminder stays where it is");
    let cleared = TaskUpdate::due_change(task, Some("2026-11-26"), None, None);
    assert_eq!((cleared.due_date, cleared.due_time, cleared.reminder), (Some(None), Some(None), Some(None)));
}

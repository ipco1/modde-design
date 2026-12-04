//! Task fields shared by the to-do task popup and the ticket panel (DR8): the time and reminder of a ticket, the
//! "Assign someone new" field (DR8.3: add a person and assign them in one step) and the kanban section of a to-do
//! task (DR8.6: share it with a kanban, pick its state, stop sharing).
//!
//! Each widget returns the command its change needs; the caller pushes it with the card's other commands.

use crate::canvas::cards::parse_time;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize, TooltipExt};
use eframe::egui::{self, RichText};
use fc_core::kinds::todo::dates::{self, ReminderPreset};
use fc_core::kinds::{Kanban, Task};
use fc_core::model::{Document, Id, ItemKind};
use fc_core::people::{PeopleCommand, PersonRemove};
use fc_core::project_info::Person;
use fc_core::tasks::{TaskAssignNew, TaskCommand, TaskLink, TaskRef, TaskUnlink, TaskUpdate, TicketAt, TodoTaskAt};
use fc_core::workspace::{BoardId, Workspace};
use fc_core::Command;
use crate::i18n::tr;

/// Width of the time field (`HH:MM`).
const TIME_FIELD_WIDTH: f32 = 80.0;
/// A kanban's name in "Share with …" is cut after this many characters, so the button fits the panel.
const SHARE_NAME_MAX_CHARS: usize = 24;
/// A person's name in "Remove … from people" is cut after this many characters, so the menu stays narrow.
const PERSON_NAME_MAX_CHARS: usize = 24;

fn small(text: impl Into<String>) -> RichText {
    RichText::new(text).font(theme::regular(theme::UI_SM))
}

/// The "Assign someone new…" field under a task's or ticket's assignees: a name and Enter add that person to the
/// people list and assign them to `task` in one command (`task_assign_new`).
// ponytail: a plain name field; inviting a real member by email is DR10 (accounts).
pub fn assign_new_field(ui: &mut egui::Ui, task: TaskRef) -> Option<Command> {
    let id = ui.make_persistent_id(("fc-assign-new", task));
    let mut draft = ui.data(|data| data.get_temp::<String>(id)).unwrap_or_default();
    let width = ui.available_width();
    let field = widgets::Input::new(&mut draft).hint("Assign someone new\u{2026}").width(width);
    let response = field.id_salt(("fc-assign-new-field", task)).show(ui);
    let is_submitted = response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
    if is_submitted && !draft.trim().is_empty() {
        ui.data_mut(|data| data.remove::<String>(id));
        return Some(Command::Task(TaskCommand::AssignNew(TaskAssignNew { task, name: draft.trim().to_owned() })));
    }
    ui.data_mut(|data| data.insert_temp(id, draft));
    None
}

/// The right-click menu of a person in an assignees list: "Remove from people" takes them off every task, ticket,
/// table cell and reaction (`people_remove`; Ctrl+Z brings them back). The local user has no menu: they can be
/// renamed but not removed.
pub fn person_menu(response: &egui::Response, person: &Person) -> Option<Command> {
    if person.id == fc_core::ids::PersonId::LOCAL {
        return None;
    }
    let mut command = None;
    egui::Popup::context_menu(response).frame(widgets::overlay::menu_frame()).show(|ui| {
        let label = format!("Remove {} from people", cut_chars(&person.name, PERSON_NAME_MAX_CHARS));
        if widgets::menu_row(ui, widgets::MenuRowKind::Danger, None, &label, "").clicked() {
            command = Some(Command::People(PeopleCommand::Remove(PersonRemove { person: person.id })));
            ui.close();
        }
    });
    command
}

/// The time field of a ticket (`HH:MM`), sent when it loses focus with a valid time or empty. Returns the new time
/// (`Some(None)` clears it).
pub fn time_field(ui: &mut egui::Ui, task: TaskRef, current: Option<&str>) -> Option<Option<String>> {
    let id = egui::Id::unique(("fc-task-time", task));
    let mut draft = ui.data(|data| data.get_temp::<String>(id)).unwrap_or_else(|| current.unwrap_or("").to_owned());
    if !ui.memory(|memory| memory.has_focus(id)) {
        draft = current.unwrap_or("").to_owned();
    }
    let field = egui::TextEdit::singleline(&mut draft)
        .id(id)
        .hint_text("HH:MM")
        .font(theme::regular(theme::UI_MD))
        .desired_width(TIME_FIELD_WIDTH);
    let response = ui.add(field);
    let mut change = None;
    if response.lost_focus() && draft.trim() != current.unwrap_or("") {
        match parse_time(&draft) {
            Ok(time) => change = Some(time),
            Err(message) => {
                // BLOOD on white is 4.8:1.
                ui.label(small(message).color(theme::danger()));
            }
        }
    }
    ui.data_mut(|data| data.insert_temp(id, draft));
    change
}

/// None, 9:00 on the due day or 9:00 the day before (DR8.2). Returns the new reminder (`Some(None)` removes it).
pub fn reminder_choice(ui: &mut egui::Ui, due_date: &str, reminder: Option<&str>) -> Option<Option<String>> {
    let current = reminder.map(|reminder| dates::reminder_preset(due_date, reminder));
    let choices = [
        ("None", None),
        ("9:00 on the day", Some(ReminderPreset::OnTheDay)),
        ("9:00 the day before", Some(ReminderPreset::DayBefore)),
    ];
    let mut change = None;
    for (label, preset) in choices {
        let is_current = match current {
            None => preset.is_none(),
            Some(stored) => stored.is_some() && stored == preset,
        };
        if widgets::radio(ui, is_current, label).clicked() && !is_current {
            change = Some(preset.and_then(|preset| dates::reminder_at(due_date, preset)));
        }
    }
    let field = ui.scope_id().with("fc-custom-reminder");
    if let Some(custom) = custom_reminder(ui, field, reminder) {
        change = Some(custom);
    }
    change
}

/// Where the shared-task widgets look things up: the workspace, and the open board's document (the copy in the
/// workspace is stale while it is open).
#[derive(Clone, Copy)]
pub struct Boards<'a> {
    pub ws: &'a Workspace,
    pub open_board: BoardId,
    pub open_doc: &'a Document,
}

impl<'a> Boards<'a> {
    fn doc(&self, board: BoardId) -> Option<&'a Document> {
        if board == self.open_board {
            return Some(self.open_doc);
        }
        self.ws.board(board).map(|found| &found.doc)
    }

    /// The kanban `at` points into, when the ticket there names `task` back.
    fn shared_kanban(&self, task: TodoTaskAt, at: TicketAt) -> Option<&'a Kanban> {
        let ItemKind::Kanban(kanban) = &self.doc(at.board)?.item(at.item)?.kind else { return None };
        let ticket = kanban.ticket(at.ticket)?;
        (ticket.task == Some(task)).then_some(kanban)
    }

    /// The state of a shared to-do task (DR8.6): the name of the kanban column its ticket is in. `None` for a task
    /// that isn't shared, or whose kanban or ticket is gone.
    pub fn state_of(&self, at: TodoTaskAt, task: &Task) -> Option<&'a str> {
        let ticket_at = task.ticket?;
        let kanban = self.shared_kanban(at, ticket_at)?;
        let column = kanban.ticket(ticket_at.ticket)?.column;
        kanban.columns.iter().find(|candidate| candidate.id == column).map(|found| found.name.as_str())
    }

    /// Whether the to-do task a ticket names also names the ticket back.
    pub fn is_ticket_shared(&self, ticket: TicketAt, task: Option<TodoTaskAt>) -> bool {
        let Some(task) = task else { return false };
        let Some(ItemKind::Todo(list)) = self.doc(task.board).and_then(|doc| doc.item(task.item)).map(|i| &i.kind)
        else {
            return false;
        };
        list.tasks.iter().any(|other| other.id == task.task && other.ticket == Some(ticket))
    }
}

/// The kanban section of a to-do task (DR8.6). A shared task picks its state among its kanban's columns or stops
/// sharing; another task offers the kanbans on its board to share with.
pub fn sharing_rows(ui: &mut egui::Ui, boards: Boards<'_>, at: TodoTaskAt, task: &Task) -> Option<Command> {
    ui.label(RichText::new(tr("Kanban")).font(theme::semibold(theme::UI_SM)).color(theme::text_primary()));
    let shared = task.ticket.and_then(|ticket| boards.shared_kanban(at, ticket).map(|kanban| (ticket, kanban)));
    let Some((ticket_at, kanban)) = shared else {
        return share_buttons(ui, boards, at);
    };
    let current = kanban.ticket(ticket_at.ticket).map(|ticket| ticket.column);
    let mut command = None;
    ui.horizontal_wrapped(|ui| {
        for column in &kanban.columns {
            let is_current = Some(column.id) == current;
            let check = if is_current { Some(Icon::Check) } else { None };
            let state = widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, check, column.name.as_str());
            if state.clicked() && !is_current {
                let update = TaskUpdate { state: Some(column.id), ..TaskUpdate::new(TaskRef::Todo(at)) };
                command = Some(Command::Task(TaskCommand::Update(update)));
            }
        }
    });
    let stop = widgets::button(ui, ButtonKind::Ghost, ButtonSize::Small, None, "Stop sharing");
    if stop.tooltip("The ticket stays in the kanban").clicked() {
        command = Some(Command::Task(TaskCommand::Unlink(TaskUnlink { task: TaskRef::Todo(at) })));
    }
    command
}

/// "Share with <kanban>", one button per kanban on the task's board.
fn share_buttons(ui: &mut egui::Ui, boards: Boards<'_>, at: TodoTaskAt) -> Option<Command> {
    let kanbans: Vec<(Id, &str)> = boards
        .doc(at.board)
        .map(|doc| {
            let kanbans = doc.items.iter().filter_map(|item| match &item.kind {
                ItemKind::Kanban(kanban) => Some((item.id, kanban.title.as_str())),
                _ => None,
            });
            kanbans.collect()
        })
        .unwrap_or_default();
    if kanbans.is_empty() {
        let hint = small("Add a kanban to this board to share the task with it").color(theme::text_secondary());
        ui.add(egui::Label::new(hint).wrap());
        return None;
    }
    let mut command = None;
    for (kanban, title) in kanbans {
        let name = if title.trim().is_empty() { "the kanban" } else { title };
        let label = format!("Share with {}", cut_chars(name, SHARE_NAME_MAX_CHARS));
        let button = widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, Some(Icon::Kanban), &label);
        if button.tooltip("Adds a ticket that follows this task").clicked() {
            let link = TaskLink { task: at, kanban_board: None, kanban, column: None };
            command = Some(Command::Task(TaskCommand::Link(link)));
        }
    }
    command
}

/// `text` cut to `max_chars` characters, with "…" when it was longer (by characters, never inside one).
fn cut_chars(text: &str, max_chars: usize) -> String {
    match text.char_indices().nth(max_chars) {
        Some((end, _)) => format!("{}\u{2026}", &text[..end]),
        None => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_kanban_name_is_cut_by_characters_with_an_ellipsis() {
        assert_eq!(cut_chars("Sesión", 24), "Sesión");
        assert_eq!(cut_chars("Sesión de fotos", 6), "Sesión\u{2026}");
        assert_eq!(cut_chars("ééé", 2), "éé\u{2026}");
        assert_eq!(cut_chars("", 2), "");
    }
}

/// Width of the custom reminder field (`YYYY-MM-DD HH:MM`).
const CUSTOM_REMINDER_WIDTH: f32 = 140.0;

/// A reminder at any date and time (DR8.2): a `YYYY-MM-DD HH:MM` field under the presets, applied on Enter or when
/// it loses focus. `field` keeps the draft between frames. Returns the new reminder, as the presets do.
pub fn custom_reminder(ui: &mut egui::Ui, field: egui::Id, reminder: Option<&str>) -> Option<Option<String>> {
    let stored = reminder.map(|reminder| reminder.replace('T', " ")).unwrap_or_default();
    // While the field isn't focused it shows the stored reminder, so a preset picked above shows here at once.
    let is_focused = ui.memory(|memory| memory.has_focus(field));
    let saved_draft = if is_focused { ui.data_mut(|data| data.get_temp::<String>(field)) } else { None };
    let mut draft = saved_draft.unwrap_or_else(|| stored.clone());
    let mut change = None;
    ui.horizontal(|ui| {
        ui.label(small("Custom").color(theme::text_secondary()));
        let edit = egui::TextEdit::singleline(&mut draft).id(field).hint_text("YYYY-MM-DD HH:MM");
        let response = ui.add(edit.desired_width(CUSTOM_REMINDER_WIDTH));
        if response.lost_focus() && draft.trim() != stored {
            match parse_custom_reminder(&draft) {
                Ok(reminder) => change = Some(reminder),
                Err(message) => {
                    ui.label(small(message).color(theme::danger()));
                }
            }
        }
    });
    ui.data_mut(|data| data.insert_temp(field, draft));
    change
}

/// `YYYY-MM-DD HH:MM` (or with a `T`) as a stored reminder, `None` when empty.
fn parse_custom_reminder(text: &str) -> Result<Option<String>, &'static str> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let (date, time) = text.split_once([' ', 'T']).ok_or("Write the reminder as YYYY-MM-DD HH:MM")?;
    let time = time.trim();
    if dates::days_from_date(date.trim()).is_none() || !dates::is_time_of_day(time) {
        return Err("Write the reminder as YYYY-MM-DD HH:MM");
    }
    Ok(Some(format!("{}T{time}", date.trim())))
}

#[cfg(test)]
mod state_tests {
    use super::*;
    use fc_core::author::{Author, Stamp};
    use fc_core::command::{self, ItemCreate};
    use fc_core::tasks::TaskUpdate;
    use fc_core::{V2, v2};

    fn run(ws: &mut Workspace, command: Command) -> command::Outcome {
        command::apply(ws, &command, &Stamp::new(Author::User, 1_000)).unwrap()
    }

    fn create(ws: &mut Workspace, board: BoardId, kind: serde_json::Value) -> Id {
        let kind: ItemKind = serde_json::from_value(kind).unwrap();
        let create = ItemCreate { board, kind, pos: Some(V2::ZERO), size: Some(v2(200.0, 100.0)), name: None, wall: None, index: None };
        run(ws, Command::ItemCreate(create)).items[0]
    }

    #[test]
    fn a_shared_task_reads_its_state_from_its_tickets_column_and_an_unshared_one_has_none() {
        let mut ws = Workspace::default();
        let board = ws.add_project("Manor");
        let list = create(&mut ws, board, serde_json::json!({ "Todo": { "tasks": [{ "text": "Fog" }, { "text": "Bats" }] } }));
        let columns = serde_json::json!([{ "name": "To do" }, { "name": "Doing" }]);
        let kanban = create(&mut ws, board, serde_json::json!({ "Kanban": { "columns": columns } }));
        let at = |ws: &Workspace, index: usize| {
            let ItemKind::Todo(todo) = &ws.board(board).unwrap().doc.item(list).unwrap().kind else { panic!("todo") };
            (TodoTaskAt { board, item: list, task: todo.tasks[index].id }, todo.tasks[index].clone())
        };
        let (first, _) = at(&ws, 0);
        let link = TaskLink { task: first, kanban_board: None, kanban, column: None };
        run(&mut ws, Command::Task(TaskCommand::Link(link)));
        let no_open_board = Document::default();
        let state = |ws: &Workspace, index: usize| {
            let (task_at, task) = at(ws, index);
            Boards { ws, open_board: 0, open_doc: &no_open_board }.state_of(task_at, &task).map(str::to_owned)
        };
        assert_eq!(state(&ws, 0).as_deref(), Some("To do"));
        assert_eq!(state(&ws, 1), None, "a task that isn't shared has no state");
        let ItemKind::Kanban(board_of_columns) = &ws.board(board).unwrap().doc.item(kanban).unwrap().kind else {
            panic!("kanban")
        };
        let doing = board_of_columns.columns[1].id;
        let update = TaskUpdate { state: Some(doing), ..TaskUpdate::new(TaskRef::Todo(first)) };
        run(&mut ws, Command::Task(TaskCommand::Update(update)));
        assert_eq!(state(&ws, 0).as_deref(), Some("Doing"));
    }
}

#[cfg(test)]
mod custom_reminder_tests {
    use super::parse_custom_reminder;

    #[test]
    fn a_custom_reminder_needs_a_date_and_a_time_and_empty_removes_it() {
        assert_eq!(parse_custom_reminder(" 2026-12-04 21:30 "), Ok(Some("2026-12-04T21:30".to_owned())));
        assert_eq!(parse_custom_reminder("2026-12-04T08:05"), Ok(Some("2026-12-04T08:05".to_owned())));
        assert_eq!(parse_custom_reminder(""), Ok(None));
        assert!(parse_custom_reminder("2026-12-04").is_err());
        assert!(parse_custom_reminder("tomorrow 9:00").is_err());
        assert!(parse_custom_reminder("2026-12-04 25:00").is_err());
        assert!(parse_custom_reminder("2026-12-04 ñ").is_err());
    }
}

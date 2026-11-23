//! Task fields shared by the to-do task popup and the ticket panel (DR8): the time and reminder of a ticket, the
//! "Assign someone new" field (DR8.3: add a person and assign them in one step) and the kanban section of a to-do
//! task (DR8.6: share it with a kanban, pick its state, stop sharing).
//!
//! Each widget returns the command its change needs; the caller pushes it with the card's other commands.

use crate::canvas::cards::parse_time;
use crate::theme;
use eframe::egui::{self, RichText};
use fc_core::kinds::todo::dates::{self, ReminderPreset};
use fc_core::kinds::{Kanban, Task};
use fc_core::model::{Document, Id, ItemKind};
use fc_core::tasks::{TaskAssignNew, TaskCommand, TaskLink, TaskRef, TaskUnlink, TaskUpdate, TicketAt, TodoTaskAt};
use fc_core::workspace::{BoardId, Workspace};
use fc_core::Command;

/// The "Assign someone new…" field under a task's or ticket's assignees: a name and Enter add that person to the
/// people list and assign them to `task` in one command (`task_assign_new`).
// ponytail: a plain name field; inviting a real member by email is DR10 (accounts).
pub fn assign_new_field(ui: &mut egui::Ui, task: TaskRef) -> Option<Command> {
    let id = ui.make_persistent_id(("fc-assign-new", task));
    let mut draft = ui.data(|data| data.get_temp::<String>(id)).unwrap_or_default();
    let field = egui::TextEdit::singleline(&mut draft).hint_text("Assign someone new…").desired_width(f32::INFINITY);
    let response = ui.add(field);
    let is_submitted = response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
    if is_submitted && !draft.trim().is_empty() {
        ui.data_mut(|data| data.remove::<String>(id));
        return Some(Command::Task(TaskCommand::AssignNew(TaskAssignNew { task, name: draft.trim().to_owned() })));
    }
    ui.data_mut(|data| data.insert_temp(id, draft));
    None
}

/// The time field of a ticket (`HH:MM`), sent when it loses focus with a valid time or empty. Returns the new time
/// (`Some(None)` clears it).
pub fn time_field(ui: &mut egui::Ui, task: TaskRef, current: Option<&str>) -> Option<Option<String>> {
    let id = egui::Id::unique(("fc-task-time", task));
    let mut draft = ui.data(|data| data.get_temp::<String>(id)).unwrap_or_else(|| current.unwrap_or("").to_owned());
    if !ui.memory(|memory| memory.has_focus(id)) {
        draft = current.unwrap_or("").to_owned();
    }
    let response = ui.add(egui::TextEdit::singleline(&mut draft).id(id).hint_text("HH:MM").desired_width(80.0));
    let mut change = None;
    if response.lost_focus() && draft.trim() != current.unwrap_or("") {
        match parse_time(&draft) {
            Ok(time) => change = Some(time),
            Err(message) => {
                // BLOOD on white is 4.8:1.
                ui.label(RichText::new(message).color(theme::danger()));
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
        if ui.radio(is_current, label).clicked() && !is_current {
            change = Some(preset.and_then(|preset| dates::reminder_at(due_date, preset)));
        }
    }
    if let (Some(custom), Some(None)) = (reminder, current) {
        ui.label(RichText::new(format!("Custom: {}", custom.replace('T', " "))).color(theme::text_secondary()));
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
    ui.label(RichText::new("Kanban").strong().color(theme::text_primary()));
    let shared = task.ticket.and_then(|ticket| boards.shared_kanban(at, ticket).map(|kanban| (ticket, kanban)));
    let Some((ticket_at, kanban)) = shared else {
        return share_buttons(ui, boards, at);
    };
    let current = kanban.ticket(ticket_at.ticket).map(|ticket| ticket.column);
    let mut command = None;
    ui.horizontal_wrapped(|ui| {
        for column in &kanban.columns {
            let is_current = Some(column.id) == current;
            if ui.selectable_label(is_current, column.name.as_str()).clicked() && !is_current {
                let update = TaskUpdate { state: Some(column.id), ..TaskUpdate::new(TaskRef::Todo(at)) };
                command = Some(Command::Task(TaskCommand::Update(update)));
            }
        }
    });
    if ui.button("Stop sharing").on_hover_text("The ticket stays in the kanban").clicked() {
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
        ui.label(RichText::new("Add a kanban to this board to share the task with it").color(theme::text_secondary()));
        return None;
    }
    let mut command = None;
    for (kanban, title) in kanbans {
        let name = if title.trim().is_empty() { "the kanban" } else { title };
        let button = ui.button(format!("Share with {name}"));
        if button.on_hover_text("Adds a ticket that follows this task").clicked() {
            let link = TaskLink { task: at, kanban_board: None, kanban, column: None };
            command = Some(Command::Task(TaskCommand::Link(link)));
        }
    }
    command
}

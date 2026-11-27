//! Task reminders (DR8.2) and assignment notices (DR8.3) while the app is open. When a reminder's time comes, a
//! notice appears in the bottom-right corner of the window, and on Linux as a desktop notification, with the task's
//! title and a button that opens it. When an agent assigns a task to the user, a notice says so: a task newly
//! assigned to the user on a board an agent changed since the last scan (read from the operation log, since the
//! card's own "edited" stamp is soon the user's when the card grows to fit).
//!
//! The schedule is rebuilt when a command changes the workspace (`FrankApp::doc_revision`), from a scan of the
//! to-do tasks and tickets that have a reminder; their text is only read when one fires. Between changes a frame
//! compares the clock with the next reminder, and the app asks for a single repaint at that time, so an idle app
//! costs no frames.
//!
//! A reminder is for the people assigned to the task. A task nobody is assigned to reminds the local user, who is
//! the only one using this copy of the project.
// ponytail: notifications by email or push, and for other people, are DR10.7. Reminders missed while the app was
// closed show when it starts (up to `CATCH_UP` back), once per run, since nothing stores which were shown.

use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize};
use eframe::egui::{self, Align2, Id, Order, RichText, Ui, vec2};
use fc_core::ids::{PersonId, TicketId};
use fc_core::model::{Document, ItemKind};
use fc_core::tasks::{TaskRef, TicketAt, TodoTaskAt, is_done_column};
use fc_core::workspace::{BoardId, Workspace};
use fc_core::{Author, richtext};
use fc_core::Journal;
use fc_core::ids::OperationId;
use std::collections::{HashMap, HashSet};
use std::time::Duration;

/// How far back a reminder missed while the app was closed still shows at start.
const CATCH_UP_MS: i64 = 12 * 60 * 60 * 1_000;
/// The longest the app sleeps before it looks at the clock again with a reminder ahead, so a laptop that slept
/// through a reminder shows it soon after waking.
const MAX_WAKE: Duration = Duration::from_secs(15 * 60);
/// Notices shown at once; older ones wait under a "+N more" line.
const MAX_NOTICES_SHOWN: usize = 3;
/// Notices kept; the oldest go first.
// ponytail: 50 notices of ~200 bytes each; a busy agent assigning hundreds of tasks keeps only the newest.
const MAX_NOTICES: usize = 50;
const NOTICE_WIDTH: f32 = 320.0;
const NOTICE_MARGIN: f32 = 16.0;
const NOTICE_GAP: f32 = 8.0;
/// Gap between a notice's lines and above its buttons.
const NOTICE_LINE_GAP: f32 = 4.0;
const NOTICE_BUTTONS_GAP: f32 = 8.0;
/// A long task title wraps to this many lines, then ends in "…".
const NOTICE_TITLE_ROWS: usize = 2;

/// What the reminders remember between frames.
#[derive(Default)]
pub struct RemindersState {
    /// The `doc_revision` the schedule was built at.
    revision: Option<u64>,
    /// Reminders ahead and the ones already due this run, earliest first.
    schedule: Vec<Scheduled>,
    started_ms: Option<i64>,
    /// Reminders already shown in this run, so a rebuilt schedule doesn't show them again.
    fired: HashSet<(TaskRef, String)>,
    /// The tasks assigned to the user at the last scan (`None` before the first), to notice new assignments.
    assigned_to_me: Option<HashSet<TaskRef>>,
    /// The newest operation of the log at the last scan.
    last_operation: Option<OperationId>,
    notices: Vec<Notice>,
    desktop: desktop::Notifier,
}

/// A reminder of a task, at a local time.
#[derive(Clone, Debug, PartialEq)]
struct Scheduled {
    at_ms: i64,
    /// As the task stores it, `YYYY-MM-DDTHH:MM`.
    reminder: String,
    task: TaskRef,
    /// The task's Markdown text or the ticket's title, made plain when the reminder fires.
    text: String,
    due_date: Option<String>,
    due_time: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub kind: NoticeKind,
    pub task: TaskRef,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum NoticeKind {
    /// The reminder's time came; the task is due at this label ("Today 18:00").
    Reminder { due: Option<String> },
    /// An agent assigned the task to the user.
    Assigned { by: String },
}

/// What a scan of the workspace found.
#[derive(Default)]
struct Scan {
    schedule: Vec<Scheduled>,
    /// The tasks assigned to the user, and their text.
    assigned_to_me: Vec<(TaskRef, String)>,
}

/// Fires the reminders whose time came, notices new assignments, and draws the notices.
pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    let now = crate::clock::now();
    let started_ms = *app.reminders_ui.started_ms.get_or_insert(now.unix_ms);
    if app.reminders_ui.revision != Some(app.doc_revision) {
        rescan(app);
    }
    fire_due(&mut app.reminders_ui, now.unix_ms, started_ms, &now.date);
    if let Some(next) = app.reminders_ui.schedule.iter().find(|scheduled| scheduled.at_ms > now.unix_ms) {
        let wait = Duration::from_millis(u64::try_from(next.at_ms - now.unix_ms).unwrap_or(0));
        ctx.request_repaint_after(wait.min(MAX_WAKE));
    }
    let mut opened = None;
    draw(ctx, app.canvas.rect, &mut app.reminders_ui, &mut opened);
    if let Some(task) = opened {
        crate::my_tasks::open_task(app, task);
    }
}

/// Rebuilds the schedule and compares the user's assignments with the last scan's.
fn rescan(app: &mut FrankApp) {
    let scan = scan(&app.ws, Some((app.current, &app.doc)));
    let agents = agents_since(&app.journal, app.reminders_ui.last_operation);
    let state = &mut app.reminders_ui;
    state.revision = Some(app.doc_revision);
    state.last_operation = app.journal.operations().next_back().map(|operation| operation.id);
    state.schedule = scan.schedule;
    let now_assigned: HashSet<TaskRef> = scan.assigned_to_me.iter().map(|(task, _)| *task).collect();
    let before = state.assigned_to_me.replace(now_assigned);
    // The first scan only learns what is assigned already.
    let Some(before) = before else { return };
    for (task, text) in scan.assigned_to_me {
        let Some(agent) = agents.get(&task.board()) else { continue };
        if !before.contains(&task) {
            let title = richtext::plain_text(&text);
            push_notice(state, Notice { kind: NoticeKind::Assigned { by: agent.clone() }, task, title });
        }
    }
}

/// The boards agents changed after operation `after` (all of the log when `None`), and the last agent on each.
fn agents_since(journal: &Journal, after: Option<OperationId>) -> HashMap<BoardId, String> {
    let mut agents = HashMap::new();
    let newer = journal.operations().rev().take_while(|operation| after.is_none_or(|after| operation.id > after));
    for operation in newer {
        let (Author::Agent { client }, Some(board)) = (&operation.stamp.by, operation.command.board()) else {
            continue;
        };
        agents.entry(board).or_insert_with(|| client.clone());
    }
    agents
}

/// Shows every reminder whose time came and that wasn't shown yet. Reminders older than [`CATCH_UP_MS`] before the
/// app started are skipped.
fn fire_due(state: &mut RemindersState, now_ms: i64, started_ms: i64, today: &str) {
    let due: Vec<Scheduled> = state
        .schedule
        .iter()
        .filter(|scheduled| scheduled.at_ms <= now_ms && scheduled.at_ms >= started_ms - CATCH_UP_MS)
        .filter(|scheduled| !state.fired.contains(&(scheduled.task, scheduled.reminder.clone())))
        .cloned()
        .collect();
    for scheduled in due {
        state.fired.insert((scheduled.task, scheduled.reminder.clone()));
        let title = richtext::plain_text(&scheduled.text);
        let due = scheduled.due_date.as_deref().map(|date| {
            crate::canvas::cards::due_label(date, scheduled.due_time.as_deref(), today)
        });
        let body = match &due {
            Some(due) => format!("Due {due}"),
            None => String::new(),
        };
        state.desktop.send(&format!("Reminder: {title}"), &body);
        push_notice(state, Notice { kind: NoticeKind::Reminder { due }, task: scheduled.task, title });
    }
}

fn push_notice(state: &mut RemindersState, notice: Notice) {
    state.notices.push(notice);
    if state.notices.len() > MAX_NOTICES {
        state.notices.remove(0);
    }
}

/// The reminders of open tasks that remind the local user, and the tasks assigned to them. `open` is the board the
/// app has open, whose document isn't in the workspace meanwhile.
fn scan(ws: &Workspace, open: Option<(BoardId, &Document)>) -> Scan {
    let mut scan = Scan::default();
    for (board_id, board) in &ws.boards {
        let doc = match open {
            Some((open_board, open_doc)) if open_board == *board_id => open_doc,
            _ => &board.doc,
        };
        for item in &doc.items {
            let mut found = |task: TaskRef, fields: TaskFields<'_>| {
                if fields.is_done {
                    return;
                }
                let is_mine = fields.assignees.contains(&PersonId::LOCAL);
                if is_mine {
                    scan.assigned_to_me.push((task, fields.text.to_owned()));
                }
                let Some(reminder) = fields.reminder else { return };
                if !is_mine && !fields.assignees.is_empty() {
                    return;
                }
                let Some(at_ms) = crate::clock::unix_ms_of_local(reminder) else { return };
                scan.schedule.push(Scheduled {
                    at_ms,
                    reminder: reminder.to_owned(),
                    task,
                    text: fields.text.to_owned(),
                    due_date: fields.due_date.map(str::to_owned),
                    due_time: fields.due_time.map(str::to_owned),
                });
            };
            match &item.kind {
                ItemKind::Todo(list) => {
                    for task in &list.tasks {
                        let at = TodoTaskAt { board: *board_id, item: item.id, task: task.id };
                        found(TaskRef::Todo(at), TaskFields::of_task(task));
                    }
                }
                ItemKind::Kanban(kanban) => {
                    for ticket in &kanban.tickets {
                        let at = TicketAt { board: *board_id, item: item.id, ticket: ticket.id };
                        let is_done = is_done_column(kanban, ticket.column);
                        found(TaskRef::Ticket(at), TaskFields::of_ticket(ticket, is_done));
                    }
                }
                ItemKind::Ticket(ticket) => {
                    let at = TicketAt { board: *board_id, item: item.id, ticket: TicketId::default() };
                    found(TaskRef::Ticket(at), TaskFields::of_ticket(ticket, false));
                }
                _ => {}
            }
        }
    }
    scan.schedule.sort_by_key(|scheduled| scheduled.at_ms);
    scan
}

/// What a scan reads of a task or a ticket.
struct TaskFields<'a> {
    text: &'a str,
    is_done: bool,
    reminder: Option<&'a str>,
    due_date: Option<&'a str>,
    due_time: Option<&'a str>,
    assignees: &'a [PersonId],
}

impl<'a> TaskFields<'a> {
    fn of_task(task: &'a fc_core::kinds::Task) -> Self {
        TaskFields {
            text: &task.text,
            is_done: task.is_done,
            reminder: task.reminder.as_deref(),
            due_date: task.due_date.as_deref(),
            due_time: task.due_time.as_deref(),
            assignees: &task.assignees,
        }
    }

    fn of_ticket(ticket: &'a fc_core::kinds::Ticket, is_done: bool) -> Self {
        TaskFields {
            text: &ticket.title,
            is_done,
            reminder: ticket.reminder.as_deref(),
            due_date: ticket.due_date.as_deref(),
            due_time: ticket.due_time.as_deref(),
            assignees: &ticket.assignees,
        }
    }
}

/// The newest notices, stacked down from the canvas's top-right corner (clear of the zoom pill, the minimap and the
/// toasts at the bottom). Shown in place, without sliding in.
fn draw(ctx: &egui::Context, canvas: egui::Rect, state: &mut RemindersState, opened: &mut Option<TaskRef>) {
    if state.notices.is_empty() {
        return;
    }
    // Before the first canvas frame the rect is empty: fall back to the window.
    let area = if canvas.is_positive() { canvas } else { ctx.content_rect() };
    let anchor = area.right_top() + vec2(-NOTICE_MARGIN, NOTICE_MARGIN);
    let mut dismissed = Vec::new();
    let hidden = state.notices.len().saturating_sub(MAX_NOTICES_SHOWN);
    egui::Area::new(Id::unique("fc-reminder-notices"))
        .order(Order::Foreground)
        .pivot(Align2::RIGHT_TOP)
        .fixed_pos(anchor)
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = NOTICE_GAP;
            if hidden > 0 {
                let more = format!("{hidden} more");
                widgets::popover_frame().show(ui, |ui| {
                    ui.set_width(NOTICE_WIDTH);
                    ui.horizontal(|ui| {
                        let font = theme::regular(theme::UI_SM);
                        ui.label(RichText::new(more).font(font).color(theme::text_secondary()));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let dismiss_all = widgets::button(ui, ButtonKind::Ghost, ButtonSize::Small, None, "Dismiss all");
                            if dismiss_all.clicked() {
                                dismissed.extend(0..state.notices.len());
                            }
                        });
                    });
                });
            }
            for (index, notice) in state.notices.iter().enumerate().skip(hidden) {
                widgets::popover_frame().show(ui, |ui| {
                    ui.set_width(NOTICE_WIDTH);
                    match notice_card(ui, notice) {
                        Some(NoticeChoice::Open) => {
                            *opened = Some(notice.task);
                            dismissed.push(index);
                        }
                        Some(NoticeChoice::Dismiss) => dismissed.push(index),
                        None => {}
                    }
                });
            }
        });
    let dismissed: HashSet<usize> = dismissed.into_iter().collect();
    let mut index = 0;
    state.notices.retain(|_| {
        let keeps = !dismissed.contains(&index);
        index += 1;
        keeps
    });
}

enum NoticeChoice {
    Open,
    Dismiss,
}

fn notice_card(ui: &mut Ui, notice: &Notice) -> Option<NoticeChoice> {
    let (kind_label, detail) = match &notice.kind {
        NoticeKind::Reminder { due } => ("Reminder", due.as_ref().map(|due| format!("Due {due}"))),
        NoticeKind::Assigned { by } => ("Assigned to you", Some(format!("By {by}"))),
    };
    let icon = match notice.kind {
        NoticeKind::Reminder { .. } => Icon::Clock,
        NoticeKind::Assigned { .. } => Icon::User,
    };
    let mut choice = None;
    ui.spacing_mut().item_spacing.y = NOTICE_LINE_GAP;
    ui.horizontal(|ui| {
        icons::icon(ui, icon, theme::ICON_SIZE, theme::icon_secondary());
        ui.label(RichText::new(kind_label).font(theme::medium(theme::UI_SM)).color(theme::text_secondary()));
    });
    ui.label(title_galley(ui, &notice.title));
    if let Some(detail) = detail {
        ui.label(RichText::new(detail).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
    }
    ui.add_space(NOTICE_BUTTONS_GAP - NOTICE_LINE_GAP);
    ui.horizontal(|ui| {
        if widgets::button(ui, ButtonKind::Primary, ButtonSize::Small, None, "Open").clicked() {
            choice = Some(NoticeChoice::Open);
        }
        if widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, "Dismiss").clicked() {
            choice = Some(NoticeChoice::Dismiss);
        }
    });
    choice
}

/// The task's title, wrapped to the notice's width and cut after [`NOTICE_TITLE_ROWS`] lines.
fn title_galley(ui: &Ui, title: &str) -> std::sync::Arc<egui::Galley> {
    let format = egui::TextFormat::simple(theme::semibold(theme::UI_MD), theme::text_primary());
    let mut job = egui::text::LayoutJob::single_section(title.to_owned(), format);
    job.wrap = egui::text::TextWrapping {
        max_width: ui.available_width(),
        max_rows: NOTICE_TITLE_ROWS,
        break_anywhere: false,
        overflow_character: Some('\u{2026}'),
    };
    ui.painter().layout_job(job)
}

/// Desktop notifications over the session D-Bus (`org.freedesktop.Notifications`), sent by one worker thread so
/// the frame never waits on the bus. Linux only; elsewhere the in-app notice is all.
mod desktop {
    use std::sync::mpsc::{Sender, channel};

    /// A notification's title and body.
    type Message = (String, String);

    #[derive(Default)]
    pub struct Notifier {
        sender: Option<Sender<Message>>,
    }

    impl Notifier {
        /// Queues a notification. The worker starts on the first one.
        pub fn send(&mut self, summary: &str, body: &str) {
            // Tests never talk to the desktop.
            if cfg!(test) {
                return;
            }
            let sender = self.sender.get_or_insert_with(start);
            // The worker only hangs up when the bus is gone for good; the in-app notice still shows.
            let _ = sender.send((summary.to_owned(), body.to_owned()));
        }
    }

    fn start() -> Sender<Message> {
        let (sender, receiver) = channel::<Message>();
        let spawned = std::thread::Builder::new().name("fc-notifications".into()).spawn(move || {
            #[cfg(target_os = "linux")]
            linux::run(receiver);
            #[cfg(not(target_os = "linux"))]
            drop(receiver);
        });
        if let Err(error) = spawned {
            eprintln!("frankencanvas: no desktop notifications: {error}");
        }
        sender
    }

    #[cfg(target_os = "linux")]
    mod linux {
        use super::Message;
        use std::collections::HashMap;
        use std::sync::mpsc::Receiver;
        use zbus::zvariant::Value;

        const APP_NAME: &str = "Frankencanvas";
        /// Let the desktop decide how long a notification stays.
        const DEFAULT_TIMEOUT: i32 = -1;

        pub fn run(receiver: Receiver<Message>) {
            let connection = match async_io::block_on(zbus::Connection::session()) {
                Ok(connection) => connection,
                Err(error) => {
                    eprintln!("frankencanvas: no desktop notifications: {error}");
                    return;
                }
            };
            for (summary, body) in receiver {
                let hints: HashMap<&str, Value<'_>> = HashMap::new();
                let actions: Vec<&str> = Vec::new();
                let arguments = (APP_NAME, 0u32, "", summary.as_str(), body.as_str(), actions, hints, DEFAULT_TIMEOUT);
                let call = connection.call_method(
                    Some("org.freedesktop.Notifications"),
                    "/org/freedesktop/Notifications",
                    Some("org.freedesktop.Notifications"),
                    "Notify",
                    &arguments,
                );
                if let Err(error) = async_io::block_on(call) {
                    eprintln!("frankencanvas: desktop notification failed: {error}");
                }
            }
        }
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::author::Stamp;
    use fc_core::command::{self, Command, ItemCreate};
    use fc_core::{TransactionKey, v2};

    const MINUTE_MS: i64 = 60_000;

    /// A workspace with one to-do list holding the given tasks (JSON).
    fn workspace_with_tasks(tasks: serde_json::Value) -> Workspace {
        let mut ws = Workspace::default();
        let board = ws.add_project("Manor");
        let kind: ItemKind = serde_json::from_value(serde_json::json!({ "Todo": { "tasks": tasks } })).unwrap();
        let pos = Some(v2(0.0, 0.0));
        let create = ItemCreate { board, kind, pos, size: None, name: None, wall: None, index: None };
        command::apply(&mut ws, &Command::ItemCreate(create), &Stamp::new(Author::User, 1)).unwrap();
        ws
    }

    fn state_for(ws: &Workspace) -> RemindersState {
        RemindersState { schedule: scan(ws, None).schedule, ..Default::default() }
    }

    #[test]
    fn a_reminder_shows_once_when_its_time_comes() {
        let ws = workspace_with_tasks(serde_json::json!([
            { "text": "**Light** candles", "due_date": "2026-11-26", "reminder": "2026-11-26T09:00" },
        ]));
        let mut state = state_for(&ws);
        let at = crate::clock::unix_ms_of_local("2026-11-26T09:00").unwrap();
        fire_due(&mut state, at - MINUTE_MS, at - MINUTE_MS, "2026-11-26");
        assert!(state.notices.is_empty(), "not yet");
        fire_due(&mut state, at, at - MINUTE_MS, "2026-11-26");
        assert_eq!(state.notices.len(), 1);
        assert_eq!(state.notices[0].title, "Light candles");
        assert_eq!(state.notices[0].kind, NoticeKind::Reminder { due: Some("Today".into()) });
        fire_due(&mut state, at + MINUTE_MS, at - MINUTE_MS, "2026-11-26");
        assert_eq!(state.notices.len(), 1, "a reminder shows once");
    }

    #[test]
    fn a_reminder_missed_long_before_the_app_started_is_skipped() {
        let ws = workspace_with_tasks(serde_json::json!([{ "text": "Old", "reminder": "2026-11-20T09:00" }]));
        let mut state = state_for(&ws);
        let at = crate::clock::unix_ms_of_local("2026-11-20T09:00").unwrap();
        let started = at + CATCH_UP_MS + MINUTE_MS;
        fire_due(&mut state, started, started, "2026-11-21");
        assert!(state.notices.is_empty());
        let mut state = state_for(&ws);
        fire_due(&mut state, at + MINUTE_MS, at + MINUTE_MS, "2026-11-20");
        assert_eq!(state.notices.len(), 1, "missed a minute before the start: shown");
    }

    #[test]
    fn done_tasks_and_other_peoples_tasks_do_not_remind_the_user() {
        let ws = workspace_with_tasks(serde_json::json!([
            { "text": "Done", "is_done": true, "reminder": "2026-11-26T09:00" },
            { "text": "Mine", "assignees": [0], "reminder": "2026-11-26T09:00" },
            { "text": "Nobody's", "reminder": "2026-11-26T10:00" },
        ]));
        let texts: Vec<String> = scan(&ws, None).schedule.into_iter().map(|scheduled| scheduled.text).collect();
        assert_eq!(texts, ["Mine", "Nobody's"]);
    }

    #[test]
    fn a_task_an_agent_assigns_to_the_user_shows_a_notice() {
        let dir = std::env::temp_dir().join(format!("fc-reminders-assign-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = FrankApp::new(Some(dir.clone()));
        let board = app.current;
        let tasks = serde_json::json!({ "Todo": { "tasks": [{ "text": "Dig" }] } });
        let kind: ItemKind = serde_json::from_value(tasks).unwrap();
        let pos = Some(v2(0.0, 0.0));
        let create = ItemCreate { board, kind, pos, size: None, name: None, wall: None, index: None };
        let list = app.dispatch(Command::ItemCreate(create)).unwrap().items[0];
        rescan(&mut app);
        let task = fc_core::tasks::TaskRef::Todo(TodoTaskAt { board, item: list, task: fc_core::ids::TaskId(1) });
        let update = fc_core::tasks::TaskUpdate {
            assignees: Some(vec![PersonId::LOCAL]),
            ..fc_core::tasks::TaskUpdate::new(task)
        };
        let agent = Author::Agent { client: "kiro".into() };
        let command = Command::Task(fc_core::tasks::TaskCommand::Update(update));
        app.dispatch_as(command, agent, TransactionKey::AgentTurn { turn: 1 }).unwrap();
        rescan(&mut app);
        let notices = &app.reminders_ui.notices;
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].kind, NoticeKind::Assigned { by: "kiro".into() });
        assert_eq!(notices[0].title, "Dig");
        rescan(&mut app);
        assert_eq!(app.reminders_ui.notices.len(), 1, "an assignment shows once");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

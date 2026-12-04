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
//!
//! The same corner shows the other notices of Settings › Notifications: an agent finished its turn (`remote.rs`
//! calls [`agent_finished`]), and an agent commented on a board (read from the operation log like assignments).
//! Each kind has its switch there ([`NoticeSwitches`]), notices can also go to the desktop, and a chime can play
//! with them; both run on the notifier's worker thread.
//!
//! Every notice is also kept in the list behind the top bar's bell (`history.rs`, I3.12): newest first, with what the
//! person hasn't looked at yet. A notice from an agent's reply or from resolving a thread is as much news as a
//! comment, so those two have kinds of their own.
// ponytail: notifications by email or push, and for other people, are DR10.7. A mention of anyone but the local user
// (and every mention by the user) has nobody to tell without accounts and a server.
//
// The reminders shown are remembered in the project folder (`reminders/shown.rs`), so a restart shows only the
// ones missed since (up to `CATCH_UP` back), once.

mod history;
pub(crate) mod shown;

pub use history::{bell, open_list, unread_count};

use crate::app::FrankApp;
use crate::autosave::LocalFile;
use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize};
use eframe::egui::{self, Align2, Id, Order, RichText, Ui, vec2};
use fc_core::ids::{PersonId, TicketId};
use fc_core::kinds::comment::CommentCommand;
use fc_core::project_info::Person;
use fc_core::model::{Document, ItemKind};
use fc_core::tasks::{TaskRef, TicketAt, TodoTaskAt, is_done_column};
use fc_core::workspace::{BoardId, Workspace};
use fc_core::{Author, people, richtext};
use fc_core::Journal;
use fc_core::ids::OperationId;
use std::collections::{HashMap, HashSet};
use std::path::Path;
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
    /// Reminders already shown, in this run or an earlier one, so a rebuilt schedule or a restart doesn't show them
    /// again.
    fired: HashSet<(TaskRef, String)>,
    /// The same reminders as the project's file lists them, newest last (shown.rs).
    shown_log: Vec<shown::Shown>,
    /// The file was read (the first frame that looks at reminders).
    is_shown_loaded: bool,
    /// A reminder was shown since the file was last written.
    has_unsaved_shown: bool,
    /// The tasks assigned to the user at the last scan (`None` before the first), to notice new assignments.
    assigned_to_me: Option<HashSet<TaskRef>>,
    /// The newest operation of the log at the last scan.
    last_operation: Option<OperationId>,
    notices: Vec<Notice>,
    /// Every notice of this run, for the list behind the bell.
    history: history::History,
    desktop: desktop::Notifier,
}

/// Which notices show, from Settings › Notifications. Read once per frame; tests pass their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoticeSwitches {
    pub task_reminders: bool,
    pub agent_finished: bool,
    pub comments: bool,
    pub render_finished: bool,
    pub plays_sound: bool,
    pub desktop: bool,
}

impl Default for NoticeSwitches {
    fn default() -> Self {
        NoticeSwitches {
            task_reminders: true,
            agent_finished: true,
            comments: true,
            render_finished: true,
            plays_sound: false,
            desktop: true,
        }
    }
}

impl NoticeSwitches {
    /// The switches this frame. Tests share the preferences and run in parallel, so they get the defaults.
    fn now() -> Self {
        if cfg!(test) {
            return NoticeSwitches::default();
        }
        let prefs = crate::prefs::get();
        NoticeSwitches {
            task_reminders: prefs.notifies_task_reminders,
            agent_finished: prefs.notifies_agent_finished,
            comments: prefs.notifies_comments,
            render_finished: prefs.notifies_render_finished,
            plays_sound: prefs.plays_notification_sound,
            desktop: prefs.shows_desktop_notifications,
        }
    }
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
    /// What Open shows.
    pub target: NoticeTarget,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum NoticeKind {
    /// The reminder's time came; the task is due at this label ("Today 18:00").
    Reminder { due: Option<String> },
    /// An agent assigned the task to the user.
    Assigned { by: String },
    /// An agent ended a turn that changed something ("12 changes on Moodboard").
    AgentFinished { detail: String },
    /// A render of Motion's queue ended: the file's name, or why it failed.
    RenderFinished { detail: String },
    /// An agent started a comment thread on a board.
    Commented { by: String },
    /// An agent replied in a comment thread.
    Replied { by: String },
    /// An agent resolved a comment thread.
    Resolved { by: String },
    /// An agent's comment mentions the user (`@Me`).
    Mentioned { by: String },
}

/// What a notice's Open button shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeTarget {
    Task(TaskRef),
    Board(BoardId),
    Item { board: BoardId, item: fc_core::Id },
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
    let switches = NoticeSwitches::now();
    let started_ms = *app.reminders_ui.started_ms.get_or_insert(now.unix_ms);
    load_shown(&mut app.reminders_ui, &app.root, now.unix_ms);
    if app.reminders_ui.revision != Some(app.doc_revision) {
        rescan(app, switches);
    }
    let today = crate::clock::Today { date: &now.date, format: crate::prefs::get().date_format };
    fire_due(&mut app.reminders_ui, now.unix_ms, started_ms, today, switches);
    if let Some(json) = take_unsaved_shown(&mut app.reminders_ui, now.unix_ms) {
        app.write_local_file(LocalFile::RemindersShown, json);
    }
    if let Some(next) = app.reminders_ui.schedule.iter().find(|scheduled| scheduled.at_ms > now.unix_ms) {
        let wait = Duration::from_millis(u64::try_from(next.at_ms - now.unix_ms).unwrap_or(0));
        ctx.request_repaint_after(wait.min(MAX_WAKE));
    }
    let mut opened = None;
    draw(ctx, app.canvas.rect, &mut app.reminders_ui, &mut opened);
    opened = opened.or_else(|| history::show_list(ctx, &mut app.reminders_ui.history));
    if let Some(target) = opened {
        open(app, target);
    }
}

/// Reads the reminders shown in earlier runs, once.
fn load_shown(state: &mut RemindersState, root: &Path, now_ms: i64) {
    if state.is_shown_loaded {
        return;
    }
    state.is_shown_loaded = true;
    // Reminders shown before the file was read (a test, a very early frame) stay in the list.
    let earlier = shown::load(root, now_ms);
    state.fired.extend(earlier.iter().map(|entry| (entry.task, entry.reminder.clone())));
    state.shown_log.splice(0..0, earlier);
}

/// The file's text when a reminder was shown since the last write, for the save thread.
fn take_unsaved_shown(state: &mut RemindersState, now_ms: i64) -> Option<String> {
    if !state.has_unsaved_shown {
        return None;
    }
    state.has_unsaved_shown = false;
    shown::prune(&mut state.shown_log, now_ms);
    Some(shown::to_json(&state.shown_log))
}

/// Rebuilds the schedule, compares the user's assignments with the last scan's, and notices agents' new comments.
fn rescan(app: &mut FrankApp, switches: NoticeSwitches) {
    let scan = scan(&app.ws, Some((app.current, &app.doc)));
    let after = app.reminders_ui.last_operation;
    let agents = agents_since(&app.journal, after);
    let comments = if switches.comments {
        agent_comments_since(&app.journal, after, &app.ws.people)
    } else {
        Vec::new()
    };
    let state = &mut app.reminders_ui;
    state.revision = Some(app.doc_revision);
    state.last_operation = app.journal.operations().next_back().map(|operation| operation.id);
    state.schedule = scan.schedule;
    for comment in comments {
        let by = comment.by;
        let kind = match (comment.event, comment.mentions_user) {
            (CommentEvent::Resolved, _) => NoticeKind::Resolved { by },
            (_, true) => NoticeKind::Mentioned { by },
            (CommentEvent::Replied, false) => NoticeKind::Replied { by },
            (CommentEvent::Started, false) => NoticeKind::Commented { by },
        };
        // Resolving carries no words: the notice quotes the thread's first message.
        let title = match comment.event {
            CommentEvent::Resolved => thread_title(&app.ws, (app.current, &app.doc), comment.target),
            CommentEvent::Started | CommentEvent::Replied => comment.text,
        };
        let notice = Notice { kind, target: comment.target, title };
        push_notice(state, notice, switches);
    }
    let now_assigned: HashSet<TaskRef> = scan.assigned_to_me.iter().map(|(task, _)| *task).collect();
    let before = state.assigned_to_me.replace(now_assigned);
    // The first scan only learns what is assigned already.
    let Some(before) = before else { return };
    if !switches.task_reminders {
        return;
    }
    for (task, text) in scan.assigned_to_me {
        let Some(agent) = agents.get(&task.board()) else { continue };
        if !before.contains(&task) {
            let title = richtext::plain_text(&text);
            let kind = NoticeKind::Assigned { by: agent.clone() };
            let notice = Notice { kind, target: NoticeTarget::Task(task), title };
            push_notice(state, notice, switches);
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

/// What an agent did to a comment thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CommentEvent {
    /// A new thread on an item.
    Started,
    /// A reply in a thread.
    Replied,
    /// The thread was marked resolved.
    Resolved,
}

/// A comment an agent posted, or a thread it resolved.
struct AgentComment {
    by: String,
    target: NoticeTarget,
    event: CommentEvent,
    /// Empty for a resolved thread.
    text: String,
    /// Its text mentions the local user (DR10.5.4).
    mentions_user: bool,
}

/// The first message of the comment thread `target` points at, without markup, for a notice about the thread.
fn thread_title(ws: &Workspace, open: (BoardId, &Document), target: NoticeTarget) -> String {
    let NoticeTarget::Item { board, item } = target else { return String::new() };
    let doc = if open.0 == board { Some(open.1) } else { ws.board(board).map(|found| &found.doc) };
    let thread = doc.and_then(|doc| doc.item(item)).map(|card| &card.kind);
    let Some(ItemKind::Comment(thread)) = thread else { return "A comment thread".to_owned() };
    thread.messages.first().map_or_else(|| "A comment thread".to_owned(), |first| richtext::plain_text(&first.text))
}

/// The comments agents posted after operation `after`, oldest first: a reply in a thread (`comment_add`), a new
/// thread on an item (`comment_start`), or a thread marked resolved (`comment_resolve`). With `None` (the first scan) there are none: what was in the log before
/// the app looked is not news. `people` tells which mentions are of the local user.
fn agent_comments_since(journal: &Journal, after: Option<OperationId>, people: &[Person]) -> Vec<AgentComment> {
    let Some(after) = after else { return Vec::new() };
    let newer = journal.operations().rev().take_while(|operation| operation.id > after);
    let mut comments: Vec<AgentComment> = newer
        .filter_map(|operation| {
            let Author::Agent { client } = &operation.stamp.by else { return None };
            let fc_core::Command::Comment(command) = &operation.command else { return None };
            let (board, item, text, event) = match command {
                CommentCommand::Add(add) => (add.board, Some(add.item), add.text.as_str(), CommentEvent::Replied),
                CommentCommand::Start(start) => (start.board, start.item, start.text.as_str(), CommentEvent::Started),
                CommentCommand::Resolve(resolve) if resolve.is_resolved => {
                    (resolve.board, Some(resolve.item), "", CommentEvent::Resolved)
                }
                _ => return None,
            };
            let mentions_user = people::mentioned(text, people).contains(&PersonId::LOCAL);
            // A free pin (`comment_start` with no item) points the notice at its board.
            let target = item.map_or(NoticeTarget::Board(board), |item| NoticeTarget::Item { board, item });
            let by = client.clone();
            Some(AgentComment { by, target, event, text: richtext::plain_text(text), mentions_user })
        })
        .collect();
    comments.reverse();
    comments
}

/// Shows every reminder whose time came and that wasn't shown yet. Reminders older than [`CATCH_UP_MS`] before the
/// app started are skipped. With task reminders off they are marked shown without a notice, so turning the switch
/// back on doesn't bring back old ones.
fn fire_due(
    state: &mut RemindersState,
    now_ms: i64,
    started_ms: i64,
    today: crate::clock::Today<'_>,
    switches: NoticeSwitches,
) {
    let due: Vec<Scheduled> = state
        .schedule
        .iter()
        .filter(|scheduled| scheduled.at_ms <= now_ms && scheduled.at_ms >= started_ms - CATCH_UP_MS)
        .filter(|scheduled| !state.fired.contains(&(scheduled.task, scheduled.reminder.clone())))
        .cloned()
        .collect();
    for scheduled in due {
        state.fired.insert((scheduled.task, scheduled.reminder.clone()));
        let entry = shown::Shown { task: scheduled.task, reminder: scheduled.reminder.clone(), at_ms: scheduled.at_ms };
        state.shown_log.push(entry);
        state.has_unsaved_shown = true;
        if !switches.task_reminders {
            continue;
        }
        let title = richtext::plain_text(&scheduled.text);
        let due = scheduled.due_date.as_deref().map(|date| {
            crate::canvas::cards::due_label(date, scheduled.due_time.as_deref(), today)
        });
        let notice = Notice { kind: NoticeKind::Reminder { due }, target: NoticeTarget::Task(scheduled.task), title };
        push_notice(state, notice, switches);
    }
}

/// Adds a notice, sends it to the desktop and plays the chime as the switches say.
fn push_notice(state: &mut RemindersState, notice: Notice, switches: NoticeSwitches) {
    if switches.desktop {
        let (summary, body) = desktop_text(&notice);
        state.desktop.send(desktop::Message::Notify { summary, body });
    }
    if switches.plays_sound {
        state.desktop.send(desktop::Message::Chime);
    }
    state.history.push(notice.clone(), fc_core::author::unix_ms_now());
    state.notices.push(notice);
    if state.notices.len() > MAX_NOTICES {
        state.notices.remove(0);
    }
}

/// A notice's title and body as a desktop notification.
fn desktop_text(notice: &Notice) -> (String, String) {
    match &notice.kind {
        NoticeKind::Reminder { due } => {
            let body = due.as_ref().map(|due| format!("Due {due}")).unwrap_or_default();
            (format!("Reminder: {}", notice.title), body)
        }
        NoticeKind::Assigned { by } => (format!("Assigned to you: {}", notice.title), format!("By {by}")),
        NoticeKind::AgentFinished { detail } | NoticeKind::RenderFinished { detail } => (notice.title.clone(), detail.clone()),
        NoticeKind::Commented { by } => (format!("{by} commented"), notice.title.clone()),
        NoticeKind::Replied { by } => (format!("{by} replied"), notice.title.clone()),
        NoticeKind::Resolved { by } => (format!("{by} resolved a thread"), notice.title.clone()),
        NoticeKind::Mentioned { by } => (format!("{by} mentioned you"), notice.title.clone()),
    }
}

/// "Kiro finished": the notice of an agent that ended a turn after `changes` changes, the last on `board`
/// (Settings › Notifications › Agent finished).
pub fn agent_finished(app: &mut FrankApp, agent: &str, changes: usize, board: Option<BoardId>) {
    let switches = NoticeSwitches::now();
    if !switches.agent_finished {
        return;
    }
    let board_name = board.and_then(|board| app.ws.board(board)).map(|board| board.name.clone());
    let things = if changes == 1 { "1 change".to_owned() } else { format!("{changes} changes") };
    let detail = match board_name {
        Some(name) => format!("{things} on {name}"),
        None => things,
    };
    let target = NoticeTarget::Board(board.unwrap_or(app.current));
    let notice = Notice { kind: NoticeKind::AgentFinished { detail }, target, title: format!("{agent} finished") };
    push_notice(&mut app.reminders_ui, notice, switches);
}

/// "Render finished" / "Render failed": the notice of a render of Motion's queue that ended (MO23.5.1; Settings ›
/// Notifications › Render finished). `detail` is the file's name or the reason it failed; Open goes to the board.
pub fn render_finished(app: &mut FrankApp, title: &str, detail: String) {
    let switches = NoticeSwitches::now();
    if !switches.render_finished {
        return;
    }
    let notice = Notice {
        kind: NoticeKind::RenderFinished { detail },
        target: NoticeTarget::Board(app.current),
        title: title.to_owned(),
    };
    push_notice(&mut app.reminders_ui, notice, switches);
}

/// "Send a test" (Settings › Notifications › Desktop notifications): one desktop notification, and the chime when
/// sounds are on. Answers whether this computer has desktop notifications at all.
pub fn send_test(app: &mut FrankApp) -> bool {
    let summary = crate::settings::APP_NAME.to_owned();
    let body = "Notifications from Modde show like this.".to_owned();
    app.reminders_ui.desktop.send(desktop::Message::Notify { summary, body });
    if NoticeSwitches::now().plays_sound {
        app.reminders_ui.desktop.send(desktop::Message::Chime);
    }
    desktop::IS_AVAILABLE
}

/// Open on a notice: the task, the board, or the commented card.
fn open(app: &mut FrankApp, target: NoticeTarget) {
    match target {
        NoticeTarget::Task(task) => crate::my_tasks::open_task(app, task),
        NoticeTarget::Board(board) => {
            app.my_tasks_ui.is_open = false;
            app.open_board(board);
        }
        NoticeTarget::Item { board, item } => {
            app.my_tasks_ui.is_open = false;
            app.open_board(board);
            crate::canvas::center_on_item(app, item);
        }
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
fn draw(ctx: &egui::Context, canvas: egui::Rect, state: &mut RemindersState, opened: &mut Option<NoticeTarget>) {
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
                            let dismiss_all = "Dismiss all";
                            if widgets::button(ui, ButtonKind::Ghost, ButtonSize::Small, None, dismiss_all).clicked() {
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
                            *opened = Some(notice.target);
                            dismissed.push(index);
                        }
                        Some(NoticeChoice::Dismiss) => dismissed.push(index),
                        None => {}
                    }
                });
            }
        });
    let dismissed: HashSet<usize> = dismissed.into_iter().collect();
    // A notice the person opened or dismissed is looked at: it is read in the bell's list too.
    for &index in &dismissed {
        if let Some(notice) = state.notices.get(index) {
            state.history.mark_matching_read(notice);
        }
    }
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

/// What a notice says besides its title: the kind's name, a detail line (who, or when it is due) and its icon. Shown
/// on the corner card and in the bell's list.
fn describe(notice: &Notice) -> (&'static str, Option<String>, Icon) {
    match &notice.kind {
        NoticeKind::Reminder { due } => ("Reminder", due.as_ref().map(|due| format!("Due {due}")), Icon::Clock),
        NoticeKind::Assigned { by } => ("Assigned to you", Some(format!("By {by}")), Icon::User),
        NoticeKind::AgentFinished { detail } => ("Agent finished", Some(detail.clone()), Icon::Robot),
        NoticeKind::RenderFinished { detail } => ("Render", Some(detail.clone()), Icon::FilmSlate),
        NoticeKind::Commented { by } => ("Comment", Some(format!("By {by}")), Icon::ChatCircle),
        NoticeKind::Replied { by } => ("Reply", Some(format!("By {by}")), Icon::ChatCircle),
        NoticeKind::Resolved { by } => ("Resolved", Some(format!("By {by}")), Icon::CheckCircle),
        NoticeKind::Mentioned { by } => ("Mention", Some(format!("By {by}")), Icon::ChatCircle),
    }
}

fn notice_card(ui: &mut Ui, notice: &Notice) -> Option<NoticeChoice> {
    let (kind_label, detail, icon) = describe(notice);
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

/// Desktop notifications over the session D-Bus (`org.freedesktop.Notifications`) and the notice chime, sent by one
/// worker thread so the frame never waits on the bus or a process. Desktop notifications are Linux only; elsewhere
/// the in-app notice is all.
mod desktop {
    use std::sync::mpsc::{Sender, channel};

    /// Whether this computer gets desktop notifications from the app.
    pub const IS_AVAILABLE: bool = cfg!(target_os = "linux");

    /// What the worker does.
    pub enum Message {
        /// A desktop notification with a title and a body.
        #[cfg_attr(
            not(target_os = "linux"),
            expect(dead_code, reason = "desktop notifications are Linux only; elsewhere the worker drops them")
        )]
        Notify { summary: String, body: String },
        /// The notice chime (Settings › Notifications › Play a sound).
        Chime,
    }

    #[derive(Default)]
    pub struct Notifier {
        sender: Option<Sender<Message>>,
    }

    impl Notifier {
        /// Queues a message. The worker starts on the first one.
        pub fn send(&mut self, message: Message) {
            // Tests never talk to the desktop.
            if cfg!(test) {
                return;
            }
            let sender = self.sender.get_or_insert_with(start);
            // The worker only hangs up when the bus is gone for good; the in-app notice still shows.
            let _ = sender.send(message);
        }
    }

    fn start() -> Sender<Message> {
        let (sender, receiver) = channel::<Message>();
        let spawned = std::thread::Builder::new().name("fc-notifications".into()).spawn(move || run(receiver));
        if let Err(error) = spawned {
            eprintln!("frankencanvas: no desktop notifications: {error}");
        }
        sender
    }

    fn run(receiver: std::sync::mpsc::Receiver<Message>) {
        #[cfg(target_os = "linux")]
        let mut bus = linux::Bus::default();
        for message in receiver {
            match message {
                #[cfg(target_os = "linux")]
                Message::Notify { summary, body } => bus.notify(&summary, &body),
                #[cfg(not(target_os = "linux"))]
                Message::Notify { .. } => {}
                Message::Chime => chime(),
            }
        }
    }

    /// The chime's tone: a short, soft A5.
    // ponytail: a generated sine through ffplay (already needed for audio cards); a designed sound file comes with
    // the brand pass. Without ffplay on PATH nothing plays.
    const CHIME: &str = "sine=frequency=880:duration=0.18,volume=0.3";

    /// Plays the chime and waits for it, on the worker.
    fn chime() {
        let played = fc_core::bundled::command("ffplay")
            .args(["-nodisp", "-autoexit", "-loglevel", "quiet", "-f", "lavfi", "-i", CHIME])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        if let Err(error) = played {
            eprintln!("frankencanvas: no notice sound (ffplay): {error}");
        }
    }

    #[cfg(target_os = "linux")]
    mod linux {
        use std::collections::HashMap;
        use zbus::zvariant::Value;

        /// Let the desktop decide how long a notification stays.
        const DEFAULT_TIMEOUT: i32 = -1;

        /// The session bus, connected on the first notification.
        #[derive(Default)]
        pub struct Bus {
            connection: Option<zbus::Connection>,
            has_failed: bool,
        }

        impl Bus {
            pub fn notify(&mut self, summary: &str, body: &str) {
                if self.has_failed {
                    return;
                }
                if self.connection.is_none() {
                    match async_io::block_on(zbus::Connection::session()) {
                        Ok(connection) => self.connection = Some(connection),
                        Err(error) => {
                            eprintln!("frankencanvas: no desktop notifications: {error}");
                            self.has_failed = true;
                            return;
                        }
                    }
                }
                let Some(connection) = &self.connection else { return };
                let hints: HashMap<&str, Value<'_>> = HashMap::new();
                let actions: Vec<&str> = Vec::new();
                let app_name = crate::settings::APP_NAME;
                let arguments = (app_name, 0u32, "", summary, body, actions, hints, DEFAULT_TIMEOUT);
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

    fn fire_due_on(state: &mut RemindersState, now_ms: i64, started_ms: i64, today: &str) {
        let today = crate::clock::Today { date: today, format: fc_core::remote::DateFormat::MonthDayYear };
        fire_due(state, now_ms, started_ms, today, NoticeSwitches::default());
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
        fire_due_on(&mut state, at - MINUTE_MS, at - MINUTE_MS, "2026-11-26");
        assert!(state.notices.is_empty(), "not yet");
        fire_due_on(&mut state, at, at - MINUTE_MS, "2026-11-26");
        assert_eq!(state.notices.len(), 1);
        assert_eq!(state.notices[0].title, "Light candles");
        assert_eq!(state.notices[0].kind, NoticeKind::Reminder { due: Some("Today".into()) });
        fire_due_on(&mut state, at + MINUTE_MS, at - MINUTE_MS, "2026-11-26");
        assert_eq!(state.notices.len(), 1, "a reminder shows once");
    }

    #[test]
    fn a_reminder_missed_long_before_the_app_started_is_skipped() {
        let ws = workspace_with_tasks(serde_json::json!([{ "text": "Old", "reminder": "2026-11-20T09:00" }]));
        let mut state = state_for(&ws);
        let at = crate::clock::unix_ms_of_local("2026-11-20T09:00").unwrap();
        let started = at + CATCH_UP_MS + MINUTE_MS;
        fire_due_on(&mut state, started, started, "2026-11-21");
        assert!(state.notices.is_empty());
        let mut state = state_for(&ws);
        fire_due_on(&mut state, at + MINUTE_MS, at + MINUTE_MS, "2026-11-20");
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
    fn a_reminder_shown_before_a_restart_is_not_shown_again() {
        let root = std::env::temp_dir().join(format!("fc-reminders-restart-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let ws = workspace_with_tasks(serde_json::json!([{ "text": "Light candles", "reminder": "2026-11-26T09:00" }]));
        let at = crate::clock::unix_ms_of_local("2026-11-26T09:00").unwrap();
        let mut first_run = state_for(&ws);
        load_shown(&mut first_run, &root, at);
        fire_due_on(&mut first_run, at, at - MINUTE_MS, "2026-11-26");
        assert_eq!(first_run.notices.len(), 1);
        let json = take_unsaved_shown(&mut first_run, at).expect("a reminder was shown, so there is something to save");
        assert!(take_unsaved_shown(&mut first_run, at).is_none(), "nothing more to save until another one is shown");
        shown::write(&root, &json).unwrap();
        // The app starts again a minute later, inside the catch-up window: the reminder was shown already.
        let mut second_run = state_for(&ws);
        load_shown(&mut second_run, &root, at + MINUTE_MS);
        fire_due_on(&mut second_run, at + MINUTE_MS, at + MINUTE_MS, "2026-11-26");
        assert!(second_run.notices.is_empty(), "shown before the restart, not shown again");
        let mut forgetful = state_for(&ws);
        fire_due_on(&mut forgetful, at + MINUTE_MS, at + MINUTE_MS, "2026-11-26");
        assert_eq!(forgetful.notices.len(), 1, "without the file it would show again");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_agent_comment_that_mentions_the_user_is_a_mention_notice() {
        let dir = std::env::temp_dir().join(format!("fc-reminders-mention-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = FrankApp::new(Some(dir.clone()));
        let board = app.current;
        let note: ItemKind = serde_json::from_value(serde_json::json!({ "Note": { "text": "Cover" } })).unwrap();
        let pos = Some(v2(0.0, 0.0));
        let create = ItemCreate { board, kind: note, pos, size: None, name: None, wall: None, index: None };
        let item = app.dispatch(Command::ItemCreate(create)).unwrap().items[0];
        rescan(&mut app, NoticeSwitches::default());
        let agent = Author::Agent { client: "kiro".into() };
        let key = TransactionKey::AgentTurn { turn: 1 };
        let start = |text: &str| {
            let start = fc_core::kinds::comment::CommentStart { board, item: Some(item), text: text.into(), ..Default::default() };
            Command::Comment(CommentCommand::Start(start))
        };
        app.dispatch_as(start("Too dark for the cover, @Me?"), agent.clone(), key).unwrap();
        app.dispatch_as(start("Crop it tighter"), agent, TransactionKey::AgentTurn { turn: 1 }).unwrap();
        rescan(&mut app, NoticeSwitches::default());
        let kinds: Vec<&NoticeKind> = app.reminders_ui.notices.iter().map(|notice| &notice.kind).collect();
        assert_eq!(
            kinds,
            [&NoticeKind::Mentioned { by: "kiro".into() }, &NoticeKind::Commented { by: "kiro".into() }]
        );
        let _ = std::fs::remove_dir_all(&dir);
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
        rescan(&mut app, NoticeSwitches::default());
        let task = fc_core::tasks::TaskRef::Todo(TodoTaskAt { board, item: list, task: fc_core::ids::TaskId(1) });
        let update = fc_core::tasks::TaskUpdate {
            assignees: Some(vec![PersonId::LOCAL]),
            ..fc_core::tasks::TaskUpdate::new(task)
        };
        let agent = Author::Agent { client: "kiro".into() };
        let command = Command::Task(fc_core::tasks::TaskCommand::Update(update));
        app.dispatch_as(command, agent, TransactionKey::AgentTurn { turn: 1 }).unwrap();
        rescan(&mut app, NoticeSwitches::default());
        let notices = &app.reminders_ui.notices;
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].kind, NoticeKind::Assigned { by: "kiro".into() });
        assert_eq!(notices[0].title, "Dig");
        rescan(&mut app, NoticeSwitches::default());
        assert_eq!(app.reminders_ui.notices.len(), 1, "an assignment shows once");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn with_task_reminders_off_a_due_reminder_is_skipped_for_good() {
        let ws = workspace_with_tasks(serde_json::json!([{ "text": "Quiet", "reminder": "2026-11-26T09:00" }]));
        let mut state = state_for(&ws);
        let at = crate::clock::unix_ms_of_local("2026-11-26T09:00").unwrap();
        let off = NoticeSwitches { task_reminders: false, ..NoticeSwitches::default() };
        let today = crate::clock::Today { date: "2026-11-26", format: fc_core::remote::DateFormat::MonthDayYear };
        fire_due(&mut state, at, at - MINUTE_MS, today, off);
        assert!(state.notices.is_empty());
        fire_due_on(&mut state, at + MINUTE_MS, at - MINUTE_MS, "2026-11-26");
        assert!(state.notices.is_empty(), "turning reminders back on doesn't bring back the skipped one");
    }

    #[test]
    fn a_comment_an_agent_posts_shows_a_notice_unless_comments_are_off() {
        let dir = std::env::temp_dir().join(format!("fc-reminders-comment-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = FrankApp::new(Some(dir.clone()));
        let board = app.current;
        let kind: ItemKind = serde_json::from_value(serde_json::json!({ "Comment": {} })).unwrap();
        let pos = Some(v2(0.0, 0.0));
        let create = ItemCreate { board, kind, pos, size: None, name: None, wall: None, index: None };
        let thread = app.dispatch(Command::ItemCreate(create)).unwrap().items[0];
        rescan(&mut app, NoticeSwitches::default());
        let comment = |text: &str| {
            let text = text.into();
            let add = fc_core::kinds::comment::CommentAdd { board, item: thread, text, ..Default::default() };
            Command::Comment(fc_core::kinds::CommentCommand::Add(add))
        };
        let agent = Author::Agent { client: "kiro".into() };
        app.dispatch_as(comment("Try **red**"), agent.clone(), TransactionKey::AgentTurn { turn: 1 }).unwrap();
        rescan(&mut app, NoticeSwitches::default());
        let notices = &app.reminders_ui.notices;
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].kind, NoticeKind::Replied { by: "kiro".into() });
        assert_eq!(notices[0].title, "Try red");
        assert_eq!(notices[0].target, NoticeTarget::Item { board, item: thread });

        app.dispatch(comment("Mine")).unwrap();
        app.dispatch_as(comment("Again"), agent, TransactionKey::AgentTurn { turn: 1 }).unwrap();
        let off = NoticeSwitches { comments: false, ..NoticeSwitches::default() };
        rescan(&mut app, off);
        assert_eq!(app.reminders_ui.notices.len(), 1, "the user's own comment never shows, and off means off");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_agent_that_finishes_shows_how_much_it_changed_and_where() {
        let dir = std::env::temp_dir().join(format!("fc-reminders-finished-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = FrankApp::new(Some(dir.clone()));
        let board = app.current;
        let name = app.ws.board(board).map(|board| board.name.clone()).unwrap_or_default();
        agent_finished(&mut app, "Kiro", 12, Some(board));
        let notice = &app.reminders_ui.notices[0];
        assert_eq!(notice.title, "Kiro finished");
        assert_eq!(notice.kind, NoticeKind::AgentFinished { detail: format!("12 changes on {name}") });
        assert_eq!(notice.target, NoticeTarget::Board(board));
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn an_agents_reply_and_a_resolved_thread_are_notices_of_their_own_and_the_list_keeps_them_unread() {
        let dir = std::env::temp_dir().join(format!("fc-reminders-resolved-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = FrankApp::new(Some(dir.clone()));
        let board = app.current;
        let kind: ItemKind = serde_json::from_value(serde_json::json!({ "Comment": {} })).unwrap();
        let pos = Some(v2(0.0, 0.0));
        let create = ItemCreate { board, kind, pos, size: None, name: None, wall: None, index: None };
        let thread = app.dispatch(Command::ItemCreate(create)).unwrap().items[0];
        rescan(&mut app, NoticeSwitches::default());
        let agent = Author::Agent { client: "kiro".into() };
        let key = TransactionKey::AgentTurn { turn: 1 };
        let text = "Try **red**".into();
        let reply = fc_core::kinds::comment::CommentAdd { board, item: thread, text, ..Default::default() };
        app.dispatch_as(Command::Comment(CommentCommand::Add(reply)), agent.clone(), key).unwrap();
        let resolve = fc_core::kinds::comment::CommentResolve { board, item: thread, is_resolved: true };
        app.dispatch_as(Command::Comment(CommentCommand::Resolve(resolve)), agent.clone(), key).unwrap();
        let reopen = fc_core::kinds::comment::CommentResolve { board, item: thread, is_resolved: false };
        app.dispatch_as(Command::Comment(CommentCommand::Resolve(reopen)), agent, key).unwrap();
        rescan(&mut app, NoticeSwitches::default());
        let notices = &app.reminders_ui.notices;
        let kinds: Vec<&NoticeKind> = notices.iter().map(|notice| &notice.kind).collect();
        assert_eq!(kinds, [&NoticeKind::Replied { by: "kiro".into() }, &NoticeKind::Resolved { by: "kiro".into() }]);
        assert_eq!(notices[1].title, "Try red", "a resolved thread quotes its first message");
        assert_eq!(notices[1].target, NoticeTarget::Item { board, item: thread });

        let history = &mut app.reminders_ui.history;
        assert_eq!(history.unread_count(), 2, "every notice is unread in the bell's list");
        history.mark_matching_read(&notices[0].clone());
        assert_eq!(app.reminders_ui.history.unread_count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dismissing_a_corner_notice_reads_it_in_the_list_and_a_task_reminder_is_in_the_list_too() {
        let ws = workspace_with_tasks(serde_json::json!([{ "text": "Light candles", "reminder": "2026-11-26T09:00" }]));
        let mut state = state_for(&ws);
        let at = crate::clock::unix_ms_of_local("2026-11-26T09:00").unwrap();
        fire_due_on(&mut state, at, at - MINUTE_MS, "2026-11-26");
        assert_eq!(state.history.unread_count(), 1);
        let ctx = egui::Context::default();
        let mut opened = None;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let ctx = ui.ctx().clone();
            draw(&ctx, egui::Rect::NOTHING, &mut state, &mut opened);
        });
        output.textures_delta.clear();
        assert_eq!(opened, None, "drawing the card opens nothing");
        let notice = state.notices[0].clone();
        state.history.mark_matching_read(&notice);
        assert_eq!(state.history.unread_count(), 0);
        assert_eq!(state.history.entries()[0].notice.title, "Light candles");
    }
}

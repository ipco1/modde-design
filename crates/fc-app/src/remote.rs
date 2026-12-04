//! MCP live mode, app side: a local socket that lets `fc-mcp` drive the running app (MCP parity).
//!
//! - The app listens on `<project>/.frankencanvas.sock` (Unix only, mode 0600). The protocol lives in
//!   `fc_core::remote`: one JSON [`Request`] per line in, one JSON [`Response`] per line out.
//! - Socket threads never touch the model. Each request goes to the UI thread over a channel and
//!   [`poll`] handles it on the next frame, so the user sees the agent work. The UI thread never
//!   blocks on a socket: it only drains the channel with `try_iter`.
//! - One window per project: if another Frankencanvas already answers on the socket, this window
//!   does not take it over and live mode stays off here.
//! - A project whose folder is too deep for a socket address still works on Linux
//!   (`fc_core::remote::bind_socket`).
//! - Connections are bounded: at most [`slots::MAX_CONNECTIONS`] are served at once, one that goes quiet is closed,
//!   and one past the cap is told why and closed.
//! - Closing the window drops the server, which removes the socket file (only the one this window made).
//! - When nothing connects, nothing changes: no requests, no extra repaints.
//!
//! What agents may do is the user's, in Settings › Agent and MCP ([`Access`], read from the preferences once per
//! frame), and it is enforced here, where their requests arrive:
//! - **Server for agents stopped:** the socket stays bound but the socket threads refuse every request but
//!   `hello`. Removing the socket instead would send fc-mcp to its offline mode, editing `workspace.json` behind
//!   the open app.
//! - **Let agents edit off:** every request that changes the project is refused ([`changes_the_project`]).
//! - **Ask before an agent deletes:** a deleting command waits for the user's answer (`ask.rs`).
//! - The agent access preferences themselves can't be changed over the socket (`prefs_set` refuses them).
//!
//! The socket threads also list who talks (`clients.rs`, Settings' Connected list), and the UI thread remembers
//! where each agent last worked, for its cursor (`cursor.rs`, drawn by `canvas/agent_cursor.rs`).

mod ask;
mod clients;
mod cursor;
#[cfg(unix)]
mod link_handover;
#[cfg(unix)]
mod slots;
#[cfg(any(unix, windows))]
mod wire;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::send_startup_link;

pub use clients::{AgentClient, ClientKey, ClientState, KnownAgent, ago as ago_label, order as order_clients};
pub use cursor::AgentCursor;
// For the Settings tests that talk to the Unix socket.
#[cfg(all(test, unix))]
pub(crate) use {
    ask::NOT_ALLOWED,
    clients::{APP_VERSION, DISCONNECTED},
};

use crate::app::FrankApp;
use eframe::egui;
use fc_core::query;
use fc_core::remote::{Request, Response, Status, ViewCommand, ViewSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long a connection waits for the UI thread to answer.
#[cfg(any(unix, windows))]
const REPLY_TIMEOUT: Duration = Duration::from_secs(10);
/// Requests handled per frame; the rest wait for the next frame (which is requested right away).
const MAX_PER_FRAME: usize = 64;

/// The refusals agents read.
#[cfg(any(unix, windows))]
const SERVER_STOPPED: &str = "the user stopped the server for agents in Settings › Agent and MCP; nothing was \
     applied. Ask them to start it there.";
const READS_ONLY: &str = "agents can read this project but not change it: the user turned off \"Let agents edit\" \
     in Settings › Agent and MCP. Nothing was applied; suggest the change to the user instead.";
const ACCESS_IS_THE_USERS: &str = "only the user changes what agents may do, in Settings › Agent and MCP";

/// One request waiting for the UI thread.
struct Pending {
    req: Request,
    reply: Sender<Response>,
    /// After this the connection has already answered "timed out", so the request is dropped unapplied.
    deadline: Instant,
    /// The agent that sent it, when it says (`from`) or its command names it.
    from: Option<ClientKey>,
}

/// What agents may do in this window, from Settings › Agent and MCP.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Access {
    pub is_server_on: bool,
    pub can_edit: bool,
    pub asks_before_deletes: bool,
    pub shows_cursor: bool,
}

impl Default for Access {
    fn default() -> Self {
        Access { is_server_on: true, can_edit: true, asks_before_deletes: true, shows_cursor: true }
    }
}

impl Access {
    pub fn of(prefs: &crate::prefs::Prefs) -> Self {
        Access {
            is_server_on: prefs.is_agent_server_on,
            can_edit: prefs.agents_can_edit,
            asks_before_deletes: prefs.asks_before_agent_deletes,
            shows_cursor: prefs.shows_agent_cursor,
        }
    }

    /// The access this frame. Tests share the preferences and run in parallel, so outside the tests that pass
    /// their own ([`poll_with`]) every request is let in as by default.
    fn now() -> Self {
        if cfg!(test) {
            return Access::default();
        }
        Access::of(&crate::prefs::get())
    }
}

/// What the socket threads and the UI thread share.
struct Shared {
    /// The server for agents is started (Settings): the socket threads refuse every request but `hello` when not.
    is_accepting: AtomicBool,
    clients: Mutex<clients::Registry>,
    /// Bumped whenever `clients` changes, so the UI thread looks at it only then.
    clients_revision: AtomicU64,
}

impl Shared {
    fn new() -> Arc<Shared> {
        Arc::new(Shared {
            is_accepting: AtomicBool::new(true),
            clients: Mutex::new(clients::Registry::default()),
            clients_revision: AtomicU64::new(0),
        })
    }

    /// Reads the registry. A registry poisoned by a panicking thread is used as it is: it holds only times and
    /// names.
    fn read_clients<T>(&self, read: impl FnOnce(&clients::Registry) -> T) -> T {
        let registry = self.clients.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        read(&registry)
    }

    /// Changes the registry and bumps its revision.
    fn change_clients<T>(&self, change: impl FnOnce(&mut clients::Registry) -> T) -> T {
        let mut registry = self.clients.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let result = change(&mut registry);
        self.clients_revision.fetch_add(1, Ordering::Relaxed);
        result
    }
}

pub struct RemoteServer {
    /// `None` = live mode is off in this window.
    rx: Option<Receiver<Pending>>,
    /// Why live mode is off, for the status line.
    note: Option<String>,
    shared: Arc<Shared>,
    /// The access the last frame read, for the canvas (the agent's cursor) and Settings.
    access: Access,
    asks: ask::Asks,
    cursors: cursor::Cursors,
    /// The `clients_revision` the agents were last remembered at, and when.
    remembered: (u64, u64),
    #[cfg(unix)]
    _bound: Option<unix::Bound>,
    /// Links another launch of the app hands to this window (Linux and macOS).
    #[cfg(unix)]
    link_handover: link_handover::Handover,
    #[cfg(windows)]
    _windows_pipe: Option<windows::Bound>,
}

impl RemoteServer {
    /// A server that listens to nothing yet.
    fn silent(shared: Arc<Shared>) -> RemoteServer {
        RemoteServer {
            rx: None,
            note: None,
            shared,
            access: Access::default(),
            asks: ask::Asks::default(),
            cursors: cursor::Cursors::default(),
            remembered: (0, 0),
            #[cfg(unix)]
            _bound: None,
            #[cfg(unix)]
            link_handover: link_handover::Handover::none(),
            #[cfg(windows)]
            _windows_pipe: None,
        }
    }

    /// Starts listening on the project's socket. Never fails: on any problem live mode is just off
    /// (see [`RemoteServer::note`]).
    pub fn start(root: &Path, ctx: egui::Context) -> RemoteServer {
        #[cfg(unix)]
        {
            Self::start_bounded(root, ctx, slots::ConnectionLimits::default())
        }
        #[cfg(not(unix))]
        {
            let _ = (root, ctx);
            Self::silent(Shared::new())
        }
    }

    /// [`RemoteServer::start`] with the bounds `limits` on the connections (the tests use small ones).
    #[cfg(unix)]
    fn start_bounded(root: &Path, ctx: egui::Context, limits: slots::ConnectionLimits) -> RemoteServer {
        let shared = Shared::new();
        let mut server = Self::silent(shared.clone());
        let (link_handover, link_note) = link_handover::Handover::start(root, &ctx);
        server.link_handover = link_handover;
        server.note = link_note;
        match unix::bind(root, ctx, shared, limits) {
            Ok((rx, bound)) => {
                server.rx = Some(rx);
                server._bound = Some(bound);
            }
            Err(note) => server.note = Some(note),
        }
        server
    }

    /// Starts Windows live mode only for a window that already owns the workspace writer lease.
    /// Acquire it before loading the workspace, and keep this server through the last save.
    #[cfg(windows)]
    pub fn start_windows(writer: fc_core::project::WriterLease, ctx: egui::Context) -> Self {
        let mut server = Self::start(writer.root(), ctx.clone());
        let (bound, rx) = windows::bind(writer, ctx, server.shared.clone());
        server._windows_pipe = Some(bound);
        match rx {
            Ok(rx) => server.rx = Some(rx),
            Err(error) => server.note = Some(format!("MCP live mode is off: {error}")),
        }
        server
    }

    /// Whether this window answers MCP live requests.
    pub fn is_live(&self) -> bool {
        self.rx.is_some()
    }

    /// Why live mode is off, if it is off for a reason worth telling the user.
    pub fn note(&self) -> Option<&str> {
        self.note.as_deref()
    }

    /// What agents may do, as the last frame read it.
    pub fn access(&self) -> Access {
        self.access
    }

    /// The agents' cursors (Settings › Agent and MCP › Show the agent's cursor).
    pub fn cursors(&self) -> &[AgentCursor] {
        self.cursors.all()
    }

    /// The Connected list at `now_ms`.
    pub fn clients(&self, now_ms: u64) -> Vec<AgentClient> {
        self.shared.read_clients(|registry| registry.rows(now_ms))
    }

    /// "Disconnect": refuses this agent session from now on.
    pub fn disconnect(&self, key: &ClientKey) {
        self.shared.change_clients(|registry| registry.disconnect(key));
    }

    /// "Forget" (an idle agent) and "Retry" (an agent in error): takes it off the list until it calls again.
    pub fn forget(&self, key: &ClientKey) {
        self.shared.change_clients(|registry| registry.forget(key));
    }

    /// Whether an agent called `name` talked to this window this run.
    pub fn has_client(&self, name: &str) -> bool {
        self.shared.read_clients(|registry| registry.has(name))
    }
}

/// Called once per frame, before the canvas is drawn. Starts the server on the first frame
/// (`FrankApp::new` has no `egui::Context`), then applies pending agent requests with the access the user set.
pub fn poll(app: &mut FrankApp, ctx: &egui::Context) {
    poll_with(app, ctx, Access::now());
}

/// [`poll`] with the access `access` (tests pass theirs).
pub fn poll_with(app: &mut FrankApp, ctx: &egui::Context, access: Access) {
    if app.remote.is_none() {
        let server = RemoteServer::start(&app.root, ctx.clone());
        if let Some(note) = server.note() {
            app.status = note.to_owned();
        }
        app.remote = Some(server);
    }
    #[cfg(unix)]
    link_handover::poll(app, ctx);
    let Some(server) = app.remote.as_mut() else { return };
    server.access = access;
    server.shared.is_accepting.store(access.is_server_on, Ordering::Relaxed);
    remember_agents(server);
    let batch: Vec<Pending> = match server.rx.as_ref() {
        Some(rx) => rx.try_iter().take(MAX_PER_FRAME).collect(),
        None => return,
    };
    if batch.len() == MAX_PER_FRAME {
        ctx.request_repaint();
    }
    for p in batch {
        if Instant::now() >= p.deadline {
            continue;
        }
        // A board export answers once its file is written, a few frames later (`board_export.rs`).
        if let Request::View { view: ViewCommand::BoardExport(export) } = p.req {
            crate::board_export::start(app, export, Some(p.reply));
            continue;
        }
        if let Some(refusal) = refusal(&p.req, access) {
            // A connection that hung up only means nobody reads the answer.
            let _ = p.reply.send(Response::err(refusal));
            continue;
        }
        if let Some((agent, deletion)) = question_for(&p, access) {
            if let Some(server) = app.remote.as_mut() {
                server.asks.push(ask::Waiting { pending: p, agent, deletion });
            }
            continue;
        }
        let resp = handle(app, ctx, p.req, p.from.as_ref());
        let _ = p.reply.send(resp);
    }
    ask::show(app, ctx);
}

/// Why `req` is refused with `access`, if it is.
fn refusal(req: &Request, access: Access) -> Option<&'static str> {
    if let Request::View { view: ViewCommand::PrefsSet(set) } = req
        && !set.agent_access_fields().is_empty()
    {
        return Some(ACCESS_IS_THE_USERS);
    }
    if !access.can_edit && changes_the_project(req) {
        return Some(READS_ONLY);
    }
    None
}

/// Whether `req` changes the project or the user's own data (their preferences, their recent projects), which
/// agents may not do while "Let agents edit" is off. Reads, the view (open a board, select, zoom, present) and
/// exports to a file stay allowed.
fn changes_the_project(req: &Request) -> bool {
    match req {
        Request::Apply { .. }
        | Request::ApplyBatch { .. }
        | Request::Undo
        | Request::Redo
        | Request::UndoOwn { .. }
        | Request::RedoOwn { .. }
        | Request::UndoTransaction { .. }
        | Request::VersionSave { .. }
        | Request::VersionRestore { .. } => true,
        Request::View { view } => match view {
            ViewCommand::RecentRemove(_) | ViewCommand::CommentsRead(_) | ViewCommand::PrefsSet(_) => true,
            ViewCommand::Collab(request) => request.changes_things(),
            ViewCommand::BoardOpen(_)
            | ViewCommand::LinkOpen(_)
            | ViewCommand::DocumentTabs(_)
            | ViewCommand::SelectionSet(_)
            | ViewCommand::ViewSet(_)
            | ViewCommand::PageOpen(_)
            | ViewCommand::SearchOpen(_)
            | ViewCommand::Present(_)
            | ViewCommand::PlayheadSet(_)
            | ViewCommand::BoardExport(_) => false,
        },
        Request::Checkpoint
        | Request::History
        | Request::VersionCompare { .. }
        | Request::Tree
        | Request::Read { .. }
        | Request::Search { .. }
        | Request::SearchItems { .. }
        | Request::ProjectList { .. }
        | Request::TrashList { .. }
        | Request::Branch { .. }
        | Request::TaskList { .. }
        | Request::Templates { .. }
        | Request::Status
        | Request::Organisation { .. }
        | Request::Hello => false,
    }
}

/// The agent and its deletion, when `p` is an agent's deletion and the user asks first.
fn question_for(p: &Pending, access: Access) -> Option<(String, fc_core::remote::Deletion)> {
    if !access.asks_before_deletes {
        return None;
    }
    let turn = match &p.req {
        Request::Apply { agent: Some(turn), .. } | Request::ApplyBatch { agent: turn, .. } => turn,
        // Everything else is no agent's command: reads, the view, history, or an `Apply` that names no agent.
        _ => return None,
    };
    Some((turn.client.clone(), p.req.deletion()?))
}

/// Remembers the agents heard from in `prefs.json` (for "Last seen" after a restart), at most every
/// [`clients::REMEMBER_EVERY_MS`] and only when the list changed.
fn remember_agents(server: &mut RemoteServer) {
    let revision = server.shared.clients_revision.load(Ordering::Relaxed);
    let (remembered_revision, remembered_ms) = server.remembered;
    let now_ms = fc_core::author::unix_ms_now();
    if revision == remembered_revision || now_ms.saturating_sub(remembered_ms) < clients::REMEMBER_EVERY_MS {
        return;
    }
    server.remembered = (revision, now_ms);
    let seen = server.shared.read_clients(|registry| registry.seen_since(remembered_ms));
    if seen.is_empty() || cfg!(test) {
        return;
    }
    crate::prefs::update(|prefs| prefs.known_agents = clients::remember(&prefs.known_agents, &seen));
}

/// Agents seen on earlier runs that haven't talked to this window yet, newest first.
pub fn remembered_agents(app: &FrankApp, prefs: &crate::prefs::Prefs) -> Vec<KnownAgent> {
    let Some(server) = app.remote.as_ref() else { return prefs.known_agents.clone() };
    prefs.known_agents.iter().filter(|agent| !server.has_client(&agent.name)).cloned().collect()
}

/// "Forget" of an agent seen on an earlier run: takes it off the remembered list.
pub fn forget_remembered(name: &str) {
    crate::prefs::update(|prefs| prefs.known_agents.retain(|agent| agent.name != name));
}

fn handle(app: &mut FrankApp, ctx: &egui::Context, req: Request, from: Option<&ClientKey>) -> Response {
    // A live room has no undo, redo or version restore yet (`collab`): they would change this copy alone.
    if matches!(
        req,
        Request::Undo
            | Request::Redo
            | Request::UndoOwn { .. }
            | Request::RedoOwn { .. }
            | Request::UndoTransaction { .. }
            | Request::VersionRestore { .. }
    ) && crate::collab::refuses_history(app)
    {
        return Response::err(app.status.clone());
    }
    match req {
        Request::Apply { command, agent } => {
            // An agent's command joins its turn's transaction; the journal closes the user's open
            // gesture first, so the user's own edits stay their own undo step.
            let result = match agent {
                Some(turn) => apply_as_agent(app, ctx, command, turn, from),
                None => {
                    app.commit_history();
                    let result = app.dispatch(command);
                    app.commit_history();
                    result
                }
            };
            match result {
                Ok(out) => Response::ok(out),
                Err(e) => Response::err(e.to_string()),
            }
        }
        Request::Checkpoint => {
            app.end_agent_turn();
            let server = app.remote.as_ref();
            let finished = server.and_then(|server| server.shared.change_clients(|registry| registry.end_turn(from)));
            if let Some(finished) = finished {
                crate::reminders::agent_finished(app, &finished.agent, finished.changes, finished.board);
            }
            Response::ok(())
        }
        Request::ApplyBatch { commands, agent } => match apply_batch_as_agent(app, ctx, commands, agent, from) {
            Ok(outcomes) => Response::ok(outcomes),
            Err(error) => Response::err(error.to_string()),
        },
        Request::Undo => Response::ok(Changed { changed: app.undo_reported() }),
        Request::Redo => Response::ok(Changed { changed: app.redo_reported() }),
        Request::UndoOwn { client } => {
            let author = fc_core::Author::Agent { client };
            let report = app.with_history(|ws, journal| journal.undo_own(ws, &author));
            Response::ok(report)
        }
        Request::RedoOwn { client } => {
            let author = fc_core::Author::Agent { client };
            let report = app.with_history(|ws, journal| journal.redo_own(ws, &author));
            Response::ok(report)
        }
        Request::UndoTransaction { transaction, client } => {
            let author = fc_core::Author::Agent { client };
            let result = app.with_history(|ws, journal| journal.undo_transaction(ws, transaction, &author));
            match result {
                Ok(report) => Response::ok(report),
                Err(e) => Response::err(e.to_string()),
            }
        }
        Request::History => Response::ok(app.journal.history()),
        Request::VersionSave { name, client, board } => {
            let author = fc_core::Author::Agent { client };
            match crate::versions::live_save(app, &name, board, author) {
                Ok(info) => Response::ok(info),
                Err(error) => Response::err(error),
            }
        }
        Request::VersionCompare { args } => match crate::versions::live_compare(app, &args) {
            Ok(diff) => Response::ok(diff),
            Err(error) => Response::err(error),
        },
        Request::VersionRestore { args, agent } => {
            let result = crate::versions::live_restore(app, &args, agent);
            match result {
                Ok(boards) => Response::ok(serde_json::json!({ "boards": boards })),
                Err(error) => Response::err(error),
            }
        }
        Request::Tree => Response::ok(app.read_workspace(query::workspace_tree)),
        Request::Read { board } => match app.read_workspace(|ws| query::board_read(ws, board)) {
            Some(view) => Response::ok(view),
            None => missing(board),
        },
        Request::Search { query } => Response::ok(app.read_workspace(|ws| query::board_search(ws, &query))),
        Request::SearchItems { args } => Response::ok(crate::search::answer(app, &args)),
        Request::ProjectList { args } => {
            Response::ok(app.read_workspace(|ws| fc_core::project_dashboard::project_list(ws, &args)))
        }
        Request::TrashList { args } => Response::ok(fc_core::trash::list(&app.ws, &args)),
        Request::Branch { read } => match app.read_workspace(|ws| fc_core::branch::answer(ws, &read)) {
            Ok(answer) => Response::ok(answer),
            Err(error) => Response::err(error),
        },
        Request::TaskList { mut args } => {
            let open = Some((app.current, &app.doc));
            // An agent that doesn't say gets the groups the user sees in My tasks.
            args.week_start = args.week_start.or(Some(crate::clock::week_start()));
            match fc_core::tasks::task_list(&app.ws, open, &args, &crate::clock::today()) {
                Ok(list) => Response::ok(list),
                Err(message) => Response::err(message),
            }
        }
        Request::Templates { query } => match app.read_workspace(|ws| fc_core::templates::query::run(ws, &query)) {
            Ok(answer) => Response::ok(answer),
            Err(error) => Response::err(error),
        },
        Request::View { view } => match view {
            ViewCommand::BoardOpen(c) => {
                if app.ws.board(c.board).is_none() {
                    return missing(c.board);
                }
                app.open_board(c.board);
                Response::ok(status(app))
            }
            ViewCommand::LinkOpen(link) => match crate::boards::open_link(app, &link) {
                Ok(()) => {
                    if from.is_none() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    }
                    Response::ok(status(app))
                }
                Err(error) => Response::err(error),
            },
            ViewCommand::DocumentTabs(command) => match crate::boards::tabs::apply(app, command) {
                Ok(tabs) => Response::ok(tabs),
                Err(error) => Response::err(error),
            },
            ViewCommand::SelectionSet(c) => {
                if app.ws.board(c.board).is_none() {
                    return missing(c.board);
                }
                app.open_board(c.board);
                let mut items = Vec::with_capacity(c.items.len());
                for id in c.items {
                    if app.doc.item(id).is_some() && !items.contains(&id) {
                        items.push(id);
                    }
                }
                app.sel.items = items;
                app.sel.link = None;
                Response::ok(status(app))
            }
            ViewCommand::ViewSet(v) => match view_set(app, ctx, v) {
                Ok(()) => Response::ok(status(app)),
                Err(e) => Response::err(e),
            },
            ViewCommand::PageOpen(open) => match crate::page_editor::apply_view(app, open) {
                Ok(()) => Response::ok(status(app)),
                Err(e) => Response::err(e),
            },
            ViewCommand::SearchOpen(open) => {
                crate::search::open_with(app, open.search);
                Response::ok(status(app))
            }
            ViewCommand::RecentRemove(remove) => match crate::resume::forget_recent_project(app, remove.project) {
                Ok(removed) => Response::ok(removed),
                Err(message) => Response::err(message),
            },
            ViewCommand::CommentsRead(read) => match crate::resume::mark_comments_read(app, &read) {
                Ok(marked) => Response::ok(marked),
                Err(message) => Response::err(message),
            },
            ViewCommand::PlayheadSet(request) => match crate::motion::playhead::apply(app, &request) {
                Ok(state) => Response::ok(state),
                Err(message) => Response::err(message),
            },
            ViewCommand::Collab(request) => match crate::collab::handle_request(app, ctx, request) {
                Ok(answer) => Response::ok(answer),
                Err(message) => Response::err(message),
            },
            ViewCommand::PrefsSet(set) => match crate::prefs::apply_set(&set) {
                Ok(prefs) => Response::ok(prefs),
                Err(message) => Response::err(message),
            },
            ViewCommand::Present(request) => match crate::present::apply(app, request) {
                Ok(status) => Response::ok(status),
                Err(message) => Response::err(message),
            },
            // `poll` hands board exports to `board_export::start` with their reply channel, so this arm only runs
            // for a request that came some other way (tests).
            ViewCommand::BoardExport(export) => {
                let (reply, _) = std::sync::mpsc::channel();
                crate::board_export::start(app, export, Some(reply));
                Response::ok(())
            }
        },
        Request::Status => Response::ok(status(app)),
        Request::Organisation { read } => match app.read_workspace(|ws| fc_core::organisation::read(ws, &read)) {
            Ok(value) => Response::ok(value),
            Err(message) => Response::err(message),
        },
        // The socket threads answer hellos themselves; one that reaches the UI thread (tests) gets the same.
        Request::Hello => {
            let is_accepting = app.remote.as_ref().is_none_or(|server| server.access.is_server_on);
            Response::ok(hello_reply(is_accepting))
        }
    }
}

/// The answer to a hello.
fn hello_reply(is_accepting: bool) -> fc_core::remote::HelloReply {
    fc_core::remote::HelloReply { app_version: clients::APP_VERSION.to_owned(), is_accepting }
}

/// Applies an agent's command in its turn, notes the change for the Connected list and the agent finished notice,
/// and points its cursor at what it touched on the open board.
fn apply_as_agent(
    app: &mut FrankApp,
    ctx: &egui::Context,
    command: fc_core::Command,
    turn: fc_core::remote::AgentTurn,
    from: Option<&ClientKey>,
) -> Result<fc_core::Outcome, fc_core::CommandError> {
    let board = command.board();
    let since_ms = fc_core::author::unix_ms_now();
    let author = fc_core::Author::Agent { client: turn.client.clone() };
    let status = agent_status(&turn.client, std::slice::from_ref(&command));
    let outcome = app.dispatch_as(command, author, fc_core::TransactionKey::AgentTurn { turn: turn.turn })?;
    app.status = status;
    let key = from.cloned().unwrap_or(ClientKey { name: turn.client.clone(), session: None });
    let target = if board == Some(app.current) { cursor::target(app, &turn.client, &outcome, since_ms) } else { None };
    if let Some(server) = app.remote.as_mut() {
        server.shared.change_clients(|registry| registry.note_change(&key, board, since_ms));
        if let (Some(to), Some(board)) = (target, board) {
            let now_secs = ctx.input(|input| input.time);
            server.cursors.point_at(&turn.client, board, to, now_secs);
            ctx.request_repaint();
        }
    }
    Ok(outcome)
}

/// What `undo` and `redo` answer: whether anything changed back.
#[derive(serde::Serialize)]
struct Changed {
    changed: bool,
}

/// [`apply_as_agent`] for commands that apply together or not at all: one transaction in the agent's turn, one
/// frame, one status line, and the cursor at where the last of them landed.
fn apply_batch_as_agent(
    app: &mut FrankApp,
    ctx: &egui::Context,
    commands: Vec<fc_core::Command>,
    turn: fc_core::remote::AgentTurn,
    from: Option<&ClientKey>,
) -> Result<Vec<fc_core::Outcome>, fc_core::CommandError> {
    let boards: Vec<Option<fc_core::BoardId>> = commands.iter().map(fc_core::Command::board).collect();
    let since_ms = fc_core::author::unix_ms_now();
    let author = fc_core::Author::Agent { client: turn.client.clone() };
    let status = agent_status(&turn.client, &commands);
    let key = fc_core::TransactionKey::AgentTurn { turn: turn.turn };
    let outcomes = app.dispatch_all_as(&commands, author, key)?;
    app.status = status;
    let client = from.cloned().unwrap_or(ClientKey { name: turn.client.clone(), session: None });
    let last_board = boards.iter().rev().find_map(|board| *board);
    let made = fc_core::Outcome {
        items: outcomes.iter().flat_map(|outcome| outcome.items.iter().copied()).collect(),
        ..Default::default()
    };
    let is_on_open_board = last_board == Some(app.current);
    let target = if is_on_open_board { cursor::target(app, &turn.client, &made, since_ms) } else { None };
    if let Some(server) = app.remote.as_mut() {
        server.shared.change_clients(|registry| {
            for board in &boards {
                registry.note_change(&client, *board, since_ms);
            }
        });
        if let (Some(to), Some(board)) = (target, last_board) {
            let now_secs = ctx.input(|input| input.time);
            server.cursors.point_at(&turn.client, board, to, now_secs);
            ctx.request_repaint();
        }
    }
    Ok(outcomes)
}

/// What the status line says after an agent's change: who, and which command ("Kiro: item_create"; "Kiro:
/// item_create × 40" for a batch of one command; "Kiro: 12 changes" for a mixed one).
fn agent_status(client: &str, commands: &[fc_core::Command]) -> String {
    let labels: Vec<String> = commands.iter().map(fc_core::journal::command_label).collect();
    let Some(first) = labels.first() else { return format!("{client}: no changes") };
    if labels.len() == 1 {
        return format!("{client}: {first}");
    }
    if labels.iter().all(|label| label == first) {
        return format!("{client}: {first} × {}", labels.len());
    }
    format!("{client}: {} changes", labels.len())
}

fn missing(board: fc_core::BoardId) -> Response {
    Response::err(format!("board {board} does not exist"))
}

/// Zoom first, then center (centering depends on the zoom). `fit` runs on the next canvas frame. The theme goes
/// through `prefs::set_theme`, the same path as the theme button, so it is saved as the user's preference. Hiding
/// the interface comes after the panel fields, as Ctrl+\ after a click on a panel toggle.
fn view_set(app: &mut FrankApp, ctx: &egui::Context, v: ViewSet) -> Result<(), String> {
    if v.zoom.is_some_and(|z| !z.is_finite()) {
        return Err("zoom must be a finite number".into());
    }
    if v.center.is_some_and(|c| !c.x.is_finite() || !c.y.is_finite()) {
        return Err("center must be finite".into());
    }
    if let Some(z) = v.zoom {
        app.canvas.set_zoom_centered(z.clamp(0.05, 8.0));
    }
    if let Some(c) = v.center {
        let rect = app.canvas.rect;
        app.canvas.cam.center_on(rect, c);
    }
    if v.fit {
        app.canvas.fit_requested = true;
    }
    if let Some(s) = v.sidebar {
        app.show_projects = s;
    }
    if let Some(s) = v.inspector {
        app.show_inspector = s;
    }
    if let Some(theme) = v.theme {
        crate::prefs::set_theme(ctx, theme);
    }
    if let Some(is_hidden) = v.interface_hidden {
        crate::topbar::set_interface_hidden(app, is_hidden);
    }
    if let Some(is_locked) = v.editing_locked {
        crate::present::set_locked(app, is_locked);
    }
    if v.leave_version {
        crate::versions::preview::leave(app);
    }
    if let Some(version) = v.view_version {
        crate::versions::preview::view_saved_version(app, version)?;
    }
    crate::canvas::apply_view_set(app, &v);
    if crate::motion::view_set::is_motion_view(&v) {
        crate::motion::view_set::apply(app, &v)?;
    }
    Ok(())
}

fn status(app: &FrankApp) -> Status {
    Status {
        current_board: app.current,
        selection: app.sel.items.clone(),
        zoom: app.canvas.cam.zoom,
        theme: crate::theme::mode(),
        interface_hidden: crate::topbar::is_interface_hidden(app),
        editing_locked: crate::present::is_board_locked(app, app.current),
        viewing_version: app.versions_ui.previewing(),
        motion_viewer: crate::motion::is_active(app).then(|| app.motion_ui.viewer.aids.clone()),
    }
}

#[cfg(unix)]
mod unix {
    use super::slots::{ConnectionLimits, Connections};
    use super::{Pending, Shared, wire};
    use eframe::egui;
    use fc_core::remote::{Response, bind_socket, connect_socket, socket_path};
    use std::io::{Read, Write};
    use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{self, Receiver, Sender};
    use std::time::Duration;

    pub(super) const OWNED: &str = "Another window has this project open; MCP live mode is off here";

    /// A client that stops reading its answer is cut off after this long, so it can't hold a thread for good.
    const WRITE_TIMEOUT: Duration = Duration::from_secs(30);
    /// How long the accept thread spends telling a client past the cap why it is refused.
    const REFUSAL_TIMEOUT: Duration = Duration::from_millis(200);

    /// The socket file this window created. `(device, inode)` says whose file it is, so a window never deletes the
    /// socket another window made after it.
    #[derive(Debug)]
    struct Claim {
        root: PathBuf,
        path: PathBuf,
        file: (u64, u64),
    }

    impl Claim {
        /// The socket file that is in `root` now.
        fn of(root: &Path) -> std::io::Result<Claim> {
            let path = socket_path(root);
            let metadata = std::fs::symlink_metadata(&path)?;
            Ok(Claim { root: root.to_path_buf(), path, file: (metadata.dev(), metadata.ino()) })
        }

        /// Removes the socket file, if it is still the one this window made.
        fn release(&self) {
            let is_ours = std::fs::symlink_metadata(&self.path)
                .is_ok_and(|metadata| (metadata.dev(), metadata.ino()) == self.file);
            if is_ours {
                // Gone already is the same as removed.
                let _ = std::fs::remove_file(&self.path);
            }
        }
    }

    /// The socket this window owns. Dropping it stops the accept thread and removes the file.
    pub(super) struct Bound {
        claim: Claim,
        stop: Arc<AtomicBool>,
    }

    impl Drop for Bound {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            // Wake the accept thread so it sees `stop` and exits.
            let _ = connect_socket(&self.claim.root);
            self.claim.release();
        }
    }

    pub(super) fn bind(
        root: &Path,
        ctx: egui::Context,
        shared: Arc<Shared>,
        limits: ConnectionLimits,
    ) -> Result<(Receiver<Pending>, Bound), String> {
        let off = |e: &dyn std::fmt::Display| format!("MCP live mode is off: {e}");
        let path = socket_path(root);
        std::fs::create_dir_all(root).map_err(|e| off(&e))?;
        if let Ok(meta) = std::fs::symlink_metadata(&path) {
            if !meta.file_type().is_socket() {
                return Err(off(&format!("{} exists and is not a socket", path.display())));
            }
            if connect_socket(root).is_ok() {
                return Err(OWNED.to_owned());
            }
            // Left behind by a window that crashed.
            std::fs::remove_file(&path).map_err(|e| off(&e))?;
        }
        let listener = match bind_socket(root) {
            Ok(l) => l,
            // Another window bound it between our check and our bind.
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => return Err(OWNED.to_owned()),
            Err(e) => return Err(off(&e)),
        };
        let claim = Claim::of(root).map_err(|e| off(&e))?;
        let stop = Arc::new(AtomicBool::new(false));
        let bound = Bound { claim, stop };
        // From here on, dropping `bound` cleans up the file on every error path.
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).map_err(|e| off(&e))?;
        let (tx, rx) = mpsc::channel::<Pending>();
        let stop = bound.stop.clone();
        std::thread::Builder::new()
            .name("fc-remote-accept".into())
            .spawn(move || accept_loop(listener, tx, ctx, stop, shared, limits))
            .map_err(|e| off(&e))?;
        Ok((rx, bound))
    }

    fn accept_loop(
        listener: UnixListener,
        tx: Sender<Pending>,
        ctx: egui::Context,
        stop: Arc<AtomicBool>,
        shared: Arc<Shared>,
        limits: ConnectionLimits,
    ) {
        let connections = Connections::new(limits.max_open);
        for conn in listener.incoming() {
            if stop.load(Ordering::SeqCst) {
                return;
            }
            match conn {
                Ok(stream) => serve_or_refuse(stream, &connections, limits.idle, &tx, &ctx, &shared),
                // E.g. out of file descriptors: back off instead of spinning.
                Err(_) => std::thread::sleep(Duration::from_millis(50)),
            }
        }
    }

    /// Gives the connection a thread and a place among the open ones, or refuses it when the places are taken.
    fn serve_or_refuse(
        stream: UnixStream,
        connections: &Arc<Connections>,
        idle: Duration,
        tx: &Sender<Pending>,
        ctx: &egui::Context,
        shared: &Arc<Shared>,
    ) {
        let Some(slot) = connections.take() else {
            refuse(stream, connections.max());
            return;
        };
        let (tx, ctx, shared) = (tx.clone(), ctx.clone(), shared.clone());
        let spawned = std::thread::Builder::new().name("fc-remote-conn".into()).spawn(move || {
            // The place goes back when the connection ends, however it ends.
            let _slot = slot;
            let has_limits = stream.set_read_timeout(Some(idle)).and(stream.set_write_timeout(Some(WRITE_TIMEOUT)));
            if has_limits.is_ok() {
                wire::serve(stream, &tx, &ctx, &shared);
            }
        });
        // A connection that can't get a thread is dropped, and its place with it; the agent sees it close and
        // retries.
        drop(spawned);
    }

    /// Tells a client past the cap why, then closes the connection.
    fn refuse(mut stream: UnixStream, max: usize) {
        let message = format!("too many live connections ({max} at once); wait a moment and try again");
        let mut line = serde_json::to_string(&Response::err(message)).unwrap_or_default();
        line.push('\n');
        // Nothing here may wait long: this is the accept thread, and a client that doesn't read must not hold it.
        // A client that hung up hears nothing, which is fine, so these errors are not looked at.
        let _ = stream.set_write_timeout(Some(REFUSAL_TIMEOUT));
        let _ = stream.set_read_timeout(Some(REFUSAL_TIMEOUT));
        if stream.write_all(line.as_bytes()).is_ok() {
            // What the client already sent is read before closing: closing on unread data resets the connection,
            // and the reset can take the message with it.
            let _ = stream.read(&mut [0_u8; 4096]);
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use fc_core::command::{BoardCreate, Command};
    use fc_core::query::{BoardView, TreeNode};
    use fc_core::remote::{SelectionSet, call};
    use fc_core::{BoardId, BoardKind, Outcome};
    use std::path::PathBuf;

    fn temp_project(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().subsec_nanos();
        let dir = std::env::temp_dir().join(format!("fc-remote-{tag}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Sends `req` from a client thread and keeps polling the app (like frames) until it answers.
    fn ask(app: &mut FrankApp, ctx: &egui::Context, req: Request) -> Response {
        let root = app.root.clone();
        let client = std::thread::spawn(move || call(&root, &req, Duration::from_secs(5)));
        let start = Instant::now();
        while !client.is_finished() {
            assert!(start.elapsed() < Duration::from_secs(5), "no answer");
            poll(app, ctx);
            std::thread::sleep(Duration::from_millis(2));
        }
        client.join().unwrap().expect("socket call")
    }

    /// The typed result of a successful response.
    macro_rules! result {
        ($t:ty, $r:expr) => {{
            let r: Response = $r;
            assert!(r.ok, "{:?}", r.error);
            serde_json::from_value::<$t>(r.result).unwrap()
        }};
    }

    fn find(nodes: &[TreeNode], id: BoardId) -> bool {
        nodes.iter().any(|n| n.id == id || find(&n.children, id))
    }

    #[test]
    fn remote_requests_drive_the_app() {
        let dir = temp_project("drive");
        let ctx = egui::Context::default();
        let mut app = FrankApp::new(Some(dir.clone()));
        app.remote = Some(RemoteServer::start(&dir, ctx.clone()));
        assert!(app.remote.as_ref().unwrap().is_live());
        assert!(fc_core::remote::socket_path(&dir).exists());
        let home = app.current;

        // Apply: one board, one undo step, saved.
        let create = Command::BoardCreate(BoardCreate {
            parent: home,
            name: "Crypt".into(),
            kind: BoardKind::Board,
            at: None,
            wall: None,
            index: None,
        });
        let out = result!(Outcome, ask(&mut app, &ctx, Request::Apply { command: create, agent: None }));
        let (board, card) = (out.boards[0], out.items[0]);
        assert!(app.doc.item(card).is_some(), "card is on the open board");
        let tree = result!(Vec<TreeNode>, ask(&mut app, &ctx, Request::Tree));
        assert!(find(&tree, board));
        app.save(); // what the autosave thread does within `SAVE_INTERVAL`
        let saved = fc_core::project::load(&dir).unwrap().unwrap();
        assert!(saved.board(board).is_some(), "the agent's change is in the saved file");

        // Read sees the current board's live doc (not the stale ws copy).
        let view = result!(BoardView, ask(&mut app, &ctx, Request::Read { board: home }));
        assert!(view.items.iter().any(|i| i.id == card));
        let hits = result!(Vec<query::SearchHit>, ask(&mut app, &ctx, Request::Search { query: "cryp".into() }));
        assert_eq!(hits.iter().map(|h| h.id).collect::<Vec<_>>(), vec![board]);

        // Selection (unknown ids dropped) and status.
        let sel = SelectionSet { board: home, items: vec![card, 999_999, card] };
        let st = result!(Status, ask(&mut app, &ctx, Request::View { view: ViewCommand::SelectionSet(sel) }));
        assert_eq!(st.selection, vec![card]);
        assert_eq!(app.sel.items, vec![card]);
        let st = result!(Status, ask(&mut app, &ctx, Request::Status));
        assert_eq!((st.current_board, st.selection), (home, vec![card]));

        // View: zoom is clamped, panels toggle.
        let vs = ViewSet { zoom: Some(100.0), inspector: Some(true), ..Default::default() };
        let st = result!(Status, ask(&mut app, &ctx, Request::View { view: ViewCommand::ViewSet(vs) }));
        assert_eq!(st.zoom, 8.0);
        assert!(app.show_inspector);

        // Undo removes the board and its card; redo brings it back.
        assert!(ask(&mut app, &ctx, Request::Undo).ok);
        assert!(app.ws.board(board).is_none() && app.doc.item(card).is_none());
        assert!(app.sel.items.is_empty());
        assert!(ask(&mut app, &ctx, Request::Redo).ok);
        assert!(app.ws.board(board).is_some());

        // Errors are answers, not crashes; the connection survives bad JSON.
        let r = ask(&mut app, &ctx, Request::Read { board: 424_242 });
        assert_eq!(r.error.as_deref(), Some("board 424242 does not exist"));
        let open = fc_core::remote::BoardOpen { board: 424_242 };
        assert!(!ask(&mut app, &ctx, Request::View { view: ViewCommand::BoardOpen(open) }).ok);
        let bad = Command::BoardCreate(BoardCreate {
            parent: 424_242,
            name: "x".into(),
            kind: BoardKind::Board,
            at: None,
            wall: None,
            index: None,
        });
        assert!(!ask(&mut app, &ctx, Request::Apply { command: bad, agent: None }).ok);

        let open = ViewCommand::BoardOpen(fc_core::remote::BoardOpen { board });
        let st = result!(Status, ask(&mut app, &ctx, Request::View { view: open }));
        assert_eq!(st.current_board, board);
        assert_eq!(app.current, board);

        drop(app);
        assert!(!fc_core::remote::socket_path(&dir).exists(), "socket removed on drop");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn link_open_answers_like_the_ui_does() {
        use fc_core::board_info::LinkOpen;
        let dir = temp_project("links");
        let ctx = egui::Context::default();
        let mut app = FrankApp::new(Some(dir.clone()));
        let parent = app.current;
        let create = |kind| BoardCreate { parent, name: "B".into(), kind, at: None, wall: None, index: None };
        let cellar = app.dispatch(Command::BoardCreate(create(BoardKind::Board))).unwrap().boards[0];
        let ask_view = |app: &mut FrankApp, view| handle(app, &ctx, Request::View { view }, None);

        let link = LinkOpen { url: format!("fc://board/{cellar}/cellar") };
        assert!(ask_view(&mut app, ViewCommand::LinkOpen(link)).ok);
        assert_eq!(app.current, cellar);
        let nonsense = LinkOpen { url: "https://example.com".into() };
        assert!(!ask_view(&mut app, ViewCommand::LinkOpen(nonsense)).ok);
        let search = LinkOpen { url: "fc://search?q=fog".into() };
        assert!(ask_view(&mut app, ViewCommand::LinkOpen(search)).ok);
        assert!(crate::search::covers_canvas(&app), "a search link opens the search box");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn view_set_switches_the_theme_and_the_status_reports_it() {
        use fc_core::remote::ThemeMode;
        let dir = temp_project("theme");
        let ctx = egui::Context::default();
        let mut app = FrankApp::new(Some(dir.clone()));
        app.remote = Some(RemoteServer::start(&dir, ctx.clone()));

        let dark = ViewSet { theme: Some(ThemeMode::Dark), ..Default::default() };
        let status = result!(Status, ask(&mut app, &ctx, Request::View { view: ViewCommand::ViewSet(dark) }));
        assert_eq!(status.theme, ThemeMode::Dark);
        assert_eq!(crate::theme::bg_canvas(), crate::theme::DARK.bg_canvas, "the tokens follow");
        assert!(ctx.global_style().visuals.dark_mode, "egui's style follows");

        let light = ViewSet { theme: Some(ThemeMode::Light), ..Default::default() };
        let status = result!(Status, ask(&mut app, &ctx, Request::View { view: ViewCommand::ViewSet(light) }));
        assert_eq!(status.theme, ThemeMode::Light);
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn view_set_shows_an_earlier_version_read_only_and_leave_version_brings_the_board_back() {
        use fc_core::command::{Command, ItemCreate};
        let dir = temp_project("view-version");
        let ctx = egui::Context::default();
        let mut app = FrankApp::new(Some(dir.clone()));
        app.remote = Some(RemoteServer::start(&dir, ctx.clone()));
        let note = |app: &mut FrankApp, text: &str| {
            let kind = fc_core::ItemKind::Note { text: text.into() };
            let board = app.current;
            let create = ItemCreate { board, kind, pos: None, size: None, name: None, wall: None, index: None };
            app.dispatch(Command::ItemCreate(create)).unwrap().items[0]
        };
        let first = note(&mut app, "first");
        app.commit_history();
        let stamp = fc_core::Stamp::new(fc_core::Author::User, 5);
        let named = fc_core::versions::VersionReason::Named;
        let saved = fc_core::versions::save(&dir, &app.snapshot(), "Before", named, &stamp);
        let version = saved.unwrap().id;
        let later = note(&mut app, "later");

        let view = ViewSet { view_version: Some(version), ..Default::default() };
        let status = result!(Status, ask(&mut app, &ctx, Request::View { view: ViewCommand::ViewSet(view) }));
        assert_eq!(status.viewing_version, Some(version));
        assert!(app.doc.item(first).is_some() && app.doc.item(later).is_none(), "the old canvas is on screen");

        let unknown = ViewSet { view_version: Some(fc_core::ids::VersionId(1)), ..Default::default() };
        assert!(!ask(&mut app, &ctx, Request::View { view: ViewCommand::ViewSet(unknown) }).ok);

        let leave = ViewSet { leave_version: true, ..Default::default() };
        let status = result!(Status, ask(&mut app, &ctx, Request::View { view: ViewCommand::ViewSet(leave) }));
        assert_eq!(status.viewing_version, None);
        assert!(app.doc.item(later).is_some(), "the board is as it was");
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn view_set_hides_the_interface_and_brings_back_the_panels_that_were_open() {
        let dir = temp_project("hide");
        let ctx = egui::Context::default();
        let mut app = FrankApp::new(Some(dir.clone()));
        app.remote = Some(RemoteServer::start(&dir, ctx.clone()));
        app.show_projects = true;
        app.show_inspector = false;

        let hide = ViewSet { interface_hidden: Some(true), ..Default::default() };
        let status = result!(Status, ask(&mut app, &ctx, Request::View { view: ViewCommand::ViewSet(hide) }));
        assert!(status.interface_hidden);
        assert!(!app.show_projects && !app.show_inspector, "the panels went with the interface");

        let show = ViewSet { interface_hidden: Some(false), ..Default::default() };
        let status = result!(Status, ask(&mut app, &ctx, Request::View { view: ViewCommand::ViewSet(show) }));
        assert!(!status.interface_hidden);
        assert!(app.show_projects, "the projects panel was open before");
        assert!(!app.show_inspector);
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_agents_undo_reverts_its_own_turn_and_leaves_the_users_edit() {
        let dir = temp_project("undo-own");
        let ctx = egui::Context::default();
        let mut app = FrankApp::new(Some(dir.clone()));
        app.remote = Some(RemoteServer::start(&dir, ctx.clone()));
        app.commit_history();
        let board = app.current;
        let note = |text: &str| {
            Command::ItemCreate(fc_core::command::ItemCreate {
                board,
                kind: fc_core::ItemKind::Note { text: text.into() },
                pos: None,
                size: None,
                name: None,
                wall: None,
                index: None,
            })
        };
        let turn = fc_core::remote::AgentTurn { client: "kiro".into(), turn: 1 };
        let applied = ask(&mut app, &ctx, Request::Apply { command: note("theirs"), agent: Some(turn) });
        let theirs = result!(fc_core::Outcome, applied).items[0];
        let mine = app.dispatch(note("mine")).unwrap().items[0];
        app.commit_history();

        let report = ask(&mut app, &ctx, Request::UndoOwn { client: "kiro".into() });
        assert!(report.ok, "{:?}", report.error);
        assert!(app.doc.item(mine).is_some(), "the user's note stays");
        assert!(app.doc.item(theirs).is_none(), "the agent's note is undone");
        let rows = result!(Vec<fc_core::journal::HistoryRow>, ask(&mut app, &ctx, Request::History));
        assert!(rows.iter().any(|row| row.is_undone));
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn invalid_json_gets_an_error_and_the_connection_stays_open() {
        use std::io::{BufRead, BufReader, Write};
        let dir = temp_project("json");
        let ctx = egui::Context::default();
        let mut app = FrankApp::new(Some(dir.clone()));
        app.remote = Some(RemoteServer::start(&dir, ctx.clone()));
        let path = fc_core::remote::socket_path(&dir);
        let client = std::thread::spawn(move || {
            let s = std::os::unix::net::UnixStream::connect(path).unwrap();
            s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut w = s.try_clone().unwrap();
            let mut r = BufReader::new(s);
            let mut lines = Vec::new();
            for req in ["{nope\n", "\n", "{\"op\":\"status\"}\n"] {
                w.write_all(req.as_bytes()).unwrap();
                if req.trim().is_empty() {
                    continue;
                }
                let mut l = String::new();
                r.read_line(&mut l).unwrap();
                lines.push(serde_json::from_str::<Response>(&l).unwrap());
            }
            lines
        });
        let start = Instant::now();
        while !client.is_finished() {
            assert!(start.elapsed() < Duration::from_secs(5), "no answer");
            poll(&mut app, &ctx);
            std::thread::sleep(Duration::from_millis(2));
        }
        let lines = client.join().unwrap();
        assert!(!lines[0].ok && lines[0].error.as_deref().unwrap().starts_with("invalid request"));
        assert!(lines[1].ok, "same connection still answers");
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Sends `req` from a client thread as `from`, polling the app with `access` until it answers.
    fn ask_with(app: &mut FrankApp, ctx: &egui::Context, access: Access, req: Request) -> Response {
        let root = app.root.clone();
        let version = clients::APP_VERSION.into();
        let from = fc_core::remote::ClientHello { client: "kiro".into(), session: 9, fc_mcp_version: version };
        let timeout = Duration::from_secs(5);
        let client = std::thread::spawn(move || fc_core::remote::call_from(&root, &req, Some(&from), timeout));
        let start = Instant::now();
        while !client.is_finished() {
            assert!(start.elapsed() < Duration::from_secs(5), "no answer");
            poll_with(app, ctx, access);
            std::thread::sleep(Duration::from_millis(2));
        }
        client.join().unwrap().expect("socket call")
    }

    fn agent_note(board: fc_core::BoardId) -> Request {
        let command = Command::ItemCreate(fc_core::command::ItemCreate {
            board,
            kind: fc_core::ItemKind::Note { text: "agent".into() },
            pos: None,
            size: None,
            name: None,
            wall: None,
            index: None,
        });
        Request::Apply { command, agent: Some(fc_core::remote::AgentTurn { client: "kiro".into(), turn: 1 }) }
    }

    #[test]
    fn with_let_agents_edit_off_an_agents_change_is_refused_and_its_reads_still_work() {
        let dir = temp_project("reads-only");
        let ctx = egui::Context::default();
        let mut app = FrankApp::new(Some(dir.clone()));
        app.remote = Some(RemoteServer::start(&dir, ctx.clone()));
        let reads_only = Access { can_edit: false, ..Access::default() };
        let items_before = app.doc.items.len();
        let board = app.current;

        let refused = ask_with(&mut app, &ctx, reads_only, agent_note(board));
        assert_eq!(refused.error.as_deref(), Some(READS_ONLY));
        assert_eq!(app.doc.items.len(), items_before, "nothing was created");
        for change in [Request::UndoOwn { client: "kiro".into() }, Request::Undo, Request::Redo] {
            assert_eq!(ask_with(&mut app, &ctx, reads_only, change).error.as_deref(), Some(READS_ONLY));
        }
        let set = fc_core::remote::PrefsSet { shows_undo_redo: Some(false), ..Default::default() };
        let prefs = Request::View { view: ViewCommand::PrefsSet(set) };
        assert_eq!(ask_with(&mut app, &ctx, reads_only, prefs).error.as_deref(), Some(READS_ONLY));

        assert!(ask_with(&mut app, &ctx, reads_only, Request::Tree).ok, "reads still work");
        assert!(ask_with(&mut app, &ctx, reads_only, Request::Status).ok);
        let edits = ask_with(&mut app, &ctx, Access::default(), agent_note(board));
        assert!(edits.ok, "back on, the same change goes through: {:?}", edits.error);
        assert_eq!(app.doc.items.len(), items_before + 1);
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_agent_can_never_change_what_agents_may_do() {
        let dir = temp_project("access-is-the-users");
        let ctx = egui::Context::default();
        let mut app = FrankApp::new(Some(dir.clone()));
        app.remote = Some(RemoteServer::start(&dir, ctx.clone()));
        for set in [
            fc_core::remote::PrefsSet { agents_can_edit: Some(true), ..Default::default() },
            fc_core::remote::PrefsSet { is_agent_server_on: Some(false), ..Default::default() },
            fc_core::remote::PrefsSet { asks_before_agent_deletes: Some(false), ..Default::default() },
        ] {
            let request = Request::View { view: ViewCommand::PrefsSet(set) };
            let refused = ask_with(&mut app, &ctx, Access::default(), request);
            assert_eq!(refused.error.as_deref(), Some(ACCESS_IS_THE_USERS));
        }
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_stopped_server_refuses_every_request_but_hello_without_waiting_for_a_frame() {
        let dir = temp_project("stopped");
        let ctx = egui::Context::default();
        let mut app = FrankApp::new(Some(dir.clone()));
        app.remote = Some(RemoteServer::start(&dir, ctx.clone()));
        let stopped = Access { is_server_on: false, ..Access::default() };
        poll_with(&mut app, &ctx, stopped);
        // No more frames: the socket thread answers on its own.
        let root = app.root.clone();
        let status = fc_core::remote::call(&root, &Request::Status, Duration::from_secs(5)).unwrap();
        assert_eq!(status.error.as_deref(), Some(SERVER_STOPPED));
        let hello = fc_core::remote::call(&root, &Request::Hello, Duration::from_secs(5)).unwrap();
        let reply: fc_core::remote::HelloReply = serde_json::from_value(hello.result).unwrap();
        assert!(!reply.is_accepting);
        assert_eq!(reply.app_version, clients::APP_VERSION);
        assert!(ask_with(&mut app, &ctx, Access::default(), Request::Status).ok, "started again");
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn second_window_does_not_steal_the_socket_and_stale_files_are_replaced() {
        let dir = temp_project("owner");
        let ctx = egui::Context::default();
        let first = RemoteServer::start(&dir, ctx.clone());
        assert!(first.is_live());
        let second = RemoteServer::start(&dir, ctx.clone());
        assert!(!second.is_live());
        assert_eq!(second.note(), Some(unix::OWNED));
        drop(second);
        assert!(fc_core::remote::socket_path(&dir).exists(), "the refused window leaves the owner's socket alone");

        // The lazy start in `poll` reports the refusal on the status line.
        let mut app = FrankApp::new(Some(dir.clone()));
        poll(&mut app, &ctx);
        assert_eq!(app.status, unix::OWNED);
        drop(app);

        // A socket file nobody listens on (crashed window) is replaced.
        drop(first);
        let stale = std::os::unix::net::UnixListener::bind(fc_core::remote::socket_path(&dir)).unwrap();
        drop(stale);
        assert!(fc_core::remote::socket_path(&dir).exists());
        let third = RemoteServer::start(&dir, ctx);
        assert!(third.is_live(), "{:?}", third.note());
        drop(third);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(any(target_os = "linux", target_os = "android"))]
    #[test]
    fn a_project_folder_too_deep_for_a_socket_address_still_serves_live_requests() {
        let top = temp_project("deep");
        let mut dir = top.clone();
        while fc_core::remote::socket_path(&dir).as_os_str().len() <= 140 {
            dir.push("a-folder-name-with-twenty-chars");
        }
        std::fs::create_dir_all(&dir).unwrap();
        let ctx = egui::Context::default();
        let mut app = FrankApp::new(Some(dir.clone()));
        app.remote = Some(RemoteServer::start(&dir, ctx.clone()));
        let server = app.remote.as_ref().unwrap();
        assert!(server.is_live(), "{:?}", server.note());
        let status = result!(Status, ask(&mut app, &ctx, Request::Status));
        assert_eq!(status.current_board, app.current);
        drop(app);
        assert!(!fc_core::remote::socket_path(&dir).exists(), "the socket is removed when the window closes");
        let _ = std::fs::remove_dir_all(&top);
    }

    /// Opens a connection to the project's socket and sends one status request on it.
    fn connect_and_ask_status(dir: &std::path::Path) -> std::os::unix::net::UnixStream {
        use std::io::Write;
        let mut stream = fc_core::remote::connect_socket(dir).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        stream.write_all(b"{\"op\":\"status\"}\n").unwrap();
        stream
    }

    #[test]
    fn a_connection_past_the_cap_is_told_why_and_closed_and_a_closed_one_frees_its_place() {
        use std::io::{BufRead, BufReader};
        let dir = temp_project("cap");
        let ctx = egui::Context::default();
        let mut app = FrankApp::new(Some(dir.clone()));
        let limits = slots::ConnectionLimits { max_open: 2, idle: Duration::from_secs(60) };
        app.remote = Some(RemoteServer::start_bounded(&dir, ctx.clone(), limits));
        // Two clients connect and say nothing: they hold both places.
        let first = fc_core::remote::connect_socket(&dir).unwrap();
        let _second = fc_core::remote::connect_socket(&dir).unwrap();

        let third = connect_and_ask_status(&dir);
        let mut line = String::new();
        BufReader::new(third).read_line(&mut line).unwrap();
        let refusal: Response = serde_json::from_str(&line).unwrap();
        assert!(!refusal.ok);
        let message = refusal.error.unwrap();
        assert!(message.contains("too many live connections (2 at once)"), "{message}");

        // The first client hangs up: its place is free again, and the next request is served.
        drop(first);
        let mut served = false;
        for _ in 0..100 {
            let reply = ask(&mut app, &ctx, Request::Status);
            if reply.ok {
                served = true;
                break;
            }
            assert!(reply.error.as_deref().unwrap_or("").contains("too many"), "{:?}", reply.error);
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(served, "the freed place never came back");
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_connection_that_sends_nothing_is_closed_after_the_idle_time_and_its_place_is_free() {
        use std::io::Read;
        let dir = temp_project("idle");
        let ctx = egui::Context::default();
        let mut app = FrankApp::new(Some(dir.clone()));
        let limits = slots::ConnectionLimits { max_open: 1, idle: Duration::from_millis(200) };
        app.remote = Some(RemoteServer::start_bounded(&dir, ctx.clone(), limits));
        let mut silent = fc_core::remote::connect_socket(&dir).unwrap();
        silent.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        // The app hangs up on it: reading says end of file, and it had no answer to wait for.
        let mut buffer = [0_u8; 16];
        assert_eq!(silent.read(&mut buffer).unwrap(), 0, "closed by the server");
        let mut served = false;
        for _ in 0..100 {
            if ask(&mut app, &ctx, Request::Status).ok {
                served = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(served, "the idle connection kept the only place");
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn closing_the_window_removes_its_socket_file_but_not_one_another_window_made_since() {
        let dir = temp_project("drop");
        let path = fc_core::remote::socket_path(&dir);
        let first = RemoteServer::start(&dir, egui::Context::default());
        assert!(path.exists());
        drop(first);
        assert!(!path.exists(), "the window's own socket goes with it");

        // A window that lost its socket to a newer one leaves the newer one alone: the old file is moved aside, not
        // deleted, so its inode number can't be handed to the new file.
        let older = RemoteServer::start(&dir, egui::Context::default());
        std::fs::rename(&path, dir.join("moved-aside")).unwrap();
        let newer = RemoteServer::start(&dir, egui::Context::default());
        assert!(newer.is_live(), "{:?}", newer.note());
        drop(older);
        assert!(path.exists(), "the newer window's socket stays");
        drop(newer);
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn agent_turn(turn: u64) -> fc_core::remote::AgentTurn {
        fc_core::remote::AgentTurn { client: "kiro".into(), turn }
    }

    fn note_command(board: fc_core::BoardId, text: &str) -> Command {
        Command::ItemCreate(fc_core::command::ItemCreate {
            board,
            kind: fc_core::ItemKind::Note { text: text.into() },
            pos: None,
            size: None,
            name: None,
            wall: None,
            index: None,
        })
    }

    #[test]
    fn a_batch_from_an_agent_applies_every_command_in_one_turn_and_the_status_names_the_agent() {
        let dir = temp_project("batch");
        let ctx = egui::Context::default();
        let mut app = FrankApp::new(Some(dir.clone()));
        app.remote = Some(RemoteServer::start(&dir, ctx.clone()));
        let board = app.current;
        let before = app.doc.items.len();
        let commands = vec![note_command(board, "fog"), note_command(board, "bones"), note_command(board, "candles")];
        let batch = Request::ApplyBatch { commands, agent: agent_turn(7) };

        let answer = ask_with(&mut app, &ctx, Access::default(), batch);
        let outcomes = result!(Vec<Outcome>, answer);
        assert_eq!(outcomes.len(), 3, "one outcome per command");
        assert!(outcomes.iter().all(|outcome| outcome.items.len() == 1));
        assert_eq!(app.doc.items.len(), before + 3);
        assert_eq!(app.status, "kiro: item_create × 3");
        let rows = app.journal.history();
        assert_eq!(rows.len(), 1, "one transaction");
        assert_eq!(rows[0].info.operation_count, 3);
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_batch_with_one_bad_command_changes_nothing_and_says_why() {
        let dir = temp_project("batch-bad");
        let ctx = egui::Context::default();
        let mut app = FrankApp::new(Some(dir.clone()));
        app.remote = Some(RemoteServer::start(&dir, ctx.clone()));
        let board = app.current;
        let before = app.doc.items.len();
        let commands = vec![note_command(board, "fog"), note_command(424_242, "nowhere")];
        let batch = Request::ApplyBatch { commands, agent: agent_turn(1) };
        let answer = ask_with(&mut app, &ctx, Access::default(), batch);
        assert!(!answer.ok, "the second command has no board");
        assert_eq!(app.doc.items.len(), before, "the first one was not kept");
        assert!(app.journal.history().is_empty(), "nothing was recorded");
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_single_agent_change_names_the_agent_and_the_command_in_the_status() {
        let dir = temp_project("status");
        let ctx = egui::Context::default();
        let mut app = FrankApp::new(Some(dir.clone()));
        app.remote = Some(RemoteServer::start(&dir, ctx.clone()));
        let board = app.current;
        let note = Request::Apply { command: note_command(board, "fog"), agent: Some(agent_turn(1)) };
        assert!(ask_with(&mut app, &ctx, Access::default(), note).ok);
        assert_eq!(app.status, "kiro: item_create");
        // A change the user makes themselves says nothing about an agent.
        app.status.clear();
        let own = ask(&mut app, &ctx, Request::Apply { command: note_command(board, "mine"), agent: None });
        assert!(own.ok);
        assert!(!app.status.contains("kiro"), "{}", app.status);
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_status_line_counts_a_batch_of_one_command_and_a_mixed_one() {
        let rename = |name: &str| Command::BoardRename(fc_core::command::BoardRename { board: 1, name: name.into() });
        assert_eq!(agent_status("Kiro", &[rename("a")]), "Kiro: board_rename");
        assert_eq!(agent_status("Kiro", &[rename("a"), rename("b")]), "Kiro: board_rename × 2");
        assert_eq!(agent_status("Kiro", &[rename("a"), note_command(1, "x")]), "Kiro: 2 changes");
        assert_eq!(agent_status("Kiro", &[]), "Kiro: no changes");
    }

    #[test]
    fn undo_and_redo_answer_whether_anything_changed_back() {
        #[derive(serde::Deserialize)]
        struct Changed {
            changed: bool,
        }
        let dir = temp_project("changed");
        let ctx = egui::Context::default();
        let mut app = FrankApp::new(Some(dir.clone()));
        app.remote = Some(RemoteServer::start(&dir, ctx.clone()));
        app.commit_history();
        let board = app.current;
        let mine = app.dispatch(note_command(board, "mine")).unwrap().items[0];
        app.commit_history();
        assert!(result!(Changed, ask(&mut app, &ctx, Request::Undo)).changed);
        assert!(app.doc.item(mine).is_none());
        assert!(!result!(Changed, ask(&mut app, &ctx, Request::Undo)).changed, "nothing left to undo");
        assert!(result!(Changed, ask(&mut app, &ctx, Request::Redo)).changed);
        assert!(app.doc.item(mine).is_some());
        assert!(!result!(Changed, ask(&mut app, &ctx, Request::Redo)).changed, "nothing left to redo");
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_batch_that_deletes_asks_the_user_first_like_a_single_delete_and_one_that_does_not_does_not() {
        let pending = |request: Request| {
            let (reply, _answers) = std::sync::mpsc::channel();
            Pending { req: request, reply, deadline: Instant::now() + Duration::from_secs(5), from: None }
        };
        let delete = Command::ItemsDelete(fc_core::command::ItemsDelete { board: 3, items: vec![8, 9] });
        let note = note_command(3, "kept");
        let asking = Access::default();
        let risky = pending(Request::ApplyBatch { commands: vec![note.clone(), delete], agent: agent_turn(1) });
        let (agent, deletion) = question_for(&risky, asking).expect("a question");
        assert_eq!(agent, "kiro");
        assert_eq!(deletion, fc_core::remote::Deletion::Items { board: 3, count: 2 });
        let harmless = pending(Request::ApplyBatch { commands: vec![note.clone(), note], agent: agent_turn(1) });
        assert_eq!(question_for(&harmless, asking), None);
        let trusting = Access { asks_before_deletes: false, ..Access::default() };
        assert_eq!(question_for(&risky, trusting), None, "the user turned the question off");
    }

    #[test]
    fn with_let_agents_edit_off_a_batch_is_refused_like_any_change() {
        let board = 1;
        let batch = Request::ApplyBatch { commands: vec![note_command(board, "x")], agent: agent_turn(1) };
        let reads_only = Access { can_edit: false, ..Access::default() };
        assert_eq!(refusal(&batch, reads_only), Some(READS_ONLY));
        assert_eq!(refusal(&batch, Access::default()), None);
    }
}

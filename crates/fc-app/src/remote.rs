//! MCP live mode, app side: a local socket that lets `fc-mcp` drive the running app (MCP parity).
//!
//! - The app listens on `<project>/.frankencanvas.sock` (Unix only, mode 0600). The protocol lives in
//!   `fc_core::remote`: one JSON [`Request`] per line in, one JSON [`Response`] per line out.
//! - Socket threads never touch the model. Each request goes to the UI thread over a channel and
//!   [`poll`] handles it on the next frame, so the user sees the agent work. The UI thread never
//!   blocks on a socket: it only drains the channel with `try_iter`.
//! - One window per project: if another Frankencanvas already answers on the socket, this window
//!   does not take it over and live mode stays off here.
//! - When nothing connects, nothing changes: no requests, no extra repaints.

use crate::app::FrankApp;
use eframe::egui;
use fc_core::query;
use fc_core::remote::{Request, Response, Status, ViewCommand, ViewSet};
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};

/// How long a connection waits for the UI thread to answer.
// ponytail: live mode listens on a Unix socket only, so on Windows nothing waits; a named pipe would bring it there.
#[cfg_attr(not(unix), expect(dead_code, reason = "only the Unix socket waits for replies"))]
const REPLY_TIMEOUT: Duration = Duration::from_secs(10);
/// Requests handled per frame; the rest wait for the next frame (which is requested right away).
const MAX_PER_FRAME: usize = 64;

/// One request waiting for the UI thread.
struct Pending {
    req: Request,
    reply: Sender<Response>,
    /// After this the connection has already answered "timed out", so the request is dropped unapplied.
    deadline: Instant,
}

pub struct RemoteServer {
    /// `None` = live mode is off in this window.
    rx: Option<Receiver<Pending>>,
    /// Why live mode is off, for the status line.
    note: Option<String>,
    #[cfg(unix)]
    _bound: Option<unix::Bound>,
}

impl RemoteServer {
    /// Starts listening on the project's socket. Never fails: on any problem live mode is just off
    /// (see [`RemoteServer::note`]).
    pub fn start(root: &Path, ctx: egui::Context) -> RemoteServer {
        #[cfg(unix)]
        {
            match unix::bind(root, ctx) {
                Ok((rx, bound)) => RemoteServer { rx: Some(rx), note: None, _bound: Some(bound) },
                Err(note) => RemoteServer { rx: None, note: Some(note), _bound: None },
            }
        }
        #[cfg(not(unix))]
        {
            let _ = (root, ctx);
            RemoteServer { rx: None, note: None }
        }
    }

    /// Whether this window answers MCP live requests.
    #[cfg(test)]
    #[cfg_attr(not(unix), expect(dead_code, reason = "the tests that read it need the Unix socket"))]
    pub fn is_live(&self) -> bool {
        self.rx.is_some()
    }

    /// Why live mode is off, if it is off for a reason worth telling the user.
    pub fn note(&self) -> Option<&str> {
        self.note.as_deref()
    }
}

/// Called once per frame, before the canvas is drawn. Starts the server on the first frame
/// (`FrankApp::new` has no `egui::Context`), then applies pending agent requests.
pub fn poll(app: &mut FrankApp, ctx: &egui::Context) {
    if app.remote.is_none() {
        let server = RemoteServer::start(&app.root, ctx.clone());
        if let Some(note) = server.note() {
            app.status = note.to_owned();
        }
        app.remote = Some(server);
    }
    let batch: Vec<Pending> = match app.remote.as_ref().and_then(|r| r.rx.as_ref()) {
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
        let resp = handle(app, ctx, p.req);
        let _ = p.reply.send(resp);
    }
}

fn handle(app: &mut FrankApp, ctx: &egui::Context, req: Request) -> Response {
    match req {
        Request::Apply { command, agent } => {
            // An agent's command joins its turn's transaction; the journal closes the user's open
            // gesture first, so the user's own edits stay their own undo step.
            let result = match agent {
                Some(turn) => {
                    let author = fc_core::Author::Agent { client: turn.client };
                    app.dispatch_as(command, author, fc_core::TransactionKey::AgentTurn { turn: turn.turn })
                }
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
            Response::ok(())
        }
        Request::Undo => {
            app.undo();
            Response::ok(())
        }
        Request::Redo => {
            app.redo();
            Response::ok(())
        }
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
        Request::VersionSave { name, client } => {
            let author = fc_core::Author::Agent { client };
            match crate::versions::live_save(app, &name, author) {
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
                Ok(()) => Response::ok(()),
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
        Request::TaskList { args } => {
            let open = Some((app.current, &app.doc));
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
    }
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
    crate::canvas::apply_view_set(app, &v);
    Ok(())
}

fn status(app: &FrankApp) -> Status {
    Status {
        current_board: app.current,
        selection: app.sel.items.clone(),
        zoom: app.canvas.cam.zoom,
        theme: crate::theme::mode(),
        interface_hidden: crate::topbar::is_interface_hidden(app),
    }
}

#[cfg(unix)]
mod unix {
    use super::{Pending, REPLY_TIMEOUT};
    use eframe::egui;
    use fc_core::remote::{Request, Response, socket_path};
    use std::io::{BufRead, BufReader, Read, Write};
    use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    /// Longest request line accepted (commands are small; media goes by file path).
    const MAX_LINE: u64 = 64 * 1024 * 1024;
    /// Extra wait on the connection side, so a request the UI started just before its deadline
    /// still gets its real answer.
    const GRACE: Duration = Duration::from_secs(1);

    pub(super) const OWNED: &str = "Another window has this project open; MCP live mode is off here";

    /// The socket this window owns. Dropping it stops the accept thread and removes the file.
    pub(super) struct Bound {
        path: PathBuf,
        /// (device, inode) of the socket we created, so we never delete someone else's.
        file: (u64, u64),
        stop: Arc<AtomicBool>,
    }

    impl Drop for Bound {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            // Wake the accept thread so it sees `stop` and exits.
            let _ = UnixStream::connect(&self.path);
            if std::fs::symlink_metadata(&self.path).is_ok_and(|m| (m.dev(), m.ino()) == self.file) {
                let _ = std::fs::remove_file(&self.path);
            }
        }
    }

    pub(super) fn bind(root: &Path, ctx: egui::Context) -> Result<(Receiver<Pending>, Bound), String> {
        let off = |e: &dyn std::fmt::Display| format!("MCP live mode is off: {e}");
        let path = socket_path(root);
        std::fs::create_dir_all(root).map_err(|e| off(&e))?;
        if let Ok(meta) = std::fs::symlink_metadata(&path) {
            if !meta.file_type().is_socket() {
                return Err(off(&format!("{} exists and is not a socket", path.display())));
            }
            if UnixStream::connect(&path).is_ok() {
                return Err(OWNED.to_owned());
            }
            // Left behind by a window that crashed.
            std::fs::remove_file(&path).map_err(|e| off(&e))?;
        }
        let listener = match UnixListener::bind(&path) {
            Ok(l) => l,
            // Another window bound it between our check and our bind.
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => return Err(OWNED.to_owned()),
            Err(e) => return Err(off(&e)),
        };
        let meta = std::fs::symlink_metadata(&path).map_err(|e| off(&e))?;
        let stop = Arc::new(AtomicBool::new(false));
        let bound = Bound { path: path.clone(), file: (meta.dev(), meta.ino()), stop };
        // From here on, dropping `bound` cleans up the file on every error path.
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).map_err(|e| off(&e))?;
        let (tx, rx) = mpsc::channel::<Pending>();
        let stop = bound.stop.clone();
        std::thread::Builder::new()
            .name("fc-remote-accept".into())
            .spawn(move || accept_loop(listener, tx, ctx, stop))
            .map_err(|e| off(&e))?;
        Ok((rx, bound))
    }

    fn accept_loop(listener: UnixListener, tx: Sender<Pending>, ctx: egui::Context, stop: Arc<AtomicBool>) {
        for conn in listener.incoming() {
            if stop.load(Ordering::SeqCst) {
                return;
            }
            match conn {
                Ok(stream) => {
                    let (tx, ctx) = (tx.clone(), ctx.clone());
                    // A connection that can't get a thread is dropped; the agent sees it close and retries.
                    let _ = std::thread::Builder::new()
                        .name("fc-remote-conn".into())
                        .spawn(move || serve(stream, tx, ctx));
                }
                // E.g. out of file descriptors: back off instead of spinning.
                Err(_) => std::thread::sleep(Duration::from_millis(50)),
            }
        }
    }

    /// One connection: newline-delimited requests, answered in order.
    fn serve(stream: UnixStream, tx: Sender<Pending>, ctx: egui::Context) {
        let Ok(mut out) = stream.try_clone() else { return };
        let mut reader = BufReader::new(stream);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            match (&mut reader).take(MAX_LINE).read_until(b'\n', &mut buf) {
                Ok(0) | Err(_) => return,
                Ok(_) => {}
            }
            let too_long = buf.last() != Some(&b'\n') && buf.len() as u64 >= MAX_LINE;
            if buf.iter().all(u8::is_ascii_whitespace) {
                continue;
            }
            let resp = if too_long {
                Response::err("request too long")
            } else {
                match serde_json::from_slice::<Request>(&buf) {
                    Ok(req) => ask_ui(req, &tx, &ctx),
                    Err(e) => Response::err(format!("invalid request: {e}")),
                }
            };
            let unencodable = r#"{"ok":false,"error":"could not encode the response"}"#;
            let mut line = serde_json::to_string(&resp).unwrap_or_else(|_| unencodable.to_owned());
            line.push('\n');
            if out.write_all(line.as_bytes()).is_err() || too_long {
                return;
            }
        }
    }

    fn ask_ui(req: Request, tx: &Sender<Pending>, ctx: &egui::Context) -> Response {
        let (reply, answer) = mpsc::channel();
        let deadline = Instant::now() + REPLY_TIMEOUT;
        if tx.send(Pending { req, reply, deadline }).is_err() {
            return Response::err("the app is closing");
        }
        ctx.request_repaint();
        match answer.recv_timeout(REPLY_TIMEOUT + GRACE) {
            Ok(r) => r,
            Err(RecvTimeoutError::Timeout) => Response::err(
                "the app did not answer within 10 s (is its window minimized?); nothing was applied",
            ),
            Err(RecvTimeoutError::Disconnected) => Response::err("the app is closing"),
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
}

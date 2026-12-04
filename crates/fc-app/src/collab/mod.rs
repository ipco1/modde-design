//! Live collaboration in the app (design: `docs/design/collab-server.md` §10; engine: `crates/fc-sync`).
//!
//! While a room is open, the app is a **replica**: its project folder is the room's project plus `.collab.json`
//! (`file.rs`), and a worker thread (`engine.rs`, over `ws.rs`) keeps a [`fc_sync::replica::Replica`] in step with the
//! server. Every `FrankApp::dispatch` in a room goes through [`dispatch`], which edits the replica (so the UI, the
//! live MCP socket and agents all take the same road) and shows the replica's workspace. Changes from others reach
//! the screen through [`poll`], once per frame, when the worker says the shown copy changed.
//!
//! | File | Does |
//! |:--|:--|
//! | `engine.rs` | connects, hello/welcome, feeds the replica, sends pending, reconnects with backoff |
//! | `ws.rs`, `http.rs`, `assets.rs` | WebSocket, room and server info over HTTP, files by hash |
//! | `start.rs` | Start live session (a project goes up) and Join (a snapshot comes down), on worker threads |
//! | `host.rs` | Host on this computer: `fc-server` and a `cloudflared` tunnel as child processes |
//! | `presence.rs` | cursors out and in, drawn by the canvas |
//! | `ui.rs`, `request.rs` | the Share window's state and the Join window; the `collab_*` MCP requests |
//!
//! What a room can't do yet, said once here: undo and redo (the room's per-person undo is after the submission),
//! the History panel, versions, and favourites and templates (the room refuses them, `fc_core::access`).

pub mod assets;
pub mod engine;
pub mod file;
pub mod host;
pub mod http;
pub mod presence;
mod request;
pub mod shared;
pub mod start;
pub mod status;
pub mod ui;
mod ws;

#[cfg(test)]
mod e2e;
#[cfg(test)]
mod tests;

use crate::app::FrankApp;
use crate::toast::{self, Toast};
use assets::{AssetSync, Assets, Endpoint};
use engine::{Engine, Identity, Persist, ToWorker};
use eframe::egui;
use fc_core::access;
use fc_core::command::{Command, CommandError, Outcome};
use fc_core::{Author, Stamp};
use file::CollabFile;
use shared::{Shared, lock};
use std::path::PathBuf;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub use request::handle_request;

/// How long the worker waits on the socket per round: the delay before a change goes out, at worst.
const WORKER_WAIT: Duration = Duration::from_millis(20);

/// One open room.
pub struct Session {
    pub shared: Arc<Shared>,
    pub file: CollabFile,
    pub assets: Arc<AssetSync>,
    pub outgoing: Mutex<presence::Outgoing>,
    tx: Sender<ToWorker>,
    seen_revision: u64,
    seen_files: u64,
    /// Ask for an invite link as soon as the room says this device owns it (right after Start live session).
    wants_invite: bool,
    announced_closed: bool,
}

impl Session {
    /// Connects the replica folder `root` to its room.
    pub fn start(ctx: &egui::Context, root: PathBuf, file: CollabFile) -> Session {
        let waker = ctx.clone();
        let shared = Shared::new(move || waker.request_repaint());
        let (tx, inbox) = channel();
        let endpoint = Endpoint { server: file.server.clone(), room: file.room.clone(), token: file.token().to_owned() };
        let assets = AssetSync::start(endpoint, fc_core::project::assets_dir(&root), shared.clone());
        let engine = Engine::new(
            shared.clone(),
            Box::new(ws::WsConnector { server: file.server.clone(), room: file.room.clone() }),
            assets.clone(),
            inbox,
            Identity {
                credential: file.credential.clone(),
                name: file.name.clone(),
                app_version: env!("CARGO_PKG_VERSION").to_owned(),
            },
            Some(Persist::new(root.clone(), file.clone())),
            file.pending.clone(),
        );
        let spawned = std::thread::Builder::new().name("modde-collab".into()).spawn(move || engine.run(WORKER_WAIT));
        if let Err(error) = spawned {
            eprintln!("modde: could not start the live session: {error}");
        }
        Session {
            shared,
            file,
            assets,
            outgoing: Mutex::new(presence::Outgoing::default()),
            tx,
            seen_revision: 0,
            seen_files: 0,
            wants_invite: false,
            announced_closed: false,
        }
    }

    pub fn send(&self, message: ToWorker) {
        let _ = self.tx.send(message);
    }

    /// The invite link for `role`, when the owner made one this session.
    pub fn invite_link(&self, role: fc_core::access::Role) -> Option<String> {
        let token = lock(&self.shared.info).invites.get(&role).cloned()?;
        Some(
            // The web form, which chats and browsers make clickable; its page opens the app with the fc:// link.
            fc_core::deep_link::JoinLink { server: self.file.link_server().to_owned(), room: self.file.room.clone(), invite: token }
                .to_web_link(),
        )
    }

    /// Ends the worker (it saves `.collab.json` on its way out).
    pub fn stop(&self) {
        self.shared.stop.store(true, std::sync::atomic::Ordering::Release);
        self.send(ToWorker::Stop);
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Everything collaboration keeps in the app (`FrankApp::collab`).
#[derive(Default)]
pub struct CollabState {
    session: Option<Session>,
    /// `fc-server` and the tunnel this app started (Host on this computer).
    pub host: Option<host::Host>,
    pub share: ui::ShareLive,
    pub join: ui::JoinFlow,
    checked_resume: bool,
    /// Ask the new window for an invite link and show the Share window once it is connected (after Start).
    open_invite: bool,
}

impl CollabState {
    pub fn session(&self) -> Option<&Session> {
        self.session.as_ref()
    }

    /// Whether this window is a copy of a live room (edits go through the replica).
    pub fn is_in_room(&self) -> bool {
        self.session.is_some()
    }

    /// What survives switching to another project folder: the server this app hosts and the windows' state. The
    /// session ends (the new folder starts its own, if it is a replica).
    pub fn carried(mut self) -> CollabState {
        if let Some(session) = self.session.take() {
            session.stop();
        }
        self.checked_resume = false;
        self
    }
}

/// Once per frame, before the shell: starts the session of a replica folder, shows what others changed, raises
/// notices and runs the tasks of the Share and Join windows.
pub fn poll(app: &mut FrankApp, ctx: &egui::Context) {
    if !app.collab.checked_resume {
        app.collab.checked_resume = true;
        resume(app, ctx);
    }
    sync_session(app, ctx);
    ui::poll_tasks(app, ctx);
}

/// Opens the room of a replica folder (a restart, or the switch right after Start or Join).
fn resume(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(file) = file::load(&app.root) else { return };
    let mut session = Session::start(ctx, app.root.clone(), file);
    session.wants_invite = std::mem::take(&mut app.collab.open_invite);
    if session.wants_invite {
        crate::topbar::open_share(app);
    }
    app.collab.session = Some(session);
}

/// Copies what the worker changed into the app, and raises its notices.
fn sync_session(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(session) = app.collab.session.as_mut() else { return };
    let mut adopt = None;
    let revision = session.shared.revision();
    if revision != session.seen_revision {
        session.seen_revision = revision;
        adopt = lock(&session.shared.replica).as_ref().map(|replica| replica.shown().clone());
    }
    let (notices, closed, is_owner_online) = {
        let mut info = lock(&session.shared.info);
        let closed = info.closed.as_ref().map(|bye| bye.message.clone()).filter(|_| !session.announced_closed);
        let owner = info.is_connected && info.role.is_some_and(|role| role.manages_members());
        (std::mem::take(&mut info.notices), closed, owner)
    };
    if let Some(message) = &closed {
        session.announced_closed = true;
        toast::push(ctx, Toast::error(message.clone()));
    }
    if is_owner_online && std::mem::take(&mut session.wants_invite) {
        session.send(ToWorker::Admin(fc_sync::protocol::RoomAdmin::InviteLinkCreate { role: access::Role::Editor }));
    }
    let files = session.shared.files_revision.load(std::sync::atomic::Ordering::Acquire);
    let refresh_media = files != session.seen_files && session.assets.waiting() == 0;
    if refresh_media {
        session.seen_files = files;
    }
    if let Some(ws) = adopt {
        app.adopt_room_workspace(ws);
    }
    if refresh_media {
        // ponytail: a picture that was looked up before its file arrived stays "failed" in the media cache, so the
        // whole cache starts again once the downloads are done; look up only the files that arrived when it hurts.
        app.media = crate::media::MediaCache::new(fc_core::project::assets_dir(&app.root));
    }
    for notice in notices {
        toast::push(ctx, Toast::info(notice));
    }
}

/// `FrankApp::dispatch` for a window that is a room's copy: `None` when it isn't one (the normal road applies).
/// Edits the replica, shows the result, and sends the change to the worker.
pub fn dispatch(app: &mut FrankApp, commands: &[Command], author: &Author) -> Option<Result<Vec<Outcome>, CommandError>> {
    let session = app.collab.session.as_ref()?;
    let shared = session.shared.clone();
    let result = edit(&shared, commands, author);
    session.send(ToWorker::Wake);
    Some(match result {
        Ok((outcomes, shown)) => {
            app.adopt_room_workspace(shown);
            Ok(outcomes)
        }
        Err(error) => {
            app.status = error.to_string();
            Err(error)
        }
    })
}

/// The edit itself, without the app: checks the role, applies every command to the replica (all or none for
/// several) and returns the outcomes and the workspace to show.
pub fn edit(
    shared: &Shared,
    commands: &[Command],
    author: &Author,
) -> Result<(Vec<Outcome>, fc_core::Workspace), CommandError> {
    let agent = author.agent_client().map(str::to_owned);
    let role = lock(&shared.info).role;
    let mut slot = lock(&shared.replica);
    let Some(replica) = slot.as_mut() else {
        return Err(CommandError("Still connecting to the live session: try again in a moment".to_owned()));
    };
    if let Some(role) = role {
        for command in commands {
            access::allows(role, command).map_err(|refusal| CommandError(refusal.0))?;
        }
    }
    let at_ms = engine::now_ms();
    if commands.len() > 1 {
        // All or none: try them on a copy first. ponytail: the copy takes ids from the plain counters, so a batch
        // that names an id one of its own commands creates is only checked as far as the ids line up.
        let mut scratch = replica.shown().clone();
        let stamp = Stamp::new(fc_sync::room::author_of(replica.person(), agent.as_deref()), at_ms);
        for command in commands {
            fc_core::command::apply(&mut scratch, command, &stamp)?;
        }
    }
    let mut outcomes = Vec::with_capacity(commands.len());
    for command in commands {
        let (_, outcome) = replica.edit(command.clone(), agent.clone(), at_ms)?;
        outcomes.push(outcome);
    }
    Ok((outcomes, replica.shown().clone()))
}

/// Ends the session and goes back to the project the app had open before it, or the default one.
pub fn leave(app: &mut FrankApp) -> Result<(), String> {
    let Some(session) = app.collab.session.take() else { return Err("this window is not in a live session".to_owned()) };
    session.stop();
    let target = session
        .file
        .opened_from
        .clone()
        .filter(|folder| fc_core::project::workspace_path(folder).is_file())
        .unwrap_or_else(fc_core::project::default_root);
    drop(session);
    app.switch_project(target);
    Ok(())
}

/// Stops what this app started: the tunnel and the server. Called when the app quits.
pub fn shutdown(app: &mut FrankApp) {
    if let Some(session) = app.collab.session.take() {
        session.stop();
    }
    app.collab.host = None;
}

/// Whether collaboration refuses a change to the history (undo, redo, restoring a version) and says why.
pub fn refuses_history(app: &mut FrankApp) -> bool {
    if !app.collab.is_in_room() {
        return false;
    }
    app.status = "Undo, redo and versions aren't available in a live session yet".to_owned();
    true
}

/// The last time `now` the sync status was read, for tests that fake the clock.
pub fn status_of(app: &FrankApp, now: Instant) -> Option<status::SyncStatus> {
    app.collab.session().map(|session| session.shared.status(now))
}

/// The people to show as present: this person and the members online. `None` outside a live room (everyone is shown).
pub fn online_people(app: &FrankApp) -> Option<Vec<fc_core::ids::PersonId>> {
    let session = app.collab.session()?;
    let info = lock(&session.shared.info);
    let mut online: Vec<_> = info.members.iter().filter(|member| member.is_online).map(|member| member.person).collect();
    online.extend(info.person);
    Some(online)
}

/// The Join window's drawing, once per frame.
pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    ui::show_join(app, ctx);
}

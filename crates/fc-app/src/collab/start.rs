//! The two ways into a room that need the network before the app can switch to the room's folder: **Start live
//! session** (a project goes up into a new room) and **Join** (an invite link comes down as a snapshot). Both run on
//! a worker thread ([`Task`]) and end the same way: a replica folder with the room's project and `.collab.json`,
//! which the app then opens and which connects like after any restart (`mod.rs`).

use super::assets::{Endpoint, http_agent, ids_in_workspace, upload};
use super::engine::Connector;
use super::file::{self, CollabFile};
use super::http;
use super::shared::lock;
use super::ws::WsConnector;
use eframe::egui;
use fc_core::deep_link::JoinLink;
use fc_core::workspace::{BoardId, Workspace};
use fc_sync::protocol::{ClientMessage, Credential, Hello, MAX_NAME_CHARS, PROTOCOL_VERSION, ServerMessage, WelcomeStart};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

/// How long a join waits for the server's welcome (it carries the room's whole snapshot).
const JOIN_TIMEOUT: Duration = Duration::from_secs(60);

/// Work on another thread whose answer the UI picks up on a later frame.
pub struct Task<T> {
    rx: Receiver<Result<T, String>>,
}

impl<T: Send + 'static> Task<T> {
    pub fn spawn(ctx: &egui::Context, work: impl FnOnce() -> Result<T, String> + Send + 'static) -> Task<T> {
        let (sender, rx) = channel();
        let ctx = ctx.clone();
        let spawned = std::thread::Builder::new().name("modde-collab-task".into()).spawn(move || {
            let _ = sender.send(work());
            ctx.request_repaint();
        });
        if let Err(error) = spawned {
            eprintln!("modde: could not start a worker: {error}");
        }
        Task { rx }
    }

    /// The answer, once it is there.
    pub fn poll(&self) -> Option<Result<T, String>> {
        match self.rx.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err("the task stopped without an answer".to_owned())),
        }
    }
}

/// How far an upload has got, for the Share window.
#[derive(Default)]
pub struct Progress {
    pub step: Mutex<(String, usize, usize)>,
}

impl Progress {
    fn set(&self, text: &str, done: usize, total: usize) {
        *lock(&self.step) = (text.to_owned(), done, total);
    }

    pub fn text(&self) -> String {
        let (text, done, total) = lock(&self.step).clone();
        if total > 0 { format!("{text} {done} of {total}") } else { text }
    }
}

/// What the Share window asked for.
pub struct ShareInput {
    /// The app's whole workspace, with the open board's canvas in place.
    pub workspace: Workspace,
    pub project: BoardId,
    pub assets_dir: PathBuf,
    /// How this app reaches the server.
    pub server: String,
    /// What invite links carry, when it isn't `server`.
    pub public_server: Option<String>,
    /// Authorises making the room (`Authorization: Bearer`).
    pub admin_token: Option<String>,
    pub name: String,
    pub color: String,
    pub opened_from: PathBuf,
}

/// The project alone as a workspace of its own: its boards and the people list (what a project archive holds).
pub fn standalone(ws: &Workspace, project: BoardId) -> Result<Workspace, String> {
    if !ws.projects.contains(&project) {
        return Err(format!("board {project} is not a project"));
    }
    let mut seen = std::collections::HashSet::from([project]);
    let mut order = vec![project];
    let mut next = 0;
    while let Some(&board) = order.get(next) {
        next += 1;
        for child in ws.children(board) {
            if seen.insert(child) {
                order.push(child);
            }
        }
    }
    let mut room = Workspace { projects: vec![project], next_id: ws.next_id, people: ws.people.clone(), ..Workspace::default() };
    for board in order {
        if let Some(found) = ws.board(board) {
            room.boards.insert(board, found.clone());
        }
    }
    Ok(room)
}

/// Start live session: the project goes up into a new room, its files after it, and the replica folder is made.
pub fn share(input: ShareInput, progress: &Progress) -> Result<PathBuf, String> {
    let room_ws = standalone(&input.workspace, input.project)?;
    let files: Vec<String> = ids_in_workspace(&room_ws)
        .into_iter()
        .filter(|id| fc_core::assets::asset_path(&input.assets_dir, id).is_file())
        .collect();
    progress.set("Creating the room", 0, 0);
    let created = http::create_room(&input.server, &input.name, &room_ws, input.admin_token.as_deref())?;
    let endpoint = Endpoint { server: input.server.clone(), room: created.room.clone(), token: created.member_token.clone() };
    let agent = http_agent();
    for (index, id) in files.iter().enumerate() {
        progress.set("Uploading files", index, files.len());
        upload(&agent, &endpoint, &input.assets_dir, id)?;
    }
    let folder = file::replica_folder(&input.server, &created.room);
    fc_core::project::save(&folder, &room_ws)?;
    let assets = fc_core::project::assets_dir(&folder);
    for id in &files {
        let from = fc_core::assets::asset_path(&input.assets_dir, id);
        let to = fc_core::assets::asset_path(&assets, id);
        // A hard link costs no space; a copy is the fallback across drives.
        if std::fs::hard_link(&from, &to).is_err() {
            std::fs::copy(&from, &to).map_err(|error| format!("{}: {error}", to.display()))?;
        }
    }
    file::save(
        &folder,
        &CollabFile {
            server: input.server,
            public_server: input.public_server,
            room: created.room,
            credential: Credential::Member { token: created.member_token },
            
            name: input.name,
            color: input.color,
            person: Some(created.person),
            opened_from: Some(input.opened_from),
            local_seq_floor: 0,
            pending: Vec::new(),
        },
    )?;
    Ok(folder)
}

/// Join: connects with the invite, takes the snapshot and the member token, and makes the replica folder. A room
/// this device already has a folder for just opens it.
pub fn join(link: &JoinLink, name: &str, color: &str, opened_from: PathBuf, progress: &Progress) -> Result<PathBuf, String> {
    join_into(file::replica_folder(&link.server, &link.room), link, name, color, opened_from, progress)
}

/// [`join`] with the replica folder chosen by the caller.
pub fn join_into(
    folder: PathBuf,
    link: &JoinLink,
    name: &str,
    color: &str,
    opened_from: PathBuf,
    progress: &Progress,
) -> Result<PathBuf, String> {
    if file::load(&folder).is_some() {
        return Ok(folder);
    }
    progress.set("Connecting", 0, 0);
    let mut connector = WsConnector { server: link.server.clone(), room: link.room.clone() };
    let mut conn = connector.connect()?;
    let name: String = name.chars().take(MAX_NAME_CHARS).collect();
    conn.send(&ClientMessage::Hello(Hello {
        protocol: PROTOCOL_VERSION,
        app_version: env!("CARGO_PKG_VERSION").to_owned(),
        credential: Credential::Invite { token: link.invite.clone() },
        since_seq: None,
        name: Some(name.clone()),
    }))?;
    progress.set("Getting the room", 0, 0);
    let deadline = Instant::now() + JOIN_TIMEOUT;
    let welcome = loop {
        if Instant::now() > deadline {
            return Err("the server didn't answer".to_owned());
        }
        match conn.recv(Duration::from_millis(250))? {
            Some(ServerMessage::Welcome(welcome)) => break *welcome,
            Some(ServerMessage::Bye(bye)) => return Err(bye.message),
            _ => {}
        }
    };
    let WelcomeStart::Snapshot { workspace, .. } = welcome.start else {
        return Err("the server sent changes instead of the room".to_owned());
    };
    let token = welcome.member_token.ok_or("the server didn't give this device a member token")?;
    fc_core::project::save(&folder, &workspace)?;
    file::save(
        &folder,
        &CollabFile {
            server: link.server.clone(),
            public_server: None,
            room: link.room.clone(),
            credential: Credential::Member { token },
            name,
            color: color.to_owned(),
            person: Some(welcome.person),
            opened_from: Some(opened_from),
            local_seq_floor: 0,
            pending: Vec::new(),
        },
    )?;
    Ok(folder)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_becomes_a_workspace_of_its_own_without_the_other_projects() {
        let mut ws = Workspace::default();
        let mine = ws.add_project("Mine");
        let other = ws.add_project("Other");
        let room = standalone(&ws, mine).unwrap();
        assert_eq!(room.projects, vec![mine]);
        assert!(room.board(mine).is_some() && room.board(other).is_none());
        assert_eq!(room.next_id, ws.next_id);
        assert!(standalone(&ws, 987_654).is_err());
    }
}

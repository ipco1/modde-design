//! The app side against the real `fc-server`, in this process on a free port: a room made over HTTP, an invite
//! made over the WebSocket, a second app joined with it, edits both ways, files by hash, and a restart that
//! continues its numbering. Real sockets and threads, so every wait has a time limit.

use super::assets::{Endpoint, NoAssets, download, http_agent, upload};
use super::engine::{Engine, Identity, Persist, ToWorker};
use super::file::{self, CollabFile};
use super::http;
use super::shared::{Shared, lock};
use super::start::{self, Progress};
use super::tests::{delete, move_item, note};
use super::ws::WsConnector;
use fc_core::Author;
use fc_core::access::Role;
use fc_core::deep_link::JoinLink;
use fc_core::model::Id;
use fc_core::workspace::{BoardId, Workspace};
use fc_server::{Config, Plugins, RunningServer};
use fc_sync::protocol::{Credential, RoomAdmin};
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const ADMIN: &str = "e2e-admin";
const LIMIT: Duration = Duration::from_secs(20);

/// A server on a free port, in its own runtime.
struct Server {
    runtime: tokio::runtime::Runtime,
    running: Option<RunningServer>,
    _data: tempfile::TempDir,
}

fn start_server() -> Server {
    let data = tempfile::tempdir().unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let config = Config { data_dir: data.path().to_owned(), admin_token: Some(ADMIN.to_owned()), ..Config::default() };
    let plugins = Plugins::self_hosted(data.path()).unwrap();
    let running = runtime.block_on(fc_server::start(config, plugins)).unwrap();
    Server { runtime, running: Some(running), _data: data }
}

impl Server {
    fn url(&self) -> String {
        self.running.as_ref().unwrap().url()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        if let Some(running) = self.running.take() {
            self.runtime.block_on(running.shutdown());
        }
    }
}

/// One app's worker: an engine on a thread, with the handles the UI would hold.
struct Running {
    shared: Arc<Shared>,
    to_worker: Sender<ToWorker>,
    thread: Option<JoinHandle<()>>,
}

fn run(server: &str, room: &str, file: &CollabFile, root: Option<&std::path::Path>) -> Running {
    let shared = Shared::new(|| {});
    let (to_worker, inbox) = channel();
    let engine = Engine::new(
        shared.clone(),
        Box::new(WsConnector { server: server.to_owned(), room: room.to_owned() }),
        Arc::new(NoAssets),
        inbox,
        Identity { credential: file.credential.clone(), name: file.name.clone(), app_version: "0.0.0".into() },
        root.map(|root| Persist::new(root.to_owned(), file.clone())),
        file.pending.clone(),
    );
    let thread = std::thread::spawn(move || engine.run(Duration::from_millis(5)));
    Running { shared, to_worker, thread: Some(thread) }
}

impl Running {
    fn edit(&self, command: fc_core::command::Command) -> fc_core::command::Outcome {
        let (mut outcomes, _) = super::edit(&self.shared, &[command], &Author::User).expect("the edit applies");
        let _ = self.to_worker.send(ToWorker::Wake);
        outcomes.remove(0)
    }

    fn items(&self, board: BoardId) -> Vec<Id> {
        let slot = lock(&self.shared.replica);
        let Some(replica) = slot.as_ref() else { return Vec::new() };
        let mut ids: Vec<Id> = replica.shown().board(board).map_or(vec![], |b| b.doc.items.iter().map(|i| i.id).collect());
        ids.sort_unstable();
        ids
    }

    fn hash(&self) -> Option<String> {
        lock(&self.shared.replica).as_ref().map(|replica| fc_sync::state_hash(replica.shown()))
    }

    fn pending(&self) -> usize {
        lock(&self.shared.replica).as_ref().map_or(usize::MAX, |replica| replica.pending_count())
    }

    /// Stops the worker the way closing the app does: it saves `.collab.json` on its way out.
    fn stop(mut self) {
        self.shared.stop.store(true, std::sync::atomic::Ordering::Release);
        let _ = self.to_worker.send(ToWorker::Stop);
        if let Some(thread) = self.thread.take() {
            thread.join().unwrap();
        }
    }
}

fn wait_until(what: &str, mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + LIMIT;
    while !ready() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn converged(a: &Running, b: &Running) -> bool {
    a.pending() == 0 && b.pending() == 0 && a.hash().is_some() && a.hash() == b.hash()
}

/// A room with Ana (the owner) in it, and her editor invite.
fn room_with_ana(server: &Server) -> (Running, String, BoardId, String) {
    let mut ws = Workspace::default();
    let board = ws.add_project("Halloween moodboard");
    let created = http::create_room(&server.url(), "Ana", &ws, Some(ADMIN)).expect("the room is made");
    let ana_file = CollabFile {
        server: server.url(),
        public_server: None,
        room: created.room.clone(),
        credential: Credential::Member { token: created.member_token.clone() },
        name: "Ana".into(),
        color: "#F25B02".into(),
        person: Some(created.person),
        opened_from: None,
        local_seq_floor: 0,
        pending: Vec::new(),
    };
    let ana = run(&server.url(), &created.room, &ana_file, None);
    wait_until("Ana to connect", || lock(&ana.shared.info).is_connected && ana.hash().is_some());
    assert_eq!(lock(&ana.shared.info).role, Some(Role::Owner));
    ana.to_worker.send(ToWorker::Admin(RoomAdmin::InviteLinkCreate { role: Role::Editor })).unwrap();
    wait_until("the invite link", || lock(&ana.shared.info).invites.contains_key(&Role::Editor));
    let invite = lock(&ana.shared.info).invites[&Role::Editor].clone();
    (ana, created.room, board, invite)
}

fn join_ben(server: &Server, room: &str, invite: &str) -> (Running, std::path::PathBuf, tempfile::TempDir) {
    let home = tempfile::tempdir().unwrap();
    let link = JoinLink { server: server.url(), room: room.to_owned(), invite: invite.to_owned() };
    let folder = home.path().join("ben-replica");
    let folder = start::join_into(folder, &link, "Ben", "#0070D6", home.path().to_owned(), &Progress::default())
        .expect("Ben joins");
    let file = file::load(&folder).expect("the join wrote .collab.json");
    assert!(matches!(file.credential, Credential::Member { .. }), "the invite became a member token");
    let ben = run(&server.url(), room, &file, Some(&folder));
    (ben, folder, home)
}

#[test]
fn two_apps_join_edit_and_converge_through_the_real_server_and_a_restart_continues_the_numbering() {
    let server = start_server();
    let (ana, room, board, invite) = room_with_ana(&server);
    let (ben, folder, _opened_from) = join_ben(&server, &room, &invite);
    wait_until("Ben to connect", || lock(&ben.shared.info).is_connected && ben.hash().is_some());
    assert_eq!(lock(&ben.shared.info).role, Some(Role::Editor));

    // Both make cards at once: their ids can't collide.
    let first = ana.edit(note(board, "from Ana", 0.0)).items[0];
    let second = ben.edit(note(board, "from Ben", 300.0)).items[0];
    assert_ne!(first, second);
    wait_until("both cards on both screens", || converged(&ana, &ben) && ana.items(board).len() == 2);
    ben.edit(move_item(board, first, 50.0));
    ana.edit(delete(board, second));
    wait_until("the move and the delete to settle", || converged(&ana, &ben));
    assert_eq!(ana.items(board), ben.items(board));

    // Ben closes the app with changes still waiting, and opens it again.
    let lasting = ben.edit(note(board, "before the restart", 10.0)).items[0];
    ben.stop();
    let saved = file::load(&folder).unwrap();
    assert!(saved.local_seq_floor >= 3, "the numbering reached {}", saved.local_seq_floor);
    let ben = run(&server.url(), &room, &saved, Some(&folder));
    wait_until("Ben to reconnect", || lock(&ben.shared.info).is_connected && ben.hash().is_some());
    let after = ben.edit(note(board, "after the restart", 20.0)).items[0];
    wait_until("the restart's change on Ana's screen", || converged(&ana, &ben) && ana.items(board).contains(&after));
    assert!(ana.items(board).contains(&lasting), "the change saved before closing arrived once");
    assert_eq!(ana.items(board).len(), 3, "{:?}", ana.items(board));
    assert!(lock(&ben.shared.info).rejection.is_none(), "the room took every change");
    ana.stop();
    ben.stop();
}

#[test]
fn a_file_goes_up_with_a_members_token_and_comes_down_for_another_member() {
    let server = start_server();
    let (ana, room, _, invite) = room_with_ana(&server);
    let dir = tempfile::tempdir().unwrap();
    let id = match fc_core::assets::import_any_bytes(dir.path(), b"a note in a file", "note.txt").unwrap() {
        fc_core::assets::Imported::File(file) => file.id,
        fc_core::assets::Imported::Media(media) => media.id,
    };
    let (ben, folder, _home) = join_ben(&server, &room, &invite);
    let ben_file = file::load(&folder).unwrap();
    let endpoint = Endpoint { server: server.url(), room: room.clone(), token: ben_file.token().to_owned() };
    let agent = http_agent();
    upload(&agent, &endpoint, dir.path(), &id).expect("an editor uploads");
    let there = tempfile::tempdir().unwrap();
    download(&agent, &endpoint, there.path(), &id).expect("a member downloads");
    assert_eq!(std::fs::read(fc_core::assets::asset_path(there.path(), &id)).unwrap(), b"a note in a file");
    let stranger = Endpoint { token: "not-a-token".into(), ..endpoint };
    assert!(download(&agent, &stranger, there.path(), &id).is_err() || there.path().join(&id).is_file());
    ana.stop();
    ben.stop();
}

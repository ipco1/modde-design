//! The engine against a room in memory: several apps' worth of replicas converge through the real protocol
//! messages, with no network. The "server" here is `fc_sync::room::Room` behind the [`Conn`] trait, the way
//! `fc-server` puts it behind a WebSocket.

use super::assets::NoAssets;
use super::engine::{Conn, Connector, Engine, Identity, Persist, ToWorker};
use super::file::{self, CollabFile};
use super::shared::{Shared, lock};
use fc_core::access::Role;
use fc_core::command::Command;
use fc_core::ids::PersonId;
use fc_core::model::Id;
use fc_core::workspace::{BoardId, Workspace};
use fc_core::Author;
use fc_sync::ReplicaId;
use fc_sync::protocol::{
    Capabilities, ClientMessage, Credential, MemberInfo, ServerMessage, Welcome, WelcomeStart,
};
use fc_sync::room::{Room, Sender as RoomSender};
use serde_json::json;
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const NOW_MS: u64 = 1_800_000_000_000;

pub(super) fn command(value: serde_json::Value) -> Command {
    serde_json::from_value(value).expect("test command parses")
}

pub(super) fn note(board: BoardId, text: &str, x: f32) -> Command {
    let kind = json!({"Note": {"text": text}});
    command(json!({"type": "item_create", "board": board, "kind": kind, "pos": {"x": x, "y": 0.0}}))
}

pub(super) fn move_item(board: BoardId, item: Id, x: f32) -> Command {
    command(json!({"type": "items_move", "board": board, "moves": [{"item": item, "pos": {"x": x, "y": 40.0}}]}))
}

pub(super) fn delete(board: BoardId, item: Id) -> Command {
    command(json!({"type": "items_delete", "board": board, "items": [item]}))
}

// ------------------------------------------------------------------ a server in memory

struct Member {
    replica: ReplicaId,
    person: PersonId,
    role: Role,
    /// The connection that is open now.
    live: Option<Sender<ServerMessage>>,
}

struct Server {
    room: Room,
    /// Member tokens and invite tokens (an invite makes a member).
    members: HashMap<String, Member>,
    invites: HashMap<String, Role>,
    joined: u32,
}

type Net = Arc<Mutex<Server>>;

fn server() -> (Net, BoardId) {
    let mut ws = Workspace::default();
    let board = ws.add_project("Halloween moodboard");
    let mut server = Server { room: Room::new(ws).unwrap(), members: HashMap::new(), invites: HashMap::new(), joined: 0 };
    server.add_member("owner-token", "Owner", Role::Owner);
    server.invites.insert("invite-editor".into(), Role::Editor);
    (Arc::new(Mutex::new(server)), board)
}

impl Server {
    fn add_member(&mut self, token: &str, name: &str, role: Role) {
        let replica = self.room.add_replica().unwrap();
        let (op, person) = self.room.add_person(name, NOW_MS).unwrap();
        self.broadcast(ServerMessage::Op(op));
        self.members.insert(token.to_owned(), Member { replica, person, role, live: None });
    }

    fn broadcast(&mut self, message: ServerMessage) {
        for member in self.members.values_mut() {
            if let Some(live) = &member.live
                && live.send(message.clone()).is_err()
            {
                member.live = None;
            }
        }
    }

    /// The token and the answer to a hello.
    fn hello(&mut self, credential: Credential, since: Option<u64>, tx: Sender<ServerMessage>, name: &str) -> Result<String, String> {
        let (token, issued) = match credential {
            Credential::Member { token } => (token, None),
            Credential::Invite { token } => {
                let role = *self.invites.get(&token).ok_or("bad invite")?;
                self.joined += 1;
                let member_token = format!("member-{}", self.joined);
                self.add_member(&member_token, name, role);
                (member_token.clone(), Some(member_token))
            }
            Credential::Session { .. } => return Err("no sessions".into()),
        };
        let member = self.members.get_mut(&token).ok_or("unknown member")?;
        member.live = Some(tx.clone());
        let (replica, person, role) = (member.replica, member.person, member.role);
        self.room.replica_connected(replica);
        let start = match since.and_then(|since| self.room.ops_since(since)) {
            Some(ops) => WelcomeStart::Ops { ops },
            None => WelcomeStart::Snapshot {
                workspace: Box::new(self.room.workspace().clone()),
                cursors: self.room.cursors().clone(),
            },
        };
        let members = self
            .members
            .values()
            .map(|member| MemberInfo { person: member.person, name: "x".into(), role: member.role, is_online: member.live.is_some() })
            .collect();
        let welcome = Welcome {
            replica,
            person,
            role,
            seq: self.room.seq(),
            member_token: issued,
            members,
            capabilities: Capabilities::self_hosted(),
            start,
            applied_local_seq: self.room.applied_local_seq(replica),
        };
        let _ = tx.send(ServerMessage::Welcome(Box::new(welcome)));
        Ok(token)
    }

    fn submit(&mut self, token: &str, submit: fc_sync::protocol::Submit) {
        let member = &self.members[token];
        let sender = RoomSender { replica: member.replica, person: member.person, role: member.role };
        let reply = member.live.clone();
        match self.room.submit(&sender, submit, NOW_MS) {
            Ok(op) => self.broadcast(ServerMessage::Op(op)),
            Err(reject) => {
                if let Some(reply) = reply {
                    let _ = reply.send(ServerMessage::Reject(reject));
                }
            }
        }
    }

    fn drop_connection(&mut self, token: &str) {
        if let Some(member) = self.members.get_mut(token) {
            member.live = None;
        }
    }
}

struct FakeConn {
    net: Net,
    token: Option<String>,
    inbox: Receiver<ServerMessage>,
    /// Given to the server at hello (kept here it would keep the channel open after the server drops it).
    tx: Option<Sender<ServerMessage>>,
}

impl Conn for FakeConn {
    fn send(&mut self, message: &ClientMessage) -> Result<(), String> {
        let mut server = self.net.lock().unwrap();
        match (message, &self.token) {
            (ClientMessage::Hello(hello), None) => {
                let tx = self.tx.take().ok_or("hello twice")?;
                let token = server.hello(hello.credential.clone(), hello.since_seq, tx, hello.name.as_deref().unwrap_or("guest"))?;
                self.token = Some(token);
            }
            (ClientMessage::Submit(submit), Some(token)) => server.submit(token, submit.clone()),
            (ClientMessage::Resync { acknowledged }, Some(token)) => {
                let replica = server.members[token].replica;
                server.room.resync(replica, *acknowledged);
            }
            _ => {}
        }
        Ok(())
    }

    fn recv(&mut self, wait: Duration) -> Result<Option<ServerMessage>, String> {
        match self.inbox.recv_timeout(wait) {
            Ok(message) => Ok(Some(message)),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Ok(None),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => Err("closed".into()),
        }
    }
}

struct FakeConnector {
    net: Net,
}

impl Connector for FakeConnector {
    fn connect(&mut self) -> Result<Box<dyn Conn>, String> {
        let (tx, inbox) = channel();
        Ok(Box::new(FakeConn { net: self.net.clone(), token: None, inbox, tx: Some(tx) }))
    }
}

// ------------------------------------------------------------------ apps

struct App {
    engine: Engine,
    shared: Arc<Shared>,
    to_worker: Sender<ToWorker>,
}

fn app(net: &Net, credential: Credential, persist: Option<Persist>, restored: Vec<fc_sync::protocol::Submit>) -> App {
    let shared = Shared::new(|| {});
    let (to_worker, inbox) = channel();
    let identity = Identity { credential, name: "Test".into(), app_version: "0.0.0".into() };
    let engine = Engine::new(
        shared.clone(),
        Box::new(FakeConnector { net: net.clone() }),
        Arc::new(NoAssets),
        inbox,
        identity,
        persist,
        restored,
    );
    App { engine, shared, to_worker }
}

impl App {
    fn edit(&self, command: Command) -> Result<Vec<fc_core::command::Outcome>, fc_core::command::CommandError> {
        let result = super::edit(&self.shared, &[command], &Author::User).map(|(outcomes, _)| outcomes);
        let _ = self.to_worker.send(ToWorker::Wake);
        result
    }

    fn items(&self, board: BoardId) -> Vec<Id> {
        let slot = lock(&self.shared.replica);
        let ws = slot.as_ref().expect("connected").shown();
        let mut ids: Vec<Id> = ws.board(board).unwrap().doc.items.iter().map(|item| item.id).collect();
        ids.sort_unstable();
        ids
    }

    fn pending(&self) -> usize {
        lock(&self.shared.replica).as_ref().map_or(0, |replica| replica.pending_count())
    }
}

/// Runs every app a few rounds, so what one sent reaches the others and comes back.
fn pump(apps: &mut [&mut App]) {
    for _ in 0..12 {
        for app in apps.iter_mut() {
            app.engine.step(Duration::ZERO);
        }
    }
}

fn hash_of_shown(app: &App) -> String {
    fc_sync::state_hash(lock(&app.shared.replica).as_ref().unwrap().shown())
}

// ------------------------------------------------------------------ tests

#[test]
fn two_apps_edit_one_room_at_the_same_time_and_end_with_the_same_workspace() {
    let (net, board) = server();
    let mut ana = app(&net, Credential::Member { token: "owner-token".into() }, None, vec![]);
    let mut ben = app(&net, Credential::Invite { token: "invite-editor".into() }, None, vec![]);
    pump(&mut [&mut ana, &mut ben]);
    // Both make a card before either hears of the other's: their ids can't collide.
    let first = ana.edit(note(board, "from Ana", 0.0)).unwrap()[0].items[0];
    let second = ben.edit(note(board, "from Ben", 200.0)).unwrap()[0].items[0];
    assert_ne!(first, second);
    pump(&mut [&mut ana, &mut ben]);
    ben.edit(move_item(board, first, 300.0)).unwrap();
    ana.edit(move_item(board, second, -50.0)).unwrap();
    pump(&mut [&mut ana, &mut ben]);
    assert_eq!(ana.items(board), ben.items(board));
    assert_eq!(ana.items(board).len(), 2);
    assert_eq!(hash_of_shown(&ana), hash_of_shown(&ben));
    assert_eq!(hash_of_shown(&ana), fc_sync::state_hash(net.lock().unwrap().room.workspace()));
    assert_eq!((ana.pending(), ben.pending()), (0, 0));
}

#[test]
fn a_change_made_offline_goes_out_when_the_connection_comes_back() {
    let (net, board) = server();
    let mut ana = app(&net, Credential::Member { token: "owner-token".into() }, None, vec![]);
    let mut ben = app(&net, Credential::Invite { token: "invite-editor".into() }, None, vec![]);
    pump(&mut [&mut ana, &mut ben]);
    net.lock().unwrap().drop_connection("owner-token");
    pump(&mut [&mut ana, &mut ben]);
    assert!(!lock(&ana.shared.info).is_connected, "the drop is noticed");
    ana.edit(note(board, "written offline", 0.0)).unwrap();
    assert_eq!(ana.pending(), 1);
    assert_eq!(ana.shared.status(std::time::Instant::now()), super::status::SyncStatus::Offline);
    pump(&mut [&mut ana, &mut ben]);
    assert!(ben.items(board).is_empty());
    ana.engine.retry_now();
    pump(&mut [&mut ana, &mut ben]);
    assert_eq!(ben.items(board).len(), 1, "the change reached the room and Ben");
    assert_eq!((ana.pending(), ben.pending()), (0, 0));
    assert_eq!(hash_of_shown(&ana), hash_of_shown(&ben));
}

#[test]
fn a_change_the_room_refuses_is_dropped_with_its_reason_and_the_next_one_goes_through() {
    let (net, board) = server();
    let mut ana = app(&net, Credential::Member { token: "owner-token".into() }, None, vec![]);
    let mut ben = app(&net, Credential::Invite { token: "invite-editor".into() }, None, vec![]);
    pump(&mut [&mut ana, &mut ben]);
    let card = ana.edit(note(board, "doomed", 0.0)).unwrap()[0].items[0];
    pump(&mut [&mut ana, &mut ben]);
    // Ana deletes the card while Ben, who hasn't heard, moves it.
    ana.edit(delete(board, card)).unwrap();
    ben.edit(move_item(board, card, 99.0)).unwrap();
    pump(&mut [&mut ana, &mut ben]);
    assert!(ben.items(board).is_empty(), "Ben's copy follows the room");
    assert!(lock(&ben.shared.info).rejection.is_some(), "and says his change was not kept");
    assert!(matches!(ben.shared.status(std::time::Instant::now()), super::status::SyncStatus::Rejected(_)));
    // The room accepts his next change (he told it he saw the refusal).
    ben.edit(note(board, "after", 10.0)).unwrap();
    pump(&mut [&mut ana, &mut ben]);
    assert_eq!(ana.items(board).len(), 1);
    assert_eq!(hash_of_shown(&ana), hash_of_shown(&ben));
}

#[test]
fn a_viewer_cannot_edit_and_is_told_without_asking_the_server() {
    let (net, board) = server();
    net.lock().unwrap().invites.insert("invite-viewer".into(), Role::Viewer);
    let mut vera = app(&net, Credential::Invite { token: "invite-viewer".into() }, None, vec![]);
    pump(&mut [&mut vera]);
    let error = vera.edit(note(board, "nope", 0.0)).unwrap_err();
    assert!(error.0.contains("viewer"), "{}", error.0);
    assert_eq!(vera.pending(), 0);
}

fn saved_file(token: &str) -> CollabFile {
    CollabFile {
        server: "http://127.0.0.1:1".into(),
        public_server: None,
        room: "room".into(),
        credential: Credential::Member { token: token.into() },
        name: "Test".into(),
        color: "#F25B02".into(),
        person: None,
        opened_from: None,
        local_seq_floor: 0,
        pending: Vec::new(),
    }
}

#[test]
fn a_reopened_replica_numbers_its_changes_past_the_old_ones_and_the_room_takes_them() {
    let (net, board) = server();
    let dir = tempfile::tempdir().unwrap();
    let mut ana = app(&net, Credential::Member { token: "owner-token".into() }, Some(Persist::new(dir.path().to_owned(), saved_file("owner-token"))), vec![]);
    let mut ben = app(&net, Credential::Invite { token: "invite-editor".into() }, None, vec![]);
    pump(&mut [&mut ana, &mut ben]);
    for x in 0..3 {
        ana.edit(note(board, "before", x as f32 * 100.0)).unwrap();
        pump(&mut [&mut ana, &mut ben]);
    }
    assert_eq!(ben.items(board).len(), 3);
    ana.engine.save_now();
    let saved = file::load(dir.path()).expect("the replica file was written");
    assert!(saved.local_seq_floor >= 3, "the file keeps how far the numbering got: {}", saved.local_seq_floor);
    // The app closes and opens again on the same folder: a new replica from the file.
    drop(ana);
    net.lock().unwrap().drop_connection("owner-token");
    let mut again = app(
        &net,
        saved.credential.clone(),
        Some(Persist::new(dir.path().to_owned(), saved.clone())),
        saved.pending.clone(),
    );
    pump(&mut [&mut again, &mut ben]);
    let created = again.edit(note(board, "after the restart", 900.0)).unwrap()[0].items[0];
    let local_seq = lock(&again.shared.replica).as_ref().unwrap().pending().next().unwrap().submit.local_seq;
    assert!(local_seq > 3, "the new change is number {local_seq}, not a repeat of an old one");
    pump(&mut [&mut again, &mut ben]);
    assert!(ben.items(board).contains(&created), "the room applied it instead of ignoring it as a repeat");
    assert_eq!(ben.items(board).len(), 4);
    assert!(lock(&again.shared.info).rejection.is_none());
    assert_eq!(hash_of_shown(&again), hash_of_shown(&ben));
}

#[test]
fn changes_waiting_for_the_server_survive_closing_the_app() {
    let (net, board) = server();
    let dir = tempfile::tempdir().unwrap();
    let mut ana = app(&net, Credential::Member { token: "owner-token".into() }, Some(Persist::new(dir.path().to_owned(), saved_file("owner-token"))), vec![]);
    let mut ben = app(&net, Credential::Invite { token: "invite-editor".into() }, None, vec![]);
    pump(&mut [&mut ana, &mut ben]);
    net.lock().unwrap().drop_connection("owner-token");
    pump(&mut [&mut ana, &mut ben]);
    ana.edit(note(board, "kept offline", 0.0)).unwrap();
    ana.engine.save_now();
    drop(ana);
    let saved = file::load(dir.path()).unwrap();
    assert_eq!(saved.pending.len(), 1);
    let mut again = app(&net, saved.credential.clone(), Some(Persist::new(dir.path().to_owned(), saved.clone())), saved.pending.clone());
    pump(&mut [&mut again, &mut ben]);
    assert_eq!(ben.items(board).len(), 1, "the saved change reached the room, once");
    assert_eq!(again.pending(), 0);
    assert_eq!(hash_of_shown(&again), hash_of_shown(&ben));
}

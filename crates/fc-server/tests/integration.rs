//! The server end to end: it runs in this process on a free port, and the tests talk to it over real sockets with
//! real `fc_sync` replicas, the way the app will.

use fc_core::access::Role;
use fc_core::command::Command;
use fc_core::ids::PersonId;
use fc_core::model::Id;
use fc_core::workspace::{BoardId, Workspace};
use fc_server::store::{FolderStore, LoadedRoom, MemberRecord, RoomState, RoomStore};
use fc_server::{Config, Plugins, RunningServer};
use fc_sync::protocol::{
    self, Bye, ByeReason, ClientMessage, CreateRoom, CreatedRoom, Credential, EARLIER_REFUSED, Hello, MemberInfo,
    PROTOCOL_VERSION, Presence, Reject, RoomAdmin, ServerInfo, ServerMessage, WelcomeStart,
};
use fc_sync::replica::Replica;
use futures_util::{SinkExt, StreamExt};
use serde_json::json;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;

const ADMIN: &str = "test-admin-token";

// ------------------------------------------------------------------ the server and plain HTTP

async fn start_in(dir: &Path, tweak: impl FnOnce(&mut Config)) -> RunningServer {
    let mut config = Config { data_dir: dir.to_owned(), admin_token: Some(ADMIN.to_owned()), ..Config::default() };
    tweak(&mut config);
    let plugins = Plugins::self_hosted(dir).unwrap();
    fc_server::start(config, plugins).await.unwrap()
}

/// A store that writes one snapshot and then refuses more, so the final snapshot of a clean shutdown fails and the
/// room is left as a crash would leave it: a snapshot and a log after it.
struct CrashAfterOneSnapshot {
    inner: FolderStore,
    snapshots: AtomicUsize,
}

impl RoomStore for CrashAfterOneSnapshot {
    fn list(&self) -> std::io::Result<Vec<String>> {
        self.inner.list()
    }
    fn create(&self, room: &str, state: &RoomState, members: &[MemberRecord]) -> std::io::Result<()> {
        self.inner.create(room, state, members)
    }
    fn load(&self, room: &str) -> std::io::Result<Option<LoadedRoom>> {
        self.inner.load(room)
    }
    fn append(&self, room: &str, op: &fc_sync::protocol::SequencedOp) -> std::io::Result<()> {
        self.inner.append(room, op)
    }
    fn snapshot(&self, room: &str, state: &RoomState, project: &Workspace) -> std::io::Result<()> {
        if self.snapshots.fetch_add(1, Ordering::SeqCst) == 0 {
            self.inner.snapshot(room, state, project)
        } else {
            Err(std::io::Error::other("the process died"))
        }
    }
    fn save_members(&self, room: &str, members: &[MemberRecord]) -> std::io::Result<()> {
        self.inner.save_members(room, members)
    }
    fn delete(&self, room: &str) -> std::io::Result<()> {
        self.inner.delete(room)
    }
}

async fn start_crashing_in(dir: &Path) -> RunningServer {
    let mut plugins = Plugins::self_hosted(dir).unwrap();
    plugins.store = Arc::new(CrashAfterOneSnapshot { inner: FolderStore::open(dir).unwrap(), snapshots: AtomicUsize::new(0) });
    let config = Config { data_dir: dir.to_owned(), admin_token: Some(ADMIN.to_owned()), ..Config::default() };
    fc_server::start(config, plugins).await.unwrap()
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder().http_status_as_error(false).build().into()
}

/// A blocking HTTP call, run off the async threads.
async fn http<T: Send + 'static>(call: impl FnOnce(ureq::Agent) -> T + Send + 'static) -> T {
    tokio::task::spawn_blocking(move || call(agent())).await.unwrap()
}

struct Reply {
    status: u16,
    body: Vec<u8>,
}

async fn put(url: String, token: Option<&str>, bytes: Vec<u8>) -> Reply {
    let token = token.map(str::to_owned);
    http(move |agent| {
        let mut request = agent.put(&url);
        if let Some(token) = token {
            request = request.header("Authorization", format!("Bearer {token}"));
        }
        let mut response = request.send(&bytes[..]).unwrap();
        Reply { status: response.status().as_u16(), body: response.body_mut().read_to_vec().unwrap() }
    })
    .await
}

async fn get(url: String, token: Option<&str>) -> Reply {
    let token = token.map(str::to_owned);
    http(move |agent| {
        let mut request = agent.get(&url);
        if let Some(token) = token {
            request = request.header("Authorization", format!("Bearer {token}"));
        }
        let mut response = request.call().unwrap();
        Reply { status: response.status().as_u16(), body: response.body_mut().read_to_vec().unwrap() }
    })
    .await
}

fn project() -> (Workspace, BoardId) {
    let mut ws = Workspace::default();
    let board = ws.add_project("Halloween moodboard");
    (ws, board)
}

async fn create_room(server: &RunningServer) -> (CreatedRoom, BoardId) {
    let (workspace, board) = project();
    let body = serde_json::to_string(&CreateRoom { workspace, owner_name: Some("Olga".into()) }).unwrap();
    let url = format!("{}/rooms", server.url());
    let created = http(move |agent| {
        let mut response = agent.post(&url).header("Authorization", format!("Bearer {ADMIN}")).header("Content-Type", "application/json").send(body.as_bytes()).unwrap();
        assert_eq!(response.status().as_u16(), 200);
        response.body_mut().read_json::<CreatedRoom>().unwrap()
    })
    .await;
    (created, board)
}

// ------------------------------------------------------------------ a member: a socket and a replica

fn command(value: serde_json::Value) -> Command {
    serde_json::from_value(value).expect("test command parses")
}

fn note(board: BoardId, text: &str) -> Command {
    command(json!({"type": "item_create", "board": board, "kind": {"Note": {"text": text}}, "pos": {"x": 0.0, "y": 0.0}}))
}

fn move_item(board: BoardId, item: Id, x: f32) -> Command {
    command(json!({"type": "items_move", "board": board, "moves": [{"item": item, "pos": {"x": x, "y": 40.0}}]}))
}

async fn send(socket: &mut Socket, message: &ClientMessage) {
    socket.send(Message::Text(protocol::to_text(message).into())).await.unwrap();
}

/// The next message from the server, or `None` once the connection closed. A silent server fails the test.
async fn recv(socket: &mut Socket) -> Option<ServerMessage> {
    loop {
        let next = tokio::time::timeout(Duration::from_secs(10), socket.next()).await.expect("the server answered in time");
        match next? {
            Ok(Message::Text(text)) => return Some(protocol::parse(text.as_str(), usize::MAX).expect("the server sends valid messages")),
            Ok(Message::Close(_)) | Err(_) => return None,
            Ok(_) => {}
        }
    }
}

/// The first message `pick` takes, skipping the others (the member list and operations that other joins caused).
async fn recv_where<T>(socket: &mut Socket, pick: impl Fn(ServerMessage) -> Option<T>) -> T {
    loop {
        let message = recv(socket).await.expect("the connection stayed open");
        if let Some(found) = pick(message) {
            return found;
        }
    }
}

async fn connect(server: &RunningServer, room: &str) -> Socket {
    let url = format!("ws://{}/rooms/{room}/ws", server.local_addr());
    tokio_tungstenite::connect_async(url).await.unwrap().0
}

fn hello(credential: Credential, name: Option<&str>, since_seq: Option<u64>) -> ClientMessage {
    ClientMessage::Hello(Hello {
        protocol: PROTOCOL_VERSION,
        app_version: "test".into(),
        credential,
        since_seq,
        name: name.map(str::to_owned),
    })
}

struct Member {
    socket: Socket,
    replica: Replica,
    role: Role,
    member_token: Option<String>,
    members: Vec<MemberInfo>,
    hashes: Vec<(u64, String)>,
    rejects: Vec<Reject>,
    invites: Vec<(Role, String)>,
    refusals: Vec<String>,
    presences: usize,
    bye: Option<Bye>,
}

impl Member {
    /// Joins a room. `known` is a replica kept from an earlier connection of the same device.
    async fn join(server: &RunningServer, room: &str, credential: Credential, name: &str, known: Option<Replica>) -> Member {
        let mut socket = connect(server, room).await;
        let since = known.as_ref().map(Replica::seq);
        let own_token = match &credential {
            Credential::Member { token } => Some(token.clone()),
            _ => None,
        };
        send(&mut socket, &hello(credential, Some(name), since)).await;
        let Some(ServerMessage::Welcome(welcome)) = recv(&mut socket).await else { panic!("expected a welcome") };
        let welcome = *welcome;
        let mut replica = match (welcome.start, known) {
            (WelcomeStart::Snapshot { workspace, cursors }, None) => Replica::new(welcome.replica, welcome.person, welcome.seq, *workspace, cursors),
            (WelcomeStart::Snapshot { workspace, cursors }, Some(mut replica)) => {
                replica.drop_applied(welcome.applied_local_seq);
                replica.reset(welcome.seq, *workspace, cursors);
                replica
            }
            (WelcomeStart::Ops { ops }, Some(mut replica)) => {
                replica.receive(&ops).unwrap();
                replica
            }
            (WelcomeStart::Ops { .. }, None) => panic!("ops without a replica"),
        };
        assert_eq!(replica.seq(), welcome.seq);
        replica.drop_applied(welcome.applied_local_seq);
        Member {
            socket,
            replica,
            role: welcome.role,
            member_token: welcome.member_token.or(own_token),
            members: welcome.members,
            hashes: Vec::new(),
            rejects: Vec::new(),
            invites: Vec::new(),
            refusals: Vec::new(),
            presences: 0,
            bye: None,
        }
    }

    fn person(&self) -> PersonId {
        self.replica.person()
    }

    /// The member's screen changes at once and the submit goes to the server.
    async fn edit(&mut self, command: Command) -> Vec<Id> {
        let (submit, outcome) = self.replica.edit(command, None, fc_core::author::unix_ms_now()).unwrap();
        send(&mut self.socket, &ClientMessage::Submit(submit)).await;
        outcome.items
    }

    /// Many edits, never more than 100 waiting for their echo (the server closes a connection with 256).
    async fn edit_many(&mut self, commands: impl IntoIterator<Item = Command>) {
        for command in commands {
            if self.replica.pending_count() >= 100 {
                self.pump_until(|member| member.replica.pending_count() < 50).await;
            }
            self.edit(command).await;
        }
    }

    /// Reads server messages until `done` is true, like the app's worker does.
    async fn pump_until(&mut self, done: impl Fn(&Member) -> bool) {
        while !done(self) {
            let message = recv(&mut self.socket).await.unwrap_or_else(|| panic!("the connection closed (bye: {:?})", self.bye));
            self.handle(message).await;
            if self.bye.is_some() {
                return;
            }
        }
    }

    async fn handle(&mut self, message: ServerMessage) {
        match message {
            ServerMessage::Op(op) => {
                self.replica.receive(&[op]).unwrap();
            }
            ServerMessage::Reject(reject) => {
                if let Some(acknowledged) = self.replica.reject(&reject).resync {
                    send(&mut self.socket, &ClientMessage::Resync { acknowledged }).await;
                }
                self.rejects.push(reject);
            }
            ServerMessage::StateHash { seq, hash } => {
                // Operations arrive in order, so the replica is at `seq` right now: this is the server's and the
                // replica's workspace being compared, ids and counters included.
                assert_ne!(self.replica.matches_hash(seq, &hash), Some(false), "the replica differs from the room at {seq}");
                self.hashes.push((seq, hash));
            }
            ServerMessage::Members { members } => self.members = members,
            ServerMessage::Presence { .. } => self.presences += 1,
            ServerMessage::InviteLink { role, token } => self.invites.push((role, token)),
            ServerMessage::AdminRefused { message } => self.refusals.push(message),
            ServerMessage::Bye(bye) => self.bye = Some(bye),
            ServerMessage::Welcome(_) => panic!("a second welcome"),
        }
    }

    /// Everything this member sent is echoed, and the member has seen operation `seq`.
    async fn settle(&mut self, seq: u64) {
        self.pump_until(|member| member.replica.seq() >= seq && member.replica.pending_count() == 0).await;
    }

    async fn invite(&mut self, role: Role) -> String {
        let before = self.invites.len();
        send(&mut self.socket, &ClientMessage::Admin(RoomAdmin::InviteLinkCreate { role })).await;
        self.pump_until(|member| member.invites.len() > before).await;
        self.invites.last().unwrap().1.clone()
    }

    fn hash(&self) -> String {
        fc_sync::state_hash(self.replica.confirmed())
    }
}

/// The room's owner connected, and one more member joined by invite.
async fn owner_and_guest(server: &RunningServer, role: Role) -> (String, BoardId, Member, Member) {
    let (created, board) = create_room(server).await;
    let mut owner = Member::join(server, &created.room, Credential::Member { token: created.member_token.clone() }, "Olga", None).await;
    assert_eq!(owner.role, Role::Owner);
    let token = owner.invite(role).await;
    let guest = Member::join(server, &created.room, Credential::Invite { token }, "Gus", None).await;
    assert_eq!(guest.role, role);
    (created.room, board, owner, guest)
}

// ------------------------------------------------------------------ tests

#[tokio::test]
async fn the_server_says_what_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let server = start_in(dir.path(), |config| config.name = "Studio".into()).await;
    let url = format!("{}/.well-known/modde", server.url());
    let info: ServerInfo = http(move |agent| {
        let mut response = agent.get(&url).call().unwrap();
        response.body_mut().read_json().unwrap()
    })
    .await;
    assert_eq!(info.name, "Studio");
    assert_eq!(info.protocol, PROTOCOL_VERSION);
    assert!(!info.capabilities.accounts);
    let line = serde_json::to_value(server.listening()).unwrap();
    assert_eq!(line["event"], "listening");
    assert_eq!(line["url"], server.url());
    assert!(line.get("admin_token").is_none_or(serde_json::Value::is_null), "the token was given, so it is not printed");
    server.shutdown().await;
}

#[tokio::test]
async fn only_the_admin_token_creates_rooms_and_there_is_a_limit() {
    let dir = tempfile::tempdir().unwrap();
    let server = start_in(dir.path(), |config| config.max_rooms = 1).await;
    let (workspace, _) = project();
    let body = serde_json::to_string(&CreateRoom { workspace, owner_name: None }).unwrap();
    let url = format!("{}/rooms", server.url());
    let (anonymous, wrong) = {
        let (url, body) = (url.clone(), body.clone());
        http(move |agent| {
            let post = |token: Option<&str>| {
                let mut request = agent.post(&url).header("Content-Type", "application/json");
                if let Some(token) = token {
                    request = request.header("Authorization", format!("Bearer {token}"));
                }
                request.send(body.as_bytes()).unwrap().status().as_u16()
            };
            (post(None), post(Some("nope")))
        })
        .await
    };
    assert_eq!((anonymous, wrong), (401, 401));
    create_room(&server).await;
    let second = http(move |agent| {
        agent.post(&url).header("Authorization", format!("Bearer {ADMIN}")).header("Content-Type", "application/json").send(body.as_bytes()).unwrap().status().as_u16()
    })
    .await;
    assert_eq!(second, 507);
    server.shutdown().await;
}

#[tokio::test]
async fn two_members_edit_live_and_both_replicas_end_with_the_same_hash() {
    let dir = tempfile::tempdir().unwrap();
    let server = start_in(dir.path(), |_| {}).await;
    let (_, board, mut owner, mut guest) = owner_and_guest(&server, Role::Editor).await;
    owner.pump_until(|member| member.members.len() == 2).await;
    assert!(owner.members.iter().any(|member| member.name == "Gus"), "the owner is told who joined");
    guest.pump_until(|member| member.members.len() == 2).await;
    assert!(guest.members.iter().all(|member| member.is_online));
    owner.edit(note(board, "Pumpkin")).await;
    let items = guest.edit(note(board, "Bat")).await;
    guest.edit(move_item(board, items[0], 300.0)).await;
    owner.edit(note(board, "Ghost")).await;
    // The people list, Gus joining, and four edits: the room is at operation 2 + 4 + 1.
    let last = guest.replica.seq().max(owner.replica.seq()) + 4;
    owner.settle(last).await;
    guest.settle(last).await;
    assert_eq!(owner.replica.seq(), guest.replica.seq());
    assert_eq!(owner.hash(), guest.hash());
    assert_eq!(fc_sync::state_hash(owner.replica.shown()), owner.hash());
    assert_eq!(owner.replica.shown().board(board).unwrap().doc.items.len(), 3);
    server.shutdown().await;
}

#[tokio::test]
async fn the_server_sends_a_state_hash_every_500_operations_and_replicas_agree() {
    let dir = tempfile::tempdir().unwrap();
    let server = start_in(dir.path(), |_| {}).await;
    let (_, board, mut owner, mut guest) = owner_and_guest(&server, Role::Editor).await;
    owner.edit_many((0..520).map(|index| note(board, &format!("Card {index}")))).await;
    // The room's operations: the owner and the guest joining, then 520 cards.
    let target = 2 + 520;
    owner.settle(target).await;
    guest.settle(target).await;
    let (seq, hash) = guest.hashes.first().cloned().expect("a state hash arrived");
    assert_eq!(seq % protocol::HASH_EVERY_OPS, 0);
    assert_eq!(owner.hashes.first(), Some(&(seq, hash)));
    assert_eq!(owner.hash(), guest.hash());
    server.shutdown().await;
}

#[tokio::test]
async fn a_member_who_reconnects_gets_only_the_operations_it_missed() {
    let dir = tempfile::tempdir().unwrap();
    let server = start_in(dir.path(), |_| {}).await;
    let (room, board, mut owner, mut guest) = owner_and_guest(&server, Role::Editor).await;
    guest.pump_until(|member| member.members.len() == 2).await;
    let token = guest.member_token.clone().expect("a first join hands out a member token");
    let seen = guest.replica.seq();
    let known = guest.replica;
    drop(guest.socket);
    owner.edit(note(board, "One")).await;
    owner.edit(note(board, "Two")).await;
    owner.edit(note(board, "Three")).await;
    owner.settle(seen + 3).await;
    // Same person, same device: the member token and the replica it kept.
    let mut socket = connect(&server, &room).await;
    send(&mut socket, &hello(Credential::Member { token }, None, Some(known.seq()))).await;
    let Some(ServerMessage::Welcome(welcome)) = recv(&mut socket).await else { panic!("expected a welcome") };
    let WelcomeStart::Ops { ops } = welcome.start else { panic!("a short absence is answered with the missed operations") };
    assert_eq!(ops.iter().map(|op| op.seq).collect::<Vec<_>>(), vec![seen + 1, seen + 2, seen + 3]);
    assert_eq!(welcome.person, known.person());
    assert!(welcome.member_token.is_none(), "the token is handed out once");
    let mut known = known;
    known.receive(&ops).unwrap();
    assert_eq!(fc_sync::state_hash(known.confirmed()), owner.hash());
    server.shutdown().await;
}

#[tokio::test]
async fn a_restart_keeps_every_acknowledged_operation() {
    let dir = tempfile::tempdir().unwrap();
    let server = start_crashing_in(dir.path()).await;
    let (created, board) = create_room(&server).await;
    let credential = Credential::Member { token: created.member_token.clone() };
    let mut owner = Member::join(&server, &created.room, credential.clone(), "Olga", None).await;
    // Past the snapshot (every 1 000 operations) so the restart reads a snapshot and a log.
    let total = protocol::SNAPSHOT_EVERY_OPS + 30;
    owner.edit_many((0..total).map(|index| note(board, &format!("Card {index}")))).await;
    let target = 1 + total;
    owner.settle(target).await;
    let before = owner.hash();
    drop(owner.socket);
    server.shutdown().await;

    let server = start_in(dir.path(), |_| {}).await;
    let mut owner_again = Member::join(&server, &created.room, credential, "Olga", None).await;
    assert_eq!(owner_again.replica.seq(), target, "no acknowledged operation was lost");
    assert_eq!(owner_again.hash(), before, "and the room is exactly as it was, counters included");
    // The replica ranges survive: a new edit gets a fresh id and everyone still agrees.
    let ids = owner_again.edit(note(board, "After the restart")).await;
    owner_again.settle(target + 1).await;
    assert_eq!(owner_again.replica.shown().board(board).unwrap().doc.items.len(), total as usize + 1);
    assert!(owner_again.replica.shown().board(board).unwrap().doc.item(ids[0]).is_some());
    // The room is also a plain project folder an admin can open.
    let room_dir = dir.path().join("rooms").join(&created.room);
    let project = fc_core::project::load(&room_dir).unwrap().expect("workspace.json is there");
    assert!(project.board(board).is_some());
    server.shutdown().await;
}

#[tokio::test]
async fn a_submit_sent_twice_after_a_restart_is_applied_once() {
    let dir = tempfile::tempdir().unwrap();
    let server = start_in(dir.path(), |_| {}).await;
    let (created, board) = create_room(&server).await;
    let credential = Credential::Member { token: created.member_token.clone() };
    let mut owner = Member::join(&server, &created.room, credential.clone(), "Olga", None).await;
    let (submit, _) = owner.replica.edit(note(board, "Once"), None, fc_core::author::unix_ms_now()).unwrap();
    send(&mut owner.socket, &ClientMessage::Submit(submit.clone())).await;
    owner.settle(2).await;
    drop(owner.socket);
    server.shutdown().await;
    let server = start_in(dir.path(), |_| {}).await;
    let mut socket = connect(&server, &created.room).await;
    send(&mut socket, &hello(credential, None, None)).await;
    let Some(ServerMessage::Welcome(welcome)) = recv(&mut socket).await else { panic!("expected a welcome") };
    assert_eq!(welcome.applied_local_seq, submit.local_seq, "the room remembers what it applied");
    send(&mut socket, &ClientMessage::Submit(submit)).await;
    let (second, _) = owner.replica.edit(note(board, "Twice"), None, 1).unwrap();
    send(&mut socket, &ClientMessage::Submit(second)).await;
    let op = recv_where(&mut socket, |message| match message {
        ServerMessage::Op(op) => Some(op),
        ServerMessage::Reject(reject) => panic!("a repeated submit is ignored, not refused: {reject:?}"),
        _ => None,
    })
    .await;
    assert_eq!(op.local_seq, Some(2), "the repeated submit made no operation and no refusal");
    server.shutdown().await;
}

#[tokio::test]
async fn a_viewer_cannot_edit_and_the_owner_changes_roles_and_removes_members() {
    let dir = tempfile::tempdir().unwrap();
    let server = start_in(dir.path(), |_| {}).await;
    let (room, board, mut owner, mut viewer) = owner_and_guest(&server, Role::Viewer).await;
    viewer.edit(note(board, "Not allowed")).await;
    viewer.pump_until(|member| !member.rejects.is_empty()).await;
    assert!(viewer.rejects[0].reason.contains("viewer"), "{}", viewer.rejects[0].reason);
    assert_eq!(viewer.replica.pending_count(), 0);
    assert!(viewer.replica.shown().board(board).unwrap().doc.items.is_empty());
    // A viewer can't use the owner's admin messages either.
    send(&mut viewer.socket, &ClientMessage::Admin(RoomAdmin::InviteLinkCreate { role: Role::Editor })).await;
    viewer.pump_until(|member| !member.refusals.is_empty()).await;
    // The owner promotes the viewer: the very next edit works.
    send(&mut owner.socket, &ClientMessage::Admin(RoomAdmin::MemberRoleSet { person: viewer.person(), role: Role::Editor })).await;
    viewer.pump_until(|member| member.members.iter().any(|info| info.person == member.person() && info.role == Role::Editor)).await;
    viewer.edit(note(board, "Now allowed")).await;
    let target = viewer.replica.seq() + 1;
    viewer.settle(target).await;
    owner.settle(target).await;
    // The owner can't be left without an owner, and can't remove themselves.
    let owner_person = owner.person();
    send(&mut owner.socket, &ClientMessage::Admin(RoomAdmin::MemberRoleSet { person: owner_person, role: Role::Viewer })).await;
    send(&mut owner.socket, &ClientMessage::Admin(RoomAdmin::MemberRemove { person: owner_person })).await;
    owner.pump_until(|member| member.refusals.len() == 2).await;
    // Removing the guest closes their connection, and their token stops working.
    let token = viewer.member_token.clone().unwrap();
    send(&mut owner.socket, &ClientMessage::Admin(RoomAdmin::MemberRemove { person: viewer.person() })).await;
    viewer.pump_until(|member| member.bye.is_some()).await;
    assert_eq!(viewer.bye.as_ref().unwrap().reason, ByeReason::Removed);
    let mut socket = connect(&server, &room).await;
    send(&mut socket, &hello(Credential::Member { token }, None, None)).await;
    assert!(matches!(recv(&mut socket).await, Some(ServerMessage::Bye(Bye { reason: ByeReason::NotAllowed, .. }))));
    server.shutdown().await;
}

#[tokio::test]
async fn a_refused_submit_refuses_the_ones_after_it_until_the_replica_acknowledges() {
    let dir = tempfile::tempdir().unwrap();
    let server = start_in(dir.path(), |_| {}).await;
    let (_, board, mut owner, _guest) = owner_and_guest(&server, Role::Editor).await;
    let missing = command(json!({"type": "item_update", "board": board, "item": 999_999, "text": "nothing here"}));
    let raw = |local_seq: u64, command: Command| ClientMessage::Submit(protocol::Submit { local_seq, command, agent: None, at_ms: 1 });
    // Raw submits, so the test sees exactly what the server answers (the replica would hide the refusal).
    owner.pump_until(|member| member.members.len() == 2).await;
    send(&mut owner.socket, &raw(1, missing)).await;
    send(&mut owner.socket, &raw(2, note(board, "Built on the refused one"))).await;
    let rejected = |message| if let ServerMessage::Reject(reject) = message { Some(reject) } else { None };
    let first = recv_where(&mut owner.socket, rejected).await;
    let second = recv_where(&mut owner.socket, rejected).await;
    assert_eq!((first.local_seq, second.local_seq), (1, 2));
    assert_eq!(second.reason, EARLIER_REFUSED);
    send(&mut owner.socket, &ClientMessage::Resync { acknowledged: 2 }).await;
    send(&mut owner.socket, &raw(3, note(board, "Fresh"))).await;
    let op = recv_where(&mut owner.socket, |message| if let ServerMessage::Op(op) = message { Some(op) } else { None }).await;
    assert_eq!(op.local_seq, Some(3));
    server.shutdown().await;
}

#[tokio::test]
async fn a_replica_drops_what_followed_a_refusal_so_no_wrong_card_moves() {
    let dir = tempfile::tempdir().unwrap();
    let server = start_in(dir.path(), |_| {}).await;
    let (_, board, mut owner, mut guest) = owner_and_guest(&server, Role::Editor).await;
    // The guest is a replica of its own: it makes a card, a second card, and moves the second; the first is refused
    // because the owner deleted the board it was made in. Without the barrier the second card would take the first
    // one's id and the move would hit the wrong card.
    owner.edit(command(json!({"type": "board_create", "parent": board, "name": "Sub"}))).await;
    let sub_seq = guest.replica.seq().max(owner.replica.seq()) + 1;
    owner.settle(sub_seq).await;
    guest.settle(sub_seq).await;
    let sub = *guest.replica.shown().boards.keys().max().unwrap();
    owner.edit(command(json!({"type": "board_delete", "board": sub}))).await;
    // The delete is on the room before the guest sends anything; the guest has not read it yet.
    owner.settle(sub_seq + 1).await;
    // The guest's screen still has the board, so all of this applies there.
    let in_sub = guest.edit(note(sub, "Lost")).await;
    let second = guest.edit(note(board, "Second")).await;
    guest.edit(move_item(board, second[0], 500.0)).await;
    assert_ne!(in_sub[0], second[0]);
    guest.pump_until(|member| member.rejects.len() == 3 && member.replica.seq() > sub_seq).await;
    assert_eq!(guest.replica.pending_count(), 0);
    assert_eq!(guest.rejects[1].reason, EARLIER_REFUSED);
    assert_eq!(guest.hash(), owner.hash());
    assert!(owner.replica.confirmed().board(board).unwrap().doc.items.iter().all(|item| item.transform.pos.x != 500.0), "nothing the refused submit's followers would have done reached the room");
    // After the resync the guest edits again, and its new card has the id the room expects.
    let again = guest.edit(note(board, "Again")).await;
    guest.settle(sub_seq + 2).await;
    owner.settle(sub_seq + 2).await;
    assert_eq!(guest.hash(), owner.hash());
    assert!(owner.replica.confirmed().board(board).unwrap().doc.item(again[0]).is_some());
    server.shutdown().await;
}

#[tokio::test]
async fn files_travel_by_hash_and_only_to_and_from_members() {
    let dir = tempfile::tempdir().unwrap();
    let server = start_in(dir.path(), |config| config.capabilities.max_asset_bytes = 1_000).await;
    let (room, _, owner, viewer) = owner_and_guest(&server, Role::Viewer).await;
    let (owner_token, viewer_token) = (owner.member_token.clone().unwrap(), viewer.member_token.clone().unwrap());
    let bytes = b"not really a png, but its name is its hash".to_vec();
    let hash = blake3::hash(&bytes).to_hex().to_string();
    let id = format!("{}.png", &hash[..32]);
    let url = format!("{}/rooms/{room}/assets/{id}", server.url());

    assert_eq!(put(url.clone(), None, bytes.clone()).await.status, 401, "no token, no upload");
    assert_eq!(put(url.clone(), Some("not-a-token"), bytes.clone()).await.status, 401);
    assert_eq!(put(url.clone(), Some(&viewer_token), bytes.clone()).await.status, 403, "a viewer only reads");
    let wrong = format!("{}/rooms/{room}/assets/{}.png", server.url(), "0".repeat(32));
    assert_eq!(put(wrong.clone(), Some(&owner_token), bytes.clone()).await.status, 422, "the bytes don't hash to that name");
    assert_eq!(get(wrong, Some(&owner_token)).await.status, 404, "and nothing was kept under it");
    let not_an_id = format!("{}/rooms/{room}/assets/not-a-hash.png", server.url());
    assert_eq!(put(not_an_id, Some(&owner_token), bytes.clone()).await.status, 400);
    let too_big = vec![7_u8; 1_001];
    let big_id = format!("{}.bin", &blake3::hash(&too_big).to_hex().to_string()[..32]);
    let big_url = format!("{}/rooms/{room}/assets/{big_id}", server.url());
    assert_eq!(put(big_url, Some(&owner_token), too_big).await.status, 413, "over max_asset_bytes");

    assert_eq!(put(url.clone(), Some(&owner_token), bytes.clone()).await.status, 201);
    assert_eq!(put(url.clone(), Some(&owner_token), bytes.clone()).await.status, 200, "again is fine");
    for token in [&owner_token, &viewer_token] {
        let downloaded = get(url.clone(), Some(token)).await;
        assert_eq!((downloaded.status, downloaded.body), (200, bytes.clone()));
    }
    assert_eq!(get(url, None).await.status, 401);
    let other = format!("{}/rooms/nosuchroom/assets/{id}", server.url());
    assert_eq!(get(other, Some(&owner_token)).await.status, 404);
    assert!(dir.path().join("rooms").join(&room).join("assets").join(&id).is_file(), "it sits in the room's assets folder");
    server.shutdown().await;
}

#[tokio::test]
async fn a_room_has_a_member_limit_and_a_revoked_invite_stops_working() {
    let dir = tempfile::tempdir().unwrap();
    let server = start_in(dir.path(), |config| config.capabilities.max_members = 2).await;
    let (room, _, mut owner, _guest) = owner_and_guest(&server, Role::Editor).await;
    let token = owner.invite(Role::Editor).await;
    let mut socket = connect(&server, &room).await;
    send(&mut socket, &hello(Credential::Invite { token: token.clone() }, Some("Third"), None)).await;
    assert!(matches!(recv(&mut socket).await, Some(ServerMessage::Bye(Bye { reason: ByeReason::RoomFull, .. }))));
    send(&mut owner.socket, &ClientMessage::Admin(RoomAdmin::InviteLinkRevoke { role: Role::Editor })).await;
    // Admin messages are answered in order, so a second one tells us the first was handled.
    send(&mut owner.socket, &ClientMessage::Admin(RoomAdmin::InviteLinkCreate { role: Role::Owner })).await;
    owner.pump_until(|member| !member.refusals.is_empty()).await;
    let mut socket = connect(&server, &room).await;
    send(&mut socket, &hello(Credential::Invite { token }, Some("Late"), None)).await;
    assert!(matches!(recv(&mut socket).await, Some(ServerMessage::Bye(Bye { reason: ByeReason::NotAllowed, .. }))));
    server.shutdown().await;
}

#[tokio::test]
async fn bad_first_messages_are_closed_with_a_reason() {
    let dir = tempfile::tempdir().unwrap();
    let server = start_in(dir.path(), |_| {}).await;
    let (created, _) = create_room(&server).await;
    let member = Credential::Member { token: created.member_token.clone() };

    let mut socket = connect(&server, &created.room).await;
    let old = ClientMessage::Hello(Hello { protocol: PROTOCOL_VERSION + 1, app_version: "9".into(), credential: member.clone(), since_seq: None, name: None });
    send(&mut socket, &old).await;
    assert!(matches!(recv(&mut socket).await, Some(ServerMessage::Bye(Bye { reason: ByeReason::UpdateTheApp, .. }))));

    let mut socket = connect(&server, &created.room).await;
    send(&mut socket, &ClientMessage::Checkpoint).await;
    assert!(matches!(recv(&mut socket).await, Some(ServerMessage::Bye(Bye { reason: ByeReason::BadMessage, .. }))));

    let mut socket = connect(&server, &created.room).await;
    socket.send(Message::Text("{ not json".into())).await.unwrap();
    assert!(matches!(recv(&mut socket).await, Some(ServerMessage::Bye(Bye { reason: ByeReason::BadMessage, .. }))));

    let mut socket = connect(&server, &created.room).await;
    send(&mut socket, &hello(Credential::Member { token: "forged".into() }, None, None)).await;
    assert!(matches!(recv(&mut socket).await, Some(ServerMessage::Bye(Bye { reason: ByeReason::NotAllowed, .. }))));

    // A hello twice ends the connection; binary frames are refused.
    let mut socket = connect(&server, &created.room).await;
    send(&mut socket, &hello(member.clone(), None, None)).await;
    assert!(matches!(recv(&mut socket).await, Some(ServerMessage::Welcome(_))));
    socket.send(Message::Binary(vec![1, 2, 3].into())).await.unwrap();
    let mut closed = false;
    while let Some(message) = recv(&mut socket).await {
        closed |= matches!(message, ServerMessage::Bye(Bye { reason: ByeReason::BadMessage, .. }));
    }
    assert!(closed);

    // No such room is a plain 404 before the upgrade.
    let url = format!("ws://{}/rooms/nosuchroom/ws", server.local_addr());
    assert!(tokio_tungstenite::connect_async(url).await.is_err());
    server.shutdown().await;
}

#[tokio::test]
async fn presence_is_relayed_at_most_every_50_ms_and_a_second_window_replaces_the_first() {
    let dir = tempfile::tempdir().unwrap();
    let server = start_in(dir.path(), |_| {}).await;
    let (room, board, mut owner, mut guest) = owner_and_guest(&server, Role::Editor).await;
    guest.pump_until(|member| member.members.len() == 2).await;
    let moving = ClientMessage::Presence(Presence { board: Some(board), ..Presence::default() });
    for _ in 0..20 {
        send(&mut guest.socket, &moving).await;
    }
    // A change by someone else, then ours: the order of messages shows that everything before it was handled.
    guest.edit(note(board, "Marker")).await;
    owner.pump_until(|member| member.replica.seq() >= 3).await;
    assert!((1..20).contains(&owner.presences), "{} presence messages for 20 sent in one burst", owner.presences);
    tokio::time::sleep(Duration::from_millis(80)).await;
    let before = owner.presences;
    send(&mut guest.socket, &moving).await;
    guest.edit(note(board, "Marker 2")).await;
    owner.pump_until(|member| member.replica.seq() >= 4).await;
    assert_eq!(owner.presences, before + 1);

    // The guest opens a second window with the same token: the first one is told and closed.
    let token = guest.member_token.clone().unwrap();
    let second = Member::join(&server, &room, Credential::Member { token }, "Gus", None).await;
    guest.pump_until(|member| member.bye.is_some()).await;
    assert_eq!(guest.bye.as_ref().unwrap().reason, ByeReason::Replaced);
    assert_eq!(second.person(), guest.person());
    server.shutdown().await;
}

#[tokio::test]
async fn the_binary_prints_its_address_first_and_stops_when_its_parent_goes_away() {
    use std::io::BufRead;
    use std::process::{Command as Process, Stdio};
    let dir = tempfile::tempdir().unwrap();
    let mut child = Process::new(env!("CARGO_BIN_EXE_fc-server"))
        .args(["--exit-when-stdin-closes", "--data"])
        .arg(dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut first_line = String::new();
    std::io::BufReader::new(child.stdout.take().unwrap()).read_line(&mut first_line).unwrap();
    let line: fc_sync::protocol::Listening = serde_json::from_str(&first_line).expect("the first line is the listening object");
    assert_eq!((line.event.as_str(), line.protocol), ("listening", PROTOCOL_VERSION));
    assert!(line.url.starts_with("http://127.0.0.1:") && line.port > 0);
    assert!(line.admin_token.as_deref().is_some_and(|token| token.len() == 64), "no token was given, so one is made up and printed");
    let url = format!("{}/.well-known/modde", line.url);
    let status = http(move |agent| agent.get(&url).call().unwrap().status().as_u16()).await;
    assert_eq!(status, 200);
    drop(child.stdin.take());
    let exited = tokio::task::spawn_blocking(move || child.wait().unwrap()).await.unwrap();
    assert!(exited.success(), "the server stopped by itself: {exited:?}");
}

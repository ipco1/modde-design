//! One room, running: a task that owns the [`Room`] and every connection to it.
//!
//! All the room's work happens in this one task, one message at a time, so operations get one order and no lock is
//! needed (collab-server.md §6). Connections talk to it through [`RoomCmd`]; it talks back through each connection's
//! outgoing queue. The order inside `submit` is the durability rule: apply, write the operation to the store, and
//! only then send the echo.

use crate::auth::{Auth, Identity, NewMember};
use crate::store::{LoadedRoom, MemberRecord, RoomState, RoomStore};
use fc_core::access::Role;
use fc_core::author::unix_ms_now;
use fc_core::ids::PersonId;
use fc_sync::protocol::{
    Bye, ByeReason, Capabilities, ClientMessage, Hello, HASH_EVERY_OPS, MemberInfo, PRESENCE_INTERVAL, PROTOCOL_VERSION,
    Presence, RoomAdmin, SNAPSHOT_EVERY_OPS, SequencedOp, ServerMessage, Submit, Welcome, WelcomeStart, MAX_WELCOME_BYTES,
};
use fc_sync::room::{Room, Sender};
use std::collections::BTreeMap;
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;
use tokio::sync::{mpsc, oneshot};

/// What a connection's writer sends to the app.
pub enum Outgoing {
    /// One serialized [`ServerMessage`], shared by every connection it goes to.
    Text(Arc<str>),
    /// The last message: it is sent, then the connection closes.
    Bye(Bye),
}

pub type ConnId = u64;

/// Messages queued for one connection's writer. A connection that falls this far behind is dropped.
pub const OUTGOING_QUEUE: usize = 4_096;

pub struct Join {
    pub conn: ConnId,
    pub hello: Hello,
    pub tx: mpsc::Sender<Outgoing>,
    /// Submits this connection has sent that the room has not handled yet (capped by the connection task).
    pub queued: Arc<AtomicUsize>,
}

pub enum RoomCmd {
    /// The answer is `Ok` once the welcome is queued, or the `Bye` to send before closing.
    Join { join: Join, reply: oneshot::Sender<Result<(), Bye>> },
    Client { conn: ConnId, message: ClientMessage },
    Leave { conn: ConnId },
    /// The role a credential has in this room (for the asset endpoints).
    Authorize { credential: fc_sync::protocol::Credential, reply: oneshot::Sender<Option<Role>> },
    /// Say goodbye to everyone, save, and stop.
    Shutdown { reply: oneshot::Sender<()> },
}

/// What a room needs from the server around it.
pub struct Env {
    pub name: String,
    pub capabilities: Capabilities,
    pub max_rooms: usize,
    pub auth: Arc<dyn Auth>,
    pub store: Arc<dyn RoomStore>,
    pub assets: Arc<dyn crate::assets::AssetStore>,
}

#[derive(Clone)]
pub struct RoomHandle {
    pub tx: mpsc::Sender<RoomCmd>,
}

struct Conn {
    person: PersonId,
    tx: mpsc::Sender<Outgoing>,
    queued: Arc<AtomicUsize>,
    last_presence: Option<Instant>,
}

struct RoomTask {
    id: String,
    env: Arc<Env>,
    room: Room,
    members: Vec<MemberRecord>,
    conns: BTreeMap<ConnId, Conn>,
    ops_since_snapshot: u64,
    /// The store failed: the room in memory is ahead of the disk, so this task stops and the room is read again.
    broken: bool,
}

/// Starts the task for a room read from the store: its snapshot plus the operations logged after it.
pub fn spawn(id: String, loaded: LoadedRoom, env: Arc<Env>) -> Result<RoomHandle, String> {
    let LoadedRoom { state, ops, members } = loaded;
    let mut room = Room::restore(state.workspace, state.cursors, state.seq, state.next_replica, state.applied);
    for op in &ops {
        room.apply_logged(op)?;
    }
    room.reserve_replicas_below(members.iter().map(|member| member.replica.0 + 1).max().unwrap_or(1));
    let (tx, rx) = mpsc::channel(1_024);
    let ops_since_snapshot = ops.len() as u64;
    let task = RoomTask { id, env, room, members, conns: BTreeMap::new(), ops_since_snapshot, broken: false };
    tokio::spawn(task.run(rx));
    Ok(RoomHandle { tx })
}

pub fn state_of(room: &Room) -> RoomState {
    RoomState {
        seq: room.seq(),
        next_replica: room.next_replica(),
        cursors: room.cursors().clone(),
        applied: room.applied().clone(),
        workspace: room.workspace().clone(),
    }
}

fn bye(reason: ByeReason, message: impl Into<String>) -> Bye {
    Bye { reason, message: message.into() }
}

impl RoomTask {
    async fn run(mut self, mut rx: mpsc::Receiver<RoomCmd>) {
        while let Some(command) = rx.recv().await {
            match command {
                RoomCmd::Join { join, reply } => {
                    let answer = self.join(join).await;
                    let _ = reply.send(answer);
                }
                RoomCmd::Client { conn, message } => self.client(conn, message).await,
                RoomCmd::Leave { conn } => {
                    if self.conns.remove(&conn).is_some() {
                        self.broadcast_members();
                    }
                }
                RoomCmd::Authorize { credential, reply } => {
                    let _ = reply.send(self.role_of(&credential));
                }
                RoomCmd::Shutdown { reply } => {
                    self.stop_everyone(ByeReason::ServerStopping, "the server is stopping").await;
                    let _ = reply.send(());
                    return;
                }
            }
            if self.broken {
                eprintln!("room {}: the store failed; closing the room (it is read again on the next join)", self.id);
                self.say_bye_to_all(ByeReason::ServerStopping, "the server could not save; try again in a moment");
                return;
            }
        }
    }

    // ------------------------------------------------------------ joining

    async fn join(&mut self, join: Join) -> Result<(), Bye> {
        let hello = &join.hello;
        if hello.protocol != PROTOCOL_VERSION {
            return Err(bye(
                ByeReason::UpdateTheApp,
                format!("this server speaks protocol {PROTOCOL_VERSION} and your app speaks {}; update the app", hello.protocol),
            ));
        }
        let identity = self.env.auth.identify(&self.id, &hello.credential).map_err(|error| bye(ByeReason::NotAllowed, error.0))?;
        let (person, member_token) = match identity {
            Identity::Member { key } => match self.members.iter().find(|member| member.key == key) {
                Some(member) => (member.person, None),
                None => return Err(bye(ByeReason::NotAllowed, "you are not a member of this room (any more)")),
            },
            Identity::Invited { role } => self.admit(hello.name.as_deref(), role).await?,
        };
        let member = self.members.iter().find(|member| member.person == person).expect("member exists").clone();
        // The same member on a second connection (a reconnect the server hasn't noticed, a second window) shares one
        // replica, and two writers on one replica would reuse each other's `local_seq`: the older one goes.
        let replaced: Vec<ConnId> = self.conns.iter().filter(|(_, conn)| conn.person == person).map(|(id, _)| *id).collect();
        for conn in replaced {
            self.drop_conn(conn, Some(bye(ByeReason::Replaced, "you joined from another window")));
        }
        self.room.replica_connected(member.replica);
        let start = match hello.since_seq.filter(|_| member_token.is_none()).and_then(|since| self.room.ops_since(since)) {
            Some(ops) => WelcomeStart::Ops { ops },
            None => WelcomeStart::Snapshot {
                workspace: Box::new(self.room.workspace().clone()),
                cursors: self.room.cursors().clone(),
            },
        };
        let welcome = ServerMessage::Welcome(Box::new(Welcome {
            replica: member.replica,
            person,
            role: member.role,
            seq: self.room.seq(),
            member_token,
            members: self.member_infos(Some(person)),
            capabilities: self.env.capabilities.clone(),
            start,
            applied_local_seq: self.room.applied_local_seq(member.replica),
        }));
        let text: Arc<str> = fc_sync::protocol::to_text(&welcome).into();
        if text.len() > MAX_WELCOME_BYTES {
            return Err(bye(ByeReason::RoomFull, "this room is too big to open on this server"));
        }
        join.tx.try_send(Outgoing::Text(text)).map_err(|_| bye(ByeReason::BadMessage, "connection closed"))?;
        self.conns.insert(
            join.conn,
            Conn { person, tx: join.tx, queued: join.queued, last_presence: None },
        );
        self.broadcast_members();
        Ok(())
    }

    /// First join by invite: a new person, a new replica and a token for this device.
    async fn admit(&mut self, name: Option<&str>, role: Role) -> Result<(PersonId, Option<String>), Bye> {
        if self.members.len() >= self.env.capabilities.max_members as usize {
            return Err(bye(ByeReason::RoomFull, "this room has all the members it can have"));
        }
        let replica = self.room.add_replica().ok_or_else(|| bye(ByeReason::RoomFull, "this room has no more devices to give"))?;
        let name = name.unwrap_or("Guest");
        let (op, person) = self.room.add_person(name, unix_ms_now()).map_err(|error| bye(ByeReason::NotAllowed, error))?;
        self.commit(&op).await;
        let NewMember { key, token } = self.env.auth.new_member();
        self.members.push(MemberRecord { person, replica, name: name.to_owned(), role, key });
        self.save_members().await;
        self.broadcast(&ServerMessage::Op(op));
        Ok((person, token))
    }

    fn role_of(&self, credential: &fc_sync::protocol::Credential) -> Option<Role> {
        match self.env.auth.identify(&self.id, credential).ok()? {
            Identity::Member { key } => self.members.iter().find(|member| member.key == key).map(|member| member.role),
            Identity::Invited { .. } => None,
        }
    }

    // ------------------------------------------------------------ what members send

    async fn client(&mut self, conn: ConnId, message: ClientMessage) {
        let Some(connection) = self.conns.get(&conn) else { return };
        let person = connection.person;
        if matches!(message, ClientMessage::Submit(_)) {
            connection.queued.fetch_sub(1, Ordering::Relaxed);
        }
        match message {
            ClientMessage::Hello(_) => self.drop_conn(conn, Some(bye(ByeReason::BadMessage, "hello was already sent"))),
            ClientMessage::Submit(submit) => self.submit(conn, person, submit).await,
            // ponytail: the server keeps no transaction of its own yet (undo is per replica); a checkpoint is accepted
            // and ignored until per-person undo over the server is built.
            ClientMessage::Checkpoint => {}
            ClientMessage::Presence(presence) => self.presence(conn, person, presence),
            ClientMessage::Admin(admin) => self.admin(conn, person, admin).await,
            ClientMessage::Resync { acknowledged } => {
                if let Some(member) = self.members.iter().find(|member| member.person == person) {
                    self.room.resync(member.replica, acknowledged);
                }
            }
        }
    }

    async fn submit(&mut self, conn: ConnId, person: PersonId, submit: Submit) {
        let Some(member) = self.members.iter().find(|member| member.person == person) else { return };
        let sender = Sender { replica: member.replica, person, role: member.role };
        match self.room.submit(&sender, submit, unix_ms_now()) {
            Ok(op) => {
                self.commit(&op).await;
                if self.broken {
                    return;
                }
                let seq = op.seq;
                self.broadcast(&ServerMessage::Op(op));
                if seq % HASH_EVERY_OPS == 0 {
                    let hash = self.room.state_hash();
                    self.broadcast(&ServerMessage::StateHash { seq, hash });
                }
            }
            // The replica sent it twice (after a reconnect); the operation already went out.
            Err(reject) if reject.duplicate => {}
            Err(reject) => self.send_to(conn, &ServerMessage::Reject(reject)),
        }
    }

    fn presence(&mut self, conn: ConnId, person: PersonId, presence: Presence) {
        let Some(replica) = self.members.iter().find(|member| member.person == person).map(|member| member.replica) else {
            return;
        };
        let now = Instant::now();
        let Some(connection) = self.conns.get_mut(&conn) else { return };
        if connection.last_presence.is_some_and(|last| now.duration_since(last) < PRESENCE_INTERVAL) {
            return;
        }
        connection.last_presence = Some(now);
        let text: Arc<str> = fc_sync::protocol::to_text(&ServerMessage::Presence { replica, person, presence }).into();
        let others: Vec<ConnId> = self.conns.keys().copied().filter(|id| *id != conn).collect();
        self.send_text_to(&others, &text);
    }

    async fn admin(&mut self, conn: ConnId, person: PersonId, admin: RoomAdmin) {
        let refuse = |task: &Self, message: &str| task.send_to(conn, &ServerMessage::AdminRefused { message: message.to_owned() });
        let is_owner = self.members.iter().any(|member| member.person == person && member.role.manages_members());
        if !is_owner {
            return refuse(self, "only the owner can manage members and invite links");
        }
        match admin {
            RoomAdmin::InviteLinkCreate { role } => {
                if role == Role::Owner {
                    return refuse(self, "an invite link can't make an owner; invite as editor and change the role");
                }
                match self.env.auth.invite_create(&self.id, role) {
                    Ok(token) => self.send_to(conn, &ServerMessage::InviteLink { role, token }),
                    Err(error) => refuse(self, &error.0),
                }
            }
            RoomAdmin::InviteLinkRevoke { role } => {
                if let Err(error) = self.env.auth.invite_revoke(&self.id, role) {
                    refuse(self, &error.0);
                }
            }
            RoomAdmin::MemberRoleSet { person: target, role } => {
                let owners = self.members.iter().filter(|member| member.role == Role::Owner).count();
                let Some(member) = self.members.iter_mut().find(|member| member.person == target) else {
                    return refuse(self, "that person is not a member of this room");
                };
                if member.role == Role::Owner && role != Role::Owner && owners == 1 {
                    return refuse(self, "a room needs an owner; make someone else an owner first");
                }
                member.role = role;
                self.save_members().await;
                self.broadcast_members();
            }
            RoomAdmin::MemberRemove { person: target } => {
                if target == person {
                    return refuse(self, "you can't remove yourself from the room you own");
                }
                let Some(index) = self.members.iter().position(|member| member.person == target) else {
                    return refuse(self, "that person is not a member of this room");
                };
                self.members.remove(index);
                self.save_members().await;
                let gone: Vec<ConnId> = self.conns.iter().filter(|(_, conn)| conn.person == target).map(|(id, _)| *id).collect();
                for id in gone {
                    self.drop_conn(id, Some(bye(ByeReason::Removed, "the owner removed you from this room")));
                }
                self.broadcast_members();
            }
        }
    }

    // ------------------------------------------------------------ saving

    /// Writes an operation to the store before anything about it is sent.
    async fn commit(&mut self, op: &SequencedOp) {
        let store = self.env.store.clone();
        let (id, op) = (self.id.clone(), op.clone());
        let result = tokio::task::spawn_blocking(move || store.append(&id, &op)).await;
        if !matches!(result, Ok(Ok(()))) {
            self.broken = true;
            return;
        }
        self.ops_since_snapshot += 1;
        if self.ops_since_snapshot >= SNAPSHOT_EVERY_OPS {
            self.snapshot().await;
        }
    }

    async fn snapshot(&mut self) {
        let store = self.env.store.clone();
        let (id, state, project) = (self.id.clone(), state_of(&self.room), self.room.workspace_for_disk());
        match tokio::task::spawn_blocking(move || store.snapshot(&id, &state, &project)).await {
            Ok(Ok(())) => self.ops_since_snapshot = 0,
            // The operations are still in the log, so nothing is lost; the next operation tries again.
            other => eprintln!("room {}: snapshot failed: {other:?}", self.id),
        }
    }

    async fn save_members(&mut self) {
        let store = self.env.store.clone();
        let (id, members) = (self.id.clone(), self.members.clone());
        if !matches!(tokio::task::spawn_blocking(move || store.save_members(&id, &members)).await, Ok(Ok(()))) {
            self.broken = true;
        }
    }

    // ------------------------------------------------------------ sending

    fn member_infos(&self, joining: Option<PersonId>) -> Vec<MemberInfo> {
        self.members
            .iter()
            .map(|member| MemberInfo {
                person: member.person,
                name: member.name.clone(),
                role: member.role,
                is_online: Some(member.person) == joining || self.conns.values().any(|conn| conn.person == member.person),
            })
            .collect()
    }

    fn broadcast_members(&mut self) {
        let members = self.member_infos(None);
        self.broadcast(&ServerMessage::Members { members });
    }

    fn broadcast(&mut self, message: &ServerMessage) {
        let text: Arc<str> = fc_sync::protocol::to_text(message).into();
        let everyone: Vec<ConnId> = self.conns.keys().copied().collect();
        self.send_text_to(&everyone, &text);
    }

    fn send_to(&self, conn: ConnId, message: &ServerMessage) {
        let text: Arc<str> = fc_sync::protocol::to_text(message).into();
        if let Some(connection) = self.conns.get(&conn) {
            // A full queue is handled by the next broadcast, which drops the connection.
            let _ = connection.tx.try_send(Outgoing::Text(text));
        }
    }

    /// Queues `text` for each connection; one whose queue is full or closed is dropped.
    fn send_text_to(&mut self, targets: &[ConnId], text: &Arc<str>) {
        let mut dead = Vec::new();
        for id in targets {
            if let Some(conn) = self.conns.get(id) {
                if conn.tx.try_send(Outgoing::Text(text.clone())).is_err() {
                    dead.push(*id);
                }
            }
        }
        for id in dead {
            self.drop_conn(id, None);
        }
    }

    /// Removes a connection, telling it why when it can still be told.
    fn drop_conn(&mut self, conn: ConnId, goodbye: Option<Bye>) {
        if let Some(connection) = self.conns.remove(&conn) {
            if let Some(goodbye) = goodbye {
                let _ = connection.tx.try_send(Outgoing::Bye(goodbye));
            }
        }
    }

    fn say_bye_to_all(&mut self, reason: ByeReason, message: &str) {
        for (_, connection) in std::mem::take(&mut self.conns) {
            let _ = connection.tx.try_send(Outgoing::Bye(bye(reason, message)));
        }
    }

    async fn stop_everyone(&mut self, reason: ByeReason, message: &str) {
        self.say_bye_to_all(reason, message);
        if self.ops_since_snapshot > 0 && !self.broken {
            self.snapshot().await;
        }
    }
}

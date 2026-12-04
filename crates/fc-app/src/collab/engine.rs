//! The worker's logic: connects, says hello, feeds the replica what the server sends, sends what the replica has
//! pending, and keeps going after a drop (collab-server.md §5, §6, §10).
//!
//! The engine does no network itself: it talks through [`Conn`] and [`Connector`] (`ws.rs` is the WebSocket one) and
//! asks for files through [`Assets`], so its tests run against a room in memory. [`Engine::step`] does one round of
//! work and returns; the worker thread calls it in a loop.
//!
//! - **Pending changes are the replica's.** After every welcome the engine sends the replica's pending submits,
//!   in order, once per connection (`last_sent`). A change made while offline is already in the replica, so it goes
//!   out on reconnect; if its echo was lost, the welcome's operations remove it from pending first.
//! - **A copy that drifted is fetched again.** An operation that doesn't apply, or a state hash that differs,
//!   reconnects asking for the whole room.
//! - **Reconnect with backoff** (1 s doubling to 30 s). A `bye` that says the door is closed (removed, room
//!   deleted, wrong app version) ends the worker instead.

use super::assets::{Assets, ids_in_command, ids_in_workspace};
use super::file::{self, CollabFile};
use super::shared::{Seen, Shared, lock};
use fc_core::author::unix_ms_now;
use fc_sync::protocol::{
    Bye, ByeReason, ClientMessage, Credential, Hello, MAX_QUEUED_SUBMITS, PROTOCOL_VERSION, Presence, Reject,
    RoomAdmin, SequencedOp, ServerMessage, Submit, Welcome, WelcomeStart,
};
use fc_sync::replica::{Received, Replica};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

const FIRST_BACKOFF: Duration = Duration::from_secs(1);
const MAX_BACKOFF: Duration = Duration::from_secs(30);
/// How long a connection may take to answer the hello.
const WELCOME_TIMEOUT: Duration = Duration::from_secs(20);
/// Messages one step reads before it looks at the inbox again, so a flood can't starve the UI's own messages.
const MAX_BATCH: usize = 512;
/// The replica folder's `.collab.json` is rewritten at most this often.
const PERSIST_EVERY: Duration = Duration::from_millis(400);
/// Submits sent and not yet echoed at most: the server closes a connection past [`MAX_QUEUED_SUBMITS`], so after an
/// offline spell the pending list goes out in windows of this size.
const SEND_WINDOW: usize = if MAX_QUEUED_SUBMITS < 100 { MAX_QUEUED_SUBMITS } else { 100 };

/// One open connection to a room.
pub trait Conn: Send {
    fn send(&mut self, message: &ClientMessage) -> Result<(), String>;
    /// Waits up to `wait` for a message. `Ok(None)`: nothing yet. `Err`: the connection is gone.
    fn recv(&mut self, wait: Duration) -> Result<Option<ServerMessage>, String>;
}

pub trait Connector: Send {
    fn connect(&mut self) -> Result<Box<dyn Conn>, String>;
}

/// What the UI thread tells the worker.
pub enum ToWorker {
    /// The replica has a new pending change (or just look again).
    Wake,
    Presence(Presence),
    Admin(RoomAdmin),
    /// The gesture or the agent's turn is over.
    Checkpoint,
    Stop,
}

/// Who the engine is in the room, as the replica folder's file says.
pub struct Identity {
    pub credential: Credential,
    pub name: String,
    pub app_version: String,
}

/// Keeps the replica folder's `.collab.json` up to date.
pub struct Persist {
    pub root: PathBuf,
    pub file: CollabFile,
    written: Option<Instant>,
    signature: (usize, u64, String),
}

impl Persist {
    pub fn new(root: PathBuf, file: CollabFile) -> Persist {
        Persist { root, file, written: None, signature: (usize::MAX, 0, String::new()) }
    }
}

pub struct Engine {
    shared: Arc<Shared>,
    connector: Box<dyn Connector>,
    assets: Arc<dyn Assets>,
    inbox: Receiver<ToWorker>,
    identity: Identity,
    persist: Option<Persist>,
    conn: Option<Box<dyn Conn>>,
    awaiting_welcome_since: Option<Instant>,
    /// The highest `local_seq` already sent on this connection.
    last_sent: u64,
    force_snapshot: bool,
    backoff: Duration,
    retry_at: Instant,
    /// Changes saved by an earlier run that the first snapshot gets them replayed on.
    restored: Vec<Submit>,
    /// The highest `local_seq` this replica ever used, here or in an earlier run (`.collab.json` keeps it). A
    /// replica made after a restart starts its numbering past it, because the room takes a `local_seq` it has
    /// already applied for a repeat and ignores it.
    high_water: u64,
    is_dead: bool,
}

impl Engine {
    pub fn new(
        shared: Arc<Shared>,
        connector: Box<dyn Connector>,
        assets: Arc<dyn Assets>,
        inbox: Receiver<ToWorker>,
        identity: Identity,
        persist: Option<Persist>,
        restored: Vec<Submit>,
    ) -> Engine {
        let high_water = persist.as_ref().map_or(0, |persist| persist.file.local_seq_floor);
        let mut engine = Engine {
            shared,
            connector,
            assets,
            inbox,
            identity,
            persist,
            conn: None,
            awaiting_welcome_since: None,
            last_sent: 0,
            force_snapshot: false,
            backoff: FIRST_BACKOFF,
            retry_at: Instant::now(),
            high_water,
            restored,
            is_dead: false,
        };
        engine.high_water = engine.high_water.max(engine.restored.iter().map(|submit| submit.local_seq).max().unwrap_or(0));
        engine
    }

    /// The worker thread's loop.
    pub fn run(mut self, wait: Duration) {
        while self.step(wait) {}
        self.save_now();
    }

    /// Writes the replica folder's `.collab.json` now.
    pub fn save_now(&mut self) {
        self.write_file(true);
    }

    /// Tries to connect at the next step instead of after the backoff.
    #[cfg(test)]
    pub fn retry_now(&mut self) {
        self.retry_at = Instant::now();
    }

    /// One round: the UI's messages, a connection if there is none, what is pending, what the server sent.
    /// Returns whether the worker should go on.
    pub fn step(&mut self, wait: Duration) -> bool {
        if self.shared.is_stopped() || self.is_dead {
            return false;
        }
        if !self.drain_inbox() {
            return false;
        }
        let now = Instant::now();
        if self.conn.is_none() {
            if now >= self.retry_at {
                self.connect(now);
            } else {
                std::thread::sleep(wait.min(self.retry_at - now));
            }
            self.write_file(false);
            return !self.is_dead;
        }
        if let Some(since) = self.awaiting_welcome_since
            && now.duration_since(since) > WELCOME_TIMEOUT
        {
            self.lose_connection("the server didn't answer");
        }
        if self.awaiting_welcome_since.is_none() {
            self.flush();
        }
        self.read(wait);
        self.write_file(false);
        !self.is_dead
    }

    // ------------------------------------------------------------------ inbox

    fn drain_inbox(&mut self) -> bool {
        loop {
            match self.inbox.try_recv() {
                Ok(ToWorker::Wake) => {}
                Ok(ToWorker::Presence(presence)) => self.send_if_ready(&ClientMessage::Presence(presence)),
                Ok(ToWorker::Admin(admin)) => self.send_if_ready(&ClientMessage::Admin(admin)),
                Ok(ToWorker::Checkpoint) => self.send_if_ready(&ClientMessage::Checkpoint),
                Ok(ToWorker::Stop) | Err(TryRecvError::Disconnected) => return false,
                Err(TryRecvError::Empty) => return true,
            }
        }
    }

    fn send_if_ready(&mut self, message: &ClientMessage) {
        if self.awaiting_welcome_since.is_some() {
            return;
        }
        if let Some(conn) = self.conn.as_mut()
            && let Err(error) = conn.send(message)
        {
            self.lose_connection(&error);
        }
    }

    // ------------------------------------------------------------------ connecting

    fn connect(&mut self, now: Instant) {
        let mut conn = match self.connector.connect() {
            Ok(conn) => conn,
            Err(error) => {
                eprintln!("modde: live session: {error}");
                self.back_off(now);
                return;
            }
        };
        let since_seq = if self.force_snapshot { None } else { lock(&self.shared.replica).as_ref().map(Replica::seq) };
        let hello = Hello {
            protocol: PROTOCOL_VERSION,
            app_version: self.identity.app_version.clone(),
            credential: self.identity.credential.clone(),
            since_seq,
            name: Some(self.identity.name.clone()),
        };
        if let Err(error) = conn.send(&ClientMessage::Hello(hello)) {
            eprintln!("modde: live session: {error}");
            self.back_off(now);
            return;
        }
        self.conn = Some(conn);
        self.awaiting_welcome_since = Some(now);
        self.last_sent = 0;
    }

    fn back_off(&mut self, now: Instant) {
        self.retry_at = now + self.backoff;
        self.backoff = (self.backoff * 2).min(MAX_BACKOFF);
        self.set_connected(false);
    }

    fn lose_connection(&mut self, why: &str) {
        eprintln!("modde: live session: connection lost: {why}");
        self.conn = None;
        self.awaiting_welcome_since = None;
        self.retry_at = Instant::now() + if self.force_snapshot { Duration::ZERO } else { FIRST_BACKOFF };
        self.set_connected(false);
    }

    fn set_connected(&self, is_connected: bool) {
        lock(&self.shared.info).is_connected = is_connected;
        self.shared.wake();
    }

    // ------------------------------------------------------------------ reading

    fn read(&mut self, wait: Duration) {
        let Some(conn) = self.conn.as_mut() else { return };
        let mut batch = Vec::new();
        let mut wait = wait;
        while batch.len() < MAX_BATCH {
            match conn.recv(wait) {
                Ok(Some(message)) => batch.push(message),
                Ok(None) => break,
                Err(error) => {
                    self.handle_batch(batch);
                    self.lose_connection(&error);
                    return;
                }
            }
            wait = Duration::ZERO;
        }
        self.handle_batch(batch);
    }

    /// Handles messages in order; consecutive operations go to the replica together, so it rebuilds once.
    fn handle_batch(&mut self, messages: Vec<ServerMessage>) {
        let mut ops: Vec<SequencedOp> = Vec::new();
        for message in messages {
            if self.conn.is_none() {
                return;
            }
            if let ServerMessage::Op(op) = message {
                ops.push(op);
                continue;
            }
            self.apply_ops(std::mem::take(&mut ops));
            self.handle(message);
        }
        self.apply_ops(ops);
    }

    fn handle(&mut self, message: ServerMessage) {
        match message {
            ServerMessage::Welcome(welcome) => self.on_welcome(*welcome),
            ServerMessage::Op(_) => {}
            ServerMessage::Reject(reject) => {
                let received = lock(&self.shared.replica).as_mut().map(|replica| replica.reject(&reject));
                if let Some(received) = received {
                    // The room refuses this replica's later submits until it hears it saw the refusal.
                    if let Some(acknowledged) = received.resync {
                        self.send_if_ready(&ClientMessage::Resync { acknowledged });
                    }
                    self.after_received(received);
                }
            }
            ServerMessage::AdminRefused { message } => self.shared.notify(message),
            ServerMessage::Presence { replica, person, presence } => {
                lock(&self.shared.info).presence.insert(replica, Seen { person, presence, at: Instant::now() });
                self.shared.wake();
            }
            ServerMessage::Members { members } => {
                let mut info = lock(&self.shared.info);
                if let Some(me) = info.person.and_then(|person| members.iter().find(|member| member.person == person)) {
                    info.role = Some(me.role);
                }
                info.members = members;
                drop(info);
                self.shared.wake();
            }
            ServerMessage::StateHash { seq, hash } => {
                let matches = lock(&self.shared.replica).as_ref().and_then(|replica| replica.matches_hash(seq, &hash));
                if matches == Some(false) {
                    eprintln!("modde: live session: the copy differs from the room at operation {seq}; fetching it again");
                    self.shared.notify("The shared copy drifted from the room; fetching it again");
                    self.force_snapshot = true;
                    self.lose_connection("state hash mismatch");
                }
            }
            ServerMessage::InviteLink { role, token } => {
                lock(&self.shared.info).invites.insert(role, token);
                self.shared.wake();
            }
            ServerMessage::Bye(bye) => self.on_bye(bye),
        }
    }

    fn on_bye(&mut self, bye: Bye) {
        // `Replaced`: another window of this member is connected; the older one stays closed, not fighting for it.
        let is_final = !matches!(bye.reason, ByeReason::ServerStopping | ByeReason::BadMessage);
        if is_final {
            lock(&self.shared.info).closed = Some(bye);
            self.is_dead = true;
            self.set_connected(false);
        } else {
            self.lose_connection(&bye.message);
        }
    }

    fn apply_ops(&mut self, ops: Vec<SequencedOp>) {
        if ops.is_empty() {
            return;
        }
        let wanted: BTreeSet<String> = ops.iter().flat_map(|op| ids_in_command(&op.command)).collect();
        let result = lock(&self.shared.replica).as_mut().map(|replica| replica.receive(&ops));
        match result {
            Some(Ok(received)) => self.after_received(received),
            Some(Err(error)) => {
                eprintln!("modde: live session: {}", error.0);
                self.force_snapshot = true;
                self.lose_connection(&error.0);
            }
            None => {}
        }
        self.assets.want(wanted);
    }

    fn after_received(&mut self, received: Received) {
        {
            let mut info = lock(&self.shared.info);
            for dropped in &received.dropped {
                info.rejection = Some((dropped.reason.clone(), Instant::now()));
                info.notices.push(format!("A change of yours was not kept: {}", dropped.reason));
            }
        }
        self.refresh_counts();
        if received.shown_changed || !received.dropped.is_empty() {
            self.shared.bump_revision();
        } else {
            self.shared.wake();
        }
    }

    fn refresh_counts(&self) {
        let (pending, seq) = lock(&self.shared.replica).as_ref().map_or((0, 0), |replica| (replica.pending_count(), replica.seq()));
        let mut info = lock(&self.shared.info);
        info.pending = pending;
        info.seq = seq;
        info.files_waiting = self.assets.waiting();
    }

    // ------------------------------------------------------------------ welcome

    fn on_welcome(&mut self, welcome: Welcome) {
        if self.awaiting_welcome_since.take().is_none() {
            return;
        }
        let Welcome { replica: replica_id, person, role, seq, member_token, members, capabilities, start, applied_local_seq } =
            welcome;
        let mut wanted = BTreeSet::new();
        let outcome = {
            let mut slot = lock(&self.shared.replica);
            let mut dropped = Vec::new();
            let mut failed = None;
            match (slot.as_mut(), start) {
                (Some(replica), WelcomeStart::Ops { ops }) if replica.replica() == replica_id => {
                    wanted.extend(ops.iter().flat_map(|op| ids_in_command(&op.command)));
                    match replica.receive(&ops) {
                        Ok(received) => dropped = received.dropped,
                        Err(error) => failed = Some(error.0),
                    }
                }
                (existing, WelcomeStart::Snapshot { workspace, cursors }) => {
                    wanted = ids_in_workspace(&workspace);
                    // Changes the person made that the room hasn't confirmed go on top of the new copy.
                    let carried: Vec<Submit> = existing
                        .as_ref()
                        .map(|replica| replica.pending().map(|pending| pending.submit.clone()).collect())
                        .unwrap_or_default();
                    let mut fresh = Replica::new(replica_id, person, seq, *workspace, cursors);
                    // Numbering continues past what the room applied and past what this device ever used.
                    let floor = applied_local_seq.max(self.high_water);
                    fresh.drop_applied(floor);
                    let mut replayed = std::mem::take(&mut self.restored);
                    replayed.extend(carried);
                    // What the room already applied is in the snapshot: replaying it would do it twice.
                    for submit in replayed.into_iter().filter(|submit| submit.local_seq > applied_local_seq) {
                        if let Err(error) = fresh.edit(submit.command, submit.agent, submit.at_ms) {
                            dropped.push(Reject::new(submit.local_seq, error.0));
                        }
                    }
                    *slot = Some(fresh);
                }
                _ => failed = Some("the server answered with operations for a copy this device doesn't have".to_owned()),
            }
            (dropped, failed)
        };
        if let (_, Some(error)) = &outcome {
            eprintln!("modde: live session: {error}");
            self.force_snapshot = true;
            self.lose_connection(error);
            return;
        }
        self.force_snapshot = false;
        self.backoff = FIRST_BACKOFF;
        if let Some(token) = member_token {
            self.identity.credential = Credential::Member { token: token.clone() };
            lock(&self.shared.info).member_token = Some(token);
        }
        {
            let mut info = lock(&self.shared.info);
            info.is_connected = true;
            info.role = Some(role);
            info.person = Some(person);
            info.replica_id = Some(replica_id);
            info.members = members;
            info.capabilities = Some(capabilities);
            info.closed = None;
            for dropped in &outcome.0 {
                info.rejection = Some((dropped.reason.clone(), Instant::now()));
                info.notices.push(format!("A change of yours was not kept: {}", dropped.reason));
            }
        }
        self.assets.want(wanted);
        self.refresh_counts();
        self.shared.bump_revision();
    }

    // ------------------------------------------------------------------ sending

    fn flush(&mut self) {
        let candidates: Vec<Submit> = {
            let slot = lock(&self.shared.replica);
            let Some(replica) = slot.as_ref() else { return };
            if let Some(last) = replica.pending().last() {
                self.high_water = self.high_water.max(last.submit.local_seq);
            }
            let in_flight = replica.pending().filter(|pending| pending.submit.local_seq <= self.last_sent).count();
            replica
                .pending()
                .filter(|pending| pending.submit.local_seq > self.last_sent)
                .map(|pending| pending.submit.clone())
                .take(SEND_WINDOW.saturating_sub(in_flight))
                .collect()
        };
        for submit in candidates {
            // Files first: the server refuses a change that names one it doesn't have. Later changes wait too, so
            // the order is kept.
            if !self.assets.ready_to_send(&submit.command) {
                break;
            }
            let local_seq = submit.local_seq;
            self.send_if_ready(&ClientMessage::Submit(submit));
            if self.conn.is_none() {
                return;
            }
            self.last_sent = local_seq;
        }
        self.refresh_counts();
    }

    // ------------------------------------------------------------------ the replica folder's file

    fn write_file(&mut self, force: bool) {
        let Some(persist) = self.persist.as_mut() else { return };
        let now = Instant::now();
        if !force && persist.written.is_some_and(|at| now.duration_since(at) < PERSIST_EVERY) {
            return;
        }
        let (pending, person): (Vec<Submit>, _) = {
            let slot = lock(&self.shared.replica);
            match slot.as_ref() {
                Some(replica) => (replica.pending().map(|pending| pending.submit.clone()).collect(), Some(replica.person())),
                None => (self.restored.clone(), None),
            }
        };
        self.high_water = self.high_water.max(pending.iter().map(|submit| submit.local_seq).max().unwrap_or(0));
        let signature = (
            pending.len(),
            pending.first().map_or(0, |submit| submit.local_seq),
            format!("{}:{}", token_of(&self.identity.credential), self.high_water),
        );
        if persist.signature == signature && !force {
            return;
        }
        persist.file.credential = self.identity.credential.clone();
        persist.file.pending = pending;
        persist.file.local_seq_floor = self.high_water;
        if person.is_some() {
            persist.file.person = person;
        }
        persist.written = Some(now);
        persist.signature = signature;
        if let Err(error) = file::save(&persist.root, &persist.file) {
            eprintln!("modde: could not write the replica file: {error}");
        }
    }
}

fn token_of(credential: &Credential) -> String {
    match credential {
        Credential::Invite { token } | Credential::Member { token } | Credential::Session { token } => token.clone(),
    }
}

/// The time the replica stamps its own edits with.
pub fn now_ms() -> u64 {
    unix_ms_now()
}

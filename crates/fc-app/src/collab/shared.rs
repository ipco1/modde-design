//! What the collab worker thread and the UI thread share (collab-server.md §6).
//!
//! The [`Replica`] sits behind one mutex. The UI thread edits it (so `dispatch` returns the ids of what it created
//! at once) and reads its `shown` workspace; the worker thread feeds it what the server sends. Both hold the lock
//! only for the apply itself (and, on the worker, a rebuild after someone else's change); every network wait
//! happens outside it. Everything else the UI shows (members, presence, status) is in [`Info`].

use super::status::{Facts, SyncStatus};
use fc_core::access::Role;
use fc_core::ids::PersonId;
use fc_sync::ReplicaId;
use fc_sync::protocol::{Bye, Capabilities, MemberInfo, Presence};
use fc_sync::replica::Replica;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

/// Locks `mutex`; a lock poisoned by a panicking thread is used as it is (it holds plain data).
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Someone else's last presence message and when it came.
#[derive(Clone, Debug)]
pub struct Seen {
    pub person: PersonId,
    pub presence: Presence,
    pub at: Instant,
}

#[derive(Default)]
pub struct Info {
    pub is_connected: bool,
    pub role: Option<Role>,
    pub person: Option<PersonId>,
    pub replica_id: Option<ReplicaId>,
    pub members: Vec<MemberInfo>,
    pub capabilities: Option<Capabilities>,
    /// Invite links the owner made this session: role → token.
    pub invites: BTreeMap<Role, String>,
    pub rejection: Option<(String, Instant)>,
    pub closed: Option<Bye>,
    /// Others' presence by replica.
    pub presence: BTreeMap<ReplicaId, Seen>,
    /// Texts the UI raises once as toasts (a change dropped, a resync).
    pub notices: Vec<String>,
    /// Files waiting to upload before their change can go out.
    pub files_waiting: usize,
    pub pending: usize,
    pub seq: u64,
    /// The member token the server handed out at the first join, until the worker saved it.
    pub member_token: Option<String>,
}


pub struct Shared {
    pub replica: Mutex<Option<Replica>>,
    pub info: Mutex<Info>,
    /// Bumped whenever the replica's `shown` workspace changed because of the network, so the UI copies it once.
    pub revision: AtomicU64,
    /// Bumped when a file arrived, so the media cache looks again.
    pub files_revision: AtomicU64,
    pub stop: AtomicBool,
    wake: Box<dyn Fn() + Send + Sync>,
}

impl Shared {
    /// `wake` asks the UI for a frame (egui's `request_repaint`).
    pub fn new(wake: impl Fn() + Send + Sync + 'static) -> Arc<Shared> {
        Arc::new(Shared {
            replica: Mutex::new(None),
            info: Mutex::new(Info::default()),
            revision: AtomicU64::new(0),
            files_revision: AtomicU64::new(0),
            stop: AtomicBool::new(false),
            wake: Box::new(wake),
        })
    }

    pub fn wake(&self) {
        (self.wake)();
    }

    pub fn bump_revision(&self) {
        self.revision.fetch_add(1, Ordering::Release);
        self.wake();
    }

    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::Acquire)
    }

    pub fn is_stopped(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }

    /// The status chip's state right now.
    pub fn status(&self, now: Instant) -> SyncStatus {
        let has_replica = lock(&self.replica).is_some();
        let info = lock(&self.info);
        SyncStatus::of(&Facts {
            is_connected: info.is_connected,
            has_replica,
            pending: info.pending + info.files_waiting,
            rejection: info.rejection.as_ref().map(|(reason, at)| (reason.as_str(), *at)),
            closed: info.closed.as_ref().map(|bye| bye.message.as_str()),
            now,
        })
    }

    /// Adds a notice for the UI to raise.
    pub fn notify(&self, text: impl Into<String>) {
        lock(&self.info).notices.push(text.into());
        self.wake();
    }
}

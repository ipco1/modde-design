//! The server's copy of a shared project: it checks roles, writes the author and the time, applies every Command in
//! one order and numbers it (collab-server.md §6).
//!
//! A `Room` holds no connections and reads no clock: the server passes the member and the time in, and sends the
//! [`SequencedOp`] it gets back to everyone. Members (their tokens, names, roles) live in the server too, outside the
//! room's workspace, except for each member's entry in the people list, which the room adds as its own operation so
//! every replica gets it in order.

use crate::id_space::{IdCursors, IdSpaceError, ReplicaId, apply_as};
use crate::protocol::{Reject, SequencedOp, Submit};
use fc_core::access::{self, Role};
use fc_core::author::{Author, Stamp};
use fc_core::command::Command;
use fc_core::ids::PersonId;
use fc_core::people::{PeopleCommand, PersonAdd};
use fc_core::workspace::Workspace;
use std::collections::VecDeque;

/// Operations the room keeps in memory after its last snapshot, so a replica that was away briefly gets only what
/// it missed. Older than that, it gets the whole room. 1 000 operations of 100–300 bytes are well under 1 MB.
pub const RECENT_OPS: usize = 1_000;
/// How far a member's clock may be from the server's before the server uses its own time for their change.
pub const MAX_CLOCK_SKEW_MS: u64 = 5 * 60 * 1000;

/// Who sent a submit, as the server authenticated them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sender {
    pub replica: ReplicaId,
    pub person: PersonId,
    pub role: Role,
}

pub struct Room {
    ws: Workspace,
    cursors: IdCursors,
    seq: u64,
    recent: VecDeque<SequencedOp>,
    next_replica: u32,
}

impl Room {
    /// Makes a room from a workspace that holds the shared project. Every id in it belongs to the room (replica 0).
    pub fn new(ws: Workspace) -> Result<Room, IdSpaceError> {
        let cursors = IdCursors::for_new_room(&ws)?;
        Ok(Room { ws, cursors, seq: 0, recent: VecDeque::new(), next_replica: 1 })
    }

    /// Opens a saved room: its workspace, its cursors, its last operation and the replicas it has handed out.
    pub fn restore(ws: Workspace, cursors: IdCursors, seq: u64, next_replica: u32) -> Room {
        Room { ws, cursors, seq, recent: VecDeque::new(), next_replica: next_replica.max(1) }
    }

    pub fn workspace(&self) -> &Workspace {
        &self.ws
    }

    pub fn cursors(&self) -> &IdCursors {
        &self.cursors
    }

    /// The number of the last operation.
    pub fn seq(&self) -> u64 {
        self.seq
    }

    /// The next replica number the room will hand out (saved with the room).
    pub fn next_replica(&self) -> u32 {
        self.next_replica
    }

    /// A new replica number for a device joining for the first time. `None` once the room has used all of them.
    pub fn add_replica(&mut self) -> Option<ReplicaId> {
        if self.next_replica >= crate::id_space::MAX_REPLICAS {
            return None;
        }
        let replica = ReplicaId(self.next_replica);
        self.next_replica += 1;
        Some(replica)
    }

    /// Adds a member to the people list, as the room's own operation. Returns the operation to send to everyone and
    /// the member's person id.
    pub fn add_person(&mut self, name: &str, at_ms: u64) -> Result<(SequencedOp, PersonId), String> {
        let command = Command::People(PeopleCommand::Add(PersonAdd { name: name.to_owned() }));
        // ponytail: the room has no author of its own, so its changes are stamped as the local `User`; add an
        // `Author::Room` when the activity view shows room changes (DR10.8).
        let stamp = Stamp::new(Author::User, at_ms);
        let outcome = apply_as(&mut self.ws, &mut self.cursors, ReplicaId::ROOM, &command, &stamp)
            .map_err(|error| error.0)?;
        let person = *outcome.people.first().ok_or("adding a person returned no person")?;
        let op = self.record(ReplicaId::ROOM, None, stamp, command);
        Ok((op, person))
    }

    /// Applies a member's submit: checks their role, writes who and when, applies, and numbers the result.
    pub fn submit(&mut self, sender: &Sender, submit: Submit, now_ms: u64) -> Result<SequencedOp, Reject> {
        let refuse = |reason: String| Reject { local_seq: submit.local_seq, reason };
        access::allows(sender.role, &submit.command).map_err(|refusal| refuse(refusal.0))?;
        let stamp = Stamp::new(author_of(sender.person, submit.agent.as_deref()), trusted_time(submit.at_ms, now_ms));
        apply_as(&mut self.ws, &mut self.cursors, sender.replica, &submit.command, &stamp)
            .map_err(|error| refuse(error.0))?;
        Ok(self.record(sender.replica, Some(submit.local_seq), stamp, submit.command))
    }

    /// The operations after `since`, if the room still has all of them in memory.
    pub fn ops_since(&self, since: u64) -> Option<Vec<SequencedOp>> {
        if since > self.seq {
            return None;
        }
        let missed = usize::try_from(self.seq - since).ok()?;
        if missed > self.recent.len() {
            return None;
        }
        Some(self.recent.iter().skip(self.recent.len() - missed).cloned().collect())
    }

    /// The room's state hash, to send every few hundred operations.
    pub fn state_hash(&self) -> String {
        crate::state_hash(&self.ws)
    }

    /// A copy of the workspace to save as a normal project folder: its counters sit above every id any replica made,
    /// so the folder opened in the app on its own never reuses an id.
    pub fn workspace_for_disk(&self) -> Workspace {
        let mut ws = self.ws.clone();
        crate::id_space::set_counters(&mut ws, self.cursors.above_all());
        ws
    }

    fn record(&mut self, replica: ReplicaId, local_seq: Option<u64>, stamp: Stamp, command: Command) -> SequencedOp {
        self.seq += 1;
        let op = SequencedOp { seq: self.seq, replica, local_seq, stamp, command };
        if self.recent.len() == RECENT_OPS {
            self.recent.pop_front();
        }
        self.recent.push_back(op.clone());
        op
    }
}

/// The author the room writes for a member's change: never what the member claims.
pub fn author_of(person: PersonId, agent: Option<&str>) -> Author {
    match agent {
        Some(client) => Author::MemberAgent { client: client.to_owned(), person },
        None => Author::Member { person },
    }
}

/// The member's time when it is close to the server's, else the server's.
pub fn trusted_time(claimed_ms: u64, now_ms: u64) -> u64 {
    if claimed_ms.abs_diff(now_ms) <= MAX_CLOCK_SKEW_MS { claimed_ms } else { now_ms }
}

//! The server's copy of a shared project: it checks roles, writes the author and the time, applies every Command in
//! one order and numbers it (collab-server.md §6).
//!
//! A `Room` holds no connections and reads no clock: the server passes the member and the time in, and sends the
//! [`SequencedOp`] it gets back to everyone. Members (their tokens, names, roles) live in the server too, outside the
//! room's workspace, except for each member's entry in the people list, which the room adds as its own operation so
//! every replica gets it in order.

use crate::id_space::{IdCursors, IdSpaceError, ReplicaId, apply_as};
use crate::protocol::{EARLIER_REFUSED, MAX_NAME_CHARS, Reject, SequencedOp, Submit};
use fc_core::access::{self, Role};
use fc_core::author::{Author, Stamp};
use fc_core::command::Command;
use fc_core::ids::PersonId;
use fc_core::people::{PeopleCommand, PersonAdd};
use fc_core::workspace::Workspace;
use std::collections::{BTreeMap, VecDeque};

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
    /// The highest `local_seq` of each replica the room has applied, to drop a submit sent twice (kept with the
    /// room's snapshot).
    applied: BTreeMap<ReplicaId, u64>,
    /// Replicas whose last submit was refused, and which `local_seq` it was. Until the replica acknowledges it
    /// ([`Room::resync`]) every later submit of theirs is refused: those submits were written for a room where the
    /// refused one worked, so the ids they name (made in the replica's range) may belong to something else here.
    refused: BTreeMap<ReplicaId, u64>,
}

impl Room {
    /// Makes a room from a workspace that holds the shared project. Every id in it belongs to the room (replica 0).
    pub fn new(ws: Workspace) -> Result<Room, IdSpaceError> {
        let cursors = IdCursors::for_new_room(&ws)?;
        Ok(Room {
            ws,
            cursors,
            seq: 0,
            recent: VecDeque::new(),
            next_replica: 1,
            applied: BTreeMap::new(),
            refused: BTreeMap::new(),
        })
    }

    /// Opens a saved room: its workspace, its cursors, its last operation, the replicas it has handed out and the
    /// last `local_seq` it applied of each.
    pub fn restore(
        ws: Workspace,
        cursors: IdCursors,
        seq: u64,
        next_replica: u32,
        applied: BTreeMap<ReplicaId, u64>,
    ) -> Room {
        Room {
            ws,
            cursors,
            seq,
            recent: VecDeque::new(),
            next_replica: next_replica.max(1),
            applied,
            refused: BTreeMap::new(),
        }
    }

    /// Applies an operation this room already numbered, read back from its log after a restart. Nothing is checked
    /// but the order: the operation was valid when it was made.
    pub fn apply_logged(&mut self, op: &SequencedOp) -> Result<(), String> {
        if op.seq != self.seq + 1 {
            return Err(format!("log has operation {} where {} was expected", op.seq, self.seq + 1));
        }
        apply_as(&mut self.ws, &mut self.cursors, op.replica, &op.command, &op.stamp)
            .map_err(|error| format!("logged operation {} no longer applies: {}", op.seq, error.0))?;
        self.seq = op.seq;
        self.note_applied(op);
        self.push_recent(op.clone());
        Ok(())
    }

    /// Keeps `next_replica` above a replica number the room's member list already holds (after a restart, members
    /// who joined since the last snapshot are known only from the member list).
    pub fn reserve_replicas_below(&mut self, next: u32) {
        self.next_replica = self.next_replica.max(next);
    }

    /// The last `local_seq` the room applied of each replica, to save with the snapshot.
    pub fn applied(&self) -> &BTreeMap<ReplicaId, u64> {
        &self.applied
    }

    /// The last `local_seq` of `replica` the room applied (0 if none).
    pub fn applied_local_seq(&self, replica: ReplicaId) -> u64 {
        self.applied.get(&replica).copied().unwrap_or(0)
    }

    /// A replica connected (again): whatever refusal it had pending is forgotten. A reconnecting replica sends its
    /// unanswered submits again, in order, and they meet the room as they are now.
    pub fn replica_connected(&mut self, replica: ReplicaId) {
        self.refused.remove(&replica);
    }

    /// The replica saw the refusal of its submit `acknowledged` and dropped what followed: it may submit again.
    /// An acknowledgement of an earlier submit than the refused one changes nothing.
    pub fn resync(&mut self, replica: ReplicaId, acknowledged: u64) {
        if self.refused.get(&replica).is_some_and(|&refused| acknowledged >= refused) {
            self.refused.remove(&replica);
        }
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
    ///
    /// A refused submit also refuses every later submit of that replica ([`EARLIER_REFUSED`]) until the replica
    /// answers with [`Room::resync`]; a submit the room already applied is answered with a `duplicate` [`Reject`].
    pub fn submit(&mut self, sender: &Sender, submit: Submit, now_ms: u64) -> Result<SequencedOp, Reject> {
        let local_seq = submit.local_seq;
        if local_seq != 0 && local_seq <= self.applied_local_seq(sender.replica) {
            return Err(Reject { duplicate: true, ..Reject::new(local_seq, "already applied") });
        }
        if self.refused.contains_key(&sender.replica) {
            return Err(Reject::new(local_seq, EARLIER_REFUSED));
        }
        let result = self.try_submit(sender, submit, now_ms);
        if result.is_err() {
            self.refused.insert(sender.replica, local_seq);
        }
        result
    }

    fn try_submit(&mut self, sender: &Sender, submit: Submit, now_ms: u64) -> Result<SequencedOp, Reject> {
        let refuse = |reason: String| Reject::new(submit.local_seq, reason);
        if submit.agent.as_deref().is_some_and(|agent| crate::protocol::clean_name(agent).as_deref() != Some(agent)) {
            return Err(refuse(format!("an agent's name is 1 to {MAX_NAME_CHARS} characters, with no control characters")));
        }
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
        self.note_applied(&op);
        self.push_recent(op.clone());
        op
    }

    fn note_applied(&mut self, op: &SequencedOp) {
        if let Some(local_seq) = op.local_seq {
            let applied = self.applied.entry(op.replica).or_insert(0);
            *applied = (*applied).max(local_seq);
        }
    }

    fn push_recent(&mut self, op: SequencedOp) {
        if self.recent.len() == RECENT_OPS {
            self.recent.pop_front();
        }
        self.recent.push_back(op);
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

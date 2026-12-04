//! One app's copy of a room (collab-server.md §6, "apply locally, then rebase").
//!
//! The replica keeps two workspaces:
//! - `confirmed`: the room as of the last operation the server sent;
//! - `shown`: `confirmed` plus this replica's own submits the server hasn't echoed yet (`pending`), which is what
//!   the screen shows, so the person's own edits never wait for the network.
//!
//! When an operation arrives, it goes into `confirmed`. If it is this replica's own oldest pending submit and
//! nothing from anyone else came in between, `shown` already has it and nothing else happens. Otherwise `shown` is
//! rebuilt: a copy of `confirmed` with the pending submits replayed on top (a pending submit that no longer applies
//! is dropped and reported). With nothing pending, which is the common case, the operation is applied to both
//! copies and nothing is copied.
//!
//! The replica does no I/O and reads no clock. The app's collab worker owns it, off the UI thread (code-style 6.3),
//! sends what [`Replica::edit`] returns and feeds what the server sends to [`Replica::receive`].

use crate::id_space::{IdCursors, ReplicaId, apply_as};
use crate::protocol::{Reject, SequencedOp, Submit};
use crate::room::author_of;
use fc_core::author::Stamp;
use fc_core::command::{Command, CommandError, Outcome};
use fc_core::ids::PersonId;
use fc_core::workspace::Workspace;
use std::collections::VecDeque;

/// Submits a replica keeps while the server hasn't answered, such as during a short disconnect (DR10.6.5). About an
/// hour of steady editing; past it, the replica refuses new edits instead of growing without bound.
pub const MAX_PENDING: usize = 2_000;

/// A Command this replica sent and the server hasn't echoed yet.
#[derive(Clone, Debug, PartialEq)]
pub struct Pending {
    pub submit: Submit,
}

/// What one batch of operations changed for the screen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Received {
    /// Whether `shown` changed, so the app redraws and refreshes its caches.
    pub shown_changed: bool,
    /// Pending submits that no longer applied after others' changes, and why. They were dropped.
    pub dropped: Vec<Reject>,
    /// Set after the room refused a submit: send `ClientMessage::Resync { acknowledged }` with this number before any
    /// new submit, so the room accepts this replica's submits again.
    pub resync: Option<u64>,
}

/// Why an operation from the server couldn't be applied. The copy no longer matches the room, so the app asks for
/// the room again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutOfStep(pub String);

pub struct Replica {
    replica: ReplicaId,
    person: PersonId,
    seq: u64,
    confirmed: Workspace,
    confirmed_cursors: IdCursors,
    shown: Workspace,
    shown_cursors: IdCursors,
    pending: VecDeque<Pending>,
    next_local_seq: u64,
    /// The highest refused `local_seq` this replica has acknowledged to the room.
    resynced_to: u64,
}

impl Replica {
    /// A replica of the room as of `seq`, for the member `person` on this device's `replica`.
    pub fn new(replica: ReplicaId, person: PersonId, seq: u64, ws: Workspace, cursors: IdCursors) -> Replica {
        Replica {
            replica,
            person,
            seq,
            shown: ws.clone(),
            shown_cursors: cursors.clone(),
            confirmed: ws,
            confirmed_cursors: cursors,
            pending: VecDeque::new(),
            next_local_seq: 1,
            resynced_to: 0,
        }
    }

    /// What the screen shows.
    pub fn shown(&self) -> &Workspace {
        &self.shown
    }

    /// The room as of the last operation received.
    pub fn confirmed(&self) -> &Workspace {
        &self.confirmed
    }

    pub fn seq(&self) -> u64 {
        self.seq
    }

    pub fn replica(&self) -> ReplicaId {
        self.replica
    }

    pub fn person(&self) -> PersonId {
        self.person
    }

    /// Submits waiting for the server.
    pub fn pending(&self) -> impl Iterator<Item = &Pending> {
        self.pending.iter()
    }

    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }

    /// Applies the person's (or their agent's) Command to `shown` at once and returns the submit to send. On error
    /// nothing changes and nothing is sent.
    pub fn edit(
        &mut self,
        command: Command,
        agent: Option<String>,
        at_ms: u64,
    ) -> Result<(Submit, Outcome), CommandError> {
        if self.pending.len() >= MAX_PENDING {
            return Err(CommandError(format!(
                "{MAX_PENDING} changes are waiting for the server; reconnect before editing more"
            )));
        }
        let stamp = Stamp::new(author_of(self.person, agent.as_deref()), at_ms);
        let outcome = apply_as(&mut self.shown, &mut self.shown_cursors, self.replica, &command, &stamp)?;
        let submit = Submit { local_seq: self.next_local_seq, command, agent, at_ms };
        self.next_local_seq += 1;
        self.pending.push_back(Pending { submit: submit.clone() });
        Ok((submit, outcome))
    }

    /// Takes in operations from the server, in order.
    pub fn receive(&mut self, ops: &[SequencedOp]) -> Result<Received, OutOfStep> {
        let mut received = Received::default();
        let mut needs_rebuild = false;
        for op in ops {
            if op.seq != self.seq + 1 {
                return Err(OutOfStep(format!("expected operation {}, got {}", self.seq + 1, op.seq)));
            }
            apply_as(&mut self.confirmed, &mut self.confirmed_cursors, op.replica, &op.command, &op.stamp)
                .map_err(|error| OutOfStep(format!("operation {} doesn't apply here: {}", op.seq, error.0)))?;
            self.seq = op.seq;
            if let Some(index) = self.own_pending_index(op) {
                let pending = self.pending.remove(index).expect("own_pending_index found it");
                // `shown` already has it only if it was the oldest pending one, and with the same time: the server
                // keeps the member's time unless their clock is far off.
                needs_rebuild |= index != 0 || pending.submit.at_ms != op.stamp.at_ms;
            } else if self.pending.is_empty() && !needs_rebuild {
                apply_as(&mut self.shown, &mut self.shown_cursors, op.replica, &op.command, &op.stamp)
                    .map_err(|error| OutOfStep(format!("operation {} doesn't apply on screen: {}", op.seq, error.0)))?;
                received.shown_changed = true;
            } else {
                needs_rebuild = true;
            }
        }
        if needs_rebuild {
            received.dropped = self.rebuild_shown();
            received.shown_changed = true;
        }
        Ok(received)
    }

    /// The server refused one of this replica's submits: drop it and everything submitted after it, and show the room
    /// without them. The later submits were written for a room where the refused one worked (the ids it would have
    /// created are in this replica's range, and the room never made them), so the room refuses them too. The person
    /// or agent's next edits rebuild them. Send what [`Received::resync`] says.
    ///
    /// A `duplicate` refusal means the room already has the submit: only that pending submit goes, and the operation
    /// arrives in order.
    pub fn reject(&mut self, reject: &Reject) -> Received {
        if reject.duplicate {
            self.pending.retain(|pending| pending.submit.local_seq != reject.local_seq);
            return Received::default();
        }
        // Even a refusal of a submit already dropped here must be acknowledged: the room waits for it.
        let resync = (reject.local_seq > self.resynced_to).then(|| {
            self.resynced_to = reject.local_seq;
            reject.local_seq
        });
        let before = self.pending.len();
        self.pending.retain(|pending| pending.submit.local_seq < reject.local_seq);
        if self.pending.len() == before {
            return Received { resync, ..Received::default() };
        }
        let mut dropped = self.rebuild_shown();
        dropped.insert(0, reject.clone());
        Received { shown_changed: true, dropped, resync }
    }

    /// Forgets pending submits up to `local_seq`: the room says it already applied them (`Welcome::applied_local_seq`).
    /// Call it after every welcome, before [`Replica::reset`] when the welcome brings a snapshot. It also moves this
    /// replica's next `local_seq` past `local_seq`, so a replica made new for a device that joined before (the app was
    /// restarted) never reuses a number the room has seen, which the room would ignore as a repeat.
    pub fn drop_applied(&mut self, local_seq: u64) {
        self.pending.retain(|pending| pending.submit.local_seq > local_seq);
        self.next_local_seq = self.next_local_seq.max(local_seq + 1);
    }

    /// Replaces the whole copy (a new snapshot from the server after a long absence or a hash mismatch), and replays
    /// what is still pending on top of it.
    pub fn reset(&mut self, seq: u64, ws: Workspace, cursors: IdCursors) -> Received {
        self.seq = seq;
        self.confirmed = ws;
        self.confirmed_cursors = cursors;
        let dropped = self.rebuild_shown();
        Received { shown_changed: true, dropped, resync: None }
    }

    /// Whether `hash` (the room's, after `seq`) matches this copy. Only meaningful when `seq` is this replica's.
    pub fn matches_hash(&self, seq: u64, hash: &str) -> Option<bool> {
        if seq != self.seq {
            return None;
        }
        Some(crate::state_hash(&self.confirmed) == hash)
    }

    /// Where this replica's own submit echoed by `op` sits in `pending`, if it is one.
    fn own_pending_index(&self, op: &SequencedOp) -> Option<usize> {
        if op.replica != self.replica {
            return None;
        }
        let local_seq = op.local_seq?;
        self.pending.iter().position(|pending| pending.submit.local_seq == local_seq)
    }

    /// `shown` = `confirmed` + the pending submits that still apply. Returns the ones that no longer do.
    fn rebuild_shown(&mut self) -> Vec<Reject> {
        self.shown = self.confirmed.clone();
        self.shown_cursors = self.confirmed_cursors.clone();
        let mut dropped = Vec::new();
        let replica = self.replica;
        let person = self.person;
        self.pending.retain(|pending| {
            let submit = &pending.submit;
            let stamp = Stamp::new(author_of(person, submit.agent.as_deref()), submit.at_ms);
            match apply_as(&mut self.shown, &mut self.shown_cursors, replica, &submit.command, &stamp) {
                Ok(_) => true,
                Err(error) => {
                    dropped.push(Reject::new(submit.local_seq, error.0));
                    false
                }
            }
        });
        dropped
    }
}

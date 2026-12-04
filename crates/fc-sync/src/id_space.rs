//! Ids that never collide between replicas (code-style 8.3).
//!
//! `fc_core::command::apply` takes new ids from counters: `Workspace::next_id` for boards and workspace-level ids,
//! `Document::next_id` for a board's items and links. If two replicas each create a card at the same moment, both
//! would show item 57 and one of them would later move the other's card.
//!
//! So each replica owns a range of ids: replica `R` creates ids from `R << ID_SPACE_BITS` up. Before applying a
//! Command from replica `R`, [`apply_as`] points every counter at `R`'s next free id; afterwards it keeps the highest
//! id used inside `R`'s range as `R`'s next free id. Every copy runs the same wrapper, so the ids are the same
//! everywhere. A replica's own early copy of its change gets the ids the server will give, because only its own
//! Commands move its own counter.
//!
//! Replica 0 is the room itself: the ids that existed when the room was made, and changes the server makes on its
//! own (adding a member to the people list).
//!
//! A web view reads ids as JavaScript numbers, exact up to 2^53, so the replica number has 53 - 32 = 21 bits at most;
//! [`MAX_REPLICAS`] keeps one bit spare.
//!
//! Part ids (tasks, table rows, kanban tickets) are `max + 1` inside their item (`fc_core::ids::next_part_id`), not
//! counters, so two people adding a task to the same list in the same instant still get the same task id at first;
//! the later one is renumbered by the server's order and the replica rebases.
// ponytail: part ids are not replica-ranged yet; move `next_part_id` onto these ranges before the first public release.

use fc_core::author::Stamp;
use fc_core::command::{self, Command, CommandError, Outcome};
use fc_core::workspace::Workspace;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Bits of an id that count inside one replica's range (about 4 billion ids each).
pub const ID_SPACE_BITS: u32 = 32;
/// Replicas a room can have, over its whole life. Keeps every id under 2^52.
pub const MAX_REPLICAS: u32 = 1 << 20;

/// One copy of a room, on one device: its number in the room, handed out by the server when it first joins.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct ReplicaId(pub u32);

impl ReplicaId {
    /// The room itself (ids that existed when the room was made, and the server's own changes).
    pub const ROOM: ReplicaId = ReplicaId(0);

    /// The first id of this replica's range.
    pub fn first_id(self) -> u64 {
        u64::from(self.0) << ID_SPACE_BITS
    }

    /// One past the last id of this replica's range.
    pub fn end_id(self) -> u64 {
        (u64::from(self.0) + 1) << ID_SPACE_BITS
    }

    fn owns(self, id: u64) -> bool {
        (self.first_id()..self.end_id()).contains(&id)
    }
}

impl std::fmt::Display for ReplicaId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// The next free id of every replica that has created something. Part of the room's state: the room and every
/// replica keep the same cursors, moved only by [`apply_as`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct IdCursors(BTreeMap<ReplicaId, u64>);

/// Why a workspace can't become a room.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IdSpaceError(pub String);

impl IdCursors {
    /// Cursors for a workspace that is becoming a room: everything in it belongs to replica 0, which continues from
    /// its highest counter. Refuses a workspace whose counters already left replica 0's range.
    pub fn for_new_room(ws: &Workspace) -> Result<IdCursors, IdSpaceError> {
        let highest = counters(ws).max().unwrap_or(1).max(1);
        if !ReplicaId::ROOM.owns(highest) {
            return Err(IdSpaceError(format!("this project has ids up to {highest}, too many to share live")));
        }
        Ok(IdCursors(BTreeMap::from([(ReplicaId::ROOM, highest)])))
    }

    /// The next free id of `replica` (the first id of its range if it never created anything).
    pub fn next(&self, replica: ReplicaId) -> u64 {
        self.0.get(&replica).copied().unwrap_or_else(|| replica.first_id().max(1))
    }

    /// A counter value above every id any replica has made: what a room folder saves, so that opening it in the app
    /// on its own never reuses an id.
    pub fn above_all(&self) -> u64 {
        self.0.values().copied().max().unwrap_or(1)
    }
}

/// Every id counter in the workspace: the workspace's and each board's.
fn counters(ws: &Workspace) -> impl Iterator<Item = u64> + '_ {
    std::iter::once(ws.next_id).chain(ws.boards.values().map(|board| board.doc.next_id))
}

/// Applies `cmd` as `replica` would create ids: counters start at the replica's cursor, and the cursor moves past
/// what the Command created. On error nothing changes, the cursor included (the rule of `command::apply`).
pub fn apply_as(
    ws: &mut Workspace,
    cursors: &mut IdCursors,
    replica: ReplicaId,
    cmd: &Command,
    stamp: &Stamp,
) -> Result<Outcome, CommandError> {
    let cursor = cursors.next(replica);
    let before = saved_counters(ws);
    set_counters(ws, cursor);
    let outcome = match command::apply(ws, cmd, stamp) {
        Ok(outcome) => outcome,
        Err(error) => {
            // Counters are part of the saved workspace (and of its state hash), so a refused Command leaves them
            // as they were, like everything else.
            restore_counters(ws, &before);
            return Err(error);
        }
    };
    // A new board's counter starts at 1 and a restore from the trash raises a counter past the restored ids; both
    // are outside this replica's range and are left out. Every apply sets the counters again first.
    let used = counters(ws).filter(|&counter| replica.owns(counter)).max().unwrap_or(cursor);
    cursors.0.insert(replica, used.max(cursor));
    Ok(outcome)
}

struct SavedCounters {
    workspace: u64,
    boards: Vec<(fc_core::workspace::BoardId, u64)>,
}

fn saved_counters(ws: &Workspace) -> SavedCounters {
    let boards = ws.boards.iter().map(|(id, board)| (*id, board.doc.next_id)).collect();
    SavedCounters { workspace: ws.next_id, boards }
}

fn restore_counters(ws: &mut Workspace, saved: &SavedCounters) {
    ws.next_id = saved.workspace;
    for (id, next_id) in &saved.boards {
        if let Some(board) = ws.boards.get_mut(id) {
            board.doc.next_id = *next_id;
        }
    }
}

/// Points the workspace counter and every board's counter at `next`.
pub fn set_counters(ws: &mut Workspace, next: u64) {
    ws.next_id = next;
    for board in ws.boards.values_mut() {
        board.doc.next_id = next;
    }
}

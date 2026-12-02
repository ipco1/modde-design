//! Where each agent last worked on a board, for its cursor (Settings › Agent and MCP › Show the agent's cursor;
//! drawn by `canvas/agent_cursor.rs`). Agents have no pointer, so the cursor points at the items their last change
//! created or touched: it moves there when the change lands and fades once the agent goes quiet.
//!
//! UI state of this window only: nothing is saved or shared.

use crate::app::FrankApp;
use fc_core::author::Author;
use fc_core::{BoardId, Id, Outcome, V2};

/// Agents whose cursors show at once; the one quiet longest makes room.
const MAX_CURSORS: usize = 4;

/// One agent's cursor.
#[derive(Clone, Debug, PartialEq)]
pub struct AgentCursor {
    pub agent: String,
    pub board: BoardId,
    /// Where the pointer was when it started moving, and where it goes (world units).
    pub from: V2,
    pub to: V2,
    /// egui time (seconds) of the change that moved it.
    pub moved_at_secs: f64,
}

#[derive(Default)]
pub struct Cursors {
    cursors: Vec<AgentCursor>,
}

impl Cursors {
    pub fn all(&self) -> &[AgentCursor] {
        &self.cursors
    }

    /// Moves `agent`'s cursor on `board` to `to` at `now_secs`, gliding from where it was.
    pub fn point_at(&mut self, agent: &str, board: BoardId, to: V2, now_secs: f64) {
        match self.cursors.iter_mut().find(|cursor| cursor.agent == agent) {
            Some(cursor) => {
                cursor.from = if cursor.board == board { cursor.to } else { to };
                cursor.board = board;
                cursor.to = to;
                cursor.moved_at_secs = now_secs;
            }
            None => {
                if self.cursors.len() >= MAX_CURSORS {
                    let by_quiet = |a: &(usize, &AgentCursor), b: &(usize, &AgentCursor)| {
                        a.1.moved_at_secs.total_cmp(&b.1.moved_at_secs)
                    };
                    let quietest = self.cursors.iter().enumerate().min_by(by_quiet);
                    if let Some((index, _)) = quietest {
                        self.cursors.remove(index);
                    }
                }
                let cursor = AgentCursor { agent: agent.to_owned(), board, from: to, to, moved_at_secs: now_secs };
                self.cursors.push(cursor);
            }
        }
    }
}

/// Where `agent`'s change on the open board happened: the bottom-right corner of what it created (`outcome`) and
/// of the items it stamped since `since_ms`. `None` when the change touched no item on the open board (a link, a
/// board elsewhere).
pub fn target(app: &FrankApp, agent: &str, outcome: &Outcome, since_ms: u64) -> Option<V2> {
    let is_this_agent = |by: &Author| matches!(by, Author::Agent { client } if client == agent);
    let mut corner: Option<V2> = None;
    let created: std::collections::HashSet<Id> = outcome.items.iter().copied().collect();
    // One pass over the open board's items per agent command: agents send a few commands a second at most.
    for item in &app.doc.items {
        let is_stamped = [&item.created, &item.edited]
            .into_iter()
            .flatten()
            .any(|stamp| stamp.at_ms >= since_ms && is_this_agent(&stamp.by));
        if !is_stamped && !created.contains(&item.id) {
            continue;
        }
        let bounds = item.transform.aabb();
        corner = Some(match corner {
            Some(corner) => corner.max(bounds.max),
            None => bounds.max,
        });
    }
    corner
}

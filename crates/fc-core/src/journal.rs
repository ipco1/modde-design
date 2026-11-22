//! Operations and transactions (spec §0.4): every applied command is recorded, and undo works per
//! transaction.
//!
//! - An [`Operation`] is one applied [`Command`] with its id, transaction, author and time.
//! - A transaction is the operations that undo together. Which one an operation joins is decided by
//!   its author and its [`TransactionKey`]: the user's operations join one `Gesture` until the app
//!   calls [`Journal::settle`] (the user is at rest: no drag, no focused text field); an agent's join
//!   one `AgentTurn` until its turn number changes or [`Journal::end_turn`] is called. A change of
//!   author always starts a new transaction, so a transaction never mixes people and agents.
//! - Undo stays workspace-wide and snapshot-based (`History<Workspace>`): one snapshot is committed
//!   when a transaction closes, so one undo step reverts one whole transaction. The author stays on
//!   every operation, so per-person undo (DR11.1) can be built on the log later.
//!
//! The log is in memory only and bounded by [`LogBudget`]; the oldest operations go first.
// ponytail: the log isn't saved with the project and has no MCP read tool yet; both come with the
// version history (DR11.3) and board activity (DR10.8).

use crate::author::{Author, Stamp};
use crate::command::{self, Command, CommandError, Outcome};
use crate::history::History;
use crate::ids::{OperationId, TransactionId};
use crate::workspace::Workspace;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// Operations the log keeps at most.
pub const MAX_OPERATIONS: usize = 5_000;
/// Approximate bytes of commands the log keeps at most (their JSON size). A typical command is
/// 100–300 bytes, so the count limit usually wins (~1 MB); a session of long page edits, where
/// each command carries the whole text, hits this one first.
pub const MAX_LOG_BYTES: usize = 4 * 1024 * 1024;

/// One applied command.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Operation {
    pub id: OperationId,
    pub transaction: TransactionId,
    /// Who applied it and when.
    pub stamp: Stamp,
    pub command: Command,
}

/// Which transaction an author's operation joins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TransactionKey {
    /// A user gesture in the app (a drag, a typing session). Closed by [`Journal::settle`].
    Gesture,
    /// One turn of an agent. A new `turn` number starts a new transaction.
    AgentTurn { turn: u64 },
}

/// Limits of the operation log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LogBudget {
    pub operations: usize,
    pub bytes: usize,
}

impl Default for LogBudget {
    fn default() -> Self {
        LogBudget { operations: MAX_OPERATIONS, bytes: MAX_LOG_BYTES }
    }
}

struct OpenTransaction {
    id: TransactionId,
    author: Author,
    key: TransactionKey,
}

struct LoggedOperation {
    operation: Operation,
    /// JSON size of the command, counted against [`LogBudget::bytes`].
    bytes: usize,
}

/// The operation log and the undo history of one workspace.
pub struct Journal {
    history: History<Workspace>,
    log: VecDeque<LoggedOperation>,
    log_bytes: usize,
    budget: LogBudget,
    open: Option<OpenTransaction>,
    next_operation: u64,
    next_transaction: u64,
}

impl Journal {
    pub fn new(ws: &Workspace) -> Self {
        Journal::with_budget(ws, LogBudget::default())
    }

    pub fn with_budget(ws: &Workspace, budget: LogBudget) -> Self {
        Journal {
            history: History::new(ws),
            log: VecDeque::new(),
            log_bytes: 0,
            budget,
            open: None,
            next_operation: 1,
            next_transaction: 1,
        }
    }

    /// Starts the undo history again from `ws` (a project was opened or reloaded). The log stays.
    pub fn reset(&mut self, ws: &Workspace) {
        self.history.reset(ws);
        self.open = None;
    }

    /// Applies `cmd` as `stamp.by`, records it, and joins the transaction `key` names. On error
    /// nothing changes and nothing is recorded.
    pub fn apply(
        &mut self,
        ws: &mut Workspace,
        cmd: &Command,
        stamp: &Stamp,
        key: TransactionKey,
    ) -> Result<Outcome, CommandError> {
        self.join(ws, &stamp.by, key);
        let outcome = command::apply(ws, cmd, stamp)?;
        self.record(cmd, stamp);
        Ok(outcome)
    }

    /// Applies every command, or none: if one fails, `ws` is left as it was and nothing is recorded.
    pub fn apply_all(
        &mut self,
        ws: &mut Workspace,
        cmds: &[Command],
        stamp: &Stamp,
        key: TransactionKey,
    ) -> Result<Vec<Outcome>, CommandError> {
        let mut copy = ws.clone();
        let mut outcomes = Vec::with_capacity(cmds.len());
        for cmd in cmds {
            outcomes.push(command::apply(&mut copy, cmd, stamp)?);
        }
        self.join(ws, &stamp.by, key);
        *ws = copy;
        for cmd in cmds {
            self.record(cmd, stamp);
        }
        Ok(outcomes)
    }

    /// The user is at rest: closes an open gesture as one undo step. An agent turn stays open.
    /// Changes made outside any transaction (derived layout) are committed too. Returns whether an
    /// undo step was recorded.
    pub fn settle(&mut self, ws: &Workspace) -> bool {
        match &self.open {
            Some(open) if open.key != TransactionKey::Gesture => false,
            _ => self.close(ws),
        }
    }

    /// Closes the open transaction, whoever's it is (`history_checkpoint`, end of an agent turn).
    pub fn end_turn(&mut self, ws: &Workspace) -> bool {
        self.close(ws)
    }

    /// Reverts the last transaction (the open one first, if any). Returns whether `ws` changed.
    pub fn undo(&mut self, ws: &mut Workspace) -> bool {
        self.open = None;
        let before_undo_steps = self.history.can_undo();
        let had_changes = self.history.commit(ws);
        if !before_undo_steps && !had_changes {
            return false;
        }
        self.history.undo(ws);
        true
    }

    /// Re-applies the last undone transaction. A change since the undo clears the redo steps.
    pub fn redo(&mut self, ws: &mut Workspace) -> bool {
        self.close(ws);
        let can_redo = self.history.can_redo();
        self.history.redo(ws);
        can_redo
    }

    pub fn can_undo(&self) -> bool {
        self.open.is_some() || self.history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    /// The open transaction, if any.
    pub fn open_transaction(&self) -> Option<TransactionId> {
        self.open.as_ref().map(|open| open.id)
    }

    /// Recorded operations, oldest first (the oldest may have been dropped, see [`LogBudget`]).
    pub fn operations(&self) -> impl DoubleEndedIterator<Item = &Operation> {
        self.log.iter().map(|logged| &logged.operation)
    }

    /// Opens the transaction for (`author`, `key`), closing a different open one first.
    fn join(&mut self, ws: &Workspace, author: &Author, key: TransactionKey) {
        let is_same = self.open.as_ref().is_some_and(|open| open.author == *author && open.key == key);
        if is_same {
            return;
        }
        // Commit what happened before this transaction (another transaction or loose changes).
        self.close(ws);
        let id = TransactionId(self.next_transaction);
        self.next_transaction += 1;
        self.open = Some(OpenTransaction { id, author: author.clone(), key });
    }

    fn close(&mut self, ws: &Workspace) -> bool {
        self.open = None;
        self.history.commit(ws)
    }

    fn record(&mut self, cmd: &Command, stamp: &Stamp) {
        let transaction = self.open.as_ref().map(|open| open.id).expect("join opens a transaction before recording");
        let id = OperationId(self.next_operation);
        self.next_operation += 1;
        let bytes = serde_json::to_vec(cmd).map_or(0, |json| json.len());
        let operation = Operation { id, transaction, stamp: stamp.clone(), command: cmd.clone() };
        self.log.push_back(LoggedOperation { operation, bytes });
        self.log_bytes += bytes;
        // Keep at least the newest operation, even when it alone is over the byte budget.
        while self.log.len() > 1 && (self.log.len() > self.budget.operations || self.log_bytes > self.budget.bytes) {
            if let Some(oldest) = self.log.pop_front() {
                self.log_bytes -= oldest.bytes;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{ItemCreate, ItemPos, ItemsMove, ProjectCreate};
    use crate::math::{V2, v2};
    use crate::model::{Id, ItemKind};
    use crate::workspace::BoardId;

    fn setup() -> (Workspace, BoardId, Journal) {
        let mut ws = Workspace::default();
        let board = ws.add_project("Manor");
        let journal = Journal::new(&ws);
        (ws, board, journal)
    }

    fn note(board: BoardId, text: &str) -> Command {
        Command::ItemCreate(ItemCreate {
            board,
            kind: ItemKind::Note { text: text.into() },
            pos: Some(V2::ZERO),
            size: None,
            name: None,
            wall: None,
            index: None,
        })
    }

    fn move_to(board: BoardId, item: Id, x: f32) -> Command {
        Command::ItemsMove(ItemsMove { board, moves: vec![ItemPos { item, pos: v2(x, 0.0) }], time: 0.0, record: false })
    }

    fn agent(turn: u64) -> (Stamp, TransactionKey) {
        (Stamp::new(Author::Agent { client: "kiro".into() }, 1_000 + turn), TransactionKey::AgentTurn { turn })
    }

    fn user() -> Stamp {
        Stamp::new(Author::User, 500)
    }

    fn note_count(ws: &Workspace, board: BoardId) -> usize {
        ws.board(board).unwrap().doc.items.len()
    }

    #[test]
    fn a_gesture_of_several_commands_undoes_at_once() {
        let (mut ws, board, mut journal) = setup();
        let item = journal.apply(&mut ws, &note(board, "a"), &user(), TransactionKey::Gesture).unwrap().items[0];
        journal.settle(&ws);
        for x in [10.0, 20.0, 30.0] {
            journal.apply(&mut ws, &move_to(board, item, x), &user(), TransactionKey::Gesture).unwrap();
        }
        journal.settle(&ws);
        assert!(journal.undo(&mut ws));
        assert_eq!(ws.board(board).unwrap().doc.item(item).unwrap().transform.pos, V2::ZERO, "the whole drag");
        assert!(journal.undo(&mut ws));
        assert_eq!(note_count(&ws, board), 0);
    }

    #[test]
    fn an_agent_turn_undoes_at_once_and_survives_settle() {
        let (mut ws, board, mut journal) = setup();
        let (stamp, turn) = agent(1);
        for text in ["a", "b", "c"] {
            journal.apply(&mut ws, &note(board, text), &stamp, turn).unwrap();
            assert!(!journal.settle(&ws), "the app being at rest doesn't close an agent turn");
        }
        let (next_stamp, next_turn) = agent(2);
        journal.apply(&mut ws, &note(board, "d"), &next_stamp, next_turn).unwrap();
        assert!(journal.undo(&mut ws));
        assert_eq!(note_count(&ws, board), 3, "turn 2 undone");
        assert!(journal.undo(&mut ws));
        assert_eq!(note_count(&ws, board), 0, "turn 1 undone in one step");
        assert!(journal.redo(&mut ws));
        assert_eq!(note_count(&ws, board), 3);
    }

    #[test]
    fn a_user_edit_closes_the_agent_turn() {
        let (mut ws, board, mut journal) = setup();
        let (stamp, turn) = agent(1);
        journal.apply(&mut ws, &note(board, "agent"), &stamp, turn).unwrap();
        journal.apply(&mut ws, &note(board, "user"), &user(), TransactionKey::Gesture).unwrap();
        journal.settle(&ws);
        journal.undo(&mut ws);
        assert_eq!(note_count(&ws, board), 1, "only the user's note is undone");
        let ops: Vec<_> = journal.operations().collect();
        assert_ne!(ops[0].transaction, ops[1].transaction);
        assert_eq!(ops[0].stamp.by, Author::Agent { client: "kiro".into() });
    }

    #[test]
    fn end_turn_closes_the_turn_so_the_same_number_starts_a_new_one() {
        let (mut ws, board, mut journal) = setup();
        let (stamp, turn) = agent(1);
        journal.apply(&mut ws, &note(board, "a"), &stamp, turn).unwrap();
        assert!(journal.end_turn(&ws));
        journal.apply(&mut ws, &note(board, "b"), &stamp, turn).unwrap();
        journal.undo(&mut ws);
        assert_eq!(note_count(&ws, board), 1);
    }

    #[test]
    fn apply_all_is_all_or_nothing() {
        let (mut ws, board, mut journal) = setup();
        let bad = Command::ItemCreate(ItemCreate { board: 99, ..match note(board, "x") {
            Command::ItemCreate(create) => create,
            _ => unreachable!(),
        } });
        let before = ws.clone();
        assert!(journal.apply_all(&mut ws, &[note(board, "a"), bad], &user(), TransactionKey::Gesture).is_err());
        assert_eq!(ws, before);
        assert_eq!(journal.operations().count(), 0);
        let outcomes = journal.apply_all(&mut ws, &[note(board, "a"), note(board, "b")], &user(), TransactionKey::Gesture);
        assert_eq!(outcomes.unwrap().len(), 2);
        assert_eq!(journal.operations().count(), 2);
    }

    #[test]
    fn the_log_keeps_the_newest_operations_within_its_budget() {
        let mut ws = Workspace::default();
        let mut journal = Journal::with_budget(&ws, LogBudget { operations: 3, bytes: usize::MAX });
        for index in 0..5 {
            let create = Command::ProjectCreate(ProjectCreate { name: format!("P{index}") });
            journal.apply(&mut ws, &create, &user(), TransactionKey::Gesture).unwrap();
        }
        let ids: Vec<u64> = journal.operations().map(|op| op.id.0).collect();
        assert_eq!(ids, [3, 4, 5]);

        let mut small = Journal::with_budget(&ws, LogBudget { operations: 100, bytes: 1 });
        let create = Command::ProjectCreate(ProjectCreate { name: "Huge".into() });
        small.apply(&mut ws, &create, &user(), TransactionKey::Gesture).unwrap();
        small.apply(&mut ws, &create, &user(), TransactionKey::Gesture).unwrap();
        assert_eq!(small.operations().count(), 1, "the newest stays even over the byte budget");
    }

    #[test]
    fn undo_with_nothing_to_undo_changes_nothing() {
        let (mut ws, _, mut journal) = setup();
        let before = ws.clone();
        assert!(!journal.undo(&mut ws));
        assert!(!journal.redo(&mut ws));
        assert_eq!(ws, before);
    }
}

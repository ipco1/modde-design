//! Operations and transactions (spec §0.4), and undo per author (DR11.1, DR11.2).
//!
//! - An [`Operation`] is one applied [`Command`] with its id, transaction, author and time.
//! - A transaction is the operations that undo together. Which one an operation joins is decided by its author and
//!   its [`TransactionKey`]: the user's operations join one `Gesture` until the app calls [`Journal::settle`] (the
//!   user is at rest: no drag, no focused text field); an agent's join one `AgentTurn` until its turn number
//!   changes or [`Journal::end_turn`] is called. A change of author always starts a new transaction, so a
//!   transaction never mixes people and agents.
//! - When a transaction closes, the journal compares the workspace with the one it had when the transaction
//!   opened (`history::diff`) and keeps the difference as one undo [`Step`]: the items, links, boards, people and
//!   trash entries it changed, before and after. It holds one copy of the workspace, not one per step.
//! - [`Journal::undo_own`] undoes the author's own last step: the user's Ctrl+Z never reverts an agent's turn.
//!   [`Journal::undo_transaction`] undoes any one step, such as an agent's turn after the user edited since. Both
//!   revert only what nobody changed since and report the rest ([`UndoReport::kept`]).
//! - Changes made outside any transaction (derived layout) join the baseline without becoming a step.
//!
//! - Every closed transaction (and every undo or redo) also joins the operation record ([`record`]): its summary
//!   and, while recent, its commands. The caller saves what [`Journal::take_unsaved`] hands over and loads the
//!   saved record back with [`Journal::load_record`] when a project opens; [`Journal::activity`] reads both.
//!
//! The log and the steps are in memory only, bounded by [`LogBudget`] and [`UndoBudget`]; the oldest go first. The
//! record is bounded by [`record::MAX_RECORD_TRANSACTIONS`].

pub mod record;

use crate::author::{Author, Stamp};
use crate::command::{self, Command, CommandError, Outcome};
use crate::history::{self, Changes, Kept};
use crate::ids::{OperationId, TransactionId};
use crate::model::Id;
use crate::workspace::{BoardId, Workspace};
use record::{ActivityFilter, RecordEntry};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet, VecDeque};

/// Operations the log keeps at most.
pub const MAX_OPERATIONS: usize = 5_000;
/// Approximate bytes of commands the log keeps at most (their JSON size). A typical command is
/// 100–300 bytes, so the count limit usually wins (~1 MB); a session of long page edits, where
/// each command carries the whole text, hits this one first.
pub const MAX_LOG_BYTES: usize = 4 * 1024 * 1024;
/// Undo steps kept at most, across authors. The spec asks for at least 100 (Storyflow keeps 100).
pub const MAX_UNDO_STEPS: usize = 200;
/// Items, links and boards the undo steps hold at most (`Changes::weight`). An item is ~0.5–2 KB, so this caps the
/// steps at ~20–40 MB; a typical session of moves and edits holds a few hundred. Deleting a project of 1 000 cards
/// weighs ~2 000 (the cards, and the trash entry that holds them).
pub const MAX_UNDO_WEIGHT: usize = 20_000;
/// Items a transaction's summary lists at most; a bigger change lists its first ones (`TransactionInfo::items`).
pub const MAX_TOUCHED_ITEMS: usize = 50;
/// The name an undo and a redo have in the record and the activity.
pub const UNDO_NAME: &str = "history_undo";
pub const REDO_NAME: &str = "history_redo";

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

/// Limits of the undo steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UndoBudget {
    pub steps: usize,
    pub weight: usize,
}

impl Default for UndoBudget {
    fn default() -> Self {
        UndoBudget { steps: MAX_UNDO_STEPS, weight: MAX_UNDO_WEIGHT }
    }
}

/// What a transaction did, as the history panel and `history_list` show it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TransactionInfo {
    pub transaction: TransactionId,
    pub author: Author,
    /// Time of its first and last operation (ms since the Unix epoch).
    pub started_ms: u64,
    pub ended_ms: u64,
    pub operation_count: usize,
    /// Its commands by name (`item_create`, `board_move_items`) and how many of each, most first.
    pub commands: Vec<CommandCount>,
    /// Boards it changed. Known once it closes; an open transaction lists the boards of its commands.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub boards: Vec<BoardId>,
    /// Items it changed, at most [`MAX_TOUCHED_ITEMS`]. Known once it closes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<TouchedItem>,
}

/// An item a transaction changed (created, edited, moved or deleted).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TouchedItem {
    pub board: BoardId,
    pub item: Id,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CommandCount {
    pub name: String,
    pub count: usize,
}

/// One closed transaction that can be undone or redone.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub info: TransactionInfo,
    changes: Changes,
    weight: usize,
}

impl Step {
    /// Boards it changed.
    pub fn boards(&self) -> Vec<BoardId> {
        self.changes.boards().into_iter().collect()
    }
}

/// What an undo or redo did.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct UndoReport {
    /// The transaction undone or redone; `None` when there was nothing to do.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transaction: Option<TransactionId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<Author>,
    /// Items, links, boards and other units it changed back.
    pub reverted: usize,
    /// What it left alone because someone changed it since.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kept: Vec<Kept>,
}

impl UndoReport {
    pub fn is_changed(&self) -> bool {
        self.reverted > 0
    }
}

/// A row of the history panel.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct HistoryRow {
    #[serde(flatten)]
    pub info: TransactionInfo,
    /// Undone, waiting for a redo.
    pub is_undone: bool,
    /// Still open: more operations may join it.
    pub is_open: bool,
    /// It can be undone now (`history_transaction_undo`). Transactions saved by an earlier session, and undos,
    /// can't: their undo steps aren't kept across restarts.
    #[serde(default)]
    pub is_undoable: bool,
}

struct OpenTransaction {
    info: TransactionInfo,
    key: TransactionKey,
}

struct LoggedOperation {
    operation: Operation,
    /// JSON size of the command, counted against [`LogBudget::bytes`].
    bytes: usize,
}

/// An undone step and who undid it (their redo brings it back).
struct Undone {
    by: Author,
    step: Step,
}

/// The operation log and the undo steps of one workspace.
pub struct Journal {
    /// The workspace as it was when the last transaction closed.
    committed: Workspace,
    steps: VecDeque<Step>,
    undone: Vec<Undone>,
    steps_weight: usize,
    undo_budget: UndoBudget,
    log: VecDeque<LoggedOperation>,
    log_bytes: usize,
    budget: LogBudget,
    open: Option<OpenTransaction>,
    next_operation: u64,
    next_transaction: u64,
    /// Bumped on every change to the steps, so views of the history can cache.
    revision: u64,
    /// Closed transactions of this session and the saved ones, oldest first, without their commands.
    record: VecDeque<TransactionInfo>,
    /// Closed transactions not handed to the caller for saving yet, with their commands.
    unsaved: Vec<RecordEntry>,
}

impl Journal {
    pub fn new(ws: &Workspace) -> Self {
        Journal::with_budget(ws, LogBudget::default())
    }

    pub fn with_budget(ws: &Workspace, budget: LogBudget) -> Self {
        Journal {
            committed: ws.clone(),
            steps: VecDeque::new(),
            undone: Vec::new(),
            steps_weight: 0,
            undo_budget: UndoBudget::default(),
            log: VecDeque::new(),
            log_bytes: 0,
            budget,
            open: None,
            next_operation: 1,
            next_transaction: 1,
            revision: 0,
            record: VecDeque::new(),
            unsaved: Vec::new(),
        }
    }

    pub fn with_undo_budget(mut self, undo_budget: UndoBudget) -> Self {
        self.undo_budget = undo_budget;
        self
    }

    /// Starts the undo history again from `ws` (a project was opened or reloaded). The log stays.
    pub fn reset(&mut self, ws: &Workspace) {
        self.committed = ws.clone();
        self.steps.clear();
        self.undone.clear();
        self.steps_weight = 0;
        self.open = None;
        self.revision += 1;
    }

    /// Applies `cmd` as `stamp.by`, records it, and joins the transaction `key` names. On error nothing changes and
    /// nothing is recorded: no transaction is opened for it, so no empty row shows in the history and Undo stays
    /// off.
    pub fn apply(
        &mut self,
        ws: &mut Workspace,
        cmd: &Command,
        stamp: &Stamp,
        key: TransactionKey,
    ) -> Result<Outcome, CommandError> {
        let is_joining = self.close_unless_joining(ws, stamp, key);
        let outcome = command::apply(ws, cmd, stamp)?;
        self.open_unless_joined(is_joining, stamp, key);
        self.record(cmd, stamp);
        Ok(outcome)
    }

    /// Applies a local command without allowing secondary changes to boards locked in the current window.
    pub fn apply_outside_locked_boards(
        &mut self, ws: &mut Workspace, cmd: &Command, stamp: &Stamp, key: TransactionKey, locked: &HashSet<BoardId>,
    ) -> Result<Outcome, CommandError> {
        if cmd.board().is_some_and(|board| locked.contains(&board)) {
            return Err(CommandError("Editing is locked for this board".into()));
        }
        if locked.is_empty() || !cmd.can_change_other_boards(ws) {
            return self.apply(ws, cmd, stamp, key);
        }
        // As with apply_all, stage effects that can go outside the command's board. Moves, resizes and
        // ordinary Design gestures stay on the original no-copy path.
        let mut next = ws.clone();
        let outcome = command::apply(&mut next, cmd, stamp)?;
        if locked.iter().any(|board| ws.board(*board) != next.board(*board)) {
            return Err(CommandError("Editing is locked for a board this action changes".into()));
        }
        self.join(ws, stamp, key);
        *ws = next;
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
        self.join(ws, stamp, key);
        *ws = copy;
        for cmd in cmds {
            self.record(cmd, stamp);
        }
        Ok(outcomes)
    }

    /// Runs a change that isn't a command (restoring a version, DR11.3) as `stamp.by`, in the transaction `key`
    /// names, so it undoes like one. `name` is what the history shows for it. On error nothing is recorded and no
    /// transaction is opened for it; `change` must leave `ws` as it was when it fails.
    pub fn apply_change<T>(
        &mut self,
        ws: &mut Workspace,
        name: &str,
        stamp: &Stamp,
        key: TransactionKey,
        change: impl FnOnce(&mut Workspace) -> Result<T, CommandError>,
    ) -> Result<T, CommandError> {
        let is_joining = self.close_unless_joining(ws, stamp, key);
        let result = change(ws)?;
        self.open_unless_joined(is_joining, stamp, key);
        if let Some(open) = self.open.as_mut() {
            count_command(&mut open.info, name, stamp.at_ms);
        }
        Ok(result)
    }

    /// The user is at rest: closes an open gesture as one undo step. An agent turn stays open.
    /// Changes made outside any transaction (derived layout) join the baseline. Returns whether an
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

    /// Reverts the last transaction, whoever made it (the open one first, if any). Returns whether `ws` changed.
    pub fn undo(&mut self, ws: &mut Workspace) -> bool {
        self.close(ws);
        let Some(last) = self.steps.back().map(|step| step.info.author.clone()) else { return false };
        self.undo_own(ws, &last).is_changed()
    }

    /// Re-applies the last undone transaction, whoever undid it. A change since the undo clears the redo steps.
    pub fn redo(&mut self, ws: &mut Workspace) -> bool {
        self.close(ws);
        let Some(last) = self.undone.last().map(|undone| undone.by.clone()) else { return false };
        self.redo_own(ws, &last).is_changed()
    }

    /// Reverts `author`'s last transaction (Ctrl+Z for the user, `history_undo` for an agent), closing the open
    /// one first. What others changed since stays, and is listed in the report.
    pub fn undo_own(&mut self, ws: &mut Workspace, author: &Author) -> UndoReport {
        self.close(ws);
        let found = self.steps.iter().rposition(|step| step.info.author == *author);
        match found {
            Some(index) => self.undo_at(ws, index, author),
            None => UndoReport::default(),
        }
    }

    /// Reverts one transaction by id, even after later changes by others (undoing an agent's turn from the history
    /// panel). `by` is who asks; their redo brings it back.
    pub fn undo_transaction(
        &mut self,
        ws: &mut Workspace,
        transaction: TransactionId,
        by: &Author,
    ) -> Result<UndoReport, CommandError> {
        self.close(ws);
        let Some(index) = self.steps.iter().position(|step| step.info.transaction == transaction) else {
            return Err(CommandError(format!("transaction {transaction} can't be undone: it isn't in the history")));
        };
        Ok(self.undo_at(ws, index, by))
    }

    /// Re-applies the last transaction `author` undid (Ctrl+Shift+Z).
    pub fn redo_own(&mut self, ws: &mut Workspace, author: &Author) -> UndoReport {
        self.close(ws);
        let Some(index) = self.undone.iter().rposition(|undone| undone.by == *author) else {
            return UndoReport::default();
        };
        let undone = self.undone.remove(index);
        let applied = history::reapply(ws, &undone.step.changes);
        let report = report(&undone.step, &applied);
        self.note_undo(REDO_NAME, author, &applied.changes);
        if !applied.changes.is_empty() {
            self.push_step(Step { info: undone.step.info, weight: applied.changes.weight(), changes: applied.changes });
        }
        self.absorb(ws);
        report
    }

    pub fn can_undo(&self) -> bool {
        self.open.is_some() || !self.steps.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    /// The closed step this author would redo, for local view policy before applying it.
    pub fn next_redo_step(&self, author: &Author) -> Option<&Step> {
        self.undone.iter().rev().find(|undone| &undone.by == author).map(|undone| &undone.step)
    }

    /// Whether `author` has a transaction to undo (an open one counts).
    pub fn can_undo_own(&self, author: &Author) -> bool {
        let is_open = self.open.as_ref().is_some_and(|open| open.info.author == *author);
        is_open || self.steps.iter().any(|step| step.info.author == *author)
    }

    pub fn can_redo_own(&self, author: &Author) -> bool {
        self.undone.iter().any(|undone| undone.by == *author)
    }

    /// The open transaction, if any.
    pub fn open_transaction(&self) -> Option<TransactionId> {
        self.open.as_ref().map(|open| open.info.transaction)
    }

    /// The open transaction's operations so far, and its author (0 operations when none is open).
    pub fn open_operation_count(&self) -> usize {
        self.open.as_ref().map_or(0, |open| open.info.operation_count)
    }

    /// The workspace as it was before the open transaction (or now, when none is open): what a snapshot "before
    /// an agent's big turn" saves (DR11.3).
    pub fn before_open_transaction(&self) -> &Workspace {
        &self.committed
    }

    /// Bumped whenever the history changes.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The history, newest first: the open transaction, the undone ones waiting for a redo, then the steps.
    pub fn history(&self) -> Vec<HistoryRow> {
        let open = self.open.iter().map(|open| HistoryRow {
            info: self.open_info(open),
            is_undone: false,
            is_open: true,
            is_undoable: true,
        });
        let undone = self.undone.iter().rev().map(|undone| HistoryRow {
            info: undone.step.info.clone(),
            is_undone: true,
            is_open: false,
            is_undoable: false,
        });
        let steps = self.steps.iter().rev().map(|step| HistoryRow {
            info: step.info.clone(),
            is_undone: false,
            is_open: false,
            is_undoable: true,
        });
        open.chain(undone).chain(steps).collect()
    }

    /// The activity (DR10.8, `history_list`): this session's history and the saved record, newest first, filtered.
    pub fn activity(&self, filter: &ActivityFilter) -> Vec<HistoryRow> {
        record::activity(self.history(), self.record.iter(), filter)
    }

    /// Takes in the record saved by earlier sessions (oldest first), when a project opens. New transactions are
    /// numbered after the saved ones. Transactions this session already closed stay (see [`record::identity`]).
    pub fn load_record(&mut self, saved: Vec<TransactionInfo>) {
        let newest_saved = saved.iter().map(|info| info.transaction.0).max().unwrap_or(0);
        self.next_transaction = self.next_transaction.max(newest_saved + 1);
        let in_session: Vec<TransactionInfo> = self.record.drain(..).collect();
        // A saved transaction this session also closed, or one saved twice, counts once.
        let mut seen: std::collections::HashSet<_> = in_session.iter().map(record::identity).collect();
        let is_new: Vec<bool> = saved.iter().map(|info| seen.insert(record::identity(info))).collect();
        let mut merged: Vec<TransactionInfo> = saved
            .into_iter()
            .zip(is_new)
            .filter_map(|(info, is_new)| is_new.then_some(info))
            .chain(in_session)
            .collect();
        merged.sort_by_key(|info| (info.ended_ms, info.transaction));
        let extra = merged.len().saturating_sub(record::MAX_RECORD_TRANSACTIONS);
        self.record = merged.into_iter().skip(extra).collect();
        self.revision += 1;
    }

    /// The closed transactions not saved yet, with their commands, oldest first. The caller appends them to the
    /// project's record (`record::append`).
    pub fn take_unsaved(&mut self) -> Vec<RecordEntry> {
        std::mem::take(&mut self.unsaved)
    }

    pub fn has_unsaved(&self) -> bool {
        !self.unsaved.is_empty()
    }

    /// The record: closed transactions of this and earlier sessions, oldest first.
    pub fn saved_record(&self) -> impl DoubleEndedIterator<Item = &TransactionInfo> {
        self.record.iter()
    }

    /// The closed steps, oldest first.
    pub fn steps(&self) -> impl DoubleEndedIterator<Item = &Step> {
        self.steps.iter()
    }

    /// Recorded operations, oldest first (the oldest may have been dropped, see [`LogBudget`]).
    pub fn operations(&self) -> impl DoubleEndedIterator<Item = &Operation> {
        self.log.iter().map(|logged| &logged.operation)
    }

    fn undo_at(&mut self, ws: &mut Workspace, index: usize, by: &Author) -> UndoReport {
        let Some(step) = self.steps.remove(index) else { return UndoReport::default() };
        self.steps_weight -= step.weight;
        let applied = history::revert(ws, &step.changes);
        let report = report(&step, &applied);
        self.note_undo(UNDO_NAME, by, &applied.changes);
        if !applied.changes.is_empty() {
            let info = step.info;
            let redo = Step { info, weight: applied.changes.weight(), changes: applied.changes };
            self.undone.push(Undone { by: by.clone(), step: redo });
        }
        self.absorb(ws);
        report
    }

    /// Opens the transaction for (`stamp.by`, `key`), closing a different open one first.
    fn join(&mut self, ws: &Workspace, stamp: &Stamp, key: TransactionKey) {
        let is_joining = self.close_unless_joining(ws, stamp, key);
        self.open_unless_joined(is_joining, stamp, key);
    }

    /// The first half of [`Journal::join`], for a caller whose command may still fail: commits what happened before
    /// this transaction (another transaction, or loose changes) unless the open transaction is the one the command
    /// joins. Returns whether it is. A refused command then leaves no transaction behind.
    fn close_unless_joining(&mut self, ws: &Workspace, stamp: &Stamp, key: TransactionKey) -> bool {
        let is_joining = self.open.as_ref().is_some_and(|open| open.info.author == stamp.by && open.key == key);
        if !is_joining {
            self.close(ws);
        }
        is_joining
    }

    /// The second half of [`Journal::join`]: opens the transaction for a command that applied, unless it joined the
    /// open one.
    fn open_unless_joined(&mut self, is_joining: bool, stamp: &Stamp, key: TransactionKey) {
        if is_joining {
            return;
        }
        let transaction = TransactionId(self.next_transaction);
        self.next_transaction += 1;
        let info = TransactionInfo {
            transaction,
            author: stamp.by.clone(),
            started_ms: stamp.at_ms,
            ended_ms: stamp.at_ms,
            operation_count: 0,
            commands: Vec::new(),
            boards: Vec::new(),
            items: Vec::new(),
        };
        self.open = Some(OpenTransaction { info, key });
        self.revision += 1;
    }

    /// Closes the open transaction as a step, if it changed anything. Loose changes join the baseline.
    fn close(&mut self, ws: &Workspace) -> bool {
        let open = self.open.take();
        if open.is_some() {
            self.revision += 1;
        }
        let changes = history::diff(&self.committed, ws);
        if changes.is_empty() {
            return false;
        }
        self.commit(ws);
        let Some(open) = open else { return false };
        // A new step of an author ends their redo.
        self.undone.retain(|undone| undone.by != open.info.author);
        let mut info = open.info;
        describe_changes(&mut info, &changes);
        self.note_closed(&info);
        self.push_step(Step { info, weight: changes.weight(), changes });
        true
    }

    /// The open transaction's info, with the boards its commands name so far.
    fn open_info(&self, open: &OpenTransaction) -> TransactionInfo {
        let mut info = open.info.clone();
        let mut boards = std::collections::BTreeSet::new();
        let ours = self.log.iter().rev().take_while(|logged| logged.operation.transaction == info.transaction);
        boards.extend(ours.filter_map(|logged| logged.operation.command.board()));
        info.boards = boards.into_iter().collect();
        info
    }

    /// Adds a closed transaction to the record, with its operations (at the log's tail) unless they are too big.
    fn note_closed(&mut self, info: &TransactionInfo) {
        let ours = self.log.iter().rev().take_while(|logged| logged.operation.transaction == info.transaction);
        let mut operations: Vec<Operation> = ours.map(|logged| logged.operation.clone()).collect();
        operations.reverse();
        let are_operations_dropped = record::operations_bytes(&operations) > record::MAX_ENTRY_OPERATION_BYTES;
        if are_operations_dropped {
            operations.clear();
        }
        self.push_record(RecordEntry { info: info.clone(), operations, are_operations_dropped });
    }

    /// Adds an undo or redo to the record as a transaction of its own (it can't be undone again from there).
    fn note_undo(&mut self, name: &str, by: &Author, changes: &Changes) {
        if changes.is_empty() {
            return;
        }
        let at_ms = crate::author::unix_ms_now();
        let transaction = TransactionId(self.next_transaction);
        self.next_transaction += 1;
        let mut info = TransactionInfo { transaction, author: by.clone(), started_ms: at_ms, ..Default::default() };
        count_command(&mut info, name, at_ms);
        describe_changes(&mut info, changes);
        self.push_record(RecordEntry { info, operations: Vec::new(), are_operations_dropped: false });
    }

    fn push_record(&mut self, entry: RecordEntry) {
        self.record.push_back(entry.info.clone());
        while self.record.len() > record::MAX_RECORD_TRANSACTIONS {
            self.record.pop_front();
        }
        self.unsaved.push(entry);
        // Bounded too: a caller that never saves keeps only the newest.
        let extra = self.unsaved.len().saturating_sub(record::MAX_RECORD_TRANSACTIONS);
        self.unsaved.drain(..extra);
    }

    /// Takes changes made since the baseline into it without a step (after an undo or redo, derived layout).
    fn absorb(&mut self, ws: &Workspace) {
        self.commit(ws);
        self.revision += 1;
    }

    /// Copies what changed from `ws` into the baseline, so it equals `ws` again. Only changed boards are cloned.
    fn commit(&mut self, ws: &Workspace) {
        self.committed.boards.retain(|id, _| ws.boards.contains_key(id));
        for (id, board) in &ws.boards {
            if self.committed.boards.get(id) != Some(board) {
                self.committed.boards.insert(*id, board.clone());
            }
        }
        self.committed.projects = ws.projects.clone();
        self.committed.people = ws.people.clone();
        self.committed.trash = ws.trash.clone();
        self.committed.next_id = ws.next_id;
        self.committed.version = ws.version;
    }

    fn push_step(&mut self, step: Step) {
        self.steps_weight += step.weight;
        self.steps.push_back(step);
        // Keep at least the newest step, even when it alone is over the weight budget.
        while self.steps.len() > 1
            && (self.steps.len() > self.undo_budget.steps || self.steps_weight > self.undo_budget.weight)
        {
            if let Some(oldest) = self.steps.pop_front() {
                self.steps_weight -= oldest.weight;
            }
        }
        self.revision += 1;
    }

    fn record(&mut self, cmd: &Command, stamp: &Stamp) {
        let open = self.open.as_mut().expect("join opens a transaction before recording");
        let transaction = open.info.transaction;
        let json = serde_json::to_value(cmd).unwrap_or_default();
        count_command(&mut open.info, &command_name(&json), stamp.at_ms);
        let id = OperationId(self.next_operation);
        self.next_operation += 1;
        let bytes = json.to_string().len();
        let operation = Operation { id, transaction, stamp: stamp.clone(), command: cmd.clone() };
        self.log.push_back(LoggedOperation { operation, bytes });
        self.log_bytes += bytes;
        // Keep at least the newest operation, even when it alone is over the byte budget.
        while self.log.len() > 1 && (self.log.len() > self.budget.operations || self.log_bytes > self.budget.bytes) {
            if let Some(oldest) = self.log.pop_front() {
                self.log_bytes -= oldest.bytes;
            }
        }
        self.revision += 1;
    }
}

fn report(step: &Step, applied: &history::Applied) -> UndoReport {
    UndoReport {
        transaction: Some(step.info.transaction),
        author: Some(step.info.author.clone()),
        reverted: applied.changes.units.len() + applied.changes.orders.len(),
        kept: applied.kept.clone(),
    }
}

/// A command's name as the history lists it (`item_create`, `board_move_items`): its `type`, and its `op` for a
/// command family. The app's status line names an agent's change with it.
pub fn command_label(command: &Command) -> String {
    match serde_json::to_value(command) {
        Ok(json) => command_name(&json),
        Err(_) => "command".to_owned(),
    }
}

/// A command's name from its JSON: its `type`, and its `op` for a command family (`board_move_items`).
fn command_name(json: &serde_json::Value) -> String {
    let kind = json.get("type").and_then(serde_json::Value::as_str).unwrap_or("command");
    match json.get("op").and_then(serde_json::Value::as_str) {
        Some(op) => format!("{kind}_{op}"),
        None => kind.to_owned(),
    }
}

/// Writes the boards and the first items `changes` touched on `info`.
fn describe_changes(info: &mut TransactionInfo, changes: &Changes) {
    info.boards = changes.boards().into_iter().collect();
    let items = changes.units.iter().filter_map(|change| match change.unit {
        history::Unit::Item { board, item } => Some(TouchedItem { board, item }),
        _ => None,
    });
    info.items = items.take(MAX_TOUCHED_ITEMS).collect();
}

fn count_command(info: &mut TransactionInfo, name: &str, at_ms: u64) {
    info.operation_count += 1;
    info.ended_ms = info.ended_ms.max(at_ms);
    let mut counts: BTreeMap<String, usize> = info.commands.drain(..).map(|count| (count.name, count.count)).collect();
    *counts.entry(name.to_owned()).or_default() += 1;
    let mut sorted: Vec<CommandCount> = counts.into_iter().map(|(name, count)| CommandCount { name, count }).collect();
    sorted.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.cmp(&b.name)));
    info.commands = sorted;
}

#[cfg(test)]
mod tests;

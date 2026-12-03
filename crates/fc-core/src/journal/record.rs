//! The operation record saved with the project (spec §0.4.1), and the board activity read from it (DR10.8,
//! DR16.4.6).
//!
//! ```text
//! <root>/.history/journal.jsonl   one closed transaction per line, oldest first
//! ```
//!
//! - Each line is a [`RecordEntry`]: the transaction's [`TransactionInfo`] (who, when, which commands, which boards
//!   and items) and, while it is recent, its operations with their full commands.
//! - Lines are only appended, so saving costs the new transactions, not the whole record. A crash in the middle of
//!   an append leaves a broken last line; reading skips lines that don't parse.
//! - The record is bounded. [`compact`] keeps the newest [`MAX_RECORD_TRANSACTIONS`] transactions, and the commands
//!   of only the newest [`MAX_RECORD_OPERATION_BYTES`] of them: older transactions keep their summary and lose
//!   their commands (`are_operations_dropped`). It runs when the file passes [`COMPACT_AT_BYTES`], on load and
//!   after an append. A summary is ~200–600 bytes, so a full record is ~5 MB of summaries plus 4 MB of commands.
//! - [`activity`] merges the session's history rows with the saved transactions and filters them by time, author,
//!   kind of change and board.
//!
//! The file functions do blocking I/O; the app calls them off the UI thread or once at start.
// ponytail: transaction ids continue after the highest saved one, per process. Two processes writing the same
// record at once (the app and an offline fc-mcp never do: fc-mcp goes live while the app runs) could repeat an id.
// Sync (DR10.6) will need ids qualified by replica.

use super::{HistoryRow, Operation, TransactionInfo};
use crate::author::Author;
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};

pub const RECORD_FILE: &str = "journal.jsonl";
/// Transactions the record keeps at most, on disk and in memory. A heavy day of work is a few hundred.
pub const MAX_RECORD_TRANSACTIONS: usize = 10_000;
/// Bytes of commands (their JSON) the record keeps, for its newest transactions.
pub const MAX_RECORD_OPERATION_BYTES: usize = 4 * 1024 * 1024;
/// A transaction whose commands pass this (a page pasted many times) is saved with its summary only.
pub const MAX_ENTRY_OPERATION_BYTES: usize = 256 * 1024;
/// The file is compacted when it grows past this.
pub const COMPACT_AT_BYTES: u64 = 16 * 1024 * 1024;
/// Rows `history_list` answers when no limit is given, and the most it answers.
pub const DEFAULT_ACTIVITY_LIMIT: usize = 200;
pub const MAX_ACTIVITY_LIMIT: usize = 2_000;

/// One line of the record.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RecordEntry {
    #[serde(flatten)]
    pub info: TransactionInfo,
    /// Its operations, oldest first; empty once dropped.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub operations: Vec<Operation>,
    /// The commands were too big to keep, or older than the record's command budget.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub are_operations_dropped: bool,
}

pub fn record_path(root: &Path) -> PathBuf {
    root.join(crate::versions::HISTORY_DIR).join(RECORD_FILE)
}

/// The saved transactions, oldest first, without their commands. Compacts the file first when it is over
/// [`COMPACT_AT_BYTES`]. A missing file is an empty record.
pub fn load(root: &Path) -> Result<Vec<TransactionInfo>, String> {
    let path = record_path(root);
    if file_len(&path) > COMPACT_AT_BYTES {
        compact(root)?;
    }
    read(root)
}

/// The saved transactions, oldest first, without compacting (a reader while another process writes).
pub fn read(root: &Path) -> Result<Vec<TransactionInfo>, String> {
    Ok(read_entries(&record_path(root))?.into_iter().map(|entry| entry.info).collect())
}

/// Appends closed transactions, then compacts when the file grew past [`COMPACT_AT_BYTES`].
pub fn append(root: &Path, entries: &[RecordEntry]) -> Result<(), String> {
    if entries.is_empty() {
        return Ok(());
    }
    let path = record_path(root);
    let mut text = String::new();
    for entry in entries {
        text.push_str(&serde_json::to_string(entry).expect("a record entry is always serializable"));
        text.push('\n');
    }
    let write = || -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut file = std::fs::OpenOptions::new().create(true).append(true).open(&path)?;
        // One write per batch, so a reader never sees half of a batch's lines from us.
        file.write_all(text.as_bytes())
    };
    write().map_err(|e| format!("{}: {e}", path.display()))?;
    if file_len(&path) > COMPACT_AT_BYTES {
        compact(root)?;
    }
    Ok(())
}

/// Rewrites the record within its budget (see the module docs), atomically.
pub fn compact(root: &Path) -> Result<(), String> {
    let path = record_path(root);
    let mut entries = read_entries(&path)?;
    trim(&mut entries, MAX_RECORD_TRANSACTIONS, MAX_RECORD_OPERATION_BYTES);
    let mut text = String::new();
    for entry in &entries {
        text.push_str(&serde_json::to_string(entry).expect("a record entry is always serializable"));
        text.push('\n');
    }
    let tmp = path.with_extension("jsonl.tmp");
    let write = || -> std::io::Result<()> {
        std::fs::write(&tmp, text.as_bytes())?;
        std::fs::rename(&tmp, &path)
    };
    write().map_err(|e| {
        // Best effort: the temp file is ours, and the record itself is untouched.
        let _ = std::fs::remove_file(&tmp);
        format!("{}: {e}", path.display())
    })
}

/// Keeps the newest `max_transactions`, and the operations of the newest ones within `max_operation_bytes`.
fn trim(entries: &mut Vec<RecordEntry>, max_transactions: usize, max_operation_bytes: usize) {
    let extra = entries.len().saturating_sub(max_transactions);
    entries.drain(..extra);
    let mut kept_bytes = 0;
    for entry in entries.iter_mut().rev() {
        if entry.operations.is_empty() {
            continue;
        }
        kept_bytes += operations_bytes(&entry.operations);
        if kept_bytes > max_operation_bytes {
            entry.operations.clear();
            entry.are_operations_dropped = true;
        }
    }
}

/// JSON size of operations' commands.
pub(super) fn operations_bytes(operations: &[Operation]) -> usize {
    operations.iter().map(|operation| serde_json::to_string(&operation.command).map_or(0, |json| json.len())).sum()
}

fn read_entries(path: &Path) -> Result<Vec<RecordEntry>, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    // A line that doesn't parse is the tail of an interrupted append, or a line from a newer app; skip it.
    Ok(text.lines().filter_map(|line| serde_json::from_str::<RecordEntry>(line).ok()).collect())
}

fn file_len(path: &Path) -> u64 {
    std::fs::metadata(path).map_or(0, |metadata| metadata.len())
}

// ------------------------------------------------------------------ activity

/// What kind of change a command is, for the activity's filter. Read from the command's name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    /// New items, links, imports, duplicates.
    Create,
    /// Text and other content.
    Edit,
    /// Moves, resizes, layouts, order, walls.
    Arrange,
    /// Colours, fonts, fills and strokes.
    Style,
    /// Deletes and the trash.
    Delete,
    /// Comments and their threads.
    Comment,
    /// Boards and projects: create, rename, move, settings.
    Board,
    /// Undo, redo and restoring a version.
    Undo,
}

impl ChangeKind {
    pub const ALL: [ChangeKind; 8] = [
        ChangeKind::Create,
        ChangeKind::Edit,
        ChangeKind::Arrange,
        ChangeKind::Style,
        ChangeKind::Delete,
        ChangeKind::Comment,
        ChangeKind::Board,
        ChangeKind::Undo,
    ];

    /// The kind of a command from its name (`item_create`, `board_move_items`, `history_undo`).
    // ponytail: read from the name's words rather than an exhaustive match on `Command`, which has ~70 variants
    // in many families; a new command lands in Edit until its name says otherwise.
    pub fn of(command_name: &str) -> ChangeKind {
        let has = |word: &str| command_name.split('_').any(|part| part == word);
        let starts = |prefix: &str| command_name.starts_with(prefix);
        if starts("comment") {
            return ChangeKind::Comment;
        }
        if starts("history_") || command_name == crate::versions::RESTORE_NAME {
            return ChangeKind::Undo;
        }
        if starts("board") || starts("project") {
            return ChangeKind::Board;
        }
        if has("delete") || has("remove") || starts("trash") {
            return ChangeKind::Delete;
        }
        let creates = ["create", "duplicate", "add", "import", "paste"];
        if creates.iter().any(|word| has(word)) {
            return ChangeKind::Create;
        }
        let arranges = ["move", "transform", "reorder", "arrange", "align", "distribute", "layout", "wall", "place"];
        if arranges.iter().any(|word| has(word)) {
            return ChangeKind::Arrange;
        }
        let styles = ["style", "paint", "color", "colour", "typography", "font"];
        if styles.iter().any(|word| has(word)) {
            return ChangeKind::Style;
        }
        ChangeKind::Edit
    }
}

impl TransactionInfo {
    /// The kinds of change its commands are.
    pub fn kinds(&self) -> BTreeSet<ChangeKind> {
        self.commands.iter().map(|command| ChangeKind::of(&command.name)).collect()
    }
}

/// Whose changes the activity shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AuthorFilter {
    /// The person using the app.
    User,
    /// Any agent.
    Agents,
    /// One agent, by its MCP client name ("kiro").
    Agent { client: String },
}

impl AuthorFilter {
    pub fn matches(&self, author: &Author) -> bool {
        match (self, author) {
            (AuthorFilter::User, Author::User) => true,
            (AuthorFilter::Agents, Author::Agent { .. }) => true,
            (AuthorFilter::Agent { client }, Author::Agent { client: by }) => client == by,
            _ => false,
        }
    }
}

/// A time for a filter: milliseconds since the Unix epoch, or a UTC date `2026-12-01` (its start) or date and time
/// `2026-12-01T14:30` (a trailing `Z` is accepted).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "TimeArg", into = "u64")]
pub struct TimePoint {
    pub unix_ms: u64,
}

/// What a [`TimePoint`] accepts.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum TimeArg {
    /// Milliseconds since the Unix epoch.
    UnixMs(u64),
    /// `YYYY-MM-DD` or `YYYY-MM-DDTHH:MM` (UTC).
    Text(String),
}

impl From<TimePoint> for u64 {
    fn from(point: TimePoint) -> u64 {
        point.unix_ms
    }
}

impl TryFrom<TimeArg> for TimePoint {
    type Error = String;

    fn try_from(arg: TimeArg) -> Result<Self, String> {
        match arg {
            TimeArg::UnixMs(unix_ms) => Ok(TimePoint { unix_ms }),
            TimeArg::Text(text) => parse_utc(&text)
                .map(|unix_ms| TimePoint { unix_ms })
                .ok_or_else(|| format!("{text:?} is not a time: use YYYY-MM-DD, YYYY-MM-DDTHH:MM or milliseconds")),
        }
    }
}

/// Milliseconds of a UTC `YYYY-MM-DD` or `YYYY-MM-DDTHH:MM[Z]`.
fn parse_utc(text: &str) -> Option<u64> {
    const MS_PER_MINUTE: i64 = 60_000;
    const MS_PER_DAY: i64 = 86_400_000;
    let text = text.trim().strip_suffix('Z').unwrap_or(text.trim());
    if !text.is_ascii() {
        return None;
    }
    let (date, time) = match text.split_once('T') {
        Some((date, time)) => (date, Some(time)),
        None => (text, None),
    };
    let days = crate::kinds::todo::dates::days_from_date(date)?;
    let minutes = match time {
        Some(time) if crate::kinds::is_time(time) => {
            let hours: i64 = time[0..2].parse().ok()?;
            let minutes: i64 = time[3..5].parse().ok()?;
            hours * 60 + minutes
        }
        Some(_) => return None,
        None => 0,
    };
    u64::try_from(days * MS_PER_DAY + minutes * MS_PER_MINUTE).ok()
}

/// Which transactions the activity shows (History › Changes filters, `history_list`). Every field narrows.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ActivityFilter {
    /// Only transactions that ended at or after this time ("since X").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<TimeArg>")]
    pub since: Option<TimePoint>,
    /// Only transactions that started before this time ("until Y"; with `since`, "between X and Y").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<TimeArg>")]
    pub until: Option<TimePoint>,
    /// Only the user's, any agent's, or one agent's changes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<AuthorFilter>,
    /// Only transactions with at least one change of these kinds.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kinds: Vec<ChangeKind>,
    /// Only transactions that changed this board.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub board: Option<BoardId>,
    /// Rows at most, newest first (default 200, at most 2 000).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
}

impl ActivityFilter {
    pub fn matches(&self, info: &TransactionInfo) -> bool {
        let is_after_since = self.since.is_none_or(|since| info.ended_ms >= since.unix_ms);
        let is_before_until = self.until.is_none_or(|until| info.started_ms < until.unix_ms);
        let is_author = self.author.as_ref().is_none_or(|author| author.matches(&info.author));
        let is_kind = self.kinds.is_empty() || info.kinds().iter().any(|kind| self.kinds.contains(kind));
        let is_board = self.board.is_none_or(|board| info.boards.contains(&board));
        is_after_since && is_before_until && is_author && is_kind && is_board
    }

    fn limit(&self) -> usize {
        self.limit.unwrap_or(DEFAULT_ACTIVITY_LIMIT).min(MAX_ACTIVITY_LIMIT)
    }
}

/// The session's history rows and the saved transactions as one list, newest first, filtered. A transaction in
/// both is the session's row (it can be undone); saved ones from earlier sessions can't be undone here.
pub fn activity<'a>(
    session: Vec<HistoryRow>,
    saved: impl DoubleEndedIterator<Item = &'a TransactionInfo>,
    filter: &ActivityFilter,
) -> Vec<HistoryRow> {
    let in_session: HashSet<_> = session.iter().map(|row| row.info.transaction).collect();
    let earlier = saved.rev().filter(|info| !in_session.contains(&info.transaction)).map(|info| HistoryRow {
        info: info.clone(),
        is_undone: false,
        is_open: false,
        is_undoable: false,
    });
    let mut rows: Vec<HistoryRow> = session.into_iter().chain(earlier).filter(|row| filter.matches(&row.info)).collect();
    // The open row first, then by time, newest first.
    rows.sort_by(|a, b| {
        b.is_open.cmp(&a.is_open).then(b.info.ended_ms.cmp(&a.info.ended_ms)).then(b.info.transaction.cmp(&a.info.transaction))
    });
    rows.truncate(filter.limit());
    rows
}

#[cfg(test)]
mod tests;

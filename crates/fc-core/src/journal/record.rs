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
//!   an append leaves a broken last line; reading skips lines that don't parse, and the next append starts on a
//!   new line so it isn't glued to the broken one. An append isn't flushed to the disk (the project's own save is,
//!   once a second at most): a power cut can lose the newest transactions of the record, never corrupt it.
//! - Reading needs only a line's summary, so a command this version doesn't know (a renamed or removed `Command`
//!   variant, or one from a newer app) never makes a line unreadable: [`read`] doesn't look at the commands, and
//!   [`compact`] keeps their text as it was.
//! - The record is bounded. [`compact`] keeps the newest [`MAX_RECORD_TRANSACTIONS`] transactions, and the commands
//!   of only the newest [`MAX_RECORD_OPERATION_BYTES`] of them: older transactions keep their summary and lose
//!   their commands (`are_operations_dropped`). It runs when the file passes [`COMPACT_AT_BYTES`], on load and
//!   after an append. A summary is ~200–600 bytes, so a full record is ~5 MB of summaries plus 4 MB of commands.
//! - [`activity`] merges the session's history rows with the saved transactions and filters them by time, author,
//!   kind of change and board.
//!
//! The file functions do blocking I/O; the app calls them off the UI thread or once at start.
// ponytail: transaction ids continue after the highest saved one, per process. Two offline fc-mcp servers on one
// project can both write transaction 7: the activity tells transactions apart by id, author and start time
// ([`identity`]) rather than by id alone, so neither is hidden. Sync (DR10.6) will need ids qualified by replica.

use super::{HistoryRow, Operation, TransactionInfo};
use crate::author::Author;
use crate::ids::TransactionId;
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use std::io::{Read, Seek, SeekFrom, Write};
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

/// The saved transactions, oldest first, without compacting (a reader while another process writes). Only each
/// line's summary is parsed: its commands are skipped, whatever they hold.
pub fn read(root: &Path) -> Result<Vec<TransactionInfo>, String> {
    let text = read_text(&record_path(root))?;
    // A line that doesn't parse is the tail of an interrupted append; skip it.
    Ok(text.lines().filter_map(|line| serde_json::from_str::<TransactionInfo>(line).ok()).collect())
}

/// Appends closed transactions, then compacts when the file grew past [`COMPACT_AT_BYTES`].
pub fn append(root: &Path, entries: &[RecordEntry]) -> Result<(), String> {
    if entries.is_empty() {
        return Ok(());
    }
    let path = record_path(root);
    let mut text = String::new();
    // A crash in the middle of an earlier append left a line without its end: close it first, so the first new
    // transaction doesn't become the tail of that broken line.
    if ends_mid_line(&path) {
        text.push('\n');
    }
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
        // ponytail: no flush here. One per batch took ~250 ms on a busy disk and delays the project's own save that
        // follows on the same thread; the cost of leaving it out is the newest transactions after a power cut.
        file.write_all(text.as_bytes())
    };
    write().map_err(|e| format!("{}: {e}", path.display()))?;
    if file_len(&path) > COMPACT_AT_BYTES {
        compact(root)?;
    }
    Ok(())
}

/// Rewrites the record within its budget (see the module docs), atomically. Lines whose summary can be read are
/// kept; a line that can't (a broken tail) goes. Call it with the project's lock held when another process may
/// append: the file is read and replaced as a whole.
pub fn compact(root: &Path) -> Result<(), String> {
    let path = record_path(root);
    let mut lines = read_lines(&path)?;
    trim(&mut lines, MAX_RECORD_TRANSACTIONS, MAX_RECORD_OPERATION_BYTES);
    let mut text = String::new();
    for line in &lines {
        text.push_str(&line.text);
        text.push('\n');
    }
    let tmp = path.with_extension("jsonl.tmp");
    let write = || -> std::io::Result<()> {
        let mut file = std::fs::File::create(&tmp)?;
        file.write_all(text.as_bytes())?;
        // On disk before the rename, like `project::save`: a power cut must not leave the record empty, because the
        // rename reached the disk before the text did.
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp, &path)
    };
    write().map_err(|e| {
        // Best effort: the temp file is ours, and the record itself is untouched.
        let _ = std::fs::remove_file(&tmp);
        format!("{}: {e}", path.display())
    })
}

/// One line of the file as it was written, with only what compaction needs read from it.
struct SavedLine {
    info: TransactionInfo,
    text: String,
    has_operations: bool,
    /// JSON size of its operations' commands, as [`operations_bytes`] measures them.
    command_bytes: usize,
}

/// The operations of a line, only to size their commands. A command is read as a [`serde_json::Value`], so a
/// variant this version doesn't know still counts.
#[derive(Default, Deserialize)]
struct StoredOperations {
    #[serde(default)]
    operations: Vec<StoredOperation>,
}

#[derive(Deserialize)]
struct StoredOperation {
    #[serde(default)]
    command: serde_json::Value,
}

impl SavedLine {
    /// `None` when the summary can't be read.
    fn parse(line: &str) -> Option<SavedLine> {
        let info = serde_json::from_str::<TransactionInfo>(line).ok()?;
        let stored: StoredOperations = serde_json::from_str(line).unwrap_or_default();
        let command_bytes = stored.operations.iter().map(|operation| operation.command.to_string().len()).sum();
        Some(SavedLine { info, text: line.to_string(), has_operations: !stored.operations.is_empty(), command_bytes })
    }

    /// Keeps the summary, drops the commands.
    fn drop_operations(&mut self) {
        let entry = RecordEntry { info: self.info.clone(), operations: Vec::new(), are_operations_dropped: true };
        self.text = serde_json::to_string(&entry).expect("a record entry is always serializable");
        self.has_operations = false;
        self.command_bytes = 0;
    }
}

/// Keeps the newest `max_transactions`, and the commands of the newest ones within `max_command_bytes`.
fn trim(lines: &mut Vec<SavedLine>, max_transactions: usize, max_command_bytes: usize) {
    let extra = lines.len().saturating_sub(max_transactions);
    lines.drain(..extra);
    let mut kept_bytes = 0;
    for line in lines.iter_mut().rev() {
        if !line.has_operations {
            continue;
        }
        kept_bytes += line.command_bytes;
        if kept_bytes > max_command_bytes {
            line.drop_operations();
        }
    }
}

/// JSON size of operations' commands.
pub(super) fn operations_bytes(operations: &[Operation]) -> usize {
    operations.iter().map(|operation| serde_json::to_string(&operation.command).map_or(0, |json| json.len())).sum()
}

fn read_lines(path: &Path) -> Result<Vec<SavedLine>, String> {
    // A line without a readable summary is the tail of an interrupted append; skip it.
    Ok(read_text(path)?.lines().filter_map(SavedLine::parse).collect())
}

/// The file's text; a missing file is an empty record.
fn read_text(path: &Path) -> Result<String, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// The file ends in the middle of a line (a crash while appending).
fn ends_mid_line(path: &Path) -> bool {
    let Ok(mut file) = std::fs::File::open(path) else { return false };
    let mut last = [0_u8; 1];
    // An empty file has no last byte: the seek fails.
    file.seek(SeekFrom::End(-1)).is_ok() && file.read_exact(&mut last).is_ok() && last[0] != b'\n'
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
    /// Boards and projects: create, rename, move, settings, and items sent to another board (`board_move_items`).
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

    /// The kind of a command from its name (`item_create`, `history_undo`). A name starting with `board` is a
    /// Board change, `board_move_items` too, whatever else its words say.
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

/// What tells one transaction from another: its id, author and start time. Ids alone can repeat when two
/// processes wrote the same record, but those transactions differ in author or time.
pub(super) fn identity(info: &TransactionInfo) -> (TransactionId, &Author, u64) {
    (info.transaction, &info.author, info.started_ms)
}

/// The session's history rows and the saved transactions as one list, newest first, filtered. A transaction in
/// both is the session's row (it can be undone); saved ones from earlier sessions can't be undone here. A
/// transaction saved twice shows once. The record holds thousands of transactions, so only the ones that pass the
/// filter and fit the limit are copied.
pub fn activity<'a>(
    session: Vec<HistoryRow>,
    saved: impl DoubleEndedIterator<Item = &'a TransactionInfo>,
    filter: &ActivityFilter,
) -> Vec<HistoryRow> {
    let limit = filter.limit();
    let mut seen: HashSet<_> = session.iter().map(|row| identity(&row.info)).collect();
    let mut earlier: Vec<&TransactionInfo> =
        saved.rev().filter(|info| seen.insert(identity(info)) && filter.matches(info)).collect();
    // Past `limit` saved ones nothing can reach the final list, which is cut at `limit` in the same order.
    earlier.sort_by(|a, b| newest_first(a, b));
    earlier.truncate(limit);
    let earlier = earlier.into_iter().map(|info| HistoryRow {
        info: info.clone(),
        is_undone: false,
        is_open: false,
        is_undoable: false,
    });
    let in_session = session.into_iter().filter(|row| filter.matches(&row.info));
    let mut rows: Vec<HistoryRow> = in_session.chain(earlier).collect();
    // The open row first, then by time, newest first.
    rows.sort_by(|a, b| b.is_open.cmp(&a.is_open).then_with(|| newest_first(&a.info, &b.info)));
    rows.truncate(limit);
    rows
}

/// Newest first: by when it ended, then by id.
fn newest_first(a: &TransactionInfo, b: &TransactionInfo) -> std::cmp::Ordering {
    b.ended_ms.cmp(&a.ended_ms).then(b.transaction.cmp(&a.transaction))
}

#[cfg(test)]
mod tests;

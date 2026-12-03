//! Offline mode: edit the project folder directly when the app isn't running.
//!
//! Every mutation takes `<project>/.lock`, reloads `workspace.json` if someone else changed it,
//! applies the change and saves atomically with `project::save`. Changes go through an in-process
//! [`Journal`]: each call is recorded, and the calls of one agent turn undo together. The journal's
//! undo history is reset whenever the file changed behind our back.
//!
//! Closed transactions are appended to the project's operation record (`.history/journal.jsonl`,
//! `fc_core::journal::record`) after every change and when the server stops, and the record is loaded with the
//! project, so `history_list` answers for earlier sessions too.

use fc_core::author::Author;
use fc_core::command::{Command, Outcome};
use fc_core::ids::TransactionId;
use fc_core::journal::record::{self, ActivityFilter};
use fc_core::journal::{HistoryRow, Journal, TransactionKey, UndoReport};
use fc_core::versions::{self, VersionInfo, VersionReason, VersionRestore};
use fc_core::{BoardId, Stamp, Workspace, project};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

pub const LOCK_FILE: &str = ".lock";
const LOCK_WAIT: Duration = Duration::from_secs(2);
const LOCK_STALE: Duration = Duration::from_secs(30);

/// What `workspace.json` looked like when we last read or wrote it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FileStamp {
    modified: Option<SystemTime>,
    len: u64,
}

fn stamp(root: &Path) -> Option<FileStamp> {
    let m = std::fs::metadata(project::workspace_path(root)).ok()?;
    Some(FileStamp { modified: m.modified().ok(), len: m.len() })
}

struct Cached {
    ws: Workspace,
    journal: Journal,
    stamp: Option<FileStamp>,
    /// The agent turn a version was saved before, so a big turn gets one version, not one per call.
    snapshot_taken_for: Option<TransactionId>,
}

pub struct Store {
    root: PathBuf,
    cache: Option<Cached>,
}

impl Store {
    pub fn new(root: PathBuf) -> Self {
        Store { root, cache: None }
    }

    /// Loads the workspace if we have none yet or the file changed since our last read/save. For callers that
    /// don't hold the lock: they never compact the record, and the record they save goes in under the lock.
    fn sync(&mut self) -> Result<&mut Cached, String> {
        self.sync_with(false)
    }

    /// [`Store::sync`] for a caller that holds the lock, which may also compact and append to the record.
    fn sync_locked(&mut self) -> Result<&mut Cached, String> {
        self.sync_with(true)
    }

    fn sync_with(&mut self, holds_lock: bool) -> Result<&mut Cached, String> {
        let now = stamp(&self.root);
        let fresh = self.cache.as_ref().is_some_and(|c| c.stamp == now);
        if !fresh {
            let ws = project::load(&self.root)?.unwrap_or_default();
            if let Some(old) = self.cache.as_mut() {
                eprintln!("fc-mcp: workspace.json changed on disk; reloaded it and cleared undo history");
                old.journal.end_turn(&old.ws);
                if holds_lock {
                    save_record(&self.root, &mut old.journal);
                } else {
                    save_record_locking(&self.root, &mut old.journal);
                }
            }
            let mut journal = Journal::new(&ws);
            // `load` compacts a big record, which replaces the file: only with the lock.
            let saved = if holds_lock { record::load(&self.root) } else { record::read(&self.root) };
            match saved {
                Ok(saved) => journal.load_record(saved),
                // The record is history, not the project: a broken one must not stop the agent's work.
                Err(e) => eprintln!("fc-mcp: could not read the operation record: {e}"),
            }
            self.cache = Some(Cached { journal, ws, stamp: now, snapshot_taken_for: None });
        }
        Ok(self.cache.as_mut().expect("just set"))
    }

    pub fn read<T>(&mut self, f: impl FnOnce(&Workspace) -> Result<T, String>) -> Result<T, String> {
        let c = self.sync()?;
        f(&c.ws)
    }

    /// Applies every command (or none, on error) in the transaction `key`, and saves.
    pub fn apply(&mut self, cmds: &[Command], by: &Stamp, key: TransactionKey) -> Result<Vec<Outcome>, String> {
        let _lock = Lock::take(&self.root)?;
        let root = self.root.clone();
        let c = self.sync_locked()?;
        let before = c.ws.clone();
        let outcomes = c.journal.apply_all(&mut c.ws, cmds, by, key).map_err(|e| e.to_string())?;
        Store::snapshot_before_big_turn(&root, c, by);
        if let Err(e) = project::save(&root, &c.ws) {
            // Keep the cache, the journal and the file in agreement: drop the unsaved change.
            c.ws = before;
            c.journal.reset(&c.ws);
            return Err(e);
        }
        c.stamp = stamp(&root);
        save_record(&root, &mut c.journal);
        Ok(outcomes)
    }

    /// Ends the open transaction, so the next change is a new undo step.
    pub fn end_turn(&mut self) -> Result<(), String> {
        let root = self.root.clone();
        let c = self.sync()?;
        c.journal.end_turn(&c.ws);
        save_record_locking(&root, &mut c.journal);
        Ok(())
    }

    /// Undo (`redo == false`) or redo of `author`'s own last transaction. The report says what changed back and
    /// what was kept because someone changed it since.
    pub fn step(&mut self, redo: bool, author: &Author) -> Result<UndoReport, String> {
        self.change_history(|ws, journal| {
            let report = if redo { journal.redo_own(ws, author) } else { journal.undo_own(ws, author) };
            Ok(report)
        })
    }

    /// Undoes one transaction by id, whoever made it.
    pub fn undo_transaction(&mut self, transaction: TransactionId, by: &Author) -> Result<UndoReport, String> {
        self.change_history(|ws, journal| journal.undo_transaction(ws, transaction, by).map_err(|e| e.to_string()))
    }

    /// The transactions this server recorded since it last loaded the project, newest first.
    pub fn history(&mut self) -> Result<Vec<HistoryRow>, String> {
        let c = self.sync()?;
        Ok(c.journal.history())
    }

    /// The activity: this server's history and the project's saved record, newest first, filtered.
    pub fn activity(&mut self, filter: &ActivityFilter) -> Result<Vec<HistoryRow>, String> {
        let c = self.sync()?;
        Ok(c.journal.activity(filter))
    }

    /// Saves the project, or just `board`, as a named version.
    pub fn version_save(&mut self, name: &str, board: Option<BoardId>, by: &Stamp) -> Result<VersionInfo, String> {
        let _lock = Lock::take(&self.root)?;
        let root = self.root.clone();
        let c = self.sync_locked()?;
        versions::save_scoped(&root, &c.ws, board, name, VersionReason::Named, by)
    }

    /// Restores a version in the transaction `key`, after saving the project as it is as an automatic version.
    /// Returns the boards the version's content is in afterwards (the new copies for a duplicate).
    pub fn version_restore(
        &mut self,
        restore: &VersionRestore,
        by: &Stamp,
        key: TransactionKey,
    ) -> Result<Vec<BoardId>, String> {
        let version = versions::load(&self.root, restore.version)?;
        let root = self.root.clone();
        let _lock = Lock::take(&root)?;
        let c = self.sync_locked()?;
        versions::save(&root, &c.ws, "", VersionReason::BeforeRestore, by)?;
        let before = c.ws.clone();
        let restored = |ws: &mut Workspace| versions::restore(ws, &version, restore);
        let boards =
            c.journal.apply_change(&mut c.ws, versions::RESTORE_NAME, by, key, restored).map_err(|e| e.to_string())?;
        if let Err(e) = project::save(&root, &c.ws) {
            c.ws = before;
            c.journal.reset(&c.ws);
            return Err(e);
        }
        c.stamp = stamp(&root);
        save_record(&root, &mut c.journal);
        Ok(boards)
    }

    /// Saves the project as it was before the open agent turn when the turn is big (`versions::BIG_TURN_OPERATIONS`
    /// or a delete), once per turn. Called with the lock held.
    fn snapshot_before_big_turn(root: &Path, c: &mut Cached, by: &Stamp) {
        let Some(open) = c.journal.open_transaction() else { return };
        if c.snapshot_taken_for == Some(open) {
            return;
        }
        let Some(client) = versions::wants_snapshot_before_turn(&c.journal) else { return };
        c.snapshot_taken_for = Some(open);
        let reason = VersionReason::BeforeAgentTurn { client };
        // A failed snapshot must not fail the agent's change: say so in the log and go on.
        if let Err(e) = versions::save(root, c.journal.before_open_transaction(), "", reason, by) {
            eprintln!("fc-mcp: could not save a version before the turn: {e}");
        }
    }

    /// Runs an undo-like change under the lock and saves it.
    fn change_history(
        &mut self,
        change: impl FnOnce(&mut Workspace, &mut Journal) -> Result<UndoReport, String>,
    ) -> Result<UndoReport, String> {
        let _lock = Lock::take(&self.root)?;
        let root = self.root.clone();
        let c = self.sync_locked()?;
        let before = c.ws.clone();
        let report = change(&mut c.ws, &mut c.journal)?;
        if c.ws == before {
            return Ok(report);
        }
        if let Err(e) = project::save(&root, &c.ws) {
            // Keep history and file in agreement: forget the steps rather than lie about them.
            c.ws = before;
            c.journal.reset(&c.ws);
            return Err(e);
        }
        c.stamp = stamp(&root);
        save_record(&root, &mut c.journal);
        Ok(report)
    }
}

impl Drop for Store {
    /// The server stops: the open turn closes and joins the record, so it isn't lost.
    fn drop(&mut self) {
        if let Some(c) = self.cache.as_mut() {
            c.journal.end_turn(&c.ws);
            save_record_locking(&self.root, &mut c.journal);
        }
    }
}

/// [`save_record`] for a caller that doesn't hold the lock. Appending and compacting the record read and replace
/// the file, so two servers on one project would clobber each other without it. If the project stays busy the
/// transactions stay in the journal for the next try.
fn save_record_locking(root: &Path, journal: &mut Journal) {
    if !journal.has_unsaved() {
        return;
    }
    match Lock::take(root) {
        Ok(_lock) => save_record(root, journal),
        Err(e) => eprintln!("fc-mcp: could not save the operation record: {e}"),
    }
}

/// Appends the journal's newly closed transactions to the project's record. The caller holds the lock. A failure
/// is logged, not returned: the change itself is saved, and the record is its history.
fn save_record(root: &Path, journal: &mut Journal) {
    if !journal.has_unsaved() {
        return;
    }
    if let Err(e) = record::append(root, &journal.take_unsaved()) {
        eprintln!("fc-mcp: could not save the operation record: {e}");
    }
}

/// `<project>/.lock`, held while we read-modify-write the project. Removed on drop.
#[derive(Debug)]
struct Lock(PathBuf);

impl Lock {
    fn take(root: &Path) -> Result<Lock, String> {
        use std::io::Write;
        std::fs::create_dir_all(root).map_err(|e| format!("{}: {e}", root.display()))?;
        let path = root.join(LOCK_FILE);
        let deadline = Instant::now() + LOCK_WAIT;
        loop {
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(mut f) => {
                    let _ = writeln!(f, "fc-mcp pid {}", std::process::id());
                    return Ok(Lock(path));
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    if is_stale(&path) {
                        eprintln!("fc-mcp: removing stale lock {}", path.display());
                        let _ = std::fs::remove_file(&path);
                        continue;
                    }
                    if Instant::now() >= deadline {
                        return Err(format!("the project is busy: {} is held by another process; try again", path.display()));
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(e) => return Err(format!("{}: {e}", path.display())),
            }
        }
    }
}

fn is_stale(path: &Path) -> bool {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|age| age > LOCK_STALE)
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lock_is_exclusive_and_released() {
        let dir = tempfile::tempdir().unwrap();
        let a = Lock::take(dir.path()).unwrap();
        assert!(dir.path().join(LOCK_FILE).exists());
        let t = Instant::now();
        assert!(Lock::take(dir.path()).unwrap_err().contains("busy"));
        assert!(t.elapsed() >= LOCK_WAIT);
        drop(a);
        assert!(!dir.path().join(LOCK_FILE).exists());
        drop(Lock::take(dir.path()).unwrap());
    }

    #[test]
    fn the_record_is_appended_only_under_the_lock_and_kept_for_later_when_the_project_is_busy() {
        use fc_core::command::ItemCreate;
        use fc_core::{ItemKind, V2};
        let dir = tempfile::tempdir().unwrap();
        let mut ws = Workspace::default();
        let board = ws.add_project("Manor");
        let mut journal = Journal::new(&ws);
        let create = Command::ItemCreate(ItemCreate {
            board,
            kind: ItemKind::Note { text: "a".into() },
            pos: Some(V2::ZERO),
            size: None,
            name: None,
            wall: None,
            index: None,
        });
        let by = Stamp::new(Author::User, 1_000);
        journal.apply(&mut ws, &create, &by, TransactionKey::Gesture).unwrap();
        journal.end_turn(&ws);

        let other_server = Lock::take(dir.path()).unwrap();
        save_record_locking(dir.path(), &mut journal);
        assert!(journal.has_unsaved(), "a busy project keeps the transaction for the next try");
        assert!(record::read(dir.path()).unwrap().is_empty());
        drop(other_server);

        save_record_locking(dir.path(), &mut journal);
        assert!(!journal.has_unsaved());
        assert_eq!(record::read(dir.path()).unwrap().len(), 1);
        assert!(!dir.path().join(LOCK_FILE).exists(), "the lock is released");
    }
    #[test]
    fn stale_lock_is_taken_over() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(LOCK_FILE);
        let f = std::fs::File::create(&path).unwrap();
        f.set_modified(SystemTime::now() - Duration::from_secs(60)).unwrap();
        drop(f);
        let t = Instant::now();
        let lock = Lock::take(dir.path()).unwrap();
        assert!(t.elapsed() < LOCK_WAIT);
        drop(lock);
    }
}

//! Saving the project off the UI thread (code-style §6.4).
//!
//! - The app marks itself unsaved after every change. Once per frame, [`Autosave::send`] hands a snapshot of the
//!   workspace to one save thread, at most every [`SAVE_INTERVAL`]: a burst of changes (an agent building a board
//!   over live MCP, a long drag) is written once a second instead of once per command. The first change after a
//!   quiet spell goes out right away.
//! - The save thread writes only the newest snapshot waiting for it (`project::save`: JSON, fsync, rename), so the
//!   UI thread pays for the clone and nothing else.
//! - [`Autosave::flush`] writes the newest state and waits for it (Ctrl+S). [`Autosave::finish`] writes what is
//!   queued and stops the thread (closing the window). Every write goes through the one thread, because two writers
//!   would share `workspace.json.tmp`.
//! - The operation record (`fc_core::journal::record`) goes through the same thread: [`Autosave::append_record`]
//!   queues the transactions the journal closed, and the thread appends them to `.history/journal.jsonl`. A record
//!   that fails to write is logged, not reported: it is the project's history, and the project itself is saved.
//! - Every write holds the project lock (`<project>/.lock`, `fc_core::project::ProjectLock`), the one an offline
//!   `fc-mcp` takes around its own save, so the two never write `workspace.json.tmp` or the record at once. When
//!   the lock stays taken for [`fc_core::project`]'s wait, the snapshot's write fails like any other (reported, and
//!   retried by the next save) and the record's transactions wait for the next write.
//! - The small files only this computer reads ([`LocalFile`]: where the person left the project, the reminders
//!   already shown) go through the same thread, without the lock, since `fc-mcp` never writes them:
//!   [`Autosave::write_local`] queues the whole text and the newest one of each file wins. [`Autosave::finish`]
//!   waits for the thread, so the last write before quitting is on disk when the window closes.
//! - A failed write is reported by [`Autosave::take_failure`]; the app marks itself unsaved again, so the next
//!   frame past the interval retries.
//! - A project the app couldn't open (a newer build's file, a broken one) is never written over:
//!   [`Autosave::refuse_writes`] turns automatic saves into nothing and Ctrl+S into an error that says why.

use fc_core::journal::record::{self, RecordEntry};
use fc_core::project::ProjectLock;
use fc_core::{Workspace, project, view_state};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Least time between two automatic saves: the longest a change waits to reach the disk.
pub const SAVE_INTERVAL: Duration = Duration::from_secs(1);

/// What the project lock's file says holds it while this window writes.
pub const LOCK_HOLDER: &str = "modde";

/// What the save thread is asked to write.
enum Job {
    /// A snapshot of the project, numbered so `flush` knows when its own one has landed.
    Snapshot { generation: u64, ws: Workspace },
    /// Closed transactions to append to the operation record.
    Record(Vec<RecordEntry>),
    /// The whole text of a small local file; a newer text of the same file replaces it.
    Local { file: LocalFile, text: String },
}

/// A small file in the project folder that only this computer reads: it is not shared data, no Command writes it,
/// and a sync must leave it out. A missing or broken one reads as empty.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LocalFile {
    /// `view-state.json`: the board and camera the person left each project at, their recent boards and the boards
    /// they locked (`resume.rs`).
    ViewState,
    /// `.history/reminders-shown.json`: the reminders already shown (`reminders/shown.rs`).
    RemindersShown,
}

impl LocalFile {
    fn name(self) -> &'static str {
        match self {
            LocalFile::ViewState => view_state::VIEW_STATE_FILE,
            LocalFile::RemindersShown => crate::reminders::shown::SHOWN_FILE,
        }
    }

    /// Writes `text` as this file of the project in `root`, replacing it whole.
    fn write(self, root: &Path, text: &str) -> std::io::Result<()> {
        match self {
            LocalFile::ViewState => view_state::write(root, text),
            LocalFile::RemindersShown => crate::reminders::shown::write(root, text),
        }
    }
}

/// The save thread's report on one write.
struct Written {
    generation: u64,
    result: Result<(), String>,
}

pub struct Autosave {
    root: PathBuf,
    /// `None` once [`Autosave::finish`] ran, or if the save thread couldn't start (then writes happen inline).
    jobs: Option<Sender<Job>>,
    written: Receiver<Written>,
    worker: Option<JoinHandle<()>>,
    /// Number of the last snapshot sent.
    sent: u64,
    last_sent_at: Option<Instant>,
    /// The newest failure not yet shown.
    failure: Option<String>,
    /// Why this folder must not be written (the app couldn't read its project), if so.
    refusal: Option<String>,
}

impl Autosave {
    pub fn start(root: PathBuf) -> Self {
        let (jobs, inbox) = mpsc::channel::<Job>();
        let (report, written) = mpsc::channel::<Written>();
        let thread_root = root.clone();
        let worker = std::thread::Builder::new()
            .name("fc-autosave".to_owned())
            .spawn(move || save_loop(&thread_root, &inbox, &report))
            .ok();
        let jobs = worker.as_ref().map(|_| jobs);
        Autosave { root, jobs, written, worker, sent: 0, last_sent_at: None, failure: None, refusal: None }
    }

    /// How long to wait before the next automatic save may go out, or `None` if it may go now.
    pub fn wait_before_next(&self, now: Instant) -> Option<Duration> {
        let last = self.last_sent_at?;
        SAVE_INTERVAL.checked_sub(now.saturating_duration_since(last)).filter(|wait| !wait.is_zero())
    }

    /// Never writes the folder again: what is in it couldn't be read, so saving would replace it with what the
    /// window shows instead. Automatic saves become nothing; [`Autosave::flush`] returns `reason`.
    pub fn refuse_writes(&mut self, reason: String) {
        self.refusal = Some(reason);
    }

    /// Queues `ws` to be written. Returns its generation, for [`Autosave::flush`].
    pub fn send(&mut self, ws: Workspace, now: Instant) -> u64 {
        self.sent += 1;
        self.last_sent_at = Some(now);
        if self.refusal.is_some() {
            return self.sent;
        }
        let generation = self.sent;
        let Some(jobs) = &self.jobs else {
            self.record(Written { generation, result: write_locked(&self.root, &mut Vec::new(), Some(&ws)) });
            return generation;
        };
        if let Err(mpsc::SendError(Job::Snapshot { ws, .. })) = jobs.send(Job::Snapshot { generation, ws }) {
            // The save thread is gone (it panicked): write here rather than lose the change.
            self.jobs = None;
            self.record(Written { generation, result: write_locked(&self.root, &mut Vec::new(), Some(&ws)) });
        }
        generation
    }

    /// Queues closed transactions for the operation record. Nothing is written for a folder that must not be
    /// written (see [`Autosave::refuse_writes`]).
    pub fn append_record(&mut self, entries: Vec<RecordEntry>) {
        if entries.is_empty() || self.refusal.is_some() {
            return;
        }
        let Some(jobs) = &self.jobs else {
            append_now(&self.root, entries);
            return;
        };
        if let Err(mpsc::SendError(Job::Record(entries))) = jobs.send(Job::Record(entries)) {
            self.jobs = None;
            append_now(&self.root, entries);
        }
    }

    /// Queues the whole `text` of a local file. Only the newest text of each file is written, and nothing for a
    /// folder that must not be written (see [`Autosave::refuse_writes`]): the view state of a project the app
    /// couldn't open would otherwise be replaced by the sample's.
    pub fn write_local(&mut self, file: LocalFile, text: String) {
        if self.refusal.is_some() {
            return;
        }
        let Some(jobs) = &self.jobs else {
            write_local_logged(&self.root, file, &text);
            return;
        };
        if let Err(mpsc::SendError(Job::Local { file, text })) = jobs.send(Job::Local { file, text }) {
            self.jobs = None;
            write_local_logged(&self.root, file, &text);
        }
    }

    /// Writes `ws` and waits until it is on disk.
    pub fn flush(&mut self, ws: Workspace) -> Result<(), String> {
        if let Some(reason) = &self.refusal {
            return Err(format!("not saved, the project on disk couldn't be opened: {reason}"));
        }
        let generation = self.send(ws, Instant::now());
        if self.jobs.is_none() {
            return self.failure.take().map_or(Ok(()), Err);
        }
        while let Ok(written) = self.written.recv() {
            let landed = written.generation >= generation;
            let result = written.result.clone();
            self.record(written);
            if landed {
                self.failure = None;
                return result;
            }
        }
        // The thread stopped (it panicked) before reporting ours; later saves happen inline.
        self.jobs = None;
        Err("the save thread stopped before the save was confirmed".to_owned())
    }

    /// The newest save failure since the last call, if any.
    pub fn take_failure(&mut self) -> Option<String> {
        while let Ok(written) = self.written.try_recv() {
            self.record(written);
        }
        self.failure.take()
    }

    /// Writes everything queued, local files included, and stops the save thread. Later saves happen inline.
    pub fn finish(&mut self) {
        self.jobs = None;
        if let Some(worker) = self.worker.take() {
            // A panic on the save thread already lost that one write; there is nothing left to do with it.
            let _ = worker.join();
        }
    }

    fn record(&mut self, written: Written) {
        if let Err(error) = written.result {
            self.failure = Some(error);
        }
    }
}

impl Drop for Autosave {
    fn drop(&mut self) {
        self.finish();
    }
}

/// The save thread: waits for a job, takes everything queued behind it, writes the newest snapshot, the closed
/// transactions and the newest text of each local file, and reports the snapshot.
fn save_loop(root: &Path, inbox: &Receiver<Job>, report: &Sender<Written>) {
    // Transactions the record couldn't take because another process held the project lock: the next write retries.
    let mut waiting_for_record: Vec<RecordEntry> = Vec::new();
    while let Ok(first) = inbox.recv() {
        let mut newest_snapshot = None;
        let mut local_files: BTreeMap<LocalFile, String> = BTreeMap::new();
        for job in std::iter::once(first).chain(std::iter::from_fn(|| inbox.try_recv().ok())) {
            match job {
                Job::Snapshot { generation, ws } => newest_snapshot = Some((generation, ws)),
                Job::Record(entries) => waiting_for_record.extend(entries),
                Job::Local { file, text } => {
                    local_files.insert(file, text);
                }
            }
        }
        // Local files alone take no lock: they are not the project's files, and taking it would make the folder.
        let result = if newest_snapshot.is_some() || !waiting_for_record.is_empty() {
            write_locked(root, &mut waiting_for_record, newest_snapshot.as_ref().map(|(_, ws)| ws))
        } else {
            Ok(())
        };
        let written = newest_snapshot.map(|(generation, _)| Written { generation, result });
        // Reported before the small files, so Ctrl+S doesn't wait for them.
        let is_reader_gone = written.is_some_and(|written| report.send(written).is_err());
        // After the snapshot: a first save is what creates the project folder.
        for (file, text) in &local_files {
            write_local_logged(root, *file, text);
        }
        if is_reader_gone {
            return;
        }
    }
    // The window is closing: one last try for the transactions that were waiting for the lock.
    if !waiting_for_record.is_empty() {
        append_now(root, waiting_for_record);
    }
}

/// One write under the project lock: the transactions waiting for the record, then `snapshot` when there is one.
/// When the lock stays taken the error says so and nothing is written: the transactions stay in `waiting` for the
/// next try.
fn write_locked(root: &Path, waiting: &mut Vec<RecordEntry>, snapshot: Option<&Workspace>) -> Result<(), String> {
    let _lock = ProjectLock::take(root, LOCK_HOLDER)?;
    append_logged(root, &std::mem::take(waiting));
    match snapshot {
        Some(ws) => project::save(root, ws),
        None => Ok(()),
    }
}

/// Appends `entries` to the record right away, once, logging what goes wrong (a busy lock included): the record is
/// history, and a window that is closing has no later write to wait for.
fn append_now(root: &Path, entries: Vec<RecordEntry>) {
    let mut entries = entries;
    if let Err(error) = write_locked(root, &mut entries, None) {
        eprintln!("modde: could not save the operation record: {error}");
    }
}

/// Writes a local file; a failure goes to the log, since the file is a convenience and the project is saved on its
/// own. A missing project folder is no failure: it appears with the first save, and until then there is nowhere to
/// write.
fn write_local_logged(root: &Path, file: LocalFile, text: &str) {
    if let Err(error) = file.write(root, text)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        eprintln!("modde: could not save {}: {error}", file.name());
    }
}

/// Appends to the operation record, with the project lock held; a failure goes to the log, since the record is
/// history and the project is saved on its own.
fn append_logged(root: &Path, entries: &[RecordEntry]) {
    if let Err(error) = record::append(root, entries) {
        eprintln!("modde: could not save the operation record: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::{BoardKind, v2};

    fn temp_root(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("fc-autosave-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn workspace_with_boards(count: usize) -> Workspace {
        let mut ws = Workspace::default();
        let project = ws.add_project("Saved");
        for index in 0..count {
            ws.add_child(project, &format!("Board {index}"), BoardKind::Board, v2(0.0, 0.0));
        }
        ws
    }

    #[test]
    fn a_burst_of_changes_waits_for_the_interval_and_the_first_goes_at_once() {
        let root = temp_root("burst");
        let mut autosave = Autosave::start(root.clone());
        let start = Instant::now();
        assert_eq!(autosave.wait_before_next(start), None, "nothing sent yet: the first save goes at once");
        autosave.send(workspace_with_boards(1), start);
        let soon = start + SAVE_INTERVAL / 4;
        let wait = autosave.wait_before_next(soon).expect("a second save inside the interval waits");
        assert!(wait <= SAVE_INTERVAL - SAVE_INTERVAL / 4);
        assert_eq!(autosave.wait_before_next(start + SAVE_INTERVAL), None);
        autosave.finish();
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn flush_writes_the_newest_snapshot_after_queued_ones() {
        let root = temp_root("flush");
        let mut autosave = Autosave::start(root.clone());
        let now = Instant::now();
        for count in 0..20 {
            autosave.send(workspace_with_boards(count), now);
        }
        autosave.flush(workspace_with_boards(25)).expect("flushed");
        let saved = project::load(&root).expect("readable").expect("written");
        assert_eq!(saved.boards.len(), workspace_with_boards(25).boards.len());
        assert_eq!(autosave.take_failure(), None);
        drop(autosave);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_folder_whose_project_could_not_be_read_is_never_written() {
        let root = temp_root("refused");
        std::fs::create_dir_all(&root).expect("temp folder");
        let unreadable = "{\"version\": 999}";
        std::fs::write(project::workspace_path(&root), unreadable).expect("temp file");
        let mut autosave = Autosave::start(root.clone());
        autosave.refuse_writes("a newer file".into());
        autosave.send(workspace_with_boards(1), Instant::now());
        assert!(autosave.flush(workspace_with_boards(2)).is_err(), "Ctrl+S says why");
        autosave.finish();
        let on_disk = std::fs::read_to_string(project::workspace_path(&root)).expect("still there");
        assert_eq!(on_disk, unreadable, "the file is untouched");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn closed_transactions_are_appended_to_the_record_and_a_refused_folder_gets_none() {
        use fc_core::journal::TransactionInfo;
        let entry = |transaction: u64| RecordEntry {
            info: TransactionInfo { transaction: fc_core::ids::TransactionId(transaction), ..Default::default() },
            operations: Vec::new(),
            are_operations_dropped: false,
        };
        let root = temp_root("record");
        let mut autosave = Autosave::start(root.clone());
        autosave.append_record(vec![entry(1)]);
        autosave.append_record(vec![entry(2), entry(3)]);
        autosave.finish();
        let saved = record::read(&root).expect("readable");
        assert_eq!(saved.iter().map(|info| info.transaction.0).collect::<Vec<_>>(), vec![1, 2, 3]);
        let _ = std::fs::remove_dir_all(&root);

        let refused = temp_root("record-refused");
        let mut autosave = Autosave::start(refused.clone());
        autosave.refuse_writes("a newer file".into());
        autosave.append_record(vec![entry(1)]);
        autosave.finish();
        assert!(!refused.exists(), "nothing is written for a refused folder");
    }

    #[test]
    fn a_save_waits_for_a_lock_held_by_an_offline_agent_and_goes_through_when_it_lets_go() {
        let root = temp_root("lock-wait");
        std::fs::create_dir_all(&root).expect("temp folder");
        let agent = ProjectLock::take(&root, "fc-mcp").expect("the agent's lock");
        let mut autosave = Autosave::start(root.clone());
        let releaser = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            drop(agent);
        });
        autosave.flush(workspace_with_boards(2)).expect("saved once the agent let go");
        releaser.join().expect("releaser");
        let saved = project::load(&root).expect("readable").expect("written");
        assert_eq!(saved.boards.len(), workspace_with_boards(2).boards.len());
        autosave.finish();
        assert!(!root.join(fc_core::project::LOCK_FILE).exists(), "the window gives the lock back");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_local_file_keeps_only_its_newest_text_and_is_on_disk_when_finish_returns() {
        let root = temp_root("local");
        std::fs::create_dir_all(&root).expect("temp folder");
        let mut autosave = Autosave::start(root.clone());
        for text in ["first", "second", "third"] {
            autosave.write_local(LocalFile::ViewState, text.to_owned());
        }
        autosave.write_local(LocalFile::RemindersShown, "[]".to_owned());
        autosave.finish();
        let view = std::fs::read_to_string(view_state::view_state_path(&root)).expect("view state written");
        assert_eq!(view, "third");
        let shown = std::fs::read_to_string(crate::reminders::shown::shown_path(&root)).expect("shown written");
        assert_eq!(shown, "[]");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_lock_that_stays_taken_fails_the_save_without_writing_and_the_next_save_goes_through() {
        let root = temp_root("lock-busy");
        std::fs::create_dir_all(&root).expect("temp folder");
        let agent = ProjectLock::take(&root, "fc-mcp").expect("the agent's lock");
        let mut autosave = Autosave::start(root.clone());
        let error = autosave.flush(workspace_with_boards(1)).expect_err("the project is busy");
        assert!(error.contains("busy"), "{error}");
        assert!(!project::workspace_path(&root).exists(), "nothing was written while the agent held the project");
        drop(agent);
        autosave.flush(workspace_with_boards(1)).expect("saved when the lock is free");
        assert!(project::workspace_path(&root).exists());
        assert_eq!(autosave.take_failure(), None, "a save that went through clears the failure");
        autosave.finish();
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_local_file_queued_after_finish_is_written_at_once() {
        let root = temp_root("local-late");
        std::fs::create_dir_all(&root).expect("temp folder");
        let mut autosave = Autosave::start(root.clone());
        autosave.finish();
        autosave.write_local(LocalFile::ViewState, "late".to_owned());
        let view = std::fs::read_to_string(view_state::view_state_path(&root)).expect("view state written");
        assert_eq!(view, "late");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn transactions_that_find_the_lock_taken_wait_for_the_next_write_and_are_not_lost() {
        use fc_core::journal::TransactionInfo;
        let entry = RecordEntry {
            info: TransactionInfo { transaction: fc_core::ids::TransactionId(7), ..Default::default() },
            operations: Vec::new(),
            are_operations_dropped: false,
        };
        let root = temp_root("record-waits");
        std::fs::create_dir_all(&root).expect("temp folder");
        let agent = ProjectLock::take(&root, "fc-mcp").expect("the agent's lock");
        let mut waiting = vec![entry];
        let error = write_locked(&root, &mut waiting, None).expect_err("the project is busy");
        assert!(error.contains("busy"), "{error}");
        assert_eq!(waiting.len(), 1, "the transaction waits");
        assert!(record::read(&root).expect("readable").is_empty());
        drop(agent);
        write_locked(&root, &mut waiting, None).expect("the lock is free");
        assert!(waiting.is_empty());
        assert_eq!(record::read(&root).expect("readable").len(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_first_save_creates_the_project_folder_a_view_state_alone_does_not() {
        let root = temp_root("local-first");
        let mut autosave = Autosave::start(root.clone());
        autosave.write_local(LocalFile::ViewState, "nowhere to go".to_owned());
        autosave.finish();
        assert!(!root.exists(), "a view state doesn't create the project folder");

        let mut autosave = Autosave::start(root.clone());
        autosave.send(workspace_with_boards(1), Instant::now());
        autosave.write_local(LocalFile::ViewState, "with the first save".to_owned());
        autosave.finish();
        let view = std::fs::read_to_string(view_state::view_state_path(&root)).expect("view state written");
        assert_eq!(view, "with the first save", "written after the snapshot made the folder");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_folder_that_must_not_be_written_gets_no_local_files() {
        let root = temp_root("local-refused");
        std::fs::create_dir_all(&root).expect("temp folder");
        let mut autosave = Autosave::start(root.clone());
        autosave.refuse_writes("a newer file".into());
        autosave.write_local(LocalFile::ViewState, "from the sample".to_owned());
        autosave.write_local(LocalFile::RemindersShown, "[]".to_owned());
        autosave.finish();
        assert!(!view_state::view_state_path(&root).exists());
        assert!(!crate::reminders::shown::shown_path(&root).exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_failed_write_is_reported_once() {
        // A file where the project folder should be: creating `assets/` inside it fails.
        let root = temp_root("fails");
        std::fs::write(&root, b"not a folder").expect("temp file");
        let mut autosave = Autosave::start(root.clone());
        let result = autosave.flush(workspace_with_boards(1));
        assert!(result.is_err(), "the write failed: {result:?}");
        autosave.send(workspace_with_boards(2), Instant::now());
        autosave.finish();
        assert!(autosave.take_failure().is_some(), "the queued write failed too");
        assert_eq!(autosave.take_failure(), None, "a failure is reported once");
        let _ = std::fs::remove_file(&root);
    }
}

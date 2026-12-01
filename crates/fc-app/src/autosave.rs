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
//! - A failed write is reported by [`Autosave::take_failure`]; the app marks itself unsaved again, so the next
//!   frame past the interval retries.
//! - A project the app couldn't open (a newer build's file, a broken one) is never written over:
//!   [`Autosave::refuse_writes`] turns automatic saves into nothing and Ctrl+S into an error that says why.

use fc_core::{Workspace, project};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Least time between two automatic saves: the longest a change waits to reach the disk.
pub const SAVE_INTERVAL: Duration = Duration::from_secs(1);

/// A snapshot to write, numbered so `flush` knows when its own one has landed.
struct Job {
    generation: u64,
    ws: Workspace,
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
        let job = Job { generation: self.sent, ws };
        let Some(jobs) = &self.jobs else {
            self.record(Written { generation: job.generation, result: project::save(&self.root, &job.ws) });
            return job.generation;
        };
        if let Err(mpsc::SendError(job)) = jobs.send(job) {
            // The save thread is gone (it panicked): write here rather than lose the change.
            self.jobs = None;
            self.record(Written { generation: job.generation, result: project::save(&self.root, &job.ws) });
        }
        self.sent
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

    /// Writes everything queued and stops the save thread. Later saves happen inline.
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

/// The save thread: waits for a snapshot, skips to the newest one queued, writes it, and reports.
fn save_loop(root: &Path, inbox: &Receiver<Job>, report: &Sender<Written>) {
    while let Ok(mut job) = inbox.recv() {
        while let Ok(newer) = inbox.try_recv() {
            job = newer;
        }
        let result = project::save(root, &job.ws);
        if report.send(Written { generation: job.generation, result }).is_err() {
            return;
        }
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

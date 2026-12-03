//! The reminders already shown, remembered across restarts (DR8.2): `<project>/.history/reminders-shown.json`.
//!
//! Without it, every start showed again the reminders missed in the last 12 hours. The file lists each reminder
//! shown (the task, the reminder's text `YYYY-MM-DDTHH:MM` and its time), is read once when the app first looks at
//! reminders, and is rewritten by one worker thread whenever a new one is shown, so the frame never waits on the
//! disk. It is bounded: reminders older than [`KEEP_MS`] can't be shown again anyway (the catch-up window is
//! 12 hours), and at most [`MAX_SHOWN`] are kept, the newest.
//!
//! The file records what this computer showed and isn't shared data: it isn't in `workspace.json` and no Command
//! writes it, so a sync must leave it out. It does live in the project folder, so copying the folder copies it
//! (the copy then won't repeat those reminders). A missing or broken file reads as empty.

use fc_core::tasks::TaskRef;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};

pub const SHOWN_FILE: &str = "reminders-shown.json";
/// Reminders older than this (30 days) are forgotten: the catch-up window is far shorter.
pub const KEEP_MS: i64 = 30 * 24 * 60 * 60 * 1_000;
/// Most reminders kept. A person with 100 reminders a day keeps 20 days of them in ~250 KB.
pub const MAX_SHOWN: usize = 2_000;

/// One reminder that was shown (or skipped because task reminders were off).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shown {
    pub task: TaskRef,
    /// As the task stores it, `YYYY-MM-DDTHH:MM`.
    pub reminder: String,
    /// When the reminder was due (ms since the Unix epoch).
    pub at_ms: i64,
}

pub fn shown_path(root: &Path) -> PathBuf {
    root.join(fc_core::versions::HISTORY_DIR).join(SHOWN_FILE)
}

/// The reminders shown before, without the ones too old to matter at `now_ms`.
pub fn load(root: &Path, now_ms: i64) -> Vec<Shown> {
    let Ok(text) = std::fs::read_to_string(shown_path(root)) else { return Vec::new() };
    let Ok(mut shown) = serde_json::from_str::<Vec<Shown>>(&text) else { return Vec::new() };
    prune(&mut shown, now_ms);
    shown
}

/// Drops what is older than [`KEEP_MS`] and keeps the newest [`MAX_SHOWN`].
pub fn prune(shown: &mut Vec<Shown>, now_ms: i64) {
    shown.retain(|entry| now_ms.saturating_sub(entry.at_ms) <= KEEP_MS);
    if shown.len() > MAX_SHOWN {
        shown.sort_by_key(|entry| entry.at_ms);
        let extra = shown.len() - MAX_SHOWN;
        shown.drain(..extra);
    }
}

/// Writes the list, atomically (a temporary file, then a rename).
pub fn save(root: &Path, shown: &[Shown]) -> Result<(), String> {
    let path = shown_path(root);
    let json = serde_json::to_string(shown).expect("shown reminders are always serializable");
    let tmp = path.with_extension("json.tmp");
    let write = || -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&tmp, json.as_bytes())?;
        std::fs::rename(&tmp, &path)
    };
    write().map_err(|error| {
        // Best effort: the temporary file is ours, and the list itself is untouched.
        let _ = std::fs::remove_file(&tmp);
        format!("{}: {error}", path.display())
    })
}

/// Writes the list on a worker thread, newest list last: each request replaces the one before it.
#[derive(Default)]
pub struct Saver {
    sender: Option<Sender<(PathBuf, Vec<Shown>)>>,
}

impl Saver {
    /// Queues the list for `root`. The worker starts on the first request.
    pub fn save(&mut self, root: &Path, shown: Vec<Shown>) {
        let sender = self.sender.get_or_insert_with(start_worker);
        // The worker only stops with the app; a reminder shown again after that is a small cost.
        let _ = sender.send((root.to_path_buf(), shown));
    }
}

fn start_worker() -> Sender<(PathBuf, Vec<Shown>)> {
    let (sender, receiver) = channel::<(PathBuf, Vec<Shown>)>();
    let spawned = std::thread::Builder::new().name("fc-reminders-shown".into()).spawn(move || {
        while let Ok(mut request) = receiver.recv() {
            while let Ok(newer) = receiver.try_recv() {
                request = newer;
            }
            let (root, shown) = request;
            if let Err(error) = save(&root, &shown) {
                eprintln!("modde: could not remember the shown reminders: {error}");
            }
        }
    });
    if let Err(error) = spawned {
        eprintln!("modde: shown reminders won't be remembered: {error}");
    }
    sender
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::ids::TaskId;
    use fc_core::tasks::TodoTaskAt;

    const DAY_MS: i64 = 24 * 60 * 60 * 1_000;

    fn shown(task: u64, at_ms: i64) -> Shown {
        let at = TodoTaskAt { board: 1, item: 2, task: TaskId(task) };
        Shown { task: TaskRef::Todo(at), reminder: "2026-11-26T09:00".into(), at_ms }
    }

    fn temp_root(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("fc-shown-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn shown_reminders_survive_a_restart_and_old_ones_are_forgotten() {
        let root = temp_root("roundtrip");
        let now = 100 * DAY_MS;
        save(&root, &[shown(1, now - DAY_MS), shown(2, now - 40 * DAY_MS)]).unwrap();
        assert_eq!(load(&root, now), vec![shown(1, now - DAY_MS)]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_missing_or_broken_file_reads_as_nothing_shown() {
        let root = temp_root("broken");
        assert!(load(&root, 0).is_empty());
        std::fs::create_dir_all(shown_path(&root).parent().unwrap()).unwrap();
        std::fs::write(shown_path(&root), "[{\"task\": 5").unwrap();
        assert!(load(&root, 0).is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_list_keeps_only_the_newest_within_its_budget() {
        let now = 100 * DAY_MS;
        let total = MAX_SHOWN as u64 + 5;
        let mut list: Vec<Shown> = (0..total).map(|task| shown(task, now - DAY_MS + task as i64)).collect();
        prune(&mut list, now);
        assert_eq!(list.len(), MAX_SHOWN);
        assert_eq!(list[0].at_ms, now - DAY_MS + 5, "the oldest five went");
    }

    #[test]
    fn the_worker_writes_the_newest_list_it_was_given() {
        let root = temp_root("worker");
        let mut saver = Saver::default();
        saver.save(&root, vec![shown(1, 10)]);
        saver.save(&root, vec![shown(1, 10), shown(2, 20)]);
        drop(saver);
        // The worker finishes its queue after the sender is gone.
        for _ in 0..100 {
            if load(&root, 20).len() == 2 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(load(&root, 20).len(), 2);
        let _ = std::fs::remove_dir_all(&root);
    }
}

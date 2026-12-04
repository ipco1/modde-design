//! The reminders already shown, remembered across restarts (DR8.2): `<project>/.history/reminders-shown.json`.
//!
//! Without it, every start showed again the reminders missed in the last 12 hours. The file lists each reminder
//! shown (the task, the reminder's text `YYYY-MM-DDTHH:MM` and its time), is read once when the app first looks at
//! reminders, and is rewritten whenever a new one is shown, by the save thread (`autosave.rs`,
//! `LocalFile::RemindersShown`), so the frame never waits on the disk and quitting waits for the last write. It is
//! bounded: reminders older than [`KEEP_MS`] can't be shown again anyway (the catch-up window is 12 hours), and at
//! most [`MAX_SHOWN`] are kept, the newest.
//!
//! The file records what this computer showed and isn't shared data: it isn't in `workspace.json` and no Command
//! writes it, so a sync must leave it out. It does live in the project folder, so copying the folder copies it
//! (the copy then won't repeat those reminders). A missing or broken file reads as empty.

use fc_core::tasks::TaskRef;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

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

/// The list as the file holds it.
pub fn to_json(shown: &[Shown]) -> String {
    serde_json::to_string(shown).expect("shown reminders are always serializable")
}

/// Writes the file's text atomically (a temporary file, then a rename), making the `.history` folder if needed.
pub fn write(root: &Path, json: &str) -> std::io::Result<()> {
    let path = shown_path(root);
    let tmp = path.with_extension("json.tmp");
    let write = || -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&tmp, json.as_bytes())?;
        std::fs::rename(&tmp, &path)
    };
    write().inspect_err(|_| {
        // Best effort: the temporary file is ours, and the list itself is untouched.
        let _ = std::fs::remove_file(&tmp);
    })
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
        let list = [shown(1, now - DAY_MS), shown(2, now - 40 * DAY_MS)];
        write(&root, &to_json(&list)).unwrap();
        assert_eq!(load(&root, now), vec![shown(1, now - DAY_MS)]);
        assert!(!shown_path(&root).with_extension("json.tmp").exists(), "no temporary file is left");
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
}

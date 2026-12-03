//! `<project>/.lock`: held while a process changes the project folder's files.
//!
//! The app's save thread and an offline `fc-mcp` both write `workspace.json` (through one `workspace.json.tmp`) and
//! the operation record (`.history/journal.jsonl`, which compaction replaces). Without a lock two writers share the
//! temporary file and one can rename the other's half-written bytes over the project, so every writer takes this
//! lock around its write. Reading `workspace.json` needs none: it is replaced by a rename, whole or not at all.
//!
//! The lock is a file made with `create_new`, so one process at a time owns it; it is removed on drop. A process
//! that dies while holding it leaves the file behind, so one older than [`LOCK_STALE`] counts as abandoned.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The lock file's name, in the project folder.
pub const LOCK_FILE: &str = ".lock";

/// How long taking the lock waits for another holder before it gives up.
// ponytail: 2 s covers a save (a few MB written and synced) with room; a longer hold is refused and tried again
// by the caller (the app's next autosave, the agent's next call).
const LOCK_WAIT: Duration = Duration::from_secs(2);

/// A lock file this old belongs to a process that died. No holder keeps the lock this long: a save takes
/// milliseconds.
const LOCK_STALE: Duration = Duration::from_secs(30);

/// How often a waiting process looks at the lock again.
const LOCK_POLL: Duration = Duration::from_millis(50);

/// The project folder's lock, held until it is dropped.
#[derive(Debug)]
pub struct ProjectLock(PathBuf);

impl ProjectLock {
    /// Takes the lock of the project at `root`, creating the folder if it isn't there yet, and waits up to
    /// [`LOCK_WAIT`] for its holder. `holder` names who takes it (`fc-mcp`, `modde`); it is written into the file
    /// with the process id, for whoever finds the lock stuck.
    pub fn take(root: &Path, holder: &str) -> Result<ProjectLock, String> {
        use std::io::Write;
        std::fs::create_dir_all(root).map_err(|error| format!("{}: {error}", root.display()))?;
        let path = root.join(LOCK_FILE);
        let deadline = Instant::now() + LOCK_WAIT;
        loop {
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(mut file) => {
                    // The text is only a hint for people; the lock is the file existing.
                    let _ = writeln!(file, "{holder} pid {}", std::process::id());
                    return Ok(ProjectLock(path));
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                    if is_stale(&path) {
                        eprintln!("{holder}: removing stale lock {}", path.display());
                        let _ = std::fs::remove_file(&path);
                        continue;
                    }
                    if Instant::now() >= deadline {
                        let held = path.display();
                        return Err(format!("the project is busy: {held} is held by another process; try again"));
                    }
                    std::thread::sleep(LOCK_POLL);
                }
                Err(error) => return Err(format!("{}: {error}", path.display())),
            }
        }
    }
}

fn is_stale(path: &Path) -> bool {
    std::fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| modified.elapsed().ok())
        .is_some_and(|age| age > LOCK_STALE)
}

impl Drop for ProjectLock {
    fn drop(&mut self) {
        // Nothing to do if it is already gone: the next taker makes its own.
        let _ = std::fs::remove_file(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    #[test]
    fn the_lock_is_exclusive_until_it_is_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let first = ProjectLock::take(dir.path(), "first").unwrap();
        assert!(dir.path().join(LOCK_FILE).exists());
        let started = Instant::now();
        let busy = ProjectLock::take(dir.path(), "second").unwrap_err();
        assert!(busy.contains("busy"), "{busy}");
        assert!(started.elapsed() >= LOCK_WAIT, "it waited for the holder before giving up");
        drop(first);
        assert!(!dir.path().join(LOCK_FILE).exists());
        drop(ProjectLock::take(dir.path(), "third").unwrap());
    }

    #[test]
    fn a_waiting_process_gets_the_lock_as_soon_as_the_holder_lets_go() {
        let dir = tempfile::tempdir().unwrap();
        let holder = ProjectLock::take(dir.path(), "holder").unwrap();
        let root = dir.path().to_path_buf();
        let waiter = std::thread::spawn(move || ProjectLock::take(&root, "waiter").map(drop));
        std::thread::sleep(Duration::from_millis(200));
        drop(holder);
        assert_eq!(waiter.join().unwrap(), Ok(()));
    }

    #[test]
    fn a_lock_file_older_than_the_stale_age_is_taken_over() {
        let dir = tempfile::tempdir().unwrap();
        let file = std::fs::File::create(dir.path().join(LOCK_FILE)).unwrap();
        file.set_modified(SystemTime::now() - LOCK_STALE - Duration::from_secs(30)).unwrap();
        drop(file);
        let started = Instant::now();
        let lock = ProjectLock::take(dir.path(), "taker").unwrap();
        assert!(started.elapsed() < LOCK_WAIT, "no waiting for a dead holder");
        drop(lock);
    }

    #[test]
    fn the_lock_file_says_who_holds_it_and_a_missing_folder_is_made() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("not/made/yet");
        let lock = ProjectLock::take(&root, "modde").unwrap();
        let text = std::fs::read_to_string(root.join(LOCK_FILE)).unwrap();
        assert_eq!(text.trim(), format!("modde pid {}", std::process::id()));
        drop(lock);
    }
}

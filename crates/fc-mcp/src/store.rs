//! Offline mode: edit the project folder directly when the app isn't running.
//!
//! Every mutation takes `<project>/.lock`, reloads `workspace.json` if someone else changed it,
//! applies the change and saves atomically with `project::save`. Undo/redo use an in-process
//! `History<Workspace>` that is reset whenever the file changed behind our back.

use fc_core::{History, Workspace, project};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

pub const LOCK_FILE: &str = ".lock";
const LOCK_WAIT: Duration = Duration::from_secs(2);
const LOCK_STALE: Duration = Duration::from_secs(30);

/// What `workspace.json` looked like when we last read or wrote it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stamp {
    modified: Option<SystemTime>,
    len: u64,
}

fn stamp(root: &Path) -> Option<Stamp> {
    let m = std::fs::metadata(project::workspace_path(root)).ok()?;
    Some(Stamp { modified: m.modified().ok(), len: m.len() })
}

struct Cached {
    ws: Workspace,
    history: History<Workspace>,
    stamp: Option<Stamp>,
}

pub struct Store {
    root: PathBuf,
    cache: Option<Cached>,
}

impl Store {
    pub fn new(root: PathBuf) -> Self {
        Store { root, cache: None }
    }

    /// Loads the workspace if we have none yet or the file changed since our last read/save.
    fn sync(&mut self) -> Result<&mut Cached, String> {
        let now = stamp(&self.root);
        let fresh = self.cache.as_ref().is_some_and(|c| c.stamp == now);
        if !fresh {
            let ws = project::load(&self.root)?.unwrap_or_default();
            if self.cache.is_some() {
                eprintln!("fc-mcp: workspace.json changed on disk; reloaded it and cleared undo history");
            }
            self.cache = Some(Cached { history: History::new(&ws), ws, stamp: now });
        }
        Ok(self.cache.as_mut().expect("just set"))
    }

    pub fn read<T>(&mut self, f: impl FnOnce(&Workspace) -> Result<T, String>) -> Result<T, String> {
        let c = self.sync()?;
        f(&c.ws)
    }

    /// Runs `f` on a copy of the workspace. On success the copy is saved and becomes one undo step;
    /// on error nothing changes.
    pub fn mutate<T>(&mut self, f: impl FnOnce(&mut Workspace) -> Result<T, String>) -> Result<T, String> {
        let _lock = Lock::take(&self.root)?;
        let root = self.root.clone();
        let c = self.sync()?;
        let mut ws = c.ws.clone();
        let out = f(&mut ws)?;
        if ws != c.ws {
            project::save(&root, &ws)?;
            c.history.commit(&ws);
            c.ws = ws;
            c.stamp = stamp(&root);
        }
        Ok(out)
    }

    /// Undo (`redo == false`) or redo. Returns whether anything changed.
    pub fn step(&mut self, redo: bool) -> Result<bool, String> {
        let _lock = Lock::take(&self.root)?;
        let root = self.root.clone();
        let c = self.sync()?;
        let mut ws = c.ws.clone();
        if redo {
            c.history.redo(&mut ws);
        } else {
            c.history.undo(&mut ws);
        }
        if ws == c.ws {
            return Ok(false);
        }
        if let Err(e) = project::save(&root, &ws) {
            // Keep history and file in agreement: forget the steps rather than lie about them.
            c.history.reset(&c.ws);
            return Err(e);
        }
        c.ws = ws;
        c.stamp = stamp(&root);
        Ok(true)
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

//! Exclusive Windows workspace writer ownership, released automatically on process exit.

use std::fs::{File, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

const LEASE_FILE: &str = ".workspace-writer";

/// Keep this handle alive from before loading a workspace until its final save has finished.
#[derive(Debug)]
pub struct WriterLease {
    root: PathBuf,
    _file: File,
}

impl WriterLease {
    pub fn acquire(root: &Path) -> Result<Self, String> {
        std::fs::create_dir_all(root).map_err(|error| format!("{}: {error}", root.display()))?;
        let root = root.canonicalize().map_err(|error| format!("{}: {error}", root.display()))?;
        // Windows holds share mode zero until the last handle closes. The file is never removed (no stale-lock race).
        let path = root.join(LEASE_FILE);
        let file = OpenOptions::new().write(true).create(true).truncate(false).share_mode(0).open(&path)
            .map_err(|error| format!("Cannot acquire the workspace writer lease for {}: {error}", root.display()))?;
        Ok(Self { root, _file: file })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_writer_lease_is_exclusive_even_through_workspace_path_aliases() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let first = WriterLease::acquire(root).unwrap();
        assert!(WriterLease::acquire(&root.join(".")).is_err());
        drop(first);
        assert!(WriterLease::acquire(root).is_ok());
    }
}

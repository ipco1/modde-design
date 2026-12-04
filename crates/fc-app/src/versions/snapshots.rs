//! Worker threads that write, list, read and delete versions, so the UI thread never waits on the disk or on
//! serialising a large workspace. Each job is a `JoinHandle` checked with `is_finished` once per frame.

use super::VersionsState;
use fc_core::author::unix_ms_now;
use fc_core::ids::VersionId;
use fc_core::versions::{self, VersionInfo, VersionReason};
use fc_core::{BoardId, Stamp, Workspace};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread::JoinHandle;

/// Version saves running at once, at most. Each holds one copy of the workspace (a few MB on a heavy project);
/// an automatic save that finds both busy is skipped and comes back at the next trigger.
const MAX_SAVES: usize = 2;

/// What a finished job brought back.
pub(super) enum Finished {
    Saved(Result<VersionInfo, String>),
    Listed(Result<Vec<VersionInfo>, String>),
    Loaded(VersionId, Result<Workspace, String>),
    Deleted(Result<(), String>),
    Renamed(Result<VersionInfo, String>),
}

#[derive(Default)]
pub(super) struct Workers {
    saves: Vec<JoinHandle<Result<VersionInfo, String>>>,
    listing: Option<JoinHandle<Result<Vec<VersionInfo>, String>>>,
    loading: Option<(VersionId, JoinHandle<Result<Workspace, String>>)>,
    deletes: Vec<JoinHandle<Result<(), String>>>,
    renames: Vec<JoinHandle<Result<VersionInfo, String>>>,
}

impl Workers {
    pub(super) fn is_busy(&self) -> bool {
        let has_jobs = !self.saves.is_empty() || !self.deletes.is_empty() || !self.renames.is_empty();
        has_jobs || self.listing.is_some() || self.loading.is_some()
    }

    pub(super) fn is_listing(&self) -> bool {
        self.listing.is_some()
    }

    pub(super) fn is_loading(&self, version: VersionId) -> bool {
        self.loading.as_ref().is_some_and(|(loading, _)| *loading == version)
    }

    /// Saves `ws` as a version, a version of `board` when `ws` is its snapshot. Skipped (with a log line) while
    /// [`MAX_SAVES`] saves run.
    pub(super) fn save(
        &mut self,
        root: &Path,
        ws: Workspace,
        board: Option<BoardId>,
        name: String,
        reason: VersionReason,
        stamp: Stamp,
    ) {
        if self.saves.len() >= MAX_SAVES {
            eprintln!("frankencanvas: skipped a version ({reason:?}): two saves are still running");
            return;
        }
        let root = root.to_owned();
        self.saves.push(std::thread::spawn(move || match board {
            Some(board) => versions::save_board(&root, &ws, board, &name, reason, &stamp),
            None => versions::save(&root, &ws, &name, reason, &stamp),
        }));
    }

    pub(super) fn list(&mut self, root: &Path) {
        if self.listing.is_none() {
            let root: PathBuf = root.to_owned();
            self.listing = Some(std::thread::spawn(move || versions::list(&root)));
        }
    }

    /// Reads a version; a newer request replaces an older one still reading (its result is dropped).
    pub(super) fn load(&mut self, root: &Path, version: VersionId) {
        let root = root.to_owned();
        self.loading = Some((version, std::thread::spawn(move || versions::load(&root, version))));
    }

    pub(super) fn delete(&mut self, root: &Path, version: VersionId) {
        let root = root.to_owned();
        self.deletes.push(std::thread::spawn(move || versions::delete(&root, version)));
    }

    /// Names a version (an automatic one then stays).
    pub(super) fn rename(&mut self, root: &Path, version: VersionId, name: String) {
        let root = root.to_owned();
        self.renames.push(std::thread::spawn(move || versions::rename(&root, version, &name)));
    }

    /// The jobs that finished since last frame.
    pub(super) fn poll(&mut self) -> Vec<Finished> {
        let mut finished = Vec::new();
        for save in take_finished(&mut self.saves) {
            finished.push(Finished::Saved(joined(save)));
        }
        for delete in take_finished(&mut self.deletes) {
            finished.push(Finished::Deleted(joined(delete)));
        }
        for rename in take_finished(&mut self.renames) {
            finished.push(Finished::Renamed(joined(rename)));
        }
        if self.listing.as_ref().is_some_and(JoinHandle::is_finished)
            && let Some(listing) = self.listing.take()
        {
            finished.push(Finished::Listed(joined(listing)));
        }
        if self.loading.as_ref().is_some_and(|(_, handle)| handle.is_finished())
            && let Some((version, handle)) = self.loading.take()
        {
            finished.push(Finished::Loaded(version, joined(handle)));
        }
        finished
    }
}

fn take_finished<T>(handles: &mut Vec<JoinHandle<T>>) -> Vec<JoinHandle<T>> {
    let (done, running): (Vec<_>, Vec<_>) = handles.drain(..).partition(JoinHandle::is_finished);
    *handles = running;
    done
}

fn joined<T>(handle: JoinHandle<Result<T, String>>) -> Result<T, String> {
    handle.join().unwrap_or_else(|_| Err("the version worker stopped unexpectedly".into()))
}

/// Stores what finished in the window's state. A save or a delete makes the list stale.
pub(super) fn apply_finished(state: &mut VersionsState, finished: Vec<Finished>) {
    for job in finished {
        match job {
            Finished::Saved(Ok(_)) | Finished::Deleted(Ok(())) | Finished::Renamed(Ok(_)) => state.versions = None,
            Finished::Saved(Err(error)) | Finished::Deleted(Err(error)) | Finished::Renamed(Err(error)) => {
                state.error = Some(error);
            }
            Finished::Listed(Ok(listed)) => {
                // Never taken one: due at the first edit. Otherwise the hour counts from the newest.
                state.last_auto_ms.get_or_insert(versions::last_automatic_ms(&listed).unwrap_or(0));
                state.versions = Some(listed);
            }
            Finished::Listed(Err(error)) => {
                // Unreadable index: count the hour from now, as if this session had just taken one.
                state.last_auto_ms.get_or_insert(unix_ms_now());
                state.versions = Some(Vec::new());
                state.error = Some(error);
            }
            Finished::Loaded(version, Ok(ws)) if state.selected == Some(version) => {
                state.loaded = Some((version, Arc::new(ws)));
                state.diff = None;
            }
            Finished::Loaded(_, Ok(_)) => {}
            Finished::Loaded(_, Err(error)) => state.error = Some(error),
        }
    }
}

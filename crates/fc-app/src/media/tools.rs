//! The programs media needs on this computer (Settings › Media › Tools on this computer): `ffmpeg` for video and
//! audio (with `ffprobe` and `ffplay` beside it), `pdftoppm` for PDF pages. Found the way the app runs them: the
//! copy beside the app first (`fc_core::bundled`), then `PATH`.
//!
//! Looking reads folders, so it runs on a worker ([`ToolsCheck`]); the Settings page shows "Checking…" meanwhile.

use std::path::{Path, PathBuf};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// A finished check is this old before the page looks again (a tool installed meanwhile shows up).
const RECHECK_AFTER: Duration = Duration::from_secs(30);

/// A program media runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Ffmpeg,
    Pdftoppm,
}

impl Tool {
    fn program(self) -> &'static str {
        match self {
            Tool::Ffmpeg => "ffmpeg",
            Tool::Pdftoppm => "pdftoppm",
        }
    }
}

/// Where each tool is: its folder, or `None` when it isn't on this computer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FoundTools {
    pub ffmpeg: Option<PathBuf>,
    pub pdftoppm: Option<PathBuf>,
}

impl FoundTools {
    pub fn folder(&self, tool: Tool) -> Option<&Path> {
        match tool {
            Tool::Ffmpeg => self.ffmpeg.as_deref(),
            Tool::Pdftoppm => self.pdftoppm.as_deref(),
        }
    }
}

/// The last look for the tools, and the one running.
#[derive(Default)]
pub struct ToolsCheck {
    found: Option<(FoundTools, Instant)>,
    running: Option<JoinHandle<FoundTools>>,
}

impl ToolsCheck {
    /// What the last look found (`None` until the first one ends). Starts a look on a worker when there is none
    /// yet or the last one is older than [`RECHECK_AFTER`]; picks up a finished one. Call while the page shows.
    pub fn poll(&mut self) -> Option<&FoundTools> {
        if self.running.as_ref().is_some_and(JoinHandle::is_finished)
            && let Some(worker) = self.running.take()
        {
            // A worker that panicked found nothing, which the page shows as "Not found".
            let found = worker.join().unwrap_or_default();
            self.found = Some((found, Instant::now()));
        }
        let is_stale = self.found.as_ref().is_none_or(|(_, at)| at.elapsed() >= RECHECK_AFTER);
        if is_stale && self.running.is_none() {
            self.running = std::thread::Builder::new().name("fc-media-tools".to_owned()).spawn(find_all).ok();
        }
        self.found.as_ref().map(|(found, _)| found)
    }

    /// A look is running.
    pub fn is_checking(&self) -> bool {
        self.running.is_some()
    }
}

fn find_all() -> FoundTools {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let folders: Vec<PathBuf> = std::env::split_paths(&path).collect();
    FoundTools {
        ffmpeg: find(&fc_core::bundled::program(Tool::Ffmpeg.program()), &folders),
        // pdftoppm doesn't ship with the app; it is only looked up on `PATH` (`media/pdf.rs`).
        pdftoppm: find(Path::new(Tool::Pdftoppm.program()), &folders),
    }
}

/// The folder `program` runs from: its own when it is a path to a file, else the first of `folders` that holds it.
fn find(program: &Path, folders: &[PathBuf]) -> Option<PathBuf> {
    if program.components().count() > 1 {
        if !program.is_file() {
            return None;
        }
        return program.parent().map(Path::to_path_buf);
    }
    let file_name = executable_name(program);
    folders.iter().find(|folder| folder.join(&file_name).is_file()).cloned()
}

fn executable_name(program: &Path) -> PathBuf {
    if cfg!(windows) && program.extension().is_none() {
        return program.with_extension("exe");
    }
    program.to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_is_found_in_the_first_folder_that_holds_it_and_missing_elsewhere() {
        let root = std::env::temp_dir().join(format!("fc-media-tools-{}", std::process::id()));
        let (empty, holder) = (root.join("empty"), root.join("bin"));
        std::fs::create_dir_all(&empty).unwrap();
        std::fs::create_dir_all(&holder).unwrap();
        let name = executable_name(Path::new("fc-test-tool"));
        std::fs::write(holder.join(&name), "").unwrap();
        let folders = [empty.clone(), holder.clone()];
        assert_eq!(find(Path::new("fc-test-tool"), &folders), Some(holder.clone()));
        assert_eq!(find(Path::new("fc-not-a-tool"), &folders), None);
        assert_eq!(find(&holder.join(&name), &[]), Some(holder.clone()), "a full path is its own folder");
        let _ = std::fs::remove_dir_all(&root);
    }
}

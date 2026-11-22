//! On-disk project folder:
//!
//! ```text
//! <root>/                     e.g. ~/Documents/Frankencanvas
//!   workspace.json            Workspace (all projects and boards)
//!   assets/<hash>.<ext>       media referenced by ItemKind::Media
//! ```
//!
//! OWNER: agent `core-assets`. Signatures are the contract; bodies are stubs.

use crate::workspace::Workspace;
use std::path::{Path, PathBuf};

pub const WORKSPACE_FILE: &str = "workspace.json";
pub const ASSETS_DIR: &str = "assets";

/// Default root: `$FRANKENCANVAS_HOME`, else `$HOME/Documents/Frankencanvas`, else `./Frankencanvas`.
pub fn default_root() -> PathBuf {
    todo!("core-assets")
}

pub fn assets_dir(root: &Path) -> PathBuf {
    root.join(ASSETS_DIR)
}

/// Loads `<root>/workspace.json`. Missing file → `Ok(None)`.
/// Also accepts an old single-board `Document` JSON (wraps it with `Workspace::from_document`).
pub fn load(_root: &Path) -> Result<Option<Workspace>, String> {
    todo!("core-assets")
}

/// Atomically writes `<root>/workspace.json` (write temp file + rename) and creates `assets/`.
pub fn save(_root: &Path, _ws: &Workspace) -> Result<(), String> {
    todo!("core-assets")
}

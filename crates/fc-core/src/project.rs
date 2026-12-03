//! On-disk project folder:
//!
//! ```text
//! <root>/                     e.g. ~/Documents/Frankencanvas
//!   workspace.json            Workspace (all projects and boards)
//!   assets/<hash>.<ext>       media referenced by ItemKind::Media
//!   .lock                     held by whoever is writing the folder (see [`ProjectLock`])
//! ```
//!
//! OWNER: agent `core-assets`.

mod lock;
#[cfg(windows)]
mod writer_lease;
pub use lock::{LOCK_FILE, ProjectLock};
#[cfg(windows)]
pub use writer_lease::WriterLease;

use crate::model::Document;
use crate::workspace::Workspace;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

pub const WORKSPACE_FILE: &str = "workspace.json";
pub const ASSETS_DIR: &str = "assets";

/// Default root: `$FRANKENCANVAS_HOME`, else `<home>/Documents/Frankencanvas`, else `./Frankencanvas`. The home
/// folder is `$HOME`, or `%USERPROFILE%` on Windows, where `HOME` is usually not set.
pub fn default_root() -> PathBuf {
    let home = std::env::var_os("HOME").filter(|home| !home.is_empty()).or_else(|| std::env::var_os("USERPROFILE"));
    root_from(std::env::var_os("FRANKENCANVAS_HOME"), home)
}

fn root_from(fc_home: Option<OsString>, home: Option<OsString>) -> PathBuf {
    let set = |v: Option<OsString>| v.filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(p) = set(fc_home) {
        p
    } else if let Some(h) = set(home) {
        h.join("Documents").join("Frankencanvas")
    } else {
        PathBuf::from("Frankencanvas")
    }
}

pub fn assets_dir(root: &Path) -> PathBuf {
    root.join(ASSETS_DIR)
}

pub fn workspace_path(root: &Path) -> PathBuf {
    root.join(WORKSPACE_FILE)
}

/// Loads `<root>/workspace.json`. Missing file → `Ok(None)`.
/// Also accepts an old single-board `Document` JSON (wraps it with `Workspace::from_document`).
/// Trash entries whose retention ran out are dropped on the way in (DR11.4.6, `trash::expire`).
pub fn load(root: &Path) -> Result<Option<Workspace>, String> {
    let mut loaded = load_unexpired(root)?;
    if let Some(ws) = loaded.as_mut() {
        crate::trash::expire(ws, crate::author::unix_ms_now());
    }
    Ok(loaded)
}

fn load_unexpired(root: &Path) -> Result<Option<Workspace>, String> {
    let path = workspace_path(root);
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    match Workspace::from_json(&text) {
        Ok(ws) => Ok(Some(ws)),
        Err(ws_err) => match Document::from_json(&text) {
            Ok(doc) => Ok(Some(Workspace::from_document(doc, "Imported"))),
            // Report the workspace error: that is the format we expect today.
            Err(_) => Err(format!("{}: {ws_err}", path.display())),
        },
    }
}

/// Atomically writes `<root>/workspace.json` (write temp file + rename) and creates `assets/`.
pub fn save(root: &Path, ws: &Workspace) -> Result<(), String> {
    let assets = assets_dir(root);
    std::fs::create_dir_all(&assets).map_err(|e| format!("{}: {e}", assets.display()))?;
    let path = workspace_path(root);
    let tmp = root.join(format!("{WORKSPACE_FILE}.tmp"));
    let write = || -> std::io::Result<()> {
        use std::io::Write;
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(ws.to_json().as_bytes())?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, &path)
    };
    write().map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("{}: {e}", path.display())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::v2;
    use crate::model::ItemKind;
    use crate::workspace::BoardKind;

    #[test]
    fn default_root_order() {
        let s = |v: &str| Some(OsString::from(v));
        assert_eq!(root_from(s("/x/fc"), s("/home/u")), PathBuf::from("/x/fc"));
        assert_eq!(root_from(None, s("/home/u")), PathBuf::from("/home/u/Documents/Frankencanvas"));
        assert_eq!(root_from(s(""), s("/home/u")), PathBuf::from("/home/u/Documents/Frankencanvas"));
        assert_eq!(root_from(None, None), PathBuf::from("Frankencanvas"));
    }

    #[test]
    fn missing_file_is_none() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load(dir.path()).unwrap(), None);
        assert_eq!(load(&dir.path().join("does/not/exist")).unwrap(), None);
    }

    #[test]
    fn save_load_roundtrip_with_nested_boards() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("proj"); // save creates it
        let mut ws = Workspace::default();
        let p = ws.add_project("Manor");
        let a = ws.add_child(p, "Act II", BoardKind::Board, v2(10.0, 20.0)).unwrap();
        let f = ws.add_child(a, "Refs", BoardKind::Folder, v2(0.0, 0.0)).unwrap();
        ws.add_project("Second");
        save(&root, &ws).unwrap();
        assert!(assets_dir(&root).is_dir());
        assert!(!root.join("workspace.json.tmp").exists());

        let back = load(&root).unwrap().unwrap();
        assert_eq!(back, ws);
        assert_eq!(back.path(f), vec![p, a, f]);

        // Saving again overwrites in place.
        let mut ws2 = back;
        ws2.rename(f, "References");
        save(&root, &ws2).unwrap();
        assert_eq!(load(&root).unwrap().unwrap().board(f).unwrap().name, "References");
    }

    #[test]
    fn loads_old_document_json() {
        let dir = tempfile::tempdir().unwrap();
        let mut doc = Document::default();
        doc.add_item(ItemKind::Note { text: "boo".into() }, v2(0.0, 0.0), v2(100.0, 80.0));
        std::fs::write(dir.path().join(WORKSPACE_FILE), doc.to_json()).unwrap();
        let ws = load(dir.path()).unwrap().unwrap();
        assert_eq!(ws.projects.len(), 1);
        let b = ws.board(ws.projects[0]).unwrap();
        assert_eq!(b.name, "Imported");
        assert_eq!(b.doc, doc);
    }

    #[test]
    fn corrupt_file_is_error_with_path() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(WORKSPACE_FILE), "{ not json").unwrap();
        let err = load(dir.path()).unwrap_err();
        assert!(err.contains(WORKSPACE_FILE), "{err}");
    }
}

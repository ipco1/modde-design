//! One project as one file (DR14.4): a zip with the project's boards and every asset they use, to back it up or
//! move it to another project folder or machine.
//!
//! ```text
//! <name>.fcproject (zip)
//!   workspace.json            a workspace holding only this project and its boards (same format and version as
//!                             the project folder's, so `migrate.rs` reads old archives)
//!   assets/<hash>.<ext>       the asset files the boards name (stored, not compressed: media is compressed already)
//! ```
//!
//! [`export`] writes the file. [`read`] checks it, copies its assets into the project folder (each one only if its
//! bytes hash to its name) and returns the `project_import` command, which adds the project to the workspace with
//! fresh ids, like `project_duplicate` (`project_copy::import_project`), except that an import keeps the project's
//! comment threads and brings the people its boards name (a person already in the workspace with the same name is
//! reused, anyone else is added; `people/remap.rs`). The command carries the archive's workspace, people included, as
//! JSON, so it means the same on every replica that applies it (code-style 8.1).
//!
//! An archive is outside data: entry names, counts and sizes are capped, and nothing in it can name a path outside
//! the assets folder (`assets::write_with_id`).

use crate::assets;
use crate::command::{CommandError, Outcome};
use crate::workspace::{BoardId, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::io::{Read, Seek, Write};
use std::path::Path;

/// The file extension of a project archive.
pub const EXTENSION: &str = "fcproject";
const WORKSPACE_ENTRY: &str = "workspace.json";
const ASSETS_PREFIX: &str = "assets/";
/// Most entries an archive may have (one per asset, plus the workspace).
const MAX_ENTRIES: usize = 100_000;
/// Biggest `workspace.json` read from an archive (bytes).
const MAX_WORKSPACE_BYTES: u64 = 256 * 1024 * 1024;
/// Biggest asset read from an archive (bytes). Bigger ones are skipped and reported.
const MAX_ASSET_BYTES: u64 = 1024 * 1024 * 1024;

/// Adds a project from a project archive (Import project…, `project_import`). The tool reads the file and fills
/// `workspace`; the project comes in as a new last project with fresh ids.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectImport {
    /// The archive's `workspace.json`: one project and its boards.
    pub workspace: serde_json::Value,
    /// A new name for the imported project. Default: its name in the archive.
    #[serde(default)]
    pub name: Option<String>,
}

/// What an export wrote.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ArchiveSummary {
    pub path: String,
    pub boards: usize,
    pub assets: usize,
    /// Assets the boards name that aren't in the project folder (they are left out).
    pub missing_assets: Vec<String>,
}

/// Writes `project` (a top-level board), its boards and their assets to a zip at `path`. Read-only for the
/// workspace. The file is written next to `path` and renamed over it, so a failed export leaves no half file.
pub fn export(ws: &Workspace, project: BoardId, assets_dir: &Path, path: &Path) -> Result<ArchiveSummary, String> {
    if !ws.projects.contains(&project) {
        return Err(format!("board {project} is not a project"));
    }
    let boards = crate::project_copy::subtree(ws, project);
    let mut archived = Workspace {
        boards: Default::default(),
        projects: vec![project],
        next_id: ws.next_id,
        people: ws.people.clone(),
        ..Workspace::default()
    };
    for board in &boards {
        if let Some(found) = ws.board(*board) {
            archived.boards.insert(*board, found.clone());
        }
    }
    let json = archived.to_json();
    let asset_ids = named_assets(&json);
    let tmp = path.with_extension(format!("{EXTENSION}.tmp"));
    let result = write_zip(&tmp, &json, &asset_ids, assets_dir);
    let missing_assets = match result {
        Ok(missing) => missing,
        Err(error) => {
            // Best effort: the temporary file may not exist.
            let _ = std::fs::remove_file(&tmp);
            return Err(error);
        }
    };
    std::fs::rename(&tmp, path).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(ArchiveSummary {
        path: path.display().to_string(),
        boards: archived.boards.len(),
        assets: asset_ids.len() - missing_assets.len(),
        missing_assets,
    })
}

/// Every string in the workspace JSON that names an asset: kinds, covers, backgrounds and icons all store asset
/// ids as strings, so a kind added later is covered. A string that only looks like an id is dropped by the export
/// when no such file exists.
pub fn named_assets(json: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(json) {
        collect_asset_ids(&value, &mut found);
    }
    found
}

fn collect_asset_ids(value: &serde_json::Value, found: &mut BTreeSet<String>) {
    match value {
        serde_json::Value::String(text) if looks_like_asset_id(text) => {
            found.insert(text.clone());
        }
        serde_json::Value::Array(list) => list.iter().for_each(|child| collect_asset_ids(child, found)),
        serde_json::Value::Object(fields) => fields.values().for_each(|child| collect_asset_ids(child, found)),
        _ => {}
    }
}

/// `<32 hex digits>` or `<32 hex digits>.<ext>`: the names `assets::import_*` writes.
fn looks_like_asset_id(text: &str) -> bool {
    let stem = text.split_once('.').map_or(text, |(stem, _)| stem);
    stem.len() == 32 && stem.bytes().all(|byte| byte.is_ascii_hexdigit()) && assets::is_asset_id(text)
}

/// Writes the zip. Returns the asset ids that had no file.
fn write_zip(path: &Path, json: &str, asset_ids: &BTreeSet<String>, assets_dir: &Path) -> Result<Vec<String>, String> {
    let file = std::fs::File::create(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut zip = zip::ZipWriter::new(std::io::BufWriter::new(file));
    let deflated = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let stored = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Stored)
        .large_file(true);
    let zip_error = |error: zip::result::ZipError| error.to_string();
    zip.start_file(WORKSPACE_ENTRY, deflated).map_err(zip_error)?;
    zip.write_all(json.as_bytes()).map_err(|error| error.to_string())?;
    let mut missing = Vec::new();
    for id in asset_ids {
        let source = assets::asset_path(assets_dir, id);
        let Ok(mut input) = std::fs::File::open(&source) else {
            missing.push(id.clone());
            continue;
        };
        zip.start_file(format!("{ASSETS_PREFIX}{id}"), stored).map_err(zip_error)?;
        std::io::copy(&mut input, &mut zip).map_err(|error| format!("{}: {error}", source.display()))?;
    }
    let mut out = zip.finish().map_err(zip_error)?;
    out.flush().map_err(|error| error.to_string())?;
    Ok(missing)
}

/// Reads a project archive file: copies its assets into `assets_dir` and returns the command that adds the project.
pub fn read(path: &Path, assets_dir: &Path) -> Result<crate::command::Command, String> {
    let file = std::fs::File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
    read_from(std::io::BufReader::new(file), assets_dir)
}

/// [`read`] for an archive held in memory (the sample project the app carries), with the same checks and caps.
pub fn read_bytes(bytes: &[u8], assets_dir: &Path) -> Result<crate::command::Command, String> {
    read_from(std::io::Cursor::new(bytes), assets_dir)
}

fn read_from<R: Read + Seek>(reader: R, assets_dir: &Path) -> Result<crate::command::Command, String> {
    let mut zip = zip::ZipArchive::new(reader).map_err(|error| format!("not a project archive: {error}"))?;
    if zip.len() > MAX_ENTRIES {
        return Err(format!("the archive has more than {MAX_ENTRIES} files"));
    }
    let mut workspace_json: Option<String> = None;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).map_err(|error| error.to_string())?;
        // A name that isn't valid text can't be one of ours.
        let Ok(name) = entry.name().map(|name| name.into_owned()) else { continue };
        if name == WORKSPACE_ENTRY {
            let mut text = String::new();
            entry.by_ref().take(MAX_WORKSPACE_BYTES + 1).read_to_string(&mut text).map_err(|error| error.to_string())?;
            if text.len() as u64 > MAX_WORKSPACE_BYTES {
                return Err("the archive's workspace.json is too big".into());
            }
            workspace_json = Some(text);
            continue;
        }
        let Some(id) = name.strip_prefix(ASSETS_PREFIX) else { continue };
        if entry.size() > MAX_ASSET_BYTES {
            continue;
        }
        let mut bytes = Vec::new();
        entry.by_ref().take(MAX_ASSET_BYTES + 1).read_to_end(&mut bytes).map_err(|error| error.to_string())?;
        if bytes.len() as u64 > MAX_ASSET_BYTES {
            continue;
        }
        // An entry whose bytes don't match its name is skipped; the card that names it shows a missing file.
        assets::write_with_id(assets_dir, id, &bytes).map_err(|error| error.to_string())?;
    }
    let text = workspace_json.ok_or("the archive has no workspace.json")?;
    // Parsed once here so a broken archive is refused before anything is dispatched.
    let archived = Workspace::from_json(&text).map_err(|error| format!("the archive's workspace.json: {error}"))?;
    if archived.projects.len() != 1 {
        return Err("a project archive holds exactly one project".into());
    }
    let workspace = serde_json::from_str(&text).map_err(|error| error.to_string())?;
    let import = ProjectImport { workspace, name: None };
    Ok(crate::command::Command::Project(crate::project_info::ProjectCommand::Import(import)))
}

/// Applies `project_import`.
pub(crate) fn apply(ws: &mut Workspace, import: &ProjectImport) -> Result<Outcome, CommandError> {
    let text = import.workspace.to_string();
    let source = Workspace::from_json(&text).map_err(|error| CommandError(format!("not a project archive: {error}")))?;
    let [project] = source.projects.as_slice() else {
        return Err(CommandError("a project archive holds exactly one project".into()));
    };
    if source.board(*project).is_none_or(|board| board.parent.is_some()) {
        return Err(CommandError("the archive's project board is missing".into()));
    }
    let name = import.name.as_deref().map(str::trim).filter(|name| !name.is_empty());
    let imported = crate::project_copy::import_project(ws, &source, *project, name).map_err(CommandError)?;
    Ok(Outcome { boards: imported.boards, people: imported.people, ..Default::default() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::author::{Author, Stamp};
    use crate::command::{self, Command, ItemCreate};
    use crate::math::v2;
    use crate::model::ItemKind;

    fn stamp() -> Stamp {
        Stamp { by: Author::User, at_ms: 0 }
    }

    /// A project with a sub-board and an image card whose asset is in `assets_dir`.
    fn project_with_an_image(assets_dir: &Path) -> (Workspace, BoardId, String) {
        let mut workspace = Workspace::default();
        let project = workspace.add_project("Haunted house");
        workspace.add_child(project, "Moodboard", crate::workspace::BoardKind::Board, v2(0.0, 0.0));
        let bytes = b"\x89PNG\r\n\x1a\n not really a png";
        let imported = assets::import_any_bytes(assets_dir, bytes, "ghost.png").unwrap();
        let asset = match imported {
            assets::Imported::Media(media) => media.id,
            assets::Imported::File(file) => file.id,
        };
        let kind = ItemKind::Media { asset: asset.clone(), media: crate::assets::MediaKind::Image };
        let create = ItemCreate { board: project, kind, pos: None, size: None, name: None, wall: None, index: None };
        command::apply(&mut workspace, &Command::ItemCreate(create), &stamp()).unwrap();
        (workspace, project, asset)
    }

    #[test]
    fn an_exported_project_imports_into_another_folder_with_its_boards_and_assets() {
        let from = tempfile::tempdir().unwrap();
        let to = tempfile::tempdir().unwrap();
        let (workspace, project, asset) = project_with_an_image(&from.path().join("assets"));
        let file = from.path().join("house.fcproject");
        let summary = export(&workspace, project, &from.path().join("assets"), &file).unwrap();
        assert_eq!((summary.boards, summary.assets), (2, 1));

        let mut other = Workspace::default();
        other.add_project("Already here");
        let import = read(&file, &to.path().join("assets")).unwrap();
        let outcome = command::apply(&mut other, &import, &stamp()).unwrap();
        assert_eq!(outcome.boards.len(), 2);
        let imported = other.board(outcome.boards[0]).unwrap();
        assert_eq!(imported.name, "Haunted house");
        assert_eq!(other.projects.last(), Some(&outcome.boards[0]));
        assert!(assets::asset_path(&to.path().join("assets"), &asset).is_file());
        assert!(other.children(outcome.boards[0]).contains(&outcome.boards[1]));
    }

    #[test]
    fn an_asset_whose_bytes_do_not_match_its_name_is_not_written() {
        let dir = tempfile::tempdir().unwrap();
        let fake = "0123456789abcdef0123456789abcdef.png";
        assert!(!assets::write_with_id(dir.path(), fake, b"other bytes").unwrap());
        assert!(!assets::write_with_id(dir.path(), "../escape.png", b"x").unwrap());
        assert!(!dir.path().join(fake).exists());
    }

    #[test]
    fn a_file_that_is_not_an_archive_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("broken.fcproject");
        std::fs::write(&file, b"PK\x03\x04 truncated").unwrap();
        assert!(read(&file, &dir.path().join("assets")).is_err());
        let not_a_workspace = ProjectImport { workspace: serde_json::json!({"boards": 3}), name: None };
        let mut workspace = Workspace::default();
        let cmd = Command::Project(crate::project_info::ProjectCommand::Import(not_a_workspace));
        assert!(command::apply(&mut workspace, &cmd, &stamp()).is_err());
    }

    #[test]
    fn an_archive_read_from_bytes_gives_the_same_command_and_assets_as_one_read_from_a_file() {
        let from = tempfile::tempdir().unwrap();
        let (workspace, project, asset) = project_with_an_image(&from.path().join("assets"));
        let file = from.path().join("house.fcproject");
        export(&workspace, project, &from.path().join("assets"), &file).unwrap();
        let bytes = std::fs::read(&file).unwrap();
        let (to_file, to_bytes) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());

        let from_file = read(&file, &to_file.path().join("assets")).unwrap();
        let from_bytes = read_bytes(&bytes, &to_bytes.path().join("assets")).unwrap();

        assert_eq!(from_file, from_bytes);
        assert!(assets::asset_path(&to_bytes.path().join("assets"), &asset).is_file());
    }

    #[test]
    fn bytes_that_are_not_an_archive_are_refused_and_write_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let assets_dir = dir.path().join("assets");
        assert!(read_bytes(b"", &assets_dir).is_err());
        assert!(read_bytes(b"PK\x03\x04 truncated", &assets_dir).is_err());
        assert!(!assets_dir.exists());
    }

    #[test]
    fn an_archive_without_a_workspace_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        zip.start_file("notes.txt", zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(b"not a project").unwrap();
        let bytes = zip.finish().unwrap().into_inner();
        let error = read_bytes(&bytes, &dir.path().join("assets")).unwrap_err();
        assert!(error.contains("no workspace.json"), "{error}");
    }

    #[test]
    fn an_entry_that_names_a_path_outside_the_assets_folder_is_not_written() {
        let dir = tempfile::tempdir().unwrap();
        let assets_dir = dir.path().join("assets");
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("assets/../escape.png", options).unwrap();
        zip.write_all(b"x").unwrap();
        let bytes = zip.finish().unwrap().into_inner();
        // Refused for lacking a workspace, and nothing was written on the way.
        assert!(read_bytes(&bytes, &assets_dir).is_err());
        assert!(!dir.path().join("escape.png").exists());
        assert!(!assets_dir.join("escape.png").exists());
    }
}

//! The sample project that ships inside the program: one `.fcproject` archive (`project_archive.rs`) that a first
//! run and "Open sample project" (and the `project_import_sample` tool) add as a normal project.
//!
//! The bytes live here, in the crate both the app and the MCP server depend on, so the program carries one copy.
//! Whoever opens it passes [`ARCHIVE`] (or, in a test, another archive) to [`import_command`], which copies the
//! archive's files into the project folder's assets and returns the `project_import` command.

use crate::command::{Command, CommandError};
use crate::project_info::ProjectCommand;
use crate::workspace::Workspace;
use std::path::Path;

/// The sample project's archive, built into the program.
// The file is "Hollow Pines: launch kit", built by `scripts/sample/build_hollow_pines.py` through fc-mcp and exported
// over this path (`docs/sample-project.md`). Rebuild it with the script; nothing else changes when it is replaced.
pub static ARCHIVE: &[u8] = include_bytes!("../../fc-app/assets/sample/hollow-pines.fcproject");

/// Most bytes the archive may have: it ships inside the program (30 MB).
pub const MAX_ARCHIVE_BYTES: usize = 30 * 1024 * 1024;

/// The `project_import` command for `archive`: copies its files into `assets_dir` and names the new project
/// `name` (default: the name inside the archive).
pub fn import_command(archive: &[u8], assets_dir: &Path, name: Option<String>) -> Result<Command, String> {
    let mut command = crate::project_archive::read_bytes(archive, assets_dir)?;
    if let Command::Project(ProjectCommand::Import(import)) = &mut command {
        import.name = name;
    }
    Ok(command)
}

/// [`import_command`] for a project that is already in `ws`: a second copy gets a number ("Hollow Pines 2"), so
/// the two stay apart on Home.
pub fn import_command_beside(archive: &[u8], assets_dir: &Path, ws: &Workspace) -> Result<Command, String> {
    let mut command = import_command(archive, assets_dir, None)?;
    let Command::Project(ProjectCommand::Import(import)) = &mut command else {
        return Err("the archive did not give a project import".into());
    };
    let archived = Workspace::from_json(&import.workspace.to_string()).map_err(|error| error.to_string())?;
    let archived_name = archived.projects.first().and_then(|project| archived.board(*project)).map(|board| &board.name);
    let Some(archived_name) = archived_name else { return Err("the archive has no project".into()) };
    let taken: Vec<&str> = ws.projects.iter().filter_map(|project| ws.board(*project)).map(|board| board.name.as_str()).collect();
    import.name = free_name(archived_name, &taken);
    Ok(command)
}

/// `name` when no project has it, else `name 2`, `name 3`, … (the first free one). `None` keeps the archive's name.
fn free_name(name: &str, taken: &[&str]) -> Option<String> {
    if !taken.contains(&name) {
        return None;
    }
    (2..).map(|number| format!("{name} {number}")).find(|candidate| !taken.contains(&candidate.as_str()))
}

/// Applies the sample's import to an empty workspace: the first run's workspace.
pub fn first_workspace(archive: &[u8], assets_dir: &Path) -> Result<Workspace, String> {
    let command = import_command(archive, assets_dir, None)?;
    let mut ws = Workspace::default();
    let stamp = crate::author::Stamp::now(crate::author::Author::User);
    crate::command::apply(&mut ws, &command, &stamp).map_err(|CommandError(message)| message)?;
    Ok(ws)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets;
    use std::io::Read;

    #[test]
    fn the_archive_fits_in_what_the_program_may_carry() {
        assert!(ARCHIVE.len() <= MAX_ARCHIVE_BYTES, "the sample archive is {} bytes", ARCHIVE.len());
    }

    #[test]
    fn the_archive_reads_and_becomes_one_project_with_its_boards() {
        let dir = tempfile::tempdir().unwrap();
        let ws = first_workspace(ARCHIVE, &dir.path().join("assets")).unwrap();
        assert_eq!(ws.projects.len(), 1);
        let project = ws.projects[0];
        assert!(ws.board(project).is_some_and(|board| !board.name.is_empty()));
        for board in ws.boards.values() {
            let is_reachable = board.id == project || board.parent.is_some_and(|parent| ws.board(parent).is_some());
            assert!(is_reachable, "board {} ({}) hangs from nothing", board.id, board.name);
        }
    }

    #[test]
    fn the_sample_keeps_its_comment_threads_and_its_people_on_import() {
        let dir = tempfile::tempdir().unwrap();
        let ws = first_workspace(ARCHIVE, &dir.path().join("assets")).unwrap();
        let threads = ws
            .boards
            .values()
            .flat_map(|board| board.doc.items.iter())
            .filter(|item| matches!(item.kind, crate::model::ItemKind::Comment(_)))
            .count();
        assert!(threads >= 3, "the sample's comment threads came in: {threads}");
        for name in ["Mara Ilves", "Theo Brandt", "June Okafor"] {
            assert!(ws.people.iter().any(|person| person.name == name), "{name} came in: {:?}", ws.people);
        }
    }

    #[test]
    fn every_asset_the_boards_name_is_inside_the_archive() {
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(ARCHIVE)).unwrap();
        let mut json = String::new();
        zip.by_name("workspace.json").unwrap().read_to_string(&mut json).unwrap();
        let named = crate::project_archive::named_assets(&json);
        let missing: Vec<&String> = named.iter().filter(|id| zip.by_name(&format!("assets/{id}")).is_err()).collect();
        assert!(missing.is_empty(), "named by the boards but not in the archive: {missing:?}");
    }

    #[test]
    fn every_file_in_the_archive_lands_in_the_assets_folder_under_its_own_hash() {
        let dir = tempfile::tempdir().unwrap();
        let assets_dir = dir.path().join("assets");
        first_workspace(ARCHIVE, &assets_dir).unwrap();
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(ARCHIVE)).unwrap();
        for index in 0..zip.len() {
            let name = zip.by_index(index).unwrap().name().unwrap().into_owned();
            let Some(id) = name.strip_prefix("assets/") else { continue };
            assert!(assets::asset_path(&assets_dir, id).is_file(), "{id} was skipped on the way out");
        }
    }

    #[test]
    fn a_second_copy_is_numbered_and_a_third_takes_the_next_number() {
        assert_eq!(free_name("Hollow Pines", &[]), None);
        assert_eq!(free_name("Hollow Pines", &["Other"]), None);
        assert_eq!(free_name("Hollow Pines", &["Hollow Pines"]), Some("Hollow Pines 2".into()));
        assert_eq!(free_name("Hollow Pines", &["Hollow Pines", "Hollow Pines 2"]), Some("Hollow Pines 3".into()));
    }

    #[test]
    fn importing_beside_an_existing_copy_names_the_new_project_apart() {
        let dir = tempfile::tempdir().unwrap();
        let assets_dir = dir.path().join("assets");
        let mut ws = first_workspace(ARCHIVE, &assets_dir).unwrap();
        let first_name = ws.board(ws.projects[0]).unwrap().name.clone();
        let command = import_command_beside(ARCHIVE, &assets_dir, &ws).unwrap();
        let stamp = crate::author::Stamp::now(crate::author::Author::User);
        crate::command::apply(&mut ws, &command, &stamp).unwrap();
        assert_eq!(ws.projects.len(), 2);
        assert_eq!(ws.board(ws.projects[1]).unwrap().name, format!("{first_name} 2"));
    }

    #[test]
    fn a_broken_archive_is_an_error_not_a_panic() {
        let dir = tempfile::tempdir().unwrap();
        assert!(first_workspace(b"not a zip", &dir.path().join("assets")).is_err());
    }
}

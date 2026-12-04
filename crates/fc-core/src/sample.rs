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
    fn the_sample_imports_with_no_board_reference_left_pointing_at_a_board_that_is_not_there() {
        let dir = tempfile::tempdir().unwrap();
        let ws = first_workspace(ARCHIVE, &dir.path().join("assets")).unwrap();
        let dangling = crate::board_refs::dangling(&ws);
        assert!(dangling.is_empty(), "dangling board references: {dangling:#?}");
        // The two hero previews (project canvas, mood board) show the Hero animation page, not "frame deleted".
        let previews: Vec<_> = ws
            .boards
            .values()
            .flat_map(|board| board.doc.items.iter())
            .filter_map(|item| match &item.kind {
                crate::model::ItemKind::FramePreview(preview) => Some(preview),
                _ => None,
            })
            .collect();
        assert!(previews.len() >= 2, "the sample sends its hero animation to Draft twice: {}", previews.len());
        for preview in previews {
            let space = ws.board(preview.board).expect("the preview's design space is there");
            let frame = space.doc.item(preview.frame).expect("the previewed frame is there");
            assert!(matches!(frame.kind, crate::model::ItemKind::Frame(_)), "{} is a frame", frame.name);
        }
    }

    /// The sample as the app has it right after the first run: every board of the project, in `ws`.
    fn imported() -> (Workspace, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let ws = first_workspace(ARCHIVE, &dir.path().join("assets")).unwrap();
        (ws, dir)
    }

    fn draft_boards(ws: &Workspace) -> impl Iterator<Item = &crate::workspace::Board> {
        ws.boards.values().filter(|board| board.kind == crate::workspace::BoardKind::Board)
    }

    #[test]
    fn walls_are_already_laid_out_the_way_the_app_lays_them_out_when_it_opens_a_board() {
        let (ws, _dir) = imported();
        for board in draft_boards(&ws) {
            let mut laid_out = board.doc.clone();
            crate::wall::layout(&mut laid_out);
            for (stored, after) in board.doc.items.iter().zip(&laid_out.items) {
                let (a, b) = (stored.transform, after.transform);
                let moved = (a.pos - b.pos).length().max((a.size - b.size).length());
                assert!(moved < 0.5, "{}: \"{}\" moves {moved} when the board opens", board.name, stored.name);
            }
        }
    }

    /// The app sizes a picture card once, when its file's size is known, to the picture's shape plus the caption row
    /// (`canvas/cards/media.rs`, `aspect_fit`); it moves the card when the stored height differs by more than 1. The
    /// rule is `kinds::image::card_height`, and the file's size is its header's, which is what the app decodes.
    /// Videos are left out: their size comes from ffprobe, which a test can't count on.
    #[test]
    fn every_picture_card_already_has_the_height_the_app_gives_it_when_it_shows_the_file() {
        use crate::kinds::image::{card_height, shown_aspect};
        use crate::model::ItemKind;
        let (ws, dir) = imported();
        let assets_dir = dir.path().join("assets");
        let mut wrong = Vec::new();
        let mut checked = 0;
        for board in draft_boards(&ws) {
            for item in &board.doc.items {
                let ItemKind::Media { asset, media } = &item.kind else { continue };
                if *media == crate::assets::MediaKind::Video {
                    continue;
                }
                let size = imagesize::size(assets::asset_path(&assets_dir, asset)).unwrap();
                let crop = item.image.as_ref().and_then(|edits| edits.crop);
                let aspect = shown_aspect([size.width as u32, size.height as u32], crop);
                let expected = card_height(item.transform.size.x, aspect, !item.caption.is_empty());
                checked += 1;
                if (expected - item.transform.size.y).abs() > 1.0 {
                    let stored = item.transform.size.y;
                    wrong.push(format!("{} / \"{}\": stored {stored:.0}, the app makes it {expected:.0}", board.name, item.name));
                }
            }
        }
        assert!(checked > 30, "the check saw the pictures: {checked}");
        assert!(wrong.is_empty(), "{} picture cards change height when the app shows them:\n{}", wrong.len(), wrong.join("\n"));
    }

    #[test]
    fn no_two_top_level_cards_of_a_draft_board_overlap() {
        let (ws, _dir) = imported();
        for board in draft_boards(&ws) {
            let name = |id| board.doc.item(id).map_or_else(|| id.to_string(), |item| format!("{} \"{}\"", item.kind.label(), item.name));
            let overlaps: Vec<String> = crate::draft_check::top_level_overlaps(&board.doc)
                .into_iter()
                .map(|(a, b)| format!("{} on {}", name(a), name(b)))
                .collect();
            assert!(overlaps.is_empty(), "{}: {overlaps:#?}", board.name);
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

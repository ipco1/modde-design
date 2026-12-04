//! The sample project the app ships with (`fc_core::sample`): what a first run opens, and what "Open sample
//! project" on Home and in the app menu adds.
//!
//! Both go through the real `project_import` command, so the sample is a normal saved project: its files are copied
//! into the project folder's `assets/` and the user can edit, rename or delete it. `demo.rs` stays only for the case
//! where the archive can't be read.

use crate::app::FrankApp;
use crate::demo;
use fc_core::{Workspace, project};
use std::path::Path;

/// What a first run starts with.
pub(crate) struct FirstRun {
    pub ws: Workspace,
    /// The line the status bar starts with.
    pub status: String,
    /// Whether `ws` is the sample project, which isn't on disk yet: the app saves it as soon as it can.
    pub is_sample: bool,
}

/// The workspace of a project folder with nothing in it: the sample project, or the small demo board when the
/// archive can't be read (the reason goes on the status line).
pub(crate) fn first_run(assets_dir: &Path) -> FirstRun {
    let Some(archive) = bundled_archive() else {
        return FirstRun { ws: demo::workspace(), status: "New workspace".to_owned(), is_sample: false };
    };
    match fc_core::sample::first_workspace(archive, assets_dir) {
        Ok(ws) => FirstRun { ws, status: "New workspace with the sample project".to_owned(), is_sample: true },
        Err(error) => {
            let status = format!("Could not open the sample project: {error}. This board is a small demo instead.");
            FirstRun { ws: demo::workspace(), status, is_sample: false }
        }
    }
}

/// Home's and the app menu's "Open sample project": adds a fresh copy of the sample as a new project (a second
/// one is numbered) and opens it. On failure the status line says why and nothing changes.
pub(crate) fn open_sample(app: &mut FrankApp) {
    let Some(archive) = bundled_archive() else {
        app.status = "This build has no sample project".to_owned();
        return;
    };
    let assets_dir = project::assets_dir(&app.root);
    let command = match fc_core::sample::import_command_beside(archive, &assets_dir, &app.ws) {
        Ok(command) => command,
        Err(error) => {
            app.status = format!("Could not open the sample project: {error}");
            return;
        }
    };
    // A refusal (editing is locked, a room is read only) is already on the status line.
    let Ok(outcome) = app.dispatch(command) else { return };
    let Some(&imported) = outcome.boards.first() else { return };
    app.dashboard_ui.is_open = false;
    app.open_board(imported);
    app.status = "Opened the sample project".to_owned();
}

#[cfg(not(test))]
fn bundled_archive() -> Option<&'static [u8]> {
    Some(fc_core::sample::ARCHIVE)
}

#[cfg(test)]
thread_local! {
    /// The archive this test's thread uses. None until a test sets one, so the many tests that open a fresh folder
    /// keep the small demo board instead of copying the whole sample into every temporary folder.
    static TEST_ARCHIVE: std::cell::Cell<Option<&'static [u8]>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
fn bundled_archive() -> Option<&'static [u8]> {
    TEST_ARCHIVE.with(std::cell::Cell::get)
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::{BoardKind, command};
    use std::path::PathBuf;

    /// Makes this test's first runs and "Open sample project" use `archive`.
    fn use_archive(archive: &'static [u8]) {
        TEST_ARCHIVE.with(|cell| cell.set(Some(archive)));
    }

    fn use_bundled_archive() {
        use_archive(fc_core::sample::ARCHIVE);
    }

    fn project_names(app: &FrankApp) -> Vec<String> {
        app.ws.projects.iter().filter_map(|id| app.ws.board(*id)).map(|board| board.name.clone()).collect()
    }

    fn fresh_folder() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("project");
        (dir, root)
    }

    #[test]
    fn a_first_run_in_an_empty_folder_shows_the_sample_project_and_saves_it() {
        use_bundled_archive();
        let (_dir, root) = fresh_folder();
        let mut app = FrankApp::new(Some(root.clone()));
        let names = project_names(&app);
        // The demo board has two projects; the sample is one.
        assert_eq!(names.len(), 1, "{names:?}");
        assert!(app.status.contains("sample project"), "{}", app.status);
        assert_eq!(app.current, app.ws.projects[0]);

        // Closing the window writes what is waiting.
        eframe::App::on_exit(&mut app);
        let saved = project::load(&root).unwrap().expect("the first run was saved");
        assert_eq!(saved.projects.len(), 1);
        assert_eq!(saved.board(saved.projects[0]).unwrap().name, names[0]);
    }

    #[test]
    fn a_first_run_copies_the_samples_files_into_the_project_folder() {
        use_bundled_archive();
        let (_dir, root) = fresh_folder();
        let app = FrankApp::new(Some(root.clone()));
        let named = fc_core::project_archive::named_assets(&app.ws.to_json());
        for asset in named {
            let path = fc_core::assets::asset_path(&project::assets_dir(&root), &asset);
            assert!(path.is_file(), "{asset} is named by a board but not in assets/");
        }
    }

    #[test]
    fn every_board_of_the_sample_opens() {
        use_bundled_archive();
        let (_dir, root) = fresh_folder();
        let mut app = FrankApp::new(Some(root));
        let boards: Vec<_> = app.ws.boards.values().map(|board| (board.id, board.kind)).collect();
        assert!(!boards.is_empty());
        for (id, kind) in boards {
            app.open_board(id);
            // A project's documents board is never a canvas: its pages open in the page editor.
            let expected = if kind == BoardKind::Pages { None } else { Some(id) };
            if let Some(expected) = expected {
                assert_eq!(app.current, expected, "board {id} did not open");
            }
        }
    }

    #[test]
    fn open_sample_project_twice_adds_two_projects_with_different_names() {
        let (_dir, root) = fresh_folder();
        let mut app = FrankApp::new(Some(root));
        let before = app.ws.projects.len();
        use_bundled_archive();

        open_sample(&mut app);
        let first = app.current;
        open_sample(&mut app);
        let second = app.current;

        assert_eq!(app.ws.projects.len(), before + 2);
        assert_ne!(first, second);
        assert!(app.ws.projects.contains(&first) && app.ws.projects.contains(&second));
        let names = project_names(&app);
        let unique: std::collections::BTreeSet<&String> = names.iter().collect();
        assert_eq!(unique.len(), names.len(), "two projects share a name: {names:?}");
        assert!(!app.dashboard_ui.is_open, "the new project is on screen");
    }

    #[test]
    fn open_sample_project_is_one_undo_step() {
        let (_dir, root) = fresh_folder();
        let mut app = FrankApp::new(Some(root));
        let before = app.ws.projects.len();
        use_bundled_archive();
        open_sample(&mut app);
        assert_eq!(app.ws.projects.len(), before + 1);
        app.commit_history();
        app.undo();
        assert_eq!(app.ws.projects.len(), before);
    }

    #[test]
    fn a_broken_archive_falls_back_to_the_demo_and_says_why() {
        use_archive(b"PK\x03\x04 not really a project");
        let (_dir, root) = fresh_folder();
        let app = FrankApp::new(Some(root));
        assert_eq!(project_names(&app)[0], "The Manor");
        assert!(app.status.contains("sample project"), "{}", app.status);
    }

    #[test]
    fn a_broken_archive_makes_open_sample_project_a_message_and_no_project() {
        let (_dir, root) = fresh_folder();
        let mut app = FrankApp::new(Some(root));
        let before = app.ws.projects.len();
        use_archive(b"not a zip");
        open_sample(&mut app);
        assert_eq!(app.ws.projects.len(), before);
        assert!(app.status.contains("Could not open the sample project"), "{}", app.status);
    }

    #[test]
    fn a_project_folder_the_app_cannot_read_is_not_replaced_by_the_sample() {
        use_bundled_archive();
        let (_dir, root) = fresh_folder();
        std::fs::create_dir_all(&root).unwrap();
        let broken = root.join("workspace.json");
        std::fs::write(&broken, "{ this is not a workspace").unwrap();
        let mut app = FrankApp::new(Some(root.clone()));
        assert_eq!(project_names(&app)[0], "The Manor");
        eframe::App::on_exit(&mut app);
        assert_eq!(std::fs::read_to_string(&broken).unwrap(), "{ this is not a workspace");
        assert!(!project::assets_dir(&root).exists(), "no sample files were copied into it");
    }

    /// Writes the placeholder archive from the app's own demo board: `cargo test -p fc-app write_the_placeholder --
    /// --ignored --nocapture`. It also prints the file in base64, for a build machine whose disk isn't this one.
    // ponytail: the placeholder holds the demo's first project and no files; the real sample is exported over it.
    #[test]
    #[ignore = "writes crates/fc-app/assets/sample/hollow-pines.fcproject"]
    fn write_the_placeholder_sample_archive() {
        let ws = demo::workspace();
        let first_project = ws.projects[0];
        let dir = tempfile::tempdir().unwrap();
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/sample/hollow-pines.fcproject");
        let summary = fc_core::project_archive::export(&ws, first_project, &dir.path().join("assets"), &path).unwrap();
        println!("wrote {} ({} boards, {} files)", summary.path, summary.boards, summary.assets);
        let bytes = std::fs::read(&path).unwrap();
        println!("BASE64-BEGIN\n{}\nBASE64-END", base64_of(&bytes));
        // The placeholder is a real project: it reads back.
        let check = tempfile::tempdir().unwrap();
        let read = fc_core::project_archive::read_bytes(&bytes, &check.path().join("assets")).unwrap();
        let mut empty = Workspace::default();
        let stamp = fc_core::Stamp::now(fc_core::Author::User);
        command::apply(&mut empty, &read, &stamp).unwrap();
        assert_eq!(empty.projects.len(), 1);
    }

    fn base64_of(bytes: &[u8]) -> String {
        const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut text = String::new();
        for chunk in bytes.chunks(3) {
            let triple = chunk.iter().enumerate().fold(0u32, |acc, (index, byte)| acc | u32::from(*byte) << (16 - 8 * index));
            for index in 0..4 {
                if index <= chunk.len() {
                    text.push(char::from(DIGITS[(triple >> (18 - 6 * index) & 63) as usize]));
                } else {
                    text.push('=');
                }
            }
        }
        text
    }
}

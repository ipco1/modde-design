//! Session-local tabs over boards in one open workspace.

use crate::app::FrankApp;
use crate::icons::Icon;
use crate::widgets::{self, ButtonKind, ButtonSize, IconButtonSize, TooltipExt};
use eframe::egui;
use fc_core::remote::{DocumentTabs, DocumentTabsStatus};

// ponytail: tabs are session-local and limited to one workspace; native file windows need separate writers.
const MAX_TABS: usize = 12;
const TAB_TITLE_WIDTH: f32 = 120.0;
const TAB_HEIGHT: f32 = 28.0;

pub fn apply(app: &mut FrankApp, command: DocumentTabs) -> Result<DocumentTabsStatus, String> {
    let tabs = &mut app.boards_ui.document_tabs;
    tabs.retain(|board| app.ws.board(*board).is_some());
    match command {
        DocumentTabs::List => {}
        DocumentTabs::Open { board } => {
            if app.ws.board(board).is_none() {
                return Err(format!("board {board} does not exist"));
            }
            if !tabs.contains(&board) {
                if tabs.len() >= MAX_TABS {
                    return Err(format!("Close a document tab before opening another ({MAX_TABS} maximum)"));
                }
                tabs.push(board);
            }
            app.dashboard_ui.is_open = false;
            app.open_board(board);
        }
        DocumentTabs::Close { board } => {
            let index = tabs.iter().position(|tab| *tab == board).ok_or("That document tab is not open")?;
            tabs.remove(index);
            if board == app.current
                && let Some(&next) = tabs.get(index).or_else(|| tabs.last())
            {
                app.open_board(next);
            }
        }
    }
    let tabs = app.boards_ui.document_tabs.clone();
    Ok(DocumentTabsStatus { current_board: app.current, tabs })
}

pub fn run(app: &mut FrankApp, command: DocumentTabs) {
    if let Err(message) = apply(app, command) {
        app.status = message;
    }
}

pub fn open_project(app: &mut FrankApp) {
    let file = rfd::FileDialog::new()
        .set_title("Open project")
        .set_directory(&app.root)
        .add_filter("Modde workspace", &["json"])
        .pick_file();
    let Some(file) = file else { return };
    match launch_project(&file, &app.root) {
        Ok(()) => app.status = "Opening project in a new window".into(),
        Err(error) => app.status = error,
    }
}

fn launch_project(file: &std::path::Path, current_root: &std::path::Path) -> Result<(), String> {
    let root = project_root(file)?;
    if current_root.canonicalize().is_ok_and(|current| current == root) {
        return Err("This workspace is already open in this window".into());
    }
    let executable = std::env::current_exe().map_err(|error| error.to_string())?;
    // ponytail: windows are separate processes so each has its own canvas, project and autosave worker.
    std::process::Command::new(executable).arg(root).spawn()
        .map_err(|error| format!("Could not open the project window: {error}"))?;
    Ok(())
}

fn project_root(file: &std::path::Path) -> Result<std::path::PathBuf, String> {
    if !file.is_file() || !file.file_name().and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case(fc_core::project::WORKSPACE_FILE))
    {
        return Err("Choose an existing Modde workspace.json file".into());
    }
    let root = file.parent().ok_or("The workspace has no parent folder")?;
    root.canonicalize().map_err(|error| format!("Could not open {}: {error}", root.display()))
}

pub fn show(app: &mut FrankApp, ui: &mut egui::Ui) {
    let tabs = &mut app.boards_ui.document_tabs;
    tabs.retain(|board| app.ws.board(*board).is_some());
    if tabs.is_empty() {
        return;
    }

    // ponytail: the compact strip lives over the canvas, not in OS-level tabs.
    let mut command = None;
    let mut wants_open = false;
    widgets::docked_frame().show(ui, |ui| {
        egui::ScrollArea::horizontal().auto_shrink([false, true]).show(ui, |ui| {
            ui.horizontal(|ui| {
                for &board in tabs.iter() {
                    let Some(document) = app.ws.board(board) else { continue };
                    ui.push_id(board, |ui| {
                        let label = egui::Button::selectable(board == app.current, &document.name).truncate();
                        if ui.add_sized([TAB_TITLE_WIDTH, TAB_HEIGHT], label).tooltip(&document.name).clicked() {
                            command = Some(DocumentTabs::Open { board });
                        }

                        if widgets::icon_button(ui, Icon::X, IconButtonSize::Small, false, "Close tab").clicked() {
                            command = Some(DocumentTabs::Close { board });
                        }
                    });
                }
                wants_open = widgets::button(ui, ButtonKind::Ghost, ButtonSize::Small, None, "Open project…").clicked();
            });
        });
    });
    if let Some(command) = command {
        run(app, command);
    }
    if wants_open {
        open_project(app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::command::ProjectCreate;

    #[test]
    fn project_picker_rejects_other_json_and_does_not_reopen_the_current_workspace() {
        let dir = std::env::temp_dir().join(format!("fc-t6-project-picker-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let other = dir.join("unrelated.json");
        std::fs::write(&other, "{}").unwrap();
        assert!(project_root(&other).is_err());
        let workspace = dir.join(fc_core::project::WORKSPACE_FILE);
        std::fs::write(&workspace, "{}").unwrap();
        assert_eq!(project_root(&workspace).unwrap(), dir.canonicalize().unwrap());
        assert!(launch_project(&workspace, &dir).unwrap_err().contains("already open"));
        std::fs::remove_file(workspace).unwrap();
        std::fs::remove_file(other).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn document_tabs_deduplicate_and_close_to_the_neighbor_without_changing_the_workspace() {
        let root = std::env::temp_dir().join(format!("fc-t6-tabs-{}", std::process::id()));
        let mut app = FrankApp::new(Some(root.clone()));
        let home = app.current;
        let create = fc_core::Command::ProjectCreate(ProjectCreate { name: "Brand guide".to_owned() });
        let guide = app.dispatch(create).unwrap().boards[0];
        let workspace = app.snapshot();
        apply(&mut app, DocumentTabs::Open { board: home }).unwrap();
        apply(&mut app, DocumentTabs::Open { board: guide }).unwrap();
        let duplicate = apply(&mut app, DocumentTabs::Open { board: guide }).unwrap();
        assert_eq!(duplicate.tabs, vec![home, guide]);
        assert_eq!(duplicate.current_board, guide);
        let closed = apply(&mut app, DocumentTabs::Close { board: guide }).unwrap();
        assert_eq!(closed, DocumentTabsStatus { current_board: home, tabs: vec![home] });
        assert!(apply(&mut app, DocumentTabs::Close { board: guide }).is_err());
        assert_eq!(app.snapshot().to_json(), workspace.to_json());
        drop(app);
        if root.exists() {
            std::fs::remove_dir_all(root).unwrap();
        }
    }
}

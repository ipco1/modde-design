//! Showing and taking a board out of the app: `present` (DR13, live only), `board_export` (DR14.1: pictures are
//! drawn by the app, so live only; a document or a zip of the files is written from the data, live or offline),
//! `project_export`, `project_import` (DR14.4, one-file project archives, live or offline) and
//! `project_import_sample` (the sample project the program carries).
//! Locking editing for the user is `view_set` `editing_locked`.

use super::{Desc, Tool, parse, to_json};
use crate::Server;
use fc_core::export::board_document::{SubBoards, only_items};
use fc_core::export::board_files::write_file;
use fc_core::remote::{BoardExport, PresentSet, Request, ViewCommand};
use fc_core::{BoardId, Document, project, project_archive, sample};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;

/// Exports a project (a top-level board) with every board inside it and the files they use as one
/// `.fcproject` file (sidebar project menu or canvas menu "Export project…"). Reads the project as saved on disk;
/// the app saves within a second of a change. Nothing on the board changes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectExportArgs {
    pub project: BoardId,
    /// Absolute path of the file to write, usually ending in `.fcproject`. Its folder must exist.
    pub path: String,
}

/// Adds a project from a `.fcproject` file made by `project_export` (canvas menu "Import project…"), as a new last
/// project with fresh ids. Keeps its comment threads and adds the people it names (a person with the same name is
/// reused; `people` lists those added). Its files go into this project folder's assets. Returns the new project
/// first, then its boards.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectImportArgs {
    /// Absolute path of the `.fcproject` file.
    pub path: String,
    /// A new name for the imported project. Default: its name in the file.
    #[serde(default)]
    pub name: Option<String>,
}

/// Adds a fresh copy of the sample project that ships with the program (Home's and the app menu's "Open sample
/// project"), as a new last project. Its files go into this project folder's assets. Returns the new project first,
/// then its boards.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectImportSampleArgs {
    /// A name for the new project. Default: the sample's own name (the app numbers a second copy, "… 2").
    #[serde(default)]
    pub name: Option<String>,
}

pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool {
            name: "present",
            desc: Desc::Schema(
                "Live mode only: presents the board, the selection, its zones as slides, or one free wall step by step (mode wall, with item).",
            ),
            schema: || schemars::schema_for!(PresentSet),
            run: |server, args| {
                let view = ViewCommand::Present(parse::<PresentSet>(args)?);
                server.live_only(&Request::View { view })
            },
        },
        Tool {
            name: "board_export",
            desc: Desc::Hand(
                "Exports a board like the canvas menu's Export board. PNG, JPEG and PDF are pictures the app draws \
                 (live mode only). Markdown, plain_text and word write the board's words in reading order as a \
                 document; zip writes every file of the board (pictures, GIFs, videos, sounds, attachments) under \
                 the cards' names. Those work without the app. `items` limits any of them to those cards; \
                 `include_boards` also reads the boards inside (each under a heading with its name; the zip holds \
                 their files too).",
            ),
            schema: || schemars::schema_for!(BoardExport),
            run: board_export,
        },
        Tool {
            name: "prefs_set",
            desc: Desc::Schema("Live mode only: changes the user's preferences."),
            schema: || schemars::schema_for!(fc_core::remote::PrefsSet),
            run: |server, args| {
                let view = ViewCommand::PrefsSet(parse::<fc_core::remote::PrefsSet>(args)?);
                server.live_only(&Request::View { view })
            },
        },
        Tool {
            name: "project_export",
            desc: Desc::Schema("Exports a project as one .fcproject file."),
            schema: || schemars::schema_for!(ProjectExportArgs),
            run: project_export,
        },
        Tool {
            name: "project_import",
            desc: Desc::Schema("Adds a project from a .fcproject file."),
            schema: || schemars::schema_for!(ProjectImportArgs),
            run: project_import,
        },
        Tool {
            name: "project_import_sample",
            desc: Desc::Schema("Adds a copy of the built-in sample project."),
            schema: || schemars::schema_for!(ProjectImportSampleArgs),
            run: project_import_sample,
        },
    ]
}

/// `board_export`: a picture goes to the app, which draws it; a document or a zip is written here from the data.
fn board_export(server: &mut Server, args: Value) -> Result<Value, String> {
    let request = parse::<BoardExport>(args)?;
    if request.format.is_picture() {
        // The app writes the picture, so the refusal has to come before the request leaves.
        super::page::output_file(&request.path, "path", server.root(), request.overwrite)?;
        let view = ViewCommand::BoardExport(request);
        return server.live_only(&Request::View { view });
    }
    if request.zone.is_some() {
        return Err("a document or a zip has no zones: leave `zone` out".into());
    }
    let path = super::page::output_file(&request.path, "path", server.root(), request.overwrite)?;
    let view = super::page::board_view(server, request.board)?;
    let board = Document { items: view.items, links: view.links, ..Document::default() };
    let board = only_items(&board, &request.items);
    let sub_boards = if request.include_boards {
        SubBoards::gather(request.board, &board, |id| {
            let sub_view = super::page::board_view(server, id).ok()?;
            Some((sub_view.name, Document { items: sub_view.items, links: sub_view.links, ..Document::default() }))
        })
    } else {
        SubBoards::default()
    };
    let assets_dir = project::assets_dir(server.root());
    let exported = write_file(&board, &sub_boards, &view.name, request.format, &view.project.colors, &assets_dir, &path)?;
    to_json(exported)
}

fn absolute(path: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(path);
    if path.is_absolute() { Ok(path) } else { Err("path must be absolute".into()) }
}

fn project_export(server: &mut Server, args: Value) -> Result<Value, String> {
    let args = parse::<ProjectExportArgs>(args)?;
    let path = absolute(&args.path)?;
    let assets_dir = project::assets_dir(server.root());
    let workspace = project::load(server.root())?.ok_or("the project folder has no workspace yet")?;
    let summary = project_archive::export(&workspace, args.project, &assets_dir, &path)?;
    to_json(summary)
}

fn project_import(server: &mut Server, args: Value) -> Result<Value, String> {
    let args = parse::<ProjectImportArgs>(args)?;
    let path = absolute(&args.path)?;
    let assets_dir = project::assets_dir(server.root());
    let mut command = project_archive::read(&path, &assets_dir)?;
    if let fc_core::Command::Project(fc_core::project_info::ProjectCommand::Import(import)) = &mut command {
        import.name = args.name;
    }
    server.apply(command).and_then(to_json)
}

fn project_import_sample(server: &mut Server, args: Value) -> Result<Value, String> {
    let args = parse::<ProjectImportSampleArgs>(args)?;
    let assets_dir = project::assets_dir(server.root());
    let command = sample::import_command(sample::ARCHIVE, &assets_dir, args.name)?;
    server.apply(command).and_then(to_json)
}

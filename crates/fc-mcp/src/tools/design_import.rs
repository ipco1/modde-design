//! `design_import_file`: a Sketch or Figma file on this machine as Design pages (I7.1, I7.2). The tool reads the
//! file and its pictures here, then applies one `PagesCommand::Import`, live or offline, so the app shows the pages
//! as they come in. What the importer left out comes back in the outcome's `notes`.

use super::{Desc, Tool, parse, to_json};
use crate::Server;
use fc_core::design_pages::PagesCommand;
use fc_core::{BoardId, Command, design_import, project};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;

/// Imports the pages of a Sketch (`.sketch`) or Figma (`.fig`) file as Design pages of a design space (Design: File ▸
/// Import, or drop the file on the canvas). Artboards and frames become frames; groups, rectangles, ellipses, shapes
/// (as pen paths), text, pictures and symbols or components come across with their fills, borders, shadows and blur.
/// Returns the pages as `boards`; `notes` lists what was dropped (`3 × clipping masks`). The file is read from this
/// machine's disk, so the path must be local. A `.fig` is read best effort: zstd-compressed files, FigJam boards and
/// gradient transforms are not supported, and a part that can't be read is refused or listed, never guessed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ImportFileArgs {
    /// Any page of the design space the pages join. If it is an empty page, the first imported page goes into it.
    pub board: BoardId,
    /// Absolute path of the `.sketch` or `.fig` file.
    pub path: String,
    /// Only these pages of the file, by name (case-insensitive). Default: every page.
    #[serde(default)]
    pub pages: Vec<String>,
}

pub(super) fn tools() -> Vec<Tool> {
    vec![Tool {
        name: "design_import_file",
        desc: Desc::Schema("Imports a Sketch or Figma file as Design pages."),
        schema: || schemars::schema_for!(ImportFileArgs),
        run: import_file,
    }]
}

fn import_file(server: &mut Server, args: Value) -> Result<Value, String> {
    let args = parse::<ImportFileArgs>(args)?;
    let path = PathBuf::from(&args.path);
    if !path.is_absolute() {
        return Err("path must be absolute".into());
    }
    let assets_dir = project::assets_dir(server.root());
    let import = design_import::read(args.board, &path, &assets_dir, &args.pages).map_err(|error| error.to_string())?;
    server.apply(Command::DesignPages(PagesCommand::Import(import))).and_then(to_json)
}

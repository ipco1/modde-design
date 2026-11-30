//! Design hand-off: `design_export_code` writes a node (a screen's frame) as HTML + CSS and as HTML with Tailwind
//! classes (`fc_core::export::code`), the same code the app's Export panel previews, copies and saves. Read only:
//! nothing on the board changes; `save_to` writes a hand-off folder.

use super::{Desc, Tool, parse, to_json};
use crate::Server;
use fc_core::export::code::{self, CodeNote};
use fc_core::project_info::ProjectFont;
use fc_core::query::BoardView;
use fc_core::remote::Request;
use fc_core::variables::Palette;
use fc_core::{BoardId, Id};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub(super) fn tools() -> Vec<Tool> {
    vec![Tool {
        name: "design_export_code",
        desc: Desc::Schema("Exports a design node as HTML and CSS, and as HTML with Tailwind classes."),
        schema: || schemars::schema_for!(DesignExportCode),
        run: design_export_code,
    }]
}

/// Exports a design node, usually a screen's frame, as code (Design: Export panel, Code): a page and its
/// stylesheet (auto layout as flexbox and CSS grid, variables as CSS custom properties with a `data-mode` per mode,
/// the bundled fonts as `@font-face`), and the same page with Tailwind classes. Returns the code and what it couldn't
/// carry over (`notes`). `save_to` writes a folder: `index.html`, `styles.css`, `tailwind.html`, `assets/`, `fonts/`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DesignExportCode {
    pub board: BoardId,
    /// The node to export, with what is inside it.
    pub item: Id,
    /// Also write the hand-off folder here (an absolute path; created if missing, files in it overwritten).
    #[serde(default)]
    pub save_to: Option<String>,
}

#[derive(Serialize)]
struct Exported {
    html: String,
    css: String,
    tailwind: String,
    width: f32,
    height: f32,
    assets: Vec<String>,
    fonts: Vec<String>,
    notes: Vec<CodeNote>,
    #[serde(skip_serializing_if = "Option::is_none")]
    saved_to: Option<String>,
}

fn design_export_code(server: &mut Server, args: Value) -> Result<Value, String> {
    let request = parse::<DesignExportCode>(args)?;
    let folder = request.save_to.as_deref().map(check_folder).transpose()?;
    let (doc, _) = server.board_doc(request.board)?;
    let (palette, project_fonts) = palette(server, request.board)?;
    let export = code::export(&doc, &palette, &project_fonts, request.item).map_err(|error| error.0)?;
    if let Some(folder) = &folder {
        let assets_dir = fc_core::project::assets_dir(server.root());
        fc_core::assets::write_hand_off(folder, &export.files(), &assets_dir)?;
    }
    to_json(Exported {
        html: export.html.clone(),
        css: export.css.clone(),
        tailwind: export.tailwind.clone(),
        width: export.size.x,
        height: export.size.y,
        assets: export.assets.clone(),
        fonts: export.fonts.iter().map(|font| format!("fonts/{}", font.file_name)).collect(),
        notes: export.notes,
        saved_to: folder.map(|folder| folder.display().to_string()),
    })
}

/// The project's variables and the board's mode, and the project's fonts, as the app's live board or the file on
/// disk has them.
fn palette(server: &mut Server, board: BoardId) -> Result<(Palette, Vec<ProjectFont>), String> {
    let view = server.query(&Request::Read { board }, |ws| {
        let view = fc_core::query::board_read(ws, board).ok_or_else(|| format!("board {board} does not exist"))?;
        to_json(view)
    })?;
    let view: BoardView = serde_json::from_value(view).map_err(|error| format!("unexpected board view: {error}"))?;
    let project = view.project;
    let fonts = project.fonts;
    let variables = project.variables.into_iter().map(|variable| (variable.name.clone(), variable)).collect();
    let collections =
        project.variable_collections.into_iter().map(|collection| (collection.name, collection.modes)).collect();
    let text_styles = project.text_styles.into_iter().map(|style| (style.name.clone(), style)).collect();
    let palette = Palette {
        variables,
        modes: fc_core::variables::modes_of(&project.variable_modes),
        collections,
        text_styles,
        board_mode: view.settings.variable_mode,
    };
    Ok((palette, fonts))
}

fn check_folder(path: &str) -> Result<std::path::PathBuf, String> {
    let path = crate::media::expand_tilde(path);
    if !path.is_absolute() {
        return Err("save_to must be an absolute path".into());
    }
    Ok(path)
}

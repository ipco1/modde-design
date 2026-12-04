//! Design hand-off: `design_export_code` writes a node (a screen's frame) as HTML + CSS, as HTML with Tailwind
//! classes and as React (`fc_core::export::code`), the same code the app's Export panel previews, copies and saves;
//! `design_export_assets` lists the images and logos of a frame and writes them as files with size and format
//! presets (`fc_core::export::assets_list`). Read only: nothing on the board changes; `save_to` and `folder`
//! write files.

use super::{Desc, Tool, parse, to_json};
use crate::Server;
use fc_core::export::assets_list::{self, AssetKind};
use fc_core::export::code::{self, CodeNote};
use fc_core::export::preset::{self, ExportPreset};
use fc_core::project_info::ProjectFont;
use fc_core::query::BoardView;
use fc_core::remote::Request;
use fc_core::variables::Palette;
use fc_core::{BoardId, Id};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool {
            name: "design_export_code",
            desc: Desc::Schema("Exports a design node as HTML and CSS, as HTML with Tailwind classes, and as React components."),
            schema: || schemars::schema_for!(DesignExportCode),
            run: design_export_code,
        },
        Tool {
            name: "design_export_assets",
            desc: Desc::Schema("Lists the images and logos of a frame and, with a folder, writes them as PNG and SVG files."),
            schema: || schemars::schema_for!(DesignExportAssets),
            run: design_export_assets,
        },
        Tool {
            name: "frame_export_files",
            desc: Desc::Schema("Writes a frame's export presets (PNG and SVG files) into a folder."),
            schema: || schemars::schema_for!(FrameExport),
            run: frame_export_files,
        },
    ]
}

/// Writes the files of a frame's export presets (`frame_exports`; the Export section of the Design panel, "Export
/// <frame>") into `folder`: `Home.png`, `Home@2x.png`, `Home.svg`… Names come from the frame's name and each
/// preset's scale or suffix. Existing files with those names are overwritten. Changes nothing on the board.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FrameExport {
    pub board: BoardId,
    /// The frame, section or slice with presets.
    pub item: Id,
    /// An absolute folder path; created if missing.
    pub folder: String,
}

/// The "export assets" list of a frame (Design: Export panel, Export assets): every image, picture-filled shape,
/// icon, vector and logo layer in it (a frame or group named `Logo…` or `Icon…` leaves as one file), with the files
/// each exports to. A picture takes the PNG presets; artwork takes PNG and SVG. Without `folder` it only lists;
/// with it the files are written there (existing files with those names are overwritten). Changes nothing on the
/// board.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DesignExportAssets {
    pub board: BoardId,
    /// The frame, section or slice whose layers are listed.
    pub item: Id,
    /// The size and format of every file, as a frame's export presets (`{"format": "png", "scale": 2}`). Default:
    /// PNG at 1x and 2x, and SVG.
    #[serde(default)]
    pub presets: Option<Vec<ExportPreset>>,
    /// Only these layers (ids from a first call). Default: all of them.
    #[serde(default)]
    pub only: Vec<Id>,
    /// An absolute folder to write the files into (created if missing).
    #[serde(default)]
    pub folder: Option<String>,
}

#[derive(Serialize)]
struct ListedAsset {
    item: Id,
    name: String,
    kind: AssetKind,
    width: f32,
    height: f32,
    /// The files its presets write.
    files: Vec<String>,
}

fn design_export_assets(server: &mut Server, args: Value) -> Result<Value, String> {
    let request = parse::<DesignExportAssets>(args)?;
    let folder = request.folder.as_deref().map(check_folder).transpose().map_err(|e| e.replace("save_to", "folder"))?;
    let presets = request.presets.unwrap_or_else(assets_list::default_presets);
    preset::check(&presets).map_err(|error| error.0)?;
    let (doc, _) = server.board_doc(request.board)?;
    let assets = assets_list::list(&doc, request.item).map_err(|error| error.0)?;
    let assets = assets_list::pick(assets, &request.only).map_err(|error| error.0)?;
    let listed: Vec<ListedAsset> = assets
        .iter()
        .map(|asset| ListedAsset {
            item: asset.item,
            name: asset.name.clone(),
            kind: asset.kind,
            width: asset.size.x,
            height: asset.size.y,
            files: asset.file_names(&presets),
        })
        .collect();
    let Some(folder) = folder else { return to_json(serde_json::json!({ "assets": listed })) };
    crate::fonts::register_board(server, request.board);
    let assets_dir = fc_core::project::assets_dir(server.root());
    let made = fc_render::presets::render_assets(&doc, &assets, &presets, &assets_dir)?;
    std::fs::create_dir_all(&folder).map_err(|error| format!("can't create {}: {error}", folder.display()))?;
    let mut files = Vec::new();
    for file in &made.files {
        let path = folder.join(&file.file_name);
        std::fs::write(&path, &file.bytes).map_err(|error| format!("can't write {}: {error}", path.display()))?;
        files.push(ExportedFile {
            file: file.file_name.clone(),
            path: path.display().to_string(),
            width: file.width,
            height: file.height,
            bytes: file.bytes.len(),
        });
    }
    to_json(serde_json::json!({ "assets": listed, "files": files, "skipped": made.skipped }))
}

#[derive(Serialize)]
struct ExportedFile {
    file: String,
    path: String,
    width: u32,
    height: u32,
    bytes: usize,
}

fn frame_export_files(server: &mut Server, args: Value) -> Result<Value, String> {
    let request = parse::<FrameExport>(args)?;
    let folder = check_folder(&request.folder).map_err(|error| error.replace("save_to", "folder"))?;
    crate::fonts::register_board(server, request.board);
    let (doc, _) = server.board_doc(request.board)?;
    let assets_dir = fc_core::project::assets_dir(server.root());
    let made = fc_render::presets::render(&doc, request.item, &assets_dir)?;
    std::fs::create_dir_all(&folder).map_err(|error| format!("can't create {}: {error}", folder.display()))?;
    let mut files = Vec::new();
    for file in &made.files {
        let path = folder.join(&file.file_name);
        std::fs::write(&path, &file.bytes).map_err(|error| format!("can't write {}: {error}", path.display()))?;
        files.push(ExportedFile {
            file: file.file_name.clone(),
            path: path.display().to_string(),
            width: file.width,
            height: file.height,
            bytes: file.bytes.len(),
        });
    }
    to_json(serde_json::json!({ "files": files, "skipped": made.skipped }))
}

/// Exports a design node, usually a screen's frame, as code (Design: Export panel, Code): a page and its
/// stylesheet (auto layout as flexbox and CSS grid, variables as CSS custom properties with a `data-mode` per mode,
/// the bundled fonts as `@font-face`, design paint as CSS: stacked fills and gradients as `background-image`, image
/// fills with their size and repeat, linear, radial and angular (`conic-gradient`) gradients, stops and shadows bound
/// to variables as `var()`, a gradient on text as `background-clip: text`, shadows as `box-shadow` / `text-shadow`,
/// layer and background blur as `filter` and `backdrop-filter`, blend mode as `mix-blend-mode`, image adjustments as
/// `filter`, corners that differ as a four-value `border-radius`, widths that differ per side as a `border`, spans
/// with their own size or weight as styled `<span>`s, an SVG card as inline `<svg>`, a video card as a looping
/// `<video>`, a dashed stroke as a dashed `outline`, a rectangle's image-fill opacity as `opacity`), and the same
/// page with Tailwind classes, and as React: `react` is one `.tsx` per main component the node uses (typed props
/// from its component properties, a union type per variant axis, `children` for a slot) and one for the page, with
/// `react_css` (`react/styles.css`). Returns the code and what it couldn't carry over (`notes`: a dashed stroke's
/// dash lengths, an image fill's opacity next to other paint, an inner shadow on text, a Draft card). `format`
/// picks what the answer holds (`html`: page and stylesheet, `tailwind`, `react`; default: html and tailwind); the
/// notes, assets and fonts are always there. `save_to` writes a folder: `index.html`, `styles.css`, `tailwind.html`,
/// `react/`, `assets/`, `fonts/`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DesignExportCode {
    pub board: BoardId,
    /// The node to export, with what is inside it.
    pub item: Id,
    /// Also write the hand-off folder here (an absolute path; created if missing, files in it overwritten).
    #[serde(default)]
    pub save_to: Option<String>,
    /// What the answer holds. Default: HTML with its CSS, and Tailwind. `all` adds React.
    #[serde(default)]
    pub format: CodeFormat,
}

/// Which code an answer carries.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CodeFormat {
    /// HTML page, its stylesheet, and the Tailwind page.
    #[default]
    Default,
    Html,
    Tailwind,
    /// The `.tsx` files and their stylesheet.
    React,
    All,
}

impl CodeFormat {
    fn has_html(self) -> bool {
        matches!(self, CodeFormat::Default | CodeFormat::Html | CodeFormat::All)
    }

    fn has_tailwind(self) -> bool {
        matches!(self, CodeFormat::Default | CodeFormat::Tailwind | CodeFormat::All)
    }

    fn has_react(self) -> bool {
        matches!(self, CodeFormat::React | CodeFormat::All)
    }
}

#[derive(Serialize)]
struct ReactFileOut {
    file_name: String,
    source: String,
}

#[derive(Serialize)]
struct Exported {
    #[serde(skip_serializing_if = "Option::is_none")]
    html: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    css: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tailwind: Option<String>,
    /// The React files, `react/<file_name>`, with `react_css` as `react/styles.css`.
    #[serde(skip_serializing_if = "Option::is_none")]
    react: Option<Vec<ReactFileOut>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    react_css: Option<String>,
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
    let assets_dir = fc_core::project::assets_dir(server.root());
    let image_size = code::asset_size_reader(assets_dir.clone());
    let read_asset = code::asset_bytes_reader(assets_dir.clone());
    let export = code::export_with_assets(&doc, &palette, &project_fonts, request.item, &image_size, &read_asset)
        .map_err(|error| error.0)?;
    if let Some(folder) = &folder {
        fc_core::assets::write_hand_off(folder, &export.files(), &assets_dir)?;
    }
    let format = request.format;
    let react = format.has_react().then(|| {
        export
            .react
            .iter()
            .map(|file| ReactFileOut { file_name: file.file_name.clone(), source: file.source.clone() })
            .collect()
    });
    to_json(Exported {
        html: format.has_html().then(|| export.html.clone()),
        css: format.has_html().then(|| export.css.clone()),
        tailwind: format.has_tailwind().then(|| export.tailwind.clone()),
        react,
        react_css: format.has_react().then(|| export.react_css.clone()),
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

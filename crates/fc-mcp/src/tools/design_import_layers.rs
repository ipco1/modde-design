//! `design_import` (I7.4, C12.1, I7.3): a web page, an SVG or an SVG card becomes Design layers.
//!
//! The tool fetches what the import needs (the page, its style sheets, its pictures, through `fc_net::web_import`),
//! then sends one `import_layers` operation through `design_apply`'s command, so the result is one undo step and
//! the operation itself never touches the network. Pasting SVG or HTML on a Design board (`items_paste_text`) comes
//! here too.

use super::{Desc, Tool, parse, to_json};
use crate::Server;
use fc_core::command::{Command, Outcome};
use fc_core::design_tree::apply::ImportLayersOp;
use fc_core::design_tree::{DesignApply, DesignCommand, DesignOp, NodeRef};
use fc_core::{BoardId, Id, ItemKind, V2, assets, project};
use fc_net::web_import::{self, HtmlSource, Prepared};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;

pub(super) fn tools() -> Vec<Tool> {
    vec![Tool {
        name: "design_import",
        desc: Desc::Schema("Imports a web page or an SVG as Design layers."),
        schema: || schemars::schema_for!(DesignImport),
        run: |server, args| design_import(server, parse::<DesignImport>(args)?),
    }]
}

/// Imports a web page or an SVG as editable Design layers, in one undo step. A page's blocks become frames, flex
/// and grid become auto layout, text becomes text layers (font, size, weight, colour), pictures become image layers
/// (downloaded into the project) and backgrounds, borders, radii and shadows become fills, strokes, corners and
/// effects. An SVG's shapes become rectangles, ellipses and editable bezier paths with their fills, strokes,
/// gradients and opacity. What can't be imported is said in `warnings`. Then call `design_check` and
/// `design_render`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DesignImport {
    /// The design space.
    pub board: BoardId,
    pub source: ImportSource,
    /// The frame or group the layers go in; leave out for the board itself.
    #[serde(default)]
    pub parent: Option<NodeRef>,
    /// The top-left corner, relative to the parent. Default: free space.
    #[serde(default)]
    pub at: Option<V2>,
    /// A page's window width (default 1280), or an SVG frame's width.
    #[serde(default)]
    pub width: Option<f32>,
    /// An SVG frame's height. Without it the file's proportions are kept.
    #[serde(default)]
    pub height: Option<f32>,
    /// A local name for the imported root (`"@page"`), for design_apply calls after this one.
    #[serde(default)]
    pub key: Option<String>,
}

/// What to import.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ImportSource {
    /// SVG markup.
    Svg { svg: String },
    /// HTML markup (inline styles and `<style>` blocks). `base_url` is what relative picture and sheet addresses
    /// are measured from.
    Html { html: String, base_url: Option<String> },
    /// A public web address; the page, its style sheets and its pictures are fetched.
    Url { url: String },
    /// A local `.html` or `.svg` file; pictures and sheets next to it are read.
    File { path: PathBuf },
    /// An SVG image card on the board: the layers take its place and size, and the card is removed.
    Card { item: Id },
}

fn design_import(server: &mut Server, args: DesignImport) -> Result<Value, String> {
    super::design::check_design_space(server, args.board)?;
    let (prepared, replace) = prepare(server, &args)?;
    run(server, &args, prepared, replace)
}

/// Pastes SVG or HTML text on a Design board as layers (I7.3): the Design counterpart of `items_paste_text`.
pub(super) fn paste_as_layers(server: &mut Server, board: BoardId, text: &str, at: Option<V2>) -> Result<Value, String> {
    let source = match fc_core::import_layers::sniff_paste(text) {
        Some(fc_core::import_layers::Pasted::Svg) => ImportSource::Svg { svg: text.trim().to_owned() },
        Some(fc_core::import_layers::Pasted::Html) => ImportSource::Html { html: text.trim().to_owned(), base_url: None },
        Some(fc_core::import_layers::Pasted::FigmaBinary) => {
            return Err("Figma's clipboard can't be read outside Figma: copy the layers there with 'Copy as SVG' and paste that".to_owned());
        }
        None => return Err("the text is not SVG or HTML".to_owned()),
    };
    let args = DesignImport { board, source, parent: None, at, width: None, height: None, key: None };
    design_import(server, args)
}

/// Whether `board` is a design space (a Draft board keeps pasted SVG as an image card).
pub(super) fn is_design_board(server: &mut Server, board: BoardId) -> bool {
    super::design::check_design_space(server, board).is_ok()
}

/// The operation, with everything it needs fetched, and the node it replaces.
fn prepare(server: &mut Server, args: &DesignImport) -> Result<(Prepared, Option<NodeRef>), String> {
    let assets_dir = project::assets_dir(server.root());
    let to_message = |error: web_import::WebImportError| error.0;
    match &args.source {
        ImportSource::Svg { svg } => Ok((web_import::prepare_svg(svg, args.width, args.height).map_err(to_message)?, None)),
        ImportSource::Html { html, base_url } => {
            let source = HtmlSource::Text { html: html.clone(), base_url: base_url.clone() };
            Ok((web_import::prepare_html(&assets_dir, source, args.width).map_err(to_message)?, None))
        }
        ImportSource::Url { url } => {
            let source = HtmlSource::Url(url.clone());
            Ok((web_import::prepare_html(&assets_dir, source, args.width).map_err(to_message)?, None))
        }
        ImportSource::File { path } => {
            let is_svg = path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("svg"));
            if is_svg {
                let svg = std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
                return Ok((web_import::prepare_svg(&svg, args.width, args.height).map_err(to_message)?, None));
            }
            let source = HtmlSource::File(path.clone());
            Ok((web_import::prepare_html(&assets_dir, source, args.width).map_err(to_message)?, None))
        }
        ImportSource::Card { item } => {
            let (doc, _) = server.board_doc(args.board)?;
            let card = doc.item(*item).ok_or_else(|| format!("item {item} does not exist on board {}", args.board))?;
            let ItemKind::Media { asset, .. } = &card.kind else {
                return Err(format!("item {item} is a {}, not an image card", card.kind.label()));
            };
            let bytes = std::fs::read(assets::asset_path(&assets_dir, asset)).map_err(|error| format!("the card's file can't be read: {error}"))?;
            if !fc_core::svg::looks_like_svg(&bytes[..bytes.len().min(512)]) {
                return Err(format!("item {item} is not an SVG image"));
            }
            let svg = String::from_utf8_lossy(&bytes).into_owned();
            let prepared = web_import::prepare_svg(&svg, args.width, args.height).map_err(to_message)?;
            Ok((prepared, Some(NodeRef::Id(*item))))
        }
    }
}

/// What `design_import` answers: the outcome of the call and what the import left out.
#[derive(Serialize)]
struct Imported {
    #[serde(flatten)]
    outcome: Outcome,
    /// What was left out or approximated.
    warnings: Vec<String>,
    /// Pictures that couldn't be fetched; grey rectangles stand in.
    missing_images: usize,
}

fn run(server: &mut Server, args: &DesignImport, prepared: Prepared, replace: Option<NodeRef>) -> Result<Value, String> {
    let Prepared { mut op, warnings, missing_images } = prepared;
    op = ImportLayersOp {
        parent: args.parent.clone(),
        x: args.at.map(|at| at.x),
        y: args.at.map(|at| at.y),
        width: args.width,
        height: args.height,
        replace,
        key: args.key.clone(),
        ..op
    };
    let apply = DesignApply { board: args.board, ops: vec![DesignOp::ImportLayers(op)] };
    let outcome = server.apply(Command::Design(DesignCommand::Apply(apply)))?;
    crate::fonts::register_board(server, args.board);
    to_json(Imported { outcome, warnings, missing_images })
}

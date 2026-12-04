//! Tools for Design mode: frame settings (`Command::Frame`), the layers panel (`Command::Layer`: hide, reorder) and
//! `export_svg`, the read-only SVG export of a selection or a frame. A design space is `board_create` with
//! `kind: "Design"`; a frame is `frame_create` (a preset: Desktop 1440×1024, Tablet 768×1024, Phone 390×844, or a
//! size; a name; a fill). The reads behind a design space's cards on Draft (DR5.21) are `space_list` (the spaces of a
//! project, with how many cards show each) and `space_preview_read` (the picture its cards show).

use super::{Desc, Tool, command_tool, kind_tool, parse, to_json};
use crate::Server;
use fc_core::kinds::FrameCommand;
use fc_core::kinds::frame::{FrameCreate, FrameExports, FrameUpdate};
use fc_core::layers::{LayerCommand, LayerHide, LayerMove};
use fc_core::author::Stamp;
use fc_core::export::svg::{self, SkippedItem};
use fc_core::query::{TreeNode, workspace_tree};
use fc_core::remote::Request;
use fc_core::space_card::{self, SpaceSummary};
use fc_core::{BoardId, BoardKind, Id};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Exports items as one SVG (Design: select, then "Export as SVG…" or "Copy as SVG"; a frame brings what is
/// inside it). Rectangles, ellipses, pen paths, text labels, frames and images are drawn; anything else is listed in
/// `skipped`. Returns the SVG text and its size; nothing on the board changes. Write the file yourself if needed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ExportSvgArgs {
    pub board: BoardId,
    /// The items to export, such as one frame.
    pub items: Vec<Id>,
}

#[derive(Serialize)]
struct SvgExported {
    svg: String,
    width: f32,
    height: f32,
    skipped: Vec<SkippedItem>,
}

pub(super) fn tools() -> Vec<Tool> {
    vec![
        command_tool!("frame_create", FrameCreate, FrameCreate),
        kind_tool!("frame_update", Frame, FrameCommand::Update, FrameUpdate),
        kind_tool!("frame_exports", Frame, FrameCommand::Exports, FrameExports),
        kind_tool!("layer_hide", Layer, LayerCommand::Hide, LayerHide),
        kind_tool!("layer_move", Layer, LayerCommand::Move, LayerMove),
        Tool {
            name: "export_svg",
            desc: Desc::Schema("Exports items as SVG text."),
            schema: || schemars::schema_for!(ExportSvgArgs),
            run: export_svg,
        },
        Tool {
            name: "space_preview_read",
            desc: Desc::Schema("Looks at a design space's preview."),
            schema: || schemars::schema_for!(SpacePreviewRead),
            run: space_preview_read,
        },
        Tool {
            name: "space_list",
            desc: Desc::Schema("Lists the design spaces of a project."),
            schema: || schemars::schema_for!(SpaceList),
            run: space_list,
        },
    ]
}

/// Default and largest side of `space_preview_read`'s picture (px).
const DEFAULT_PREVIEW_SIDE: u32 = 512;

/// Looks at a design space's preview, the picture its cards on Draft boards show (DR5.21.4): its cover frame when
/// one is set (`frame_update` `is_cover`), else all its visible top-level layers framed together. Returns the PNG as
/// an image, its size, which frame is the cover and the picture's `version`: the same text while the space's layers
/// are the same, another one after any edit, so compare it to know whether the space changed since you looked. A
/// space with nothing visible returns `is_empty: true` and no picture. Use `design_render` to look at chosen layers
/// at full size, and `space_list` to find the spaces.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SpacePreviewRead {
    /// The design space (a board of kind Design; a space card's `board`).
    pub board: BoardId,
    /// The picture's longest side in pixels, 16–2048. Default 512.
    #[serde(default)]
    pub side: Option<u32>,
}

#[derive(Serialize)]
struct SpacePreview {
    is_empty: bool,
    /// Names what the picture is made from (`fc_core::space_card::preview_version`).
    version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    cover: Option<Id>,
    /// The top-level layers drawn.
    items: Vec<Id>,
    width: u32,
    height: u32,
    skipped: Vec<SkippedItem>,
    /// Turned into an MCP image block by `tool_result`.
    #[serde(rename = "_mcp_image", skip_serializing_if = "Option::is_none")]
    image: Option<crate::McpImage>,
}

/// Smallest side `space_preview_read` draws (px).
const MIN_PREVIEW_SIDE: u32 = 16;

fn space_preview_read(server: &mut Server, args: Value) -> Result<Value, String> {
    let read = parse::<SpacePreviewRead>(args)?;
    let side = read.side.unwrap_or(DEFAULT_PREVIEW_SIDE);
    if !(MIN_PREVIEW_SIDE..=fc_render::space::MAX_SIDE).contains(&side) {
        return Err(format!("side must be {MIN_PREVIEW_SIDE}–{}", fc_render::space::MAX_SIDE));
    }
    check_design_space(server, read.board)?;
    crate::fonts::register_board(server, read.board);
    let (doc, _) = server.board_doc(read.board)?;
    let assets_dir = fc_core::project::assets_dir(server.root());
    let read_asset = |id: &str| std::fs::read(fc_core::assets::asset_path(&assets_dir, id)).ok();
    let Some(picture) = fc_render::space::render(&doc, &read_asset, side)? else {
        let empty = SpacePreview {
            is_empty: true,
            version: space_card::preview_version(&doc),
            cover: None,
            items: Vec::new(),
            width: 0,
            height: 0,
            skipped: Vec::new(),
            image: None,
        };
        return to_json(empty);
    };
    let png = picture.pixmap.encode_png().map_err(|error| format!("PNG encoding failed: {error}"))?;
    to_json(SpacePreview {
        is_empty: false,
        version: space_card::preview_version(&doc),
        cover: picture.content.cover,
        items: picture.content.items,
        width: picture.pixmap.width(),
        height: picture.pixmap.height(),
        skipped: picture.skipped,
        image: Some(crate::McpImage { data: crate::base64::encode(&png), mime_type: "image/png".into() }),
    })
}

/// Refuses a board that isn't a design space.
pub(super) fn check_design_space(server: &mut Server, board: BoardId) -> Result<(), String> {
    /// The one field of `board_read`'s view this check needs.
    #[derive(Deserialize)]
    struct KindOnly {
        kind: BoardKind,
    }
    let view = server.query(&Request::Read { board }, |ws| {
        let view = fc_core::query::board_read(ws, board).ok_or_else(|| format!("board {board} does not exist"))?;
        to_json(view)
    })?;
    let view: KindOnly = serde_json::from_value(view).map_err(|error| format!("unexpected board view: {error}"))?;
    if view.kind != BoardKind::Design {
        return Err(format!("board {board} is not a design space; board_render pictures a Draft board"));
    }
    Ok(())
}

/// Lists the design spaces of a project, or of every project: what the mode switcher's list of spaces shows, and a
/// little more. Each row says how many cards show the space on Draft boards (`cards`: 0 is the list's "No card"
/// mark, the space is still in the project tree), whether it is empty, how many screens (top-level frames) it holds
/// and which frame is its cover. Look at one with `space_preview_read`; put another card of it on a board with
/// `item_create` `{"BoardShortcut": {"board": <space>}}`; make a new space with `board_create` `kind: "Design"`. A
/// space's other pages are not listed: they have no card.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SpaceList {
    /// A project, or any board inside it. Default: every project.
    #[serde(default)]
    pub project: Option<BoardId>,
}

#[derive(Serialize)]
struct SpaceListing {
    spaces: Vec<ListedSpace>,
}

#[derive(Serialize)]
struct ListedSpace {
    /// The design space's board.
    board: BoardId,
    name: String,
    /// The project it is in.
    project: BoardId,
    #[serde(flatten)]
    summary: SpaceSummary,
    /// The last change on the space.
    #[serde(skip_serializing_if = "Option::is_none")]
    changed: Option<Stamp>,
}

fn space_list(server: &mut Server, args: Value) -> Result<Value, String> {
    let list = parse::<SpaceList>(args)?;
    let tree = server.query(&Request::Tree, |ws| to_json(workspace_tree(ws)))?;
    let tree: Vec<TreeNode> = serde_json::from_value(tree).map_err(|error| format!("unexpected tree: {error}"))?;
    if let Some(board) = list.project
        && !tree.iter().any(|project| contains(project, board))
    {
        return Err(format!("board {board} does not exist"));
    }
    let mut spaces = Vec::new();
    for project in tree.iter().filter(|project| list.project.is_none_or(|board| contains(project, board))) {
        collect_spaces(project, project.id, &mut spaces);
    }
    to_json(SpaceListing { spaces })
}

/// Whether `board` is `node` or inside it, counting a project's spaces that have no card.
fn contains(node: &TreeNode, board: BoardId) -> bool {
    node.id == board || node.children.iter().chain(&node.cardless_spaces).any(|child| contains(child, board))
}

/// The design spaces in `node` and below, in tree order, then a project's spaces that have no card. The tree is at
/// most 64 levels deep (`workspace_tree`).
fn collect_spaces(node: &TreeNode, project: BoardId, out: &mut Vec<ListedSpace>) {
    if let Some(summary) = &node.space {
        out.push(ListedSpace {
            board: node.id,
            name: node.name.clone(),
            project,
            summary: summary.clone(),
            changed: node.changed.clone(),
        });
    }
    for child in node.children.iter().chain(&node.cardless_spaces) {
        collect_spaces(child, project, out);
    }
}

fn export_svg(server: &mut Server, args: Value) -> Result<Value, String> {
    let args = parse::<ExportSvgArgs>(args)?;
    let assets_dir = fc_core::project::assets_dir(server.root());
    let (doc, _is_live) = server.board_doc(args.board)?;
    let read_asset = |id: &str| std::fs::read(fc_core::assets::asset_path(&assets_dir, id)).ok();
    let export = svg::export(&doc, &args.items, &read_asset).map_err(|error| error.to_string())?;
    to_json(SvgExported { svg: export.svg, width: export.size.x, height: export.size.y, skipped: export.skipped })
}

/// MCP tool name of a frame command.
pub(super) fn frame_tool_name(cmd: &FrameCommand) -> &'static str {
    match cmd {
        FrameCommand::Update(_) => "frame_update",
        FrameCommand::Exports(_) => "frame_exports",
    }
}

/// MCP tool name of a layer command.
pub(super) fn layer_tool_name(cmd: &LayerCommand) -> &'static str {
    match cmd {
        LayerCommand::Hide(_) => "layer_hide",
        LayerCommand::Move(_) => "layer_move",
    }
}

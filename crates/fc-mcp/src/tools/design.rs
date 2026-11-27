//! Tools for Design mode: frame settings (`Command::Frame`), the layers panel (`Command::Layer`: hide, reorder) and
//! `export_svg`, the read-only SVG export of a selection or a frame. A design space is `board_create` with
//! `kind: "Design"`; a frame is `frame_create` (a preset: Desktop 1440×1024, Tablet 768×1024, Phone 390×844, or a
//! size; a name; a fill).

use super::{Desc, Tool, command_tool, kind_tool, parse, to_json};
use crate::Server;
use fc_core::kinds::FrameCommand;
use fc_core::kinds::frame::{FrameCreate, FrameUpdate};
use fc_core::layers::{LayerCommand, LayerHide, LayerMove};
use fc_core::export::svg::{self, SkippedItem};
use fc_core::{BoardId, Id};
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
        kind_tool!("layer_hide", Layer, LayerCommand::Hide, LayerHide),
        kind_tool!("layer_move", Layer, LayerCommand::Move, LayerMove),
        Tool {
            name: "export_svg",
            desc: Desc::Schema("Exports items as SVG text."),
            schema: || schemars::schema_for!(ExportSvgArgs),
            run: export_svg,
        },
    ]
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
    }
}

/// MCP tool name of a layer command.
pub(super) fn layer_tool_name(cmd: &LayerCommand) -> &'static str {
    match cmd {
        LayerCommand::Hide(_) => "layer_hide",
        LayerCommand::Move(_) => "layer_move",
    }
}

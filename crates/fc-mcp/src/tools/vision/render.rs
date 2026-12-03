//! `board_render`: a picture of a Draft board, or of a part of it, as MCP image content, drawn by
//! `fc_core::export::board_picture` from the board's data and the project's files.

use super::super::{parse, to_json};
use super::pictures::{self, Report};
use super::side_or;
use crate::{McpImage, Server};
use fc_core::board_info::BoardSummary;
use fc_core::design_tree::WorldBox;
use fc_core::export::board_picture::{BoardFact, BoardPlan, Facts, Options, PlanError};
use fc_core::math::{Aabb, V2, v2};
use fc_core::query::TreeNode;
use fc_core::remote::Request;
use fc_core::{BoardId, BoardKind, Document, Id, ItemKind, project};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};

/// Longest side of `board_render`'s picture when the call doesn't choose (pixels).
const DEFAULT_BOARD_SIDE: u32 = 1600;

/// Longest side of the area a region may name (world units): past it the picture would be a speck.
const MAX_REGION_SIDE: f32 = 1_000_000.0;

/// JPEG quality of a board picture: text stays readable at this.
const JPEG_QUALITY: u8 = 88;

/// Returns a picture of a Draft board as an MCP image, drawn from the board's data and the project's files (no app
/// needed), so an agent that sees can check the board it built or compare it with a screenshot. Every card has its own look, as on the canvas:
/// notes and pages with their words, images and GIFs (first frame) as pictures, videos as their poster frame, links
/// with their preview, to-dos with ticked tasks, tables, kanban boards, boards, files, swatches, comments, walls
/// with their title and count, and links between cards as arrows with their labels. A note is drawn at the height
/// its words need, as the app sizes it. Not the app's exact drawing: no image adjustments, shadows or inline
/// formatting. Leave out `items` and `region` for the whole board. `items` draws those cards and the cards in their
/// walls; `region` draws only what meets that area of the board, cropped to it, so a big board can be looked at in
/// parts. With `show_ids` every card carries its id, to name what you see in the next call. The answer says where
/// the picture sits on the board (`origin` and `scale`: a pixel (x, y) is at `origin + (x, y) / scale`), how many
/// cards of each kind it holds, and what `pictures` it made: the small copies of images, GIFs and video posters are
/// kept for the next call, and a very heavy board that runs out of time reports `pending` pictures, so asking again
/// carries on.
#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct BoardRenderArgs {
    board: BoardId,
    /// Only these cards, and the cards in their walls.
    #[serde(default)]
    items: Option<Vec<Id>>,
    /// Only this area of the board, in world units from its top-left corner: what meets it is drawn, cropped to it.
    #[serde(default)]
    region: Option<WorldBox>,
    /// Longest side of the picture in pixels, 64–4096 (default 1600).
    #[serde(default)]
    max_side: Option<u32>,
    /// Write each card's id on it (default false).
    #[serde(default)]
    show_ids: Option<bool>,
    /// `jpeg` is several times smaller for pictures of photos, `png` is sharper for text. Default: `jpeg` when the
    /// board has pictures, else `png`.
    #[serde(default)]
    format: Option<RenderFormat>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum RenderFormat {
    Png,
    Jpeg,
}

#[derive(Serialize)]
struct BoardRendered {
    width: u32,
    height: u32,
    /// Pixels per world unit.
    scale: f32,
    /// The world point at the picture's top-left corner: a pixel (x, y) is at `origin + (x, y) / scale`.
    origin: V2,
    /// How many cards of each kind are in the picture.
    drawn: BTreeMap<&'static str, usize>,
    /// Cards drawn as grey boxes because their picture is missing, unreadable or not made yet (`pictures` says
    /// which).
    missing_images: Vec<Id>,
    /// Cards left out because the picture holds only so many.
    #[serde(skip_serializing_if = "is_zero")]
    omitted: usize,
    pictures: Report,
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<&'static str>,
    #[serde(rename = "_mcp_image")]
    image: McpImage,
}

fn is_zero(count: &usize) -> bool {
    *count == 0
}

// ---------------------------------------------------------------------------------------------- board_render

pub(super) fn board_render(server: &mut Server, args: Value) -> Result<Value, String> {
    let args = parse::<BoardRenderArgs>(args)?;
    let max_side = side_or(args.max_side, DEFAULT_BOARD_SIDE)?;
    let region = args.region.map(region_of).transpose()?;
    crate::fonts::register_board(server, args.board);
    let view = crate::fonts::board_view(server, args.board)?;
    let boards = board_facts(server, &view.items)?;
    let facts = Facts::from_view(&view, boards);
    let note = (view.kind == BoardKind::Design).then_some(DESIGN_NOTE);
    let doc = Document {
        items: view.items,
        links: view.links,
        ..Document::default()
    };
    let options = Options {
        items: args.items,
        region,
        shows_ids: args.show_ids.unwrap_or(false),
    };
    let plan = BoardPlan::new(doc, facts, options).map_err(|error| match error {
        PlanError::Empty => "there is nothing to draw on this board".to_owned(),
        PlanError::UnknownItem(item) => format!("item {item} does not exist on board {}", args.board),
    })?;
    let size = plan.size();
    let scale = (max_side as f32 / size.x.max(size.y).max(1.0))
        .clamp(fc_render::raster::MIN_SCALE, fc_render::raster::MAX_SCALE);
    let assets_dir = project::assets_dir(server.root());
    let fetched = pictures::fetch(&assets_dir, &plan.requests(), scale);
    let picture = plan.draw(&fetched.pictures, scale);
    let png = fc_render::png(&picture.svg, picture.size, scale)?;
    let has_pictures = fetched.report.shown > 0;
    let wants_jpeg = match args.format {
        Some(RenderFormat::Jpeg) => true,
        Some(RenderFormat::Png) => false,
        None => has_pictures,
    };
    let image = if wants_jpeg {
        jpeg_of(&png.bytes)?
    } else {
        McpImage {
            data: crate::base64::encode(&png.bytes),
            mime_type: "image/png".into(),
        }
    };
    to_json(BoardRendered {
        width: png.width,
        height: png.height,
        scale: png.scale,
        origin: picture.origin,
        drawn: picture.drawn,
        missing_images: picture.missing,
        omitted: picture.omitted,
        pictures: fetched.report,
        note,
        image,
    })
}

/// What `board_render` says about a design space, whose frames `design_render` draws exactly.
const DESIGN_NOTE: &str =
    "this board is a design space: this picture is a sketch of its frames, design_render draws them exactly";

/// The area a call names, as a box on the board.
fn region_of(region: WorldBox) -> Result<Aabb, String> {
    let numbers = [region.x, region.y, region.width, region.height];
    let is_usable = numbers.iter().all(|value| value.is_finite())
        && region.width > 0.0
        && region.height > 0.0
        && region.width <= MAX_REGION_SIDE
        && region.height <= MAX_REGION_SIDE
        && region.x.abs() <= MAX_REGION_SIDE * 10.0
        && region.y.abs() <= MAX_REGION_SIDE * 10.0;
    if !is_usable {
        return Err(format!(
            "region must be a box with a width and a height above 0 and under {MAX_REGION_SIDE} world units"
        ));
    }
    Ok(Aabb {
        min: v2(region.x, region.y),
        max: v2(region.x + region.width, region.y + region.height),
    })
}

/// What the cards that open boards say about their boards: name, kind and what is inside. One look-up of the tree
/// for all of them, and none when the board has no such card.
fn board_facts(server: &mut Server, items: &[fc_core::Item]) -> Result<HashMap<BoardId, BoardFact>, String> {
    let has_board_cards = items
        .iter()
        .any(|item| matches!(item.kind, ItemKind::BoardRef { .. } | ItemKind::BoardShortcut { .. }));
    if !has_board_cards {
        return Ok(HashMap::new());
    }
    let tree = server.query(&Request::Tree, |ws| to_json(fc_core::query::workspace_tree(ws)))?;
    let tree: Vec<TreeNode> =
        serde_json::from_value(tree).map_err(|error| format!("unexpected board tree: {error}"))?;
    let mut facts = HashMap::new();
    for node in &tree {
        collect_facts(node, &mut facts);
    }
    Ok(facts)
}

fn collect_facts(node: &TreeNode, facts: &mut HashMap<BoardId, BoardFact>) {
    let summary = BoardSummary {
        boards: node.children.len(),
        cards: node.cards,
        ..BoardSummary::default()
    };
    facts.insert(
        node.id,
        BoardFact {
            name: node.name.clone(),
            kind: node.kind,
            summary: summary.text(),
        },
    );
    for child in &node.children {
        collect_facts(child, facts);
    }
}

/// The picture as a JPEG: it has no transparency (the board's background is drawn), and a photo is several times
/// smaller as a JPEG than as a PNG.
fn jpeg_of(png: &[u8]) -> Result<McpImage, String> {
    let decoded =
        image::load_from_memory_with_format(png, image::ImageFormat::Png).map_err(|error| error.to_string())?;
    let mut bytes = Vec::new();
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, JPEG_QUALITY);
    decoded
        .to_rgb8()
        .write_with_encoder(encoder)
        .map_err(|error| error.to_string())?;
    Ok(McpImage {
        data: crate::base64::encode(&bytes),
        mime_type: "image/jpeg".into(),
    })
}

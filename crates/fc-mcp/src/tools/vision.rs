//! Pictures for agents that see (DR16.4.5, DR16.7), returned as MCP image content: one image card's file
//! (`image_view`) and a sketch of a Draft board (`board_render`, drawn by `fc_core::export::board_picture`).
//! Design frames have `design_render` and Motion compositions `composition_frame_render`.
//!
//! Both only read. Pictures are made small before they travel: an agent's context pays for every pixel.

use super::{Desc, Tool, parse, to_json};
use crate::{McpImage, Server};
use fc_core::assets::{AssetId, MediaKind};
use fc_core::export::board_picture;
use fc_core::math::V2;
use fc_core::{BoardId, Id, ItemKind, project};
use image::ImageFormat;
use image::codecs::jpeg::JpegEncoder;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::io::Cursor;

/// Longest side of `image_view`'s picture when the call doesn't choose (pixels). Enough to read a mood board
/// image's content without filling the agent's context.
const DEFAULT_IMAGE_SIDE: u32 = 1024;
/// Longest side of `board_render`'s picture when the call doesn't choose (pixels).
const DEFAULT_BOARD_SIDE: u32 = 1600;
/// Sides a call can ask for (pixels).
const MIN_SIDE: u32 = 64;
const MAX_SIDE: u32 = 4096;
/// Images of an image stack `image_view` returns at most.
const MAX_STACK_IMAGES: usize = 8;
/// JPEG quality of pictures without transparency.
const JPEG_QUALITY: u8 = 85;
/// Smallest side of an image's small copy inside a board picture (pixels), so tiny cards still show something.
const MIN_THUMBNAIL_SIDE: u32 = 16;

/// Returns the picture of an image or GIF card (its first frame), or of each image of an image stack, as MCP image
/// content, so an agent that sees can look at it. The whole file, before the card's crop and adjustments, scaled
/// down to `max_side`. Videos have no picture here: make one with `video_frame_grab`, then view that card.
#[derive(Debug, Deserialize, JsonSchema)]
struct ImageViewArgs {
    board: BoardId,
    /// An image, GIF or image stack card.
    item: Id,
    /// Longest side of the picture in pixels, 64–4096 (default 1024).
    #[serde(default)]
    max_side: Option<u32>,
}

/// Returns a sketch of a Draft board as an MCP image, so an agent that sees can check the board it built or compare
/// it with a screenshot: images and GIFs as their pictures, notes, walls, scenes and pages as boxes with their first
/// words, other cards as boxes with their kind and name, links as straight lines. Not the app's exact look (no
/// rotation, no styles beyond fills). Leave out `items` for the whole board; given items bring their walls' cards.
#[derive(Debug, Deserialize, JsonSchema)]
struct BoardRenderArgs {
    board: BoardId,
    #[serde(default)]
    items: Option<Vec<Id>>,
    /// Longest side of the picture in pixels, 64–4096 (default 1600).
    #[serde(default)]
    max_side: Option<u32>,
}

/// One viewed file.
#[derive(Serialize)]
struct Viewed {
    asset: AssetId,
    media: MediaKind,
    /// The file's own size in pixels.
    #[serde(skip_serializing_if = "Option::is_none")]
    source_size: Option<[u32; 2]>,
    /// The size of the picture returned, in pixels.
    shown_size: [u32; 2],
    #[serde(skip_serializing_if = "Option::is_none")]
    attribution: Option<String>,
}

#[derive(Serialize)]
struct ImageViewed {
    files: Vec<Viewed>,
    /// Turned into MCP image blocks by `tool_result`, in the order of `files`.
    #[serde(rename = "_mcp_images")]
    images: Vec<McpImage>,
}

#[derive(Serialize)]
struct BoardRendered {
    width: u32,
    height: u32,
    /// Pixels per world unit.
    scale: f32,
    /// The world point at the picture's top-left corner: a pixel (x, y) is at `origin + (x, y) / scale`.
    origin: V2,
    /// Image cards drawn as grey boxes because their file is missing or unreadable.
    missing_images: Vec<Id>,
    #[serde(rename = "_mcp_image")]
    image: McpImage,
}

pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool {
            name: "image_view",
            desc: Desc::Schema("Returns the picture of an image card."),
            schema: || schemars::schema_for!(ImageViewArgs),
            run: image_view,
        },
        Tool {
            name: "board_render",
            desc: Desc::Schema("Returns a picture of a Draft board."),
            schema: || schemars::schema_for!(BoardRenderArgs),
            run: board_render,
        },
    ]
}

fn side_or(side: Option<u32>, default: u32) -> Result<u32, String> {
    let side = side.unwrap_or(default);
    if !(MIN_SIDE..=MAX_SIDE).contains(&side) {
        return Err(format!("max_side must be {MIN_SIDE}–{MAX_SIDE} pixels"));
    }
    Ok(side)
}

fn image_view(server: &mut Server, args: Value) -> Result<Value, String> {
    let args = parse::<ImageViewArgs>(args)?;
    let max_side = side_or(args.max_side, DEFAULT_IMAGE_SIDE)?;
    let (doc, _) = server.board_doc(args.board)?;
    let item = doc.item(args.item).ok_or_else(|| format!("item {} does not exist on board {}", args.item, args.board))?;
    let files: Vec<(AssetId, MediaKind, Option<String>)> = match &item.kind {
        ItemKind::Media { media: MediaKind::Video, .. } => {
            return Err("a video has no picture here: grab a frame with video_frame_grab, then view that card".into());
        }
        ItemKind::Media { asset, media } => vec![(asset.clone(), *media, attribution(item.origin.as_ref()))],
        ItemKind::ImageStack(stack) => stack
            .images
            .iter()
            .take(MAX_STACK_IMAGES)
            .map(|image| (image.asset.clone(), image.media, attribution(image.origin.as_ref())))
            .collect(),
        other => return Err(format!("item {} is a {}, not an image", args.item, other.label())),
    };
    let assets_dir = project::assets_dir(server.root());
    let mut viewed = ImageViewed { files: Vec::new(), images: Vec::new() };
    for (asset, media, attribution) in files {
        let (picture, shown_size) = file_picture(&assets_dir, &asset, max_side)?;
        let source_size = fc_core::gallery::source_size(&assets_dir, &asset);
        viewed.files.push(Viewed { asset, media, source_size, shown_size, attribution });
        viewed.images.push(picture);
    }
    to_json(viewed)
}

fn attribution(origin: Option<&fc_core::origin::Origin>) -> Option<String> {
    origin.map(fc_core::origin::Origin::attribution)
}

/// The picture of the asset file, no side longer than `max_side`, and its size in pixels.
fn file_picture(assets_dir: &std::path::Path, asset: &AssetId, max_side: u32) -> Result<(McpImage, [u32; 2]), String> {
    fc_core::kinds::image::check_asset_id(asset).map_err(|error| error.to_string())?;
    let path = fc_core::assets::asset_path(assets_dir, asset);
    let bytes = std::fs::read(&path).map_err(|error| format!("can't read the file of {asset}: {error}"))?;
    if asset.ends_with(".svg") {
        let text = String::from_utf8(bytes).map_err(|_| format!("{asset} is not UTF-8 text"))?;
        let [width, height] = fc_core::svg::size(&text).ok_or_else(|| format!("{asset} has no size"))?;
        let size = fc_core::v2(width, height);
        let png = fc_render::png(&text, size, max_side as f32 / width.max(height).max(1.0))?;
        let picture = McpImage { data: crate::base64::encode(&png.bytes), mime_type: "image/png".into() };
        return Ok((picture, [png.width, png.height]));
    }
    small_copy(&bytes, max_side)
}

/// Decodes a raster file (a GIF's first frame) and encodes it again no larger than `max_side`: PNG when it has
/// transparency, JPEG otherwise (several times smaller for photos).
pub(super) fn small_copy(bytes: &[u8], max_side: u32) -> Result<(McpImage, [u32; 2]), String> {
    let decoded = image::load_from_memory(bytes).map_err(|error| format!("can't decode the image: {error}"))?;
    let small = if decoded.width() > max_side || decoded.height() > max_side {
        decoded.thumbnail(max_side, max_side)
    } else {
        decoded
    };
    let size = [small.width(), small.height()];
    let mut encoded = Vec::new();
    let mime_type = if small.color().has_alpha() {
        small.write_to(&mut Cursor::new(&mut encoded), ImageFormat::Png).map_err(|error| error.to_string())?;
        "image/png"
    } else {
        let encoder = JpegEncoder::new_with_quality(&mut encoded, JPEG_QUALITY);
        small.to_rgb8().write_with_encoder(encoder).map_err(|error| error.to_string())?;
        "image/jpeg"
    };
    Ok((McpImage { data: crate::base64::encode(&encoded), mime_type: mime_type.into() }, size))
}

fn board_render(server: &mut Server, args: Value) -> Result<Value, String> {
    let args = parse::<BoardRenderArgs>(args)?;
    let max_side = side_or(args.max_side, DEFAULT_BOARD_SIDE)?;
    crate::fonts::register_board(server, args.board);
    let (doc, _) = server.board_doc(args.board)?;
    if let Some(items) = &args.items
        && let Some(missing) = items.iter().find(|id| doc.item(**id).is_none())
    {
        return Err(format!("item {missing} does not exist on board {}", args.board));
    }
    let assets_dir = project::assets_dir(server.root());
    // The scale is only known once the picture's size is, so measure first with no pictures.
    let measured = board_picture::board_picture(&doc, args.items.as_deref(), &mut |_, _| None)
        .ok_or("there is nothing to draw on this board")?;
    let scale = max_side as f32 / measured.size.x.max(measured.size.y).max(1.0);
    // The same file on several cards is decoded once, at the largest size asked.
    let mut copies: HashMap<(AssetId, u32), Option<String>> = HashMap::new();
    let mut picture = |asset: &AssetId, size: V2| {
        let side = ((size.x.max(size.y) * scale).ceil() as u32).clamp(MIN_THUMBNAIL_SIDE, MAX_SIDE);
        let key = (asset.clone(), side);
        copies.entry(key).or_insert_with(|| data_uri(&assets_dir, asset, side)).clone()
    };
    let drawn = board_picture::board_picture(&doc, args.items.as_deref(), &mut picture)
        .ok_or("there is nothing to draw on this board")?;
    let png = fc_render::png(&drawn.svg, drawn.size, scale)?;
    to_json(BoardRendered {
        width: png.width,
        height: png.height,
        scale: png.scale,
        origin: drawn.origin,
        missing_images: drawn.missing_images,
        image: McpImage { data: crate::base64::encode(&png.bytes), mime_type: "image/png".into() },
    })
}

/// A `data:` URI of a small copy of the asset, or `None` when it can't be read.
fn data_uri(assets_dir: &std::path::Path, asset: &AssetId, side: u32) -> Option<String> {
    let (picture, _) = file_picture(assets_dir, asset, side).ok()?;
    Some(format!("data:{};base64,{}", picture.mime_type, picture.data))
}

//! `image_view`: the picture of an image, GIF, video or image stack card, as MCP image content.

use super::super::{parse, to_json};
use super::decode::{self, Shape};
use super::side_or;
use crate::{McpImage, Server};
use fc_core::assets::{AssetId, MediaKind};
use fc_core::kinds::Crop;
use fc_core::{BoardId, Id, ItemKind, project};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Longest side of `image_view`'s picture when the call doesn't choose (pixels). Enough to read a mood board
/// image's content without filling the agent's context.
const DEFAULT_IMAGE_SIDE: u32 = 1024;

/// Images of an image stack `image_view` returns at most.
const MAX_STACK_IMAGES: usize = 8;

/// Smallest share of a picture a crop may keep, as in `image_crop`.
const MIN_CROP_SHARE: f32 = 0.01;

/// A crop may reach this far past the picture's edge (float noise of a share computed by hand).
const CROP_SLACK: f32 = 0.001;

/// Returns the picture of an image or GIF card (its first frame), of a video card (its poster frame, or the frame
/// at `at_ms`), or of each image of an image stack, as MCP image content, so an agent that sees can look at it. The
/// whole file, before the card's crop and adjustments, upright as the file's orientation says, scaled down to
/// `max_side`. `crop` zooms into a part of it, to read small text in a screenshot.
#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct ImageViewArgs {
    board: BoardId,
    /// An image, GIF, video or image stack card.
    item: Id,
    /// Longest side of the picture in pixels, 64–4096 (default 1024).
    #[serde(default)]
    max_side: Option<u32>,
    /// Only this part of the picture, as shares of its width and height from the top-left corner (0–1): to zoom in
    /// on a corner of a screenshot, ask for `max_side` and a small crop.
    #[serde(default)]
    crop: Option<Crop>,
    /// A video's frame: the moment to show, in milliseconds. Default: a tenth of the way in, the poster the card
    /// shows.
    #[serde(default)]
    at_ms: Option<u64>,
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

// ------------------------------------------------------------------------------------------------ image_view

/// A file `image_view` looks at.
struct Viewing {
    asset: AssetId,
    media: MediaKind,
    attribution: Option<String>,
}

pub(super) fn image_view(server: &mut Server, args: Value) -> Result<Value, String> {
    let args = parse::<ImageViewArgs>(args)?;
    let max_side = side_or(args.max_side, DEFAULT_IMAGE_SIDE)?;
    let crop = args.crop.map(checked_crop).transpose()?;
    let (doc, _) = server.board_doc(args.board)?;
    let item = doc
        .item(args.item)
        .ok_or_else(|| format!("item {} does not exist on board {}", args.item, args.board))?;
    let viewing: Vec<Viewing> = match &item.kind {
        ItemKind::Media { asset, media } => {
            vec![Viewing {
                asset: asset.clone(),
                media: *media,
                attribution: attribution(item.origin.as_ref()),
            }]
        }
        ItemKind::ImageStack(stack) => stack
            .images
            .iter()
            .take(MAX_STACK_IMAGES)
            .map(|image| Viewing {
                asset: image.asset.clone(),
                media: image.media,
                attribution: attribution(image.origin.as_ref()),
            })
            .collect(),
        other => {
            return Err(format!(
                "item {} is a {}, not an image or a video",
                args.item,
                other.label()
            ));
        }
    };
    let assets_dir = project::assets_dir(server.root());
    let mut viewed = ImageViewed {
        files: Vec::new(),
        images: Vec::new(),
    };
    for file in viewing {
        let copy = if file.media == MediaKind::Video {
            let path = fc_core::assets::asset_path(&assets_dir, &file.asset);
            fc_core::kinds::image::check_asset_id(&file.asset).map_err(|error| error.to_string())?;
            decode::poster_copy(&path, args.at_ms, max_side)?
        } else {
            let bytes = decode::read_asset(&assets_dir, &file.asset)?;
            decode::still_copy(&bytes, &file.asset, max_side, Shape::Inside, crop)?
        };
        let source_size = fc_core::gallery::source_size(&assets_dir, &file.asset);
        viewed.files.push(Viewed {
            asset: file.asset,
            media: file.media,
            source_size,
            shown_size: copy.size,
            attribution: file.attribution,
        });
        viewed.images.push(copy.into_image());
    }
    to_json(viewed)
}

fn attribution(origin: Option<&fc_core::origin::Origin>) -> Option<String> {
    origin.map(fc_core::origin::Origin::attribution)
}

/// A crop an agent asked for, refused when it isn't a part of the picture.
fn checked_crop(crop: Crop) -> Result<Crop, String> {
    let values = [crop.x, crop.y, crop.width, crop.height];
    let is_inside = crop.x >= -CROP_SLACK
        && crop.y >= -CROP_SLACK
        && crop.x + crop.width <= 1.0 + CROP_SLACK
        && crop.y + crop.height <= 1.0 + CROP_SLACK;
    let has_size = crop.width >= MIN_CROP_SHARE && crop.height >= MIN_CROP_SHARE;
    if values.iter().any(|value| !value.is_finite()) || !is_inside || !has_size {
        return Err(format!(
            "crop must be numbers inside the picture (0–1 from its top-left corner) keeping at least {MIN_CROP_SHARE} of its width and height"
        ));
    }
    Ok(crop)
}

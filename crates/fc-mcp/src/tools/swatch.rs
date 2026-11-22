//! Tools for swatches (DR5.11): create swatches from colours, edit one, and extract a palette from an image.

use super::{Desc, Tool, command_tool, kind_tool, parse, to_json};
use crate::Server;
use fc_core::color::Color16;
use fc_core::color::extract::dominant_colors;
use fc_core::command::Command;
use fc_core::kinds::SwatchCommand;
use fc_core::kinds::swatch::{
    self, CARD_WIDTH, ColorFormat, DEFAULT_PALETTE_SIZE, NewSwatch, PALETTE_SIZES, SwatchCreate, SwatchStyle,
    SwatchUpdate,
};
use fc_core::{BoardId, Id, ItemKind, MediaKind, project, v2};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Longest side images are decoded at to find their main colours (pixels). Plenty for 5–8 colours, and a
/// 4000 px photo decodes in well under a second.
pub const PALETTE_DECODE_SIDE: u32 = 256;

pub(super) fn tools() -> Vec<Tool> {
    vec![
        command_tool!("swatch_create", SwatchCreate, SwatchCreate),
        kind_tool!("swatch_update", Swatch, SwatchCommand::Update, SwatchUpdate),
        Tool {
            name: "swatch_palette_from_image",
            desc: Desc::Hand(
                "Finds the 5–8 main colours of an image card (or the top image of an image stack) and adds them as \
                 swatches in a row under it, like selecting an image and choosing \"Extract palette\". Each colour \
                 becomes a project colour with a readable name. Returns the new items and colours.",
            ),
            schema: || schemars::schema_for!(PaletteFromImage),
            run: |server, args| {
                let args = parse::<PaletteFromImage>(args)?;
                palette_from_image(server, &args).and_then(to_json)
            },
        },
    ]
}

/// MCP tool name of a swatch command.
pub(super) fn tool_name(cmd: &SwatchCommand) -> &'static str {
    match cmd {
        SwatchCommand::Update(_) => "swatch_update",
    }
}

/// Arguments of `swatch_palette_from_image`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PaletteFromImage {
    pub board: BoardId,
    /// An image or GIF card, or an image stack.
    pub item: Id,
    /// How many colours, 5–8. Default 6. An image with fewer distinct colours gives fewer.
    #[serde(default)]
    pub count: Option<usize>,
    #[serde(default)]
    pub style: SwatchStyle,
    #[serde(default)]
    pub format: ColorFormat,
}

fn palette_from_image(server: &mut Server, args: &PaletteFromImage) -> Result<fc_core::Outcome, String> {
    let count = args.count.unwrap_or(DEFAULT_PALETTE_SIZE);
    if !PALETTE_SIZES.contains(&count) {
        return Err(format!("`count` must be 5–8, got {count}"));
    }
    let (doc, _) = server.board_doc(args.board)?;
    let Some(item) = doc.item(args.item) else {
        return Err(format!("item {} does not exist on board {}", args.item, args.board));
    };
    let asset = match &item.kind {
        ItemKind::Media { asset, media: MediaKind::Image | MediaKind::Gif } => asset.clone(),
        ItemKind::ImageStack(stack) if !stack.images.is_empty() => stack.images[0].asset.clone(),
        other => return Err(format!("item {} is a {}, not an image", args.item, other.label())),
    };
    let path = project::assets_dir(server.root()).join(&asset);
    let colors = image_colors(&path, count)?;
    if colors.is_empty() {
        return Err("the image has no opaque pixels".into());
    }
    let card_size = v2(CARD_WIDTH, swatch::card_height(args.style, args.format, CARD_WIDTH));
    let create = SwatchCreate {
        board: args.board,
        colors: colors.into_iter().map(|color| NewSwatch { hex: Color16::from(color).to_hex(), name: None }).collect(),
        at: Some(swatch::row_under(&item.transform, card_size)),
        format: args.format,
        style: args.style,
        is_in_palette: false,
    };
    server.apply(Command::SwatchCreate(create))
}

/// The main colours of the image file at `path`.
pub fn image_colors(path: &Path, count: usize) -> Result<Vec<fc_core::Rgba>, String> {
    let image = image::open(path).map_err(|e| format!("could not read the image {}: {e}", path.display()))?;
    // Only ever shrink: scaling a small image up would blend its edges into colours it doesn't have.
    let is_large = image.width().max(image.height()) > PALETTE_DECODE_SIDE;
    let image = if is_large { image.thumbnail(PALETTE_DECODE_SIDE, PALETTE_DECODE_SIDE) } else { image };
    Ok(dominant_colors(image.to_rgba8().as_raw(), count))
}

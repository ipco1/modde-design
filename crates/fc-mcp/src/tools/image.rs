//! Tools for image, GIF and video cards (DR5.5): crop, adjust, replace, remove the plain background, origin, plus three
//! reads: one card's file
//! (`image_info`, what "Download original" and "Copy file path" give the user), the project gallery
//! (`project_images`, DR5.5.2) and the picture with its drawings baked in (`image_export`, DR5.17.6).
//!
//! `image_crop` and `image_replace` fill in the file's pixel size from its header when the agent leaves it out,
//! so the card takes the right shape like it does in the app. `image_replace` also takes a file to import.

use super::{Desc, Tool, kind_tool, parse, to_json};
use crate::Server;
use crate::media::MediaFile;
use fc_core::assets::{AssetId, MediaKind};
use fc_core::command::Command;
use fc_core::gallery::{self, GalleryImage, ProjectImagesArgs};
use fc_core::kinds::image::{ImageAdjust, ImageCrop, ImageRemoveBackground, ImageReplace};
use fc_core::kinds::ImageCommand;
use fc_core::origin::Origin;
use fc_core::query::TreeNode;
use fc_core::remote::Request;
use fc_core::{BoardId, Document, Id, ItemKind, project};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool {
            name: "image_crop",
            desc: Desc::Schema("Crops an image, GIF or video card."),
            schema: || schemars::schema_for!(ImageCrop),
            run: |server, args| crop(server, parse::<ImageCrop>(args)?),
        },
        kind_tool!("image_adjust", Image, ImageCommand::Adjust, ImageAdjust),
        Tool {
            name: "image_replace",
            desc: Desc::Schema("Puts another file in a media card."),
            schema: || schemars::schema_for!(ImageReplaceArgs),
            run: |server, args| replace(server, parse::<ImageReplaceArgs>(args)?),
        },
        Tool {
            name: "image_remove_background",
            desc: Desc::Schema("Removes the plain background of an image card."),
            schema: || schemars::schema_for!(ImageRemoveBackgroundArgs),
            run: |server, args| remove_background(server, parse::<ImageRemoveBackgroundArgs>(args)?),
        },
        Tool {
            name: "image_info",
            desc: Desc::Hand(
                "Reads the file behind an image, GIF or video card, or every image of an image stack: its asset id, \
                 absolute path (what \"Copy file path\" copies; copy the file from there to download the original), \
                 pixel size and credit line.",
            ),
            schema: || schemars::schema_for!(ImageInfoArgs),
            run: |server, args| info(server, parse::<ImageInfoArgs>(args)?),
        },
        Tool {
            name: "project_images",
            desc: Desc::Hand(
                "Lists every image and GIF used in a project, once per file, like the project gallery. To place one \
                 again without uploading it, call item_create with {\"Media\": {\"asset\": ..., \"media\": ...}}.",
            ),
            schema: || schemars::schema_for!(ProjectImagesArgs),
            run: |server, args| project_images(server, parse::<ProjectImagesArgs>(args)?),
        },
        Tool {
            name: "image_export",
            desc: Desc::Schema("Saves an image with its drawings drawn on it."),
            schema: || schemars::schema_for!(ImageExportArgs),
            run: |server, args| export(server, parse::<ImageExportArgs>(args)?),
        },
    ]
}

/// Saves the whole picture of an image card, at its own size (scaled down to 16 megapixels when larger; `width` and
/// `height` give the size written), with the drawings stuck to the card drawn on it, as a PNG (the image viewer's
/// "Download original" on an image you drew on, DR5.17.6). Strokes drawn on a cropped card land on the same spot
/// of the uncropped picture. An image without drawings, a GIF, an SVG or a video has nothing to bake: copy its
/// file from `image_info`'s `path` instead. Returns the file's pixel size and a copy of the picture no side longer
/// than 1024 px, to look at.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ImageExportArgs {
    pub board: BoardId,
    /// An image card.
    pub item: Id,
    /// Absolute path of the PNG to write, ending in `.png`.
    pub save_to: String,
}

#[derive(Serialize)]
struct ImageExported {
    saved_to: String,
    width: u32,
    height: u32,
    /// Turned into an MCP image block by `tool_result`.
    #[serde(rename = "_mcp_image")]
    image: crate::McpImage,
}

/// Longest side of the copy `image_export` returns to look at (the size `image_view` uses by default).
const PREVIEW_SIDE: u32 = 1024;

fn export(server: &mut Server, args: ImageExportArgs) -> Result<Value, String> {
    let path = super::design_tree::check_png_path(&args.save_to)?;
    let (doc, _) = server.board_doc(args.board)?;
    let asset = media_asset(&doc, args.item).ok_or_else(|| format!("item {} is not an image card", args.item))?;
    let size = source_size(server, &asset).ok_or("the image's file is missing or unreadable")?;
    let file = fc_core::assets::asset_path(&project::assets_dir(server.root()), &asset);
    let bytes = std::fs::read(&file).map_err(|error| format!("can't read {}: {error}", file.display()))?;
    let png = fc_render::drawn_image::render(&doc, args.item, &asset, &bytes, size)?.ok_or(
        "nothing to draw on this picture (no drawing on it, or a GIF, SVG or video); copy its file from image_info",
    )?;
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|error| format!("can't create {}: {error}", folder.display()))?;
    }
    std::fs::write(&path, &png.bytes).map_err(|error| format!("can't write {}: {error}", path.display()))?;
    to_json(ImageExported {
        saved_to: path.display().to_string(),
        width: png.width,
        height: png.height,
        // The full file can be tens of megabytes; the agent gets a small copy to look at, the file has the rest.
        image: super::vision::small_copy(&png.bytes, PREVIEW_SIDE)?.0,
    })
}

/// MCP tool name of an image command.
pub(super) fn tool_name(cmd: &ImageCommand) -> &'static str {
    match cmd {
        ImageCommand::Crop(_) => "image_crop",
        ImageCommand::Adjust(_) => "image_adjust",
        ImageCommand::Replace(_) => "image_replace",
        ImageCommand::RemoveBackground(_) => "image_remove_background",
    }
}

/// Puts another file in an image, GIF or video card (inspector "Replace…"), keeping its place, width and
/// caption. Give `asset` to reuse a file already in the project (see `project_images`), or `file` to import one.
/// The crop and origin are cleared. Returns nothing new; the card keeps its id.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ImageReplaceArgs {
    pub board: BoardId,
    pub item: Id,
    /// A file already in the project's assets folder.
    #[serde(default)]
    pub asset: Option<AssetId>,
    /// A file to import: `{"path": "/abs/file.png"}` or `{"base64": "...", "name": "file.png"}`.
    #[serde(default)]
    pub file: Option<MediaFile>,
}

/// Removes the plain background of an image card, like the Image menu's "Remove background": every pixel of the
/// colour the picture's edges are made of, joined to the edge, becomes transparent, with a soft edge. It needs no
/// model, so it works only on a picture whose edges are one flat colour (a product on white, a logo on a colour, a
/// sprite on a sheet) and refuses a busy background with the reason. The card keeps its place, size, crop, adjustments
/// and credit and shows the new PNG; the original file stays in the project, and undo (`history_undo`) brings it
/// back. Images only (PNG, JPEG, WebP), not GIFs or videos. Returns the new file's asset id, how much of the picture
/// was removed, the background colour found and a look at the result.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ImageRemoveBackgroundArgs {
    pub board: BoardId,
    /// An image card.
    pub item: Id,
    /// How far each colour channel (0 to 255) may be from the background colour and still count as background.
    /// Default 32. Raise it for a grainy or shaded background, lower it when the subject is close to the
    /// background's colour.
    #[serde(default)]
    pub tolerance: Option<u8>,
}

/// What `image_remove_background` answers.
#[derive(Serialize)]
struct BackgroundRemoved {
    /// The cut-out file, now the card's picture.
    asset: AssetId,
    /// Share of the picture made transparent, in percent.
    removed_percent: f32,
    /// The background colour found, `[red, green, blue]`.
    background: [u8; 3],
    /// Turned into an MCP image block by `tool_result`.
    #[serde(rename = "_mcp_image")]
    image: crate::McpImage,
}

/// Arguments of `image_info`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ImageInfoArgs {
    pub board: BoardId,
    /// An image, GIF or video card, or an image stack.
    pub item: Id,
}

/// One file behind a card.
#[derive(Clone, Debug, PartialEq, Serialize)]
struct ImageFile {
    asset: AssetId,
    media: MediaKind,
    path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    source_size: Option<[u32; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    attribution: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    link: Option<String>,
}

fn crop(server: &mut Server, mut crop: ImageCrop) -> Result<Value, String> {
    if crop.source_size.is_none() {
        let (doc, _) = server.board_doc(crop.board)?;
        crop.source_size = media_asset(&doc, crop.item).and_then(|asset| source_size(server, &asset));
    }
    let cmd = Command::Image(ImageCommand::Crop(crop));
    server.apply(cmd).and_then(to_json)
}

fn replace(server: &mut Server, args: ImageReplaceArgs) -> Result<Value, String> {
    let assets_dir = project::assets_dir(server.root());
    let (asset, media, size, origin) = match (args.asset, args.file) {
        (Some(asset), None) => {
            let size = source_size(server, &asset);
            let media = media_of(&asset);
            (asset, media, size, None)
        }
        (None, Some(file)) => {
            // Check the card first, so a bad target doesn't leave a copied file behind for nothing.
            let (doc, _) = server.board_doc(args.board)?;
            media_asset(&doc, args.item).ok_or_else(|| format!("item {} is not a media card", args.item))?;
            // A file from a URL keeps that URL as the card's new origin.
            let (imported, origin) = file.import(&assets_dir)?;
            let size = imported.size.map(|(width, height)| [width, height]);
            (imported.id, imported.kind, size, origin)
        }
        _ => return Err("give either `asset` or `file`".into()),
    };
    let replace = ImageReplace { board: args.board, item: args.item, asset, media, source_size: size, origin };
    server.apply(Command::Image(ImageCommand::Replace(replace))).and_then(to_json)
}

fn remove_background(server: &mut Server, args: ImageRemoveBackgroundArgs) -> Result<Value, String> {
    // Check the card first, so a GIF or a note doesn't leave a cut-out file behind for nothing.
    let (doc, _) = server.board_doc(args.board)?;
    let item = doc.item(args.item).ok_or_else(|| format!("item {} does not exist on board {}", args.item, args.board))?;
    let ItemKind::Media { asset, media: MediaKind::Image } = &item.kind else {
        let label = item.kind.label();
        return Err(format!("item {} is a {label}, not an image: only an image card can be cut out", args.item));
    };
    let tolerance = args.tolerance.unwrap_or(fc_core::cutout::DEFAULT_TOLERANCE);
    let assets_dir = project::assets_dir(server.root());
    let cut = fc_render::cutout::cut_out_asset(&assets_dir, asset, tolerance)?;
    let cut_out = ImageRemoveBackground { board: args.board, item: args.item, asset: cut.asset.id.clone() };
    server.apply(Command::Image(ImageCommand::RemoveBackground(cut_out)))?;
    to_json(BackgroundRemoved {
        asset: cut.asset.id,
        removed_percent: (cut.cut.removed_share() * 1000.0).round() / 10.0,
        background: cut.cut.background,
        image: super::vision::small_copy(&cut.png, PREVIEW_SIDE)?.0,
    })
}

/// The media kind of a stored asset, from its extension (the import names files by kind).
fn media_of(asset: &str) -> MediaKind {
    let extension = asset.rsplit('.').next().unwrap_or_default();
    match extension {
        "gif" => MediaKind::Gif,
        "mp4" | "m4v" | "mov" | "webm" | "mkv" | "avi" => MediaKind::Video,
        _ => MediaKind::Image,
    }
}

fn info(server: &mut Server, args: ImageInfoArgs) -> Result<Value, String> {
    let (doc, _) = server.board_doc(args.board)?;
    let item = doc.item(args.item).ok_or_else(|| format!("item {} does not exist on board {}", args.item, args.board))?;
    let files: Vec<(AssetId, MediaKind, Option<Origin>)> = match &item.kind {
        ItemKind::Media { asset, media } => vec![(asset.clone(), *media, item.origin.clone())],
        ItemKind::ImageStack(stack) => {
            stack.images.iter().map(|image| (image.asset.clone(), image.media, image.origin.clone())).collect()
        }
        other => return Err(format!("item {} is a {}, not an image", args.item, other.label())),
    };
    let assets_dir = project::assets_dir(server.root());
    let files: Vec<ImageFile> = files
        .into_iter()
        .map(|(asset, media, origin)| ImageFile {
            path: fc_core::assets::asset_path(&assets_dir, &asset).display().to_string(),
            source_size: source_size(server, &asset),
            attribution: origin.as_ref().map(Origin::attribution),
            link: origin.as_ref().and_then(Origin::link).map(str::to_owned),
            asset,
            media,
        })
        .collect();
    to_json(serde_json::json!({ "files": files }))
}

fn project_images(server: &mut Server, args: ProjectImagesArgs) -> Result<Value, String> {
    let mut offline: Option<Vec<GalleryImage>> = None;
    let live_tree = server.query(&Request::Tree, |ws| {
        if ws.board(args.board).is_none() {
            return Err(format!("board {} does not exist", args.board));
        }
        offline = Some(gallery::project_images(ws, args.board));
        Ok(Value::Null)
    })?;
    if let Some(images) = offline {
        return to_json(images);
    }
    // Live: the app answered with its board tree; read each board of the project from it.
    let tree: Vec<TreeNode> = serde_json::from_value(live_tree).map_err(|e| format!("unexpected answer from the app: {e}"))?;
    let project = tree
        .iter()
        .find(|node| contains(node, args.board))
        .ok_or_else(|| format!("board {} does not exist", args.board))?;
    let mut boards = Vec::new();
    flatten(project, &mut boards);
    let mut docs: Vec<(BoardId, Document)> = Vec::with_capacity(boards.len());
    for board in boards {
        let (doc, _) = server.board_doc(board)?;
        docs.push((board, doc));
    }
    to_json(gallery::collect(docs.iter().map(|(board, doc)| (*board, doc))))
}

fn contains(node: &TreeNode, board: BoardId) -> bool {
    node.id == board || node.children.iter().any(|child| contains(child, board))
}

fn flatten(node: &TreeNode, out: &mut Vec<BoardId>) {
    out.push(node.id);
    for child in &node.children {
        flatten(child, out);
    }
}

/// The asset of a media card, if `item` is one.
fn media_asset(doc: &Document, item: Id) -> Option<AssetId> {
    match &doc.item(item)?.kind {
        ItemKind::Media { asset, .. } => Some(asset.clone()),
        _ => None,
    }
}

fn source_size(server: &Server, asset: &str) -> Option<[u32; 2]> {
    gallery::source_size(&project::assets_dir(server.root()), asset)
}

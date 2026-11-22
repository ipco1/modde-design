//! Tools for image, GIF and video cards (DR5.5): crop, adjust, replace, origin, plus two reads: one card's file
//! (`image_info`, what "Download original" and "Copy file path" give the user) and the project gallery
//! (`project_images`, DR5.5.2).
//!
//! `image_crop` and `image_replace` fill in the file's pixel size from its header when the agent leaves it out,
//! so the card takes the right shape like it does in the app. `image_replace` also takes a file to import.

use super::{Desc, Tool, kind_tool, parse, to_json};
use crate::Server;
use crate::media::MediaFile;
use fc_core::assets::{AssetId, MediaKind};
use fc_core::command::Command;
use fc_core::gallery::{self, GalleryImage, ProjectImagesArgs};
use fc_core::kinds::image::{ImageAdjust, ImageCrop, ImageOriginSet, ImageReplace};
use fc_core::kinds::{ImageCommand, ImageOrigin};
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
        kind_tool!("image_origin_set", Image, ImageCommand::OriginSet, ImageOriginSet),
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
    ]
}

/// MCP tool name of an image command.
pub(super) fn tool_name(cmd: &ImageCommand) -> &'static str {
    match cmd {
        ImageCommand::Crop(_) => "image_crop",
        ImageCommand::Adjust(_) => "image_adjust",
        ImageCommand::Replace(_) => "image_replace",
        ImageCommand::OriginSet(_) => "image_origin_set",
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
    let (asset, media, size) = match (args.asset, args.file) {
        (Some(asset), None) => {
            let size = source_size(server, &asset);
            let media = media_of(&asset);
            (asset, media, size)
        }
        (None, Some(file)) => {
            // Check the card first, so a bad target doesn't leave a copied file behind for nothing.
            let (doc, _) = server.board_doc(args.board)?;
            media_asset(&doc, args.item).ok_or_else(|| format!("item {} is not a media card", args.item))?;
            // ponytail: a URL source's origin is dropped here; `image_origin_set` records it if needed.
            let (imported, _origin) = file.import(&assets_dir)?;
            let size = imported.size.map(|(width, height)| [width, height]);
            (imported.id, imported.kind, size)
        }
        _ => return Err("give either `asset` or `file`".into()),
    };
    let replace = ImageReplace { board: args.board, item: args.item, asset, media, source_size: size };
    server.apply(Command::Image(ImageCommand::Replace(replace))).and_then(to_json)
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
    let origin_of = |image: &Option<fc_core::kinds::ImageEdits>| image.as_ref().and_then(|edits| edits.origin.clone());
    let files: Vec<(AssetId, MediaKind, Option<ImageOrigin>)> = match &item.kind {
        ItemKind::Media { asset, media } => vec![(asset.clone(), *media, origin_of(&item.image))],
        ItemKind::ImageStack(stack) => {
            stack.images.iter().map(|image| (image.asset.clone(), image.media, origin_of(&image.image))).collect()
        }
        other => return Err(format!("item {} is a {}, not an image", args.item, other.label())),
    };
    let assets_dir = project::assets_dir(server.root());
    let files: Vec<ImageFile> = files
        .into_iter()
        .map(|(asset, media, origin)| ImageFile {
            path: fc_core::assets::asset_path(&assets_dir, &asset).display().to_string(),
            source_size: source_size(server, &asset),
            attribution: origin.as_ref().map(ImageOrigin::attribution),
            link: origin.as_ref().and_then(ImageOrigin::link).map(str::to_owned),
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

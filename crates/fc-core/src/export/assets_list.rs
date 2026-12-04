//! The "export assets" list of a frame (K1.4, kit G-02): every image and logo layer in it, with the files it
//! exports to, so a page's pictures leave in one go. A layer counts as an asset when it is
//!
//! - a picture: an image or GIF card, an SVG file card, or a rectangle or ellipse whose fill is a picture;
//! - artwork: an icon, a polygon, a star or a path;
//! - a logo: a frame or group whose name starts with `logo` or `icon` (after its last `/`): it leaves as one file and
//!   what is inside it is not listed again.
//!
//! Hidden layers are left out. The list only says *what*; the files are made from the presets of
//! [`super::preset`] (a format and a scale each) by `fc_render::presets::render_assets`, the same renderer a
//! frame's own export presets use. A raster layer takes the PNG presets only; an SVG preset is for artwork.
// ponytail: the logo rule is the layer's name, as for the tags of the code export; the kit has no "export this" flag
// on a layer. Add one (and an MCP property) if names turn out too fragile.

use super::preset::{ExportFormat, ExportPreset};
use crate::assets::MediaKind;
use crate::command::CommandError;
use crate::components::Tree;
use crate::math::V2;
use crate::model::{Document, Id, Item, ItemKind};
use crate::paint::FillKind;
use schemars::JsonSchema;
use serde::Serialize;
use std::collections::HashSet;

/// Most assets one list holds, so a bad frame can't stall the board.
pub const MAX_ASSETS: usize = 500;

/// What kind of layer an asset is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AssetKind {
    Image,
    Gif,
    /// An SVG file card.
    Svg,
    /// A rectangle or ellipse filled with a picture.
    ImageFill,
    Icon,
    /// A polygon, star or path.
    Vector,
    /// A frame or group named like a logo or icon.
    Logo,
}

impl AssetKind {
    /// Whether the layer is artwork: it can leave as SVG as well as PNG.
    pub fn is_vector(self) -> bool {
        matches!(self, AssetKind::Svg | AssetKind::Icon | AssetKind::Vector | AssetKind::Logo)
    }

    pub fn label(self) -> &'static str {
        match self {
            AssetKind::Image => "Image",
            AssetKind::Gif => "GIF",
            AssetKind::Svg => "SVG",
            AssetKind::ImageFill => "Image fill",
            AssetKind::Icon => "Icon",
            AssetKind::Vector => "Vector",
            AssetKind::Logo => "Logo",
        }
    }
}

/// One layer of the list.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ExportAsset {
    pub item: Id,
    /// The layer's name.
    pub name: String,
    pub kind: AssetKind,
    /// The layer's size in world units.
    pub size: V2,
    /// The name its files start with: the layer's name, with `-2`, `-3`… on a repeat.
    pub file_stem: String,
}

impl ExportAsset {
    /// The presets that apply to this layer: a picture takes the PNG ones, artwork all of them.
    pub fn presets<'p>(&self, presets: &'p [ExportPreset]) -> Vec<&'p ExportPreset> {
        presets.iter().filter(|preset| preset.format == ExportFormat::Png || self.kind.is_vector()).collect()
    }

    /// The file names its presets write: `logo.svg`, `logo@2x.png`.
    pub fn file_names(&self, presets: &[ExportPreset]) -> Vec<String> {
        self.presets(presets).iter().map(|preset| preset.file_name(&self.file_stem)).collect()
    }
}

/// What a list exports with when nothing else is chosen: PNG at 1× and 2×, and SVG.
pub fn default_presets() -> Vec<ExportPreset> {
    vec![
        ExportPreset::new(ExportFormat::Png, 1.0),
        ExportPreset::new(ExportFormat::Png, 2.0),
        ExportPreset::new(ExportFormat::Svg, 1.0),
    ]
}

/// The images and logos of `frame`, in layer order (top of the tree first to last, depth first).
pub fn list(doc: &Document, frame: Id) -> Result<Vec<ExportAsset>, CommandError> {
    let root = doc.item(frame).ok_or_else(|| CommandError(format!("item {frame} does not exist on this board")))?;
    if !matches!(root.kind, ItemKind::Frame(_)) {
        return Err(CommandError(format!("item {frame} is not a frame, section or slice")));
    }
    let tree = Tree::of(doc);
    let mut assets: Vec<ExportAsset> = Vec::new();
    let mut taken: HashSet<String> = HashSet::new();
    let mut stack: Vec<Id> = tree.children_of(frame).iter().rev().copied().collect();
    while let Some(id) = stack.pop() {
        let Some(item) = doc.item(id).filter(|item| !item.is_hidden) else { continue };
        let Some(kind) = kind_of(item) else {
            stack.extend(tree.children_of(id).iter().rev());
            continue;
        };
        if assets.len() >= MAX_ASSETS {
            return Err(CommandError(format!("a frame lists at most {MAX_ASSETS} assets")));
        }
        assets.push(ExportAsset {
            item: id,
            name: item.name.clone(),
            kind,
            size: item.transform.size,
            file_stem: unique_stem(&mut taken, item, kind),
        });
    }
    Ok(assets)
}

/// The assets of `list` named in `only` (all of them when `only` is empty); an id that is not in the list is an
/// error, so a stale call does not quietly export less.
pub fn pick(list: Vec<ExportAsset>, only: &[Id]) -> Result<Vec<ExportAsset>, CommandError> {
    if only.is_empty() {
        return Ok(list);
    }
    if let Some(unknown) = only.iter().find(|id| list.iter().all(|asset| asset.item != **id)) {
        return Err(CommandError(format!("{unknown} is not an image or logo of this frame")));
    }
    Ok(list.into_iter().filter(|asset| only.contains(&asset.item)).collect())
}

fn kind_of(item: &Item) -> Option<AssetKind> {
    match &item.kind {
        ItemKind::Media { asset, media: MediaKind::Image } => {
            Some(if asset.to_ascii_lowercase().ends_with(".svg") { AssetKind::Svg } else { AssetKind::Image })
        }
        ItemKind::Media { media: MediaKind::Gif, .. } => Some(AssetKind::Gif),
        ItemKind::Icon(_) => Some(AssetKind::Icon),
        ItemKind::Polygon(_) | ItemKind::Path { .. } => Some(AssetKind::Vector),
        ItemKind::Rect { .. } | ItemKind::Ellipse if has_picture_fill(item) => Some(AssetKind::ImageFill),
        ItemKind::Frame(_) | ItemKind::Group(_) if is_logo_name(&item.name) => Some(AssetKind::Logo),
        _ => None,
    }
}

fn has_picture_fill(item: &Item) -> bool {
    item.paint
        .as_ref()
        .is_some_and(|paint| paint.fills.iter().any(|fill| fill.is_visible && matches!(fill.kind, FillKind::Image { .. })))
}

/// `Logo`, `Brand/Logo dark`, `icon-cart`: the name after its last `/` starts with `logo` or `icon`.
fn is_logo_name(name: &str) -> bool {
    let last = name.rsplit('/').next().unwrap_or(name).trim().to_lowercase();
    last.starts_with("logo") || last.starts_with("icon")
}

/// The layer's name as a file name stem, made unique among the list's.
fn unique_stem(taken: &mut HashSet<String>, item: &Item, kind: AssetKind) -> String {
    let clean: String = item.name.chars().filter(|c| !matches!(c, '/' | '\\' | ':' | '\0')).collect();
    let clean = clean.trim();
    let base = if clean.is_empty() { kind.label().to_lowercase().replace(' ', "-") } else { clean.to_owned() };
    let mut stem = base.clone();
    let mut number = 1;
    while !taken.insert(stem.to_lowercase()) {
        number += 1;
        stem = format!("{base}-{number}");
    }
    stem
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::author::{Author, Stamp};
    use crate::command::{self, Command};
    use crate::design_tree::{DesignApply, DesignCommand};
    use crate::workspace::Workspace;
    use serde_json::json;

    fn page() -> (Workspace, crate::workspace::BoardId, Id) {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Design");
        let node = json!({ "type": "frame", "key": "root", "name": "Home", "width": 800, "layout": "vertical",
            "children": [
            { "type": "text", "name": "Title", "text": "Hello" },
            { "type": "image", "name": "Hero photo", "asset": "0123456789abcdef.png", "width": 200, "height": 100 },
            { "type": "image", "name": "Hero photo", "asset": "fedcba9876543210.png", "width": 200, "height": 100 },
            { "type": "image", "name": "Mark", "asset": "00112233445566778899aabbccddeeff.svg", "width": 24, "height": 24 },
            { "type": "icon", "name": "Cart", "icon": "house" },
            { "type": "frame", "name": "Brand/Logo dark", "layout": "horizontal", "children": [
                { "type": "icon", "name": "Inner", "icon": "plus" },
                { "type": "ellipse", "name": "Dot", "width": 8, "height": 8 }
            ]},
            { "type": "frame", "name": "Card", "layout": "vertical", "children": [
                { "type": "icon", "name": "Arrow", "icon": "plus" }
            ]}
        ]});
        let apply: DesignApply =
            serde_json::from_value(json!({ "board": board, "ops": [{ "op": "insert", "node": node }] })).unwrap();
        let stamp = Stamp { by: Author::User, at_ms: 0 };
        let outcome = command::apply(&mut workspace, &Command::Design(DesignCommand::Apply(apply)), &stamp).unwrap();
        (workspace, board, outcome.names["root"])
    }

    #[test]
    fn the_list_holds_pictures_artwork_and_logos_once_in_layer_order_with_unique_file_stems() {
        let (workspace, board, root) = page();
        let doc = &workspace.board(board).unwrap().doc;
        let assets = list(doc, root).unwrap();
        let listed: Vec<(&str, AssetKind, &str)> =
            assets.iter().map(|asset| (asset.name.as_str(), asset.kind, asset.file_stem.as_str())).collect();
        assert_eq!(
            listed,
            [
                ("Hero photo", AssetKind::Image, "Hero photo"),
                ("Hero photo", AssetKind::Image, "Hero photo-2"),
                ("Mark", AssetKind::Svg, "Mark"),
                ("Cart", AssetKind::Icon, "Cart"),
                ("Brand/Logo dark", AssetKind::Logo, "BrandLogo dark"),
                ("Arrow", AssetKind::Icon, "Arrow"),
            ],
            "text and plain frames are not assets, a logo's insides are not listed again, a plain frame is entered"
        );
    }

    #[test]
    fn a_picture_takes_the_png_presets_only_and_artwork_takes_them_all() {
        let (workspace, board, root) = page();
        let assets = list(&workspace.board(board).unwrap().doc, root).unwrap();
        let presets = default_presets();
        assert_eq!(assets[0].file_names(&presets), ["Hero photo.png", "Hero photo@2x.png"]);
        assert_eq!(assets[1].file_names(&presets), ["Hero photo-2.png", "Hero photo-2@2x.png"]);
        assert_eq!(assets[2].file_names(&presets), ["Mark.png", "Mark@2x.png", "Mark.svg"]);
    }

    #[test]
    fn a_pick_names_layers_of_the_list_and_refuses_one_that_is_not_in_it() {
        let (workspace, board, root) = page();
        let doc = &workspace.board(board).unwrap().doc;
        let all = list(doc, root).unwrap();
        let cart = all[3].item;
        let picked = pick(all.clone(), &[cart]).unwrap();
        assert_eq!(picked.iter().map(|asset| asset.name.as_str()).collect::<Vec<_>>(), ["Cart"]);
        assert_eq!(pick(all.clone(), &[]).unwrap().len(), all.len());
        let title = doc.items.iter().find(|item| item.name == "Title").unwrap().id;
        assert!(pick(all, &[title]).is_err());
    }

    #[test]
    fn a_hidden_layer_and_a_non_frame_are_left_out_or_refused() {
        let (mut workspace, board, root) = page();
        let cart = workspace.board(board).unwrap().doc.items.iter().find(|item| item.name == "Cart").unwrap().id;
        workspace.board_mut(board).unwrap().doc.item_mut(cart).unwrap().is_hidden = true;
        let doc = &workspace.board(board).unwrap().doc;
        assert!(list(doc, root).unwrap().iter().all(|asset| asset.name != "Cart"));
        assert!(list(doc, cart).is_err(), "an icon is not a frame");
    }
}

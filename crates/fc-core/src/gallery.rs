//! The project gallery (DR5.5.2): every image and GIF used anywhere in a project, once per file, so the user can
//! place one again without uploading it again. A new card points at the same asset, because assets are stored
//! once by content hash.
//!
//! Placing an image from the gallery is an ordinary `item_create` with `ItemKind::Media` and the gallery entry's
//! asset; this module only lists what there is.

use crate::assets::{AssetId, MediaKind};
use crate::kinds::ImageOrigin;
use crate::model::{Document, Id, ItemKind};
use crate::workspace::{BoardId, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

/// Arguments of `project_images`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectImagesArgs {
    /// The project, or any board inside it.
    pub board: BoardId,
}

/// One file of the gallery.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct GalleryImage {
    pub asset: AssetId,
    /// Image or GIF.
    pub media: MediaKind,
    /// Cards and stacked images that show this file, in the whole project.
    pub uses: usize,
    /// Where the file is first used: a board and a card on it.
    pub board: BoardId,
    pub item: Id,
    /// Where the first card's picture came from, if it says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<ImageOrigin>,
}

/// The project `board` is in and every board inside it, parents before their children.
pub fn project_boards(ws: &Workspace, board: BoardId) -> Vec<BoardId> {
    let mut boards = Vec::new();
    let mut pending = vec![ws.project_of(board)];
    while let Some(next) = pending.pop() {
        if ws.board(next).is_none() || boards.contains(&next) {
            continue;
        }
        boards.push(next);
        pending.extend(ws.children(next).into_iter().rev());
    }
    boards
}

/// The images and GIFs on `boards`, once per file, in the order they are first met (boards in order, items back
/// to front, a stack's images top first).
pub fn collect<'a>(boards: impl IntoIterator<Item = (BoardId, &'a Document)>) -> Vec<GalleryImage> {
    let mut images: Vec<GalleryImage> = Vec::new();
    let mut index_of: HashMap<AssetId, usize> = HashMap::new();
    let mut add = |board: BoardId, item: Id, asset: &AssetId, media: MediaKind, origin: Option<&ImageOrigin>| {
        if media == MediaKind::Video {
            return;
        }
        match index_of.get(asset) {
            Some(index) => images[*index].uses += 1,
            None => {
                index_of.insert(asset.clone(), images.len());
                let origin = origin.cloned();
                images.push(GalleryImage { asset: asset.clone(), media, uses: 1, board, item, origin });
            }
        }
    };
    for (board, doc) in boards {
        for item in &doc.items {
            match &item.kind {
                ItemKind::Media { asset, media } => {
                    let origin = item.image.as_ref().and_then(|edits| edits.origin.as_ref());
                    add(board, item.id, asset, *media, origin);
                }
                ItemKind::ImageStack(stack) => {
                    for image in &stack.images {
                        let origin = image.image.as_ref().and_then(|edits| edits.origin.as_ref());
                        add(board, item.id, &image.asset, image.media, origin);
                    }
                }
                _ => {}
            }
        }
    }
    images
}

/// The gallery of the project `board` is in.
pub fn project_images(ws: &Workspace, board: BoardId) -> Vec<GalleryImage> {
    let boards = project_boards(ws, board);
    collect(boards.iter().filter_map(|id| ws.board(*id).map(|found| (*id, &found.doc))))
}

/// Pixel size of a stored image from its header (`[width, height]`), or `None` when it can't be read.
/// An SVG gives the size it declares.
// ponytail: ignores EXIF rotation, so a rotated JPEG reads sideways; the app's decoder corrects it on screen.
pub fn source_size(assets_dir: &Path, asset: &str) -> Option<[u32; 2]> {
    crate::kinds::image::check_asset_id(asset).ok()?;
    let path = crate::assets::asset_path(assets_dir, asset);
    if asset.ends_with(".svg") {
        let text = std::fs::read_to_string(path).ok()?;
        let [width, height] = crate::svg::size(&text)?;
        return Some([width.ceil() as u32, height.ceil() as u32]);
    }
    let size = imagesize::size(path).ok()?;
    Some([u32::try_from(size.width).ok()?, u32::try_from(size.height).ok()?])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kinds::{ImageEdits, ImageStack, StackImage};
    use crate::math::{V2, v2};
    use crate::workspace::BoardKind;

    fn media(doc: &mut Document, asset: &str, media: MediaKind) -> Id {
        doc.add_item(ItemKind::Media { asset: asset.into(), media }, V2::ZERO, v2(100.0, 80.0))
    }

    #[test]
    fn the_gallery_lists_each_image_of_the_project_once_and_skips_videos() {
        let mut ws = Workspace::default();
        let project = ws.add_project("Manor");
        let child = ws.add_child(project, "Hall", BoardKind::Board, V2::ZERO).unwrap();
        let other = ws.add_project("Other");
        let doc = &mut ws.board_mut(project).unwrap().doc;
        let first = media(doc, "a.png", MediaKind::Image);
        let origin = ImageOrigin::Url { url: "https://example.com/a.png".into() };
        doc.item_mut(first).unwrap().image = Some(ImageEdits { origin: Some(origin.clone()), ..Default::default() });
        media(doc, "v.mp4", MediaKind::Video);
        let doc = &mut ws.board_mut(child).unwrap().doc;
        media(doc, "a.png", MediaKind::Image);
        let image = |asset: &str| StackImage {
            asset: asset.into(),
            media: MediaKind::Gif,
            size: v2(10.0, 10.0),
            name: String::new(),
            caption: String::new(),
            image: None,
        };
        let stack = ImageStack { images: vec![image("b.gif"), image("a.png")] };
        doc.add_item(ItemKind::ImageStack(stack), V2::ZERO, v2(10.0, 10.0));
        media(&mut ws.board_mut(other).unwrap().doc, "c.png", MediaKind::Image);

        let gallery = project_images(&ws, child);
        let assets: Vec<&str> = gallery.iter().map(|image| image.asset.as_str()).collect();
        assert_eq!(assets, ["a.png", "b.gif"]);
        assert_eq!(gallery[0].uses, 3);
        assert_eq!((gallery[0].board, gallery[0].item), (project, first));
        assert_eq!(gallery[0].origin, Some(origin));
    }

    #[test]
    fn source_size_reads_the_header_and_refuses_paths() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("logo.svg"), r#"<svg width="30" height="10.5"/>"#).unwrap();
        assert_eq!(source_size(dir.path(), "logo.svg"), Some([30, 11]));
        assert_eq!(source_size(dir.path(), "../logo.svg"), None);
        assert_eq!(source_size(dir.path(), "missing.png"), None);
    }
}

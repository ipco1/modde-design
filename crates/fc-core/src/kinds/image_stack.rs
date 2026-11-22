//! Image stack: several images in one stacked card that opens as a gallery (DR5.6). It is made
//! from a selection of image cards and can be split back into them.
//!
//! Creating and splitting act on several items, so they are top-level commands
//! (`image_stack_create`, `image_stack_split`) rather than edits of one stack.

use super::{error, wrong_kind};
use crate::assets::{AssetId, MediaKind};
use crate::command::{CommandError, Outcome};
use crate::math::{V2, v2};
use crate::model::{Document, Id, ItemKind};
use crate::wall;
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Gap between the cards a split lays out in a row (world units).
pub const SPLIT_GAP: f32 = 16.0;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ImageStack {
    /// Top of the stack first. At least one.
    pub images: Vec<StackImage>,
}

/// One image of a stack, with what its card had, so splitting gives the card back.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct StackImage {
    pub asset: AssetId,
    /// Image or GIF.
    pub media: MediaKind,
    /// Card size before stacking (world units).
    pub size: V2,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub caption: String,
}

impl ImageStack {
    pub(super) fn check(&self) -> Result<(), CommandError> {
        if self.images.is_empty() {
            return error("an image stack needs at least one image");
        }
        if self.images.iter().any(|image| image.media == MediaKind::Video) {
            return error("an image stack holds images and GIFs, not videos");
        }
        if self.images.iter().any(|image| !(image.size.x > 0.0 && image.size.y > 0.0)) {
            return error("every stacked image needs a positive size");
        }
        Ok(())
    }
}

/// Stacks image and GIF cards into one image stack card at the place of the first one
/// (select images, "Stack"). Returns the stack's id.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ImageStackCreate {
    pub board: BoardId,
    /// Image or GIF cards, top of the stack first. At least two.
    pub items: Vec<Id>,
}

/// Splits an image stack back into image cards, in a row from where the stack was
/// (stack menu "Unstack"). Returns the new card ids, top image first.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ImageStackSplit {
    pub board: BoardId,
    pub item: Id,
}

pub(crate) fn create(doc: &mut Document, create: &ImageStackCreate) -> Result<Outcome, CommandError> {
    if create.items.len() < 2 {
        return error("stack at least two images");
    }
    let mut images = Vec::with_capacity(create.items.len());
    for id in &create.items {
        let Some(item) = doc.item(*id) else { return error(format!("item {id} does not exist on this board")) };
        let ItemKind::Media { asset, media } = &item.kind else { return Err(wrong_kind(*id, "image", &item.kind)) };
        if *media == MediaKind::Video {
            return error(format!("item {id} is a video; only images and GIFs stack"));
        }
        if images.iter().any(|image: &(Id, StackImage)| image.0 == *id) {
            return error(format!("item {id} is listed twice"));
        }
        let image = StackImage {
            asset: asset.clone(),
            media: *media,
            size: item.transform.size,
            name: item.name.clone(),
            caption: item.caption.clone(),
        };
        images.push((*id, image));
    }
    let first = doc.item(create.items[0]).expect("checked above");
    let (pos, size, wall_id) = (first.transform.pos, first.transform.size, first.parent);
    let wall_index = wall_id.and_then(|w| wall::children(doc, w).iter().position(|id| *id == create.items[0]));

    doc.remove(&create.items);
    let stack = ImageStack { images: images.into_iter().map(|(_, image)| image).collect() };
    let id = doc.add_item(ItemKind::ImageStack(stack), pos, size);
    if let (Some(wall_id), Some(index)) = (wall_id, wall_index) {
        wall::insert(doc, wall_id, id, index);
    }
    wall::layout(doc);
    Ok(Outcome { items: vec![id], ..Default::default() })
}

pub(crate) fn split(doc: &mut Document, split: &ImageStackSplit) -> Result<Outcome, CommandError> {
    let Some(item) = doc.item(split.item) else {
        return error(format!("item {} does not exist on this board", split.item));
    };
    let ItemKind::ImageStack(stack) = &item.kind else { return Err(wrong_kind(split.item, "image stack", &item.kind)) };
    let images = stack.images.clone();
    let transform = item.transform;
    let wall_id = item.parent;
    let wall_index = wall_id.and_then(|w| wall::children(doc, w).iter().position(|id| *id == split.item));

    doc.remove(&[split.item]);
    let mut left = transform.pos.x - transform.size.x * 0.5;
    let top = transform.pos.y - transform.size.y * 0.5;
    let mut new_ids = Vec::with_capacity(images.len());
    for image in images {
        let center = v2(left + image.size.x * 0.5, top + image.size.y * 0.5);
        left += image.size.x + SPLIT_GAP;
        let id = doc.add_item(ItemKind::Media { asset: image.asset, media: image.media }, center, image.size);
        if let Some(card) = doc.item_mut(id) {
            if !image.name.is_empty() {
                card.name = image.name;
            }
            card.caption = image.caption;
        }
        new_ids.push(id);
    }
    if let (Some(wall_id), Some(index)) = (wall_id, wall_index) {
        for (offset, id) in new_ids.iter().enumerate() {
            wall::insert(doc, wall_id, *id, index + offset);
        }
    }
    wall::layout(doc);
    Ok(Outcome { items: new_ids, ..Default::default() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(doc: &mut Document, asset: &str, x: f32) -> Id {
        let kind = ItemKind::Media { asset: asset.into(), media: MediaKind::Image };
        let id = doc.add_item(kind, v2(x, 0.0), v2(100.0, 80.0));
        doc.item_mut(id).unwrap().caption = format!("{asset} caption");
        id
    }

    #[test]
    fn stacking_and_splitting_gives_the_cards_back() {
        let mut doc = Document::default();
        let a = image(&mut doc, "a.png", 0.0);
        let b = image(&mut doc, "b.png", 200.0);
        let stack = create(&mut doc, &ImageStackCreate { board: 1, items: vec![b, a] }).unwrap().items[0];
        assert_eq!(doc.items.len(), 1);
        assert_eq!(doc.item(stack).unwrap().transform.pos, v2(200.0, 0.0));

        let cards = split(&mut doc, &ImageStackSplit { board: 1, item: stack }).unwrap().items;
        let assets: Vec<_> = cards
            .iter()
            .map(|id| match &doc.item(*id).unwrap().kind {
                ItemKind::Media { asset, .. } => asset.clone(),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(assets, ["b.png", "a.png"]);
        assert_eq!(doc.item(cards[1]).unwrap().caption, "a.png caption");
        assert_eq!(doc.item(cards[1]).unwrap().transform.pos.x, 200.0 + 100.0 + SPLIT_GAP);
    }

    #[test]
    fn only_images_stack() {
        let mut doc = Document::default();
        let a = image(&mut doc, "a.png", 0.0);
        let note = doc.add_item(ItemKind::Note { text: String::new() }, V2::ZERO, v2(10.0, 10.0));
        assert!(create(&mut doc, &ImageStackCreate { board: 1, items: vec![a, note] }).is_err());
        assert!(create(&mut doc, &ImageStackCreate { board: 1, items: vec![a] }).is_err());
        assert!(create(&mut doc, &ImageStackCreate { board: 1, items: vec![a, a] }).is_err());
        assert_eq!(doc.items.len(), 2, "a refused stack changes nothing");
    }
}

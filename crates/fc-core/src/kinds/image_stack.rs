//! Image stack: several images in one stacked card that opens as a gallery (DR5.6). It is made
//! from a selection of image cards and can be split back into them.
//!
//! Creating and splitting act on several items, so they are top-level commands
//! (`image_stack_create`, `image_stack_split`). Edits of one stack (reorder, pull one image out) are
//! [`ImageStackCommand`], wrapped by `Command::ImageStack`, with tools `image_stack_<op>`.

use super::image::ImageEdits;
use super::{error, kind_command, move_to, wrong_kind};
use crate::assets::{AssetId, MediaKind};
use crate::command::{CommandError, Outcome};
use crate::math::{V2, v2};
use crate::model::{Document, Id, Item, ItemKind};
use crate::origin::Origin;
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
    /// The card's crop and adjustments (`Item::image`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<ImageEdits>,
    /// Where the card's picture came from (`Item::origin`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<Origin>,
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
        for image in &self.images {
            super::image::check_asset_id(&image.asset)?;
        }
        Ok(())
    }
}

impl StackImage {
    fn from_card(item: &Item, asset: &AssetId, media: MediaKind) -> StackImage {
        StackImage {
            asset: asset.clone(),
            media,
            size: item.transform.size,
            name: item.name.clone(),
            caption: item.caption.clone(),
            image: item.image.clone(),
            origin: item.origin.clone(),
        }
    }

    /// Adds this image back to `doc` as a card centred on `center`. Returns its id.
    fn into_card(self, doc: &mut Document, center: V2) -> Id {
        let id = doc.add_item(ItemKind::Media { asset: self.asset, media: self.media }, center, self.size);
        if let Some(card) = doc.item_mut(id) {
            if !self.name.is_empty() {
                card.name = self.name;
            }
            card.caption = self.caption;
            card.image = self.image;
            card.origin = self.origin;
        }
        id
    }
}

/// Stacks image and GIF cards into one image stack card at the place of the first one
/// (select images, "Stack images"). Stacks in the selection join with their images in place, so this also
/// adds images to a stack. Returns the stack's id.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ImageStackCreate {
    pub board: BoardId,
    /// Image, GIF or image stack cards, top of the stack first. At least two images in all.
    pub items: Vec<Id>,
}

/// Splits an image stack back into image cards, in a row from where the stack was
/// (stack menu "Unstack"). Returns the new card ids, top image first.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ImageStackSplit {
    pub board: BoardId,
    pub item: Id,
}

kind_command!(
    /// Edits one image stack.
    ImageStackCommand {
        Reorder(ImageStackReorder),
        Pull(ImageStackPull),
    }
);

/// Moves one image of a stack to another place in it (gallery view: "Put on top", or drag a thumbnail).
/// Index 0 is the top of the stack, the image the card shows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ImageStackReorder {
    pub board: BoardId,
    pub item: Id,
    pub from: usize,
    /// Clamped to the end.
    pub to: usize,
}

/// Takes one image out of a stack as its own card, next to the stack (gallery view "Take out"). A stack keeps
/// at least one image; to split it whole, use `image_stack_split`. Returns the new card's id.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ImageStackPull {
    pub board: BoardId,
    pub item: Id,
    /// 0 is the top of the stack.
    pub index: usize,
    /// Centre of the new card. Default: right of the stack.
    #[serde(default)]
    pub at: Option<V2>,
}

pub(crate) fn create(doc: &mut Document, create: &ImageStackCreate) -> Result<Outcome, CommandError> {
    if create.items.len() < 2 {
        return error("stack at least two images");
    }
    let mut images = Vec::with_capacity(create.items.len());
    for (index, id) in create.items.iter().enumerate() {
        if create.items[..index].contains(id) {
            return error(format!("item {id} is listed twice"));
        }
        let Some(item) = doc.item(*id) else { return error(format!("item {id} does not exist on this board")) };
        match &item.kind {
            ItemKind::Media { media: MediaKind::Video, .. } => {
                return error(format!("item {id} is a video; only images and GIFs stack"));
            }
            ItemKind::Media { asset, media } => images.push(StackImage::from_card(item, asset, *media)),
            ItemKind::ImageStack(stack) => images.extend(stack.images.iter().cloned()),
            other => return Err(wrong_kind(*id, "image", other)),
        }
    }
    if images.len() < 2 {
        return error("stack at least two images");
    }
    let Some(first) = doc.item(create.items[0]) else { return error("stack at least two images") };
    let (pos, size, wall_id) = (first.transform.pos, first.transform.size, first.parent);
    let wall_index = wall_id.and_then(|w| wall::children(doc, w).iter().position(|id| *id == create.items[0]));

    doc.remove(&create.items);
    let id = doc.add_item(ItemKind::ImageStack(ImageStack { images }), pos, size);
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
        new_ids.push(image.into_card(doc, center));
    }
    if let (Some(wall_id), Some(index)) = (wall_id, wall_index) {
        for (offset, id) in new_ids.iter().enumerate() {
            wall::insert(doc, wall_id, *id, index + offset);
        }
    }
    wall::layout(doc);
    Ok(Outcome { items: new_ids, ..Default::default() })
}

/// Applies an edit of one stack. On error nothing is changed.
pub(crate) fn apply(doc: &mut Document, command: &ImageStackCommand) -> Result<Outcome, CommandError> {
    match command {
        ImageStackCommand::Reorder(reorder) => {
            let stack = stack_mut(doc, reorder.item)?;
            if reorder.from >= stack.images.len() {
                return error(format!("the stack has {} images; there is no image {}", stack.images.len(), reorder.from));
            }
            move_to(&mut stack.images, reorder.from, reorder.to);
            Ok(Outcome::default())
        }
        ImageStackCommand::Pull(pull) => pull_image(doc, pull),
    }
}

fn stack_mut(doc: &mut Document, id: Id) -> Result<&mut ImageStack, CommandError> {
    let Some(item) = doc.item_mut(id) else { return error(format!("item {id} does not exist on this board")) };
    match &mut item.kind {
        ItemKind::ImageStack(stack) => Ok(stack),
        other => Err(wrong_kind(id, "image stack", other)),
    }
}

fn pull_image(doc: &mut Document, pull: &ImageStackPull) -> Result<Outcome, CommandError> {
    let Some(stack_item) = doc.item(pull.item) else {
        return error(format!("item {} does not exist on this board", pull.item));
    };
    let transform = stack_item.transform;
    let wall_id = stack_item.parent;
    let stack = stack_mut(doc, pull.item)?;
    if pull.index >= stack.images.len() {
        return error(format!("the stack has {} images; there is no image {}", stack.images.len(), pull.index));
    }
    if stack.images.len() == 1 {
        return error("a stack keeps at least one image; split it with image_stack_split instead");
    }
    let image = stack.images.remove(pull.index);
    let beside = v2(
        transform.pos.x + transform.size.x * 0.5 + SPLIT_GAP + image.size.x * 0.5,
        transform.pos.y - transform.size.y * 0.5 + image.size.y * 0.5,
    );
    let id = image.into_card(doc, pull.at.unwrap_or(beside));
    if let Some(wall_id) = wall_id
        && let Some(index) = wall::children(doc, wall_id).iter().position(|child| *child == pull.item)
    {
        wall::insert(doc, wall_id, id, index + 1);
        wall::layout(doc);
    }
    Ok(Outcome { items: vec![id], ..Default::default() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kinds::image::{Crop, ImageEdits};

    fn image(doc: &mut Document, asset: &str, x: f32) -> Id {
        let kind = ItemKind::Media { asset: asset.into(), media: MediaKind::Image };
        let id = doc.add_item(kind, v2(x, 0.0), v2(100.0, 80.0));
        doc.item_mut(id).unwrap().caption = format!("{asset} caption");
        id
    }

    fn assets(doc: &Document, ids: &[Id]) -> Vec<String> {
        ids.iter()
            .map(|id| match &doc.item(*id).unwrap().kind {
                ItemKind::Media { asset, .. } => asset.clone(),
                other => panic!("{other:?}"),
            })
            .collect()
    }

    fn stack_assets(doc: &Document, id: Id) -> Vec<String> {
        match &doc.item(id).unwrap().kind {
            ItemKind::ImageStack(stack) => stack.images.iter().map(|image| image.asset.clone()).collect(),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn stacking_and_splitting_gives_the_cards_back() {
        let mut doc = Document::default();
        let a = image(&mut doc, "a.png", 0.0);
        let b = image(&mut doc, "b.png", 200.0);
        let crop = Crop { x: 0.0, y: 0.0, width: 0.5, height: 0.5 };
        doc.item_mut(a).unwrap().image = Some(ImageEdits { crop: Some(crop), ..Default::default() });
        doc.item_mut(a).unwrap().origin = Some(Origin::of_url("https://example.com/a.png"));
        let stack = create(&mut doc, &ImageStackCreate { board: 1, items: vec![b, a] }).unwrap().items[0];
        assert_eq!(doc.items.len(), 1);
        assert_eq!(doc.item(stack).unwrap().transform.pos, v2(200.0, 0.0));

        let cards = split(&mut doc, &ImageStackSplit { board: 1, item: stack }).unwrap().items;
        assert_eq!(assets(&doc, &cards), ["b.png", "a.png"]);
        let second = doc.item(cards[1]).unwrap();
        assert_eq!(second.caption, "a.png caption");
        assert_eq!(second.image.as_ref().unwrap().crop, Some(crop), "the crop comes back too");
        assert_eq!(second.origin.as_ref().map(|origin| origin.site.as_str()), Some("example.com"), "and the credit");
        assert_eq!(second.transform.pos.x, 200.0 + 100.0 + SPLIT_GAP);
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

    #[test]
    fn stacking_a_stack_with_images_adds_them_in_place() {
        let mut doc = Document::default();
        let a = image(&mut doc, "a.png", 0.0);
        let b = image(&mut doc, "b.png", 200.0);
        let c = image(&mut doc, "c.png", 400.0);
        let stack = create(&mut doc, &ImageStackCreate { board: 1, items: vec![a, b] }).unwrap().items[0];
        let bigger = create(&mut doc, &ImageStackCreate { board: 1, items: vec![c, stack] }).unwrap().items[0];
        assert_eq!(doc.items.len(), 1);
        assert_eq!(stack_assets(&doc, bigger), ["c.png", "a.png", "b.png"]);
    }

    #[test]
    fn reordering_puts_an_image_on_top() {
        let mut doc = Document::default();
        let a = image(&mut doc, "a.png", 0.0);
        let b = image(&mut doc, "b.png", 200.0);
        let c = image(&mut doc, "c.png", 400.0);
        let stack = create(&mut doc, &ImageStackCreate { board: 1, items: vec![a, b, c] }).unwrap().items[0];
        let reorder = ImageStackReorder { board: 1, item: stack, from: 2, to: 0 };
        apply(&mut doc, &ImageStackCommand::Reorder(reorder)).unwrap();
        assert_eq!(stack_assets(&doc, stack), ["c.png", "a.png", "b.png"]);
        let missing = ImageStackReorder { board: 1, item: stack, from: 3, to: 0 };
        assert!(apply(&mut doc, &ImageStackCommand::Reorder(missing)).is_err());
    }

    #[test]
    fn pulling_takes_one_image_out_beside_the_stack_but_never_the_last() {
        let mut doc = Document::default();
        let a = image(&mut doc, "a.png", 0.0);
        let b = image(&mut doc, "b.png", 200.0);
        let stack = create(&mut doc, &ImageStackCreate { board: 1, items: vec![a, b] }).unwrap().items[0];
        let pull = |index| ImageStackCommand::Pull(ImageStackPull { board: 1, item: stack, index, at: None });
        let card = apply(&mut doc, &pull(1)).unwrap().items[0];
        assert_eq!(assets(&doc, &[card]), ["b.png"]);
        assert_eq!(doc.item(card).unwrap().transform.pos.x, 50.0 + SPLIT_GAP + 50.0);
        assert_eq!(stack_assets(&doc, stack), ["a.png"]);
        assert!(apply(&mut doc, &pull(0)).is_err(), "the last image stays");
    }
}

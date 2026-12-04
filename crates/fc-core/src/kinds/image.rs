//! Image edits (DR5.5): the crop, its fixed ratio and colour adjustments. Where the picture came from (a web
//! address, an image bank with its credit) is the item's `origin` (`crate::origin`), shared with every kind.
//!
//! Image, GIF and video cards stay `ItemKind::Media`; their edits live in `Item::image`, which is
//! `None` for every other kind and for an image nobody has edited. The edits are applied when the
//! card is drawn: the file in `assets/` is never changed, so undo and "Download original" always
//! have the original.
//!
//! [`ImageCommand`] is wrapped by `Command::Image`; its MCP tools are `image_<op>`.
//!
//! The card's height follows the crop: a command that changes what the card shows (crop, replace)
//! takes the file's pixel size (`source_size`) and sets the card's height from it, in the same
//! command, so undo restores the crop and the size together. The app reads the size from its media
//! cache and fc-mcp from the file's header.

use super::{error, kind_command};
use crate::assets::{AssetId, MediaKind};
use crate::command::{CommandError, Outcome};
use crate::model::{Document, Id, Item, ItemKind};
use crate::wall;
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub mod drawings;

/// Height of the caption row under a media card's picture (world units, v3: 12 px text in a 32 px row).
/// The card draws it, and the card's height counts it.
pub const CAPTION_HEIGHT: f32 = 32.0;
/// Adjustments go from `-ADJUST_LIMIT` to `ADJUST_LIMIT`; 0 leaves the picture as it is.
pub const ADJUST_LIMIT: i8 = 100;
/// The smallest crop side, as a share of the picture's side. Smaller crops are refused.
pub const MIN_CROP_SIDE: f32 = 0.01;
/// Float slack when checking that a crop stays inside the picture.
const CROP_SLACK: f32 = 1e-4;

/// What was done to an image card. Every field is optional; an image with none of them has no
/// `ImageEdits` at all (`Item::image` is `None`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ImageEdits {
    /// The part of the picture the card shows. `None` = all of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crop: Option<Crop>,
    /// The aspect ratio the crop keeps while it is edited (Storyflow's fixed ratio). `None` = free.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ratio: Option<Ratio>,
    #[serde(default, skip_serializing_if = "Adjust::is_neutral")]
    pub adjust: Adjust,
}

impl ImageEdits {
    pub fn is_empty(&self) -> bool {
        self.crop.is_none() && self.ratio.is_none() && self.adjust.is_neutral()
    }
}

/// A rectangle of the picture, as shares of its width and height (0..1, from the top-left corner).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Crop {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Crop {
    /// The whole picture.
    pub const FULL: Crop = Crop { x: 0.0, y: 0.0, width: 1.0, height: 1.0 };

    fn check(&self) -> Result<(), CommandError> {
        let values = [self.x, self.y, self.width, self.height];
        if values.iter().any(|value| !value.is_finite()) {
            return error("crop values must be numbers");
        }
        if self.width < MIN_CROP_SIDE || self.height < MIN_CROP_SIDE {
            return error(format!("a crop keeps at least {MIN_CROP_SIDE} of the picture's width and height"));
        }
        let is_inside = self.x >= -CROP_SLACK
            && self.y >= -CROP_SLACK
            && self.x + self.width <= 1.0 + CROP_SLACK
            && self.y + self.height <= 1.0 + CROP_SLACK;
        if !is_inside {
            return error("a crop must stay inside the picture: x and y from 0, x + width and y + height up to 1");
        }
        Ok(())
    }

    /// Whether it keeps the whole picture.
    pub fn is_full(&self) -> bool {
        let close = |a: f32, b: f32| (a - b).abs() <= CROP_SLACK;
        close(self.x, 0.0) && close(self.y, 0.0) && close(self.width, 1.0) && close(self.height, 1.0)
    }

    /// The largest crop of `ratio` (width ÷ height, in pixels) inside this one, around its centre.
    pub fn fit_ratio(&self, source_size: [u32; 2], ratio: f32) -> Crop {
        let [source_width, source_height] = source_size.map(|side| side.max(1) as f32);
        let pixel_width = self.width * source_width;
        let pixel_height = self.height * source_height;
        let (new_width, new_height) = if pixel_width / pixel_height > ratio {
            (pixel_height * ratio / source_width, self.height)
        } else {
            (self.width, pixel_width / ratio / source_height)
        };
        Crop {
            x: self.x + (self.width - new_width) * 0.5,
            y: self.y + (self.height - new_height) * 0.5,
            width: new_width,
            height: new_height,
        }
    }
}

/// A fixed aspect ratio, such as 1:1, 4:5 or 16:9.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Ratio {
    pub width: u16,
    pub height: u16,
}

impl Ratio {
    /// Width ÷ height.
    pub fn value(self) -> f32 {
        f32::from(self.width) / f32::from(self.height.max(1))
    }

    fn check(&self) -> Result<(), CommandError> {
        if self.width == 0 || self.height == 0 {
            return error("a ratio needs a width and a height above 0");
        }
        Ok(())
    }
}

/// Colour adjustments, each from -100 to 100. 0 leaves the picture as it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Adjust {
    /// -100 is black, 100 is white.
    #[serde(default)]
    pub brightness: i8,
    /// -100 is flat grey, 100 doubles the contrast.
    #[serde(default)]
    pub contrast: i8,
    /// -100 is black and white, 100 doubles the colour.
    #[serde(default)]
    pub saturation: i8,
}

impl Adjust {
    pub fn is_neutral(&self) -> bool {
        *self == Adjust::default()
    }
}

/// Refuses asset ids that could point outside `assets/`: an asset id is a file name made by the import
/// (`<hash>.<ext>`), so it has no path separators and no leading dot.
pub fn check_asset_id(asset: &str) -> Result<(), CommandError> {
    if !crate::assets::is_asset_id(asset) {
        return error(format!("`{asset}` is not an asset id (a file name in the project's assets folder)"));
    }
    Ok(())
}

/// Width ÷ height of what a card shows: the crop of a picture of `source_size` pixels.
pub fn shown_aspect(source_size: [u32; 2], crop: Option<Crop>) -> f32 {
    let crop = crop.unwrap_or(Crop::FULL);
    let [width, height] = source_size.map(|side| side.max(1) as f32);
    (crop.width * width) / (crop.height * height).max(f32::EPSILON)
}

/// The height of a media card `width` wide that shows a picture of `aspect` (width ÷ height), with the caption
/// row when it has a caption.
pub fn card_height(width: f32, aspect: f32, has_caption: bool) -> f32 {
    let caption = if has_caption { CAPTION_HEIGHT } else { 0.0 };
    width / aspect.max(f32::EPSILON) + caption
}

kind_command!(
    /// Edits an image, GIF or video card.
    ImageCommand {
        Crop(ImageCrop),
        Adjust(ImageAdjust),
        Replace(ImageReplace),
        RemoveBackground(ImageRemoveBackground),
    }
);

/// Crops an image, GIF or video card, like the crop tool of the large viewer (double-click the image,
/// Crop, Apply). Sets the crop and the fixed ratio together; the card takes the crop's shape.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ImageCrop {
    pub board: BoardId,
    pub item: Id,
    /// The part to keep, as shares of the picture (0..1). Omit or `null` to keep all of it (or, with
    /// `ratio`, the largest centred part of that ratio).
    #[serde(default)]
    pub crop: Option<Crop>,
    /// A fixed ratio such as `{"width": 1, "height": 1}`: the crop is shrunk around its centre to it, and the
    /// crop tool keeps it. Omit or `null` for a free crop.
    #[serde(default)]
    pub ratio: Option<Ratio>,
    /// The file's pixel size `[width, height]`. Needed to apply `ratio` and to fit the card to the crop.
    /// fc-mcp reads it from the file when you leave it out.
    #[serde(default)]
    pub source_size: Option<[u32; 2]>,
}

/// Adjusts the brightness, contrast and saturation of an image or GIF card (inspector Adjust sliders).
/// Each value goes from -100 to 100; 0 is the original. A value you leave out stays as it is.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ImageAdjust {
    pub board: BoardId,
    pub item: Id,
    #[serde(default)]
    pub brightness: Option<i8>,
    #[serde(default)]
    pub contrast: Option<i8>,
    #[serde(default)]
    pub saturation: Option<i8>,
}

/// Puts another file in a media card, keeping its place, width, caption and adjustments (inspector
/// "Replace…"). The crop and the origin are cleared. An image or GIF card takes an image or GIF; a video card
/// takes a video.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ImageReplace {
    pub board: BoardId,
    pub item: Id,
    /// The new file, already in the project's assets folder.
    pub asset: AssetId,
    pub media: MediaKind,
    /// The new file's pixel size `[width, height]`; the card's height follows it when given.
    #[serde(default)]
    pub source_size: Option<[u32; 2]>,
    /// Where the new file came from (a web address). The old file's origin goes with it.
    #[serde(default)]
    pub origin: Option<crate::origin::Origin>,
}

/// Swaps an image card's picture for its cut-out: the same picture with its plain background made transparent (the
/// Image menu's "Remove background", `image_remove_background`). The card keeps its place, size, crop, adjustments,
/// credit and caption, and undo brings the original back. `asset` is the cut-out file, already in the project's
/// assets folder; it has the pixel size of the file it replaces, so the crop and the card's shape still fit. Only
/// an image has one picture to cut out: a GIF or a video is refused.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ImageRemoveBackground {
    pub board: BoardId,
    pub item: Id,
    /// The cut-out file, already in the project's assets folder.
    pub asset: AssetId,
}

/// Applies an image command. On error nothing is changed.
pub(crate) fn apply(doc: &mut Document, command: &ImageCommand) -> Result<Outcome, CommandError> {
    let item = media_item(doc, command.item())?;
    match command {
        ImageCommand::Crop(crop) => apply_crop(item, crop)?,
        ImageCommand::Adjust(adjust) => apply_adjust(item, adjust)?,
        ImageCommand::Replace(replace) => apply_replace(item, replace)?,
        ImageCommand::RemoveBackground(cut) => apply_remove_background(item, cut)?,
    }
    // A wall restacks its cards when one of them changes height.
    if item_is_in_wall(doc, command.item()) {
        wall::layout(doc);
    }
    Ok(Outcome::default())
}

fn media_item(doc: &mut Document, id: Id) -> Result<&mut Item, CommandError> {
    let Some(item) = doc.item_mut(id) else { return error(format!("item {id} does not exist on this board")) };
    if !matches!(item.kind, ItemKind::Media { .. }) {
        return Err(super::wrong_kind(id, "image, GIF or video", &item.kind));
    }
    Ok(item)
}

fn item_is_in_wall(doc: &Document, id: Id) -> bool {
    doc.item(id).is_some_and(|item| item.parent.is_some())
}

/// Changes the item's edits, and drops them when nothing is left.
fn edit(item: &mut Item, change: impl FnOnce(&mut ImageEdits)) {
    let mut edits = item.image.take().unwrap_or_default();
    change(&mut edits);
    item.image = if edits.is_empty() { None } else { Some(edits) };
}

fn apply_crop(item: &mut Item, crop: &ImageCrop) -> Result<(), CommandError> {
    if let Some(ratio) = &crop.ratio {
        ratio.check()?;
    }
    if let Some(area) = &crop.crop {
        area.check()?;
    }
    let mut area = crop.crop;
    if let (Some(ratio), Some(source_size)) = (crop.ratio, crop.source_size) {
        area = Some(area.unwrap_or(Crop::FULL).fit_ratio(source_size, ratio.value()));
    } else if crop.ratio.is_some() && area.is_none() {
        return error("a ratio without a crop needs `source_size` to find the centred crop");
    }
    let area = area.filter(|area| !area.is_full());
    edit(item, |edits| {
        edits.crop = area;
        edits.ratio = crop.ratio;
    });
    if let Some(source_size) = crop.source_size {
        fit_height(item, shown_aspect(source_size, area));
    }
    Ok(())
}

fn apply_adjust(item: &mut Item, adjust: &ImageAdjust) -> Result<(), CommandError> {
    if matches!(item.kind, ItemKind::Media { media: MediaKind::Video, .. }) {
        return error("adjustments work on images and GIFs, not videos");
    }
    let values = [adjust.brightness, adjust.contrast, adjust.saturation];
    if values.into_iter().flatten().any(|value| value.unsigned_abs() > ADJUST_LIMIT.unsigned_abs()) {
        return error(format!("adjustments go from -{ADJUST_LIMIT} to {ADJUST_LIMIT}"));
    }
    edit(item, |edits| {
        crate::patch::set(&mut edits.adjust.brightness, &adjust.brightness);
        crate::patch::set(&mut edits.adjust.contrast, &adjust.contrast);
        crate::patch::set(&mut edits.adjust.saturation, &adjust.saturation);
    });
    Ok(())
}

fn apply_remove_background(item: &mut Item, cut: &ImageRemoveBackground) -> Result<(), CommandError> {
    check_asset_id(&cut.asset)?;
    let ItemKind::Media { asset, media } = &mut item.kind else { return error("not a media card") };
    if *media != MediaKind::Image {
        return error("only an image has a picture to cut out; a GIF or a video doesn't");
    }
    *asset = cut.asset.clone();
    Ok(())
}

fn apply_replace(item: &mut Item, replace: &ImageReplace) -> Result<(), CommandError> {
    check_asset_id(&replace.asset)?;
    let ItemKind::Media { asset, media } = &mut item.kind else { return error("not a media card") };
    let is_video = |kind: MediaKind| kind == MediaKind::Video;
    if is_video(*media) != is_video(replace.media) {
        return error("an image or GIF card takes an image or GIF, and a video card a video");
    }
    *asset = replace.asset.clone();
    *media = replace.media;
    let is_new_video = is_video(replace.media);
    item.origin = match &replace.origin {
        Some(origin) => Some(origin.checked()?),
        None => None,
    };
    edit(item, |edits| {
        edits.crop = None;
        // Video frames come from ffmpeg as they are, so a video keeps no adjustments.
        if is_new_video {
            edits.adjust = Adjust::default();
        }
    });
    if let Some(source_size) = replace.source_size {
        fit_height(item, shown_aspect(source_size, None));
    }
    Ok(())
}

/// Keeps the card's width and gives it the height that shows `aspect` (plus the caption row).
fn fit_height(item: &mut Item, aspect: f32) {
    let width = item.transform.size.x;
    item.transform.size.y = card_height(width, aspect, !item.caption.is_empty());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{V2, v2};
    use crate::origin::Origin;

    fn image_doc() -> (Document, Id) {
        let mut doc = Document::default();
        let kind = ItemKind::Media { asset: "a.png".into(), media: MediaKind::Image };
        let id = doc.add_item(kind, V2::ZERO, v2(200.0, 100.0));
        (doc, id)
    }

    fn crop(item: Id, crop: Option<Crop>, ratio: Option<Ratio>, source_size: Option<[u32; 2]>) -> ImageCommand {
        ImageCommand::Crop(ImageCrop { board: 1, item, crop, ratio, source_size })
    }

    #[test]
    fn a_crop_is_stored_and_the_card_takes_its_shape() {
        let (mut doc, id) = image_doc();
        let left_half = Crop { x: 0.0, y: 0.0, width: 0.5, height: 1.0 };
        apply(&mut doc, &crop(id, Some(left_half), None, Some([400, 200]))).unwrap();
        let item = doc.item(id).unwrap();
        assert_eq!(item.image.as_ref().unwrap().crop, Some(left_half));
        assert_eq!(item.transform.size, v2(200.0, 200.0), "half of a 2:1 picture is square");
    }

    #[test]
    fn a_ratio_without_a_crop_takes_the_largest_centred_crop() {
        let (mut doc, id) = image_doc();
        let square = Ratio { width: 1, height: 1 };
        apply(&mut doc, &crop(id, None, Some(square), Some([400, 200]))).unwrap();
        let edits = doc.item(id).unwrap().image.clone().unwrap();
        assert_eq!(edits.crop, Some(Crop { x: 0.25, y: 0.0, width: 0.5, height: 1.0 }));
        assert_eq!(edits.ratio, Some(square));
        assert!(apply(&mut doc, &crop(id, None, Some(square), None)).is_err(), "needs the picture's size");
    }

    #[test]
    fn a_full_crop_clears_the_edits_and_a_crop_outside_the_picture_is_refused() {
        let (mut doc, id) = image_doc();
        apply(&mut doc, &crop(id, Some(Crop { x: 0.1, y: 0.1, width: 0.5, height: 0.5 }), None, None)).unwrap();
        apply(&mut doc, &crop(id, Some(Crop::FULL), None, None)).unwrap();
        assert_eq!(doc.item(id).unwrap().image, None);
        let outside = Crop { x: 0.6, y: 0.0, width: 0.5, height: 1.0 };
        assert!(apply(&mut doc, &crop(id, Some(outside), None, None)).is_err());
    }

    #[test]
    fn adjustments_change_only_the_given_values_and_stay_in_range() {
        let (mut doc, id) = image_doc();
        let adjust = |brightness, saturation| {
            ImageCommand::Adjust(ImageAdjust { board: 1, item: id, brightness, saturation, contrast: None })
        };
        apply(&mut doc, &adjust(Some(20), None)).unwrap();
        apply(&mut doc, &adjust(None, Some(-100))).unwrap();
        let expected = Adjust { brightness: 20, contrast: 0, saturation: -100 };
        assert_eq!(doc.item(id).unwrap().image.as_ref().unwrap().adjust, expected);
        assert!(apply(&mut doc, &adjust(Some(101), None)).is_err());
        assert!(apply(&mut doc, &adjust(Some(-128), None)).is_err());
    }

    #[test]
    fn replacing_keeps_the_width_and_caption_and_clears_the_crop() {
        let (mut doc, id) = image_doc();
        doc.item_mut(id).unwrap().caption = "Gate".into();
        apply(&mut doc, &crop(id, Some(Crop { x: 0.0, y: 0.0, width: 0.5, height: 0.5 }), None, None)).unwrap();
        let replace = ImageReplace {
            board: 1,
            item: id,
            asset: "b.gif".into(),
            media: MediaKind::Gif,
            source_size: Some([100, 100]),
            origin: None,
        };
        apply(&mut doc, &ImageCommand::Replace(replace)).unwrap();
        let item = doc.item(id).unwrap();
        assert_eq!(item.kind, ItemKind::Media { asset: "b.gif".into(), media: MediaKind::Gif });
        assert_eq!(item.caption, "Gate");
        assert_eq!(item.image, None);
        assert_eq!(item.transform.size, v2(200.0, 200.0 + CAPTION_HEIGHT));
    }

    #[test]
    fn replace_refuses_paths_and_a_video_in_an_image_card() {
        let (mut doc, id) = image_doc();
        let replace = |asset: &str, media| {
            let asset = asset.into();
            ImageCommand::Replace(ImageReplace { board: 1, item: id, asset, media, source_size: None, origin: None })
        };
        assert!(apply(&mut doc, &replace("../../etc/passwd", MediaKind::Image)).is_err());
        assert!(apply(&mut doc, &replace("/etc/passwd", MediaKind::Image)).is_err());
        assert!(apply(&mut doc, &replace("c.mp4", MediaKind::Video)).is_err());
    }

    #[test]
    fn replacing_the_file_takes_the_new_files_origin_and_drops_the_old_one() {
        let (mut doc, id) = image_doc();
        doc.item_mut(id).unwrap().origin = Some(Origin::of_url("https://old.example/a.png"));
        let replace = |origin| {
            let asset = "b.png".into();
            let media = MediaKind::Image;
            ImageCommand::Replace(ImageReplace { board: 1, item: id, asset, media, source_size: None, origin })
        };
        apply(&mut doc, &replace(None)).unwrap();
        assert_eq!(doc.item(id).unwrap().origin, None);
        apply(&mut doc, &replace(Some(Origin::of_url("https://new.example/b.png")))).unwrap();
        assert_eq!(doc.item(id).unwrap().origin.as_ref().map(|origin| origin.site.as_str()), Some("new.example"));
        let bad = Origin { url: "javascript:alert(1)".into(), ..Default::default() };
        assert!(apply(&mut doc, &replace(Some(bad))).is_err());
    }

    fn cut_out(item: Id, asset: &str) -> ImageCommand {
        ImageCommand::RemoveBackground(ImageRemoveBackground { board: 1, item, asset: asset.into() })
    }

    #[test]
    fn a_cut_out_swaps_the_file_and_keeps_everything_else_of_the_card() {
        let (mut doc, id) = image_doc();
        let left_half = Crop { x: 0.0, y: 0.0, width: 0.5, height: 1.0 };
        apply(&mut doc, &crop(id, Some(left_half), None, Some([400, 200]))).unwrap();
        let adjust = ImageAdjust { board: 1, item: id, brightness: Some(10), ..Default::default() };
        apply(&mut doc, &ImageCommand::Adjust(adjust)).unwrap();
        let item = doc.item_mut(id).unwrap();
        item.caption = "Gate".into();
        item.origin = Some(Origin::of_url("https://example.com/a.png"));
        let before = doc.item(id).unwrap().clone();

        apply(&mut doc, &cut_out(id, "c0ffee.png")).unwrap();
        let after = doc.item(id).unwrap();
        assert_eq!(after.kind, ItemKind::Media { asset: "c0ffee.png".into(), media: MediaKind::Image });
        let expected = Item { kind: after.kind.clone(), ..before };
        assert_eq!(after, &expected, "crop, adjustments, caption, credit, size and place stay");
    }

    #[test]
    fn a_cut_out_is_refused_for_a_path_a_gif_a_video_or_another_kind_and_changes_nothing() {
        let (mut doc, id) = image_doc();
        let before = doc.item(id).unwrap().clone();
        assert!(apply(&mut doc, &cut_out(id, "../../workspace.json")).is_err());
        assert!(apply(&mut doc, &cut_out(id, "/etc/passwd")).is_err());
        assert!(apply(&mut doc, &cut_out(999, "b.png")).is_err(), "no such item");
        let gif = ItemKind::Media { asset: "g.gif".into(), media: MediaKind::Gif };
        let video = ItemKind::Media { asset: "v.mp4".into(), media: MediaKind::Video };
        let note = ItemKind::Note { text: String::new() };
        for kind in [gif, video, note] {
            let refused = doc.add_item(kind, V2::ZERO, v2(10.0, 10.0));
            assert!(apply(&mut doc, &cut_out(refused, "b.png")).is_err());
        }
        assert_eq!(doc.item(id), Some(&before));
    }

    #[test]
    fn image_commands_refuse_other_kinds_and_videos_get_no_adjustments() {
        let mut doc = Document::default();
        let note = doc.add_item(ItemKind::Note { text: String::new() }, V2::ZERO, v2(10.0, 10.0));
        assert!(apply(&mut doc, &crop(note, None, None, None)).is_err());
        let video = ItemKind::Media { asset: "v.mp4".into(), media: MediaKind::Video };
        let video = doc.add_item(video, V2::ZERO, v2(160.0, 90.0));
        let adjust = ImageAdjust { board: 1, item: video, brightness: Some(10), ..Default::default() };
        assert!(apply(&mut doc, &ImageCommand::Adjust(adjust)).is_err());
    }

    #[test]
    fn edits_round_trip_through_json() {
        let edits = ImageEdits {
            crop: Some(Crop { x: 0.1, y: 0.2, width: 0.3, height: 0.4 }),
            ratio: Some(Ratio { width: 4, height: 5 }),
            adjust: Adjust { brightness: 5, contrast: -5, saturation: 0 },
        };
        let json = serde_json::to_string(&edits).unwrap();
        assert_eq!(serde_json::from_str::<ImageEdits>(&json).unwrap(), edits);
        assert_eq!(serde_json::to_string(&ImageEdits::default()).unwrap(), "{}");
    }
}

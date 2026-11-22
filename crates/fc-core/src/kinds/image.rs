//! Image edits (DR5.5): the crop, its fixed ratio, colour adjustments and where the picture came
//! from (upload, a web address, an image bank with its credit, or a frame of a video).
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

use super::{error, is_web_url, kind_command};
use crate::assets::{AssetId, MediaKind};
use crate::command::{CommandError, Outcome};
use crate::model::{Document, Id, Item, ItemKind};
use crate::wall;
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Height of the caption row under a media card's picture (world units, v3: 12 px text in a 32 px row).
/// The card draws it, and the card's height counts it.
pub const CAPTION_HEIGHT: f32 = 32.0;
/// Adjustments go from `-ADJUST_LIMIT` to `ADJUST_LIMIT`; 0 leaves the picture as it is.
pub const ADJUST_LIMIT: i8 = 100;
/// The smallest crop side, as a share of the picture's side. Smaller crops are refused.
pub const MIN_CROP_SIDE: f32 = 0.01;
/// Float slack when checking that a crop stays inside the picture.
const CROP_SLACK: f32 = 1e-4;
/// Longest text an origin field may hold (a URL, an author's name).
const MAX_ORIGIN_TEXT: usize = 2048;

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
    /// Where the picture came from. `None` = uploaded (dropped, pasted or picked).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<ImageOrigin>,
}

impl ImageEdits {
    pub fn is_empty(&self) -> bool {
        self.crop.is_none() && self.ratio.is_none() && self.adjust.is_neutral() && self.origin.is_none()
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

/// Where a picture came from (DR5.5, DR5.5.9).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "source", rename_all = "snake_case")]
pub enum ImageOrigin {
    /// Downloaded from a web address.
    Url { url: String },
    /// From an image bank such as Pexels or Unsplash, with the credit it asks for.
    ImageBank {
        /// The bank's name, such as "Pexels".
        provider: String,
        /// The photographer or artist.
        #[serde(default)]
        author: String,
        /// The author's page on the bank.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        author_url: Option<String>,
        /// The picture's page on the bank.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        page_url: Option<String>,
    },
    /// A still taken from a video card.
    VideoFrame {
        /// The video's asset.
        video: AssetId,
        /// Where in the video, in milliseconds from the start.
        time_ms: u64,
    },
}

impl ImageOrigin {
    /// The credit line shown with the picture ("Photo by Ana on Pexels", "From example.com").
    pub fn attribution(&self) -> String {
        match self {
            ImageOrigin::Url { url } => format!("From {}", host(url)),
            ImageOrigin::ImageBank { provider, author, .. } if author.trim().is_empty() => format!("From {provider}"),
            ImageOrigin::ImageBank { provider, author, .. } => format!("Photo by {author} on {provider}"),
            ImageOrigin::VideoFrame { time_ms, .. } => {
                let seconds = time_ms / 1000;
                format!("Frame at {}:{:02} of a video", seconds / 60, seconds % 60)
            }
        }
    }

    /// The web page the credit links to, if any.
    pub fn link(&self) -> Option<&str> {
        match self {
            ImageOrigin::Url { url } => Some(url),
            ImageOrigin::ImageBank { page_url, author_url, .. } => page_url.as_deref().or(author_url.as_deref()),
            ImageOrigin::VideoFrame { .. } => None,
        }
    }

    fn check(&self) -> Result<(), CommandError> {
        let check_url = |url: &str| {
            if url.len() > MAX_ORIGIN_TEXT || !is_web_url(url) {
                return error(format!("`{url}` is not an http or https address"));
            }
            Ok(())
        };
        match self {
            ImageOrigin::Url { url } => check_url(url),
            ImageOrigin::ImageBank { provider, author, author_url, page_url } => {
                if provider.trim().is_empty() {
                    return error("an image bank origin needs the bank's name (`provider`)");
                }
                if provider.len() > MAX_ORIGIN_TEXT || author.len() > MAX_ORIGIN_TEXT {
                    return error("the provider and author are too long");
                }
                for url in [author_url, page_url].into_iter().flatten() {
                    check_url(url)?;
                }
                Ok(())
            }
            ImageOrigin::VideoFrame { video, .. } => check_asset_id(video),
        }
    }
}

/// The host part of a web address, for credit lines.
fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    host.strip_prefix("www.").unwrap_or(host)
}

/// Refuses asset ids that could point outside `assets/`: an asset id is a file name made by the import
/// (`<hash>.<ext>`), so it has no path separators and no leading dot.
pub fn check_asset_id(asset: &str) -> Result<(), CommandError> {
    let is_file_name = !asset.is_empty()
        && !asset.starts_with('.')
        && asset.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-');
    if !is_file_name {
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
        OriginSet(ImageOriginSet),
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
}

/// Sets where a picture came from and its credit (DR5.5.9), shown as "Photo by … on …" in the large viewer
/// and the inspector. `null` marks it as uploaded.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ImageOriginSet {
    pub board: BoardId,
    pub item: Id,
    pub origin: Option<ImageOrigin>,
}

/// Applies an image command. On error nothing is changed.
pub(crate) fn apply(doc: &mut Document, command: &ImageCommand) -> Result<Outcome, CommandError> {
    let item = media_item(doc, command.item())?;
    match command {
        ImageCommand::Crop(crop) => apply_crop(item, crop)?,
        ImageCommand::Adjust(adjust) => apply_adjust(item, adjust)?,
        ImageCommand::Replace(replace) => apply_replace(item, replace)?,
        ImageCommand::OriginSet(set) => {
            if let Some(origin) = &set.origin {
                origin.check()?;
            }
            edit(item, |edits| edits.origin = set.origin.clone());
        }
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
    edit(item, |edits| {
        edits.crop = None;
        edits.origin = None;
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
            ImageCommand::Replace(ImageReplace { board: 1, item: id, asset: asset.into(), media, source_size: None })
        };
        assert!(apply(&mut doc, &replace("../../etc/passwd", MediaKind::Image)).is_err());
        assert!(apply(&mut doc, &replace("/etc/passwd", MediaKind::Image)).is_err());
        assert!(apply(&mut doc, &replace("c.mp4", MediaKind::Video)).is_err());
    }

    #[test]
    fn an_origin_gives_a_credit_line_and_checks_its_addresses() {
        let (mut doc, id) = image_doc();
        let origin = ImageOrigin::ImageBank {
            provider: "Pexels".into(),
            author: "Ana Ruiz".into(),
            author_url: None,
            page_url: Some("https://www.pexels.com/photo/1".into()),
        };
        let set = |origin| ImageCommand::OriginSet(ImageOriginSet { board: 1, item: id, origin });
        apply(&mut doc, &set(Some(origin.clone()))).unwrap();
        assert_eq!(origin.attribution(), "Photo by Ana Ruiz on Pexels");
        assert_eq!(origin.link(), Some("https://www.pexels.com/photo/1"));
        let web = ImageOrigin::Url { url: "https://www.example.com/a.png".into() };
        assert_eq!(web.attribution(), "From example.com");
        let frame = ImageOrigin::VideoFrame { video: "v.mp4".into(), time_ms: 75_400 };
        assert_eq!(frame.attribution(), "Frame at 1:15 of a video");
        let bad = ImageOrigin::Url { url: "javascript:alert(1)".into() };
        assert!(apply(&mut doc, &set(Some(bad))).is_err());
        apply(&mut doc, &set(None)).unwrap();
        assert_eq!(doc.item(id).unwrap().image, None);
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
            origin: Some(ImageOrigin::Url { url: "https://example.com/a.png".into() }),
        };
        let json = serde_json::to_string(&edits).unwrap();
        assert!(json.contains(r#""source":"url""#), "{json}");
        assert_eq!(serde_json::from_str::<ImageEdits>(&json).unwrap(), edits);
        assert_eq!(serde_json::to_string(&ImageEdits::default()).unwrap(), "{}");
    }
}

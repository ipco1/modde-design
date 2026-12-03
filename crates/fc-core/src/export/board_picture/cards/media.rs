//! Cards that show a picture or a link: images, GIFs, videos, links and web videos, and maps.

use super::{BADGE_INSET, badge, line, paragraph, placeholder, plate, play_disc};
use crate::assets::{AssetId, MediaKind};
use crate::export::board_picture::look::{
    BODY, BODY_LINE, CARD_RADIUS, DARK, GAP, INK, INK_MUTED, MAP_GROUND, PADDING, SMALL, SMALL_LINE, WHITE,
};
use crate::export::board_picture::svg::{Area, Font, Look, Svg};
use crate::export::board_picture::text::{MEDIUM, REGULAR, SEMIBOLD};
use crate::export::board_picture::{Context, PictureKey, PictureKind, PictureRequest};
use crate::kinds::image::CAPTION_HEIGHT;
use crate::kinds::{Bookmark, Crop, Place};
use crate::math::{V2, v2};
use crate::model::{Item, ItemKind, Rgba};

/// A crop keeps at least this share of the picture's sides, or it is not drawn as one.
const MIN_CROP_SHARE: f32 = 0.01;
/// Share of a link's height its preview picture takes when the card says no ratio.
const PREVIEW_SHARE: f32 = 0.55;
/// Most of a link card its preview may cover, so the words always have room.
const PREVIEW_MAX_SHARE: f32 = 0.75;
/// Share of a map card its picture takes.
const MAP_VIEW_SHARE: f32 = 0.62;
/// A pin's head radius on a map card (world units), and how many radii the head sits above the pin's tip.
const PIN_RADIUS: f32 = 9.0;
const PIN_HEAD_HEIGHT: f32 = 1.5;
// ponytail: the pin's red is my pick; the app draws a Phosphor map pin.
const PIN_COLOR: Rgba = Rgba::rgb(0xE5, 0x48, 0x4D);

/// The small pictures a card needs, each with the size the whole picture would be on the board at the card's pixel
/// density (a cropped image needs a bigger picture than its card).
pub(crate) fn pictures_of(item: &Item) -> Vec<PictureRequest> {
    let card = item.transform.size * item.transform.scale;
    let still = |asset: &AssetId, size: V2| PictureRequest {
        key: PictureKey {
            asset: asset.clone(),
            kind: PictureKind::Still,
        },
        size,
    };
    match &item.kind {
        ItemKind::Media {
            asset,
            media: MediaKind::Video,
        } => {
            let key = PictureKey {
                asset: asset.clone(),
                kind: PictureKind::VideoPoster,
            };
            vec![PictureRequest { key, size: card }]
        }
        ItemKind::Media {
            asset,
            media: MediaKind::Image | MediaKind::Gif,
        } => vec![still(asset, whole_size(item, card))],
        ItemKind::ImageStack(stack) => stack
            .images
            .first()
            .map(|image| still(&image.asset, card))
            .into_iter()
            .collect(),
        ItemKind::Bookmark(bookmark) if bookmark.shows_image => {
            bookmark.image.iter().map(|asset| still(asset, card)).collect()
        }
        ItemKind::Page(page) => page.cover.iter().map(|asset| still(asset, card)).collect(),
        ItemKind::Map(place) => place.view.iter().map(|asset| still(asset, card)).collect(),
        ItemKind::Audio(audio) => audio.cover.iter().map(|asset| still(asset, card)).collect(),
        _ => Vec::new(),
    }
}

/// How big the whole file's picture is when `card` shows only the card's crop of it.
fn whole_size(item: &Item, card: V2) -> V2 {
    match crop_of(item) {
        Some((_, _, width, height)) => v2(card.x / width, card.y / height),
        None => card,
    }
}

/// The part of the picture the card shows (x, y, width, height as shares), when it isn't all of it.
fn crop_of(item: &Item) -> Option<(f32, f32, f32, f32)> {
    let crop = item.image.as_ref()?.crop?;
    let values = [crop.x, crop.y, crop.width, crop.height];
    let is_usable =
        values.iter().all(|value| value.is_finite()) && crop.width > MIN_CROP_SHARE && crop.height > MIN_CROP_SHARE;
    (is_usable && crop != Crop::FULL).then_some((crop.x, crop.y, crop.width, crop.height))
}

/// An image, GIF (its first frame) or video (its poster frame), with its caption row and a badge for what it is.
pub(super) fn media(context: &Context<'_>, svg: &mut Svg, item: &Item, file: (&AssetId, MediaKind), area: Area) {
    let (asset, kind) = file;
    let caption_height = if item.caption.is_empty() {
        0.0
    } else {
        CAPTION_HEIGHT.min(area.h * 0.5)
    };
    let picture = Area::new(0.0, 0.0, area.w, area.h - caption_height);
    if caption_height > 0.0 {
        plate(svg, area, WHITE);
    }
    let wanted = if kind == MediaKind::Video {
        PictureKind::VideoPoster
    } else {
        PictureKind::Still
    };
    match (context.picture(asset, wanted), crop_of(item)) {
        (Some(uri), Some(crop)) => svg.cropped_picture(picture, CARD_RADIUS, uri, crop),
        (Some(uri), None) => svg.picture(picture, CARD_RADIUS, uri),
        (None, _) if kind == MediaKind::Video => svg.rect(picture, CARD_RADIUS, Look::fill(DARK)),
        (None, _) => placeholder(context, svg, picture, CARD_RADIUS, "Image not available"),
    }
    match kind {
        MediaKind::Gif => {
            badge(svg, (BADGE_INSET, BADGE_INSET), "GIF");
        }
        MediaKind::Video => play_disc(svg, picture),
        MediaKind::Image => {}
    }
    if caption_height > 0.0 {
        let top = picture.bottom() + (caption_height - SMALL_LINE) * 0.5;
        line(
            context,
            svg,
            (PADDING, top),
            area.w - PADDING * 2.0,
            &item.caption,
            &Font::new(SMALL, MEDIUM, INK),
        );
    }
}

/// A link: its preview picture, title, description and site. A web video shows its cover with a play disc and the
/// service's name.
pub(super) fn bookmark(context: &Context<'_>, svg: &mut Svg, item: &Item, bookmark: &Bookmark, area: Area) {
    let fill = if item.style.fill.0[3] == 0 {
        WHITE
    } else {
        item.style.fill
    };
    plate(svg, area, fill);
    let has_slot = bookmark.shows_image && (bookmark.image.is_some() || bookmark.embed.is_some());
    let mut top = 0.0;
    if has_slot {
        let slot = Area::new(0.0, 0.0, area.w, preview_height(bookmark, area));
        let uri = bookmark
            .image
            .as_ref()
            .and_then(|asset| context.picture(asset, PictureKind::Still));
        match (uri, &bookmark.embed) {
            (Some(uri), _) => svg.picture(slot, CARD_RADIUS, uri),
            (None, Some(_)) => svg.rect(slot, CARD_RADIUS, Look::fill(DARK)),
            (None, None) => placeholder(context, svg, slot, CARD_RADIUS, "Preview not available"),
        }
        if let Some(embed) = &bookmark.embed {
            play_disc(svg, slot);
            badge(svg, (BADGE_INSET, BADGE_INSET), embed.provider_name());
        }
        top = slot.h;
    }
    if !bookmark.shows_text {
        return;
    }
    let inner = Area::new(
        PADDING,
        top + PADDING,
        area.w - PADDING * 2.0,
        area.h - top - PADDING * 2.0,
    );
    let title = if bookmark.title.trim().is_empty() {
        bookmark.url.as_str()
    } else {
        bookmark.title.as_str()
    };
    let title_area = Area::new(inner.x, inner.y, inner.w, (BODY_LINE * 2.0).min(inner.h));
    let mut next = paragraph(
        context,
        svg,
        title_area,
        title,
        &Font::new(BODY, SEMIBOLD, INK),
        BODY_LINE,
    );
    let site = if bookmark.domain.is_empty() {
        host_of(&bookmark.url)
    } else {
        bookmark.domain.clone()
    };
    let site_top = inner.bottom() - SMALL_LINE;
    if !bookmark.description.trim().is_empty() && site_top - next >= SMALL_LINE * 2.0 {
        let room = Area::new(
            inner.x,
            next + GAP * 0.25,
            inner.w,
            (site_top - next - GAP * 0.5).min(SMALL_LINE * 2.0),
        );
        next = paragraph(
            context,
            svg,
            room,
            &bookmark.description,
            &Font::new(SMALL, REGULAR, INK_MUTED),
            SMALL_LINE,
        );
    }
    if site_top >= next {
        line(
            context,
            svg,
            (inner.x, site_top),
            inner.w,
            &site,
            &Font::new(SMALL, REGULAR, INK_MUTED),
        );
    }
}

/// How tall a link's preview is: the card's own ratio, else a share of the card, and never most of it.
fn preview_height(bookmark: &Bookmark, area: Area) -> f32 {
    if !bookmark.shows_text {
        return area.h;
    }
    let by_ratio = bookmark
        .aspect_ratio
        .filter(|ratio| ratio.is_finite() && *ratio > 0.1)
        .map(|ratio| area.w / ratio);
    by_ratio
        .unwrap_or(area.h * PREVIEW_SHARE)
        .clamp(0.0, area.h * PREVIEW_MAX_SHARE)
}

/// The host of a web address, for a link that never got its site name: what is between `://` and the next `/`.
pub(super) fn host_of(url: &str) -> String {
    let after_scheme = url.split_once("://").map_or(url, |(_, rest)| rest);
    let host = after_scheme.split(['/', '?', '#']).next().unwrap_or_default();
    host.strip_prefix("www.").unwrap_or(host).to_owned()
}

/// A place: the map's picture (or a flat map ground) with a pin, its name and its address.
pub(super) fn map(context: &Context<'_>, svg: &mut Svg, place: &Place, area: Area) {
    plate(svg, area, WHITE);
    let slot = Area::new(0.0, 0.0, area.w, area.h * MAP_VIEW_SHARE);
    match place
        .view
        .as_ref()
        .and_then(|asset| context.picture(asset, PictureKind::Still))
    {
        Some(uri) => svg.picture(slot, CARD_RADIUS, uri),
        None => svg.rect(slot, CARD_RADIUS, Look::fill(MAP_GROUND)),
    }
    draw_pin(svg, slot.center());
    let words = Area::new(
        PADDING,
        slot.bottom() + GAP,
        area.w - PADDING * 2.0,
        area.bottom() - slot.bottom() - GAP,
    );
    let name = if place.name.trim().is_empty() {
        "Place"
    } else {
        place.name.as_str()
    };
    line(
        context,
        svg,
        (words.x, words.y),
        words.w,
        name,
        &Font::new(BODY, SEMIBOLD, INK),
    );
    let address = if place.address.is_empty() {
        host_of(&place.url)
    } else {
        place.address.clone()
    };
    if words.h >= BODY_LINE + SMALL_LINE {
        line(
            context,
            svg,
            (words.x, words.y + BODY_LINE),
            words.w,
            &address,
            &Font::new(SMALL, REGULAR, INK_MUTED),
        );
    }
}

/// A map pin whose tip is at `tip`: a round head with a white dot, and a point under it.
fn draw_pin(svg: &mut Svg, tip: V2) {
    let head = v2(tip.x, tip.y - PIN_RADIUS * PIN_HEAD_HEIGHT);
    let point = [
        v2(head.x - PIN_RADIUS * 0.8, head.y + PIN_RADIUS * 0.55),
        v2(head.x + PIN_RADIUS * 0.8, head.y + PIN_RADIUS * 0.55),
        tip,
    ];
    svg.polyline(&point, true, Look::fill(PIN_COLOR));
    svg.ellipse(
        Area::new(
            head.x - PIN_RADIUS,
            head.y - PIN_RADIUS,
            PIN_RADIUS * 2.0,
            PIN_RADIUS * 2.0,
        ),
        Look::fill(PIN_COLOR),
    );
    let dot = PIN_RADIUS * 0.4;
    svg.ellipse(
        Area::new(head.x - dot, head.y - dot, dot * 2.0, dot * 2.0),
        Look::fill(WHITE),
    );
}

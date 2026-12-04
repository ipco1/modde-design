//! Media card: an image, GIF or video from the project's assets, with an optional caption row.
//!
//! The card asks the media cache for a frame near the size it covers on screen, plays a video only while it is
//! hovered or selected (the cache also enforces its own playback budget), and shows a skeleton while loading. The
//! picture fades in over that skeleton when it lands, and a file that can't be shown says why in a tooltip while the
//! card is hovered. The first time a file's size is known, the card's height is matched to the file's aspect ratio.
//!
//! Image edits (DR5.5, `Item::image`) are drawn here: the crop picks the part of the texture the card shows, and
//! adjusted images ask the cache for their own adjusted pixels (`still::cache_key`). Double-clicking the picture
//! opens the large viewer; double-clicking the caption edits it in place.

use super::{Card, CardPaint, CardView, DoubleClick, PartEdit, update};
use crate::canvas::paint::{
    Anchor, CARD_RADIUS, Fonts, Geo, Line, card, card_surface, corner_radius, cover_uv, on_scrim, radius, radius_top,
    scrim, skeleton,
};
use crate::canvas::{Field, Part};
use crate::icons::Icon;
use crate::media::{MediaCache, MediaFrame, still};
use crate::theme;
use eframe::egui::{self, Color32, CornerRadius, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2, epaint, pos2, vec2};
use fc_core::kinds::image::{CAPTION_HEIGHT, card_height, shown_aspect};
use fc_core::kinds::{Crop, ImageEdits};
use fc_core::{AssetId, BoardId, Command, Item, ItemKind, MediaKind, V2, command, v2};
use std::borrow::Cow;
use crate::i18n::tr;

/// Context menu and toolbar More entry: the image bank window (DR15.4), adding at the clicked point.
pub const ADD: &[super::AddEntry] =
    &[super::AddEntry { label: "Image bank…", icon: Icon::Image, add: crate::web::image_bank::open }];

/// Caption text size (v3: 12 px text in the caption row).
const CAPTION_FONT: f32 = 12.0;
/// Caption text inset from the card's left and right edges (world units).
const CAPTION_INSET: f32 = 12.0;
/// Badges and the play disc are hidden below this camera × item scale.
const MIN_OVERLAY_SCALE: f32 = 0.35;
/// Play disc of an idle video (world units).
const PLAY_DISC: f32 = 40.0;
const PLAY_ICON: f32 = 20.0;
/// Failure state (E-03): icon size, and the smallest image height that also shows a message (world units).
const FAILED_ICON: f32 = 24.0;
const FAILED_MESSAGE_MIN_HEIGHT: f32 = 64.0;
/// Badge in the image's top-left corner (world units).
const BADGE_INSET: f32 = 8.0;
const BADGE_HEIGHT: f32 = 20.0;
const BADGE_PAD: f32 = 6.0;
const BADGE_FONT: f32 = 11.0;
const BADGE_MAX_WIDTH: f32 = 80.0;
const BADGE_ICON: f32 = 12.0;

/// The caption of a media card, as a part edited in place (`Field::Part`).
pub const CAPTION_PART: Part = Part { id: 0, aspect: 0 };

pub struct MediaCard;

impl Card for MediaCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        let ItemKind::Media { asset, media } = &view.item.kind else { return None };
        let item = view.item;
        let geo = view.geo;
        let is_hovered = paint.hovered == Some(item.id);
        let wants_play = *media == MediaKind::Video && (is_hovered || paint.selection.contains(&item.id));
        let picture = Picture { asset, media: *media, edits: item.image.as_ref() };
        let is_editing_caption = view.editing == Some(Field::Part(CAPTION_PART));
        let caption_h = caption_height(&item.caption, is_editing_caption, geo.size.y);
        let area = vec2(geo.size.x, (geo.size.y - caption_h).max(1.0));
        // Design gives an image corners of its own; a captioned card keeps the card's.
        let own_corners = item.corners.filter(|_| caption_h <= 0.0);
        let corners = match own_corners {
            Some(radii) => corner_radius(radii, view.transform.size, geo.scale),
            None if caption_h > 0.0 => radius_top(CARD_RADIUS * geo.scale),
            None => radius(CARD_RADIUS * geo.scale),
        };

        if own_corners.is_none() {
            card(paint.painter, geo, view.fill());
        }
        let place = PictureBox { min: Vec2::ZERO, size: area, corners };
        let playback = Playback { wants_play, is_hovered };
        let is_drawn = paint_picture(paint, geo, &picture, place, playback).is_some();
        if is_drawn && geo.scale >= MIN_OVERLAY_SCALE {
            let is_playing = wants_play && paint.media.is_playing(asset);
            paint_kind_marker(paint.painter, geo, paint.fonts, *media, is_playing, area);
            // The length shows once the player has read it, which only happens for the few videos that play.
            if let Some(duration_ms) = paint.media.video_duration_ms(asset).filter(|_| *media == MediaKind::Video) {
                paint_duration(paint.painter, geo, paint.fonts, &super::clock(duration_ms), area);
            }
        }
        if caption_h > 0.0 && !is_editing_caption && geo.shows_text(CAPTION_FONT) {
            let line = Line { text: &item.caption, font: theme::medium(CAPTION_FONT), color: theme::text_primary() };
            let at = vec2(CAPTION_INSET, area.y + caption_h * 0.5);
            geo.content_line_mid(paint.painter, line, at, geo.size.x - CAPTION_INSET * 2.0, Anchor::Start);
        }
        aspect_fit(paint, item, &picture)
    }

    fn outline_radius(&self) -> f32 {
        CARD_RADIUS
    }

    fn keeps_aspect(&self) -> bool {
        true
    }

    fn double_click(&self, item: &Item, local: V2, size: V2) -> DoubleClick {
        let caption_h = caption_height(&item.caption, false, size.y);
        if caption_h > 0.0 && local.y >= size.y - caption_h {
            return DoubleClick::Edit(Field::Part(CAPTION_PART));
        }
        DoubleClick::OpenViewer
    }

    fn edit_part(&self, ui: &mut egui::Ui, edit: PartEdit<'_>) -> Option<egui::Response> {
        if edit.part != CAPTION_PART {
            return None;
        }
        if !edit.is_loaded {
            *edit.buffer = edit.item.caption.clone();
        }
        let size = edit.item.transform.size;
        let caption_h = CAPTION_HEIGHT.min(size.y * 0.5) * edit.scale;
        let inset = CAPTION_INSET * edit.scale;
        let row = Rect::from_min_max(
            pos2(edit.card.left() + inset, edit.card.bottom() - caption_h),
            pos2(edit.card.right() - inset, edit.card.bottom()),
        );
        let text_edit = egui::TextEdit::singleline(edit.buffer)
            .id_salt(("caption_edit", edit.item.id))
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .align(egui::Align2::LEFT_CENTER)
            .font(egui::FontId::proportional(CAPTION_FONT * edit.scale))
            .text_color(theme::text_primary())
            .hint_text(tr("Add a caption"))
            .desired_width(row.width());
        let response = ui.put(row, text_edit);
        if response.changed() {
            edit.commands.extend(caption_commands(edit.board, edit.item, edit.buffer.clone()));
        }
        Some(response)
    }

    fn inspector(&self, ui: &mut egui::Ui, item: &Item, board: BoardId, edits: &mut Vec<Command>) {
        super::media_panel::show(ui, item, board, edits);
    }
}

/// The commands that set a media card's caption. Adding the first character or removing the last one also
/// grows or shrinks the card by the caption row, so the picture keeps its shape.
pub fn caption_commands(board: BoardId, item: &Item, caption: String) -> Vec<Command> {
    let had_caption = !item.caption.is_empty();
    let has_caption = !caption.is_empty();
    let mut commands = vec![Command::ItemUpdate(command::ItemUpdate {
        caption: Some(caption),
        ..update(board, item.id)
    })];
    if had_caption != has_caption {
        let size = item.transform.size;
        let change = if has_caption { CAPTION_HEIGHT } else { -CAPTION_HEIGHT };
        let new_size = v2(size.x, (size.y + change).max(CAPTION_HEIGHT));
        let resize = command::ItemTransform { board, item: item.id, size: Some(new_size), ..Default::default() };
        commands.push(Command::ItemTransform(resize));
    }
    commands
}

/// The caption row's height on a card `card_height` tall: none without a caption (unless it is being written).
fn caption_height(caption: &str, is_editing: bool, card_height: f32) -> f32 {
    if caption.is_empty() && !is_editing { 0.0 } else { CAPTION_HEIGHT.min(card_height * 0.5) }
}

/// The card's size once the file's natural size is known, the first time only (width stays, the height takes the
/// shape of what the card shows, plus the caption row). `None` when nothing changes. Crops and replaced files set
/// the height themselves, in their command (`kinds/image.rs`).
fn aspect_fit(paint: &mut CardPaint<'_>, item: &Item, picture: &Picture<'_>) -> Option<V2> {
    let key = (paint.board, item.id);
    if paint.sized_media.contains(&key) {
        return None;
    }
    let natural = paint.media.natural_size(&picture.cache_key(), picture.media);
    let natural = natural.filter(|natural| natural.x > 0.0 && natural.y > 0.0)?;
    paint.sized_media.insert(key);
    let size = item.transform.size;
    let aspect = shown_aspect([natural.x as u32, natural.y as u32], picture.crop());
    let height = card_height(size.x, aspect, !item.caption.is_empty());
    if (height - size.y).abs() > 1.0 { Some(v2(size.x, height)) } else { None }
}

/// One picture to draw: a file and what was done to it.
pub struct Picture<'a> {
    pub asset: &'a AssetId,
    pub media: MediaKind,
    pub edits: Option<&'a ImageEdits>,
}

impl Picture<'_> {
    pub fn crop(&self) -> Option<Crop> {
        self.edits.and_then(|edits| edits.crop)
    }

    /// The media cache entry: the asset, or its adjusted pixels. Videos are never adjusted. Borrowed when nothing
    /// is adjusted, so the cards on screen don't allocate a key every frame.
    pub fn cache_key(&self) -> Cow<'_, str> {
        let adjust = self.edits.map(|edits| edits.adjust).unwrap_or_default();
        if self.media == MediaKind::Video || adjust.is_neutral() {
            return Cow::Borrowed(self.asset.as_str());
        }
        Cow::Owned(still::cache_key(self.asset, adjust))
    }

    /// How much of the picture shows while it fades in over its skeleton (0 as it lands, 1 once it is all there).
    /// Always 1 under reduced motion, and for a picture whose card never drew the skeleton.
    pub fn reveal(&self, media: &MediaCache, ctx: &egui::Context) -> f32 {
        if theme::prefers_reduced_motion(ctx) {
            return 1.0;
        }
        media.reveal(&self.cache_key(), ctx.input(|input| input.time))
    }

    /// The current frame, decoded near `display_px` (the longest side it covers on screen, physical pixels).
    pub fn frame(
        &self,
        media: &mut MediaCache,
        ctx: &egui::Context,
        playback: Playback,
        display_px: f32,
    ) -> MediaFrame {
        let key = self.cache_key();
        media.frame_sized(ctx, &key, self.media, playback.wants_play, playback.is_hovered, display_px)
    }
}

/// Whether a video should play this frame. A hovered video always plays; the others asking to play share the
/// media cache's playback budget (`MAX_PLAYING`), so selecting every video doesn't play them all.
#[derive(Clone, Copy, Default)]
pub struct Playback {
    pub wants_play: bool,
    pub is_hovered: bool,
}

/// Where a picture goes inside a card: a local box (world units from the card's top-left) and its corners.
#[derive(Clone, Copy)]
pub struct PictureBox {
    pub min: Vec2,
    pub size: Vec2,
    pub corners: CornerRadius,
}

/// Paints a picture (cropped, adjusted, covering its box) or its skeleton or failure state. Returns the frame's
/// natural size when it was drawn.
pub fn paint_picture(
    paint: &mut CardPaint<'_>,
    geo: &Geo,
    picture: &Picture<'_>,
    place: PictureBox,
    playback: Playback,
) -> Option<Vec2> {
    let painter = paint.painter;
    // Decode near the size the card covers on screen (physical pixels), more when only a crop of it shows.
    let crop = picture.crop().unwrap_or(Crop::FULL);
    let crop_share = crop.width.min(crop.height).max(fc_core::kinds::image::MIN_CROP_SIDE);
    let display_px = place.size.max_elem() * geo.scale * painter.ctx().pixels_per_point() / crop_share;
    let frame = picture.frame(paint.media, painter.ctx(), playback, display_px);
    paint.is_loading |= matches!(frame, MediaFrame::Loading);
    match frame {
        MediaFrame::Ready { texture, size } => {
            let reveal = picture.reveal(paint.media, painter.ctx());
            if reveal < 1.0 {
                // The skeleton stays under the picture while it fades in.
                geo.fill(painter, place.min, place.size, place.corners, skeleton());
                painter.ctx().request_repaint();
            }
            let tint = Color32::WHITE.gamma_multiply(geo.opacity * reveal);
            let uv = crop_uv(size, crop, place.size);
            let shape = epaint::RectShape::filled(geo.sub(place.min, place.size), place.corners, tint)
                .with_texture(texture, uv)
                .with_angle(geo.rotation);
            painter.add(shape);
            Some(size)
        }
        MediaFrame::Loading => {
            geo.fill(painter, place.min, place.size, place.corners, skeleton());
            None
        }
        MediaFrame::Failed(reason) => {
            paint_failed(painter, geo, paint.fonts, picture.media, place);
            if playback.is_hovered {
                let text = failure_tooltip(picture.media, &reason);
                let id = egui::Id::unique(("fc-media-failure", picture.asset.as_str()));
                crate::widgets::tooltip_at_pointer(painter.ctx(), painter.layer_id(), id, &text);
            }
            None
        }
    }
}

/// UV rect of the part of a texture that covers `area`: the crop first, then `object-fit: cover` inside it.
pub fn crop_uv(natural: Vec2, crop: Crop, area: Vec2) -> Rect {
    let cropped = vec2(natural.x * crop.width, natural.y * crop.height);
    let inner = cover_uv(cropped, area);
    let origin = pos2(crop.x, crop.y);
    let scale = vec2(crop.width, crop.height);
    let map = |point: Pos2| origin + point.to_vec2() * scale;
    Rect::from_min_max(map(inner.min), map(inner.max))
}

/// The GIF badge, the playing badge, or the play disc of an idle video.
fn paint_kind_marker(
    painter: &Painter,
    geo: &Geo,
    fonts: &Fonts,
    kind: MediaKind,
    is_playing: bool,
    image: Vec2,
) {
    match (kind, is_playing) {
        (MediaKind::Gif, _) => badge(painter, geo, fonts, Badge::Gif),
        (MediaKind::Video, true) => badge(painter, geo, fonts, Badge::Playing),
        (MediaKind::Video, false) => {
            // Idle video: a play disc in the middle (it plays on hover or selection).
            let center = image * 0.5;
            let disc = Vec2::splat(PLAY_DISC);
            geo.fill(painter, center - disc * 0.5, disc, radius(PLAY_DISC * 0.5 * geo.scale), scrim());
            geo.icon(painter, Icon::Play, center, PLAY_ICON, on_scrim());
        }
        (MediaKind::Image, _) => {}
    }
}

/// E-03: a picture that can't be shown keeps its place on the board with a danger edge, a warning icon and why.
fn paint_failed(painter: &Painter, geo: &Geo, fonts: &Fonts, kind: MediaKind, place: PictureBox) {
    let edge = Stroke::new(1.0, theme::danger().gamma_multiply(geo.opacity));
    let area = epaint::RectShape::new(
        geo.sub(place.min, place.size),
        place.corners,
        card_surface(),
        edge,
        StrokeKind::Inside,
    );
    painter.add(area.with_angle(geo.rotation));
    let center = place.min + place.size * 0.5;
    let shows_message = place.size.y >= FAILED_MESSAGE_MIN_HEIGHT && geo.shows_text(CAPTION_FONT);
    let icon_lift = if shows_message { 10.0 } else { 0.0 };
    geo.icon(painter, Icon::WarningCircle, center - vec2(0.0, icon_lift), FAILED_ICON, theme::danger());
    if !shows_message {
        return;
    }
    let message = tr(match kind {
        MediaKind::Video => "Can't play this video",
        MediaKind::Image | MediaKind::Gif => "Can't load this image",
    });
    let color = theme::text_primary();
    let galley = geo.galley(painter, message, fonts.strong(CAPTION_FONT), color, place.size.x - 16.0);
    let size = galley.size() / geo.scale;
    let shape = epaint::TextShape::new(geo.at(vec2(center.x - size.x * 0.5, center.y + 8.0)), galley, color);
    painter.add(shape.with_angle(geo.rotation));
}

/// What the tooltip of a card that can't be shown says: the card's own words, then the reason the decoder gave.
fn failure_tooltip(kind: MediaKind, reason: &str) -> String {
    let what = tr(match kind {
        MediaKind::Video => "Can't play this video",
        MediaKind::Image | MediaKind::Gif => "Can't load this image",
    });
    if reason.trim().is_empty() { what.to_owned() } else { format!("{what}: {}", reason.trim()) }
}

/// "2:45" on a dark tag in the picture's bottom-right corner (`Card/Video`).
fn paint_duration(painter: &Painter, geo: &Geo, fonts: &Fonts, text: &str, image: Vec2) {
    if !geo.shows_text(BADGE_FONT) {
        return;
    }
    let font = fonts.strong(BADGE_FONT);
    let galley = geo.galley(painter, text, font.clone(), on_scrim(), BADGE_MAX_WIDTH);
    let width = galley.size().x / geo.scale + BADGE_PAD * 2.0;
    let min = image - vec2(BADGE_INSET + width, BADGE_INSET + BADGE_HEIGHT);
    geo.fill(painter, min, vec2(width, BADGE_HEIGHT), radius(f32::from(theme::RADIUS_SM) * geo.scale), scrim());
    let line = Line { text, font, color: on_scrim() };
    geo.line_mid(painter, line, vec2(min.x + BADGE_PAD, min.y + BADGE_HEIGHT * 0.5), BADGE_MAX_WIDTH, Anchor::Start);
}

/// The small dark pill in the image's top-left corner.
enum Badge {
    /// "GIF" text.
    Gif,
    /// A play icon: the video is playing.
    Playing,
}

fn badge(painter: &Painter, geo: &Geo, fonts: &Fonts, badge: Badge) {
    let background = scrim();
    let corners = radius(BADGE_HEIGHT * 0.5 * geo.scale);
    let min = Vec2::splat(BADGE_INSET);
    match badge {
        Badge::Gif => {
            let text = "GIF";
            let galley = geo.galley(painter, text, fonts.strong(BADGE_FONT), on_scrim(), BADGE_MAX_WIDTH);
            let width = galley.size().x / geo.scale + BADGE_PAD * 2.0;
            geo.fill(painter, min, vec2(width, BADGE_HEIGHT), corners, background);
            let line = Line { text, font: fonts.strong(BADGE_FONT), color: on_scrim() };
            let at = vec2(BADGE_INSET + BADGE_PAD, BADGE_INSET + BADGE_HEIGHT * 0.5);
            geo.line_mid(painter, line, at, BADGE_MAX_WIDTH, Anchor::Start);
        }
        Badge::Playing => {
            let width = BADGE_HEIGHT + 4.0;
            geo.fill(painter, min, vec2(width, BADGE_HEIGHT), corners, background);
            let center = vec2(BADGE_INSET + width * 0.5, BADGE_INSET + BADGE_HEIGHT * 0.5);
            geo.icon(painter, Icon::Play, center, BADGE_ICON, on_scrim());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_crop_comes_first_then_cover_fills_the_card() {
        let full = crop_uv(vec2(200.0, 100.0), Crop::FULL, vec2(100.0, 100.0));
        assert_eq!(full, Rect::from_min_max(pos2(0.25, 0.0), pos2(0.75, 1.0)));
        let right_half = Crop { x: 0.5, y: 0.0, width: 0.5, height: 1.0 };
        let square = crop_uv(vec2(200.0, 100.0), right_half, vec2(100.0, 100.0));
        assert_eq!(square, Rect::from_min_max(pos2(0.5, 0.0), pos2(1.0, 1.0)));
    }

    #[test]
    fn a_failed_card_says_what_it_is_and_why_in_its_tooltip() {
        assert_eq!(
            failure_tooltip(MediaKind::Image, "The image format could not be determined"),
            "Can't load this image: The image format could not be determined"
        );
        assert_eq!(failure_tooltip(MediaKind::Video, " ffprobe failed \n"), "Can't play this video: ffprobe failed");
        assert_eq!(failure_tooltip(MediaKind::Gif, ""), "Can't load this image");
    }

    #[test]
    fn the_first_caption_letter_grows_the_card_and_clearing_it_shrinks_it() {
        let kind = ItemKind::Media { asset: "a.png".into(), media: MediaKind::Image };
        let mut item = Item::new(1, "a".into(), kind, fc_core::Transform::new(V2::ZERO, v2(200.0, 100.0)));
        let grow = caption_commands(1, &item, "G".into());
        assert!(matches!(&grow[1], Command::ItemTransform(t) if t.size == Some(v2(200.0, 100.0 + CAPTION_HEIGHT))));
        item.caption = "G".into();
        assert_eq!(caption_commands(1, &item, "Ga".into()).len(), 1, "a longer caption keeps the size");
        let shrink = caption_commands(1, &item, String::new());
        assert!(matches!(&shrink[1], Command::ItemTransform(t) if t.size == Some(v2(200.0, 100.0 - CAPTION_HEIGHT))));
    }
}

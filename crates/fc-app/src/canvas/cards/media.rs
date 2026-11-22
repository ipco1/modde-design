//! Media card: an image, GIF or video from the project's assets, with an optional caption row.
//!
//! The card asks the media cache for a frame near the size it covers on screen, plays a video only while it is
//! hovered or selected (the cache also enforces its own playback budget), and shows a skeleton while loading.
//! The first time a file's size is known, the card's height is matched to the file's aspect ratio.

use super::{Card, CardPaint, CardView, update};
use crate::canvas::paint::{
    Anchor, CARD_RADIUS, Fonts, Geo, INK_2, Line, MUTED, SKELETON, card, cover_uv, radius, radius_top,
};
use crate::icons::Icon;
use crate::media::MediaFrame;
use crate::theme::color;
use eframe::egui::{self, Color32, CornerRadius, Painter, Vec2, epaint, vec2};
use fc_core::{BoardId, Command, Item, ItemKind, MediaKind, V2, command, v2};

/// Caption row under an image (v3: 12 px text in a ~32 px row).
const CAPTION_HEIGHT: f32 = 32.0;
const CAPTION_FONT: f32 = 12.0;
/// Caption text inset from the card's left and right edges (world units).
const CAPTION_INSET: f32 = 12.0;
/// Badges and the play disc are hidden below this camera × item scale.
const MIN_OVERLAY_SCALE: f32 = 0.35;
/// Play disc of an idle video (world units).
const PLAY_DISC: f32 = 40.0;
const PLAY_ICON: f32 = 20.0;
/// Failure state: icon size, and the smallest image height that also shows a message (world units).
const FAILED_ICON: f32 = 24.0;
const FAILED_MESSAGE_MIN_HEIGHT: f32 = 64.0;
/// Badge in the image's top-left corner (world units).
const BADGE_INSET: f32 = 8.0;
const BADGE_HEIGHT: f32 = 20.0;
const BADGE_PAD: f32 = 6.0;
const BADGE_FONT: f32 = 11.0;
const BADGE_MAX_WIDTH: f32 = 80.0;
const BADGE_ICON: f32 = 12.0;

pub struct MediaCard;

impl Card for MediaCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        let ItemKind::Media { asset, media } = &view.item.kind else { return None };
        let item = view.item;
        let caption = &item.caption;
        let geo = view.geo;
        let painter = paint.painter;
        let is_hovered = paint.hovered == Some(item.id);
        let wants_play = *media == MediaKind::Video && (is_hovered || paint.selection.contains(&item.id));
        // Decode near the size the card covers on screen (physical pixels).
        let display_px = geo.size.max_elem() * geo.scale * painter.ctx().pixels_per_point();
        let frame = paint.media.frame_sized(painter.ctx(), asset, *media, wants_play, is_hovered, display_px);
        let is_playing = wants_play && paint.media.is_playing(asset);
        paint.is_loading |= matches!(frame, MediaFrame::Loading);
        let resize = aspect_fit(paint, item, &frame);
        let look = MediaLook { kind: *media, caption, is_playing, skeleton: paint.skeleton };
        paint_media(painter, geo, paint.fonts, item, &frame, &look);
        resize
    }

    fn outline_radius(&self) -> f32 {
        CARD_RADIUS
    }

    fn keeps_aspect(&self) -> bool {
        true
    }

    fn inspector(&self, ui: &mut egui::Ui, item: &Item, board: BoardId, edits: &mut Vec<Command>) {
        if !matches!(item.kind, ItemKind::Media { .. }) {
            return;
        }
        let mut caption = item.caption.clone();
        if ui.add(egui::TextEdit::singleline(&mut caption).hint_text("caption")).changed() {
            edits.push(Command::ItemUpdate(command::ItemUpdate { caption: Some(caption), ..update(board, item.id) }));
        }
    }
}

/// The card's size once the file's natural size is known, the first time only (width stays, the height takes the
/// file's aspect ratio plus the caption row). `None` when nothing changes.
fn aspect_fit(paint: &mut CardPaint<'_>, item: &Item, frame: &MediaFrame) -> Option<V2> {
    let ItemKind::Media { asset, media } = &item.kind else { return None };
    let caption = &item.caption;
    let key = (paint.board, item.id);
    if paint.sized_media.contains(&key) {
        return None;
    }
    let natural = match frame {
        MediaFrame::Ready { size, .. } => Some(*size),
        _ => paint.media.natural_size(asset, *media),
    };
    let natural = natural.filter(|natural| natural.x > 0.0 && natural.y > 0.0)?;
    paint.sized_media.insert(key);
    let size = item.transform.size;
    let height = size.x * natural.y / natural.x + caption_height(caption, size.y);
    if (height - size.y).abs() > 1.0 { Some(v2(size.x, height)) } else { None }
}

fn caption_height(caption: &str, card_height: f32) -> f32 {
    if caption.is_empty() { 0.0 } else { CAPTION_HEIGHT.min(card_height * 0.5) }
}

/// How the media card looks this frame, besides its frame.
struct MediaLook<'a> {
    kind: MediaKind,
    caption: &'a str,
    is_playing: bool,
    skeleton: Color32,
}

fn paint_media(painter: &Painter, geo: &Geo, fonts: &Fonts, item: &Item, frame: &MediaFrame, look: &MediaLook<'_>) {
    let scale = geo.scale;
    card(painter, geo, color(item.style.fill, 1.0));
    let caption_h = caption_height(look.caption, geo.size.y);
    let image = vec2(geo.size.x, (geo.size.y - caption_h).max(1.0));
    let corners = if caption_h > 0.0 { radius_top(CARD_RADIUS * scale) } else { radius(CARD_RADIUS * scale) };
    match frame {
        MediaFrame::Ready { texture, size } => {
            let tint = Color32::WHITE.gamma_multiply(geo.opacity);
            let shape = epaint::RectShape::filled(geo.sub(Vec2::ZERO, image), corners, tint)
                .with_texture(*texture, cover_uv(*size, image))
                .with_angle(geo.rotation);
            painter.add(shape);
            if scale >= MIN_OVERLAY_SCALE {
                paint_kind_marker(painter, geo, fonts, look, image);
            }
        }
        MediaFrame::Loading => geo.fill(painter, Vec2::ZERO, image, corners, look.skeleton),
        MediaFrame::Failed(_) => paint_failed(painter, geo, fonts, look.kind, image, corners),
    }
    if caption_h > 0.0 && geo.shows_text(CAPTION_FONT) {
        let line = Line { text: look.caption, font: fonts.regular(CAPTION_FONT), color: INK_2 };
        let at = vec2(CAPTION_INSET, image.y + caption_h * 0.5);
        geo.line_mid(painter, line, at, geo.size.x - CAPTION_INSET * 2.0, Anchor::Start);
    }
}

/// The GIF badge, the playing badge, or the play disc of an idle video.
fn paint_kind_marker(painter: &Painter, geo: &Geo, fonts: &Fonts, look: &MediaLook<'_>, image: Vec2) {
    match (look.kind, look.is_playing) {
        (MediaKind::Gif, _) => badge(painter, geo, fonts, Badge::Gif),
        (MediaKind::Video, true) => badge(painter, geo, fonts, Badge::Playing),
        (MediaKind::Video, false) => {
            // Idle video: a play disc in the middle (it plays on hover or selection).
            let center = image * 0.5;
            let disc = Vec2::splat(PLAY_DISC);
            let disc_color = Color32::from_black_alpha(150);
            geo.fill(painter, center - disc * 0.5, disc, radius(PLAY_DISC * 0.5 * geo.scale), disc_color);
            geo.icon(painter, Icon::Play, center, PLAY_ICON, Color32::WHITE);
        }
        (MediaKind::Image, _) => {}
    }
}

fn paint_failed(painter: &Painter, geo: &Geo, fonts: &Fonts, kind: MediaKind, image: Vec2, corners: CornerRadius) {
    geo.fill(painter, Vec2::ZERO, image, corners, SKELETON);
    let icon = if kind == MediaKind::Video { Icon::FilmStrip } else { Icon::Image };
    let center = image * 0.5;
    let shows_message = image.y >= FAILED_MESSAGE_MIN_HEIGHT && geo.shows_text(CAPTION_FONT);
    let icon_lift = if shows_message { 10.0 } else { 0.0 };
    geo.icon(painter, icon, center - vec2(0.0, icon_lift), FAILED_ICON, MUTED);
    if !shows_message {
        return;
    }
    let message = match kind {
        MediaKind::Video => "Can't play this video",
        MediaKind::Image | MediaKind::Gif => "Can't load this image",
    };
    let galley = geo.galley(painter, message, fonts.regular(CAPTION_FONT), MUTED, image.x - 16.0);
    let size = galley.size() / geo.scale;
    let shape = epaint::TextShape::new(geo.at(vec2(center.x - size.x * 0.5, center.y + 8.0)), galley, MUTED);
    painter.add(shape.with_angle(geo.rotation));
}

/// The small dark pill in the image's top-left corner.
enum Badge {
    /// "GIF" text.
    Gif,
    /// A play icon: the video is playing.
    Playing,
}

fn badge(painter: &Painter, geo: &Geo, fonts: &Fonts, badge: Badge) {
    let background = Color32::from_black_alpha(160);
    let corners = radius(BADGE_HEIGHT * 0.5 * geo.scale);
    let min = Vec2::splat(BADGE_INSET);
    match badge {
        Badge::Gif => {
            let text = "GIF";
            let galley = geo.galley(painter, text, fonts.strong(BADGE_FONT), Color32::WHITE, BADGE_MAX_WIDTH);
            let width = galley.size().x / geo.scale + BADGE_PAD * 2.0;
            geo.fill(painter, min, vec2(width, BADGE_HEIGHT), corners, background);
            let line = Line { text, font: fonts.strong(BADGE_FONT), color: Color32::WHITE };
            let at = vec2(BADGE_INSET + BADGE_PAD, BADGE_INSET + BADGE_HEIGHT * 0.5);
            geo.line_mid(painter, line, at, BADGE_MAX_WIDTH, Anchor::Start);
        }
        Badge::Playing => {
            let width = BADGE_HEIGHT + 4.0;
            geo.fill(painter, min, vec2(width, BADGE_HEIGHT), corners, background);
            let center = vec2(BADGE_INSET + width * 0.5, BADGE_INSET + BADGE_HEIGHT * 0.5);
            geo.icon(painter, Icon::Play, center, BADGE_ICON, Color32::WHITE);
        }
    }
}

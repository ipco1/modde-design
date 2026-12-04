//! Frame preview card (spec MO28, `ItemKind::FramePreview`, pen `Card/Frame`): a Design frame sent to Draft. One
//! card for every frame (owner, 2026-11-30): a header that says "Frame" with the linked icon, the frame as an export
//! draws it, and a body with its title and meta. When the frame is a composition it plays the animation in a loop
//! (within the previews' playback budget, never under reduced motion), with the play button and its length in the
//! corner ("2.0 s · 60 fps · from Motion · 2 min ago"); a still frame shows its size ("390 × 844 · from Design ·
//! App screens"). Hover says "Double-click to expand". The pictures come from `media::frame_preview`. Double-click
//! opens the lightbox (`motion::lightbox`) with "Edit in Motion".

use super::{Card, CardPaint, CardView, DoubleClick};
use crate::canvas::paint::{Anchor, CARD_RADIUS, Geo, Line, card, card_surface, cover_uv, radius, skeleton};
use crate::icons::Icon;
use crate::media::frame_preview::{PreviewFrame, PreviewKey, PreviewRequest};
use crate::theme;
use eframe::egui::{Color32, Vec2, epaint, vec2};
use fc_core::{Id, Item, ItemKind, V2};

/// The header: 32 high, a 16 px frame icon at 12, "Frame" at 34, the 14 px linked icon 12 from the right.
const HEADER_HEIGHT: f32 = 32.0;
const HEADER_PADDING: f32 = 12.0;
const SOURCE_ICON: f32 = 16.0;
const SOURCE_TEXT_LEFT: f32 = 34.0;
const LINKED_ICON: f32 = 14.0;
const HEADER_FONT: f32 = 11.0;
/// The body: 48 high, 12 padding, the title 12 semibold over the meta 11 (their middles from the body's top).
const BODY_HEIGHT: f32 = 48.0;
const BODY_PADDING: f32 = 12.0;
const TITLE_FONT: f32 = 12.0;
const META_FONT: f32 = 11.0;
const TITLE_MID: f32 = 16.0;
const META_MID: f32 = 33.0;
/// Below this height the card is all picture (world units): a header and a body would leave no room for it.
const MIN_FRAMED_HEIGHT: f32 = HEADER_HEIGHT + BODY_HEIGHT + 40.0;
/// The play button: a 40 px circle at 85 % in the middle of the picture, a 16 px icon.
const PLAY_SIDE: f32 = 40.0;
const PLAY_OPACITY: f32 = 0.85;
const PLAY_ICON: f32 = 16.0;
/// The badge in the picture's bottom-right corner ("2.0 s", "390 × 844") and the hover hint in its top-left.
const CHIP_INSET: f32 = 8.0;
const BADGE_HEIGHT: f32 = 18.0;
const BADGE_PADDING: f32 = 6.0;
const HINT_HEIGHT: f32 = 22.0;
const HINT_PADDING: f32 = 8.0;
const CHIP_FONT: f32 = 11.0;
/// The missing state's icon (world units).
const MISSING_ICON: f32 = 24.0;
const MISSING_FONT: f32 = 12.0;

pub struct FramePreviewCard;

impl Card for FramePreviewCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        let ItemKind::FramePreview(preview) = &view.item.kind else { return None };
        let geo = view.geo;
        card(paint.painter, geo, card_surface());
        let (media_min, media) = media_box(geo);
        let Some(space) = paint.ws.board(preview.board) else {
            paint_missing(paint, geo, media_min, media, "The design space was deleted");
            return None;
        };
        let ctx = paint.painter.ctx().clone();
        let is_hovered = paint.hovered == Some(view.item.id);
        let display_px = media.max_elem() * geo.scale * ctx.pixels_per_point();
        let request = PreviewRequest {
            key: PreviewKey { board: preview.board, frame: preview.frame },
            source: &space.doc,
            display_px,
            wants_play: !theme::prefers_reduced_motion(&ctx),
            is_hovered,
        };
        let corners = media_corners(geo);
        match paint.media.frame_previews.frame(&ctx, &request) {
            PreviewFrame::Ready { texture, size } => {
                let tint = Color32::WHITE.gamma_multiply(geo.opacity);
                let uv = cover_uv(size, media);
                let shape = epaint::RectShape::filled(geo.sub(media_min, media), corners, tint).with_texture(texture, uv);
                paint.painter.add(shape.with_angle(geo.rotation));
            }
            PreviewFrame::Loading => {
                geo.fill(paint.painter, media_min, media, corners, skeleton());
                paint.is_loading = true;
            }
            PreviewFrame::Missing(reason) => paint_missing(paint, geo, media_min, media, &reason),
        }
        let composition = space.doc.timeline.composition(preview.frame);
        let frame_size = space.doc.item(preview.frame).map(|frame| frame.transform.size);
        let badge = match (composition, frame_size) {
            (Some(composition), _) => Some(format!("{:.1} s", composition.duration_ms / 1_000.0)),
            (None, Some(size)) => Some(size_label(size)),
            (None, None) => None,
        };
        if composition.is_some() {
            paint_play_button(paint, geo, media_min, media);
        }
        if let Some(badge) = &badge {
            paint_badge(paint, geo, media_min, media, badge);
        }
        if is_hovered {
            paint_hint(paint, geo, media_min);
        }
        if has_header_and_body(geo) {
            paint_header(paint, geo);
            let title = title(view.item, &space.doc, preview.frame);
            let changed_ms = space.changed.as_ref().map(|stamp| stamp.at_ms);
            let meta = match composition {
                Some(composition) => motion_meta(composition.duration_ms, composition.fps, changed_ms, now_ms()),
                None => design_meta(frame_size.unwrap_or(V2 { x: 0.0, y: 0.0 }), &space.name),
            };
            paint_body(paint, geo, &title, &meta);
        }
        None
    }

    fn outline_radius(&self) -> f32 {
        CARD_RADIUS
    }

    fn keeps_aspect(&self) -> bool {
        true
    }

    fn double_click(&self, _item: &Item, _local: V2, _size: V2) -> DoubleClick {
        DoubleClick::Act
    }

    fn act(&self, app: &mut crate::app::FrankApp, item: Id) {
        crate::motion::lightbox::open(app, item);
    }
}

fn now_ms() -> u64 {
    fc_core::author::unix_ms_now()
}

/// Whether the card is tall enough for its header and body around the picture.
fn has_header_and_body(geo: &Geo) -> bool {
    geo.size.y >= MIN_FRAMED_HEIGHT
}

/// The picture's box (world units from the card's top-left corner): between the header and the body, or the whole
/// card when it is too small for them.
fn media_box(geo: &Geo) -> (Vec2, Vec2) {
    if has_header_and_body(geo) {
        (vec2(0.0, HEADER_HEIGHT), vec2(geo.size.x, geo.size.y - HEADER_HEIGHT - BODY_HEIGHT))
    } else {
        (Vec2::ZERO, geo.size)
    }
}

/// The picture sits square between header and body, or takes the card's corners when it fills the card.
fn media_corners(geo: &Geo) -> epaint::CornerRadius {
    if has_header_and_body(geo) { epaint::CornerRadius::ZERO } else { radius(CARD_RADIUS * geo.scale) }
}

/// The card's title: its own name (the composition's or the frame's when it was sent), else the frame's name now.
fn title(item: &Item, space: &fc_core::Document, frame: Id) -> String {
    let own = item.name.trim();
    if !own.is_empty() {
        return own.to_owned();
    }
    space.item(frame).map(|frame| frame.name.trim().to_owned()).unwrap_or_default()
}

/// "390 × 844".
fn size_label(size: V2) -> String {
    format!("{} × {}", size.x.round() as i64, size.y.round() as i64)
}

/// "2.0 s · 60 fps · from Motion · 2 min ago".
fn motion_meta(duration_ms: f32, fps: f32, changed_ms: Option<u64>, now_ms: u64) -> String {
    let base = format!("{:.1} s · {} fps · from Motion", duration_ms / 1_000.0, fps.round() as i64);
    match changed_ms {
        Some(changed_ms) => {
            let when = crate::dashboard::changed_label(changed_ms, now_ms);
            let when = if when == "Just now" { "just now".to_owned() } else { when };
            format!("{base} · {when}")
        }
        None => base,
    }
}

/// "390 × 844 · from Design · App screens".
fn design_meta(size: V2, space_name: &str) -> String {
    format!("{} · from Design · {space_name}", size_label(size))
}

/// The header: the frame icon, "Frame", and the linked icon at the right (it follows its frame).
fn paint_header(paint: &CardPaint<'_>, geo: &Geo) {
    let painter = paint.painter;
    let middle = HEADER_HEIGHT * 0.5;
    geo.icon(painter, Icon::FrameCorners, vec2(HEADER_PADDING + SOURCE_ICON * 0.5, middle), SOURCE_ICON, theme::icon_secondary());
    let linked_center = vec2(geo.size.x - HEADER_PADDING - LINKED_ICON * 0.5, middle);
    geo.icon(painter, Icon::Link, linked_center, LINKED_ICON, theme::icon_secondary());
    if geo.shows_text(HEADER_FONT) {
        let line = Line { text: "Frame", font: paint.fonts.strong(HEADER_FONT), color: theme::text_secondary() };
        let max_width = linked_center.x - LINKED_ICON - SOURCE_TEXT_LEFT;
        geo.line_mid(painter, line, vec2(SOURCE_TEXT_LEFT, middle), max_width.max(1.0), Anchor::Start);
    }
}

/// The body: the title over the meta line.
fn paint_body(paint: &CardPaint<'_>, geo: &Geo, title: &str, meta: &str) {
    if !geo.shows_text(META_FONT) {
        return;
    }
    let top = geo.size.y - BODY_HEIGHT;
    let max_width = geo.size.x - BODY_PADDING * 2.0;
    let fonts = paint.fonts;
    let title = Line { text: title, font: fonts.strong(TITLE_FONT), color: theme::text_primary() };
    geo.line_mid(paint.painter, title, vec2(BODY_PADDING, top + TITLE_MID), max_width, Anchor::Start);
    let meta = Line { text: meta, font: fonts.regular(META_FONT), color: theme::text_secondary() };
    geo.line_mid(paint.painter, meta, vec2(BODY_PADDING, top + META_MID), max_width, Anchor::Start);
}

/// The play button in the middle of the picture: this card is a composition.
fn paint_play_button(paint: &CardPaint<'_>, geo: &Geo, media_min: Vec2, media: Vec2) {
    let min = media_min + (media - Vec2::splat(PLAY_SIDE)) * 0.5;
    let circle = radius(PLAY_SIDE * 0.5 * geo.scale);
    geo.fill(paint.painter, min, Vec2::splat(PLAY_SIDE), circle, theme::bg_tooltip().gamma_multiply(PLAY_OPACITY));
    geo.icon(paint.painter, Icon::Play, min + Vec2::splat(PLAY_SIDE * 0.5), PLAY_ICON, theme::palette().text_on_tooltip);
}

/// The length or the size, in the picture's bottom-right corner.
fn paint_badge(paint: &CardPaint<'_>, geo: &Geo, media_min: Vec2, media: Vec2, text: &str) {
    if !geo.shows_text(CHIP_FONT) {
        return;
    }
    let font = paint.fonts.strong(CHIP_FONT);
    let galley = geo.galley(paint.painter, text, font.clone(), theme::palette().text_on_tooltip, media.x);
    let width = galley.size().x / geo.scale + BADGE_PADDING * 2.0;
    let min = media_min + media - vec2(CHIP_INSET + width, CHIP_INSET + BADGE_HEIGHT);
    let corners = radius(f32::from(theme::RADIUS_SM) * geo.scale);
    geo.fill(paint.painter, min, vec2(width, BADGE_HEIGHT), corners, theme::bg_tooltip());
    let line = Line { text, font, color: theme::palette().text_on_tooltip };
    geo.line_mid(paint.painter, line, vec2(min.x + BADGE_PADDING, min.y + BADGE_HEIGHT * 0.5), width, Anchor::Start);
}

/// Hover: "Double-click to expand" in the picture's top-left corner.
fn paint_hint(paint: &CardPaint<'_>, geo: &Geo, media_min: Vec2) {
    if !geo.shows_text(CHIP_FONT) {
        return;
    }
    let text = "Double-click to expand";
    let font = paint.fonts.regular(CHIP_FONT);
    let galley = geo.galley(paint.painter, text, font.clone(), theme::palette().text_on_tooltip, geo.size.x);
    let width = galley.size().x / geo.scale + HINT_PADDING * 2.0;
    let min = media_min + Vec2::splat(CHIP_INSET);
    let corners = radius(f32::from(theme::RADIUS_SM) * geo.scale);
    geo.fill(paint.painter, min, vec2(width, HINT_HEIGHT), corners, theme::bg_tooltip());
    let line = Line { text, font, color: theme::palette().text_on_tooltip };
    geo.line_mid(paint.painter, line, vec2(min.x + HINT_PADDING, min.y + HINT_HEIGHT * 0.5), width, Anchor::Start);
}

/// A preview whose frame or design space is gone: an icon and the reason, in the middle of the picture.
fn paint_missing(paint: &CardPaint<'_>, geo: &Geo, media_min: Vec2, media: Vec2, reason: &str) {
    let middle = media_min + media * 0.5;
    let icon_center = middle - vec2(0.0, MISSING_ICON * 0.5);
    geo.icon(paint.painter, Icon::FrameCorners, icon_center, MISSING_ICON, theme::text_secondary());
    if geo.shows_text(MISSING_FONT) {
        let line = Line { text: reason, font: theme::regular(MISSING_FONT), color: theme::text_secondary() };
        let at = vec2(CHIP_INSET, middle.y + MISSING_ICON);
        geo.line_mid(paint.painter, line, at, geo.size.x - 2.0 * CHIP_INSET, Anchor::Start);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_card_says_what_it_shows() {
        let now = 10 * 24 * 60 * 60 * 1_000;
        assert_eq!(motion_meta(2_000.0, 60.0, Some(now - 2 * 60_000), now), "2.0 s · 60 fps · from Motion · 2 min ago");
        assert_eq!(motion_meta(1_500.0, 30.0, None, now), "1.5 s · 30 fps · from Motion");
        assert_eq!(design_meta(V2 { x: 390.0, y: 844.0 }, "App screens"), "390 × 844 · from Design · App screens");
    }
}

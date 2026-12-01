//! Frame preview card (spec MO28, `ItemKind::FramePreview`): a Design frame sent to Draft. It shows the frame as an
//! export draws it, and when the frame is a composition it plays the animation in a loop (within the previews'
//! playback budget, never under reduced motion) with a film badge and the length in the corner. The pictures come
//! from `media::frame_preview`. Double-click opens the lightbox (`motion::lightbox`) with "Edit in Motion".

use super::{Card, CardPaint, CardView, DoubleClick};
use crate::canvas::paint::{Anchor, CARD_RADIUS, Line, card, cover_uv, on_scrim, radius, scrim, skeleton};
use crate::icons::Icon;
use crate::media::frame_preview::{PreviewFrame, PreviewKey, PreviewRequest};
use crate::theme;
use eframe::egui::{Color32, Vec2, epaint, vec2};
use fc_core::{Id, Item, ItemKind, V2};


/// The badge in the bottom-left corner of an animated preview (world units).
const BADGE_INSET: f32 = 8.0;
const BADGE_HEIGHT: f32 = 20.0;
const BADGE_PAD: f32 = 6.0;
const BADGE_ICON: f32 = 12.0;
const BADGE_GAP: f32 = 4.0;
const BADGE_FONT: f32 = 11.0;
const BADGE_MAX_WIDTH: f32 = 80.0;
/// The missing state's icon (world units).
const MISSING_ICON: f32 = 24.0;
const MISSING_FONT: f32 = 12.0;

pub struct FramePreviewCard;

impl Card for FramePreviewCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        let ItemKind::FramePreview(preview) = &view.item.kind else { return None };
        let geo = view.geo;
        let corners = radius(CARD_RADIUS * geo.scale);
        card(paint.painter, geo, view.fill());
        let Some(space) = paint.ws.board(preview.board) else {
            paint_missing(paint, view, "The design space was deleted");
            return None;
        };
        let ctx = paint.painter.ctx().clone();
        let is_hovered = paint.hovered == Some(view.item.id);
        let display_px = geo.size.max_elem() * geo.scale * ctx.pixels_per_point();
        let request = PreviewRequest {
            key: PreviewKey { board: preview.board, frame: preview.frame },
            source: &space.doc,
            display_px,
            wants_play: !theme::prefers_reduced_motion(&ctx),
            is_hovered,
        };
        match paint.media.frame_previews.frame(&ctx, &request) {
            PreviewFrame::Ready { texture, size } => {
                let tint = Color32::WHITE.gamma_multiply(geo.opacity);
                let uv = cover_uv(size, geo.size);
                let shape = epaint::RectShape::filled(geo.full(), corners, tint).with_texture(texture, uv);
                paint.painter.add(shape.with_angle(geo.rotation));
            }
            PreviewFrame::Loading => {
                geo.fill(paint.painter, Vec2::ZERO, geo.size, corners, skeleton());
                paint.is_loading = true;
            }
            PreviewFrame::Missing(reason) => paint_missing(paint, view, &reason),
        }
        if let Some(composition) = space.doc.timeline.composition(preview.frame) {
            paint_animated_badge(paint, view, composition.duration_ms);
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

/// The film badge and the composition's length, in the bottom-left corner: this card plays.
fn paint_animated_badge(paint: &CardPaint<'_>, view: &CardView<'_>, duration_ms: f32) {
    let geo = view.geo;
    if !geo.shows_text(BADGE_FONT) {
        return;
    }
    let text = format!("{:.1} s", duration_ms / 1_000.0);
    let font = paint.fonts.strong(BADGE_FONT);
    let galley = geo.galley(paint.painter, &text, font.clone(), on_scrim(), BADGE_MAX_WIDTH);
    let width = BADGE_PAD * 2.0 + BADGE_ICON + BADGE_GAP + galley.size().x / geo.scale;
    let min = vec2(BADGE_INSET, geo.size.y - BADGE_INSET - BADGE_HEIGHT);
    let corners = radius(f32::from(theme::RADIUS_SM) * geo.scale);
    geo.fill(paint.painter, min, vec2(width, BADGE_HEIGHT), corners, scrim());
    let icon_center = vec2(min.x + BADGE_PAD + BADGE_ICON * 0.5, min.y + BADGE_HEIGHT * 0.5);
    geo.icon(paint.painter, Icon::FilmStrip, icon_center, BADGE_ICON, on_scrim());
    let line = Line { text: &text, font, color: on_scrim() };
    let at = vec2(min.x + BADGE_PAD + BADGE_ICON + BADGE_GAP, min.y + BADGE_HEIGHT * 0.5);
    geo.line_mid(paint.painter, line, at, BADGE_MAX_WIDTH, Anchor::Start);
}

/// A preview whose frame or design space is gone: an icon and the reason, in the middle.
fn paint_missing(paint: &CardPaint<'_>, view: &CardView<'_>, reason: &str) {
    let geo = view.geo;
    let middle = vec2(geo.size.x * 0.5, geo.size.y * 0.5);
    let icon_center = middle - vec2(0.0, MISSING_ICON * 0.5);
    geo.icon(paint.painter, Icon::FrameCorners, icon_center, MISSING_ICON, theme::text_secondary());
    if geo.shows_text(MISSING_FONT) {
        let line = Line { text: reason, font: theme::regular(MISSING_FONT), color: theme::text_secondary() };
        let at = vec2(BADGE_INSET, middle.y + MISSING_ICON);
        geo.line_mid(paint.painter, line, at, geo.size.x - 2.0 * BADGE_INSET, Anchor::Start);
    }
}

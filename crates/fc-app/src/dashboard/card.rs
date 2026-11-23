//! A project card (DR1.4.1): the cover image, or a thumbnail of the root board drawn from its cards, then the name,
//! the status and the last change. Used by the grid and the kanban.
//!
//! The thumbnail draws at most [`THUMB_MAX_CARDS`] cards and at most [`THUMB_MAX_IMAGES`] images per project, the
//! largest ones, decoded near the size they cover (the media cache's own budgets and eviction apply). GIFs and
//! videos show as blocks, so an open dashboard doesn't animate or repaint.

use super::{TEXT_SIZE, SMALL_SIZE, changed_label, status_color};
use crate::media::{MediaCache, MediaFrame};
use crate::projects::{View, truncated};
use crate::theme;
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use fc_core::project_dashboard::ProjectSummary;
use fc_core::{Aabb, AssetId, Document, ItemKind, MediaKind};

/// At most this many cards are drawn in a thumbnail, so a huge board costs the same as a full one.
const THUMB_MAX_CARDS: usize = 200;
/// Images decoded for one thumbnail; the other cards are plain blocks.
// ponytail: 6 images × 30 visible projects at ≤256 px is ~45 MB of textures; raise it if covers look sparse.
const THUMB_MAX_IMAGES: usize = 6;
const CARD_RADIUS: u8 = 12;
const THUMB_RADIUS: u8 = 8;
const THUMB_INSET: f32 = 8.0;
const THUMB_PADDING: f32 = 12.0;
/// Name line, then status and change line, under the thumbnail.
const FOOTER_HEIGHT: f32 = 56.0;

/// Draws one project card in `size` and returns its response (click to open, drag in the kanban).
pub(super) fn project_card(
    ui: &mut Ui,
    media: &mut MediaCache,
    view: View<'_>,
    project: &ProjectSummary,
    size: Vec2,
    now_ms: u64,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let painter = ui.painter();
    painter.add(theme::card_shadow().as_shape(rect, CornerRadius::same(CARD_RADIUS)));
    let border = if response.hovered() { theme::border_strong() } else { theme::border() };
    painter.rect(rect, CornerRadius::same(CARD_RADIUS), theme::bg_panel(), Stroke::new(1.0, border), StrokeKind::Inside);
    let thumb = Rect::from_min_max(
        rect.min + Vec2::splat(THUMB_INSET),
        pos2(rect.right() - THUMB_INSET, rect.bottom() - FOOTER_HEIGHT),
    );
    paint_thumbnail(ui, media, thumb, view.doc_of(project.id), project.cover.as_ref());
    paint_footer(ui, project, Rect::from_min_max(pos2(rect.left(), thumb.bottom()), rect.max), now_ms);
    response
}

fn paint_footer(ui: &Ui, project: &ProjectSummary, footer: Rect, now_ms: u64) {
    let left = footer.left() + 12.0;
    let width = footer.width() - 24.0;
    let name = truncated(ui, &project.name, theme::semibold(TEXT_SIZE + 1.0), theme::text_primary(), width);
    ui.painter().galley(pos2(left, footer.top() + 10.0), name, theme::text_primary());
    let second_line_y = footer.top() + 36.0;
    let status_end = status_label(ui, pos2(left, second_line_y), project);
    let changed = match &project.changed {
        Some(stamp) => changed_label(stamp.at_ms, now_ms),
        None => "Never changed".to_owned(),
    };
    let changed_width = (footer.right() - 12.0 - status_end - 12.0).max(0.0);
    let changed = truncated(ui, &changed, theme::regular(SMALL_SIZE), theme::text_secondary(), changed_width);
    let changed_pos = pos2(footer.right() - 12.0 - changed.size().x, second_line_y - changed.size().y * 0.5);
    ui.painter().galley(changed_pos, changed, theme::text_secondary());
}

/// A status dot and its name, vertically centred on `at.y`. Returns the x where it ends.
pub(super) fn status_label(ui: &Ui, at: Pos2, project: &ProjectSummary) -> f32 {
    let painter = ui.painter();
    painter.circle_filled(pos2(at.x + 4.0, at.y), 4.0, status_color(project.status));
    let label = painter.layout_no_wrap(project.status.label().to_owned(), theme::regular(SMALL_SIZE), theme::text_secondary());
    let end = at.x + 14.0 + label.size().x;
    painter.galley(pos2(at.x + 14.0, at.y - label.size().y * 0.5), label, theme::text_secondary());
    end
}

/// The cover filling `rect`, or the root board's cards scaled to fit it.
pub(super) fn paint_thumbnail(
    ui: &Ui,
    media: &mut MediaCache,
    rect: Rect,
    doc: Option<&Document>,
    cover: Option<&AssetId>,
) {
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(THUMB_RADIUS), theme::bg_canvas());
    let display_px = rect.width().max(rect.height()) * ui.ctx().pixels_per_point();
    if let Some(cover) = cover {
        let kind = fc_core::assets::detect_kind(std::path::Path::new(cover), &[]).unwrap_or(MediaKind::Image);
        match media.frame_sized(ui.ctx(), cover, kind, false, false, display_px) {
            MediaFrame::Ready { texture, size } => {
                paint_image_filling(ui, texture, size, rect, THUMB_RADIUS);
                return;
            }
            MediaFrame::Loading => {
                painter.rect_filled(rect, CornerRadius::same(THUMB_RADIUS), theme::bg_section());
                return;
            }
            // A cover that can't be read falls back to the thumbnail.
            MediaFrame::Failed(_) => {}
        }
    }
    // ponytail: the root board is drawn from its cards here each frame (culled, capped); swap in the cached board
    // thumbnail of the boards area (DR2) once it exists, and keep this as its fallback while it renders.
    if let Some(doc) = doc {
        paint_board_cards(ui, media, rect.shrink(THUMB_PADDING), doc);
    }
}

/// Paints `texture` (natural `size`) over `rect`, cropped to fill it without stretching.
pub(super) fn paint_image_filling(ui: &Ui, texture: egui::TextureId, size: Vec2, rect: Rect, radius: u8) {
    let scale = (rect.width() / size.x.max(1.0)).max(rect.height() / size.y.max(1.0));
    let visible = rect.size() / scale;
    let margin = ((size - visible) * 0.5).max(Vec2::ZERO);
    let uv_min = pos2(margin.x / size.x.max(1.0), margin.y / size.y.max(1.0));
    let uv = Rect::from_min_max(uv_min, pos2(1.0 - uv_min.x, 1.0 - uv_min.y));
    let image = egui::Image::from_texture((texture, size)).uv(uv).corner_radius(CornerRadius::same(radius));
    image.paint_at(ui, rect);
}

/// The board's top-level cards as white blocks scaled into `area`; its largest images drawn as images.
fn paint_board_cards(ui: &Ui, media: &mut MediaCache, area: Rect, doc: &Document) {
    let cards: Vec<(Aabb, Option<&AssetId>)> = doc
        .items
        .iter()
        .filter(|item| item.parent.is_none())
        .take(THUMB_MAX_CARDS)
        .map(|item| {
            let still = match &item.kind {
                ItemKind::Media { asset, media: MediaKind::Image } => Some(asset),
                _ => None,
            };
            (item.transform.aabb(), still)
        })
        .collect();
    let Some((first, _)) = cards.first() else { return };
    let mut bounds = *first;
    for (card_box, _) in &cards {
        bounds.min = bounds.min.min(card_box.min);
        bounds.max = bounds.max.max(card_box.max);
    }
    let span = vec2(bounds.max.x - bounds.min.x, bounds.max.y - bounds.min.y).max(Vec2::splat(1.0));
    let scale = (area.width() / span.x).min(area.height() / span.y);
    let offset = area.min.to_vec2() + (area.size() - span * scale) * 0.5;
    let to_screen = |card_box: &Aabb| {
        let min = pos2(card_box.min.x - bounds.min.x, card_box.min.y - bounds.min.y) * scale + offset;
        let card_size = vec2(card_box.max.x - card_box.min.x, card_box.max.y - card_box.min.y);
        Rect::from_min_size(min, (card_size * scale).max(Vec2::splat(1.0)))
    };
    let mut largest_images: Vec<usize> = (0..cards.len()).filter(|index| cards[*index].1.is_some()).collect();
    let area_of = |index: &usize| {
        let card_box = cards[*index].0;
        -((card_box.max.x - card_box.min.x) * (card_box.max.y - card_box.min.y))
    };
    largest_images.sort_by(|a, b| area_of(a).total_cmp(&area_of(b)));
    largest_images.truncate(THUMB_MAX_IMAGES);
    let pixels_per_point = ui.ctx().pixels_per_point();
    for (index, (card_box, still)) in cards.iter().enumerate() {
        let screen = to_screen(card_box);
        let image = still.filter(|_| largest_images.contains(&index));
        let frame = image.map(|asset| {
            let display_px = screen.width().max(screen.height()) * pixels_per_point;
            media.frame_sized(ui.ctx(), asset, MediaKind::Image, false, false, display_px)
        });
        match frame {
            Some(MediaFrame::Ready { texture, size }) => paint_image_filling(ui, texture, size, screen, 2),
            Some(MediaFrame::Loading) => {
                ui.painter().rect_filled(screen, CornerRadius::same(2), theme::bg_section());
            }
            Some(MediaFrame::Failed(_)) | None => {
                ui.painter().rect_filled(screen, CornerRadius::same(2), Color32::WHITE);
            }
        }
    }
}

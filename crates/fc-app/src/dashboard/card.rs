//! Home's cards: a project card (pen `ProjectCard`, H-02: the thumbnail of the root board or the cover, the name,
//! the status and "Edited …", a "…" menu on hover), the "New project" tile, and a template tile (H-01, H-05,
//! D-01). Used by the grid, the kanban, the empty states and the new project modal.
//!
//! A thumbnail draws at most [`THUMB_MAX_CARDS`] cards and at most [`THUMB_MAX_IMAGES`] images per project, the
//! largest ones, decoded near the size they cover (the media cache's own budgets and eviction apply), and all the
//! thumbnails of one frame share [`HOME_MAX_IMAGES`]. Covers are stills (a GIF shows its first frame); GIFs and
//! videos on the board show as blocks, so an open Home doesn't animate or repaint.

use super::menu::{self, MenuTarget};
use super::shelf::ShelfEntry;
use super::{Action, changed_label, status_color};
use crate::icons::{self, Icon};
use crate::media::{MediaCache, MediaFrame};
use crate::projects::{View, truncated};
use crate::theme;
use crate::widgets::{self, IconButtonSize};
use eframe::egui::{
    self, Align2, CornerRadius, Popup, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, UiBuilder, Vec2,
    pos2, vec2,
};
use fc_core::project_dashboard::ProjectSummary;
use fc_core::{Aabb, AssetId, Document, ItemKind, MediaKind};

/// At most this many cards are drawn in a thumbnail, so a huge board costs the same as a full one.
const THUMB_MAX_CARDS: usize = 200;
/// Images decoded for one thumbnail; the other cards are plain blocks.
// ponytail: 6 images × 30 visible projects at ≤256 px is ~45 MB of textures; raise it if covers look sparse.
const THUMB_MAX_IMAGES: usize = 6;
/// Images decoded for all the thumbnails of one frame (covers included); past it, cards are plain blocks.
// ponytail: 48 images at ≤256 px is ~12 MB of textures, about eight cards' worth; on a 4K Home of 60 cards the
// cards further down show blocks until they scroll up. Raise it if Home looks sparse.
const HOME_MAX_IMAGES: usize = 48;
/// Where the images used this frame are counted (egui memory, view state).
const HOME_IMAGES_MEMORY: &str = "fc-home-thumbnail-images";
/// A thumbnail's height as a share of its width (pen: 266 × 160).
pub(super) const THUMB_ASPECT: f32 = 0.6;
const THUMB_RADIUS: u8 = theme::RADIUS_LG;
const THUMB_PADDING: f32 = 12.0;
/// Under a project card's thumbnail: the name line, then the status and change line.
pub(super) const CARD_FOOTER_HEIGHT: f32 = 60.0;
const NAME_TOP: f32 = 12.0;
const META_TOP: f32 = 40.0;
const META_GAP: f32 = 16.0;
const STATUS_DOT_RADIUS: f32 = 3.0;
const STATUS_TEXT_GAP: f32 = 8.0;
/// The "…" button's inset from the thumbnail's top-right corner.
const DOTS_INSET: f32 = 8.0;
/// Dash and gap of the "New project" tile's outline.
const DASH_LENGTH: f32 = 4.0;
const DASH_GAP: f32 = 4.0;
const TILE_ICON_SIZE: f32 = 20.0;
/// A template tile: the gap around its picture and the lines under it.
const TILE_INSET: f32 = 6.0;
pub(super) const TILE_FOOTER_HEIGHT: f32 = 44.0;
pub(super) const CHOICE_FOOTER_HEIGHT: f32 = 32.0;

/// What every project card of a frame shares.
pub(super) struct CardPaint<'a> {
    pub media: &'a mut MediaCache,
    pub view: View<'a>,
    /// The time "Edited …" is measured from (ms since the Unix epoch).
    pub now_ms: u64,
}

/// Draws one project card `width` wide and returns its response (click to open, drag in the kanban). The "…"
/// button and a right-click open the project menu.
pub(super) fn project_card(
    ui: &mut Ui,
    paint: &mut CardPaint<'_>,
    project: &ProjectSummary,
    width: f32,
    target: &MenuTarget,
    actions: &mut Vec<Action>,
) -> Response {
    let thumb_height = (width * THUMB_ASPECT).round();
    let size = vec2(width, thumb_height + CARD_FOOTER_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let thumb = Rect::from_min_size(rect.min, vec2(width, thumb_height));
    let is_hovered = ui.rect_contains_pointer(rect);
    paint_thumbnail(ui, paint.media, thumb, paint.view.doc_of(project.id), project.cover.as_ref());
    let border = if is_hovered { theme::border_strong() } else { theme::border() };
    ui.painter().rect_stroke(thumb, THUMB_RADIUS, Stroke::new(1.0, border), StrokeKind::Inside);
    widgets::focus_ring(ui, &response, thumb, THUMB_RADIUS);
    paint_footer(ui, project, Rect::from_min_max(thumb.left_bottom(), rect.max), paint.now_ms);
    if response.clicked() {
        actions.push(Action::OpenProject(project.id));
    }
    menu::context_menu(&response, target, actions);
    dots_button(ui, thumb, is_hovered, target, actions);
    response
}

/// The "…" button in the thumbnail's corner: shown on hover and while its menu is open.
fn dots_button(ui: &mut Ui, thumb: Rect, is_hovered: bool, target: &MenuTarget, actions: &mut Vec<Action>) {
    let popup_id = ui.scope_id().with(("fc-home-card-menu", target.project));
    if !is_hovered && !Popup::is_id_open(ui.ctx(), popup_id) {
        return;
    }
    let side = theme::ICON_BUTTON_SIZE;
    let button_rect = Rect::from_min_size(pos2(thumb.right() - DOTS_INSET - side, thumb.top() + DOTS_INSET), Vec2::splat(side));
    let painter = ui.painter();
    painter.rect_filled(button_rect, theme::RADIUS_SM, theme::bg_elevated());
    painter.rect_stroke(button_rect, theme::RADIUS_SM, Stroke::new(1.0, theme::border()), StrokeKind::Inside);
    let mut child = ui.new_child(UiBuilder::new().max_rect(button_rect));
    let dots = widgets::icon_button(&mut child, Icon::DotsThree, IconButtonSize::Small, false, "Project menu");
    menu::dots_menu(&dots, popup_id, target, actions);
}

// ponytail: the pen's collaborator avatars on the name line need project members (DR10); the line shows the name
// alone until then.
fn paint_footer(ui: &Ui, project: &ProjectSummary, footer: Rect, now_ms: u64) {
    let name_font = theme::medium(theme::UI_LG);
    let name = truncated(ui, &project.name, name_font, theme::text_primary(), footer.width());
    ui.painter().galley(pos2(footer.left(), footer.top() + NAME_TOP), name, theme::text_primary());
    let meta_y = footer.top() + META_TOP;
    let status_end = status_label(ui, pos2(footer.left(), meta_y), project);
    let changed = match &project.changed {
        Some(stamp) => format!("Edited {}", changed_label(stamp.at_ms, now_ms).to_lowercase()),
        None => "Not edited yet".to_owned(),
    };
    let changed_left = status_end + META_GAP;
    let changed_width = (footer.right() - changed_left).max(0.0);
    let font = theme::regular(theme::UI_SM);
    let changed = truncated(ui, &changed, font, theme::text_secondary(), changed_width);
    ui.painter().galley(pos2(changed_left, meta_y - changed.size().y * 0.5), changed, theme::text_secondary());
}

/// A status dot and its name, vertically centred on `at.y`. Returns the x where it ends.
pub(super) fn status_label(ui: &Ui, at: Pos2, project: &ProjectSummary) -> f32 {
    let painter = ui.painter();
    painter.circle_filled(pos2(at.x + STATUS_DOT_RADIUS, at.y), STATUS_DOT_RADIUS, status_color(project.status));
    let font = theme::regular(theme::UI_SM);
    let label = painter.layout_no_wrap(project.status.label().to_owned(), font, theme::text_secondary());
    let text_left = at.x + STATUS_TEXT_GAP + STATUS_DOT_RADIUS;
    let end = text_left + label.size().x;
    painter.galley(pos2(text_left, at.y - label.size().y * 0.5), label, theme::text_secondary());
    end
}

/// The "New project" tile first in the grid (pen H-02): a dashed box the size of a thumbnail, then a hint.
pub(super) fn new_project_tile(ui: &mut Ui, width: f32) -> Response {
    let thumb_height = (width * THUMB_ASPECT).round();
    let (rect, response) = ui.allocate_exact_size(vec2(width, thumb_height + CARD_FOOTER_HEIGHT), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let thumb = Rect::from_min_size(rect.min, vec2(width, thumb_height));
    let is_hovered = response.hovered();
    if is_hovered {
        ui.painter().rect_filled(thumb, THUMB_RADIUS, theme::bg_hover());
    }
    let color = if is_hovered { theme::border_strong() } else { theme::border() };
    paint_dashed_outline(ui.painter(), thumb.shrink(0.5), Stroke::new(1.0, color));
    widgets::focus_ring(ui, &response, thumb, THUMB_RADIUS);
    let label = "New project";
    let font = theme::medium(theme::UI_MD);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, theme::text_primary());
    let block_height = TILE_ICON_SIZE + 8.0 + galley.size().y;
    let icon_rect =
        Rect::from_center_size(pos2(thumb.center().x, thumb.center().y - block_height / 2.0 + TILE_ICON_SIZE / 2.0), Vec2::splat(TILE_ICON_SIZE));
    icons::paint(ui.painter(), icon_rect, Icon::FilePlus, theme::icon_default());
    let text_pos = pos2(thumb.center().x - galley.size().x / 2.0, icon_rect.bottom() + 8.0);
    ui.painter().galley(text_pos, galley, theme::text_primary());
    let hint_pos = pos2(thumb.left(), thumb.bottom() + NAME_TOP);
    let hint_font = theme::regular(theme::UI_SM);
    ui.painter().text(hint_pos, Align2::LEFT_TOP, "Empty or from a template", hint_font, theme::text_secondary());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    response
}

/// A dashed rectangle along `rect`'s edges.
fn paint_dashed_outline(painter: &egui::Painter, rect: Rect, stroke: Stroke) {
    let corners = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom(), rect.left_top()];
    painter.extend(Shape::dashed_line(&corners, stroke, DASH_LENGTH, DASH_GAP));
}

/// How a template tile shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TileLook {
    /// Picture, name and description (H-01, D-01, the Templates section).
    Card,
    /// Picture, then a radio and the name; `is_selected` rings it in the accent (H-05's starting points).
    Choice { is_selected: bool },
}

/// One template tile `size` big. `entry` `None` is the empty starting point ("Empty", a dashed box with a plus).
pub(super) fn template_tile(
    ui: &mut Ui,
    media: &mut MediaCache,
    entry: Option<&ShelfEntry>,
    size: Vec2,
    look: TileLook,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let is_selected = look == TileLook::Choice { is_selected: true };
    let fill = if is_selected { theme::accent_subtle() } else { theme::bg_panel() };
    let painter = ui.painter();
    painter.rect_filled(rect, THUMB_RADIUS, fill);
    let border = match (is_selected, response.hovered()) {
        (true, _) => Stroke::new(2.0, theme::accent()),
        (false, true) => Stroke::new(1.0, theme::border_strong()),
        (false, false) => Stroke::new(1.0, theme::border()),
    };
    painter.rect_stroke(rect, THUMB_RADIUS, border, StrokeKind::Inside);
    widgets::focus_ring(ui, &response, rect, THUMB_RADIUS);
    let footer_height = match look {
        TileLook::Card => TILE_FOOTER_HEIGHT,
        TileLook::Choice { .. } => CHOICE_FOOTER_HEIGHT,
    };
    let picture = Rect::from_min_max(rect.min + Vec2::splat(TILE_INSET), pos2(rect.right() - TILE_INSET, rect.bottom() - footer_height));
    let preview = entry.and_then(|entry| entry.preview.as_ref());
    match (entry, preview) {
        (None, _) => {
            ui.painter().rect_filled(picture, theme::RADIUS_MD, theme::bg_canvas());
            paint_dashed_outline(ui.painter(), picture.shrink(0.5), Stroke::new(1.0, theme::border_strong()));
            let plus = Rect::from_center_size(picture.center(), Vec2::splat(TILE_ICON_SIZE));
            icons::paint(ui.painter(), plus, Icon::Plus, theme::icon_secondary());
        }
        (Some(_), Some(doc)) => {
            ui.painter().rect_filled(picture, theme::RADIUS_MD, theme::bg_canvas());
            paint_board_cards(ui, media, picture.shrink(THUMB_PADDING / 2.0), doc);
        }
        (Some(_), None) => {
            ui.painter().rect_filled(picture, theme::RADIUS_MD, theme::bg_canvas());
        }
    }
    let name = entry.map_or("Empty", |entry| entry.summary.name.as_str());
    let footer = Rect::from_min_max(pos2(rect.left() + TILE_INSET + 4.0, picture.bottom()), rect.max - vec2(TILE_INSET, 0.0));
    match look {
        TileLook::Card => {
            let description = entry.map_or("", |entry| entry.summary.description.as_str());
            paint_card_footer(ui, footer, name, description);
        }
        TileLook::Choice { is_selected } => paint_choice_footer(ui, footer, name, is_selected),
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, is_selected, name));
    response
}

fn paint_card_footer(ui: &Ui, footer: Rect, name: &str, description: &str) {
    let width = footer.width();
    let name = truncated(ui, name, theme::semibold(theme::UI_MD), theme::text_primary(), width);
    let name_height = name.size().y;
    ui.painter().galley(pos2(footer.left(), footer.top() + 8.0), name, theme::text_primary());
    let description = truncated(ui, description, theme::regular(theme::UI_SM), theme::text_secondary(), width);
    ui.painter().galley(pos2(footer.left(), footer.top() + 8.0 + name_height), description, theme::text_secondary());
}

fn paint_choice_footer(ui: &Ui, footer: Rect, name: &str, is_selected: bool) {
    let center = pos2(footer.left() + 7.0, footer.center().y);
    let painter = ui.painter();
    if is_selected {
        painter.circle_filled(center, 7.0, theme::accent());
        painter.circle_filled(center, 3.0, theme::icon_on_accent());
    } else {
        painter.circle(center, 6.5, theme::bg_panel(), Stroke::new(1.0, theme::border_strong()));
    }
    let left = center.x + 7.0 + 8.0;
    let name = truncated(ui, name, theme::regular(theme::UI_MD), theme::text_primary(), footer.right() - left);
    ui.painter().galley(pos2(left, footer.center().y - name.size().y / 2.0), name, theme::text_primary());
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
    if let Some(cover) = cover
        && take_image_budget(ui.ctx(), 1) == 1
    {
        let kind = fc_core::assets::detect_kind(std::path::Path::new(cover), &[]).unwrap_or(MediaKind::Image);
        // A still: a GIF cover shows its first frame, so an idle Home doesn't repaint.
        match media.still_sized(ui.ctx(), cover, kind, display_px) {
            MediaFrame::Ready { texture, size } => {
                paint_image_filling(ui, texture, size, rect, THUMB_RADIUS);
                return;
            }
            MediaFrame::Loading => {
                widgets::paint_skeleton(painter, rect, THUMB_RADIUS);
                return;
            }
            // A cover that can't be read falls back to the thumbnail.
            MediaFrame::Failed(_) => {}
        }
    }
    // ponytail: the root board is drawn from its cards here each frame (culled, capped); swap in the cached board
    // thumbnail of the boards area (DR2) once it exists, and keep this as its fallback while it renders.
    let has_cards = doc.is_some_and(|doc| !doc.items.is_empty());
    match doc {
        Some(doc) if has_cards => paint_board_cards(ui, media, rect.shrink(THUMB_PADDING), doc),
        _ => {
            let icon = Rect::from_center_size(rect.center(), Vec2::splat(TILE_ICON_SIZE));
            icons::paint(painter, icon, Icon::SquaresFour, theme::icon_secondary());
        }
    }
}

/// Takes up to `wanted` images from this frame's [`HOME_MAX_IMAGES`]; returns how many were granted. Counted per
/// pass, so a second layout pass in the same frame gets the whole budget again.
fn take_image_budget(ctx: &egui::Context, wanted: usize) -> usize {
    let frame = ctx.cumulative_pass_nr();
    let memory = egui::Id::unique(HOME_IMAGES_MEMORY);
    let (counted_frame, used): (u64, usize) = ctx.data(|data| data.get_temp(memory)).unwrap_or_default();
    let used = if counted_frame == frame { used } else { 0 };
    let granted = wanted.min(HOME_MAX_IMAGES.saturating_sub(used));
    ctx.data_mut(|data| data.insert_temp(memory, (frame, used + granted)));
    granted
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

/// The board's top-level cards as blocks scaled into `area`; its largest images drawn as images.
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
    let granted = take_image_budget(ui.ctx(), largest_images.len());
    largest_images.truncate(granted);
    let pixels_per_point = ui.ctx().pixels_per_point();
    let block_stroke = Stroke::new(1.0, theme::border());
    for (index, (card_box, still)) in cards.iter().enumerate() {
        let screen = to_screen(card_box);
        let image = still.filter(|_| largest_images.contains(&index));
        let frame = image.map(|asset| {
            let display_px = screen.width().max(screen.height()) * pixels_per_point;
            media.still_sized(ui.ctx(), asset, MediaKind::Image, display_px)
        });
        match frame {
            Some(MediaFrame::Ready { texture, size }) => paint_image_filling(ui, texture, size, screen, 2),
            Some(MediaFrame::Loading) => widgets::paint_skeleton(ui.painter(), screen, 2),
            Some(MediaFrame::Failed(_)) | None => {
                ui.painter().rect(screen, CornerRadius::same(2), theme::bg_panel(), block_stroke, StrokeKind::Inside);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_thumbnails_of_one_frame_share_one_image_budget_and_the_next_frame_gets_it_again() {
        let ctx = egui::Context::default();
        let mut granted_per_frame = Vec::new();
        for _ in 0..2 {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                let cards = HOME_MAX_IMAGES / THUMB_MAX_IMAGES + 3;
                let granted: usize = (0..cards).map(|_| take_image_budget(ui.ctx(), THUMB_MAX_IMAGES)).sum();
                granted_per_frame.push(granted);
            });
            output.textures_delta.clear();
        }
        assert_eq!(granted_per_frame, vec![HOME_MAX_IMAGES, HOME_MAX_IMAGES]);
    }
}

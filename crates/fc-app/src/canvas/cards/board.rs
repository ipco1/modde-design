//! Board card (DR2.2) and board shortcut (DR2.4): a card that opens a board. It shows a thumbnail of the board's
//! cards (images drawn small, DR2.2.8), the board's icon on a chip of its colour (DR2.2.3–DR2.2.5), its name and
//! what it holds by sort ("1 board, 7 cards, 1 doc", DR2.2.2). A board card's name is the board's name, renamed
//! when editing ends. A shortcut carries a link badge, and reads as broken once its board is deleted.
//!
//! Per frame the card reads only the board it opens, and only while it is on screen (the canvas culls first); the
//! thumbnail draws at most `THUMB_MAX_CARDS` cards and decodes at most `THUMB_MAX_IMAGES` images at the size they
//! cover on screen.

use super::{Card, CardPaint, CardView, DoubleClick};
use crate::boards::{self, BoardRequest, IconStyle};
use crate::canvas::Field;
use crate::canvas::editor::{EditTarget, EditorSpec};
use crate::canvas::paint::{Anchor, CARD_RADIUS, Fonts, Geo, Line, MUTED, card, radius};
use crate::media::{MediaCache, MediaFrame};
use crate::theme::{self, color, vec};
use eframe::egui::{self, Color32, Painter, Rect, Vec2, vec2};
use fc_core::board_icon::{self, ShownIcon};
use fc_core::board_info::BoardSummary;
use fc_core::board_settings::Background;
use fc_core::color::palette::Theme;
use fc_core::{Aabb, Board, BoardId, Command, Document, Item, ItemKind, MediaKind, V2};

/// Bottom area of a board card (icon, name, summary), in world units.
pub const BOARD_ROW_HEIGHT: f32 = 44.0;
/// Inset of the thumbnail from the card's edges (world units).
const THUMB_INSET: f32 = 8.0;
/// Inset of the mini cards inside the thumbnail (world units).
const THUMB_PADDING: f32 = 8.0;
/// At most this many cards are drawn in the thumbnail, so a huge board costs the same as a full one.
const THUMB_MAX_CARDS: usize = 200;
/// At most this many images are drawn as pictures in one thumbnail; the rest stay grey blocks.
// ponytail: 8 images per card × 30 board cards on screen decode 240 images at 128 px, about 16 MB of textures.
const THUMB_MAX_IMAGES: usize = 8;
/// Images draw as pictures once the thumbnail covers this many screen points; smaller, they're grey blocks.
const THUMB_MIN_IMAGE_SIDE: f32 = 48.0;
/// The thumbnail shows at least this much of the board (world units), so one note doesn't fill it.
const THUMB_MIN_SPAN: Vec2 = vec2(960.0, 640.0);
/// Where the name and summary start (world units), right of the icon.
const TEXT_X: f32 = 40.0;
const ICON_X: f32 = 22.0;
const ICON_SIZE: f32 = 20.0;
const NAME_FONT: f32 = 13.0;
const SUMMARY_FONT: f32 = 11.0;
/// Middle of the name and the summary lines, from the top of the bottom area (world units).
const NAME_MID: f32 = 15.0;
const SUMMARY_MID: f32 = 31.0;
/// The shortcut badge in the thumbnail's top-left corner (world units).
const BADGE_SIZE: f32 = 20.0;
const BADGE_ICON: f32 = 12.0;

pub struct BoardCard;

/// What the card shows about the board it opens.
struct Target<'a> {
    board: &'a Board,
    /// The board's items, or `None` when it is the board on screen (its copy in the workspace is stale).
    doc: Option<&'a Document>,
}

impl Card for BoardCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        let (board, is_shortcut) = match &view.item.kind {
            ItemKind::BoardRef { board } => (*board, false),
            ItemKind::BoardShortcut { board } => (*board, true),
            _ => return None,
        };
        let target = paint.ws.board(board).map(|found| Target {
            board: found,
            doc: if board == paint.board { None } else { Some(&found.doc) },
        });
        let painter = paint.painter;
        let geo = view.geo;
        card(painter, geo, color(view.item.style.fill, 1.0));
        paint_thumbnail(painter, paint.media, geo, target.as_ref());
        if is_shortcut {
            paint_shortcut_badge(painter, geo);
        }
        paint_bottom(painter, paint, view, target.as_ref());
        None
    }

    fn outline_radius(&self) -> f32 {
        CARD_RADIUS
    }

    fn double_click(&self, item: &Item, local: V2, size: V2) -> DoubleClick {
        match item.kind {
            // The name area renames; the rest of the card opens the board.
            ItemKind::BoardRef { board } if local.y <= size.y - BOARD_ROW_HEIGHT => DoubleClick::OpenBoard(board),
            ItemKind::BoardRef { .. } => DoubleClick::Edit(Field::Title),
            // A shortcut shows the board's name, renamed where the board lives.
            ItemKind::BoardShortcut { board } => DoubleClick::OpenBoard(board),
            _ => DoubleClick::Nothing,
        }
    }

    fn editor(&self, item: &Item, _field: Field, size: V2) -> Option<EditorSpec> {
        let ItemKind::BoardRef { .. } = item.kind else { return None };
        let top = size.y - BOARD_ROW_HEIGHT + NAME_MID - 10.0;
        Some(EditorSpec {
            text: item.name.clone(),
            target: EditTarget::BoardName,
            min: vec2(TEXT_X, top),
            size: vec2(size.x - TEXT_X - 12.0, 20.0),
            font_size: NAME_FONT,
            is_multiline: false,
            is_strong: true,
        })
    }

    fn inspector(&self, ui: &mut egui::Ui, item: &Item, _board: BoardId, _edits: &mut Vec<Command>) {
        let (board, is_shortcut) = match item.kind {
            ItemKind::BoardRef { board } => (board, false),
            ItemKind::BoardShortcut { board } => (board, true),
            _ => return,
        };
        let hint = if is_shortcut {
            "A shortcut to a board that lives elsewhere. Double-click to open it."
        } else {
            "Double-click the card to open this board."
        };
        ui.label(egui::RichText::new(hint).color(theme::text_secondary()));
        ui.horizontal_wrapped(|ui| {
            let entries = [
                ("Settings…", BoardRequest::OpenSettings(board)),
                ("Icon…", BoardRequest::OpenIconPicker(board)),
                ("Copy link", BoardRequest::CopyLink(board)),
            ];
            for (label, board_request) in entries {
                if ui.button(label).clicked() {
                    boards::request(ui.ctx(), board_request);
                }
            }
        });
    }
}

/// The grey thumbnail area: the board's cards as tiny blocks (images as pictures), or a broken shortcut's note.
fn paint_thumbnail(painter: &Painter, media: &mut MediaCache, geo: &Geo, target: Option<&Target<'_>>) {
    let thumb_min = Vec2::splat(THUMB_INSET);
    let thumb = vec2(geo.size.x - THUMB_INSET * 2.0, (geo.size.y - THUMB_INSET - BOARD_ROW_HEIGHT).max(1.0));
    let fill = target.map_or(theme::bg_canvas(), |target| background_fill(target.board));
    geo.fill(painter, thumb_min, thumb, radius(6.0 * geo.scale), fill);
    let Some(target) = target else { return };
    let Some(doc) = target.doc else { return };
    let boxes: Vec<(&Item, Aabb)> = doc
        .items
        .iter()
        .filter(|item| !matches!(item.kind, ItemKind::Drawing(_) | ItemKind::Path { .. }))
        .take(THUMB_MAX_CARDS)
        .map(|item| (item, item.transform.aabb()))
        .collect();
    let Some(bounds) = boxes.iter().map(|(_, bounds)| *bounds).reduce(union) else { return };
    let inner = thumb - Vec2::splat(THUMB_PADDING * 2.0);
    let span = vec(bounds.max - bounds.min).max(Vec2::splat(1.0));
    let shown_span = span.max(THUMB_MIN_SPAN);
    let scale = (inner.x / shown_span.x).min(inner.y / shown_span.y);
    let offset = thumb_min + Vec2::splat(THUMB_PADDING) + (inner - span * scale) * 0.5;
    let shows_images = thumb.max_elem() * geo.scale >= THUMB_MIN_IMAGE_SIDE;
    let mut images_left = THUMB_MAX_IMAGES;
    for (item, card_box) in &boxes {
        let min = offset + vec(card_box.min - bounds.min) * scale;
        let size = (vec(card_box.max - card_box.min) * scale).max(Vec2::splat(1.0));
        let image = match &item.kind {
            ItemKind::Media { asset, media: kind @ (MediaKind::Image | MediaKind::Gif) } => Some((asset, *kind)),
            _ => None,
        };
        if let Some((asset, kind)) = image
            && shows_images
            && images_left > 0
        {
            images_left -= 1;
            let rect = geo.sub(min, size);
            let display_px = rect.size().max_elem() * painter.pixels_per_point();
            let frame = media.frame_sized(painter.ctx(), asset, kind, false, false, display_px);
            if let MediaFrame::Ready { texture, .. } = frame {
                let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                painter.image(texture, rect, uv, Color32::WHITE.gamma_multiply(geo.opacity));
                continue;
            }
        }
        let block = match item.kind {
            ItemKind::Wall { .. } => theme::bg_wall(),
            ItemKind::Media { .. } => theme::bg_pressed(),
            _ => Color32::WHITE,
        };
        geo.fill(painter, min, size, radius(2.0 * geo.scale), block);
    }
}

/// The thumbnail's backdrop: the board's background colour, or the canvas grey.
fn background_fill(board: &Board) -> Color32 {
    match &board.settings.background {
        // ponytail: project colours aren't reachable from here, so a project background colour reads as its default.
        Background::Color { color: choice } => theme::color(choice.fill(Theme::Light, &[]), 1.0),
        Background::Default | Background::Image { .. } => theme::bg_canvas(),
    }
}

fn union(a: Aabb, b: Aabb) -> Aabb {
    Aabb { min: a.min.min(b.min), max: a.max.max(b.max) }
}

/// A white chip with a link icon in the thumbnail's top-left corner.
fn paint_shortcut_badge(painter: &Painter, geo: &Geo) {
    let min = Vec2::splat(THUMB_INSET + 6.0);
    let outline = Vec2::splat(1.0);
    geo.fill(painter, min - outline, Vec2::splat(BADGE_SIZE) + outline * 2.0, radius(7.0 * geo.scale), theme::border_strong());
    geo.fill(painter, min, Vec2::splat(BADGE_SIZE), radius(6.0 * geo.scale), Color32::WHITE);
    geo.icon(painter, crate::icons::Icon::Link, min + Vec2::splat(BADGE_SIZE * 0.5), BADGE_ICON, MUTED);
}

/// The icon, the name and the summary under the thumbnail.
fn paint_bottom(painter: &Painter, paint: &mut CardPaint<'_>, view: &CardView<'_>, target: Option<&Target<'_>>) {
    let geo = view.geo;
    let fonts: &Fonts = paint.fonts;
    let row_top = geo.size.y - BOARD_ROW_HEIGHT;
    let icon_center = vec2(ICON_X, row_top + BOARD_ROW_HEIGHT * 0.5);
    let icon_side = ICON_SIZE * geo.scale;
    if icon_side >= 6.0 {
        let (shown, accent) = match target {
            Some(target) => {
                let settings = &target.board.settings;
                let shown = board_icon::resolve(&settings.icon, &target.board.name, target.board.kind);
                let project = &paint.ws.project_info(target.board.id).colors;
                (shown, settings.color.map(|choice| choice.fill(Theme::Light, project)))
            }
            None => (ShownIcon::Kind { kind: fc_core::BoardKind::Board }, None),
        };
        let style = IconStyle { accent, ink: MUTED, opacity: geo.opacity };
        let rect = Rect::from_center_size(geo.at(icon_center), Vec2::splat(icon_side));
        boards::paint_icon(painter, paint.media, rect, &shown, &style);
    }
    if !geo.shows_text(NAME_FONT) {
        return;
    }
    let max_width = geo.size.x - TEXT_X - 12.0;
    if view.editing != Some(Field::Title) {
        let (name, name_color) = match target {
            Some(target) => (target.board.name.as_str(), color(view.item.style.text_color, 1.0)),
            None => ("Missing board", theme::text_secondary()),
        };
        let line = Line { text: name, font: fonts.strong(NAME_FONT), color: name_color };
        geo.line_mid(painter, line, vec2(TEXT_X, row_top + NAME_MID), max_width, Anchor::Start);
    }
    let summary = match target {
        Some(Target { doc: Some(doc), .. }) => BoardSummary::of_doc(doc).text(),
        Some(Target { doc: None, .. }) => "Open now".to_owned(),
        None => "Its board was deleted".to_owned(),
    };
    let line = Line { text: &summary, font: fonts.regular(SUMMARY_FONT), color: theme::text_secondary() };
    geo.line_mid(painter, line, vec2(TEXT_X, row_top + SUMMARY_MID), max_width, Anchor::Start);
}

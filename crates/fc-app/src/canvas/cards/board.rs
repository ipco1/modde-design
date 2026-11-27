//! Board card (DR2.2) and board shortcut (DR2.4), as `Card/Board` in `04 · Componentes Draft`: a tile, then the
//! board's name and what it holds by sort ("1 board, 7 cards, 1 doc", DR2.2.2) centred under it, with no card
//! behind. An empty board's tile is its icon on a square of its colour (DR2.2.3–DR2.2.5); a board with content
//! shows a thumbnail of its cards (images drawn small, DR2.2.8) with the icon chip in a corner. A board card's name
//! is the board's name, renamed when editing ends. A shortcut carries a link badge, and reads as broken once its
//! board is deleted. Hover draws a dashed outline (`overlays.rs`).
//!
//! Per frame the card reads only the board it opens, and only while it is on screen (the canvas culls first); the
//! thumbnail draws at most `THUMB_MAX_CARDS` cards and decodes at most `THUMB_MAX_IMAGES` images at the size they
//! cover on screen.

use super::{AddEntry, Card, CardPaint, CardView, DoubleClick};
use crate::boards::{self, BoardRequest, IconStyle};
use crate::canvas::Field;
use crate::canvas::editor::{EditTarget, EditorSpec};
use crate::canvas::paint::{self, CARD_RADIUS, Fonts, Geo, Line, card_surface, radius, skeleton};
use crate::media::{MediaCache, MediaFrame};
use crate::theme::{self, vec};
use eframe::egui::{self, Color32, Painter, Rect, Stroke, StrokeKind, Vec2, epaint, vec2};
use crate::icons::Icon;
use fc_core::board_icon::{self, ShownIcon};
use fc_core::board_info::BoardSummary;
use fc_core::board_settings::Background;
use fc_core::{Aabb, Board, BoardId, Command, Document, Item, ItemKind, MediaKind, V2};

/// Bottom area of a board card (name, summary), in world units.
pub const BOARD_ROW_HEIGHT: f32 = 44.0;
/// Inset of the tile from the card's edges (world units).
const THUMB_INSET: f32 = 8.0;
/// Corner radius of the tile (world units): the pen's `radius/xl`.
const TILE_RADIUS: f32 = theme::RADIUS_XL as f32;
/// An empty board's icon square: its side, capped by the tile, and the glyph's share of it (world units).
const EMPTY_TILE: f32 = 72.0;
/// The icon chip in a thumbnail's top-left corner (world units).
const CHIP_SIZE: f32 = 24.0;
const CHIP_INSET: f32 = 8.0;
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
/// Inset of the name and summary from the card's sides (world units).
const TEXT_INSET: f32 = 8.0;
const NAME_FONT: f32 = 14.0;
const SUMMARY_FONT: f32 = 12.0;
/// Middle of the name and the summary lines, from the top of the bottom area (world units).
const NAME_MID: f32 = 16.0;
const SUMMARY_MID: f32 = 34.0;
/// The shortcut badge in the thumbnail's top-left corner (world units).
const BADGE_SIZE: f32 = 20.0;
const BADGE_ICON: f32 = 12.0;

pub struct BoardCard;

/// The design space entry (DR5.21): a board that opens in Design mode. The toolbar's design space button arms it.
pub const ADD: &[AddEntry] = &[AddEntry {
    label: "New design space",
    icon: Icon::PenNib,
    add: |app, point| super::super::create::add_board(app, point, fc_core::BoardKind::Design),
}];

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
        let look = TileLook::of(paint.ws, target.as_ref());
        let has_thumbnail = paint_thumbnail(painter, paint.media, geo, target.as_ref());
        if has_thumbnail {
            paint_icon_chip(paint, geo, &look);
        } else {
            paint_empty_tile(paint, geo, &look);
        }
        if is_shortcut {
            paint_shortcut_badge(painter, geo, has_thumbnail);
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
            min: vec2(TEXT_INSET, top),
            size: vec2(size.x - TEXT_INSET * 2.0, 20.0),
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

/// The tile's box (world units from the card's top-left corner): the card minus the name area.
fn tile_box(geo: &Geo) -> (Vec2, Vec2) {
    let min = Vec2::splat(THUMB_INSET);
    let size = vec2(geo.size.x - THUMB_INSET * 2.0, (geo.size.y - THUMB_INSET - BOARD_ROW_HEIGHT).max(1.0));
    (min, size)
}

/// The board's cards as tiny blocks (images as pictures) on the board's background, in the tile. Returns false
/// when there is nothing to show (an empty board, the board on screen, a broken shortcut): the tile is then the
/// board's icon.
fn paint_thumbnail(painter: &Painter, media: &mut MediaCache, geo: &Geo, target: Option<&Target<'_>>) -> bool {
    let Some(target) = target else { return false };
    let Some(doc) = target.doc else { return false };
    let (thumb_min, thumb) = tile_box(geo);
    let boxes: Vec<(&Item, Aabb)> = doc
        .items
        .iter()
        .filter(|item| !matches!(item.kind, ItemKind::Drawing(_) | ItemKind::Path { .. }))
        .take(THUMB_MAX_CARDS)
        .map(|item| (item, item.transform.aabb()))
        .collect();
    let Some(bounds) = boxes.iter().map(|(_, bounds)| *bounds).reduce(union) else { return false };
    let fill = background_fill(target.board);
    let corners = radius(TILE_RADIUS * geo.scale);
    let tile = epaint::RectShape::new(geo.sub(thumb_min, thumb), corners, fill, hairline(geo), StrokeKind::Inside);
    painter.add(tile.with_angle(geo.rotation));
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
            ItemKind::Media { .. } => skeleton(),
            _ => theme::color(paint::surface(item.style.fill), 1.0),
        };
        geo.fill(painter, min, size, radius(2.0 * geo.scale), block);
    }
    true
}

/// The hairline around a tile, so a white tile reads on a white board.
fn hairline(geo: &Geo) -> Stroke {
    Stroke::new(1.0, theme::border_subtle().gamma_multiply(geo.opacity))
}

/// What the tile shows of the board: its icon and its colour.
struct TileLook {
    icon: ShownIcon,
    /// The board's colour as painted in the active theme, `None` for a neutral board.
    accent: Option<fc_core::Rgba>,
}

impl TileLook {
    fn of(ws: &fc_core::Workspace, target: Option<&Target<'_>>) -> Self {
        let Some(target) = target else {
            return TileLook { icon: ShownIcon::Kind { kind: fc_core::BoardKind::Board }, accent: None };
        };
        let settings = &target.board.settings;
        let icon = board_icon::resolve(&settings.icon, &target.board.name, target.board.kind);
        let project = &ws.project_info(target.board.id).colors;
        let accent = settings.color.map(|choice| choice.fill(paint::content_theme(), project));
        TileLook { icon, accent }
    }
}

/// An empty board's tile (the pen's `Card/Board`): the icon on a square of the board's colour, centred in the tile;
/// a neutral board's square is the card surface with a hairline.
fn paint_empty_tile(paint: &mut CardPaint<'_>, geo: &Geo, look: &TileLook) {
    let painter = paint.painter;
    let (tile_min, tile) = tile_box(geo);
    let side = EMPTY_TILE.min(tile.x).min(tile.y);
    let min = tile_min + (tile - Vec2::splat(side)) * 0.5;
    if look.accent.is_none() {
        let corners = radius(TILE_RADIUS * geo.scale);
        let square = epaint::RectShape::new(
            geo.sub(min, Vec2::splat(side)),
            corners,
            card_surface(),
            hairline(geo),
            StrokeKind::Inside,
        );
        painter.add(square.with_angle(geo.rotation));
    }
    let rect = geo.sub(min, Vec2::splat(side));
    if rect.width() < MIN_ICON_SIDE {
        return;
    }
    let style = IconStyle { accent: look.accent, ink: theme::icon_default(), opacity: geo.opacity };
    let glyph = if look.accent.is_some() { rect } else { rect.shrink(rect.width() * NEUTRAL_GLYPH_MARGIN) };
    boards::paint_icon(painter, paint.media, glyph, &look.icon, &style);
}

/// The board's icon as a small chip in the thumbnail's top-left corner.
fn paint_icon_chip(paint: &mut CardPaint<'_>, geo: &Geo, look: &TileLook) {
    let min = Vec2::splat(THUMB_INSET + CHIP_INSET);
    let rect = geo.sub(min, Vec2::splat(CHIP_SIZE));
    if rect.width() < MIN_ICON_SIDE {
        return;
    }
    if look.accent.is_none() {
        let corners = radius(f32::from(theme::RADIUS_MD) * geo.scale);
        geo.fill(paint.painter, min, Vec2::splat(CHIP_SIZE), corners, card_surface());
    }
    let style = IconStyle { accent: look.accent, ink: theme::icon_default(), opacity: geo.opacity };
    let glyph = if look.accent.is_some() { rect } else { rect.shrink(rect.width() * NEUTRAL_GLYPH_MARGIN) };
    boards::paint_icon(paint.painter, paint.media, glyph, &look.icon, &style);
}

/// Icons smaller than this on screen (points) are not drawn.
const MIN_ICON_SIDE: f32 = 6.0;
/// A neutral icon has no chip of its own; its glyph keeps this share of the square free on each side.
const NEUTRAL_GLYPH_MARGIN: f32 = 0.28;

/// The thumbnail's backdrop: the board's background colour, or the canvas grey.
fn background_fill(board: &Board) -> Color32 {
    match &board.settings.background {
        // ponytail: project colours aren't reachable from here, so a project background colour reads as its default.
        Background::Color { color: choice } => theme::color(choice.fill(paint::content_theme(), &[]), 1.0),
        Background::Default | Background::Image { .. } => theme::bg_canvas(),
    }
}

fn union(a: Aabb, b: Aabb) -> Aabb {
    Aabb { min: a.min.min(b.min), max: a.max.max(b.max) }
}

/// A chip with a link icon in the tile's top-right corner (top-left is the icon chip on a thumbnail).
fn paint_shortcut_badge(painter: &Painter, geo: &Geo, has_thumbnail: bool) {
    let (tile_min, tile) = tile_box(geo);
    let min = if has_thumbnail {
        vec2(tile_min.x + tile.x - CHIP_INSET - BADGE_SIZE, tile_min.y + CHIP_INSET)
    } else {
        tile_min + Vec2::splat(CHIP_INSET)
    };
    let corners = radius(f32::from(theme::RADIUS_MD) * geo.scale);
    let badge = epaint::RectShape::new(
        geo.sub(min, Vec2::splat(BADGE_SIZE)),
        corners,
        card_surface(),
        hairline(geo),
        StrokeKind::Inside,
    );
    painter.add(badge.with_angle(geo.rotation));
    geo.icon(
        painter,
        crate::icons::Icon::Link,
        min + Vec2::splat(BADGE_SIZE * 0.5),
        BADGE_ICON,
        theme::icon_secondary(),
    );
}

/// The name and the summary, centred under the tile.
fn paint_bottom(painter: &Painter, paint: &mut CardPaint<'_>, view: &CardView<'_>, target: Option<&Target<'_>>) {
    let geo = view.geo;
    let fonts: &Fonts = paint.fonts;
    if !geo.shows_text(SUMMARY_FONT) {
        return;
    }
    let row_top = geo.size.y - BOARD_ROW_HEIGHT;
    let max_width = geo.size.x - TEXT_INSET * 2.0;
    let center_x = geo.size.x * 0.5;
    if view.editing != Some(Field::Title) {
        let (name, name_color) = match target {
            Some(target) => (target.board.name.as_str(), theme::text_primary()),
            None => ("Missing board", theme::text_secondary()),
        };
        paint_centered(
            painter,
            geo,
            Line { text: name, font: fonts.strong(NAME_FONT), color: name_color },
            center_x,
            row_top + NAME_MID,
            max_width,
        );
    }
    let is_design_space = target.is_some_and(|target| target.board.kind == fc_core::BoardKind::Design);
    if is_design_space {
        // A design space says what a double-click does instead of counting its layers.
        let line = Line { text: "Open in Design", font: fonts.strong(SUMMARY_FONT), color: theme::accent_text() };
        paint_centered(painter, geo, line, center_x, row_top + SUMMARY_MID, max_width);
        return;
    }
    let summary = match target {
        Some(Target { doc: Some(doc), .. }) => BoardSummary::of_doc(doc).text(),
        Some(Target { doc: None, .. }) => "Open now".to_owned(),
        None => "Its board was deleted".to_owned(),
    };
    let line = Line { text: &summary, font: fonts.regular(SUMMARY_FONT), color: theme::text_secondary() };
    paint_centered(painter, geo, line, center_x, row_top + SUMMARY_MID, max_width);
}

/// One line centred on local `center_x`, its middle at `middle_y`, cut at `max_width` (world units).
fn paint_centered(painter: &Painter, geo: &Geo, line: Line<'_>, center_x: f32, middle_y: f32, max_width: f32) {
    let galley = geo.galley(painter, line.text, line.font, line.color, max_width);
    let size = galley.size() / geo.scale;
    let min = vec2(center_x - size.x * 0.5, middle_y - size.y * 0.5);
    painter.add(epaint::TextShape::new(geo.at(min), galley, line.color).with_angle(geo.rotation));
}

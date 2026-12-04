//! Board card (DR2.2) and board shortcut (DR2.4), as `Card/Board` in `04 · Componentes Draft`: a tile, then the
//! board's name and what it holds by sort ("1 board, 7 cards, 1 doc", DR2.2.2) centred under it, with no card
//! behind. An empty board's tile is its icon on a square of its colour (DR2.2.3–DR2.2.5); a board with content
//! shows a thumbnail of its cards (images drawn small, DR2.2.8) with the icon chip in a corner. A board card's name
//! is the board's name, renamed when editing ends. A shortcut carries a link badge, and reads as broken once its
//! board is deleted. Hover draws a dashed outline (`overlays.rs`).
//!
//! A design space's card (DR5.21, pen `Card/DesignSpace`, 280 × 226) is a card of its own: on top the preview, the
//! Design renderer's picture of the space's screens, its cover frame or all its layers (`media/space_preview.rs`,
//! rendered off the UI thread and redrawn when the space changes, with an "Updating" badge meanwhile); under it the
//! body, the Design mark, the space's name and "3 screens · edited 5 min ago". An empty space shows the Design mark
//! on the canvas grey and "Empty" (`Card/DesignSpace/empty`, DR5.21.3). Hover darkens the preview and offers "Open in
//! Design". A shortcut whose board is in the trash fades, says when it was deleted and has a Restore button
//! (`Card/DesignSpace/deleted`, DR5.21.9) that sends the trash window's command (`trash_restore`).
//!
//! Per frame the card reads only the board it opens, and only while it is on screen (the canvas culls first). The
//! thumbnail is the board's cached layout (`media/board_thumbnail.rs`, at most 200 cards, rebuilt when the board
//! changes); it decodes at most `THUMB_MAX_IMAGES` images, the largest, at the size they cover on screen.

use super::{AddEntry, Card, CardPaint, CardView, DoubleClick};
use crate::boards::{self, BoardRequest, IconStyle};
use crate::canvas::Field;
use crate::canvas::editor::{EditTarget, EditorSpec};
use crate::canvas::paint::{self, Anchor, CARD_RADIUS, Fonts, Geo, Line, card_surface, radius, skeleton};
use crate::media::board_thumbnail::ThumbLook;
use crate::media::space_preview::{ContentKey, SpacePicture, SpaceRequest};
use crate::media::{MediaCache, MediaFrame};
use crate::theme;
use eframe::egui::{self, Color32, Painter, Rect, Stroke, StrokeKind, Vec2, epaint, vec2};
use crate::icons::Icon;
use fc_core::board_icon::{self, ShownIcon};
use fc_core::board_info::BoardSummary;
use fc_core::board_settings::Background;
use fc_core::ids::TrashId;
use fc_core::trash::{TrashCommand, TrashRestore, Trashed};
use fc_core::{Board, BoardId, Command, Document, Item, ItemKind, V2};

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
/// At most this many images are drawn as pictures in one thumbnail; the rest stay grey blocks.
// ponytail: 8 images per card × 30 board cards on screen decode 240 images at 128 px, about 16 MB of textures.
const THUMB_MAX_IMAGES: usize = 8;
/// Corner radius of a thumbnail's blocks (world units).
const BLOCK_RADIUS: f32 = 2.0;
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
/// An empty design space's Design mark, centred in the tile (world units; pen `Card/DesignSpace/empty`: 24).
const EMPTY_SPACE_ICON: f32 = 24.0;
/// A deleted board's card is drawn at this opacity (pen `Card/DesignSpace/deleted`: 55 %).
const DELETED_OPACITY: f32 = 0.55;
/// The Restore button: the kit's small secondary button (height, side padding, label size; world units).
const RESTORE_HEIGHT: f32 = crate::widgets::BUTTON_HEIGHT_SM;
const RESTORE_PADDING_X: f32 = 8.0;
const RESTORE_FONT: f32 = 12.0;
/// Gap between the Restore button and the card's right edge, and between the button and the text (world units).
const RESTORE_GAP: f32 = 8.0;

/// A design space card's body under the preview (pen `Card/DesignSpace` Body: 56 high, 12 padding), in world units.
const SPACE_BODY_HEIGHT: f32 = 56.0;
const SPACE_BODY_PADDING: f32 = 12.0;
/// The Design mark's square in the body (28, radius 6, a 16 px icon) and the text after it (x = 48).
const SPACE_MARK_SIDE: f32 = 28.0;
const SPACE_MARK_RADIUS: f32 = 6.0;
const SPACE_MARK_ICON: f32 = 16.0;
const SPACE_TEXT_LEFT: f32 = 48.0;
/// Name 13 semibold over the meta line 11 (their middles from the body's top).
const SPACE_NAME_FONT: f32 = 13.0;
const SPACE_META_FONT: f32 = 11.0;
const SPACE_NAME_MID: f32 = 21.0;
const SPACE_META_MID: f32 = 37.0;
/// The "Updating" badge: a 22 high pill 8 from the preview's top and 24 from its right, a 12 px icon.
const UPDATING_HEIGHT: f32 = 22.0;
const UPDATING_TOP: f32 = 8.0;
const UPDATING_RIGHT: f32 = 24.0;
const UPDATING_ICON: f32 = 12.0;
const UPDATING_PADDING_X: f32 = 8.0;
/// The hover's "Open in Design": the kit's medium primary button.
const OPEN_HEIGHT: f32 = crate::widgets::BUTTON_HEIGHT_MD;
const OPEN_PADDING_X: f32 = 12.0;
const OPEN_FONT: f32 = 13.0;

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

/// A board in the trash that a shortcut still opens: the board as it was deleted, the trash entry that brings it
/// back, and when it was deleted.
struct TrashedBoard<'a> {
    board: &'a Board,
    entry: TrashId,
    deleted_ms: u64,
}

impl<'a> TrashedBoard<'a> {
    /// The trashed board `board`, if a delete put it in the trash (with its card, or inside a deleted board).
    /// Only read for shortcuts whose board is gone, so a full trash costs nothing on a healthy board.
    fn find(ws: &'a fc_core::Workspace, board: BoardId) -> Option<Self> {
        ws.trash.iter().find_map(|entry| {
            let Trashed::Items(items) = &entry.content else { return None };
            let found = items.boards.iter().find(|trashed| trashed.id == board)?;
            Some(TrashedBoard { board: found, entry: entry.id, deleted_ms: entry.deleted.at_ms })
        })
    }
}

/// The board a board card or shortcut opens, and whether it is a shortcut.
fn opened_board(item: &Item) -> Option<(BoardId, bool)> {
    match item.kind {
        ItemKind::BoardRef { board } => Some((board, false)),
        ItemKind::BoardShortcut { board } => Some((board, true)),
        _ => None,
    }
}

impl Card for BoardCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        let (board, is_shortcut) = opened_board(view.item)?;
        let target = paint.ws.board(board).map(|found| Target {
            board: found,
            doc: if board == paint.board { None } else { Some(&found.doc) },
        });
        // Restore lives on shortcuts (`interact`); a plain board card to a deleted board keeps its old tile.
        if target.is_none()
            && is_shortcut
            && let Some(trashed) = TrashedBoard::find(paint.ws, board)
        {
            if trashed.board.kind == fc_core::BoardKind::Design {
                let target = Target { board: trashed.board, doc: Some(&trashed.board.doc) };
                let when = deleted_label(trashed.deleted_ms, fc_core::author::unix_ms_now());
                paint_space_card(paint, view, &target, is_shortcut, Some(&when));
            } else {
                paint_deleted(paint, view, &trashed);
            }
            return None;
        }
        if let Some(space) = target.as_ref().filter(|target| target.board.kind == fc_core::BoardKind::Design) {
            paint_space_card(paint, view, space, is_shortcut, None);
            return None;
        }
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

    fn interact(&self, ui: &egui::Ui, paint: &mut CardPaint<'_>, view: &CardView<'_>) {
        let Some((board, is_shortcut)) = opened_board(view.item) else { return };
        if let Some(found) = paint.ws.board(board) {
            open_button_interact(ui, paint, view, found);
            return;
        }
        if !is_shortcut {
            return;
        }
        let Some(trashed) = TrashedBoard::find(paint.ws, board) else { return };
        let row_height =
            if trashed.board.kind == fc_core::BoardKind::Design { SPACE_BODY_HEIGHT } else { BOARD_ROW_HEIGHT };
        let Some(button) = restore_button(paint, view.geo, row_height) else { return };
        let id = egui::Id::unique(("fc-board-card-restore", view.item.id));
        let response = ui
            .interact(button.rect.intersect(paint.rect), id, egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if response.clicked() {
            let restore = TrashRestore { entries: vec![trashed.entry] };
            paint.commands.push(Command::Trash(TrashCommand::Restore(restore)));
        }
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

/// The board's cards as tiny blocks (images as pictures) on the board's background, in the tile, drawn from the
/// board's cached thumbnail (`media/board_thumbnail.rs`). Returns false when there is nothing to show (an empty
/// board, the board on screen, a broken shortcut, a thumbnail still being laid out): the tile is then the board's
/// icon.
fn paint_thumbnail(painter: &Painter, media: &mut MediaCache, geo: &Geo, target: Option<&Target<'_>>) -> bool {
    let Some(target) = target else { return false };
    let Some(doc) = target.doc else { return false };
    let Some(thumbnail) = media.board_thumbnails.get(painter.ctx(), target.board, doc) else { return false };
    let (thumb_min, thumb) = tile_box(geo);
    let fill = background_fill(target.board);
    let corners = radius(TILE_RADIUS * geo.scale);
    let tile = epaint::RectShape::new(geo.sub(thumb_min, thumb), corners, fill, hairline(geo), StrokeKind::Inside);
    painter.add(tile.with_angle(geo.rotation));
    let inner = thumb - Vec2::splat(THUMB_PADDING * 2.0);
    let span = thumbnail.span;
    let shown_span = span.max(THUMB_MIN_SPAN);
    let scale = (inner.x / shown_span.x).min(inner.y / shown_span.y);
    let offset = thumb_min + Vec2::splat(THUMB_PADDING) + (inner - span * scale) * 0.5;
    let shows_images = thumb.max_elem() * geo.scale >= THUMB_MIN_IMAGE_SIDE;
    let picture_cards = &thumbnail.pictures_by_area[..thumbnail.pictures_by_area.len().min(THUMB_MAX_IMAGES)];
    let mut batch = BlockBatch::new(geo);
    for (index, card) in thumbnail.cards.iter().enumerate() {
        let min = offset + card.min * scale;
        let size = (card.size * scale).max(Vec2::splat(1.0));
        if let ThumbLook::Media { picture: Some(picture) } = &card.look
            && shows_images
            && picture_cards.contains(&index)
        {
            let rect = geo.sub(min, size);
            let display_px = rect.size().max_elem() * painter.pixels_per_point();
            let frame = media.frame_sized(painter.ctx(), &picture.asset, picture.kind, false, false, display_px);
            if let MediaFrame::Ready { texture, .. } = frame {
                // Blocks drawn so far sit under this picture.
                batch.flush(painter);
                let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                painter.image(texture, rect, uv, Color32::WHITE.gamma_multiply(geo.opacity));
                continue;
            }
        }
        let block = match &card.look {
            ThumbLook::Wall => theme::bg_wall(),
            ThumbLook::Media { .. } => skeleton(),
            ThumbLook::Card { fill } => theme::color(paint::surface(*fill), 1.0),
        };
        batch.block(painter, geo, min, size, block);
    }
    batch.flush(painter);
    true
}

/// Blocks smaller than this on screen (points) have corners too small to see, so they are drawn square.
const MAX_SQUARE_CORNER_PX: f32 = 1.5;

/// The thumbnail's blocks. A card that isn't rotated and sits at a distance draws its blocks as one mesh of plain
/// quads, which costs a fraction of 200 rounded rectangles per card; a rotated or close-up card draws each block
/// as a rounded rectangle.
struct BlockBatch {
    mesh: Option<egui::Mesh>,
}

impl BlockBatch {
    fn new(geo: &Geo) -> Self {
        let is_batched = geo.rotation == 0.0 && BLOCK_RADIUS * geo.scale <= MAX_SQUARE_CORNER_PX;
        BlockBatch { mesh: is_batched.then(egui::Mesh::default) }
    }

    fn block(&mut self, painter: &Painter, geo: &Geo, min: Vec2, size: Vec2, color: Color32) {
        match &mut self.mesh {
            Some(mesh) => mesh.add_colored_rect(geo.sub(min, size), color.gamma_multiply(geo.opacity)),
            None => geo.fill(painter, min, size, radius(BLOCK_RADIUS * geo.scale), color),
        }
    }

    /// Paints the blocks gathered so far.
    fn flush(&mut self, painter: &Painter) {
        let Some(mesh) = &mut self.mesh else { return };
        if !mesh.is_empty() {
            painter.add(egui::Shape::mesh(std::mem::take(mesh)));
        }
    }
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
fn paint_bottom(
    painter: &Painter,
    paint: &mut CardPaint<'_>,
    view: &CardView<'_>,
    target: Option<&Target<'_>>,
) {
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

/// A design space with nothing in it yet (its card shows `Card/DesignSpace/empty`). The open space reads from
/// `doc: None`, so it never counts as empty here: its card is the board on screen.
fn is_empty_design_space(target: &Target<'_>) -> bool {
    target.board.kind == fc_core::BoardKind::Design && target.doc.is_some_and(|doc| doc.items.is_empty())
}

/// A design space card's preview: the card above the body (world units from the card's top-left corner).
fn space_preview_box(geo: &Geo) -> (Vec2, Vec2) {
    (Vec2::ZERO, vec2(geo.size.x, (geo.size.y - SPACE_BODY_HEIGHT).max(1.0)))
}

/// A design space's card (pen `Card/DesignSpace`): the preview over the body. `deleted` ("Deleted 2 min ago") is set
/// for a shortcut whose space is in the trash: the card fades and the body gets Restore (`interact`).
fn paint_space_card(
    paint: &mut CardPaint<'_>,
    view: &CardView<'_>,
    target: &Target<'_>,
    is_shortcut: bool,
    deleted: Option<&str>,
) {
    let opacity = if deleted.is_some() { DELETED_OPACITY } else { 1.0 };
    let geo = &Geo { opacity: view.geo.opacity * opacity, ..*view.geo };
    paint::card(paint.painter, geo, card_surface());
    let (preview_min, preview) = space_preview_box(geo);
    let top_corners = paint::radius_top(CARD_RADIUS * geo.scale);
    geo.fill(paint.painter, preview_min, preview, top_corners, theme::bg_canvas());
    let is_empty = is_empty_design_space(target);
    if is_empty {
        geo.icon(paint.painter, Icon::BoundingBox, preview * 0.5, EMPTY_SPACE_ICON, theme::icon_disabled());
    } else if paint_space_preview(paint, geo, target) && deleted.is_none() {
        paint_updating_badge(paint, geo);
    }
    if is_shortcut {
        paint_shortcut_badge(paint.painter, geo, false);
    }
    if deleted.is_none() && paint.hovered == Some(view.item.id) {
        paint_open_overlay(paint, geo);
    }
    let meta = match deleted {
        Some(when) => when.to_owned(),
        None if is_empty => "Empty".to_owned(),
        None => match target.doc {
            Some(doc) => {
                let revision = paint.media.board_thumbnails.generation();
                let screens = screen_count(paint.painter.ctx(), target.board.id, doc, revision);
                let changed_ms = target.board.changed.as_ref().map(|stamp| stamp.at_ms);
                space_meta(screens, changed_ms, fc_core::author::unix_ms_now())
            }
            None => "Open now".to_owned(),
        },
    };
    paint_space_body(paint, view, geo, target, &meta, deleted.is_some());
}

/// The space's picture, fitted in the preview with an 8 px margin. Returns whether a newer one is on its way.
fn paint_space_preview(paint: &mut CardPaint<'_>, geo: &Geo, target: &Target<'_>) -> bool {
    let Some(doc) = target.doc else { return false };
    let (preview_min, preview) = space_preview_box(geo);
    let rect = geo.sub(preview_min, preview);
    let workspace = paint.ws;
    let request = SpaceRequest {
        space: target.board.id,
        doc,
        display_px: rect.size().max_elem() * paint.painter.pixels_per_point(),
        key: ContentKey::of(target.board, doc, paint.media.board_thumbnails.generation()),
        project_fonts: &workspace.project_info(target.board.id).fonts,
    };
    match paint.media.space_previews.picture(paint.painter.ctx(), &request) {
        SpacePicture::Ready { texture, size, is_updating } => {
            let inner = rect.shrink(THUMB_PADDING * geo.scale);
            let fit = (inner.width() / size.x.max(1.0)).min(inner.height() / size.y.max(1.0));
            let shown = Rect::from_center_size(inner.center(), size * fit);
            let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            paint.painter.image(texture, shown, uv, Color32::WHITE.gamma_multiply(geo.opacity));
            is_updating
        }
        SpacePicture::Loading => {
            paint.is_loading = true;
            false
        }
        SpacePicture::Empty | SpacePicture::Failed => false,
    }
}

/// The body: the Design mark, the space's name and the meta line (`Card/DesignSpace` Body), with Restore on a
/// deleted space.
fn paint_space_body(
    paint: &mut CardPaint<'_>,
    view: &CardView<'_>,
    geo: &Geo,
    target: &Target<'_>,
    meta: &str,
    is_deleted: bool,
) {
    let painter = paint.painter;
    let top = geo.size.y - SPACE_BODY_HEIGHT;
    let mark_min = vec2(SPACE_BODY_PADDING, top + (SPACE_BODY_HEIGHT - SPACE_MARK_SIDE) * 0.5);
    let mark_corners = radius(SPACE_MARK_RADIUS * geo.scale);
    geo.fill(painter, mark_min, Vec2::splat(SPACE_MARK_SIDE), mark_corners, theme::accent_subtle());
    let mark_center = mark_min + Vec2::splat(SPACE_MARK_SIDE * 0.5);
    geo.icon(painter, Icon::BoundingBox, mark_center, SPACE_MARK_ICON, theme::accent_text());
    if !geo.shows_text(SPACE_META_FONT) {
        return;
    }
    let button = if is_deleted { restore_button(paint, view.geo, SPACE_BODY_HEIGHT) } else { None };
    let right = button.as_ref().map_or(geo.size.x - SPACE_BODY_PADDING, |button| button.left - RESTORE_GAP);
    let max_width = (right - SPACE_TEXT_LEFT).max(1.0);
    let fonts = paint.fonts;
    if view.editing != Some(Field::Title) {
        let name = Line { text: &target.board.name, font: fonts.strong(SPACE_NAME_FONT), color: theme::text_primary() };
        geo.line_mid(painter, name, vec2(SPACE_TEXT_LEFT, top + SPACE_NAME_MID), max_width, Anchor::Start);
    }
    let meta = Line { text: meta, font: fonts.regular(SPACE_META_FONT), color: theme::text_secondary() };
    geo.line_mid(painter, meta, vec2(SPACE_TEXT_LEFT, top + SPACE_META_MID), max_width, Anchor::Start);
    if let Some(button) = button {
        paint_restore_button(paint, view.geo, &button);
    }
}

/// The "Updating" badge at the preview's top right, while the space's picture is being redrawn.
fn paint_updating_badge(paint: &CardPaint<'_>, geo: &Geo) {
    if !geo.shows_text(SPACE_META_FONT) {
        return;
    }
    let painter = paint.painter;
    let font = paint.fonts.strong(SPACE_META_FONT);
    let label = geo.galley(painter, "Updating", font.clone(), theme::text_secondary(), geo.size.x);
    let icon_gap = 4.0;
    let width = UPDATING_PADDING_X * 2.0 + UPDATING_ICON + icon_gap + label.size().x / geo.scale;
    let (_, preview) = space_preview_box(geo);
    let min = vec2(preview.x - UPDATING_RIGHT - width, UPDATING_TOP);
    let pill = radius(UPDATING_HEIGHT * 0.5 * geo.scale);
    geo.fill(painter, min, vec2(width, UPDATING_HEIGHT), pill, card_surface());
    let middle = min.y + UPDATING_HEIGHT * 0.5;
    let icon_center = vec2(min.x + UPDATING_PADDING_X + UPDATING_ICON * 0.5, middle);
    geo.icon(painter, Icon::ArrowsClockwise, icon_center, UPDATING_ICON, theme::accent_text());
    let at = vec2(min.x + UPDATING_PADDING_X + UPDATING_ICON + icon_gap, middle);
    geo.line_mid(painter, Line { text: "Updating", font, color: theme::text_secondary() }, at, width, Anchor::Start);
}

/// Hover (`Card/DesignSpace/hover`): the preview darkens under an "Open in Design" button.
fn paint_open_overlay(paint: &CardPaint<'_>, geo: &Geo) {
    let painter = paint.painter;
    let (preview_min, preview) = space_preview_box(geo);
    geo.fill(painter, preview_min, preview, paint::radius_top(CARD_RADIUS * geo.scale), theme::overlay_scrim());
    let Some((min, size)) = open_button(paint, geo) else { return };
    geo.fill(painter, min, size, radius(f32::from(theme::RADIUS_MD) * geo.scale), theme::accent_fill());
    let line = Line { text: "Open in Design", font: paint.fonts.strong(OPEN_FONT), color: theme::text_on_accent() };
    paint_centered(painter, geo, line, min.x + size.x * 0.5, min.y + size.y * 0.5, size.x);
}

/// The hover button's box (world units), centred in the preview; `None` while too small to read or rotated.
fn open_button(paint: &CardPaint<'_>, geo: &Geo) -> Option<(Vec2, Vec2)> {
    if !geo.shows_text(OPEN_FONT) || geo.rotation != 0.0 {
        return None;
    }
    let font = paint.fonts.strong(OPEN_FONT);
    let label = geo.galley(paint.painter, "Open in Design", font, theme::text_on_accent(), geo.size.x);
    let size = vec2(label.size().x / geo.scale + OPEN_PADDING_X * 2.0, OPEN_HEIGHT);
    let (_, preview) = space_preview_box(geo);
    Some((preview * 0.5 - size * 0.5, size))
}

/// The hover button's click: opens the design space, as a double-click on the card does.
fn open_button_interact(ui: &egui::Ui, paint: &mut CardPaint<'_>, view: &CardView<'_>, board: &Board) {
    if board.kind != fc_core::BoardKind::Design || paint.hovered != Some(view.item.id) {
        return;
    }
    let Some((min, size)) = open_button(paint, view.geo) else { return };
    let id = egui::Id::unique(("fc-space-card-open", view.item.id));
    let response = ui
        .interact(view.geo.sub(min, size).intersect(paint.rect), id, egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if response.clicked() {
        boards::request(ui.ctx(), BoardRequest::Open(board.id));
    }
}

/// The space's screens (top-level frames), counted once per app revision per space.
fn screen_count(ctx: &egui::Context, space: BoardId, doc: &Document, revision: u64) -> usize {
    let key = egui::Id::unique(("fc-space-card-screens", space));
    if let Some((seen, count)) = ctx.data(|data| data.get_temp::<(u64, usize)>(key))
        && seen == revision
    {
        return count;
    }
    let count = doc.items.iter().filter(|item| fc_core::kinds::frame::is_top_artboard(doc, item)).count();
    ctx.data_mut(|data| data.insert_temp(key, (revision, count)));
    count
}

/// "3 screens · edited 5 min ago".
fn space_meta(screens: usize, changed_ms: Option<u64>, now_ms: u64) -> String {
    let count = if screens == 1 { "1 screen".to_owned() } else { format!("{screens} screens") };
    match changed_ms {
        Some(changed_ms) => format!("{count} · edited {}", ago(changed_ms, now_ms)),
        None => count,
    }
}

/// "5 min ago", "just now", "Nov 3, 2026", to follow a verb.
fn ago(at_ms: u64, now_ms: u64) -> String {
    let when = crate::dashboard::changed_label(at_ms, now_ms);
    if when == "Just now" { "just now".to_owned() } else { when }
}

/// A shortcut to a board in the trash (pen `Card/DesignSpace/deleted`): the board as it was, faded, its name, when
/// it was deleted and the Restore button.
fn paint_deleted(paint: &mut CardPaint<'_>, view: &CardView<'_>, trashed: &TrashedBoard<'_>) {
    let faded = Geo { opacity: view.geo.opacity * DELETED_OPACITY, ..*view.geo };
    let target = Target { board: trashed.board, doc: Some(&trashed.board.doc) };
    let look = TileLook::of(paint.ws, Some(&target));
    if paint_thumbnail(paint.painter, paint.media, &faded, Some(&target)) {
        paint_icon_chip(paint, &faded, &look);
    } else {
        paint_empty_tile(paint, &faded, &look);
    }
    let geo = view.geo;
    if !geo.shows_text(SUMMARY_FONT) {
        return;
    }
    let button = restore_button(paint, geo, BOARD_ROW_HEIGHT);
    let text_right = button.as_ref().map_or(geo.size.x - TEXT_INSET, |button| button.left - RESTORE_GAP);
    let max_width = (text_right - TEXT_INSET).max(1.0);
    let row_top = geo.size.y - BOARD_ROW_HEIGHT;
    let fonts = paint.fonts;
    let name_color = theme::text_primary().gamma_multiply(DELETED_OPACITY);
    let name = Line { text: &trashed.board.name, font: fonts.strong(NAME_FONT), color: name_color };
    geo.line_mid(paint.painter, name, vec2(TEXT_INSET, row_top + NAME_MID), max_width, Anchor::Start);
    let when = deleted_label(trashed.deleted_ms, fc_core::author::unix_ms_now());
    let summary_color = theme::text_secondary().gamma_multiply(DELETED_OPACITY);
    let summary = Line { text: &when, font: fonts.regular(SUMMARY_FONT), color: summary_color };
    geo.line_mid(paint.painter, summary, vec2(TEXT_INSET, row_top + SUMMARY_MID), max_width, Anchor::Start);
    if let Some(button) = button {
        paint_restore_button(paint, geo, &button);
    }
}

/// "Deleted 5 min ago", "Deleted just now", "Deleted Nov 3, 2026".
fn deleted_label(deleted_ms: u64, now_ms: u64) -> String {
    format!("Deleted {}", ago(deleted_ms, now_ms))
}

/// Where the Restore button sits: the right end of the name row, as tall as the kit's small button.
struct RestoreButton {
    /// Its box on screen.
    rect: Rect,
    /// Its left edge, in world units from the card's left.
    left: f32,
    /// The height of the row it sits in, at the card's bottom (world units).
    row_height: f32,
}

/// The Restore button's place at the right of the bottom row (`row_height` high), `None` while the card is too small
/// on screen for a label.
// ponytail: the pen puts the button at the right of a left-aligned body row; board cards centre their text, so a
// deleted card's text moves to the left to make room, as in the pen.
fn restore_button(paint: &CardPaint<'_>, geo: &Geo, row_height: f32) -> Option<RestoreButton> {
    if !geo.shows_text(RESTORE_FONT) || geo.rotation != 0.0 {
        return None;
    }
    let font = paint.fonts.regular(RESTORE_FONT);
    let label = geo.galley(paint.painter, "Restore", font, theme::text_primary(), geo.size.x);
    let width = label.size().x / geo.scale + RESTORE_PADDING_X * 2.0;
    let left = geo.size.x - RESTORE_GAP - width;
    let top = geo.size.y - row_height * 0.5 - RESTORE_HEIGHT * 0.5;
    let rect = geo.sub(vec2(left, top), vec2(width, RESTORE_HEIGHT));
    Some(RestoreButton { rect, left, row_height })
}

/// The kit's small secondary button with "Restore", at full opacity on the faded card.
fn paint_restore_button(paint: &CardPaint<'_>, geo: &Geo, button: &RestoreButton) {
    let palette = theme::palette();
    let corners = radius(f32::from(theme::RADIUS_MD) * geo.scale);
    let stroke = Stroke::new(1.0, palette.border_default.gamma_multiply(geo.opacity));
    let fill = palette.bg_button_secondary.gamma_multiply(geo.opacity);
    let shape = epaint::RectShape::new(button.rect, corners, fill, stroke, StrokeKind::Inside);
    paint.painter.add(shape.with_angle(geo.rotation));
    let font = paint.fonts.regular(RESTORE_FONT);
    let line = Line { text: "Restore", font, color: theme::text_primary() };
    let center_x = button.left + (button.rect.width() / geo.scale) * 0.5;
    paint_centered(paint.painter, geo, line, center_x, geo.size.y - button.row_height * 0.5, geo.size.x);
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::BoardKind;
    use fc_core::author::{Author, Stamp};
    use fc_core::command::{self, BoardCreate, ItemsDelete};

    fn apply(ws: &mut fc_core::Workspace, cmd: Command) -> fc_core::Outcome {
        command::apply(ws, &cmd, &Stamp::new(Author::User, 1_000)).unwrap()
    }

    /// A board of `kind` on the project, with its card: (board, card).
    fn create(ws: &mut fc_core::Workspace, project: BoardId, kind: BoardKind) -> (BoardId, fc_core::Id) {
        let name = "App screens".into();
        let create = BoardCreate { parent: project, name, kind, at: None, wall: None, index: None };
        let outcome = apply(ws, Command::BoardCreate(create));
        (outcome.boards[0], outcome.items[0])
    }

    #[test]
    fn a_deleted_board_says_when_it_was_deleted() {
        let now = 10 * 24 * 60 * 60 * 1_000;
        assert_eq!(deleted_label(now - 2 * 60_000, now), "Deleted 2 min ago");
        assert_eq!(deleted_label(now, now), "Deleted just now");
    }

    #[test]
    fn a_design_space_card_counts_its_screens_and_says_when_it_was_edited() {
        let now = 10 * 24 * 60 * 60 * 1_000;
        assert_eq!(space_meta(3, Some(now - 5 * 60_000), now), "3 screens · edited 5 min ago");
        assert_eq!(space_meta(1, Some(now), now), "1 screen · edited just now");
        assert_eq!(space_meta(0, None, now), "0 screens");
    }

    #[test]
    fn only_a_design_space_without_layers_reads_as_empty() {
        let mut ws = fc_core::Workspace::default();
        let project = ws.add_project("Test");
        let (space, _) = create(&mut ws, project, BoardKind::Design);
        let (board, _) = create(&mut ws, project, BoardKind::Board);
        let empty_doc = Document::default();
        let empty = |id| Target { board: ws.board(id).unwrap(), doc: Some(&empty_doc) };
        assert!(is_empty_design_space(&empty(space)));
        assert!(!is_empty_design_space(&empty(board)), "an empty board keeps its icon tile");
        let open = Target { board: ws.board(space).unwrap(), doc: None };
        assert!(!is_empty_design_space(&open), "the space on screen isn't read");
    }

    #[test]
    fn a_shortcut_finds_its_board_in_the_trash() {
        let mut ws = fc_core::Workspace::default();
        let project = ws.add_project("Test");
        let (space, card) = create(&mut ws, project, BoardKind::Design);
        assert!(TrashedBoard::find(&ws, space).is_none(), "not deleted yet");
        apply(&mut ws, Command::ItemsDelete(ItemsDelete { board: project, items: vec![card] }));
        let trashed = TrashedBoard::find(&ws, space).expect("in the trash");
        assert_eq!(trashed.board.name, "App screens");
        assert_eq!(trashed.entry, ws.trash[0].id);
        assert_eq!(trashed.deleted_ms, 1_000);
    }
}

#[cfg(test)]
#[path = "board_bench.rs"]
mod board_bench;

//! Board card (DR2.2) and board shortcut (DR2.4), as `Card/Board` in `04 · Componentes Draft`: a tile, then the
//! board's name and what it holds by sort ("1 board, 7 cards, 1 doc", DR2.2.2) centred under it, with no card
//! behind. An empty board's tile is its icon on a square of its colour (DR2.2.3–DR2.2.5); a board with content
//! shows a thumbnail of its cards (images drawn small, DR2.2.8) with the icon chip in a corner. A board card's name
//! is the board's name, renamed when editing ends. A shortcut carries a link badge, and reads as broken once its
//! board is deleted. Hover draws a dashed outline (`overlays.rs`).
//!
//! A design space's card (DR5.21, pen `Card/DesignSpace`) says "Open in Design" under its thumbnail, and its tile is
//! the Design renderer's picture of the space, its cover frame or all its visible layers (`media/space_preview.rs`,
//! rendered off the UI thread, kept on disk and redrawn when the space changes, with an "Updating" chip meanwhile);
//! a space with nothing in it, or only hidden layers, shows the Design mark on the canvas grey and "Empty"
//! (`Card/DesignSpace/empty`, DR5.21.3). A shortcut whose
//! board is in the trash fades, says when it was deleted and has a Restore button (`Card/DesignSpace/deleted`,
//! DR5.21.9) that sends the trash window's command (`trash_restore`).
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
            paint_deleted(paint, view, &trashed);
            return None;
        }
        let painter = paint.painter;
        let geo = view.geo;
        let look = TileLook::of(paint.ws, target.as_ref());
        let mut is_empty_space = target.as_ref().is_some_and(is_empty_design_space);
        let has_thumbnail = match target.as_ref() {
            Some(space) if is_design_space_with_layers(space) => match paint_space_picture(paint, geo, space) {
                SpaceTile::Picture => true,
                SpaceTile::Blocks => paint_thumbnail(painter, paint.media, geo, Some(space)),
                // Nothing visible in it (every layer hidden): the same empty state as a space with no layers.
                SpaceTile::Empty => {
                    is_empty_space = true;
                    false
                }
            },
            _ => paint_thumbnail(painter, paint.media, geo, target.as_ref()),
        };
        if has_thumbnail {
            paint_icon_chip(paint, geo, &look);
        } else if is_empty_space {
            paint_empty_space_tile(painter, geo);
        } else {
            paint_empty_tile(paint, geo, &look);
        }
        if is_shortcut {
            paint_shortcut_badge(painter, geo, has_thumbnail);
        }
        paint_bottom(painter, paint, view, target.as_ref(), is_empty_space);
        None
    }

    fn outline_radius(&self) -> f32 {
        CARD_RADIUS
    }

    fn interact(&self, ui: &egui::Ui, paint: &mut CardPaint<'_>, view: &CardView<'_>) {
        let Some((board, true)) = opened_board(view.item) else { return };
        if paint.ws.board(board).is_some() {
            return;
        }
        let Some(trashed) = TrashedBoard::find(paint.ws, board) else { return };
        let Some(button) = restore_button(paint, view.geo) else { return };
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
    is_empty_space: bool,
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
    if is_empty_space {
        let line = Line { text: "Empty", font: fonts.regular(SUMMARY_FONT), color: theme::text_secondary() };
        paint_centered(painter, geo, line, center_x, row_top + SUMMARY_MID, max_width);
        return;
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

/// A design space with something in it, read from the workspace (not the space on screen).
fn is_design_space_with_layers(target: &Target<'_>) -> bool {
    target.board.kind == fc_core::BoardKind::Design && target.doc.is_some_and(|doc| !doc.items.is_empty())
}

/// What a design space's tile came to this frame.
enum SpaceTile {
    /// The space's picture is drawn.
    Picture,
    /// No picture (yet, or it failed): the caller draws the block thumbnail.
    Blocks,
    /// Nothing visible to draw: the caller draws the empty state.
    Empty,
}

/// A design space's tile (DR5.21.4, pen `Card/DesignSpace`): the Design renderer's picture of its cover frame or of
/// all its visible layers (`media/space_preview.rs`), fitted in the tile on the canvas grey, with an "Updating" chip
/// while a newer picture is on its way. Until the first picture arrives the tile is the block thumbnail.
fn paint_space_picture(paint: &mut CardPaint<'_>, geo: &Geo, target: &Target<'_>) -> SpaceTile {
    let Some(doc) = target.doc else { return SpaceTile::Blocks };
    let (tile_min, tile) = tile_box(geo);
    let tile_rect = geo.sub(tile_min, tile);
    let workspace = paint.ws;
    let request = SpaceRequest {
        space: target.board.id,
        doc,
        display_px: tile_rect.size().max_elem() * paint.painter.pixels_per_point(),
        key: ContentKey::of(target.board, doc, paint.media.board_thumbnails.generation()),
        project_fonts: &workspace.project_info(target.board.id).fonts,
    };
    let picture = paint.media.space_previews.picture(paint.painter.ctx(), &request);
    let (texture, size, is_updating) = match picture {
        SpacePicture::Ready { texture, size, is_updating } => (texture, size, is_updating),
        SpacePicture::Empty => return SpaceTile::Empty,
        SpacePicture::Loading | SpacePicture::Failed => return SpaceTile::Blocks,
    };
    let corners = radius(TILE_RADIUS * geo.scale);
    let fill = theme::bg_canvas().gamma_multiply(geo.opacity);
    let backdrop = epaint::RectShape::new(tile_rect, corners, fill, hairline(geo), StrokeKind::Inside);
    paint.painter.add(backdrop.with_angle(geo.rotation));
    let inner = tile_rect.shrink(THUMB_PADDING * geo.scale);
    let fit = (inner.width() / size.x.max(1.0)).min(inner.height() / size.y.max(1.0));
    let shown = Rect::from_center_size(inner.center(), size * fit);
    let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    paint.painter.image(texture, shown, uv, Color32::WHITE.gamma_multiply(geo.opacity));
    if is_updating {
        paint_updating_chip(paint, geo);
    }
    SpaceTile::Picture
}

/// The "Updating" chip in the tile's bottom-right corner, while the space's picture is being redrawn.
// ponytail: the kit's `Card/DesignSpace/updating` badge drawn with the card's chip look (surface, hairline,
// secondary 12 px text); check its exact colours against the pen.
fn paint_updating_chip(paint: &mut CardPaint<'_>, geo: &Geo) {
    if !geo.shows_text(SUMMARY_FONT) {
        return;
    }
    let font = paint.fonts.regular(SUMMARY_FONT);
    let label = geo.galley(paint.painter, "Updating", font.clone(), theme::text_secondary(), geo.size.x);
    let width = label.size().x / geo.scale + CHIP_INSET * 2.0;
    let (tile_min, tile) = tile_box(geo);
    let min = tile_min + tile - vec2(width + CHIP_INSET, BADGE_SIZE + CHIP_INSET);
    let corners = radius(f32::from(theme::RADIUS_MD) * geo.scale);
    let chip = epaint::RectShape::new(
        geo.sub(min, vec2(width, BADGE_SIZE)),
        corners,
        card_surface(),
        hairline(geo),
        StrokeKind::Inside,
    );
    paint.painter.add(chip.with_angle(geo.rotation));
    let line = Line { text: "Updating", font, color: theme::text_secondary() };
    paint_centered(paint.painter, geo, line, min.x + width * 0.5, min.y + BADGE_SIZE * 0.5, width);
}

/// A design space with nothing in it yet (its card shows `Card/DesignSpace/empty`). The open space reads from
/// `doc: None`, so it never counts as empty here: its card is the board on screen.
fn is_empty_design_space(target: &Target<'_>) -> bool {
    target.board.kind == fc_core::BoardKind::Design && target.doc.is_some_and(|doc| doc.items.is_empty())
}

/// An empty design space's tile: the canvas grey with the Design mark in the middle (pen `Card/DesignSpace/empty`).
fn paint_empty_space_tile(painter: &Painter, geo: &Geo) {
    let (tile_min, tile) = tile_box(geo);
    let corners = radius(TILE_RADIUS * geo.scale);
    let fill = theme::bg_canvas().gamma_multiply(geo.opacity);
    let shape = epaint::RectShape::new(geo.sub(tile_min, tile), corners, fill, hairline(geo), StrokeKind::Inside);
    painter.add(shape.with_angle(geo.rotation));
    if EMPTY_SPACE_ICON * geo.scale < MIN_ICON_SIDE {
        return;
    }
    let center = tile_min + tile * 0.5;
    geo.icon(painter, Icon::BoundingBox, center, EMPTY_SPACE_ICON, theme::icon_disabled());
}

/// A shortcut to a board in the trash (pen `Card/DesignSpace/deleted`): the board as it was, faded, its name, when
/// it was deleted and the Restore button.
fn paint_deleted(paint: &mut CardPaint<'_>, view: &CardView<'_>, trashed: &TrashedBoard<'_>) {
    let faded = Geo { opacity: view.geo.opacity * DELETED_OPACITY, ..*view.geo };
    let target = Target { board: trashed.board, doc: Some(&trashed.board.doc) };
    let look = TileLook::of(paint.ws, Some(&target));
    if paint_thumbnail(paint.painter, paint.media, &faded, Some(&target)) {
        paint_icon_chip(paint, &faded, &look);
    } else if is_empty_design_space(&target) {
        paint_empty_space_tile(paint.painter, &faded);
    } else {
        paint_empty_tile(paint, &faded, &look);
    }
    let geo = view.geo;
    if !geo.shows_text(SUMMARY_FONT) {
        return;
    }
    let button = restore_button(paint, geo);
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
    let when = crate::dashboard::changed_label(deleted_ms, now_ms);
    let when = if when == "Just now" { "just now".to_owned() } else { when };
    format!("Deleted {when}")
}

/// Where the Restore button sits: the right end of the name row, as tall as the kit's small button.
struct RestoreButton {
    /// Its box on screen.
    rect: Rect,
    /// Its left edge, in world units from the card's left.
    left: f32,
}

/// The Restore button's place, `None` while the card is too small on screen for a label.
// ponytail: the pen puts the button at the right of a left-aligned body row; board cards centre their text, so a
// deleted card's text moves to the left to make room, as in the pen.
fn restore_button(paint: &CardPaint<'_>, geo: &Geo) -> Option<RestoreButton> {
    if !geo.shows_text(RESTORE_FONT) || geo.rotation != 0.0 {
        return None;
    }
    let font = paint.fonts.regular(RESTORE_FONT);
    let label = geo.galley(paint.painter, "Restore", font, theme::text_primary(), geo.size.x);
    let width = label.size().x / geo.scale + RESTORE_PADDING_X * 2.0;
    let left = geo.size.x - RESTORE_GAP - width;
    let top = geo.size.y - BOARD_ROW_HEIGHT * 0.5 - RESTORE_HEIGHT * 0.5;
    let rect = geo.sub(vec2(left, top), vec2(width, RESTORE_HEIGHT));
    Some(RestoreButton { rect, left })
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
    paint_centered(paint.painter, geo, line, center_x, geo.size.y - BOARD_ROW_HEIGHT * 0.5, geo.size.x);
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

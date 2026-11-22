//! Board card: opens a nested board or folder. Shows a thumbnail of the board's top-level cards, an icon, the
//! board's name and how many cards it holds. Its name is the board's name, renamed when editing ends.

use super::{Card, CardPaint, CardView, DoubleClick, is_wall_item};
use crate::canvas::Field;
use crate::canvas::editor::{EditTarget, EditorSpec};
use crate::canvas::paint::{Anchor, CARD_RADIUS, Fonts, Geo, Line, MUTED, card, radius};
use crate::icons::Icon;
use crate::theme::{self, color, vec};
use eframe::egui::{self, Color32, Painter, Vec2, vec2};
use fc_core::{Aabb, Board, BoardId, BoardKind, Command, Item, ItemKind, V2};

/// Bottom row of a board card (icon + name + count), in world units.
pub const BOARD_ROW_HEIGHT: f32 = 36.0;
/// Inset of the thumbnail from the card's edges (world units).
const THUMB_INSET: f32 = 8.0;
/// Inset of the mini cards inside the thumbnail (world units).
const THUMB_PADDING: f32 = 8.0;
/// At most this many cards are drawn in the thumbnail, so a huge board costs the same as a full one.
const THUMB_MAX_CARDS: usize = 200;
/// Where the name starts in the bottom row (world units).
const NAME_X: f32 = 34.0;
const NAME_FONT: f32 = 13.0;
const COUNT_FONT: f32 = 12.0;
const COUNT_MAX_WIDTH: f32 = 80.0;
const ICON_SIZE: f32 = 16.0;

pub struct BoardCard;

impl Card for BoardCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        let ItemKind::BoardRef { board } = &view.item.kind else { return None };
        // A card that points at the board being shown would read that board's stale copy in `ws`.
        let child = if *board != paint.board { paint.ws.board(*board) } else { None };
        paint_board_card(paint.painter, view.geo, paint.fonts, view, child);
        None
    }

    fn outline_radius(&self) -> f32 {
        CARD_RADIUS
    }

    fn double_click(&self, item: &Item, local_y: f32, height: f32) -> DoubleClick {
        let ItemKind::BoardRef { board } = item.kind else { return DoubleClick::Nothing };
        // The name row renames; the rest of the card opens the board.
        if local_y > height - BOARD_ROW_HEIGHT {
            DoubleClick::Edit(Field::Title)
        } else {
            DoubleClick::OpenBoard(board)
        }
    }

    fn editor(&self, item: &Item, _field: Field, size: V2) -> Option<EditorSpec> {
        let ItemKind::BoardRef { .. } = item.kind else { return None };
        let top = size.y - BOARD_ROW_HEIGHT * 0.5 - 10.0;
        Some(EditorSpec {
            text: item.name.clone(),
            target: EditTarget::BoardName,
            min: vec2(NAME_X, top),
            size: vec2(size.x - NAME_X - 64.0, 20.0),
            font_size: NAME_FONT,
            is_multiline: false,
            is_strong: true,
        })
    }

    fn inspector(&self, ui: &mut egui::Ui, _item: &Item, _board: BoardId, _edits: &mut Vec<Command>) {
        ui.label("Double-click the card to open this board.");
    }
}

fn paint_board_card(painter: &Painter, geo: &Geo, fonts: &Fonts, view: &CardView<'_>, board: Option<&Board>) {
    let item = view.item;
    card(painter, geo, color(item.style.fill, 1.0));
    let thumb_min = Vec2::splat(THUMB_INSET);
    let thumb = vec2(geo.size.x - THUMB_INSET * 2.0, (geo.size.y - THUMB_INSET - BOARD_ROW_HEIGHT).max(1.0));
    geo.fill(painter, thumb_min, thumb, radius(6.0 * geo.scale), theme::CANVAS_BG);
    if let Some(board) = board {
        paint_thumbnail(painter, geo, board, thumb_min, thumb);
    }

    let row_mid = geo.size.y - BOARD_ROW_HEIGHT * 0.5;
    let icon = match board.map(|board| board.kind) {
        Some(BoardKind::Folder) => Icon::FolderSimple,
        Some(BoardKind::Board) | None => Icon::SquaresFour,
    };
    geo.icon(painter, icon, vec2(12.0 + 8.0, row_mid), ICON_SIZE, MUTED);
    if !geo.shows_text(NAME_FONT) {
        return;
    }
    let cards = board.map_or(0, |board| board.doc.items.iter().filter(|item| !is_wall_item(item)).count());
    let count = if cards == 1 { "1 card".to_owned() } else { format!("{cards} cards") };
    let count_line = Line { text: &count, font: fonts.regular(COUNT_FONT), color: MUTED };
    let count_width = geo.line_mid(painter, count_line, vec2(geo.size.x - 12.0, row_mid), COUNT_MAX_WIDTH, Anchor::End);
    if view.editing != Some(Field::Title) {
        let name = board.map_or(item.name.as_str(), |board| board.name.as_str());
        let max_width = geo.size.x - NAME_X - count_width - 20.0;
        let line = Line { text: name, font: fonts.strong(NAME_FONT), color: color(item.style.text_color, 1.0) };
        geo.line_mid(painter, line, vec2(NAME_X, row_mid), max_width, Anchor::Start);
    }
}

/// The board's top-level cards as tiny white rects, scaled to fit the thumbnail.
fn paint_thumbnail(painter: &Painter, geo: &Geo, board: &Board, thumb_min: Vec2, thumb: Vec2) {
    let boxes: Vec<Aabb> = board
        .doc
        .items
        .iter()
        .filter(|item| item.parent.is_none())
        .take(THUMB_MAX_CARDS)
        .map(|item| item.transform.aabb())
        .collect();
    let Some(first) = boxes.first() else { return };
    let mut bounds = *first;
    for card_box in &boxes {
        bounds.min = bounds.min.min(card_box.min);
        bounds.max = bounds.max.max(card_box.max);
    }
    let inner = thumb - Vec2::splat(THUMB_PADDING * 2.0);
    let span = vec(bounds.max - bounds.min).max(Vec2::splat(1.0));
    let k = (inner.x / span.x).min(inner.y / span.y);
    let offset = thumb_min + Vec2::splat(THUMB_PADDING) + (inner - span * k) * 0.5;
    for card_box in &boxes {
        let min = offset + vec(card_box.min - bounds.min) * k;
        let size = (vec(card_box.max - card_box.min) * k).max(Vec2::splat(1.0));
        geo.fill(painter, min, size, radius(2.0 * geo.scale), Color32::WHITE);
    }
}

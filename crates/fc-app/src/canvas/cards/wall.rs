//! Wall card (Milanote column): a titled grey column. Cards whose `parent` is the wall stack inside it; their
//! layout is `fc_core::wall::layout`, run by the commands.

use super::{Card, CardPaint, CardView, DoubleClick, update};
use crate::canvas::Field;
use crate::canvas::editor::{EditTarget, EditorSpec};
use crate::canvas::paint::{Anchor, Line, MUTED, WALL_BAR, WALL_RADIUS, radius};
use crate::theme::color;
use eframe::egui::{self, Stroke, StrokeKind, epaint, vec2};
use fc_core::{BoardId, Command, Item, ItemKind, V2, command, wall};

/// Header: accent bar at x 12, title after it (world units).
pub const WALL_TITLE_X: f32 = 23.0;
/// A wall is never resized narrower than this (world units).
pub const MIN_WALL_WIDTH: f32 = 120.0;
const BAR_X: f32 = 12.0;
const BAR_SIZE: V2 = V2 { x: 3.0, y: 16.0 };
const TITLE_FONT: f32 = 14.0;
const COUNT_FONT: f32 = 12.0;
/// Inset of the card count from the right edge, and its widest size (world units).
const COUNT_INSET: f32 = 12.0;
const COUNT_MAX_WIDTH: f32 = 60.0;

pub fn is_wall_item(item: &Item) -> bool {
    matches!(item.kind, ItemKind::Wall { .. })
}

pub struct WallCard;

impl Card for WallCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        let ItemKind::Wall { title } = &view.item.kind else { return None };
        let count = paint.wall_counts.get(&view.item.id).copied().unwrap_or(0);
        let geo = view.geo;
        let painter = paint.painter;
        let style = &view.item.style;
        // Hairline stays 1 px on screen at any zoom.
        let stroke = Stroke::new(style.stroke_width, color(style.stroke, geo.opacity));
        let fill = color(style.fill, geo.opacity);
        let corners = radius(WALL_RADIUS * geo.scale);
        let shape = epaint::RectShape::new(geo.full(), corners, fill, stroke, StrokeKind::Inside);
        painter.add(shape.with_angle(geo.rotation));
        let mid = wall::HEADER * 0.5;
        let bar_min = vec2(BAR_X, mid - BAR_SIZE.y * 0.5);
        geo.fill(painter, bar_min, vec2(BAR_SIZE.x, BAR_SIZE.y), radius(BAR_SIZE.x * 0.5 * geo.scale), WALL_BAR);
        if !geo.shows_text(TITLE_FONT) {
            return None;
        }
        let count_text = count.to_string();
        let count_line = Line { text: &count_text, font: paint.fonts.regular(COUNT_FONT), color: MUTED };
        let count_at = vec2(geo.size.x - COUNT_INSET, mid);
        let count_width = geo.line_mid(painter, count_line, count_at, COUNT_MAX_WIDTH, Anchor::End);
        if view.editing != Some(Field::Title) {
            let (text, text_color) = if title.is_empty() {
                ("Untitled", MUTED)
            } else {
                (title.as_str(), color(style.text_color, 1.0))
            };
            let max_width = geo.size.x - WALL_TITLE_X - count_width - 20.0;
            let line = Line { text, font: paint.fonts.strong(TITLE_FONT), color: text_color };
            geo.line_mid(painter, line, vec2(WALL_TITLE_X, mid), max_width, Anchor::Start);
        }
        if count == 0 {
            let body_mid = wall::HEADER + (geo.size.y - wall::HEADER - wall::PAD) * 0.5;
            let hint = "Drop cards here";
            let galley = geo.galley(painter, hint, paint.fonts.regular(COUNT_FONT), MUTED, geo.size.x - 24.0);
            let size = galley.size() / geo.scale;
            let min = vec2((geo.size.x - size.x) * 0.5, body_mid - size.y * 0.5);
            painter.add(epaint::TextShape::new(geo.at(min), galley, MUTED).with_angle(geo.rotation));
        }
        None
    }

    fn outline_radius(&self) -> f32 {
        WALL_RADIUS
    }

    fn double_click(&self, _item: &Item, local_y: f32, _height: f32) -> DoubleClick {
        // Double-click inside a wall adds a note to it (Milanote column behaviour).
        if local_y < wall::HEADER { DoubleClick::Edit(Field::Title) } else { DoubleClick::AddNote }
    }

    fn editor(&self, item: &Item, _field: Field, size: V2) -> Option<EditorSpec> {
        let ItemKind::Wall { title } = &item.kind else { return None };
        let top = (wall::HEADER - 20.0) * 0.5;
        Some(EditorSpec {
            text: title.clone(),
            target: EditTarget::Title,
            min: vec2(WALL_TITLE_X, top),
            size: vec2(size.x - WALL_TITLE_X - 40.0, 20.0),
            font_size: TITLE_FONT,
            is_multiline: false,
            is_strong: true,
        })
    }

    fn inspector(&self, ui: &mut egui::Ui, item: &Item, board: BoardId, edits: &mut Vec<Command>) {
        let ItemKind::Wall { title } = &item.kind else { return };
        let mut title = title.clone();
        if ui.text_edit_singleline(&mut title).changed() {
            edits.push(Command::ItemUpdate(command::ItemUpdate { title: Some(title), ..update(board, item.id) }));
        }
    }
}

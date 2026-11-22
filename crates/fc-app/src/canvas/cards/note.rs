//! Note card (Milanote): a white card of wrapped text that grows to fit it.

use super::{Card, CardPaint, CardView, DoubleClick, update};
use crate::canvas::Field;
use crate::canvas::editor::{EditTarget, EditorSpec};
use crate::canvas::paint::{CARD_RADIUS, MUTED, card_shadow, radius};
use eframe::egui::{self, StrokeKind, Vec2, epaint, vec2};
use fc_core::{BoardId, Command, Item, ItemKind, V2, command, v2};

/// Inner padding of a note (world units).
pub const NOTE_PAD: f32 = 12.0;
/// Note text size (world units).
pub const NOTE_FONT: f32 = 14.0;
/// A note is never shorter than this (world units).
const MIN_NOTE_HEIGHT: f32 = 48.0;
/// Note heights snap to this grid, so tiny zoom-dependent text metrics don't jitter the wall layout.
const HEIGHT_GRID: f32 = 4.0;
/// Text smaller than this on screen (points) is not drawn.
const MIN_NOTE_TEXT_PX: f32 = 2.0;

pub struct NoteCard;

impl Card for NoteCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        let ItemKind::Note { text } = &view.item.kind else { return None };
        let geo = view.geo;
        let size = view.transform.size;
        card_shadow(paint.painter, geo, CARD_RADIUS);
        let shape = epaint::RectShape::new(
            geo.full(),
            radius(CARD_RADIUS * geo.scale),
            view.fill(),
            view.stroke(),
            StrokeKind::Inside,
        );
        paint.painter.add(shape.with_angle(geo.rotation));
        let wrap_width = size.x - NOTE_PAD * 2.0;
        let is_placeholder = text.is_empty() && view.editing.is_none();
        let (shown, color) = if is_placeholder { ("Empty note", MUTED) } else { (text.as_str(), view.text_color()) };
        let (text_shape, text_size) =
            geo.text_block(paint.painter, shown, NOTE_FONT, wrap_width, vec2(NOTE_PAD, NOTE_PAD), color);
        if view.editing.is_none() && geo.scale * NOTE_FONT > MIN_NOTE_TEXT_PX {
            paint.painter.add(text_shape);
        }
        let height = (((text_size.y + NOTE_PAD * 2.0) / HEIGHT_GRID).ceil() * HEIGHT_GRID).max(MIN_NOTE_HEIGHT);
        if (height - size.y).abs() > 0.5 { Some(v2(size.x, height)) } else { None }
    }

    fn outline_radius(&self) -> f32 {
        CARD_RADIUS
    }

    fn double_click(&self, _item: &Item, _local_y: f32, _height: f32) -> DoubleClick {
        DoubleClick::Edit(Field::Main)
    }

    fn editor(&self, item: &Item, _field: Field, size: V2) -> Option<EditorSpec> {
        let ItemKind::Note { text } = &item.kind else { return None };
        Some(EditorSpec {
            text: text.clone(),
            target: EditTarget::Text,
            min: Vec2::splat(NOTE_PAD),
            size: vec2(size.x - NOTE_PAD * 2.0, size.y - NOTE_PAD * 2.0),
            font_size: NOTE_FONT,
            is_multiline: true,
            is_strong: false,
        })
    }

    fn branch_kind(&self, _item: &Item) -> Option<ItemKind> {
        Some(ItemKind::Note { text: String::new() })
    }

    fn has_text_color(&self) -> bool {
        true
    }

    fn inspector(&self, ui: &mut egui::Ui, item: &Item, board: BoardId, edits: &mut Vec<Command>) {
        let ItemKind::Note { text } = &item.kind else { return };
        let mut text = text.clone();
        if ui.add(egui::TextEdit::multiline(&mut text).desired_rows(4).desired_width(f32::INFINITY)).changed() {
            edits.push(Command::ItemUpdate(command::ItemUpdate { text: Some(text), ..update(board, item.id) }));
        }
    }
}

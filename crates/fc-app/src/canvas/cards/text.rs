//! Text label (Pen): one unwrapped run of text whose box hugs it. Resizing changes the font size.

use super::{Card, CardPaint, CardView, DoubleClick, update};
use crate::canvas::Field;
use crate::canvas::editor::{EditTarget, EditorSpec};
use eframe::egui::{self, FontId, Vec2, epaint, vec2};
use fc_core::{BoardId, Command, Item, ItemKind, V2, command};

/// Smallest box a label hugs down to (world units).
const MIN_LABEL_SIZE: V2 = V2 { x: 20.0, y: 10.0 };
/// Room the inline editor leaves to the right of the text, so typing doesn't wrap (world units).
const EDITOR_SLACK: f32 = 80.0;
/// Text smaller than this on screen (points) is not drawn.
const MIN_LABEL_TEXT_PX: f32 = 1.5;
/// Font sizes the inspector slider offers (world units).
const INSPECTOR_FONT_SIZES: std::ops::RangeInclusive<f32> = 6.0..=160.0;

pub struct TextCard;

impl Card for TextCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        let ItemKind::Text { text, font_size } = &view.item.kind else { return None };
        let geo = view.geo;
        let color = view.text_color();
        let font = FontId::proportional(font_size * geo.scale);
        let galley = paint.painter.layout_no_wrap(text.clone(), font, color);
        let text_size = galley.size() / geo.scale;
        if view.editing.is_none() && font_size * geo.scale > MIN_LABEL_TEXT_PX {
            let shape = epaint::TextShape::new(geo.at(Vec2::ZERO), galley, color);
            paint.painter.add(shape.with_angle(geo.rotation));
        }
        let size = V2 { x: text_size.x.max(MIN_LABEL_SIZE.x), y: text_size.y.max(MIN_LABEL_SIZE.y) };
        if (size - view.transform.size).length() > 0.5 { Some(size) } else { None }
    }

    fn double_click(&self, _item: &Item, _local_y: f32, _height: f32) -> DoubleClick {
        DoubleClick::Edit(Field::Main)
    }

    fn editor(&self, item: &Item, _field: Field, size: V2) -> Option<EditorSpec> {
        let ItemKind::Text { text, font_size } = &item.kind else { return None };
        Some(EditorSpec {
            text: text.clone(),
            target: EditTarget::Text,
            min: Vec2::ZERO,
            size: vec2(size.x + EDITOR_SLACK, size.y + font_size),
            font_size: *font_size,
            is_multiline: true,
            is_strong: false,
        })
    }

    fn keeps_aspect(&self) -> bool {
        true
    }

    fn has_text_color(&self) -> bool {
        true
    }

    fn is_size_editable(&self) -> bool {
        false
    }

    fn inspector(&self, ui: &mut egui::Ui, item: &Item, board: BoardId, edits: &mut Vec<Command>) {
        let ItemKind::Text { text, font_size } = &item.kind else { return };
        let (mut text, mut font_size) = (text.clone(), *font_size);
        if ui.add(egui::TextEdit::multiline(&mut text).desired_rows(2).desired_width(f32::INFINITY)).changed() {
            edits.push(Command::ItemUpdate(command::ItemUpdate { text: Some(text), ..update(board, item.id) }));
        }
        if ui.add(egui::Slider::new(&mut font_size, INSPECTOR_FONT_SIZES).text("size")).changed() {
            let edit = command::ItemUpdate { font_size: Some(font_size), ..update(board, item.id) };
            edits.push(Command::ItemUpdate(edit));
        }
    }
}

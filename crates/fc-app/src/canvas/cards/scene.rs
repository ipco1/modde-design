//! Scene card (Storyflow): a titled story node whose outgoing links are its choices.

use super::note::NOTE_FONT;
use super::{Card, CardPaint, CardView, DoubleClick, update};
use crate::canvas::Field;
use crate::canvas::editor::{EditTarget, EditorSpec};
use crate::canvas::paint::{CARD_RADIUS, radius_top};
use crate::theme::color;
use eframe::egui::{self, Rect, StrokeKind, epaint, vec2};
use fc_core::{BoardId, Command, Item, ItemKind, V2, command};

/// Height of the scene's title band (world units).
pub const SCENE_HEADER: f32 = 34.0;
const TITLE_FONT: f32 = 17.0;
const BODY_FONT: f32 = 14.0;
/// Left and right text inset (world units).
const TEXT_INSET: f32 = 12.0;
/// Title top inset, and the gap between the title band and the body (world units).
const TITLE_TOP: f32 = 8.0;
const BODY_GAP: f32 = 10.0;
/// Opacity of the title band, which takes the item's stroke colour.
const HEADER_OPACITY: f32 = 0.35;
/// Text smaller than this on screen (points) is not drawn.
const MIN_SCENE_TEXT_PX: f32 = 2.0;

pub struct SceneCard;

impl Card for SceneCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        let ItemKind::Scene { title, body } = &view.item.kind else { return None };
        let geo = view.geo;
        let painter = paint.painter;
        let size = view.transform.size;
        let screen_rect = geo.full();
        let corner = CARD_RADIUS * geo.scale;
        let shape = epaint::RectShape::new(screen_rect, corner, view.fill(), view.stroke(), StrokeKind::Inside);
        painter.add(shape.with_angle(geo.rotation));
        let header = Rect::from_min_size(screen_rect.min, vec2(screen_rect.width(), SCENE_HEADER * geo.scale));
        let header_fill = color(view.item.style.stroke, geo.opacity * HEADER_OPACITY);
        let header_shape = epaint::RectShape::filled(header, radius_top(corner), header_fill);
        painter.add(header_shape.with_angle_and_pivot(geo.rotation, geo.center));
        if geo.scale * NOTE_FONT <= MIN_SCENE_TEXT_PX {
            return None;
        }
        let text_width = size.x - TEXT_INSET * 2.0;
        if view.editing != Some(Field::Title) {
            let min = vec2(TEXT_INSET, TITLE_TOP);
            let (shape, _) = geo.text_block(painter, title, TITLE_FONT, text_width, min, view.text_color());
            painter.add(shape);
        }
        if view.editing != Some(Field::Main) {
            let min = vec2(TEXT_INSET, SCENE_HEADER + BODY_GAP);
            let (shape, _) = geo.text_block(painter, body, BODY_FONT, text_width, min, view.text_color());
            painter.add(shape);
        }
        None
    }

    fn outline_radius(&self) -> f32 {
        CARD_RADIUS
    }

    fn double_click(&self, _item: &Item, local: V2, _size: V2) -> DoubleClick {
        if local.y < SCENE_HEADER { DoubleClick::Edit(Field::Title) } else { DoubleClick::Edit(Field::Main) }
    }

    fn editor(&self, item: &Item, field: Field, size: V2) -> Option<EditorSpec> {
        let ItemKind::Scene { title, body } = &item.kind else { return None };
        let spec = match field {
            Field::Title => EditorSpec {
                text: title.clone(),
                target: EditTarget::Title,
                min: vec2(TEXT_INSET, TITLE_TOP),
                size: vec2(size.x - TEXT_INSET * 2.0, 22.0),
                font_size: TITLE_FONT,
                is_multiline: false,
                is_strong: false,
            },
            Field::Part(_) => return None,
            Field::Main => {
                let top = SCENE_HEADER + BODY_GAP;
                EditorSpec {
                    text: body.clone(),
                    target: EditTarget::Body,
                    min: vec2(TEXT_INSET, top),
                    size: vec2(size.x - TEXT_INSET * 2.0, size.y - top - 8.0),
                    font_size: BODY_FONT,
                    is_multiline: true,
                    is_strong: false,
                }
            }
        };
        Some(spec)
    }

    fn branch_kind(&self, _item: &Item) -> Option<ItemKind> {
        Some(ItemKind::Scene { title: "New scene".into(), body: String::new() })
    }

    fn has_text_color(&self) -> bool {
        true
    }

    fn inspector(&self, ui: &mut egui::Ui, item: &Item, board: BoardId, edits: &mut Vec<Command>) {
        let ItemKind::Scene { title, body } = &item.kind else { return };
        let (mut title, mut body) = (title.clone(), body.clone());
        if ui.text_edit_singleline(&mut title).changed() {
            edits.push(Command::ItemUpdate(command::ItemUpdate { title: Some(title), ..update(board, item.id) }));
        }
        if ui.add(egui::TextEdit::multiline(&mut body).desired_rows(4).desired_width(f32::INFINITY)).changed() {
            edits.push(Command::ItemUpdate(command::ItemUpdate { body: Some(body), ..update(board, item.id) }));
        }
    }
}

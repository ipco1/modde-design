//! The DR5.17 drawing: freehand ink, highlighter strokes under pencil strokes. A sketch (`has_frame`) is a white
//! card with its strokes cut off at the frame. Hidden drawings aren't painted. Drawing itself happens in draw
//! mode (`canvas/draw_mode.rs`); double-clicking a drawing or a sketch opens it there.

use super::{Card, CardPaint, CardView};
use crate::canvas::ink::{self, InkPoint};
use crate::canvas::menu::AddEntry;
use crate::canvas::paint::self;
use crate::canvas::draw_mode;
use crate::icons::Icon;
use crate::theme;
use crate::tool::Tool;
use eframe::egui::{self, Align2, FontId, Painter, Stroke, StrokeKind, epaint};
use fc_core::kinds::drawing::DrawingUpdate;
use fc_core::kinds::{Drawing, DrawingCommand, StrokeTool};
use fc_core::{BoardId, Command, Item, ItemKind, V2, command, v2};
use crate::i18n::tr;

/// Size of a new sketch (world units), a 4:3 card.
const SKETCH_SIZE: V2 = v2(320.0, 240.0);
/// Font of an empty sketch's hint (world units).
const SKETCH_HINT_FONT: f32 = 13.0;

/// Context menu entries that add this kind at the clicked point.
pub const ADD: &[AddEntry] = &[AddEntry { label: "New sketch", icon: Icon::Scribble, add: add_sketch }];

/// Adds an empty sketch centred on `point` and opens it in draw mode.
fn add_sketch(app: &mut crate::app::FrankApp, point: V2) {
    let create = command::ItemCreate {
        board: app.current,
        kind: ItemKind::Drawing(Drawing { has_frame: true, ..Default::default() }),
        pos: Some(point),
        size: Some(SKETCH_SIZE),
        name: None,
        wall: None,
        index: None,
    };
    if let Ok(outcome) = app.dispatch(Command::ItemCreate(create))
        && let Some(&sketch) = outcome.items.first()
    {
        app.sel.set(sketch);
        app.set_tool(Tool::Draw);
        draw_mode::edit(app, sketch);
    }
}

pub struct DrawingCard;



impl Card for DrawingCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        let ItemKind::Drawing(drawing) = &view.item.kind else { return None };
        if view.item.is_hidden {
            return None;
        }
        let painter = if drawing.has_frame {
            paint_frame(paint.painter, view, drawing.strokes.is_empty());
            paint.painter.with_clip_rect(view.geo.full().intersect(paint.rect))
        } else if let Some(picture) = draw_mode::cropped_picture(paint.doc, drawing, &paint.cam, paint.rect) {
            paint.painter.with_clip_rect(picture.intersect(paint.rect))
        } else {
            paint.painter.clone()
        };
        let transform = view.transform;
        // Highlighter first, so pencil ink stays on top of it.
        for tool in [StrokeTool::Highlighter, StrokeTool::Pencil] {
            for stroke in drawing.strokes.iter().filter(|stroke| stroke.tool == tool) {
                let points: Vec<InkPoint> = stroke
                    .points
                    .iter()
                    .map(|point| InkPoint {
                        pos: paint.cam.to_screen(paint.rect, transform.local_to_world(point.pos())),
                        pressure: point.pressure,
                    })
                    .collect();
                let color = theme::color(stroke.color, view.geo.opacity);
                ink::paint_stroke(&painter, &points, stroke.width * view.geo.scale, color, tool);
            }
        }
        None
    }

    fn inspector(&self, ui: &mut egui::Ui, item: &Item, board: BoardId, edits: &mut Vec<Command>) {
        let ItemKind::Drawing(drawing) = &item.kind else { return };
        let kind = if drawing.has_frame { "Sketch" } else { "Drawing" };
        ui.label(format!("{kind} · {} strokes · {} points", drawing.strokes.len(), drawing.point_count()));
        let update = DrawingUpdate { board, item: item.id, attached_to: None, is_hidden: None };
        if drawing.attached_to.is_some() {
            ui.label(
                egui::RichText::new(tr("Stuck to the card under it: it moves with that card."))
                    .color(theme::text_secondary()),
            );
            if ui.button(tr("Unstick")).clicked() {
                let unstick = DrawingUpdate { attached_to: Some(None), ..update.clone() };
                edits.push(Command::Drawing(DrawingCommand::Update(unstick)));
            }
        }
        if ui.button(tr("Hide drawing")).clicked() {
            let hide = DrawingUpdate { is_hidden: Some(true), ..update };
            edits.push(Command::Drawing(DrawingCommand::Update(hide)));
        }
        ui.label(egui::RichText::new(tr("Double-click it to draw more.")).color(theme::text_secondary()));
    }
}

/// A sketch's white card, its frame, and a hint while it is empty.
fn paint_frame(painter: &Painter, view: &CardView<'_>, is_empty: bool) {
    let geo = view.geo;
    paint::card(painter, geo, paint::card_surface());
    let radius = paint::radius(paint::CARD_RADIUS * geo.scale);
    let frame = epaint::RectShape::stroke(geo.full(), radius, Stroke::new(1.0, theme::border()), StrokeKind::Inside);
    painter.add(frame.with_angle(geo.rotation));
    if is_empty && geo.shows_text(SKETCH_HINT_FONT) {
        let font = FontId::proportional(SKETCH_HINT_FONT * geo.scale);
        painter.text(geo.center, Align2::CENTER_CENTER, tr("Double-click to draw"), font, theme::text_secondary());
    }
}

//! Note card (Milanote, DR5.1): a card of rich text (DR6) that grows to fit it. Its colour comes from the shared
//! palette; a transparent note has no card behind its text.

use super::{Card, CardPaint, CardView, DoubleClick, update};
use crate::widgets::{self, TooltipExt};
use crate::canvas::Field;
use crate::canvas::paint::{CARD_RADIUS, card_shadow, radius};
use crate::theme;
use crate::canvas::rich_card::{self, CardText, RichContext, TextStyle};
use crate::color_picker;
use crate::richtext::look::Weight;
use eframe::egui::{self, StrokeKind, Vec2, epaint, vec2};
use fc_core::color::ColorRef;
use fc_core::color::palette::{PALETTE, Theme};
use fc_core::project_info::ProjectInfo;
use fc_core::{BoardId, Command, Id, Item, ItemKind, Rgba, V2, command, v2};
use crate::i18n::tr;

/// Inner padding of a note (world units).
pub const NOTE_PAD: f32 = 12.0;
/// The text size of a note that has none of its own (world units).
pub const NOTE_FONT: f32 = fc_core::NOTE_FONT_SIZE;
/// Units the text size field moves per point of a drag.
const TEXT_SIZE_DRAG_SPEED: f64 = 0.25;
/// A note is never shorter than this (world units).
const MIN_NOTE_HEIGHT: f32 = 48.0;
/// Note heights snap to this grid, so tiny text metrics don't jitter the wall layout.
const HEIGHT_GRID: f32 = 4.0;
/// The colour a note gets back when it stops being transparent.
const OPAQUE_NOTE_FILL: Rgba = Rgba::rgb(0xFF, 0xFF, 0xFF);

pub struct NoteCard;

impl Card for NoteCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        let ItemKind::Note { text } = &view.item.kind else { return None };
        let geo = view.geo;
        let size = view.transform.size;
        if !is_transparent(view.item) {
            card_shadow(paint.painter, geo, CARD_RADIUS);
            let corners = radius(CARD_RADIUS * geo.scale);
            let shape = epaint::RectShape::new(geo.full(), corners, view.fill(), view.stroke(), StrokeKind::Inside);
            paint.painter.add(shape.with_angle(geo.rotation));
        }
        let ctx = paint.painter.ctx();
        let context = RichContext::for_board(ctx, paint.ws, paint.board);
        let rich = self.rich_text(view.item, Field::Main, size, &context)?;
        // Not measured yet while this frame's layout time is spent: the note shows without its text, keeps its size
        // and measures on a later frame.
        let measured = rich_card::try_measure(ctx, &rich, rich.width)?;
        if text.is_empty() && view.editing.is_none() {
            paint_placeholder(paint, view);
        } else {
            rich_card::paint(paint, view, &rich, &measured);
        }
        // The footer row of label and reaction chips (`organise::badges`) sits under the text, never over it.
        let footer = crate::organise::badges::footer_height(view.item);
        let height = note_height(measured.height() + footer);
        if (height - size.y).abs() > 0.5 { Some(v2(size.x, height)) } else { None }
    }

    fn outline_radius(&self) -> f32 {
        CARD_RADIUS
    }

    fn double_click(&self, _item: &Item, _local: V2, _size: V2) -> DoubleClick {
        DoubleClick::Edit(Field::Main)
    }

    fn rich_text<'a>(&self, item: &'a Item, field: Field, size: V2, context: &RichContext) -> Option<CardText<'a>> {
        let (ItemKind::Note { text }, Field::Main) = (&item.kind, field) else { return None };
        let style = TextStyle {
            font_size: font_size_of(item),
            weight: Weight::Regular,
            text_color: item.style.text_color,
            background: rich_card::background_of(item.style.fill),
        };
        Some(CardText {
            source: text,
            min: Vec2::splat(NOTE_PAD),
            width: (size.x - NOTE_PAD * 2.0).max(1.0),
            look: rich_card::look(context, &style),
            editor_slack: 0.0,
            hint: "Start typing…",
            is_document: false,
            update: text_update,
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
        note_color_rows(ui, item, board, edits);
        text_size_row(ui, item, board, edits);
        let mut text = text.clone();
        let field = egui::TextEdit::multiline(&mut text).desired_rows(4).desired_width(f32::INFINITY);
        if ui.add(field).tooltip("The note's text as Markdown").changed() {
            edits.push(text_update(board, item.id, text));
        }
    }
}

/// The command that stores a note's or heading's new text.
pub fn text_update(board: BoardId, item: Id, text: String) -> Command {
    Command::ItemUpdate(command::ItemUpdate { text: Some(text), ..update(board, item) })
}

/// A note's height for text `text_height` high: padding around it, on the grid, never below the minimum.
fn note_height(text_height: f32) -> f32 {
    let padded = text_height + NOTE_PAD * 2.0;
    ((padded / HEIGHT_GRID).ceil() * HEIGHT_GRID).max(MIN_NOTE_HEIGHT)
}

fn is_transparent(item: &Item) -> bool {
    item.style.fill.0[3] == 0
}

/// The size of a note's text: its own (DR5.1) or the standard one.
fn font_size_of(item: &Item) -> f32 {
    item.font_size.unwrap_or(NOTE_FONT)
}

fn paint_placeholder(paint: &CardPaint<'_>, view: &CardView<'_>) {
    let geo = view.geo;
    let font_size = font_size_of(view.item);
    if !geo.shows_text(font_size) {
        return;
    }
    let wrap_width = view.transform.size.x - NOTE_PAD * 2.0;
    let pad = vec2(NOTE_PAD, NOTE_PAD);
    let empty = tr("Empty note");
    let (shape, _) = geo.text_block(paint.painter, empty, font_size, wrap_width, pad, theme::text_secondary());
    paint.painter.add(shape);
}

/// The note's text size (DR5.1): a number field in world units. The standard size, which a note starts with,
/// takes it back to the default (`item_update` `font_size`).
fn text_size_row(ui: &mut egui::Ui, item: &Item, board: BoardId, edits: &mut Vec<Command>) {
    let mut size = font_size_of(item);
    widgets::property_row(ui, "Text size", |ui| {
        let range = fc_core::MIN_NOTE_FONT_SIZE..=fc_core::MAX_NOTE_FONT_SIZE;
        let field = egui::DragValue::new(&mut size).range(range).speed(TEXT_SIZE_DRAG_SPEED).suffix(" px");
        let width = ui.available_width();
        if widgets::drag_value(ui, field, width).changed() {
            let change = command::ItemUpdate { font_size: Some(size), ..update(board, item.id) };
            edits.push(Command::ItemUpdate(change));
        }
    });
}

/// The note's colour (DR5.1, from the shared palette DR6.1) and its Transparent switch.
fn note_color_rows(ui: &mut egui::Ui, item: &Item, board: BoardId, edits: &mut Vec<Command>) {
    let mut is_transparent = is_transparent(item);
    if !is_transparent {
        let mut color = color_ref_of(item.style.fill);
        // ponytail: project colours aren't offered here, because `Card::inspector` doesn't get the workspace.
        let project = ProjectInfo::default();
        if color_picker::pick(ui, &mut color, &project) {
            let fill = color.fill(Theme::Light, &project.colors);
            edits.push(Command::ItemStyle(command::ItemStyle { fill: Some(fill), ..style(board, item.id) }));
        }
    }
    if ui.checkbox(&mut is_transparent, tr("Transparent")).changed() {
        let fill = if is_transparent { Rgba([255, 255, 255, 0]) } else { OPAQUE_NOTE_FILL };
        edits.push(Command::ItemStyle(command::ItemStyle { fill: Some(fill), ..style(board, item.id) }));
    }
}

fn style(board: BoardId, item: Id) -> command::ItemStyle {
    command::ItemStyle { board, item, ..Default::default() }
}

/// The palette colour whose light fill is `fill`, else `fill` as a custom colour.
pub(super) fn color_ref_of(fill: Rgba) -> ColorRef {
    let entry = PALETTE.iter().find(|entry| entry.light == fill);
    entry.map_or(ColorRef::Custom { rgba: fill }, |entry| ColorRef::Palette { name: entry.color })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_is_its_text_plus_padding_on_the_grid_and_never_below_the_minimum() {
        assert_eq!(note_height(0.0), MIN_NOTE_HEIGHT);
        assert_eq!(note_height(41.0), 68.0, "41 + 24 = 65, up to 68 on the 4 px grid");
    }

    #[test]
    fn a_palette_fill_reads_back_as_its_palette_colour_and_anything_else_as_custom() {
        let red = PALETTE.iter().find(|entry| entry.name == "red").unwrap();
        assert_eq!(color_ref_of(red.light), ColorRef::Palette { name: red.color });
        let odd = Rgba::rgb(1, 2, 3);
        assert_eq!(color_ref_of(odd), ColorRef::Custom { rgba: odd });
    }
}

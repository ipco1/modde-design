//! Heading (DR5.2): large rich text with no card behind it, to label areas of a board. Its box hugs the text;
//! resizing changes the font size. Body text is semibold, so a plain line reads as a heading.

use super::{Card, CardPaint, CardView, DoubleClick, update};
use crate::widgets::TooltipExt;
use crate::canvas::Field;
use crate::canvas::cards::note::text_update;
use crate::canvas::rich_card::{self, CardText, RichContext, TextStyle};
use crate::richtext::look::Weight;
use eframe::egui::{self, Vec2};
use fc_core::{BoardId, Command, Item, ItemKind, V2, command};

/// Smallest box a heading hugs down to (world units).
const MIN_LABEL_SIZE: V2 = V2 { x: 20.0, y: 10.0 };
/// Room the inline editor leaves to the right of the text, so typing doesn't wrap (world units).
const EDITOR_SLACK: f32 = 80.0;
/// Width a heading is measured at: wide enough that only its own line breaks end a line (world units).
const MEASURE_WIDTH: f32 = 100_000.0;
/// Added to the measured width when painting, so float noise never wraps the last word (world units).
const WRAP_SLACK: f32 = 1.0;
/// Font sizes the inspector slider offers (world units).
const INSPECTOR_FONT_SIZES: std::ops::RangeInclusive<f32> = 6.0..=160.0;

/// How the canvas draws a label's typeface (Design's Font and Weight, `fc_core::typeface`): Geist Mono in its
/// one weight, Inter in Regular, Medium or SemiBold. Bolder weights draw as SemiBold, the heaviest the app bundles.
fn weight_of(typeface: Option<&fc_core::typeface::Typeface>) -> Weight {
    let Some(typeface) = typeface else { return Weight::Semibold };
    if typeface.family.as_deref() == Some("Geist Mono") {
        return Weight::Mono;
    }
    match typeface.weight {
        0..=450 => Weight::Regular,
        451..=550 => Weight::Medium,
        _ => Weight::Semibold,
    }
}

pub struct TextCard;

impl Card for TextCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        let ctx = paint.painter.ctx();
        let context = RichContext::for_board(ctx, paint.ws, paint.board);
        let rich = self.rich_text(view.item, Field::Main, view.transform.size, &context)?;
        let measured = rich_card::measure(ctx, &rich, MEASURE_WIDTH);
        rich_card::paint(paint, view, &rich, &measured);
        let size = V2 {
            x: measured.natural_width.max(MIN_LABEL_SIZE.x),
            y: measured.height().max(MIN_LABEL_SIZE.y),
        };
        if (size - view.transform.size).length() > 0.5 { Some(size) } else { None }
    }

    fn double_click(&self, _item: &Item, _local: V2, _size: V2) -> DoubleClick {
        DoubleClick::Edit(Field::Main)
    }

    fn rich_text<'a>(&self, item: &'a Item, field: Field, size: V2, context: &RichContext) -> Option<CardText<'a>> {
        let (ItemKind::Text { text, font_size }, Field::Main) = (&item.kind, field) else { return None };
        let style = TextStyle {
            font_size: *font_size,
            weight: weight_of(item.typeface.as_ref()),
            text_color: item.style.text_color,
            background: rich_card::background_of(item.style.fill),
        };
        Some(CardText {
            source: text,
            min: Vec2::ZERO,
            width: size.x + WRAP_SLACK,
            look: rich_card::look(context, &style),
            editor_slack: EDITOR_SLACK,
            hint: "Heading",
            is_document: false,
            update: text_update,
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
        let mut text = text.clone();
        let mut font_size = *font_size;
        let field = egui::TextEdit::multiline(&mut text).desired_rows(2).desired_width(f32::INFINITY);
        if ui.add(field).tooltip("The heading's text as Markdown").changed() {
            edits.push(text_update(board, item.id, text));
        }
        if ui.add(egui::Slider::new(&mut font_size, INSPECTOR_FONT_SIZES).text("size")).changed() {
            let edit = command::ItemUpdate { font_size: Some(font_size), ..update(board, item.id) };
            edits.push(Command::ItemUpdate(edit));
        }
    }
}

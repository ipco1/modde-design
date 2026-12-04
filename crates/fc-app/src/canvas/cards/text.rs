//! Heading (DR5.2): large rich text with no card behind it, to label areas of a board. Its box hugs the text;
//! resizing changes the font size. Body text is semibold, so a plain line reads as a heading.
//!
//! In Design the same item is a text layer with its own settings (`fc_core::typography`, `text_typography`): a
//! family and weight drawn through `design::typefaces`, line height, spacing, alignment and case (applied by the
//! rich text layout), and a resizing mode. Auto width hugs the text as above; auto height keeps the width and
//! follows the text's height; fixed keeps both and places the text at the top, middle or bottom of the box.

use super::{Card, CardPaint, CardView, DoubleClick, update};
use crate::widgets::TooltipExt;
use crate::canvas::Field;
use crate::canvas::cards::note::text_update;
use crate::canvas::rich_card::{self, CardText, RichContext, TextStyle};
use crate::richtext::look::Weight;
use eframe::egui::{self, Vec2};
use crate::richtext::look::Typesetting;
use fc_core::typography::{TextResize, Typography, VerticalAlign};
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

/// The label's text settings, or the defaults when it has none.
fn typography_of(item: &Item) -> Typography {
    item.typeface.as_ref().map(|typeface| typeface.typography.clone()).unwrap_or_default()
}

/// The font families the words of a label set for themselves (E12.1).
fn span_families_of(item: &Item) -> Vec<String> {
    let ItemKind::Text { text, .. } = &item.kind else { return Vec::new() };
    fc_core::richtext::span_families_of(text)
}

/// Starts loading the faces of the families the label's words set for themselves; `typesetting_of` reads them back.
fn resolve_span_faces(ctx: &egui::Context, project_fonts: &[fc_core::project_info::ProjectFont], item: &Item) {
    let fallback = fc_core::typeface::Typeface::default();
    let typeface = item.typeface.as_ref().unwrap_or(&fallback);
    for family in span_families_of(item) {
        let is_italic = typeface.typography.is_italic;
        crate::design::typefaces::resolve_family(ctx, project_fonts, &family, typeface.weight, is_italic);
    }
}

/// How the layout draws a label's settings. `None` for a label without any (a Draft heading), unless its words set
/// a family of their own (E12.1).
fn typesetting_of(item: &Item) -> Option<Typesetting> {
    let families = span_families_of(item);
    let fallback;
    let typeface = match item.typeface.as_ref() {
        Some(typeface) => typeface,
        None if !families.is_empty() => {
            fallback = fc_core::typeface::Typeface::default();
            &fallback
        }
        None => return None,
    };
    let typography = &typeface.typography;
    let span_faces = families
        .into_iter()
        .filter_map(|family| {
            let faces = crate::design::typefaces::cached_family(&family, typeface.weight, typography.is_italic)?;
            Some((family, faces))
        })
        .collect();
    Some(Typesetting {
        faces: crate::design::typefaces::cached(Some(typeface)),
        span_faces,
        line_height: typography.line_height_percent.map(|percent| percent / 100.0),
        letter_spacing: typography.letter_spacing_percent / 100.0,
        paragraph_spacing: typography.paragraph_spacing,
        align: typography.align,
        case: typography.case,
        is_italic: typography.is_italic,
        max_lines: typography.max_lines,
    })
}

/// How far down a fixed box its text starts (world units).
fn vertical_offset(align: VerticalAlign, box_height: f32, text_height: f32) -> f32 {
    let room = (box_height - text_height).max(0.0);
    match align {
        VerticalAlign::Top => 0.0,
        VerticalAlign::Middle => room * 0.5,
        VerticalAlign::Bottom => room,
    }
}

impl Card for TextCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        let ctx = paint.painter.ctx();
        // Starts loading the label's faces; `rich_text` reads them back through `typefaces::cached`.
        let project_fonts = &paint.ws.project_info(paint.board).fonts;
        crate::design::typefaces::resolve(ctx, project_fonts, view.item.typeface.as_ref());
        resolve_span_faces(ctx, project_fonts, view.item);
        let context = RichContext::for_board(ctx, paint.ws, paint.board);
        let mut rich = self.rich_text(view.item, Field::Main, view.transform.size, &context)?;
        let typography = typography_of(view.item);
        let measure_width = match typography.resize {
            TextResize::AutoWidth => MEASURE_WIDTH,
            TextResize::AutoHeight | TextResize::Fixed => view.transform.size.x,
        };
        // Not measured yet while this frame's layout time is spent: the label waits for a later frame.
        let measured = rich_card::try_measure(ctx, &rich, measure_width)?;
        if typography.resize == TextResize::Fixed {
            rich.min.y += vertical_offset(typography.vertical_align, view.transform.size.y, measured.height());
        }
        rich_card::paint(paint, view, &rich, &measured);
        let size = match typography.resize {
            TextResize::AutoWidth => V2 {
                x: measured.natural_width.max(MIN_LABEL_SIZE.x),
                y: measured.height().max(MIN_LABEL_SIZE.y),
            },
            TextResize::AutoHeight => V2 { x: view.transform.size.x, y: measured.height().max(MIN_LABEL_SIZE.y) },
            TextResize::Fixed => return None,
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
        let mut look = rich_card::look(context, &style);
        look.typesetting = typesetting_of(item);
        let is_auto_width = typography_of(item).resize == TextResize::AutoWidth;
        Some(CardText {
            source: text,
            min: Vec2::ZERO,
            width: if is_auto_width { size.x + WRAP_SLACK } else { size.x },
            look,
            editor_slack: if is_auto_width { EDITOR_SLACK } else { 0.0 },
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

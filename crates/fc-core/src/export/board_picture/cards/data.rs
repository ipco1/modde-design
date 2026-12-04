//! Cards that show what the project holds or what people said: swatches, font samples and comments.

use super::{line, paragraph, placeholder, plate};
use crate::author::Author;
use crate::color::palette;
use crate::export::board_picture::Context;
use crate::export::board_picture::look::{
    BODY, BODY_LINE, BORDER, CARD_RADIUS, GAP, INK, INK_MUTED, PADDING, SMALL, SMALL_LINE, WHITE,
};
use crate::export::board_picture::svg::{Anchor, Area, Font, Look, Svg};
use crate::export::board_picture::text::{self, MEDIUM, MONO_FAMILY, REGULAR, SEMIBOLD};
use crate::kinds::swatch::value_text;
use crate::kinds::{ColorFormat, CommentThread, FontSample, Swatch, SwatchStyle};
use crate::model::Rgba;
use crate::richtext;

/// Room under a card's colour block for the name and the value (world units).
const SWATCH_CAPTION: f32 = 52.0;
/// A chip swatch's dot (world units).
const CHIP_DOT: f32 = 24.0;
/// A comment: avatar side, and the most lines a message gets.
const AVATAR: f32 = 20.0;
const MESSAGE_LINES: usize = 3;
/// Opacity of a resolved comment.
const RESOLVED_OPACITY: f32 = 0.6;
/// Font card: the sample's size, the room a sample row takes and the most weights written.
const SAMPLE_SIZE: f32 = 24.0;
const SAMPLE_ROW: f32 = 36.0;
const MAX_WEIGHTS: usize = 4;

/// A project colour: a block of it with its name and value, or all its formats, or a chip.
pub(super) fn swatch(context: &Context<'_>, svg: &mut Svg, swatch: &Swatch, area: Area) {
    let Some(project_color) = context.plan.facts.colors.iter().find(|color| color.id == swatch.color) else {
        placeholder(context, svg, area, CARD_RADIUS, "Colour removed");
        return;
    };
    let color = Rgba::from(project_color.value);
    let name = Font::new(BODY - 1.0, SEMIBOLD, INK);
    let value = Font::new(SMALL - 1.0, REGULAR, INK_MUTED).family(Some(MONO_FAMILY));
    let shown = value_text(project_color.value, swatch.format);
    match swatch.style {
        SwatchStyle::Classic => {
            plate(svg, area, WHITE);
            let block = Area::new(0.0, 0.0, area.w, (area.h - SWATCH_CAPTION).max(0.0));
            svg.rect(block, CARD_RADIUS, Look::fill(color));
            let top = block.bottom() + GAP * 0.5;
            line(
                context,
                svg,
                (PADDING, top),
                area.w - PADDING * 2.0,
                &project_color.name,
                &name,
            );
            if let Some(text) = &shown {
                line(
                    context,
                    svg,
                    (PADDING, top + BODY_LINE),
                    area.w - PADDING * 2.0,
                    text,
                    &value,
                );
            }
        }
        SwatchStyle::Spec => {
            plate(svg, area, WHITE);
            let block = Area::new(0.0, 0.0, area.w, area.h * SPEC_BLOCK_SHARE);
            svg.rect(block, CARD_RADIUS, Look::fill(color));
            let mut top = block.bottom() + GAP * 0.5;
            line(
                context,
                svg,
                (PADDING, top),
                area.w - PADDING * 2.0,
                &project_color.name,
                &name,
            );
            top += BODY_LINE;
            for format in ColorFormat::SHOWN {
                if top + SMALL_LINE > area.bottom() {
                    break;
                }
                let Some(text) = value_text(project_color.value, format) else {
                    continue;
                };
                line(
                    context,
                    svg,
                    (PADDING, top),
                    SPEC_LABEL,
                    format.label(),
                    &Font::new(SMALL - 1.0, MEDIUM, INK_MUTED),
                );
                line(
                    context,
                    svg,
                    (PADDING + SPEC_LABEL, top),
                    area.w - PADDING * 2.0 - SPEC_LABEL,
                    &text,
                    &value,
                );
                top += SMALL_LINE;
            }
        }
        SwatchStyle::Chip => {
            svg.rect(area, area.h.min(area.w) * 0.5, Look::fill(WHITE).stroked(BORDER, 1.0));
            let dot = Area::new(8.0, (area.h - CHIP_DOT) * 0.5, CHIP_DOT, CHIP_DOT);
            svg.ellipse(dot, Look::fill(color));
            let left = dot.right() + GAP;
            let width = area.right() - left - PADDING;
            let top = if shown.is_some() {
                area.h * 0.5 - BODY_LINE * 0.9
            } else {
                (area.h - BODY_LINE) * 0.5
            };
            line(context, svg, (left, top), width, &project_color.name, &name);
            if let Some(text) = &shown {
                line(context, svg, (left, top + BODY_LINE * 0.9), width, text, &value);
            }
        }
    }
}

/// Share of a spec swatch's height its colour block takes, and the column its format names take (world units).
const SPEC_BLOCK_SHARE: f32 = 0.4;
const SPEC_LABEL: f32 = 40.0;

/// A project font: its family and weights, and a sample set in it, one line per weight.
pub(super) fn font(context: &Context<'_>, svg: &mut Svg, sample: &FontSample, area: Area) {
    plate(svg, area, WHITE);
    let Some(project_font) = context.plan.facts.fonts.iter().find(|font| font.id == sample.font) else {
        placeholder(context, svg, area, CARD_RADIUS, "Font removed");
        return;
    };
    let inner = area.inset(FONT_PADDING);
    let weights: Vec<u16> = if sample.weights.is_empty() {
        project_font.weights.clone()
    } else {
        sample.weights.clone()
    };
    let weights: Vec<u16> = if weights.is_empty() { vec![REGULAR] } else { weights };
    let family = project_font.family.as_str();
    line(
        context,
        svg,
        (inner.x, inner.y),
        inner.w,
        family,
        &Font::new(BODY - 1.0, SEMIBOLD, INK),
    );
    let mut top = inner.y + BODY_LINE + GAP * 0.5;
    let words = richtext::plain_text(text::capped(sample.sample_text()));
    for weight in weights.into_iter().take(MAX_WEIGHTS) {
        if top + SAMPLE_ROW > inner.bottom() + 0.5 {
            break;
        }
        let label = format!("{} {weight}", crate::kinds::font::weight_name(weight));
        line(
            context,
            svg,
            (inner.x, top),
            inner.w,
            &label,
            &Font::new(SMALL - 1.0, REGULAR, INK_MUTED),
        );
        let sample_font = Font::new(SAMPLE_SIZE, weight, INK).family(Some(family));
        line(context, svg, (inner.x, top + SMALL_LINE), inner.w, &words, &sample_font);
        top += SAMPLE_ROW + SMALL_LINE;
    }
}

/// Padding of a font card (world units).
const FONT_PADDING: f32 = 16.0;

/// A comment thread: who wrote each message and what, oldest first, faded once it is resolved.
pub(super) fn comment(context: &Context<'_>, svg: &mut Svg, thread: &CommentThread, area: Area) {
    if thread.is_resolved {
        svg.open(&format!(r#"opacity="{RESOLVED_OPACITY}""#));
    }
    plate(svg, area, WHITE);
    let inner = area.inset(PADDING);
    let mut top = inner.y;
    if thread.is_resolved {
        let font = Font::new(SMALL - 1.0, MEDIUM, INK_MUTED).anchored(Anchor::End);
        line(context, svg, (inner.right(), top), inner.w, "Resolved", &font);
    }
    for message in &thread.messages {
        let needed = AVATAR + SMALL_LINE;
        if top + needed > inner.bottom() {
            break;
        }
        let name = author_name(&message.posted.by);
        let initial: String = name
            .chars()
            .next()
            .map(|first| first.to_uppercase().collect())
            .unwrap_or_default();
        let avatar = Area::new(inner.x, top, AVATAR, AVATAR);
        svg.ellipse(avatar, Look::fill(palette::mix(WHITE, INK_MUTED, 0.2)));
        let initial_font = Font::new(SMALL - 1.0, SEMIBOLD, INK).anchored(Anchor::Middle);
        line(
            context,
            svg,
            (avatar.center().x, top + (AVATAR - SMALL_LINE) * 0.5),
            AVATAR,
            &initial,
            &initial_font,
        );
        let left = inner.x + AVATAR + GAP;
        let width = inner.right() - left;
        line(
            context,
            svg,
            (left, top + (AVATAR - SMALL_LINE) * 0.5),
            width,
            &name,
            &Font::new(SMALL, SEMIBOLD, INK),
        );
        let words = richtext::plain_text(text::capped(&message.text));
        let room = Area::new(
            left,
            top + AVATAR,
            width,
            (inner.bottom() - top - AVATAR).min(SMALL_LINE * 1.3 * MESSAGE_LINES as f32),
        );
        let end = paragraph(
            context,
            svg,
            room,
            &words,
            &Font::new(SMALL + 1.0, REGULAR, INK),
            BODY_LINE - 2.0,
        );
        top = end.max(top + AVATAR) + GAP * 1.5;
    }
    if thread.is_resolved {
        svg.close();
    }
}

/// How the app names an author on a comment.
fn author_name(author: &Author) -> String {
    match author {
        Author::User => "You".to_owned(),
        Author::Agent { client } => format!("You via {client}"),
        // ponytail: the picture has no people list here, so a room member shows by number; pass the people in when
        // room comments are drawn in board pictures.
        Author::Member { person } => format!("Person {person}"),
        Author::MemberAgent { client, person } => format!("Person {person} via {client}"),
    }
}

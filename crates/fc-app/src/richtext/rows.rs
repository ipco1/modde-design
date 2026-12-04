//! Rows that keep their line breaks and places at every zoom.
//!
//! egui places glyphs on whole pixels (with quarter-pixel bins for the bitmaps) and rounds every row's height to a
//! pixel, at the size the text is laid out at. So a text laid out at another zoom is not the same text scaled: a row
//! that just fits at one zoom is a pixel too wide at another and wraps, and the rows add up their rounding, so a
//! long note drifts a few pixels against its card. Text laid out per zoom showed both while zooming.
//!
//! The fix is one reference layout per text, made at the scale cards are measured at (`rich_card::MEASURE_SCALE`),
//! that decides the rows. Every other layout of the same text ([`super::layout::layout_pinned`]) is told where the
//! reference wrapped ([`RowPlan`]): each wrapped row becomes its own paragraph ([`with_breaks`]), with no wrap
//! width left to break anywhere else, and the rows are then put where the reference had them, times the scale and
//! rounded to the pixel one by one ([`pin`]), so the rounding never adds up. The rows are joined again
//! ([`join_rows`]): the galley still holds the source char for char, so carets, selections, search marks and link
//! targets map as before.
//!
//! Justified text is spread here too ([`justify`]), over the spaces of every row but a line's last, in the reference
//! and in pinned layouts alike: egui only justifies rows it wrapped itself.

use eframe::egui::text::{Galley, LayoutJob};
use eframe::egui::{Pos2, Rect, Vec2, pos2};
use std::ops::Range;
use std::sync::Arc;

/// The scale a reference layout is made at: one layout point per world unit, the scale cards measure at.
pub const REFERENCE_SCALE: f32 = 1.0;

/// Where a reference layout wrapped and placed its rows, in world units. Built from a laid-out galley with
/// [`RowPlan::of`]; every layout of the same text at another scale keeps it.
#[derive(Clone, Debug, PartialEq)]
pub struct RowPlan {
    /// Char indices (into the galley's text) where a row starts that the row before did not end with a line break,
    /// in order.
    soft_breaks: Vec<usize>,
    /// The top-left corner of every row, world units from the text's origin.
    row_positions: Vec<Pos2>,
    /// The text's height in world units, its trailing box padding included.
    height: f32,
}

impl RowPlan {
    /// The rows of `galley`, laid out at `scale` screen points per world unit. `None` for a truncated text: its
    /// galley lost the characters after the "…", so its rows can't be matched by character.
    pub fn of(galley: &Galley, scale: f32) -> Option<RowPlan> {
        if galley.elided || scale <= 0.0 {
            return None;
        }
        let mut soft_breaks = Vec::new();
        let mut row_positions = Vec::with_capacity(galley.rows.len());
        let mut char_index = 0;
        let mut previous_ended_line = true;
        for row in &galley.rows {
            if !previous_ended_line {
                soft_breaks.push(char_index);
            }
            row_positions.push((row.pos.to_vec2() / scale).to_pos2());
            char_index += row.glyphs.len() + usize::from(row.ends_with_newline);
            previous_ended_line = row.ends_with_newline;
        }
        Some(RowPlan { soft_breaks, row_positions, height: galley.rect.max.y / scale })
    }

    /// Only the row positions of `galley` (laid out at `scale`), even of a truncated text: for plain text whose
    /// rows are rebuilt from the glyphs the reference shows, which needs no breaks.
    pub fn positions_of(galley: &Galley, scale: f32) -> RowPlan {
        let row_positions = galley.rows.iter().map(|row| (row.pos.to_vec2() / scale).to_pos2()).collect();
        RowPlan { soft_breaks: Vec::new(), row_positions, height: galley.rect.max.y / scale }
    }

    /// The soft breaks inside `chars` (a line's chars in the galley), as offsets from its start. A break at the
    /// line's first char is left out: it would only make an empty row.
    pub fn breaks_in(&self, chars: Range<usize>) -> Vec<usize> {
        let first = self.soft_breaks.partition_point(|&index| index <= chars.start);
        let inside = self.soft_breaks[first..].iter().take_while(|&&index| index < chars.end);
        inside.map(|&index| index - chars.start).collect()
    }
}

/// `job` with a line break before each char offset in `breaks` (sorted), so each wrapped row of the reference is a
/// paragraph of its own. Every piece keeps its section's format; only a section's first piece keeps its leading
/// space.
pub fn with_breaks(job: &LayoutJob, breaks: &[usize]) -> LayoutJob {
    let mut forced = LayoutJob { sections: Vec::new(), text: String::new(), ..job.clone() };
    let mut pending = breaks.iter().copied().peekable();
    let mut char_index = 0;
    for section in &job.sections {
        let text = &job.text[section.byte_range.start.0..section.byte_range.end.0];
        let mut piece_start = 0;
        let mut leading_space = section.leading_space;
        for (byte, _) in text.char_indices() {
            let mut is_break = false;
            while pending.next_if(|&at| at <= char_index).is_some() {
                is_break = true;
            }
            if is_break {
                if byte > piece_start {
                    forced.append(&text[piece_start..byte], leading_space, section.format.clone());
                    leading_space = 0.0;
                }
                forced.append("\n", 0.0, section.format.clone());
                piece_start = byte;
            }
            char_index += 1;
        }
        if piece_start < text.len() {
            forced.append(&text[piece_start..], leading_space, section.format.clone());
        }
    }
    forced.break_on_newline = true;
    forced
}

/// Joins the paragraphs [`with_breaks`] made back into one line's wrapped rows: no row ends with a line break, so
/// the galley's rows count the line's chars exactly (the inserted breaks were never glyphs).
pub fn join_rows(galley: &mut Galley) {
    for row in &mut galley.rows {
        row.ends_with_newline = false;
    }
}

/// Whether pinned rows sit on whole pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowSnap {
    /// Each row rounded to the pixel on its own: for text drawn as laid out, which then stays sharp.
    ToPixels,
    /// Exactly where the plan has them: for text drawn scaled between zoom steps, whose rows land between pixels
    /// anyway, so that rounding adds nothing to how far a glyph moves from one step's layout to the next.
    Exact,
}

/// Puts every row of `galley` (laid out at `scale`) where `plan` has it, rounded to the pixel one row at a time
/// when `snap` says so, and gives the galley the plan's height. False, with nothing changed, when the rows don't
/// match the plan (a text that changed since the plan was made).
pub fn pin(galley: &mut Galley, plan: &RowPlan, scale: f32, pixels_per_point: f32, snap: RowSnap) -> bool {
    if galley.rows.len() != plan.row_positions.len() {
        return false;
    }
    let round = |value: f32| match snap {
        RowSnap::ToPixels => (value * scale * pixels_per_point).round() / pixels_per_point,
        RowSnap::Exact => value * scale,
    };
    let mut rect = Rect::ZERO;
    let mut mesh_bounds = Rect::NOTHING;
    for (row, world) in galley.rows.iter_mut().zip(&plan.row_positions) {
        row.pos = pos2(round(world.x), round(world.y));
        rect |= Rect::from_min_size(row.pos, row.size);
        mesh_bounds |= row.visuals.mesh_bounds.translate(row.pos.to_vec2());
    }
    galley.rect = Rect::from_min_max(rect.min, pos2(rect.max.x, plan.height * scale));
    galley.mesh_bounds = mesh_bounds;
    true
}

/// Spreads every row of a line's `galley` but the last to `width` (layout points), by widening its spaces. The
/// spaces at a row's end don't count. Glyphs move by whole pixels, so the text stays sharp.
// ponytail: an underline or strikethrough under justified text keeps its unspread length; spread the line
// segments too if justified, underlined Design text becomes common.
pub fn justify(galley: &mut Galley, width: f32, pixels_per_point: f32) {
    let Some(last) = galley.rows.len().checked_sub(1) else { return };
    for placed in &mut galley.rows[..last] {
        let row = Arc::make_mut(&mut placed.row);
        let Some(end) = row.glyphs.iter().rposition(|glyph| !glyph.chr.is_whitespace()) else { continue };
        let space_count = row.glyphs[..end].iter().filter(|glyph| glyph.chr.is_whitespace()).count();
        let room = width - row.glyphs[end].max_x();
        if space_count == 0 || room <= 0.0 {
            continue;
        }
        let per_space = room / space_count as f32;
        let mut shift: f32 = 0.0;
        for index in 0..row.glyphs.len() {
            let snapped = (shift * pixels_per_point).round() / pixels_per_point;
            let glyph = &mut row.glyphs[index];
            glyph.pos.x += snapped;
            if !glyph.uv_rect.is_nothing() {
                let first = glyph.first_vertex as usize;
                let vertices = row.visuals.mesh.vertices.get_mut(first..first + 4).unwrap_or_default();
                for vertex in vertices {
                    vertex.pos.x += snapped;
                }
            }
            if index < end && glyph.chr.is_whitespace() {
                shift += per_space;
            }
        }
        row.size.x = row.size.x.max(width);
        row.visuals.mesh_bounds = row.visuals.mesh.calc_bounds();
    }
}

/// `galley` scaled by `factor` around its origin and moved by `offset` (screen points), glyphs, rows and mesh
/// alike, so it paints, hit-tests and marks words as if it had been laid out at the larger or smaller size.
/// Costs a copy of the rows: only for text drawn between zoom steps (see `zoom.rs`).
pub fn scaled(galley: &Galley, factor: f32, offset: Vec2) -> Galley {
    let mut scaled = galley.clone();
    let move_point = |point: Pos2| (point.to_vec2() * factor + offset).to_pos2();
    for placed in &mut scaled.rows {
        placed.pos = move_point(placed.pos);
        let row = Arc::make_mut(&mut placed.row);
        row.size *= factor;
        for glyph in &mut row.glyphs {
            glyph.pos = (glyph.pos.to_vec2() * factor).to_pos2();
            glyph.advance_width *= factor;
            glyph.line_height *= factor;
            glyph.font_ascent *= factor;
            glyph.font_height *= factor;
            glyph.font_face_ascent *= factor;
            glyph.font_face_height *= factor;
        }
        for vertex in &mut row.visuals.mesh.vertices {
            vertex.pos = (vertex.pos.to_vec2() * factor).to_pos2();
        }
        row.visuals.mesh_bounds = scale_rect(row.visuals.mesh_bounds, factor, Vec2::ZERO);
    }
    scaled.rect = scale_rect(galley.rect, factor, offset);
    scaled.mesh_bounds = scale_rect(galley.mesh_bounds, factor, offset);
    scaled
}

fn scale_rect(rect: Rect, factor: f32, offset: Vec2) -> Rect {
    if !rect.is_finite() {
        return rect;
    }
    let move_point = |point: Pos2| (point.to_vec2() * factor + offset).to_pos2();
    Rect::from_min_max(move_point(rect.min), move_point(rect.max))
}

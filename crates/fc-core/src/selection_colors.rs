//! Selection colors (Design properties panel, after Figma): every distinct solid colour used inside a selection,
//! and one command that swaps a colour for another everywhere in it.
//!
//! "Used" is what paints: an item's own fill and stroke (a text label's text colour, an icon's colour), the solid
//! fills of [`crate::paint::Paint::fills`] and the strokes of [`crate::paint::Paint::strokes`]. A frame or a group
//! brings everything inside it. Gradients, images and effects are left out.
//!
//! [`collect`] is read-only. [`PaintReplaceColor`] is wrapped by `Command::Paint` (MCP `paint_replace_color`): one
//! dispatch, so one undo step, however many layers change.

use crate::command::{CommandError, Outcome};
use crate::kinds::frame;
use crate::model::{Document, Id, Item, ItemKind, Rgba};
use crate::paint::{self, FillKind};
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Most distinct colours [`collect`] returns. A board of generated art can use thousands; the panel shows a few
/// and "See all" shows the rest, and nothing needs more than this.
pub const MAX_COLORS: usize = 256;

/// One distinct colour of a selection and how many places paint with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SelectionColor {
    pub color: Rgba,
    pub uses: u32,
}

/// Swaps a colour for another in a selection and everything inside it (Design properties panel: a row of Selection
/// colors). Every place that paints exactly `from` (fills, strokes, text colour, including a hidden fill or stroke)
/// takes `to`, alpha included. A fill or stroke that followed a variable stops following it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PaintReplaceColor {
    pub board: BoardId,
    /// The layers to change, with what is inside them (a frame's or group's content).
    pub items: Vec<Id>,
    /// The colour to replace, as `[r, g, b, a]`.
    pub from: Rgba,
    /// The colour it becomes, as `[r, g, b, a]`.
    pub to: Rgba,
}

/// The colours painted by `roots` and everything inside them, in the order they first appear (back to front), at
/// most [`MAX_COLORS`]. One pass over the board.
pub fn collect(doc: &Document, roots: &[Id]) -> Vec<SelectionColor> {
    let mut colors: Vec<SelectionColor> = Vec::new();
    for item in covered(doc, roots) {
        for color in painted_colors(item) {
            match colors.iter().position(|known| known.color == color) {
                Some(index) => colors[index].uses += 1,
                None if colors.len() < MAX_COLORS => colors.push(SelectionColor { color, uses: 1 }),
                None => {}
            }
        }
    }
    colors
}

/// How many items `roots` cover, themselves included: what the panel needs to tell a lone shape (its own Fill and
/// Stroke sections say it all) from a selection with content.
pub fn covered_count(doc: &Document, roots: &[Id]) -> usize {
    covered(doc, roots).count()
}

pub(crate) fn apply(doc: &mut Document, cmd: &PaintReplaceColor) -> Result<Outcome, CommandError> {
    if let Some(missing) = cmd.items.iter().find(|id| doc.item(**id).is_none()) {
        return Err(CommandError(format!("item {missing} does not exist on this board")));
    }
    let covered_ids: HashSet<Id> = covered(doc, &cmd.items).map(|item| item.id).collect();
    let mut changed = Vec::new();
    for item in doc.items.iter_mut().filter(|item| covered_ids.contains(&item.id)) {
        if replace_in(item, cmd.from, cmd.to) {
            changed.push(item.id);
        }
    }
    if changed.is_empty() {
        return Err(CommandError(format!("the selection paints nothing with {:?}", cmd.from.0)));
    }
    Ok(Outcome { items: changed, ..Default::default() })
}

/// The items `roots` stand for: themselves and everything inside them, through frames and groups.
fn covered<'a>(doc: &'a Document, roots: &[Id]) -> impl Iterator<Item = &'a Item> {
    let parents = frame::parents(doc);
    let roots: HashSet<Id> = roots.iter().copied().collect();
    doc.items.iter().filter(move |item| {
        let mut current = Some(item.id);
        for _ in 0..frame::MAX_DEPTH {
            let Some(id) = current else { return false };
            if roots.contains(&id) {
                return true;
            }
            current = doc.item(id).and_then(|found| found.group.or_else(|| parents.get(&id).copied()));
        }
        false
    })
}

/// Whether the item's own `style.fill` is a fill the item paints (shapes, frames, icons).
fn paints_own_fill(kind: &ItemKind) -> bool {
    paint::takes_fills(kind) || matches!(kind, ItemKind::Icon(_))
}

/// The solid colours the item paints with, in painting order (one entry per place).
fn painted_colors(item: &Item) -> Vec<Rgba> {
    let mut colors = Vec::new();
    if paints_own_fill(&item.kind)
        && let Some((color, true)) = paint::first_fill(item)
    {
        colors.push(color);
    }
    if matches!(item.kind, ItemKind::Text { .. }) && item.style.text_color.0[3] > 0 {
        colors.push(item.style.text_color);
    }
    if let Some(paint) = &item.paint {
        for fill in paint.fills.iter().filter(|fill| fill.is_visible) {
            if let FillKind::Solid { color } = &fill.kind {
                colors.push(*color);
            }
        }
    }
    if paint::takes_fills(&item.kind) {
        colors.extend(paint::strokes(item).map(|stroke| stroke.color));
    } else if let Some(paint) = &item.paint {
        colors.extend(paint.strokes.iter().filter(|stroke| stroke.is_painted()).map(|stroke| stroke.color));
    }
    colors
}

/// Swaps `from` for `to` in every colour slot of the item, hidden ones too. Returns whether anything changed.
fn replace_in(item: &mut Item, from: Rgba, to: Rgba) -> bool {
    let mut is_changed = false;
    let swap = |slot: &mut Rgba| {
        if *slot == from {
            *slot = to;
            true
        } else {
            false
        }
    };
    let mut own_fill_changed = false;
    let mut own_stroke_changed = false;
    let mut text_changed = false;
    if paints_own_fill(&item.kind) {
        own_fill_changed |= swap(&mut item.style.fill);
        if let Some(hidden) = item.paint.as_mut().and_then(|paint| paint.hidden_fill.as_mut()) {
            own_fill_changed |= swap(hidden);
        }
    }
    if paint::takes_fills(&item.kind) {
        own_stroke_changed |= swap(&mut item.style.stroke);
        if let Some(hidden) = item.paint.as_mut().and_then(|paint| paint.hidden_stroke.as_mut()) {
            own_stroke_changed |= swap(hidden);
        }
    }
    if matches!(item.kind, ItemKind::Text { .. }) {
        text_changed |= swap(&mut item.style.text_color);
    }
    is_changed |= own_fill_changed | own_stroke_changed | text_changed;
    if let Some(paint) = item.paint.as_mut() {
        for fill in paint.fills.iter_mut() {
            if let FillKind::Solid { color } = &mut fill.kind {
                is_changed |= swap(color);
            }
        }
        for stroke in paint.strokes.iter_mut() {
            is_changed |= swap(&mut stroke.color);
        }
    }
    if let Some(tokens) = item.tokens.as_mut() {
        // A bound colour would be painted back by the variable on the next command.
        if own_fill_changed {
            tokens.fill = None;
        }
        if own_stroke_changed {
            tokens.stroke = None;
        }
        if text_changed || own_fill_changed {
            tokens.color = None;
        }
    }
    if item.tokens.as_ref().is_some_and(|tokens| tokens.is_empty()) {
        item.tokens = None;
    }
    is_changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::author::{Author, Stamp};
    use crate::command::{self, Command, ItemCreate, ItemStyle};
    use crate::kinds::frame::Frame;
    use crate::math::{V2, v2};
    use crate::paint::{PaintCommand, PaintUpdate, StrokeLayer};
    use crate::workspace::Workspace;

    const WHITE: Rgba = Rgba::rgb(255, 255, 255);
    const GREY: Rgba = Rgba::rgb(217, 217, 217);
    const RED: Rgba = Rgba::rgb(255, 0, 0);
    const BLACK: Rgba = Rgba::rgb(0, 0, 0);
    const BLUE: Rgba = Rgba::rgb(0, 0, 255);

    fn stamp() -> Stamp {
        Stamp { by: Author::User, at_ms: 0 }
    }

    fn run(workspace: &mut Workspace, cmd: Command) -> Result<Outcome, CommandError> {
        command::apply(workspace, &cmd, &stamp())
    }

    fn create(workspace: &mut Workspace, board: BoardId, kind: ItemKind, pos: V2, size: V2) -> Id {
        let create = ItemCreate { board, kind, pos: Some(pos), size: Some(size), name: None, wall: None, index: None };
        run(workspace, Command::ItemCreate(create)).unwrap().items[0]
    }

    fn style(workspace: &mut Workspace, board: BoardId, item: Id, fill: Rgba, stroke: Option<Rgba>) {
        let width = stroke.map(|_| 4.0);
        let style = ItemStyle { board, item, fill: Some(fill), stroke, stroke_width: width, ..Default::default() };
        run(workspace, Command::ItemStyle(style)).unwrap();
    }

    /// A white frame holding a grey rect with a red stroke and a black ellipse, plus a blue rect elsewhere.
    fn scene() -> (Workspace, BoardId, [Id; 4]) {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Design");
        let frame = create(&mut workspace, board, ItemKind::Frame(Frame::default()), V2::ZERO, v2(400.0, 400.0));
        let card = create(&mut workspace, board, ItemKind::Rect { radius: 0.0 }, v2(0.0, -50.0), v2(100.0, 100.0));
        let dot = create(&mut workspace, board, ItemKind::Ellipse, v2(0.0, 100.0), v2(40.0, 40.0));
        let outside = create(&mut workspace, board, ItemKind::Rect { radius: 0.0 }, v2(900.0, 0.0), v2(50.0, 50.0));
        style(&mut workspace, board, frame, WHITE, None);
        style(&mut workspace, board, card, GREY, Some(RED));
        style(&mut workspace, board, dot, BLACK, None);
        style(&mut workspace, board, outside, BLUE, None);
        (workspace, board, [frame, card, dot, outside])
    }

    fn doc(workspace: &Workspace, board: BoardId) -> &Document {
        &workspace.board(board).unwrap().doc
    }

    fn replace(board: BoardId, items: &[Id], from: Rgba, to: Rgba) -> Command {
        Command::Paint(PaintCommand::ReplaceColor(PaintReplaceColor { board, items: items.to_vec(), from, to }))
    }

    #[test]
    fn a_frame_lists_every_distinct_colour_inside_it_and_nothing_outside() {
        let (workspace, board, [frame, ..]) = scene();
        let colors: Vec<Rgba> = collect(doc(&workspace, board), &[frame]).iter().map(|entry| entry.color).collect();
        assert_eq!(colors, vec![WHITE, GREY, RED, BLACK]);
        assert_eq!(covered_count(doc(&workspace, board), &[frame]), 3);
    }

    #[test]
    fn a_colour_used_twice_is_one_row_with_its_count() {
        let (mut workspace, board, [frame, _, dot, _]) = scene();
        style(&mut workspace, board, dot, GREY, None);
        let colors = collect(doc(&workspace, board), &[frame]);
        let grey = colors.iter().find(|entry| entry.color == GREY).unwrap();
        assert_eq!(grey.uses, 2);
        assert_eq!(colors.len(), 3);
    }

    #[test]
    fn stacked_fills_and_strokes_and_a_texts_colour_count() {
        let (mut workspace, board, [frame, card, ..]) = scene();
        let label = create(&mut workspace, board, ItemKind::Text { text: "Hi".into(), font_size: 16.0 }, v2(0.0, 150.0), v2(40.0, 20.0));
        let ink = ItemStyle { board, item: label, text_color: Some(Rgba::rgb(1, 2, 3)), ..Default::default() };
        run(&mut workspace, Command::ItemStyle(ink)).unwrap();
        let update = PaintUpdate {
            board,
            item: card,
            fills: Some(vec![paint::Fill::solid(Rgba::rgb(9, 9, 9))]),
            strokes: Some(vec![StrokeLayer::new(Rgba::rgb(8, 8, 8), 2.0)]),
            ..Default::default()
        };
        run(&mut workspace, Command::Paint(PaintCommand::Update(update))).unwrap();
        let colors: Vec<Rgba> = collect(doc(&workspace, board), &[frame]).iter().map(|entry| entry.color).collect();
        for expected in [Rgba::rgb(1, 2, 3), Rgba::rgb(9, 9, 9), Rgba::rgb(8, 8, 8)] {
            assert!(colors.contains(&expected), "{expected:?} in {colors:?}");
        }
    }

    #[test]
    fn replacing_a_colour_changes_it_everywhere_in_the_selection_in_one_step() {
        let (mut workspace, board, [frame, card, dot, outside]) = scene();
        style(&mut workspace, board, dot, GREY, None);
        let hidden = PaintUpdate { board, item: card, is_fill_visible: Some(false), ..Default::default() };
        run(&mut workspace, Command::Paint(PaintCommand::Update(hidden))).unwrap();
        // The outside rect shares the colour but is not in the selection.
        style(&mut workspace, board, outside, GREY, None);
        let pink = Rgba([255, 0, 128, 128]);
        let outcome = run(&mut workspace, replace(board, &[frame], GREY, pink)).unwrap();
        assert_eq!(outcome.items.len(), 2);
        let doc = doc(&workspace, board);
        assert_eq!(doc.item(dot).unwrap().style.fill, pink);
        let card_paint = doc.item(card).unwrap().paint.as_ref().unwrap();
        assert_eq!(card_paint.hidden_fill, Some(pink), "a hidden fill keeps the new colour for when it shows");
        assert_eq!(doc.item(card).unwrap().style.stroke, RED, "other colours stay");
        assert_eq!(doc.item(outside).unwrap().style.fill, GREY, "layers outside the selection stay");
    }

    #[test]
    fn a_colour_the_selection_does_not_paint_and_a_missing_layer_are_refused() {
        let (mut workspace, board, [frame, ..]) = scene();
        assert!(run(&mut workspace, replace(board, &[frame], BLUE, RED)).is_err(), "blue is outside the frame");
        assert!(run(&mut workspace, replace(board, &[9_999], WHITE, RED)).is_err());
    }

    #[test]
    fn replacing_a_fill_detaches_the_variable_it_followed() {
        let (mut workspace, board, [frame, card, ..]) = scene();
        doc_item_mut(&mut workspace, board, card).tokens =
            Some(crate::variables::TokenBindings { fill: Some("surface".into()), ..Default::default() });
        run(&mut workspace, replace(board, &[frame], GREY, BLACK)).unwrap();
        assert!(doc(&workspace, board).item(card).unwrap().tokens.is_none());
    }

    fn doc_item_mut(workspace: &mut Workspace, board: BoardId, item: Id) -> &mut Item {
        workspace.board_mut(board).unwrap().doc.item_mut(item).unwrap()
    }
}

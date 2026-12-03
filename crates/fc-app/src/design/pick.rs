//! Which layer a click, a double-click, a marquee or a key selects in a design space, after Figma:
//!
//! - **Click** selects the top-level layer under the pointer. A frame at the top level is an artboard: a click
//!   inside it selects its child under the pointer, and a click on its empty area starts a marquee instead (an empty
//!   frame is selected, and its title always selects it).
//! - Once something nested is selected, clicks stay at that depth: a click inside the selected layer's parent picks
//!   that parent's child under the pointer, so siblings are one click away.
//! - **Double-click** goes one level deeper, toward the layer under the pointer. On the selected leaf itself it does
//!   what the card does (edit a text, edit a path's points).
//! - **Ctrl/⌘+click** selects the deepest layer under the pointer.
//! - **Enter** selects the children of the selected layers (or edits the selected text), **Shift+Enter** their
//!   parents. (Figma's Tab for the next sibling is left out: egui moves keyboard focus with Tab before the canvas
//!   sees the key.)
//! - A **marquee** that starts on a frame's empty area selects that frame's children it touches; one that starts on
//!   the board selects top-level layers.
//!
//! The selection is view state: nothing here dispatches a Command (live mode's `selection_set` sets it directly).

use super::tree::DesignTree;
use crate::app::FrankApp;
use crate::canvas;
use fc_core::arrange::selection::{self, SelectionRule};
use fc_core::command::CommandError;
use fc_core::kinds::frame::is_frame;
use fc_core::{Document, Id, ItemKind};
use std::collections::HashSet;

/// How deep a click selects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Depth {
    /// Figma's plain click: the top-level layer, or the child of the context the selection is in.
    Context,
    /// Ctrl/⌘+click: the deepest layer under the pointer.
    Deepest,
}

/// Refreshes the frame cache and the layer tree for the open board, and returns the tree.
pub fn tree(app: &mut FrankApp) -> &DesignTree {
    let frames = app.design_ui.frames.refresh(&app.doc, app.current, app.doc_revision);
    app.design_ui.tree.refresh(&app.doc, frames, app.current, app.doc_revision);
    &app.design_ui.tree
}

/// Changes only the live selection; MCP resolves the same rule and then calls `selection_set`.
pub fn select_by(app: &mut FrankApp, rule: SelectionRule) -> Result<(), CommandError> {
    let items = selection::find(&app.doc, &app.sel.items, rule)?;
    app.sel.items = items;
    app.sel.link = None;
    Ok(())
}

/// The layer a click on the item `hit` (the topmost item under the pointer) selects; `None` starts a marquee.
pub fn click_target(app: &mut FrankApp, hit: Id, depth: Depth) -> Option<Id> {
    tree(app);
    target(&app.design_ui.tree, &app.doc, hit, &app.sel.items, depth)
}

/// [`click_target`] without the app, for the hover outline and tests.
pub fn target(tree: &DesignTree, doc: &Document, hit: Id, selection: &[Id], depth: Depth) -> Option<Id> {
    if depth == Depth::Deepest {
        return Some(hit);
    }
    let chain = tree.chain(hit);
    // The parents of the selected layers: clicks inside one stay at the selection's depth.
    let contexts: HashSet<Id> = selection.iter().filter_map(|id| tree.parent(*id)).collect();
    if let Some(level) = chain.iter().skip(1).position(|ancestor| contexts.contains(ancestor)) {
        return Some(chain[level]);
    }
    let root = *chain.last().expect("a chain holds at least the item");
    let is_artboard = doc.item(root).is_some_and(|item| is_frame(&item.kind));
    if !is_artboard {
        return Some(root);
    }
    if chain.len() >= 2 {
        return Some(chain[chain.len() - 2]);
    }
    // The empty area of a top-level frame: a marquee, unless the frame is empty.
    if tree.children(root).is_empty() { Some(root) } else { None }
}

/// The layer a double-click on `hit` selects: one level below the selected layer that holds `hit`. `None` when
/// the selected layer is `hit` itself (the card's own double-click applies) or holds nothing under the pointer.
pub fn deeper_target(app: &mut FrankApp, hit: Id) -> Option<Id> {
    tree(app);
    let chain = app.design_ui.tree.chain(hit);
    let selected: HashSet<Id> = app.sel.items.iter().copied().collect();
    let level = chain.iter().position(|layer| selected.contains(layer))?;
    if level == 0 {
        return None;
    }
    Some(chain[level - 1])
}

/// The layers a marquee or lasso that started at the item `start_hit` (`None`: on the board) selects, from the
/// items `touched` it touches: the children of the frame it started on, or the top-level layers. Each comes once,
/// in the order first met.
pub fn area_targets(app: &mut FrankApp, start_hit: Option<Id>, touched: &[Id]) -> Vec<Id> {
    tree(app);
    let tree = &app.design_ui.tree;
    let container = start_hit.filter(|id| app.doc.item(*id).is_some_and(|item| is_frame(&item.kind)));
    let mut seen = HashSet::new();
    let mut picked = Vec::new();
    for id in touched {
        let chain = tree.chain(*id);
        let layer = match container {
            Some(container) => {
                let Some(position) = chain.iter().position(|ancestor| *ancestor == container) else { continue };
                if position == 0 {
                    continue;
                }
                chain[position - 1]
            }
            None => *chain.last().expect("a chain holds at least the item"),
        };
        if seen.insert(layer) {
            picked.push(layer);
        }
    }
    picked
}

/// Enter in a design space (from the canvas's Enter key): edits the selected text label or path, or selects the
/// children of the selected layers.
pub fn enter(app: &mut FrankApp) {
    if !super::is_design_board(app) || app.sel.items.is_empty() {
        return;
    }
    if let Some(id) = app.sel.single() {
        let is_text = app.doc.item(id).is_some_and(|item| matches!(item.kind, ItemKind::Text { .. }));
        if is_text {
            app.canvas.start_editing(id, canvas::Field::Main);
            return;
        }
        if super::vector_edit::enter(app, id) {
            return;
        }
    }
    tree(app);
    let tree = &app.design_ui.tree;
    let children: Vec<Id> = app.sel.items.iter().flat_map(|id| tree.children(*id).iter().rev().copied()).collect();
    if !children.is_empty() {
        app.sel.items = children;
        app.sel.link = None;
    }
}

/// Shift+Enter in a design space (from the canvas's Shift+Enter key): selects the parents of the selected layers,
/// each once. Top-level layers stay selected.
pub fn select_parents(app: &mut FrankApp) {
    if !super::is_design_board(app) || app.sel.items.is_empty() {
        return;
    }
    tree(app);
    let tree = &app.design_ui.tree;
    let mut seen = HashSet::new();
    let parents: Vec<Id> =
        app.sel.items.iter().map(|id| tree.parent(*id).unwrap_or(*id)).filter(|id| seen.insert(*id)).collect();
    app.sel.items = parents;
    app.sel.link = None;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::frames::FrameCache;
    use fc_core::kinds::Frame;
    use fc_core::v2;

    struct Board {
        doc: Document,
        tree: DesignTree,
    }

    impl Board {
        fn refresh(&mut self) {
            let mut frames = FrameCache::default();
            frames.refresh(&self.doc, 1, 1);
            self.tree = DesignTree::default();
            self.tree.refresh(&self.doc, &frames, 1, 1);
        }
    }

    /// A screen (frame) holding a card (frame) that holds a label, and a loose dot on the board.
    fn screen() -> (Board, [Id; 4]) {
        let mut doc = Document::default();
        let screen = doc.add_item(ItemKind::Frame(Frame::default()), v2(0.0, 0.0), v2(400.0, 400.0));
        let card = doc.add_item(ItemKind::Frame(Frame::default()), v2(0.0, 0.0), v2(200.0, 100.0));
        let label = doc.add_item(ItemKind::Text { text: "Hi".into(), font_size: 16.0 }, v2(0.0, 0.0), v2(40.0, 20.0));
        let dot = doc.add_item(ItemKind::Ellipse, v2(900.0, 0.0), v2(10.0, 10.0));
        doc.item_mut(card).unwrap().frame = Some(screen);
        doc.item_mut(label).unwrap().frame = Some(card);
        let mut board = Board { doc, tree: DesignTree::default() };
        board.refresh();
        (board, [screen, card, label, dot])
    }

    #[test]
    fn a_click_inside_a_top_level_frame_selects_its_child_and_ctrl_click_the_deepest() {
        let (board, [_, card, label, dot]) = screen();
        let pick = |hit, depth| target(&board.tree, &board.doc, hit, &[], depth);
        assert_eq!(pick(label, Depth::Context), Some(card));
        assert_eq!(pick(label, Depth::Deepest), Some(label));
        assert_eq!(pick(dot, Depth::Context), Some(dot));
    }

    #[test]
    fn the_empty_area_of_a_frame_with_children_starts_a_marquee_and_an_empty_frame_is_selected() {
        let (mut board, [screen, card, label, _]) = screen();
        assert_eq!(target(&board.tree, &board.doc, screen, &[], Depth::Context), None);
        board.doc.items.retain(|item| item.id != card && item.id != label);
        board.refresh();
        assert_eq!(target(&board.tree, &board.doc, screen, &[], Depth::Context), Some(screen));
    }

    #[test]
    fn with_a_nested_layer_selected_clicks_stay_at_its_depth() {
        let (mut board, [_, card, label, _]) = screen();
        let other = board.doc.add_item(ItemKind::Ellipse, v2(60.0, 0.0), v2(10.0, 10.0));
        board.doc.item_mut(other).unwrap().frame = Some(card);
        board.refresh();
        assert_eq!(board.tree.parent(other), Some(card));
        let selection = [label];
        assert_eq!(target(&board.tree, &board.doc, other, &selection, Depth::Context), Some(other));
    }
}

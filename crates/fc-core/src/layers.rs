//! Layer edits from Design's layers panel (B2): hide or show items, and move items to another place in the
//! stacking order, relative to another item.
//!
//! [`LayerCommand`] is wrapped by `Command::Layer` and serialized as `{"type": "layer", "op": "hide", ...}`; the MCP
//! tool of an op is `layer_<op>`. Renaming a layer is `item_update` (`name`) and locking it `items_lock`.
//!
//! Moving a frame moves what is inside it too (`kinds/frame.rs`), so its content stays drawn over it and stays
//! inside it. The place is relative to another item, never an index, so two people reordering at once both get
//! what they meant.

use crate::command::{CommandError, Outcome};
use crate::kinds::frame;
use crate::model::{Document, Id};
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Most items one layer command takes, so a bad call can't stall the board.
pub const MAX_ITEMS: usize = 10_000;

/// A layers panel edit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum LayerCommand {
    Hide(LayerHide),
    Move(LayerMove),
}

impl LayerCommand {
    pub fn board(&self) -> BoardId {
        match self {
            LayerCommand::Hide(hide) => hide.board,
            LayerCommand::Move(moved) => moved.board,
        }
    }

    pub fn items(&self) -> &[Id] {
        match self {
            LayerCommand::Hide(hide) => &hide.items,
            LayerCommand::Move(moved) => &moved.items,
        }
    }
}

/// Hides or shows items (the eye in a layer row). A hidden item isn't drawn, picked or exported; a hidden frame
/// hides what is inside it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LayerHide {
    pub board: BoardId,
    pub items: Vec<Id>,
    /// `true` hides, `false` shows.
    pub is_hidden: bool,
}

/// Where moved layers go: just in front of an item, or just behind it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LayerSlot {
    /// Drawn right over this item: `{"in_front_of": 12}`.
    InFrontOf(Id),
    /// Drawn right under this item: `{"behind": 12}`.
    Behind(Id),
}

/// Moves items in the stacking order to just in front of or behind another item (dragging a row in the layers
/// panel). The moved items keep their order among themselves; a moved frame takes its content along.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LayerMove {
    pub board: BoardId,
    pub items: Vec<Id>,
    pub slot: LayerSlot,
}

pub(crate) fn apply(doc: &mut Document, cmd: &LayerCommand) -> Result<Outcome, CommandError> {
    let items = cmd.items();
    if items.len() > MAX_ITEMS {
        return Err(CommandError(format!("a layer command takes at most {MAX_ITEMS} items")));
    }
    for id in items {
        if doc.item(*id).is_none() {
            return Err(CommandError(format!("item {id} does not exist on this board")));
        }
    }
    match cmd {
        LayerCommand::Hide(hide) => {
            let hidden: HashSet<Id> = hide.items.iter().copied().collect();
            for item in doc.items.iter_mut().filter(|item| hidden.contains(&item.id)) {
                item.is_hidden = hide.is_hidden;
            }
        }
        LayerCommand::Move(moved) => move_layers(doc, &moved.items, moved.slot)?,
    }
    Ok(Outcome::default())
}

pub(crate) fn move_layers(doc: &mut Document, items: &[Id], slot: LayerSlot) -> Result<(), CommandError> {
    let target = match slot {
        LayerSlot::InFrontOf(target) | LayerSlot::Behind(target) => target,
    };
    if doc.item(target).is_none() {
        return Err(CommandError(format!("item {target} does not exist on this board")));
    }
    let parents = frame::parents(doc);
    // A moved group takes its members (`kinds/group.rs`), as a frame its content.
    let items = &crate::kinds::group::with_members(doc, items);
    let mut moving: HashSet<Id> = items.iter().copied().collect();
    for item in &doc.items {
        if items.iter().any(|frame| frame::is_inside(&parents, item.id, *frame)) {
            moving.insert(item.id);
        }
    }
    if moving.contains(&target) {
        return Err(CommandError(format!("item {target} is one of the moved layers or inside one")));
    }
    let (moved, mut rest): (Vec<_>, Vec<_>) =
        std::mem::take(&mut doc.items).into_iter().partition(|item| moving.contains(&item.id));
    let target_index = rest.iter().position(|item| item.id == target).expect("the target exists and isn't moving");
    let insert_at = match slot {
        LayerSlot::InFrontOf(_) => target_index + 1,
        LayerSlot::Behind(_) => target_index,
    };
    rest.splice(insert_at..insert_at, moved);
    doc.items = rest;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::author::{Author, Stamp};
    use crate::command::{self, Command, ItemCreate};
    use crate::kinds::Frame;
    use crate::math::{V2, v2};
    use crate::model::ItemKind;
    use crate::workspace::Workspace;

    fn stamp() -> Stamp {
        Stamp { by: Author::User, at_ms: 0 }
    }

    fn create(ws: &mut Workspace, board: BoardId, kind: ItemKind, pos: V2) -> Id {
        let size = Some(v2(100.0, 100.0));
        let create = ItemCreate { board, kind, pos: Some(pos), size, name: None, wall: None, index: None };
        command::apply(ws, &Command::ItemCreate(create), &stamp()).unwrap().items[0]
    }

    fn order(ws: &Workspace, board: BoardId) -> Vec<Id> {
        ws.board(board).unwrap().doc.items.iter().map(|item| item.id).collect()
    }

    fn run(ws: &mut Workspace, cmd: LayerCommand) -> Result<Outcome, CommandError> {
        command::apply(ws, &Command::Layer(cmd), &stamp())
    }

    #[test]
    fn hiding_sets_the_flag_and_showing_clears_it() {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Design");
        let rect = create(&mut workspace, board, ItemKind::Ellipse, v2(0.0, 0.0));
        run(&mut workspace, LayerCommand::Hide(LayerHide { board, items: vec![rect], is_hidden: true })).unwrap();
        assert!(workspace.board(board).unwrap().doc.item(rect).unwrap().is_hidden);
        run(&mut workspace, LayerCommand::Hide(LayerHide { board, items: vec![rect], is_hidden: false })).unwrap();
        assert!(!workspace.board(board).unwrap().doc.item(rect).unwrap().is_hidden);
    }

    #[test]
    fn a_moved_layer_lands_in_front_of_or_behind_its_target() {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Design");
        let a = create(&mut workspace, board, ItemKind::Ellipse, v2(0.0, 0.0));
        let b = create(&mut workspace, board, ItemKind::Ellipse, v2(500.0, 0.0));
        let c = create(&mut workspace, board, ItemKind::Ellipse, v2(1000.0, 0.0));
        let front = LayerMove { board, items: vec![a], slot: LayerSlot::InFrontOf(b) };
        run(&mut workspace, LayerCommand::Move(front)).unwrap();
        assert_eq!(order(&workspace, board), vec![b, a, c]);
        let behind = LayerMove { board, items: vec![c], slot: LayerSlot::Behind(b) };
        run(&mut workspace, LayerCommand::Move(behind)).unwrap();
        assert_eq!(order(&workspace, board), vec![c, b, a]);
    }

    #[test]
    fn a_moved_frame_takes_its_content_along() {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Design");
        let other = create(&mut workspace, board, ItemKind::Ellipse, v2(1000.0, 0.0));
        let frame = create(&mut workspace, board, ItemKind::Frame(Frame::default()), v2(0.0, 0.0));
        let inside = create(&mut workspace, board, ItemKind::Ellipse, v2(0.0, 0.0));
        let behind = LayerMove { board, items: vec![frame], slot: LayerSlot::Behind(other) };
        run(&mut workspace, LayerCommand::Move(behind)).unwrap();
        assert_eq!(order(&workspace, board), vec![frame, inside, other]);
    }

    #[test]
    fn a_layer_cant_move_relative_to_itself_or_its_content() {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Design");
        let frame = create(&mut workspace, board, ItemKind::Frame(Frame::default()), v2(0.0, 0.0));
        let inside = create(&mut workspace, board, ItemKind::Ellipse, v2(0.0, 0.0));
        let into_itself = LayerMove { board, items: vec![frame], slot: LayerSlot::InFrontOf(inside) };
        assert!(run(&mut workspace, LayerCommand::Move(into_itself)).is_err());
        let missing = LayerMove { board, items: vec![inside], slot: LayerSlot::InFrontOf(999) };
        assert!(run(&mut workspace, LayerCommand::Move(missing)).is_err());
        assert_eq!(order(&workspace, board), vec![frame, inside]);
    }
}

//! Projects and nested boards (Milanote boards / Storyflow folders).
//!
//! A workspace is a tree of boards. Top-level boards are the user's *projects*.
//! Every board owns a [`Document`] (its canvas). A board is shown inside its
//! parent board as an `ItemKind::BoardRef` card, so the tree and the canvas
//! always agree: creating a child board also drops its card on the parent.

use crate::math::{V2, v2};
use crate::model::{Document, Id, ItemKind};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub type BoardId = Id;

pub const WORKSPACE_VERSION: u32 = 1;

/// Size of the card that represents a child board on its parent's canvas.
pub const BOARD_CARD_SIZE: V2 = v2(220.0, 168.0);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum BoardKind {
    /// A canvas you open and arrange (Milanote board).
    #[default]
    Board,
    /// Same as a board, shown with a folder icon (Storyflow folder).
    Folder,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Board {
    pub id: BoardId,
    pub name: String,
    #[serde(default)]
    pub kind: BoardKind,
    pub parent: Option<BoardId>,
    pub doc: Document,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Workspace {
    #[serde(default = "ws_version")]
    pub version: u32,
    pub boards: BTreeMap<BoardId, Board>,
    /// Top-level boards in sidebar order.
    pub projects: Vec<BoardId>,
    pub next_id: BoardId,
}

fn ws_version() -> u32 {
    WORKSPACE_VERSION
}

impl Default for Workspace {
    fn default() -> Self {
        Workspace { version: WORKSPACE_VERSION, boards: BTreeMap::new(), projects: Vec::new(), next_id: 1 }
    }
}

impl Workspace {
    pub fn from_json(s: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(s)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("workspace is always serializable")
    }

    fn alloc(&mut self) -> BoardId {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn board(&self, id: BoardId) -> Option<&Board> {
        self.boards.get(&id)
    }

    pub fn board_mut(&mut self, id: BoardId) -> Option<&mut Board> {
        self.boards.get_mut(&id)
    }

    /// Creates a top-level project with an empty canvas.
    pub fn add_project(&mut self, name: &str) -> BoardId {
        let id = self.alloc();
        self.boards.insert(id, Board { id, name: name.to_owned(), kind: BoardKind::Board, parent: None, doc: Document::default() });
        self.projects.push(id);
        id
    }

    /// Creates a board inside `parent` and drops its card on the parent canvas at `at`.
    pub fn add_child(&mut self, parent: BoardId, name: &str, kind: BoardKind, at: V2) -> Option<BoardId> {
        if !self.boards.contains_key(&parent) {
            return None;
        }
        let id = self.alloc();
        self.boards.insert(id, Board { id, name: name.to_owned(), kind, parent: Some(parent), doc: Document::default() });
        let doc = &mut self.boards.get_mut(&parent)?.doc;
        let card = doc.add_item(ItemKind::BoardRef { board: id }, at, BOARD_CARD_SIZE);
        if let Some(item) = doc.item_mut(card) {
            item.name = name.to_owned();
        }
        Some(id)
    }

    /// Direct child boards, in the order their cards appear on the parent canvas.
    pub fn children(&self, id: BoardId) -> Vec<BoardId> {
        let Some(b) = self.board(id) else { return Vec::new() };
        b.doc
            .items
            .iter()
            .filter_map(|it| match it.kind {
                ItemKind::BoardRef { board } if self.boards.contains_key(&board) => Some(board),
                _ => None,
            })
            .collect()
    }

    /// Path from the project down to `id` (inclusive), for breadcrumbs.
    pub fn path(&self, id: BoardId) -> Vec<BoardId> {
        let mut out = Vec::new();
        let mut cur = Some(id);
        while let Some(c) = cur {
            if out.contains(&c) {
                break; // corrupt file guard
            }
            out.push(c);
            cur = self.board(c).and_then(|b| b.parent);
        }
        out.reverse();
        out
    }

    pub fn project_of(&self, id: BoardId) -> BoardId {
        self.path(id).first().copied().unwrap_or(id)
    }

    pub fn is_descendant(&self, id: BoardId, ancestor: BoardId) -> bool {
        self.path(id).contains(&ancestor)
    }

    pub fn rename(&mut self, id: BoardId, name: &str) {
        if let Some(b) = self.board_mut(id) {
            b.name = name.to_owned();
        }
        // Keep the card label on the parent in sync.
        if let Some(parent) = self.board(id).and_then(|b| b.parent)
            && let Some(p) = self.board_mut(parent)
        {
            for it in &mut p.doc.items {
                if it.kind == (ItemKind::BoardRef { board: id }) {
                    it.name = name.to_owned();
                }
            }
        }
    }

    /// Deletes a board, its whole subtree and its card on the parent.
    pub fn delete(&mut self, id: BoardId) {
        let mut stack = vec![id];
        let mut doomed = Vec::new();
        while let Some(b) = stack.pop() {
            doomed.push(b);
            stack.extend(self.children(b));
        }
        if let Some(parent) = self.board(id).and_then(|b| b.parent)
            && let Some(p) = self.board_mut(parent)
        {
            let cards: Vec<Id> = p
                .doc
                .items
                .iter()
                .filter(|it| it.kind == (ItemKind::BoardRef { board: id }))
                .map(|it| it.id)
                .collect();
            p.doc.remove(&cards);
        }
        for b in doomed {
            self.boards.remove(&b);
        }
        self.projects.retain(|p| *p != id);
    }

    /// Moves a board under a new parent (or to the top level with `None`).
    /// Refuses moves into its own subtree. Returns true on success.
    pub fn move_board(&mut self, id: BoardId, new_parent: Option<BoardId>, at: V2) -> bool {
        if let Some(np) = new_parent
            && (self.is_descendant(np, id) || !self.boards.contains_key(&np))
        {
            return false;
        }
        let Some(old_parent) = self.board(id).map(|b| b.parent) else { return false };
        if old_parent == new_parent {
            return true;
        }
        let name = self.board(id).map(|b| b.name.clone()).unwrap_or_default();
        match old_parent {
            Some(op) => {
                if let Some(p) = self.board_mut(op) {
                    let cards: Vec<Id> =
                        p.doc.items.iter().filter(|it| it.kind == (ItemKind::BoardRef { board: id })).map(|it| it.id).collect();
                    p.doc.remove(&cards);
                }
            }
            None => self.projects.retain(|p| *p != id),
        }
        match new_parent {
            Some(np) => {
                let doc = &mut self.boards.get_mut(&np).expect("checked above").doc;
                let card = doc.add_item(ItemKind::BoardRef { board: id }, at, BOARD_CARD_SIZE);
                if let Some(item) = doc.item_mut(card) {
                    item.name = name;
                }
            }
            None => self.projects.push(id),
        }
        if let Some(b) = self.board_mut(id) {
            b.parent = new_parent;
        }
        true
    }

    /// Wraps an old single-canvas file (v0.1 `Document`) as a one-project workspace.
    pub fn from_document(doc: Document, name: &str) -> Self {
        let mut ws = Workspace::default();
        let id = ws.add_project(name);
        ws.boards.get_mut(&id).expect("just added").doc = doc;
        ws
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nesting_navigation_and_delete() {
        let mut ws = Workspace::default();
        let p = ws.add_project("Manor");
        let a = ws.add_child(p, "Act II", BoardKind::Board, V2::ZERO).unwrap();
        let f = ws.add_child(a, "Refs", BoardKind::Folder, V2::ZERO).unwrap();
        assert_eq!(ws.path(f), vec![p, a, f]);
        assert_eq!(ws.children(p), vec![a]);
        assert!(!ws.move_board(a, Some(f), V2::ZERO), "cannot move into own subtree");
        assert!(ws.move_board(f, Some(p), V2::ZERO));
        assert_eq!(ws.children(p), vec![a, f]);
        ws.rename(f, "References");
        assert!(ws.board(p).unwrap().doc.items.iter().any(|i| i.name == "References"));
        ws.delete(a);
        assert!(ws.board(a).is_none());
        assert_eq!(ws.children(p), vec![f]);
    }
}

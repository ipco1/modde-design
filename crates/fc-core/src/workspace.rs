//! Projects and nested boards (Milanote boards / Storyflow folders).
//!
//! A workspace is a tree of boards. Top-level boards are the user's *projects*.
//! Every board owns a [`Document`] (its canvas). A board is shown inside its
//! parent board as an `ItemKind::BoardRef` card, so the tree and the canvas
//! always agree: creating a child board also drops its card on the parent.

use crate::author::Stamp;
use crate::board_settings::BoardSettings;
use crate::ids::{ColorId, FontId};
use crate::math::{V2, v2};
use crate::model::{Document, Id, ItemKind};
use crate::project_info::{Person, ProjectColor, ProjectFont, ProjectInfo, default_people};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub type BoardId = Id;

/// The workspace file and its board documents share one version (see `model::FILE_VERSION` and `migrate.rs`).
pub const WORKSPACE_VERSION: u32 = crate::model::FILE_VERSION;

/// What [`Workspace::project_info`] returns for a board whose project has no info yet.
static EMPTY_PROJECT_INFO: ProjectInfo = ProjectInfo {
    description: String::new(),
    cover: None,
    status: crate::project_info::ProjectStatus::Todo,
    is_draft: false,
    colors: Vec::new(),
    fonts: Vec::new(),
    labels: Vec::new(),
    uses_hashtags: false,
    trash_retention_days: None,
    variables: Vec::new(),
    variable_modes: Vec::new(),
    variable_collections: Vec::new(),
    text_styles: Vec::new(),
};

/// Size of the card that represents a child board on its parent's canvas.
pub const BOARD_CARD_SIZE: V2 = v2(220.0, 168.0);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum BoardKind {
    /// A canvas you open and arrange (Milanote board).
    #[default]
    Board,
    /// Same as a board, shown with a folder icon (Storyflow folder). No longer created (owner, 2026-12-03: it does
    /// the same as a board): `BoardCreate` and the app refuse it. Kept so project files that hold folders still
    /// load, open, render and can be renamed, moved and deleted. Hidden from the MCP schema.
    #[schemars(skip)]
    Folder,
    /// A design space (DR5.21): a board that opens in Design mode, with frames, layers and design properties.
    Design,
    /// A project's documents outside any board (DR5.3.8, `project_pages.rs`). Never shown as a canvas or in the tree.
    Pages,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Board {
    pub id: BoardId,
    pub name: String,
    #[serde(default)]
    pub kind: BoardKind,
    pub parent: Option<BoardId>,
    pub doc: Document,
    #[serde(default)]
    pub settings: BoardSettings,
    /// Project fields. Set on top-level boards; a board moved inside another keeps them unused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<ProjectInfo>,
    /// Who created the board and when. `None` in files written before boards were stamped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<Stamp>,
    /// The last change on this board, or for a project on any board inside it (DR1.4.2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changed: Option<Stamp>,
    /// Set on the top-level board of a branch: what it was branched from and how to merge it back (`branch.rs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<crate::branch::BranchLink>,
}

impl Board {
    fn new(id: BoardId, name: &str, kind: BoardKind, parent: Option<BoardId>) -> Board {
        Board {
            id,
            name: name.to_owned(),
            kind,
            parent,
            doc: Document::default(),
            settings: BoardSettings::default(),
            project: None,
            created: None,
            changed: None,
            branch: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Workspace {
    #[serde(default = "ws_version")]
    pub version: u32,
    pub boards: BTreeMap<BoardId, Board>,
    /// Top-level boards in sidebar order.
    pub projects: Vec<BoardId>,
    /// Next free id for boards and for workspace-level ids (colours, fonts, labels, people).
    pub next_id: BoardId,
    /// People who can be mentioned or assigned. Always holds the local user.
    #[serde(default = "default_people")]
    pub people: Vec<Person>,
    /// Boards and items in the quick list (DR7.7, `favourites.rs`), in the user's order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub favourites: Vec<crate::favourites::FavouriteTarget>,
    /// What was deleted, oldest first, with where it was (DR11.4, `trash.rs`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trash: Vec<crate::trash::TrashEntry>,
    /// The user's own templates and the template suggestion setting (DR9).
    #[serde(default, skip_serializing_if = "crate::templates::TemplateLibrary::is_default")]
    pub templates: crate::templates::TemplateLibrary,
    /// What opening the file changed that the user should know (an override dropped, a component loop broken).
    /// Never saved; the app shows it once.
    #[serde(skip)]
    pub open_notes: Vec<String>,
}

fn ws_version() -> u32 {
    WORKSPACE_VERSION
}

impl Default for Workspace {
    fn default() -> Self {
        Workspace {
            version: WORKSPACE_VERSION,
            boards: BTreeMap::new(),
            projects: Vec::new(),
            next_id: 1,
            people: default_people(),
            favourites: Vec::new(),
            trash: Vec::new(),
            templates: crate::templates::TemplateLibrary::default(),
            open_notes: Vec::new(),
        }
    }
}

impl Workspace {
    /// Reads a `workspace.json`, migrating files written by older versions (see `migrate.rs`).
    pub fn from_json(s: &str) -> Result<Self, serde_json::Error> {
        let mut ws: Workspace = crate::migrate::workspace_from_json(s)?;
        ws.version = WORKSPACE_VERSION;
        // A file edited by hand may point items at frames that are gone or nest frames in a cycle.
        for board in ws.boards.values_mut() {
            crate::kinds::frame::settle(&mut board.doc, &Default::default(), crate::kinds::frame::Adoption::Explicit);
            board.doc.timeline.settle_legacy();
        }
        crate::motion::legacy_scale::settle_trash(&mut ws.trash);
        for project in ws.projects.clone() {
            if let Some(board) = ws.board_mut(project) {
                board.project.get_or_insert_with(ProjectInfo::default);
            }
        }
        Ok(ws)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("workspace is always serializable")
    }

    /// Allocates an id from the workspace counter (boards and workspace-level ids share it).
    pub(crate) fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// Project fields of the project `board` belongs to (empty if it has none yet).
    pub fn project_info(&self, board: BoardId) -> &ProjectInfo {
        let project = self.project_of(board);
        self.board(project).and_then(|b| b.project.as_ref()).unwrap_or(&EMPTY_PROJECT_INFO)
    }

    /// Mutable project fields of the project `board` belongs to, created if missing.
    pub fn project_info_mut(&mut self, board: BoardId) -> Option<&mut ProjectInfo> {
        let project = self.project_of(board);
        Some(self.board_mut(project)?.project.get_or_insert_with(ProjectInfo::default))
    }

    /// A project colour by id, searched in every project (ids are workspace-unique).
    pub fn color(&self, id: ColorId) -> Option<&ProjectColor> {
        self.boards.values().filter_map(|b| b.project.as_ref()).flat_map(|p| &p.colors).find(|c| c.id == id)
    }

    pub fn color_mut(&mut self, id: ColorId) -> Option<&mut ProjectColor> {
        self.boards.values_mut().filter_map(|b| b.project.as_mut()).flat_map(|p| &mut p.colors).find(|c| c.id == id)
    }

    /// A project font by id, searched in every project.
    pub fn font(&self, id: FontId) -> Option<&ProjectFont> {
        self.boards.values().filter_map(|b| b.project.as_ref()).flat_map(|p| &p.fonts).find(|f| f.id == id)
    }

    pub fn board(&self, id: BoardId) -> Option<&Board> {
        self.boards.get(&id)
    }

    pub fn board_mut(&mut self, id: BoardId) -> Option<&mut Board> {
        self.boards.get_mut(&id)
    }

    /// Creates a top-level project with an empty canvas.
    pub fn add_project(&mut self, name: &str) -> BoardId {
        let id = self.alloc_id();
        let mut board = Board::new(id, name, BoardKind::Board, None);
        board.project = Some(ProjectInfo::default());
        self.boards.insert(id, board);
        self.projects.push(id);
        id
    }

    /// Creates a board inside `parent` and drops its card on the parent canvas at `at`.
    pub fn add_child(&mut self, parent: BoardId, name: &str, kind: BoardKind, at: V2) -> Option<BoardId> {
        if !self.boards.contains_key(&parent) {
            return None;
        }
        let id = self.alloc_id();
        self.boards.insert(id, Board::new(id, name, kind, Some(parent)));
        let doc = &mut self.boards.get_mut(&parent)?.doc;
        let card = doc.add_item(ItemKind::BoardRef { board: id }, at, BOARD_CARD_SIZE);
        if let Some(item) = doc.item_mut(card) {
            item.name = name.to_owned();
        }
        Some(id)
    }

    pub(crate) fn add_design_page(&mut self, space: BoardId, name: &str) -> BoardId {
        let id = self.alloc_id();
        let mut page = Board::new(id, name, BoardKind::Design, Some(space));
        page.settings.page.is_child = true;
        self.boards.insert(id, page);
        id
    }

    /// Direct child boards in card order, followed by cardless Design pages.
    pub fn children(&self, id: BoardId) -> Vec<BoardId> {
        let Some(b) = self.board(id) else { return Vec::new() };
        let mut children: Vec<_> = b.doc
            .items
            .iter()
            .filter_map(|it| match it.kind {
                ItemKind::BoardRef { board } if self.boards.contains_key(&board) => Some(board),
                _ => None,
            })
            .collect();
        if b.kind == BoardKind::Design && !b.settings.page.is_child {
            let mut pages: Vec<_> = self.boards.values()
                .filter(|page| page.kind == BoardKind::Design && page.parent == Some(id) && page.settings.page.is_child)
                .map(|page| (page.settings.page.index, page.id))
                .collect();
            pages.sort_unstable();
            children.extend(pages.into_iter().map(|(_, id)| id));
        }
        children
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
        if self.board(id).is_some_and(|board| board.settings.page.is_child) {
            return false;
        }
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
            if new_parent.is_none() {
                b.project.get_or_insert_with(ProjectInfo::default);
            }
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

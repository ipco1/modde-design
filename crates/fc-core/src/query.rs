//! Read-only views of the workspace: what the user can *see*, as plain data for MCP tools.

use crate::author::Stamp;
use crate::board_settings::BoardSettings;
use crate::model::{Id, Item, ItemKind, Link};
use crate::project_info::{Person, ProjectInfo, ProjectStatus};
use crate::wall;
use crate::workspace::{BoardId, BoardKind, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Arguments of `workspace_tree` (none).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TreeArgs {}

/// Arguments of `board_read`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BoardReadArgs {
    pub board: BoardId,
}

/// Arguments of `board_search`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BoardSearchArgs {
    /// Case-insensitive substring of the board name.
    pub query: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TreeNode {
    pub id: BoardId,
    pub name: String,
    pub kind: BoardKind,
    /// Cards on this board (walls not counted).
    pub cards: usize,
    /// Set on projects (top-level boards).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<ProjectStatus>,
    /// The last change on this board (on a project: anywhere inside it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changed: Option<Stamp>,
    pub children: Vec<TreeNode>,
}

/// Projects and the boards/folders inside them, like the sidebar.
pub fn workspace_tree(ws: &Workspace) -> Vec<TreeNode> {
    fn node(ws: &Workspace, id: BoardId, depth: usize) -> Option<TreeNode> {
        let b = ws.board(id)?;
        let children = if depth > 64 { Vec::new() } else { ws.children(id).into_iter().filter_map(|c| node(ws, c, depth + 1)).collect() };
        let cards = b.doc.items.iter().filter(|i| !matches!(i.kind, ItemKind::Wall { .. })).count();
        let status = b.project.as_ref().filter(|_| b.parent.is_none()).map(|info| info.status);
        Some(TreeNode { id, name: b.name.clone(), kind: b.kind, cards, status, changed: b.changed.clone(), children })
    }
    ws.projects.iter().filter_map(|p| node(ws, *p, 0)).collect()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Crumb {
    pub id: BoardId,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct WallView {
    pub wall: Id,
    pub title: String,
    /// Cards in the wall, top to bottom.
    pub cards: Vec<Id>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BoardView {
    pub id: BoardId,
    pub name: String,
    pub kind: BoardKind,
    /// Project → … → this board.
    pub path: Vec<Crumb>,
    /// Back-to-front draw order. `parent` = the wall a card is stacked in.
    pub items: Vec<Item>,
    pub links: Vec<Link>,
    pub walls: Vec<WallView>,
    /// Icon, colour, background, grid and start zoom.
    pub settings: BoardSettings,
    /// The fields of the project this board is in: description, cover, status, colours, fonts, labels.
    pub project: ProjectInfo,
    /// Who can be mentioned or assigned (person ids for to-dos and tickets).
    pub people: Vec<Person>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<Stamp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changed: Option<Stamp>,
}

/// Everything on one board.
pub fn board_read(ws: &Workspace, board: BoardId) -> Option<BoardView> {
    let b = ws.board(board)?;
    let path = ws.path(board).into_iter().filter_map(|id| ws.board(id).map(|b| Crumb { id, name: b.name.clone() })).collect();
    let walls = b
        .doc
        .items
        .iter()
        .filter_map(|i| match &i.kind {
            ItemKind::Wall { title } => Some(WallView { wall: i.id, title: title.clone(), cards: wall::children(&b.doc, i.id) }),
            _ => None,
        })
        .collect();
    Some(BoardView {
        id: board,
        name: b.name.clone(),
        kind: b.kind,
        path,
        items: b.doc.items.clone(),
        links: b.doc.links.clone(),
        walls,
        settings: b.settings.clone(),
        project: ws.project_info(board).clone(),
        people: ws.people.clone(),
        created: b.created.clone(),
        changed: b.changed.clone(),
    })
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SearchHit {
    pub id: BoardId,
    pub name: String,
    pub path: Vec<Crumb>,
}

/// Boards whose name contains `query` (case-insensitive), like the sidebar search.
pub fn board_search(ws: &Workspace, query: &str) -> Vec<SearchHit> {
    let q = query.trim().to_lowercase();
    ws.boards
        .values()
        .filter(|b| q.is_empty() || b.name.to_lowercase().contains(&q))
        .map(|b| SearchHit {
            id: b.id,
            name: b.name.clone(),
            path: ws.path(b.id).into_iter().filter_map(|id| ws.board(id).map(|x| Crumb { id, name: x.name.clone() })).collect(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::V2;

    #[test]
    fn tree_read_search() {
        let mut ws = Workspace::default();
        let p = ws.add_project("Manor");
        let a = ws.add_child(p, "Cellar", BoardKind::Board, V2::ZERO).unwrap();
        let t = workspace_tree(&ws);
        assert_eq!(t[0].children[0].id, a);
        assert_eq!(t[0].cards, 1);
        let v = board_read(&ws, a).unwrap();
        assert_eq!(v.path.iter().map(|c| c.id).collect::<Vec<_>>(), vec![p, a]);
        assert_eq!(board_search(&ws, "cell")[0].id, a);
        assert!(board_read(&ws, 99).is_none());
    }
}

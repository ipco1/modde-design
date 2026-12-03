//! Read-only views of the workspace: what the user can *see*, as plain data for MCP tools.

use crate::author::Stamp;
use crate::board_settings::BoardSettings;
use crate::model::{Id, Item, ItemKind, Link};
use crate::project_info::{Person, ProjectInfo, ProjectStatus};
use crate::wall;
use crate::workspace::{BoardId, BoardKind, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

mod page;
pub use page::{MAX_PAGE_ITEMS, board_read_answer};

/// Arguments of `workspace_tree` (none).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TreeArgs {}

/// Arguments of `board_read`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BoardReadArgs {
    pub board: BoardId,
    /// One short line per item (id, name, kind, wall, frame, group, centre, size) instead of every field. A board
    /// whose full answer would pass `AUTO_COMPACT_CHARS` comes back compact anyway, and says so.
    #[serde(default)]
    pub compact: Option<bool>,
    /// Only these items.
    #[serde(default)]
    pub ids: Option<Vec<Id>>,
    /// Only items of these kinds, as the app names them: "Note", "Text", "Rectangle", "Frame", "Image"…
    #[serde(default)]
    pub kinds: Option<Vec<String>>,
    /// Only items whose box meets this world-space box.
    #[serde(default)]
    pub within: Option<crate::design_tree::WorldBox>,
    /// At most this many items (1 to `MAX_PAGE_ITEMS`; more is lowered to it), taken in id order, which is the
    /// order they were made in. Without it the answer is cut to what fits in `AUTO_COMPACT_CHARS` and says so.
    #[serde(default)]
    pub limit: Option<usize>,
    /// Only the items with an id above this one: the previous answer's `next_after`, to read the next page of a
    /// board too big for one answer. Leave it out for the first page.
    #[serde(default)]
    pub after: Option<Id>,
}

/// The longest `board_read` answer (characters) when the agent doesn't pick a `limit`. A full answer over it comes
/// back compact, and a compact one over it comes back as a page: an agent's tool result has a limit, and the
/// 3 MB of 1 500 cards fits in none.
pub const AUTO_COMPACT_CHARS: usize = 60_000;

/// One item of a compact `board_read`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CompactItem {
    pub id: Id,
    pub name: String,
    /// The kind as the app names it ("Note", "Frame").
    pub kind: String,
    /// The wall the card is stacked in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wall: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<Id>,
    /// Centre, world units.
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// A compact `board_read`: the board, its path and one line per item.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CompactBoardView {
    pub id: BoardId,
    pub name: String,
    pub kind: BoardKind,
    pub path: Vec<Crumb>,
    pub is_compact: bool,
    /// Items on the board that match the filters, on every page together.
    pub item_count: usize,
    /// Links of those items, on every page together (a compact answer lists none).
    pub link_count: usize,
    /// More items follow this page: ask again with `after` set to `next_after`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_more: bool,
    /// The id of this page's last item, for `after`, when `has_more`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_after: Option<Id>,
    pub items: Vec<CompactItem>,
}

/// Keeps the items `args` asks for (`ids`, `kinds`, `within`), and the links between kept items.
pub fn filter_view(view: &mut BoardView, args: &BoardReadArgs) {
    let within = args.within.map(|area| crate::math::Aabb {
        min: crate::math::v2(area.x, area.y),
        max: crate::math::v2(area.x + area.width, area.y + area.height),
    });
    let is_filtered = args.ids.is_some() || args.kinds.is_some() || within.is_some();
    if !is_filtered {
        return;
    }
    view.items.retain(|item| {
        let is_listed = args.ids.as_ref().is_none_or(|ids| ids.contains(&item.id));
        let label = item.kind.label();
        let is_kind = args.kinds.as_ref().is_none_or(|kinds| kinds.iter().any(|kind| kind.eq_ignore_ascii_case(label)));
        let is_within = within.is_none_or(|area| area.intersects(&item.transform.aabb()));
        is_listed && is_kind && is_within
    });
    let kept: std::collections::HashSet<Id> = view.items.iter().map(|item| item.id).collect();
    let is_kept = |end: Option<Id>| end.is_none_or(|item| kept.contains(&item));
    view.links.retain(|link| is_kept(link.from.item_id()) && is_kept(link.to.item_id()));
    view.walls.retain(|wall| kept.contains(&wall.wall));
}

/// One line of a compact `board_read`.
pub fn compact_item(item: &Item) -> CompactItem {
    CompactItem {
        id: item.id,
        name: item.name.clone(),
        kind: item.kind.label().to_owned(),
        wall: item.parent,
        frame: item.frame,
        group: item.group,
        x: item.transform.pos.x,
        y: item.transform.pos.y,
        width: item.transform.size.x,
        height: item.transform.size.y,
    }
}

/// The compact form of a board view.
pub fn compact_view(view: &BoardView) -> CompactBoardView {
    CompactBoardView {
        id: view.id,
        name: view.name.clone(),
        kind: view.kind,
        path: view.path.clone(),
        is_compact: true,
        item_count: view.items.len(),
        link_count: view.links.len(),
        has_more: false,
        next_after: None,
        items: view.items.iter().map(compact_item).collect(),
    }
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
    /// Ordered pages on a Design space root, including the original canvas.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub design_pages: Vec<crate::design_pages::DesignPage>,
    pub children: Vec<TreeNode>,
    /// On a project: its documents outside any board (DR5.3.8). Their hidden board is not a child.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub documents: Vec<crate::project_pages::DocumentNode>,
}

/// Whether the board is a project's hidden documents board, which the tree lists as documents instead.
fn is_pages_board(ws: &Workspace, board: BoardId) -> bool {
    ws.board(board).is_some_and(|found| found.kind == BoardKind::Pages)
}

/// Projects and the boards/folders inside them, like the sidebar.
pub fn workspace_tree(ws: &Workspace) -> Vec<TreeNode> {
    fn node(ws: &Workspace, id: BoardId, depth: usize) -> Option<TreeNode> {
        let b = ws.board(id)?;
        let children = if depth > 64 { Vec::new() } else { ws.children(id).into_iter().filter(|c| !is_pages_board(ws, *c)).filter_map(|c| node(ws, c, depth + 1)).collect() };
        let cards = b.doc.items.iter().filter(|i| !matches!(i.kind, ItemKind::Wall { .. }) && !i.is_hidden).count();
        let status = b.project.as_ref().filter(|_| b.parent.is_none()).map(|info| info.status);
        let documents = if b.parent.is_none() { crate::project_pages::documents(ws, id) } else { Vec::new() };
        let design_pages = if b.kind == BoardKind::Design && !b.settings.page.is_child {
            crate::design_pages::read(ws, id).unwrap_or_default()
        } else {
            Vec::new()
        };
        let changed = b.changed.clone();
        Some(TreeNode { id, name: b.name.clone(), kind: b.kind, cards, status, changed, design_pages, children, documents })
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
    /// The Motion compositions of the board's Design frames (`timeline_read` reads them).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub compositions: Vec<crate::motion::Composition>,
    /// The board's render queue (Motion's render queue tab).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub render_queue: Vec<crate::motion::output::RenderItem>,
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
        compositions: b.doc.timeline.compositions.clone(),
        render_queue: b.doc.timeline.render_queue.clone(),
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

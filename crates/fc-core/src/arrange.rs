//! Arranging several items relative to each other (DR4.10): aligning today; distributing, tidying and the rest of
//! DR4.10 add their variants here.
//!
//! [`ArrangeCommand`] is wrapped by `Command::Arrange` and serialized as `{"type": "arrange", "op": "align", ...}`.
//! The MCP tool of an op is `arrange_<op>` (`arrange_align`). To add one: a variant here, its arms in [`apply`],
//! [`ArrangeCommand::board`] and [`ArrangeCommand::items`], and its tool in `fc-mcp/src/tools/arrange.rs`.
//! Every arrange command moves items, so locked items refuse all of them (`items::check_unlocked`).

use crate::command::{CommandError, Outcome};
use crate::math::{Aabb, v2};
use crate::model::{Document, Id, Item, ItemKind};
use crate::motion::Prop;
use crate::wall;
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum ArrangeCommand {
    Align(ItemsAlign),
}

impl ArrangeCommand {
    pub fn board(&self) -> BoardId {
        match self {
            ArrangeCommand::Align(align) => align.board,
        }
    }

    /// The items the command moves (stamped `edited`).
    pub fn items(&self) -> &[Id] {
        match self {
            ArrangeCommand::Align(align) => &align.items,
        }
    }
}

/// Lines items up on one edge or centre of the box around them (context menu Align). Cards stacked in a wall stay
/// where their wall puts them; at least two other items are needed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemsAlign {
    pub board: BoardId,
    pub items: Vec<Id>,
    pub edge: AlignEdge,
}

/// Where aligned items line up, on the box around all of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AlignEdge {
    /// Left edges on the box's left edge.
    Left,
    /// Horizontal centres on the box's vertical centre line.
    Center,
    Right,
    Top,
    /// Vertical centres on the box's horizontal centre line.
    Middle,
    Bottom,
}

/// Applies an arrange command. On error nothing is changed.
pub(crate) fn apply(doc: &mut Document, command: &ArrangeCommand) -> Result<Outcome, CommandError> {
    match command {
        ArrangeCommand::Align(align) => self::align(doc, align),
    }
}

fn align(doc: &mut Document, align: &ItemsAlign) -> Result<Outcome, CommandError> {
    if let Some(missing) = align.items.iter().find(|id| doc.item(**id).is_none()) {
        return Err(CommandError(format!("item {missing} does not exist on this board")));
    }
    let requested: HashSet<Id> = align.items.iter().copied().collect();
    let is_free = |item: &&Item| requested.contains(&item.id) && item.parent.is_none();
    // ponytail: aligns the base transform (time 0); animated items get a key at 0 until Motion comes back.
    let placed: Vec<(Id, Aabb)> =
        doc.items.iter().filter(is_free).map(|item| (item.id, doc.transform_at(item, 0.0).aabb())).collect();
    if placed.len() < 2 {
        return Err(CommandError("align needs two or more items that aren't stacked in a wall".into()));
    }
    let target = line(align.edge, &placed);
    let mut has_moved_wall = false;
    for (id, bounds) in &placed {
        let Some(item) = doc.item(*id) else { continue };
        let pos = doc.transform_at(item, 0.0).pos;
        has_moved_wall |= matches!(item.kind, ItemKind::Wall { .. });
        match align.edge {
            AlignEdge::Left | AlignEdge::Center | AlignEdge::Right => {
                let shift = target - edge_of(align.edge, bounds);
                doc.set_prop(*id, Prop::X, pos.x + shift, 0.0, false);
            }
            AlignEdge::Top | AlignEdge::Middle | AlignEdge::Bottom => {
                let shift = target - edge_of(align.edge, bounds);
                doc.set_prop(*id, Prop::Y, pos.y + shift, 0.0, false);
            }
        }
    }
    if has_moved_wall {
        wall::layout(doc);
    }
    Ok(Outcome::default())
}

/// The coordinate every item's `edge` moves to: that edge of the box around all of them.
fn line(edge: AlignEdge, placed: &[(Id, Aabb)]) -> f32 {
    let mut min = v2(f32::INFINITY, f32::INFINITY);
    let mut max = v2(f32::NEG_INFINITY, f32::NEG_INFINITY);
    for (_, bounds) in placed {
        min = min.min(bounds.min);
        max = max.max(bounds.max);
    }
    edge_of(edge, &Aabb { min, max })
}

/// The x (left, center, right) or y (top, middle, bottom) of `edge` on `bounds`.
fn edge_of(edge: AlignEdge, bounds: &Aabb) -> f32 {
    match edge {
        AlignEdge::Left => bounds.min.x,
        AlignEdge::Center => (bounds.min.x + bounds.max.x) * 0.5,
        AlignEdge::Right => bounds.max.x,
        AlignEdge::Top => bounds.min.y,
        AlignEdge::Middle => (bounds.min.y + bounds.max.y) * 0.5,
        AlignEdge::Bottom => bounds.max.y,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::author::{Author, Stamp};
    use crate::command::{Command, ItemCreate, apply};
    use crate::math::V2;
    use crate::workspace::Workspace;

    fn note(ws: &mut Workspace, board: BoardId, pos: V2, size: V2, wall: Option<Id>) -> Id {
        let kind = ItemKind::Note { text: String::new() };
        let create = ItemCreate { board, kind, pos: Some(pos), size: Some(size), name: None, wall, index: None };
        apply(ws, &Command::ItemCreate(create), &Stamp::new(Author::User, 0)).unwrap().items[0]
    }

    fn align(ws: &mut Workspace, board: BoardId, items: Vec<Id>, edge: AlignEdge) -> Result<Outcome, CommandError> {
        let cmd = Command::Arrange(ArrangeCommand::Align(ItemsAlign { board, items, edge }));
        apply(ws, &cmd, &Stamp::new(Author::User, 0))
    }

    #[test]
    fn align_left_puts_every_left_edge_on_the_leftmost_one() {
        let mut ws = Workspace::default();
        let board = ws.add_project("Manor");
        let narrow = note(&mut ws, board, v2(0.0, 0.0), v2(100.0, 50.0), None);
        let wide = note(&mut ws, board, v2(300.0, 200.0), v2(200.0, 50.0), None);
        align(&mut ws, board, vec![narrow, wide], AlignEdge::Left).unwrap();
        let doc = &ws.board(board).unwrap().doc;
        assert_eq!(doc.item(wide).unwrap().transform.pos, v2(50.0, 200.0), "left edge at -50, y unchanged");
        assert_eq!(doc.item(narrow).unwrap().transform.pos, v2(0.0, 0.0));
    }

    #[test]
    fn align_middle_centres_vertically_on_the_box_around_all_items() {
        let mut ws = Workspace::default();
        let board = ws.add_project("Manor");
        let top = note(&mut ws, board, v2(0.0, 0.0), v2(100.0, 100.0), None);
        let low = note(&mut ws, board, v2(300.0, 400.0), v2(100.0, 100.0), None);
        align(&mut ws, board, vec![top, low], AlignEdge::Middle).unwrap();
        let doc = &ws.board(board).unwrap().doc;
        assert_eq!(doc.item(top).unwrap().transform.pos.y, 200.0);
        assert_eq!(doc.item(low).unwrap().transform.pos.y, 200.0);
    }

    #[test]
    fn align_skips_cards_in_a_wall_and_needs_two_free_items() {
        let mut ws = Workspace::default();
        let board = ws.add_project("Manor");
        let create = ItemCreate {
            board,
            kind: ItemKind::Wall { title: "Fog".into() },
            pos: Some(V2::ZERO),
            size: None,
            name: None,
            wall: None,
            index: None,
        };
        let wall = apply(&mut ws, &Command::ItemCreate(create), &Stamp::new(Author::User, 0)).unwrap().items[0];
        let card = note(&mut ws, board, V2::ZERO, v2(100.0, 50.0), Some(wall));
        let loose = note(&mut ws, board, v2(600.0, 0.0), v2(100.0, 50.0), None);
        assert!(align(&mut ws, board, vec![card, loose], AlignEdge::Left).is_err());
        assert!(align(&mut ws, board, vec![loose, 999], AlignEdge::Left).is_err());
    }
}

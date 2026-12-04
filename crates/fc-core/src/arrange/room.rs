//! Avoid overlaps (DR4.13): the items an item now covers move out of its way, and the items they then cover move
//! too. The app sends it when a card grows while it is edited, and when a wall is dropped into a row of walls (make
//! room, DR4.13.1), unless the user turned the preference off. Agents send it after their own edits.

use super::{Placed, box_at, check_exist, gap_or_default, index_by_id, move_by, overlap, relayout_if_walls};
use crate::author::Stamp;
use crate::command::{CommandError, Outcome};
use crate::math::{Aabb, V2, v2};
use crate::model::{Document, Id};
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// Pushes per neighbour before the command stops moving things. Each push moves an item away from the item that
/// pushed it, so chains end long before this; it only guards against two pushers trading an item back and forth.
const MAX_PUSHES_PER_ITEM: usize = 8;
/// Overlaps smaller than this don't count, so float noise and touching edges don't push anything (world units).
const MIN_OVERLAP: f32 = 0.5;

/// Moves the items that overlap `item` out of its way, and the items those then overlap, leaving `gap` between them
/// (what the board does when a card grows while you type in it, or when you drop a wall into a row of walls). The
/// item itself stays. A card stacked in a wall makes room for its wall. Locked items and cards in walls don't move.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemsMakeRoom {
    pub board: BoardId,
    pub item: Id,
    #[serde(default)]
    pub direction: RoomDirection,
    /// Space left after each moved item, world units (default 16).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<f32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RoomDirection {
    /// Down or to the right, whichever moves the neighbour less: for an item that grew.
    #[default]
    DownOrRight,
    /// Sideways, away from the item's centre: the row opens on both sides, as for a wall dropped into a row of
    /// walls.
    Row,
}

/// One item that may be pushed: its index in `doc.items` and its box as it moves.
struct Neighbour {
    index: usize,
    bounds: Aabb,
    pushes: usize,
    has_moved: bool,
}

pub(super) fn apply(doc: &mut Document, room: &ItemsMakeRoom, stamp: &Stamp) -> Result<Outcome, CommandError> {
    let index = index_by_id(doc);
    check_exist(&index, &[room.item])?;
    let gap = gap_or_default(room.gap)?;
    // A card in a wall grows its wall; the wall is what takes room on the board.
    let source_id = doc.items[index[&room.item]].parent.unwrap_or(room.item);
    let Some(&source) = index.get(&source_id) else { return Ok(Outcome::default()) };
    let source_bounds = doc.transform_at(&doc.items[source], 0.0).aabb();
    let mut neighbours: Vec<Neighbour> = doc
        .items
        .iter()
        .enumerate()
        .filter(|(at, item)| *at != source && item.parent.is_none() && !item.is_locked && !holds_or_is_held(item))
        .map(|(at, item)| {
            let bounds = doc.transform_at(item, 0.0).aabb();
            Neighbour { index: at, bounds, pushes: 0, has_moved: false }
        })
        .collect();
    push_apart(&mut neighbours, source_bounds, room.direction, gap);
    let mut moved: Vec<Placed> = Vec::new();
    for neighbour in neighbours.iter().filter(|neighbour| neighbour.has_moved) {
        let item = &doc.items[neighbour.index];
        let before = doc.transform_at(item, 0.0).aabb();
        let placed = Placed { id: item.id, index: neighbour.index, bounds: before };
        move_by(doc, neighbour.index, neighbour.bounds.min - before.min);
        doc.items[neighbour.index].edited = Some(stamp.clone());
        moved.push(placed);
    }
    relayout_if_walls(doc, &moved);
    Ok(Outcome::default())
}

/// Frames, groups and what is inside them never move to make room: a layer pushed out of its frame would leave it
/// (and a frame pushed alone would leave its layers behind). Design pages, where nearly everything is in a frame,
/// are not rearranged by it.
fn holds_or_is_held(item: &crate::model::Item) -> bool {
    item.frame.is_some()
        || item.group.is_some()
        || crate::kinds::frame::is_frame(&item.kind)
        || crate::kinds::group::is_group(&item.kind)
}

/// Moves the neighbours' boxes until none overlaps the source or a box that was pushed. Breadth first from the
/// source, so the nearest neighbours move first.
fn push_apart(neighbours: &mut [Neighbour], source: Aabb, direction: RoomDirection, gap: f32) {
    // Pushers are the source (`None`) and every neighbour that moved.
    let mut pushers: VecDeque<Option<usize>> = VecDeque::from([None]);
    while let Some(pusher) = pushers.pop_front() {
        let pusher_bounds = match pusher {
            Some(position) => neighbours[position].bounds,
            None => source,
        };
        #[expect(clippy::needless_range_loop, reason = "the pusher is another element of the same slice")]
        for position in 0..neighbours.len() {
            if Some(position) == pusher || neighbours[position].pushes >= MAX_PUSHES_PER_ITEM {
                continue;
            }
            let covered = overlap(&pusher_bounds, &neighbours[position].bounds);
            if covered.x < MIN_OVERLAP || covered.y < MIN_OVERLAP {
                continue;
            }
            let shift = push(&pusher_bounds, &neighbours[position].bounds, direction, gap);
            let neighbour = &mut neighbours[position];
            neighbour.bounds = box_at(neighbour.bounds.min + shift, neighbour.bounds.max - neighbour.bounds.min);
            neighbour.pushes += 1;
            neighbour.has_moved = true;
            pushers.push_back(Some(position));
        }
    }
}

/// How far `pushed` moves so it clears `pusher` by `gap`.
fn push(pusher: &Aabb, pushed: &Aabb, direction: RoomDirection, gap: f32) -> V2 {
    match direction {
        RoomDirection::DownOrRight => {
            let down = pusher.max.y + gap - pushed.min.y;
            let right = pusher.max.x + gap - pushed.min.x;
            if down <= right { v2(0.0, down) } else { v2(right, 0.0) }
        }
        RoomDirection::Row => {
            let pusher_center = (pusher.min.x + pusher.max.x) * 0.5;
            let pushed_center = (pushed.min.x + pushed.max.x) * 0.5;
            if pushed_center >= pusher_center {
                v2(pusher.max.x + gap - pushed.min.x, 0.0)
            } else {
                v2(pusher.min.x - gap - pushed.max.x, 0.0)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::ArrangeCommand;
    use super::super::test_support::{arrange, board, item, note, top_left, wall};
    use super::*;
    use crate::command::{Command, ItemTransform, apply as apply_command};
    use crate::items::{ItemsCommand, ItemsLock};
    use crate::wall::DEFAULT_WIDTH;

    fn make_room(board: BoardId, item: Id, direction: RoomDirection) -> ArrangeCommand {
        ArrangeCommand::MakeRoom(ItemsMakeRoom { board, item, direction, gap: Some(10.0) })
    }

    #[test]
    fn a_grown_note_pushes_the_note_below_it_down_and_that_one_pushes_the_next() {
        let (mut ws, board) = board();
        // Three notes in a column, 10 apart: tops at 0, 60 and 120.
        let grown = note(&mut ws, board, v2(50.0, 25.0), v2(100.0, 50.0));
        let below = note(&mut ws, board, v2(50.0, 85.0), v2(100.0, 50.0));
        let last = note(&mut ws, board, v2(50.0, 145.0), v2(100.0, 50.0));
        let far = note(&mut ws, board, v2(800.0, 85.0), v2(100.0, 50.0));
        // The first note grows to 100 tall.
        let (pos, size) = (Some(v2(50.0, 50.0)), Some(v2(100.0, 100.0)));
        let grow = ItemTransform { board, item: grown, pos, size, ..Default::default() };
        apply_command(&mut ws, &Command::ItemTransform(grow), &super::super::test_support::user()).unwrap();
        arrange(&mut ws, make_room(board, grown, RoomDirection::DownOrRight)).unwrap();
        assert_eq!(top_left(&ws, board, grown), v2(0.0, 0.0));
        assert_eq!(top_left(&ws, board, below), v2(0.0, 110.0));
        assert_eq!(top_left(&ws, board, last), v2(0.0, 170.0));
        assert_eq!(top_left(&ws, board, far), v2(750.0, 60.0), "untouched");
        assert!(item(&ws, board, below).edited.is_some());
    }

    #[test]
    fn a_wall_dropped_into_a_row_opens_the_row_on_both_sides() {
        let (mut ws, board) = board();
        let step = DEFAULT_WIDTH + 10.0;
        let left = wall(&mut ws, board, v2(0.0, 0.0));
        let right = wall(&mut ws, board, v2(step, 0.0));
        // Dropped across the seam, a little right of the left wall's centre.
        let dropped = wall(&mut ws, board, v2(step * 0.5 + 20.0, 0.0));
        arrange(&mut ws, make_room(board, dropped, RoomDirection::Row)).unwrap();
        let dropped_box = item(&ws, board, dropped).transform.aabb();
        assert_eq!(item(&ws, board, left).transform.aabb().max.x, dropped_box.min.x - 10.0);
        assert_eq!(item(&ws, board, right).transform.aabb().min.x, dropped_box.max.x + 10.0);
    }

    #[test]
    fn frames_and_the_layers_inside_them_never_move_to_make_room() {
        let (mut ws, board) = board();
        let create = crate::command::ItemCreate {
            board,
            kind: crate::model::ItemKind::Frame(crate::kinds::Frame::default()),
            pos: Some(v2(0.0, 0.0)),
            size: Some(v2(400.0, 300.0)),
            name: None,
            wall: None,
            index: None,
        };
        let user = super::super::test_support::user();
        let frame = apply_command(&mut ws, &Command::ItemCreate(create), &user).unwrap().items[0];
        let inside = note(&mut ws, board, v2(100.0, 100.0), v2(100.0, 50.0));
        ws.board_mut(board).unwrap().doc.item_mut(inside).unwrap().frame = Some(frame);
        let (frame_before, inside_before) = (top_left(&ws, board, frame), top_left(&ws, board, inside));
        let grown = note(&mut ws, board, v2(110.0, 110.0), v2(200.0, 100.0));
        arrange(&mut ws, make_room(board, grown, RoomDirection::DownOrRight)).unwrap();
        assert_eq!(top_left(&ws, board, frame), frame_before);
        assert_eq!(top_left(&ws, board, inside), inside_before);
        assert_eq!(item(&ws, board, inside).frame, Some(frame), "the layer stays in its frame");
    }

    #[test]
    fn locked_neighbours_stay_and_a_missing_item_is_refused() {
        let (mut ws, board) = board();
        let grown = note(&mut ws, board, v2(50.0, 50.0), v2(100.0, 100.0));
        let pinned = note(&mut ws, board, v2(50.0, 120.0), v2(100.0, 50.0));
        let lock = ItemsCommand::Lock(ItemsLock { board, items: vec![pinned], is_locked: true });
        apply_command(&mut ws, &Command::Items(lock), &super::super::test_support::user()).unwrap();
        arrange(&mut ws, make_room(board, grown, RoomDirection::DownOrRight)).unwrap();
        assert_eq!(top_left(&ws, board, pinned), v2(0.0, 95.0));
        assert!(arrange(&mut ws, make_room(board, 999, RoomDirection::DownOrRight)).is_err());
    }
}

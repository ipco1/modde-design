//! Zone frames (DR7.6): a titled box that marks an area of a Draft board **without grouping**. Moving a zone doesn't
//! move what is inside it. Zones are the slides of a presentation (DR13.3) and the areas a board export can cut out
//! (DR14.1.1). They are not Design frames, which live inside a design space (`kinds/frame.rs`).
//!
//! Like free walls, zones sit at the back of the board (`free_wall::settle_order`). Their slide order is `order`, a
//! fractional key: moving a zone before another one writes a key between its neighbours, so two people reordering
//! different zones don't undo each other (code-style 8.4). A new zone goes after the others.

use super::{kind_command, kind_mut, wrong_kind};
use crate::command::{CommandError, Outcome};
use crate::model::{Document, Id, ItemKind};
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A zone's own data. Its box and fill are the item's.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Zone {
    #[serde(default)]
    pub title: String,
    /// Slide order key: lower comes first. Zones with the same key go in reading order (top to bottom, then left
    /// to right). `0` on a new zone means "after the others".
    #[serde(default)]
    pub order: f64,
}

kind_command!(
    /// Edits a zone frame.
    ZoneCommand { Move(ZoneMove) }
);

/// Moves a zone in the slide order (present panel: drag a slide): before `before`, or to the end when `before` is
/// absent. Rename a zone with `item_update` `title`; create one with `item_create` and kind `{"Zone": {}}`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ZoneMove {
    pub board: BoardId,
    pub item: Id,
    /// The zone that should come right after it. Absent: the end.
    #[serde(default)]
    pub before: Option<Id>,
}

pub(crate) fn apply(doc: &mut Document, cmd: &ZoneCommand) -> Result<Outcome, CommandError> {
    match cmd {
        ZoneCommand::Move(movement) => move_zone(doc, movement),
    }
}

fn move_zone(doc: &mut Document, movement: &ZoneMove) -> Result<Outcome, CommandError> {
    zone_mut(doc, movement.item)?;
    if let Some(before) = movement.before {
        zone_mut(doc, before)?;
        if before == movement.item {
            return Ok(Outcome::default());
        }
    }
    let order: Vec<Id> = slides(doc).into_iter().filter(|id| *id != movement.item).collect();
    let key_of = |id: Id| match doc.item(id).map(|item| &item.kind) {
        Some(ItemKind::Zone(zone)) => zone.order,
        _ => 0.0,
    };
    let new_key = match movement.before.and_then(|before| order.iter().position(|id| *id == before)) {
        Some(0) => key_of(order[0]) - 1.0,
        Some(index) => (key_of(order[index - 1]) + key_of(order[index])) * 0.5,
        None => order.last().map_or(1.0, |last| key_of(*last) + 1.0),
    };
    zone_mut(doc, movement.item)?.order = new_key;
    Ok(Outcome::default())
}

fn zone_mut(doc: &mut Document, item: Id) -> Result<&mut Zone, CommandError> {
    match kind_mut(doc, item)? {
        ItemKind::Zone(zone) => Ok(zone),
        other => Err(wrong_kind(item, "zone", other)),
    }
}

/// The board's zones in slide order.
pub fn slides(doc: &Document) -> Vec<Id> {
    let mut zones: Vec<(f64, f32, f32, Id)> = doc
        .items
        .iter()
        .filter_map(|item| match &item.kind {
            ItemKind::Zone(zone) => {
                let bounds = item.transform.aabb();
                Some((zone.order, bounds.min.y, bounds.min.x, item.id))
            }
            _ => None,
        })
        .collect();
    zones.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.total_cmp(&b.2)));
    zones.into_iter().map(|zone| zone.3).collect()
}

/// Gives the new zones among `created` a key after every other zone (a zone created with `order: 0`).
pub(crate) fn order_new(doc: &mut Document, created: &[Id]) {
    let is_new = |id: &Id| created.contains(id);
    let mut last = doc
        .items
        .iter()
        .filter(|item| !is_new(&item.id))
        .filter_map(|item| match &item.kind {
            ItemKind::Zone(zone) => Some(zone.order),
            _ => None,
        })
        .fold(0.0_f64, f64::max);
    for item in doc.items.iter_mut().filter(|item| created.contains(&item.id)) {
        if let ItemKind::Zone(zone) = &mut item.kind
            && zone.order == 0.0
        {
            last += 1.0;
            zone.order = last;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::author::{Author, Stamp};
    use crate::command::{self, Command, ItemCreate, ItemPos, ItemsMove};
    use crate::math::v2;
    use crate::workspace::Workspace;

    fn stamp() -> Stamp {
        Stamp { by: Author::User, at_ms: 0 }
    }

    fn create(workspace: &mut Workspace, board: BoardId, kind: ItemKind, x: f32) -> Id {
        let create =
            ItemCreate {
                board,
                kind,
                pos: Some(v2(x, 0.0)),
                size: Some(v2(200.0, 100.0)),
            name: None,
                wall: None,
                index: None,
            };
        command::apply(workspace, &Command::ItemCreate(create), &stamp()).unwrap().items[0]
    }

    fn zone(workspace: &mut Workspace, board: BoardId, x: f32) -> Id {
        create(workspace, board, ItemKind::Zone(Zone::default()), x)
    }

    #[test]
    fn new_zones_are_slides_in_the_order_they_were_made_and_a_move_reorders_them() {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Deck");
        let first = zone(&mut workspace, board, 900.0);
        let second = zone(&mut workspace, board, 0.0);
        let third = zone(&mut workspace, board, 400.0);
        let doc = &workspace.board(board).unwrap().doc;
        assert_eq!(slides(doc), vec![first, second, third]);
        let movement = ZoneMove { board, item: third, before: Some(first) };
        command::apply(&mut workspace, &Command::Zone(ZoneCommand::Move(movement)), &stamp()).unwrap();
        assert_eq!(slides(&workspace.board(board).unwrap().doc), vec![third, first, second]);
        let to_end = ZoneMove { board, item: third, before: None };
        command::apply(&mut workspace, &Command::Zone(ZoneCommand::Move(to_end)), &stamp()).unwrap();
        assert_eq!(slides(&workspace.board(board).unwrap().doc), vec![first, second, third]);
    }

    #[test]
    fn moving_a_zone_leaves_what_is_inside_it_where_it_was() {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Deck");
        let area = zone(&mut workspace, board, 0.0);
        let note = create(&mut workspace, board, ItemKind::Note { text: String::new() }, 0.0);
        let moves = vec![ItemPos { item: area, pos: v2(500.0, 0.0) }];
        let move_zone = Command::ItemsMove(ItemsMove { board, moves, time: 0.0, record: false });
        command::apply(&mut workspace, &move_zone, &stamp())
            .unwrap();
        let doc = &workspace.board(board).unwrap().doc;
        assert_eq!(doc.item(note).unwrap().transform.pos, v2(0.0, 0.0));
        assert_eq!(doc.items[0].id, area, "a zone sits behind the cards");
    }

    #[test]
    fn moving_a_note_as_a_zone_is_refused() {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Deck");
        let note = create(&mut workspace, board, ItemKind::Note { text: String::new() }, 0.0);
        let movement = ZoneMove { board, item: note, before: None };
        assert!(command::apply(&mut workspace, &Command::Zone(ZoneCommand::Move(movement)), &stamp()).is_err());
    }
}

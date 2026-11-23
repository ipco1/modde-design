use super::*;
use crate::math::{V2, v2};
use crate::model::Item;

fn workspace_with_notes(texts: &[&str]) -> (Workspace, BoardId, Vec<Id>) {
    let mut ws = Workspace::default();
    let board = ws.add_project("Manor");
    let doc = &mut ws.board_mut(board).unwrap().doc;
    let ids = texts
        .iter()
        .map(|text| doc.add_item(ItemKind::Note { text: (*text).into() }, V2::ZERO, v2(100.0, 60.0)))
        .collect();
    (ws, board, ids)
}

fn item_mut(ws: &mut Workspace, board: BoardId, item: Id) -> &mut Item {
    ws.board_mut(board).unwrap().doc.item_mut(item).unwrap()
}

#[test]
fn identical_workspaces_have_no_changes() {
    let (ws, _, _) = workspace_with_notes(&["a", "b"]);
    assert!(diff(&ws, &ws.clone()).is_empty());
}

#[test]
fn a_board_changed_stamp_alone_is_no_change_of_its_fields() {
    let (old, board, _) = workspace_with_notes(&["a"]);
    let mut new = old.clone();
    new.board_mut(board).unwrap().changed = Some(crate::author::Stamp::default());
    assert!(diff(&old, &new).units.is_empty());
}

#[test]
fn an_edit_is_one_item_unit_and_reverts_to_its_old_value() {
    let (old, board, ids) = workspace_with_notes(&["a", "b"]);
    let mut new = old.clone();
    item_mut(&mut new, board, ids[1]).kind = ItemKind::Note { text: "edited".into() };
    let changes = diff(&old, &new);
    assert_eq!(changes.units.len(), 1);
    assert_eq!(changes.units[0].unit, Unit::Item { board, item: ids[1] });
    let applied = revert(&mut new, &changes);
    assert!(applied.kept.is_empty());
    assert_eq!(new, old);
}

#[test]
fn a_unit_changed_since_is_kept_and_the_rest_reverts() {
    let (old, board, ids) = workspace_with_notes(&["a", "b"]);
    let mut new = old.clone();
    for id in &ids {
        item_mut(&mut new, board, *id).kind = ItemKind::Note { text: "step".into() };
    }
    let changes = diff(&old, &new);
    item_mut(&mut new, board, ids[0]).kind = ItemKind::Note { text: "later".into() };
    let applied = revert(&mut new, &changes);
    assert_eq!(applied.kept.len(), 1);
    assert_eq!(applied.kept[0].item, Some(ids[0]));
    assert_eq!(new.board(board).unwrap().doc.item(ids[1]).unwrap().kind, ItemKind::Note { text: "b".into() });
}

#[test]
fn a_card_moved_by_its_wall_layout_is_not_a_conflict() {
    let (old, board, ids) = workspace_with_notes(&["a"]);
    let mut new = old.clone();
    item_mut(&mut new, board, ids[0]).kind = ItemKind::Note { text: "step".into() };
    item_mut(&mut new, board, ids[0]).parent = Some(99);
    let changes = diff(&old, &new);
    item_mut(&mut new, board, ids[0]).transform.pos = v2(0.0, 500.0);
    assert!(revert(&mut new, &changes).kept.is_empty());
}

#[test]
fn removed_items_come_back_at_their_place_in_the_draw_order() {
    let (old, board, ids) = workspace_with_notes(&["a", "b", "c"]);
    let mut new = old.clone();
    new.board_mut(board).unwrap().doc.remove(&[ids[1]]);
    let changes = diff(&old, &new);
    revert(&mut new, &changes);
    assert_eq!(new, old);
}

#[test]
fn the_order_merges_when_someone_reordered_since() {
    // Expected [1, 3], wanted [1, 2, 3]; someone moved 3 to the back since: 2 comes back at its old place.
    assert_eq!(merged_order(&[3, 1, 2], &[1, 3], &[1, 2, 3]), vec![3, 2, 1]);
    // Nobody reordered: the whole order is the wanted one, with new ids at the end.
    assert_eq!(merged_order(&[1, 3, 4, 2], &[1, 3, 4], &[3, 1, 2]), vec![3, 1, 2, 4]);
}

#[test]
fn reapply_writes_the_after_side_again() {
    let (old, board, ids) = workspace_with_notes(&["a"]);
    let mut new = old.clone();
    item_mut(&mut new, board, ids[0]).kind = ItemKind::Note { text: "step".into() };
    let changes = diff(&old, &new);
    let mut ws = new.clone();
    revert(&mut ws, &changes);
    reapply(&mut ws, &changes);
    assert_eq!(ws, new);
}

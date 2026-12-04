//! The boards an item points at, and rewriting them when boards get new ids (project import, project duplicate,
//! duplicate board, applying a template).
//!
//! A board id is unique in the whole workspace, so a copy of boards gets fresh ones and every item of the copy that
//! names one of those boards has to follow. The places are the ones below. `remap_item` matches every
//! [`ItemKind`] and every [`ComponentRole`] without a wildcard, so a new kind or role doesn't compile until someone
//! says whether it stores a board.
//!
//! | Where | What is stored |
//! |:--|:--|
//! | `ItemKind::BoardRef`, `ItemKind::BoardShortcut` | the board the card opens |
//! | `ItemKind::FramePreview` | the design space (`board`) the previewed frame is on |
//! | a main's or set's `component.linked` | the page (`page`) the component is mirrored from |
//!
//! Rich text links (`fc://board/<id>`, `fc://item/<board>/<item>`, `fc://page/<board>/<item>`) are in text, so
//! `project_copy::rewrite_references` rewrites them. A board that is not in the map keeps its id: it belongs to
//! another project, which a copy doesn't move.

use crate::components::ComponentRole;
use crate::model::{Document, Item, ItemKind};
use crate::workspace::BoardId;
use std::collections::HashMap;

/// New board id by old board id.
pub(crate) type BoardMap = HashMap<BoardId, BoardId>;

/// Rewrites every board `doc`'s items name, on the canvas and in the Unsorted tray.
pub(crate) fn remap_document(doc: &mut Document, boards: &BoardMap) {
    for item in doc.items.iter_mut().chain(doc.tray.items.iter_mut()) {
        remap_item(item, boards);
    }
}

/// Rewrites the boards one item names.
pub(crate) fn remap_item(item: &mut Item, boards: &BoardMap) {
    match &mut item.kind {
        ItemKind::BoardRef { board } | ItemKind::BoardShortcut { board } => remap(board, boards),
        ItemKind::FramePreview(preview) => remap(&mut preview.board, boards),
        // No board is named in these (a frame id or an asset is not a board).
        ItemKind::Note { .. }
        | ItemKind::Scene { .. }
        | ItemKind::Text { .. }
        | ItemKind::Rect { .. }
        | ItemKind::Ellipse
        | ItemKind::Path { .. }
        | ItemKind::Media { .. }
        | ItemKind::Wall { .. }
        | ItemKind::Page(_)
        | ItemKind::Bookmark(_)
        | ItemKind::Map(_)
        | ItemKind::File(_)
        | ItemKind::ImageStack(_)
        | ItemKind::Swatch(_)
        | ItemKind::Font(_)
        | ItemKind::Todo(_)
        | ItemKind::Table(_)
        | ItemKind::Kanban(_)
        | ItemKind::Ticket(_)
        | ItemKind::Drawing(_)
        | ItemKind::Comment(_)
        | ItemKind::Audio(_)
        | ItemKind::GuideStep(_)
        | ItemKind::Frame(_)
        | ItemKind::FreeWall(_)
        | ItemKind::Zone(_)
        | ItemKind::Polygon(_)
        | ItemKind::Group(_)
        | ItemKind::Icon(_) => {}
    }
    match &mut item.component {
        Some(ComponentRole::Main(main)) => {
            if let Some(linked) = &mut main.linked {
                remap(&mut linked.page, boards);
            }
        }
        Some(ComponentRole::Set(set)) => {
            if let Some(linked) = &mut set.linked {
                remap(&mut linked.page, boards);
            }
        }
        // An instance and its parts point at nodes of the same board (`main`, `source`), never at a page.
        Some(ComponentRole::Instance(_) | ComponentRole::Part(_)) | None => {}
    }
}

fn remap(board: &mut BoardId, boards: &BoardMap) {
    if let Some(new) = boards.get(board) {
        *board = *new;
    }
}

/// Every board `item` names, for checks that no reference is left dangling. Mirrors [`remap_item`].
#[cfg(test)]
pub(crate) fn named_boards(item: &Item) -> Vec<BoardId> {
    let mut named = Vec::new();
    match &item.kind {
        ItemKind::BoardRef { board } | ItemKind::BoardShortcut { board } => named.push(*board),
        ItemKind::FramePreview(preview) => named.push(preview.board),
        _ => {}
    }
    match &item.component {
        Some(ComponentRole::Main(main)) => named.extend(main.linked.iter().map(|linked| linked.page)),
        Some(ComponentRole::Set(set)) => named.extend(set.linked.iter().map(|linked| linked.page)),
        _ => {}
    }
    named
}

/// Every board reference in `ws`'s boards that names a board that is not in `ws`, as a sentence for a test failure.
/// Two checks: the typed list ([`named_boards`]), and a scan of each board's JSON for any field called `board` or
/// a `linked.page`, which catches a board stored by a kind that `remap_item` was never told about.
#[cfg(test)]
pub(crate) fn dangling(ws: &crate::workspace::Workspace) -> Vec<String> {
    let mut found = Vec::new();
    for board in ws.boards.values() {
        for item in board.doc.items.iter().chain(&board.doc.tray.items) {
            for named in named_boards(item) {
                if !ws.boards.contains_key(&named) {
                    found.push(format!("board {} ({}), item {} \"{}\" names board {named}", board.id, board.name, item.id, item.name));
                }
            }
        }
        let json = serde_json::to_value(&board.doc).expect("a document always serializes");
        scan_json(&json, &mut |name, id| {
            if !ws.boards.contains_key(&id) {
                found.push(format!("board {} ({}): a `{name}` field holds {id}, which is no board", board.id, board.name));
            }
        });
    }
    found
}

#[cfg(test)]
fn scan_json(value: &serde_json::Value, on_board: &mut dyn FnMut(&str, u64)) {
    use serde_json::Value;
    match value {
        Value::Object(fields) => {
            for (key, child) in fields {
                if key == "board" && let Some(id) = child.as_u64() {
                    on_board("board", id);
                }
                if key == "linked" && let Some(id) = child.get("page").and_then(Value::as_u64) {
                    on_board("linked.page", id);
                }
                scan_json(child, on_board);
            }
        }
        Value::Array(list) => list.iter().for_each(|child| scan_json(child, on_board)),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::{ComponentSet, Linked, MainComponent};
    use crate::kinds::FramePreview;
    use crate::math::{V2, v2};

    fn map() -> BoardMap {
        HashMap::from([(1, 101), (2, 102)])
    }

    fn doc_with(kinds: Vec<ItemKind>) -> Document {
        let mut doc = Document::default();
        for kind in kinds {
            doc.add_item(kind, V2::ZERO, v2(100.0, 100.0));
        }
        doc
    }

    #[test]
    fn cards_previews_and_linked_components_follow_their_boards() {
        let mut doc = doc_with(vec![
            ItemKind::BoardRef { board: 1 },
            ItemKind::BoardShortcut { board: 2 },
            ItemKind::FramePreview(FramePreview { board: 1, frame: 7 }),
            ItemKind::Note { text: "plain".into() },
        ]);
        let linked = Linked { page: 2, source: 5, ids: Default::default() };
        doc.items[3].component = Some(ComponentRole::Main(MainComponent { linked: Some(linked.clone()), ..Default::default() }));
        let set = ComponentSet { linked: Some(linked), ..Default::default() };
        doc.add_item(ItemKind::Rect { radius: 0.0 }, V2::ZERO, v2(10.0, 10.0));
        doc.items[4].component = Some(ComponentRole::Set(set));
        remap_document(&mut doc, &map());
        let named: Vec<Vec<BoardId>> = doc.items.iter().map(named_boards).collect();
        assert_eq!(named, vec![vec![101], vec![102], vec![101], vec![102], vec![102]]);
        assert!(matches!(&doc.items[2].kind, ItemKind::FramePreview(p) if p.frame == 7), "the frame id stays");
    }

    #[test]
    fn items_in_the_tray_follow_too_and_boards_outside_the_map_stay() {
        let mut doc = doc_with(vec![ItemKind::BoardRef { board: 9 }, ItemKind::BoardRef { board: 1 }]);
        doc.tray.items.append(&mut doc.items);
        remap_document(&mut doc, &map());
        assert_eq!(doc.tray.items.iter().map(named_boards).collect::<Vec<_>>(), vec![vec![9], vec![101]]);
    }
}

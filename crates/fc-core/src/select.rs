//! Finding items by kind or label (DR4.2.5 "select by kind or label"). The app selects what [`find_items`]
//! returns; an agent reads the same list with the `items_find` tool and can pass it to `selection_set`.

use crate::ids::LabelId;
use crate::model::{Document, Id};
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Lists the items on a board of one kind, with one label, or both (context menu Select all of a kind / with a
/// label). Without a filter, every item. Ids come back in draw order (back to front).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemsFind {
    pub board: BoardId,
    /// A kind as `board_read` names it in the app: "Note", "Image", "GIF", "Video", "Wall", "Board", "Page",
    /// "Link", "To-do", ... Case doesn't matter.
    #[serde(default)]
    pub kind: Option<String>,
    /// A project label (see `board_read`'s project labels).
    #[serde(default)]
    pub label: Option<LabelId>,
}

/// The items of `doc` that pass every filter given.
pub fn find_items(doc: &Document, kind: Option<&str>, label: Option<LabelId>) -> Vec<Id> {
    let is_kind = |item: &&crate::model::Item| kind.is_none_or(|wanted| item.kind.label().eq_ignore_ascii_case(wanted));
    let has_label = |item: &&crate::model::Item| label.is_none_or(|wanted| item.labels.contains(&wanted));
    doc.items.iter().filter(is_kind).filter(has_label).map(|item| item.id).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::v2;
    use crate::model::ItemKind;

    #[test]
    fn find_items_matches_the_kind_name_without_case_and_the_label() {
        let mut doc = Document::default();
        let note = doc.add_item(ItemKind::Note { text: String::new() }, v2(0.0, 0.0), v2(10.0, 10.0));
        let labelled = doc.add_item(ItemKind::Note { text: String::new() }, v2(0.0, 0.0), v2(10.0, 10.0));
        let wall = doc.add_item(ItemKind::Wall { title: String::new() }, v2(0.0, 0.0), v2(10.0, 10.0));
        let label = LabelId(7);
        doc.item_mut(labelled).unwrap().labels.push(label);
        assert_eq!(find_items(&doc, Some("note"), None), vec![note, labelled]);
        assert_eq!(find_items(&doc, Some("Note"), Some(label)), vec![labelled]);
        assert_eq!(find_items(&doc, None, None), vec![note, labelled, wall]);
        assert!(find_items(&doc, Some("Kanban"), None).is_empty());
    }
}

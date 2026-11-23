//! Descriptions for search (DR12.3, semantic image search without a local model): words that say what an item
//! shows, plus tags. An agent looks at an image and writes them over MCP (`item_describe`), or the user writes them
//! from the item menu ("Describe for search…"). Search covers them like any other text, so "beach at sunset" finds
//! a photo whose description says so.
//!
//! ponytail: no embeddings. An embedding index (by the app or by an agent) would score images by similarity to the
//! query next to the text match in `rank.rs`; the description stays the readable part either way.

use crate::command::{CommandError, Outcome};
use crate::model::{Document, Id};
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Longest description, in characters. A paragraph or two; longer text belongs in a note or a page.
pub const MAX_DESCRIPTION_CHARS: usize = 2_000;
/// Most tags on one item.
pub const MAX_TAGS: usize = 32;
/// Longest tag, in characters.
pub const MAX_TAG_CHARS: usize = 48;

/// What an item shows, in words, for search. Not drawn on the card.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Description {
    /// Plain text, such as "Two children on a beach at sunset, orange sky".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// Single words or short phrases, without `#`, such as "beach", "sunset", "film grain".
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

/// Describes an item for search: what it shows, in plain words, and tags. Search (`search`, the search box) then
/// finds it by its content, such as "beach at sunset". Meant for images, GIFs and videos, which have no text of their
/// own; any item may have one. The text and tags replace the previous ones; both empty removes the description.
/// In the app: right-click the item, "Describe for search…". Tags are trimmed, lose a leading `#` and repeat only
/// once (case doesn't matter).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemDescribe {
    pub board: BoardId,
    pub item: Id,
    /// At most 2 000 characters.
    #[serde(default)]
    pub text: String,
    /// At most 32 tags of 48 characters each.
    #[serde(default)]
    pub tags: Vec<String>,
}

/// Sets or clears the item's description. On error nothing changes.
pub fn apply(doc: &mut Document, describe: &ItemDescribe) -> Result<Outcome, CommandError> {
    let description = clean(describe)?;
    let Some(item) = doc.item_mut(describe.item) else {
        return Err(CommandError(format!("item {} does not exist", describe.item)));
    };
    item.description = description;
    Ok(Outcome::default())
}

/// The description to store, or `None` when there is nothing in it.
fn clean(describe: &ItemDescribe) -> Result<Option<Description>, CommandError> {
    let text = describe.text.trim();
    if text.chars().count() > MAX_DESCRIPTION_CHARS {
        return Err(CommandError(format!("a description has at most {MAX_DESCRIPTION_CHARS} characters")));
    }
    let mut tags: Vec<String> = Vec::new();
    for tag in &describe.tags {
        let tag = tag.trim().trim_start_matches('#').trim();
        if tag.is_empty() || tags.iter().any(|kept| kept.to_lowercase() == tag.to_lowercase()) {
            continue;
        }
        if tag.chars().count() > MAX_TAG_CHARS {
            return Err(CommandError(format!("a tag has at most {MAX_TAG_CHARS} characters: \"{tag}\"")));
        }
        tags.push(tag.to_owned());
    }
    if tags.len() > MAX_TAGS {
        return Err(CommandError(format!("an item has at most {MAX_TAGS} tags")));
    }
    if text.is_empty() && tags.is_empty() {
        return Ok(None);
    }
    Ok(Some(Description { text: text.to_owned(), tags }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::MediaKind;
    use crate::math::v2;
    use crate::model::ItemKind;

    fn photo(doc: &mut Document) -> Id {
        let kind = ItemKind::Media { asset: "abc.jpg".into(), media: MediaKind::Image };
        doc.add_item(kind, v2(0.0, 0.0), v2(100.0, 100.0))
    }

    fn describe(item: Id, text: &str, tags: &[&str]) -> ItemDescribe {
        ItemDescribe { board: 1, item, text: text.into(), tags: tags.iter().map(|tag| (*tag).to_owned()).collect() }
    }

    #[test]
    fn describing_stores_trimmed_text_and_unique_tags() {
        let mut doc = Document::default();
        let item = photo(&mut doc);
        apply(&mut doc, &describe(item, "  Beach at sunset ", &["#Beach", "beach", " sunset ", ""])).unwrap();
        let stored = doc.item(item).unwrap().description.clone().unwrap();
        assert_eq!(stored.text, "Beach at sunset");
        assert_eq!(stored.tags, vec!["Beach".to_owned(), "sunset".to_owned()]);
    }

    #[test]
    fn an_empty_description_removes_it() {
        let mut doc = Document::default();
        let item = photo(&mut doc);
        apply(&mut doc, &describe(item, "Fog", &[])).unwrap();
        apply(&mut doc, &describe(item, " ", &["#"])).unwrap();
        assert_eq!(doc.item(item).unwrap().description, None);
    }

    #[test]
    fn too_long_text_or_too_many_tags_are_refused() {
        let mut doc = Document::default();
        let item = photo(&mut doc);
        let long = "a".repeat(MAX_DESCRIPTION_CHARS + 1);
        assert!(apply(&mut doc, &describe(item, &long, &[])).is_err());
        let tags: Vec<String> = (0..=MAX_TAGS).map(|index| format!("tag{index}")).collect();
        let many = ItemDescribe { board: 1, item, text: String::new(), tags };
        assert!(apply(&mut doc, &many).is_err());
        assert!(apply(&mut doc, &describe(999, "x", &[])).is_err());
        assert_eq!(doc.item(item).unwrap().description, None);
    }
}

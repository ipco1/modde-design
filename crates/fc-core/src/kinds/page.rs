//! Page: the spec's Document (DR5.3). Long rich text, shown on the board as a compact card with its
//! icon, title and word count, or the start of its text (DR5.3.2), and edited in a large editor.

use super::{error, kind_command, kind_mut, wrong_kind};
use crate::assets::AssetId;
use crate::board_settings::CardIcon;
use crate::command::{CommandError, Outcome};
use crate::model::{Document, Id, ItemKind};
use crate::patch;
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Page {
    #[serde(default)]
    pub title: String,
    /// Rich text as Markdown (DR6).
    #[serde(default)]
    pub content: String,
    /// Cover image (an asset in `assets/`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<AssetId>,
    #[serde(default, skip_serializing_if = "is_auto")]
    pub icon: CardIcon,
    /// The card shows the start of the text instead of the icon (DR5.3.2).
    #[serde(default)]
    pub shows_preview: bool,
}

fn is_auto(icon: &CardIcon) -> bool {
    *icon == CardIcon::Auto
}

impl Page {
    /// Words in the content, Markdown markers included.
    // ponytail: counts `#` and `-` markers as words; switch to the rich-text engine's plain text.
    pub fn word_count(&self) -> usize {
        self.content.split_whitespace().count()
    }
}

kind_command!(
    /// Edits a page.
    PageCommand { Update(PageUpdate) }
);

/// Edits a page: title, Markdown content, cover, icon, or preview on the card (typing in the page
/// editor, the card's menu).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PageUpdate {
    pub board: BoardId,
    pub item: Id,
    #[serde(default)]
    pub title: Option<String>,
    /// The whole text, as Markdown.
    #[serde(default)]
    pub content: Option<String>,
    /// Asset id of the cover image. `null` removes it.
    #[serde(default, deserialize_with = "patch::clearable", skip_serializing_if = "Option::is_none")]
    pub cover: Option<Option<AssetId>>,
    #[serde(default)]
    pub icon: Option<CardIcon>,
    #[serde(default)]
    pub shows_preview: Option<bool>,
}

pub(crate) fn apply(doc: &mut Document, cmd: &PageCommand) -> Result<Outcome, CommandError> {
    let item = cmd.item();
    let page = match kind_mut(doc, item)? {
        ItemKind::Page(page) => page,
        other => return Err(wrong_kind(item, "page", other)),
    };
    match cmd {
        PageCommand::Update(update) => {
            if update.title.as_ref().is_some_and(|title| title.contains('\n')) {
                return error("a page title is one line");
            }
            patch::set(&mut page.title, &update.title);
            patch::set(&mut page.content, &update.content);
            patch::set(&mut page.cover, &update.cover);
            patch::set(&mut page.icon, &update.icon);
            patch::set(&mut page.shows_preview, &update.shows_preview);
        }
    }
    Ok(Outcome::default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{V2, v2};

    #[test]
    fn page_update_patches_only_the_given_fields() {
        let mut doc = Document::default();
        let page = Page { title: "Plot".into(), content: "Once upon".into(), ..Default::default() };
        let item = doc.add_item(ItemKind::Page(page), V2::ZERO, v2(240.0, 160.0));
        let update = PageUpdate { board: 1, item, content: Some("Once upon a time".into()), ..Default::default() };
        apply(&mut doc, &PageCommand::Update(update)).unwrap();
        let ItemKind::Page(page) = &doc.item(item).unwrap().kind else { panic!() };
        assert_eq!((page.title.as_str(), page.word_count()), ("Plot", 4));
        let bad = PageUpdate { board: 1, item, title: Some("a\nb".into()), ..Default::default() };
        assert!(apply(&mut doc, &PageCommand::Update(bad)).is_err());
    }
}

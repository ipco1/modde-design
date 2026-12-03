//! Strict board and item links for activation from outside the app.

use super::{LINK_PREFIX, MAX_SLUG_CHARS};
use crate::{BoardId, Id, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Open a board, or select and focus an item, using its local Modde link.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LinkOpen {
    /// `fc://board/<id>[/<slug>]` or `fc://item/<board>/<item>` in this workspace.
    pub url: String,
}

impl LinkOpen {
    /// Parses only the link grammar we generate. There are no paths, escapes or query arguments.
    pub fn target(&self) -> Result<(BoardId, Option<Id>), &'static str> {
        parse(&self.url).ok_or("Expected a Modde board or item link")
    }

    /// Checks the entire destination before the caller changes board, camera or selection.
    pub fn resolve(&self, ws: &Workspace) -> Result<(BoardId, Option<Id>), String> {
        let (board, item) = self.target()?;
        let found = ws.board(board).ok_or_else(|| format!("board {board} does not exist in this workspace"))?;
        if let Some(item) = item
            && !found.doc.item(item).is_some_and(|item| !item.is_hidden)
        {
            return Err(format!("item {item} is missing or hidden on board {board}"));
        }
        Ok((board, item))
    }
}

fn parse(url: &str) -> Option<(BoardId, Option<Id>)> {
    // ponytail: these local links identify a target only inside the workspace already open.
    if let Some(rest) = url.strip_prefix(LINK_PREFIX) {
        let (id, slug) = match rest.split_once('/') {
            Some((id, slug)) => (id, Some(slug)),
            None => (rest, None),
        };
        if let Some(slug) = slug
            && (slug.is_empty()
                || slug.len() > MAX_SLUG_CHARS
                || !slug.split('-').all(|word| {
                    !word.is_empty() && word.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
                }))
        {
            return None;
        }
        return Some((decimal_id(id)?, None));
    }
    let (board, item) = url.strip_prefix("fc://item/")?.split_once('/')?;
    Some((decimal_id(board)?, Some(decimal_id(item)?)))
}

fn decimal_id(text: &str) -> Option<u64> {
    if text.is_empty() || text.len() > 20 || text.starts_with('0') || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activation_accepts_generated_links_and_rejects_noncanonical_targets() {
        assert_eq!(parse(&super::super::board_link(12, "Home 04")), Some((12, None)));
        assert_eq!(parse("fc://board/12"), Some((12, None)));
        assert_eq!(parse("fc://item/12/45"), Some((12, Some(45))));
        for url in [
            "",
            "fc://board/0",
            "fc://board/+3",
            "fc://board/03",
            "fc://board/12/",
            "fc://board/12/home--page",
            "fc://board/12/caf\u{e9}",
            "fc://board/12/../../foo",
            "fc://item/12/%34",
            "fc://item/12/45?path=C:\\elsewhere",
            "fc://item/12/45#fragment",
            "fc://item/12/45\"",
            "fc://item/12/18446744073709551616",
            "fc://item/12/45 ",
            "fc://search?q=test",
        ] {
            assert_eq!(parse(url), None, "{url:?}");
        }
        assert_eq!(parse(&format!("fc://board/12/{}", "a".repeat(49))), None);
    }

    #[test]
    fn activation_requires_the_item_in_the_current_workspace() {
        let mut ws = Workspace::default();
        let board = ws.add_project("Campaign");
        let doc = &mut ws.board_mut(board).unwrap().doc;
        let item = doc.add_item(
            crate::ItemKind::Note { text: "Review".to_owned() },
            crate::V2::ZERO,
            crate::v2(220.0, 120.0),
        );
        let link = LinkOpen { url: format!("fc://item/{board}/{item}") };
        assert_eq!(link.resolve(&ws), Ok((board, Some(item))));
        ws.board_mut(board).unwrap().doc.item_mut(item).unwrap().is_hidden = true;
        assert!(link.resolve(&ws).unwrap_err().contains("hidden"));
        let missing = LinkOpen { url: format!("fc://item/{board}/9999") };
        assert!(missing.resolve(&ws).unwrap_err().contains("item 9999"));
        let project = LinkOpen { url: super::super::board_link(board, "Campaign") };
        assert_eq!(project.resolve(&ws), Ok((board, None)));
    }
}

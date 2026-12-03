//! Deep links (DR2.3.5, DR5.3.3, DR12.1.5): the `fc://` addresses an operating system hands to the app, from a
//! browser, a note in another program or a shell (`frankencanvas fc://board/12`).
//!
//! | Link | Opens |
//! |:--|:--|
//! | `fc://board/<board>[/<slug>]` | the board |
//! | `fc://item/<board>/<item>` | the board with the item in the middle (a page opens its editor) |
//! | `fc://page/<board>/<item>` | the page in the large editor, whatever board holds it |
//! | `fc://page/<item>` | a document outside any board (DR5.3.8); the item id is looked up in the project's documents |
//! | `fc://search?q=...` | the search box with that search (see [`crate::search::link`]) |
//!
//! Links come from outside, so [`DeepLink::parse`] reads them into a typed value and refuses anything longer than
//! [`MAX_LINK_BYTES`] or with an id that isn't plain decimal digits (code-style 8.7).

use crate::model::Id;
use crate::search::SearchArgs;
use crate::search::link::{SEARCH_LINK_PREFIX, from_link, to_link};
use crate::workspace::BoardId;

/// Longest link the app reads (bytes). A search link carries filters, so it is the long one; the rest is under 64.
pub const MAX_LINK_BYTES: usize = 4096;

const BOARD_PREFIX: &str = "fc://board/";
const ITEM_PREFIX: &str = "fc://item/";
const PAGE_PREFIX: &str = "fc://page/";
/// The command-line flag that names a board (`--board <id>`).
const BOARD_FLAG: &str = "--board";

/// Where a deep link goes.
#[derive(Clone, Debug, PartialEq)]
pub enum DeepLink {
    Board { board: BoardId },
    Item { board: BoardId, item: Id },
    /// A page in the large editor. Without `board` it is a document outside any board (DR5.3.8).
    Page { board: Option<BoardId>, item: Id },
    Search(Box<SearchArgs>),
}

impl DeepLink {
    /// The link `text` says, or `None` when it isn't a link of this app (a path, a web address, a bad id).
    pub fn parse(text: &str) -> Option<DeepLink> {
        let link = text.trim();
        if link.len() > MAX_LINK_BYTES {
            return None;
        }
        if link.starts_with(SEARCH_LINK_PREFIX) {
            return from_link(link).map(|args| DeepLink::Search(Box::new(args)));
        }
        if let Some(rest) = link.strip_prefix(BOARD_PREFIX) {
            let board = ids(rest).first().copied()?;
            return Some(DeepLink::Board { board });
        }
        if let Some(rest) = link.strip_prefix(ITEM_PREFIX) {
            let [board, item] = ids(rest)[..] else { return None };
            return Some(DeepLink::Item { board, item });
        }
        let rest = link.strip_prefix(PAGE_PREFIX)?;
        match ids(rest)[..] {
            [item] => Some(DeepLink::Page { board: None, item }),
            [board, item] => Some(DeepLink::Page { board: Some(board), item }),
            _ => None,
        }
    }

    /// The link as it is written, so `parse(to_link())` gives the same value.
    pub fn to_link(&self) -> String {
        match self {
            DeepLink::Board { board } => format!("{BOARD_PREFIX}{board}"),
            DeepLink::Item { board, item } => format!("{ITEM_PREFIX}{board}/{item}"),
            DeepLink::Page { board: Some(board), item } => format!("{PAGE_PREFIX}{board}/{item}"),
            DeepLink::Page { board: None, item } => format!("{PAGE_PREFIX}{item}"),
            DeepLink::Search(args) => to_link(args),
        }
    }
}

/// The leading path segments of `rest` that are ids, up to the first one that isn't (a slug, `?query`, `#fragment`).
/// A segment that is neither empty nor an id ends the list; the caller decides whether the count is right.
fn ids(rest: &str) -> Vec<u64> {
    let path = rest.split(['?', '#']).next().unwrap_or_default();
    let mut found = Vec::new();
    for segment in path.split('/').filter(|segment| !segment.is_empty()) {
        match parse_id(segment) {
            Some(id) => found.push(id),
            None => break,
        }
    }
    found
}

/// Only plain decimal digits without a leading zero, as `richtext` reads them, so one id has one spelling.
fn parse_id(text: &str) -> Option<u64> {
    let is_digits = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    let is_canonical = text == "0" || !text.starts_with('0');
    if is_digits && is_canonical { text.parse().ok() } else { None }
}

/// The link a command line carries: `fc://...` or `--board <id>`, whichever comes first. The other arguments are
/// left for the caller (the project folder), see [`without_link`].
pub fn from_args(args: &[String]) -> Option<DeepLink> {
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == BOARD_FLAG {
            return iter.next().and_then(|id| parse_id(id)).map(|board| DeepLink::Board { board });
        }
        if let Some(link) = DeepLink::parse(arg) {
            return Some(link);
        }
    }
    None
}

/// The arguments that aren't a deep link (see [`from_args`]).
pub fn without_link(args: &[String]) -> Vec<String> {
    let mut kept = Vec::new();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == BOARD_FLAG {
            iter.next();
            continue;
        }
        if DeepLink::parse(arg).is_none() {
            kept.push(arg.clone());
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_of_link_is_read_and_written_back_the_same() {
        let search = DeepLink::parse("fc://search?q=fog&kind=Note").unwrap();
        let links = [
            DeepLink::Board { board: 12 },
            DeepLink::Item { board: 3, item: 45 },
            DeepLink::Page { board: Some(3), item: 45 },
            DeepLink::Page { board: None, item: 7 },
            search,
        ];
        for link in links {
            assert_eq!(DeepLink::parse(&link.to_link()), Some(link.clone()), "{link:?}");
        }
    }

    #[test]
    fn a_board_link_ignores_its_slug_and_a_trailing_slash() {
        let expected = Some(DeepLink::Board { board: 12 });
        assert_eq!(DeepLink::parse("fc://board/12/act-ii-the-cellar"), expected);
        assert_eq!(DeepLink::parse("  fc://board/12/ "), expected);
        assert_eq!(DeepLink::parse("fc://board/12?from=mail#top"), expected);
    }

    #[test]
    fn a_page_link_takes_one_id_for_a_document_or_two_for_a_board_and_its_page() {
        assert_eq!(DeepLink::parse("fc://page/9"), Some(DeepLink::Page { board: None, item: 9 }));
        assert_eq!(DeepLink::parse("fc://page/4/9/"), Some(DeepLink::Page { board: Some(4), item: 9 }));
        assert_eq!(DeepLink::parse("fc://page/"), None);
        assert_eq!(DeepLink::parse("fc://page/1/2/3"), None);
        assert_eq!(DeepLink::parse("fc://item/4"), None, "an item link needs its board");
    }

    #[test]
    fn hostile_links_are_refused_without_a_panic() {
        let long = format!("fc://search?q={}", "a".repeat(MAX_LINK_BYTES));
        let refused = [
            "",
            "fc://",
            "fc://board/",
            "fc://board/+1",
            "fc://board/01",
            "fc://board/-3",
            "fc://board/99999999999999999999999",
            "fc://board/\u{e9}\u{e9}",
            "fc:/board/1",
            "https://example.com/fc://board/1",
            "FC://board/1",
            "fc://unknown/1",
            &long,
        ];
        for text in refused {
            assert_eq!(DeepLink::parse(text), None, "{text:?}");
        }
    }

    #[test]
    fn a_search_link_keeps_its_query() {
        let Some(DeepLink::Search(args)) = DeepLink::parse("fc://search?q=caf%C3%A9+fog") else { panic!("not a search") };
        assert_eq!(args.query, "caf\u{e9} fog");
        assert!(matches!(DeepLink::parse("fc://search"), Some(DeepLink::Search(_))));
    }

    #[test]
    fn the_command_line_names_a_link_and_leaves_the_project_folder() {
        let args = |list: &[&str]| list.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>();
        let page = args(&["/tmp/fc", "fc://page/4/9"]);
        assert_eq!(from_args(&page), Some(DeepLink::Page { board: Some(4), item: 9 }));
        assert_eq!(without_link(&page), args(&["/tmp/fc"]));
        let flag = args(&["--board", "7", "/tmp/fc"]);
        assert_eq!(from_args(&flag), Some(DeepLink::Board { board: 7 }));
        assert_eq!(without_link(&flag), args(&["/tmp/fc"]));
        assert_eq!(from_args(&args(&["--board", "seven"])), None);
        assert_eq!(from_args(&args(&["/tmp/fc"])), None);
    }
}

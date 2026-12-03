//! Deep links (DR2.3.5, DR5.3.3, DR12.1.5): the `fc://` addresses an operating system hands to the app, from a
//! browser, a note in another program or a shell (`frankencanvas fc://board/12`).
//!
//! | Link | Opens |
//! |:--|:--|
//! | `fc://board/<board>[/<slug>]` | the board |
//! | `fc://item/<board>/<item>` | the board with the item in the middle (a page opens its editor) |
//! | `fc://page/<board>/<item>` | the page in the large editor, whatever board holds it |
//! | `fc://page/<item>` | best effort: a document outside any board (DR5.3.8). Item ids repeat across boards, so the app never writes this form; it looks in the open project first |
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
/// The command-line flag the registered handler puts before the link (modde --link <fc://...>): see [`read_args`].
pub const LINK_FLAG: &str = "--link";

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

/// What the command line asks for: a link to open, or a project folder, never both.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LaunchArgs {
    /// The link to open after start.
    pub link: Option<DeepLink>,
    /// The project folder, as written. Never comes from a link argument.
    pub folder: Option<String>,
    /// Why a link argument was refused. The app starts normally and shows it in the status line.
    pub link_error: Option<String>,
}

/// Reads the command line the app was started with.
///
/// The system starts the app for every `fc://` click, with text a web page chose, so a link never becomes a folder:
///
/// - `--link <value>` (what the registered handler passes) uses that one value and ignores every other argument,
///   so a launcher that doesn't quote `%1` can't smuggle in a second argument such as a network path;
/// - failing that, if any argument starts with `fc:` (any case) the first such argument is the link and every
///   other argument is dropped;
/// - a link that doesn't parse opens nothing and is reported in `link_error`;
/// - otherwise `--board <id>` names a board and the first other argument is the project folder.
pub fn read_args(args: &[String]) -> LaunchArgs {
    if let Some(position) = args.iter().position(|arg| arg == LINK_FLAG) {
        return only_link(args.get(position + 1).map(String::as_str));
    }
    if let Some(arg) = args.iter().find(|arg| looks_like_link(arg)) {
        return only_link(Some(arg));
    }
    let mut launch = LaunchArgs::default();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == BOARD_FLAG {
            let board = iter.next().and_then(|id| parse_id(id));
            launch.link = board.map(|board| DeepLink::Board { board });
            launch.link_error = board.is_none().then(|| format!("{BOARD_FLAG} needs a board number"));
        } else if launch.folder.is_none() {
            launch.folder = Some(arg.clone());
        }
    }
    launch
}

/// Whether `arg` is written as a Modde link, even one that doesn't parse (`FC://board/1`, `fc://x`).
fn looks_like_link(arg: &str) -> bool {
    arg.trim_start().get(..3).is_some_and(|scheme| scheme.eq_ignore_ascii_case("fc:"))
}

fn only_link(text: Option<&str>) -> LaunchArgs {
    let Some(text) = text else {
        return LaunchArgs { link_error: Some(format!("{LINK_FLAG} needs a link")), ..LaunchArgs::default() };
    };
    match DeepLink::parse(text) {
        Some(link) => LaunchArgs { link: Some(link), ..LaunchArgs::default() },
        None => LaunchArgs { link_error: Some(format!("`{}` is not a Modde link", shortened(text))), ..LaunchArgs::default() },
    }
}

/// The start of `text`, cut on a character boundary, for an error message.
pub fn shortened(text: &str) -> String {
    const MAX_CHARS: usize = 60;
    let shown: String = text.chars().take(MAX_CHARS).collect();
    if shown.len() < text.len() { format!("{shown}\u{2026}") } else { shown }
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

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|arg| (*arg).to_owned()).collect()
    }

    #[test]
    fn the_command_line_names_a_link_and_never_a_folder_with_it() {
        let page = read_args(&args(&["/tmp/fc", "fc://page/4/9"]));
        assert_eq!(page.link, Some(DeepLink::Page { board: Some(4), item: 9 }));
        assert_eq!(page.folder, None, "a link launch ignores the other arguments");
        let flag = read_args(&args(&["--board", "7", "/tmp/fc"]));
        assert_eq!(flag.link, Some(DeepLink::Board { board: 7 }));
        assert_eq!(flag.folder.as_deref(), Some("/tmp/fc"));
        let folder = read_args(&args(&["/tmp/fc"]));
        assert_eq!(folder, LaunchArgs { folder: Some("/tmp/fc".into()), ..LaunchArgs::default() });
        assert!(read_args(&args(&["--board", "seven"])).link_error.is_some());
        assert_eq!(read_args(&[]), LaunchArgs::default());
    }

    #[test]
    fn a_link_that_does_not_parse_is_an_error_and_never_the_project_folder() {
        for bad in ["fc://bad", "FC://board/1", "fc://x", "fc://board/abc", " fc:board"] {
            let launch = read_args(&args(&[bad]));
            assert_eq!(launch.folder, None, "{bad:?} must not become a folder");
            assert_eq!(launch.link, None, "{bad:?}");
            assert!(launch.link_error.is_some_and(|error| error.contains("not a Modde link")), "{bad:?}");
        }
    }

    #[test]
    fn a_launcher_that_does_not_quote_the_link_cannot_add_a_project_folder() {
        // `fc://x" "\\host\share\project` split at the quote by a launcher that doesn't quote %1.
        let split = read_args(&args(&["fc://x\"", r"\\host\share\project"]));
        assert_eq!(split.folder, None);
        assert!(split.link_error.is_some());
        let valid_first = read_args(&args(&["fc://board/3", r"C:\y"]));
        assert_eq!(valid_first, LaunchArgs { link: Some(DeepLink::Board { board: 3 }), ..LaunchArgs::default() });
        let after_folder = read_args(&args(&[r"C:\y", "fc://board/3"]));
        assert_eq!(after_folder.folder, None);
        let unquoted = read_args(&args(&["fc://x\" \"C:\\y"]));
        assert_eq!(unquoted.folder, None);
        assert!(unquoted.link_error.is_some());
    }

    #[test]
    fn the_link_flag_uses_only_its_value_and_ignores_every_other_argument() {
        let launch = read_args(&args(&[r"\\host\share\project", "--link", "fc://board/5", "--board", "9", r"C:\y"]));
        assert_eq!(launch, LaunchArgs { link: Some(DeepLink::Board { board: 5 }), ..LaunchArgs::default() });
        let bad = read_args(&args(&["--link", "fc://x\"", r"\\host\share\project"]));
        assert_eq!(bad.folder, None);
        assert_eq!(bad.link, None);
        assert!(bad.link_error.is_some());
        assert!(read_args(&args(&["--link"])).link_error.is_some(), "a flag without a value is an error too");
        assert_eq!(read_args(&args(&["--link", r"C:\y"])).folder, None, "a path after the flag is not a folder");
    }}

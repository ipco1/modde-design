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
//! | `fc://join?server=<url>&room=<id>&invite=<token>` | joins a live room (`docs/design/collab-server.md` §10); see [`JoinLink`] |
//!
//! Links come from outside, so [`DeepLink::parse`] reads them into a typed value and refuses anything longer than
//! [`MAX_LINK_BYTES`]. Board and item links use the strict grammar of [`crate::board_info::LinkOpen`]: plain decimal
//! ids, a slug of lower-case words, no path, escape, query or fragment. [`read_args`] turns a command line into a
//! link or a project folder, never both.

use crate::board_info::{LinkOpen, parse_target};
use crate::model::Id;
use crate::search::SearchArgs;
use crate::search::link::{SEARCH_LINK_PREFIX, from_link, to_link};
use crate::workspace::BoardId;

/// Longest link the app reads (bytes). A search link carries filters, so it is the long one; the rest is under 64.
pub const MAX_LINK_BYTES: usize = 4096;

const PAGE_PREFIX: &str = "fc://page/";
/// The command-line flag that names a board (`--board <id>`).
const BOARD_FLAG: &str = "--board";
/// The flag the registered Windows handler puts before the link (`modde --activate-link "<fc://...>"`).
pub const ACTIVATE_FLAG: &str = "--activate-link";

/// Where a deep link goes.
#[derive(Clone, Debug, PartialEq)]
pub enum DeepLink {
    Board { board: BoardId },
    Item { board: BoardId, item: Id },
    /// A page in the large editor. Without `board` it is a document outside any board (DR5.3.8).
    Page { board: Option<BoardId>, item: Id },
    Search(Box<SearchArgs>),
    /// An invite to a live room. Opening it asks for a name and a colour first; nothing is joined by the link alone.
    Join(JoinLink),
}

/// The invite link of a live room: the server, the room and the invite token, in this order and nothing else.
///
/// The grammar is as strict as the board links: `server` is an `http(s)` address written with `%XX` escapes (no
/// user name, query or fragment), `room` and `invite` are plain `[A-Za-z0-9_-]` words, and every key appears once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JoinLink {
    pub server: String,
    pub room: String,
    pub invite: String,
}

const JOIN_PREFIX: &str = "fc://join?";
/// Longest server address, room id and invite token a join link carries (bytes).
const MAX_SERVER_BYTES: usize = 256;
const MAX_ROOM_BYTES: usize = 64;
const MAX_INVITE_BYTES: usize = 128;

impl JoinLink {
    /// The link `text` says, or `None` for anything outside the grammar.
    pub fn parse(text: &str) -> Option<JoinLink> {
        let query = text.strip_prefix(JOIN_PREFIX)?;
        let mut parts = query.split('&');
        let server = percent_decode(parts.next()?.strip_prefix("server=")?)?;
        let room = parts.next()?.strip_prefix("room=")?;
        let invite = parts.next()?.strip_prefix("invite=")?;
        if parts.next().is_some() || !is_server_address(&server) {
            return None;
        }
        let is_word = |word: &str, max: usize| {
            !word.is_empty() && word.len() <= max && word.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        };
        (is_word(room, MAX_ROOM_BYTES) && is_word(invite, MAX_INVITE_BYTES))
            .then(|| JoinLink { server, room: room.to_owned(), invite: invite.to_owned() })
    }

    /// The link as it is written, so `parse(to_link())` gives the same value.
    pub fn to_link(&self) -> String {
        format!("{JOIN_PREFIX}server={}&room={}&invite={}", percent_encode(&self.server), self.room, self.invite)
    }

    /// The invite as a web address, `<server>/join/<room>?invite=<token>`. It is what people send: chats and
    /// browsers make it clickable (an `fc://` link often isn't), and the page the server shows opens the app.
    pub fn to_web_link(&self) -> String {
        format!("{}/join/{}?invite={}", self.server.trim_end_matches('/'), self.room, self.invite)
    }

    /// A link someone pasted or typed: the `fc://join?…` link or its web form ([`JoinLink::to_web_link`]), with
    /// spaces around it. Both go through the same checks as [`JoinLink::parse`].
    pub fn parse_pasted(text: &str) -> Option<JoinLink> {
        let text = text.trim();
        if text.len() > MAX_LINK_BYTES {
            return None;
        }
        if text.starts_with(JOIN_PREFIX) {
            return JoinLink::parse(text);
        }
        let (server, rest) = text.rsplit_once("/join/")?;
        let (room, invite) = rest.split_once("?invite=")?;
        let candidate = JoinLink { server: server.to_owned(), room: room.to_owned(), invite: invite.to_owned() };
        JoinLink::parse(&candidate.to_link())
    }
}

/// `http://` or `https://`, a host, and nothing a link could use to point somewhere else: no user name, no fragment,
/// no query, no spaces or control characters.
fn is_server_address(server: &str) -> bool {
    let Some(rest) = server.strip_prefix("https://").or_else(|| server.strip_prefix("http://")) else { return false };
    let host = rest.trim_end_matches('/');
    server.len() <= MAX_SERVER_BYTES
        && !host.is_empty()
        && !host.contains(['@', '?', '#', '\\'])
        && server.bytes().all(|b| b.is_ascii_graphic())
}

/// Percent-encodes everything but letters, digits and `-_.~`.
fn percent_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(char::from(byte)),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// Reads `%XX` escapes. A broken escape, a `+` or invalid UTF-8 makes the whole link invalid.
fn percent_decode(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'%' => {
                let hex = std::str::from_utf8(bytes.get(index + 1..index + 3)?).ok()?;
                out.push(u8::from_str_radix(hex, 16).ok()?);
                index += 3;
            }
            b'+' => return None,
            other => {
                out.push(other);
                index += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

impl DeepLink {
    /// The link `text` says, or `None` when it isn't a link of this app (a path, a web address, a bad id).
    pub fn parse(text: &str) -> Option<DeepLink> {
        if text.len() > MAX_LINK_BYTES {
            return None;
        }
        if text.starts_with(SEARCH_LINK_PREFIX) {
            return from_link(text).map(|args| DeepLink::Search(Box::new(args)));
        }
        if text.starts_with(JOIN_PREFIX) {
            return JoinLink::parse(text).map(DeepLink::Join);
        }
        if let Some(rest) = text.strip_prefix(PAGE_PREFIX) {
            return match rest.split('/').collect::<Vec<_>>()[..] {
                [item] => Some(DeepLink::Page { board: None, item: parse_id(item)? }),
                [board, item] => Some(DeepLink::Page { board: Some(parse_id(board)?), item: parse_id(item)? }),
                _ => None,
            };
        }
        match parse_target(text)? {
            (board, None) => Some(DeepLink::Board { board }),
            (board, Some(item)) => Some(DeepLink::Item { board, item }),
        }
    }

    /// The link as it is written, so `parse(to_link())` gives the same value.
    pub fn to_link(&self) -> String {
        match self {
            DeepLink::Board { board } => format!("{}{board}", crate::board_info::LINK_PREFIX),
            DeepLink::Item { board, item } => format!("fc://item/{board}/{item}"),
            DeepLink::Page { board: Some(board), item } => format!("{PAGE_PREFIX}{board}/{item}"),
            DeepLink::Page { board: None, item } => format!("{PAGE_PREFIX}{item}"),
            DeepLink::Search(args) => to_link(args),
            DeepLink::Join(join) => join.to_link(),
        }
    }
}

/// Only plain decimal digits without a leading zero, so one id has one spelling.
fn parse_id(text: &str) -> Option<u64> {
    crate::board_info::parse_decimal_id(text)
}

/// What the command line asks for: a link to open, or a project folder, never both.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LaunchArgs {
    /// The link to open after start. When it is set, `folder` and `board` are `None`.
    pub link: Option<LinkOpen>,
    /// `--board <id>`: a board of the folder to open.
    pub board: Option<BoardId>,
    /// The project folder, as written. Never comes from a link argument.
    pub folder: Option<String>,
}

/// Reads the command line the app was started with.
///
/// The system starts the app for every `fc://` click, with text a web page chose, so a link never becomes a folder:
///
/// - `--activate-link <value>` (what the registered handler passes) must be the whole command line: any other
///   argument, such as a second one a launcher that doesn't quote `%1` split off the link, is refused;
/// - failing that, if any argument starts with `fc:` (any case) exactly one may, it must be a link of this app, and
///   every other argument is dropped (no folder, no `--board`);
/// - otherwise `--board <id>` names a board and the first other argument is the project folder.
///
/// The error is for the person who started the app: nothing opens, and nothing is taken for a folder.
pub fn read_args(args: &[String]) -> Result<LaunchArgs, String> {
    if args.iter().any(|arg| arg == ACTIVATE_FLAG) {
        let [flag, value] = args else { return Err(ONE_LINK.to_owned()) };
        return if flag == ACTIVATE_FLAG { only_link(value) } else { Err(ONE_LINK.to_owned()) };
    }
    let mut links = args.iter().filter(|arg| looks_like_link(arg));
    if let Some(first) = links.next() {
        return if links.next().is_some() { Err(ONE_LINK.to_owned()) } else { only_link(first) };
    }
    let mut launch = LaunchArgs::default();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == BOARD_FLAG {
            launch.board = iter.next().and_then(|id| parse_id(id));
        } else if launch.folder.is_none() {
            launch.folder = Some(arg.clone());
        }
    }
    Ok(launch)
}

const ONE_LINK: &str = "Expected exactly one Modde link";

/// Reads the one line a second launch hands to the running app (`frankencanvas fc://board/3` while another window
/// has the project open). The line is the link and a line end, nothing else: the same strict grammar as the
/// command line, so a local program that writes to the socket can't make the app open anything a click couldn't.
pub fn read_handover(line: &str) -> Result<LinkOpen, String> {
    let text = line.strip_suffix('\n').unwrap_or(line);
    let text = text.strip_suffix('\r').unwrap_or(text);
    only_link(text)?.link.ok_or_else(|| ONE_LINK.to_owned())
}

/// Whether `arg` is written as a Modde link, even one that doesn't parse (`FC://board/1`, `fc://x`).
fn looks_like_link(arg: &str) -> bool {
    arg.trim_start().get(..3).is_some_and(|scheme| scheme.eq_ignore_ascii_case("fc:"))
}

fn only_link(text: &str) -> Result<LaunchArgs, String> {
    let link = LinkOpen { url: text.to_owned() };
    link.destination().map_err(|reason| format!("{reason}: `{}`", shortened(text)))?;
    Ok(LaunchArgs { link: Some(link), ..LaunchArgs::default() })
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

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|arg| (*arg).to_owned()).collect()
    }

    fn target(launch: &LaunchArgs) -> Option<DeepLink> {
        launch.link.as_ref().and_then(|link| link.destination().ok())
    }

    #[test]
    fn every_kind_of_link_is_read_and_written_back_the_same() {
        let search = DeepLink::parse("fc://search?q=fog&kind=Note").unwrap();
        let links = [
            DeepLink::Board { board: 12 },
            DeepLink::Item { board: 3, item: 45 },
            DeepLink::Page { board: Some(3), item: 45 },
            DeepLink::Page { board: None, item: 7 },
            search,
            DeepLink::Join(JoinLink {
                server: "https://quiet-fox.trycloudflare.com".into(),
                room: "r-12".into(),
                invite: "Zx9_-a".into(),
            }),
        ];
        for link in links {
            assert_eq!(DeepLink::parse(&link.to_link()), Some(link.clone()), "{link:?}");
        }
    }

    #[test]
    fn a_board_link_ignores_its_slug_but_takes_no_query_or_trailing_slash() {
        assert_eq!(DeepLink::parse("fc://board/12/act-ii-the-cellar"), Some(DeepLink::Board { board: 12 }));
        for refused in ["fc://board/12/", "fc://board/12?from=mail#top", "  fc://board/12", "fc://board/12 "] {
            assert_eq!(DeepLink::parse(refused), None, "{refused:?}");
        }
    }

    #[test]
    fn a_page_link_takes_one_id_for_a_document_or_two_for_a_board_and_its_page() {
        assert_eq!(DeepLink::parse("fc://page/9"), Some(DeepLink::Page { board: None, item: 9 }));
        assert_eq!(DeepLink::parse("fc://page/4/9"), Some(DeepLink::Page { board: Some(4), item: 9 }));
        for refused in ["fc://page/", "fc://page/1/2/3", "fc://page/4/9/", "fc://page/4/9?x=1", "fc://page/04/9"] {
            assert_eq!(DeepLink::parse(refused), None, "{refused:?}");
        }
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
            "fc://page/\u{e9}",
            &long,
        ];
        for text in refused {
            assert_eq!(DeepLink::parse(text), None, "{text:?}");
        }
    }

    #[test]
    fn a_join_link_names_a_server_a_room_and_an_invite_and_refuses_everything_else() {
        let ok = "fc://join?server=http%3A%2F%2F192.168.1.5%3A8080&room=abc123&invite=tok-en_9";
        let Some(DeepLink::Join(join)) = DeepLink::parse(ok) else { panic!("not a join link") };
        assert_eq!((join.server.as_str(), join.room.as_str(), join.invite.as_str()), ("http://192.168.1.5:8080", "abc123", "tok-en_9"));
        assert_eq!(join.to_link(), ok);
        let long_room = format!("fc://join?server=https%3A%2F%2Fa.b&room={}&invite=x", "r".repeat(65));
        let refused = [
            "fc://join",
            "fc://join?",
            "fc://join?server=https%3A%2F%2Fa.b&room=r",
            "fc://join?room=r&server=https%3A%2F%2Fa.b&invite=x",
            "fc://join?server=https%3A%2F%2Fa.b&room=r&invite=x&extra=1",
            "fc://join?server=https%3A%2F%2Fa.b&room=r&invite=x#top",
            "fc://join?server=ftp%3A%2F%2Fa.b&room=r&invite=x",
            "fc://join?server=https%3A%2F%2Fuser%40a.b&room=r&invite=x",
            "fc://join?server=https%3A%2F%2Fa.b%2F%3Fq%3D1&room=r&invite=x",
            "fc://join?server=https%3A%2F%2Fa.b%20c&room=r&invite=x",
            "fc://join?server=https%3A%2F%2Fa.b&room=r%2Fs&invite=x",
            "fc://join?server=https%3A%2F%2Fa.b&room=&invite=x",
            "fc://join?server=https%3A%2F%2Fa.b&room=r&invite=a+b",
            "fc://join?server=https://a.b&room=r&invite=\u{e9}",
            &long_room,
        ];
        for text in refused {
            assert_eq!(DeepLink::parse(text), None, "{text:?}");
        }
    }

    #[test]
    fn a_pasted_invite_is_the_fc_link_or_its_web_page_and_nothing_looser() {
        let link = JoinLink {
            server: "https://wishlist-greatly.trycloudflare.com".to_owned(),
            room: "641b1bf5".to_owned(),
            invite: "80df44ef".to_owned(),
        };
        let web = link.to_web_link();
        assert_eq!(web, "https://wishlist-greatly.trycloudflare.com/join/641b1bf5?invite=80df44ef");
        assert_eq!(JoinLink::parse_pasted(&format!("  {web}\n")), Some(link.clone()));
        assert_eq!(JoinLink::parse_pasted(&link.to_link()), Some(link.clone()));
        // A server under a path keeps it; a local one keeps its port.
        let under_path = JoinLink::parse_pasted("https://modde.design/eu/join/r1?invite=t1").expect("a web invite");
        assert_eq!(under_path.server, "https://modde.design/eu");
        let local = JoinLink::parse_pasted("http://192.168.1.5:8787/join/r1?invite=t1").expect("a local invite");
        assert_eq!(local.server, "http://192.168.1.5:8787");
        let refused = [
            "",
            "https://a.b/join/r1",
            "https://a.b/join/r1?invite=",
            "https://a.b/join/r1?invite=t1&more=1",
            "https://a.b/join/r1/x?invite=t1",
            "https://user@a.b/join/r1?invite=t1",
            "ftp://a.b/join/r1?invite=t1",
            "a.b/join/r1?invite=t1",
            "https://a.b/join/r\u{e9}?invite=t1",
            "https://a.b?q=1/join/r1?invite=t1",
        ];
        for text in refused {
            assert_eq!(JoinLink::parse_pasted(text), None, "{text:?}");
        }
        assert_eq!(JoinLink::parse_pasted(&"x".repeat(MAX_LINK_BYTES + 1)), None);
    }

    #[test]
    fn a_search_link_keeps_its_query() {
        let Some(DeepLink::Search(args)) = DeepLink::parse("fc://search?q=caf%C3%A9+fog") else { panic!("not a search") };
        assert_eq!(args.query, "caf\u{e9} fog");
        assert!(matches!(DeepLink::parse("fc://search"), Some(DeepLink::Search(_))));
    }

    #[test]
    fn the_command_line_names_a_link_and_never_a_folder_with_it() {
        let page = read_args(&args(&["/tmp/fc", "fc://page/4/9"])).unwrap();
        assert_eq!(target(&page), Some(DeepLink::Page { board: Some(4), item: 9 }));
        assert_eq!((page.folder, page.board), (None, None), "a link launch ignores the other arguments");
        let flag = read_args(&args(&["--board", "7", "/tmp/fc"])).unwrap();
        assert_eq!((flag.link, flag.board, flag.folder.as_deref()), (None, Some(7), Some("/tmp/fc")));
        let folder = read_args(&args(&["/tmp/fc"])).unwrap();
        assert_eq!(folder, LaunchArgs { folder: Some("/tmp/fc".into()), ..LaunchArgs::default() });
        assert_eq!(read_args(&args(&["--board", "seven"])).unwrap().board, None);
        assert_eq!(read_args(&[]), Ok(LaunchArgs::default()));
    }

    #[test]
    fn a_link_that_does_not_parse_is_an_error_and_never_the_project_folder() {
        for bad in ["fc://bad", "FC://board/1", "fc://x", "fc://board/abc", " fc:board", "fc://board/1/"] {
            let error = read_args(&args(&[bad])).expect_err(bad);
            assert!(error.contains("Modde link"), "{bad:?}: {error}");
            assert!(read_args(&args(&["--activate-link", bad])).is_err(), "{bad:?} through the flag");
        }
    }

    #[test]
    fn a_launcher_that_does_not_quote_the_link_cannot_add_a_project_folder() {
        // `fc://x" "\\host\share\project` split at the quote by a launcher that doesn't quote %1.
        assert!(read_args(&args(&["fc://x\"", r"\\host\share\project"])).is_err());
        assert!(read_args(&args(&["fc://x\" \"C:\\y"])).is_err());
        let valid_first = read_args(&args(&["fc://board/3", r"C:\y"])).unwrap();
        assert_eq!(valid_first.folder, None);
        assert_eq!(target(&valid_first), Some(DeepLink::Board { board: 3 }));
        let after_folder = read_args(&args(&[r"C:\y", "fc://board/3"])).unwrap();
        assert_eq!(after_folder.folder, None);
        assert!(read_args(&args(&["fc://board/3", "fc://board/4"])).is_err(), "two links are one too many");
    }

    #[test]
    fn the_activation_flag_accepts_exactly_its_value_and_nothing_else() {
        let launch = read_args(&args(&["--activate-link", "fc://board/5"])).unwrap();
        assert_eq!(target(&launch), Some(DeepLink::Board { board: 5 }));
        assert_eq!((launch.folder, launch.board), (None, None));
        let extra_after = args(&["--activate-link", "fc://board/5", r"\\host\share\project"]);
        let extra_before = args(&[r"\\host\share\project", "--activate-link", "fc://board/5"]);
        let with_board = args(&["--activate-link", "fc://board/5", "--board", "9"]);
        for refused in [extra_after, extra_before, with_board] {
            assert!(read_args(&refused).is_err(), "{refused:?}");
        }
        assert!(read_args(&args(&["--activate-link"])).is_err(), "a flag without a value is an error too");
        assert!(read_args(&args(&["--activate-link", r"C:\y"])).is_err(), "a path after the flag is not a folder");
    }

    #[test]
    fn a_handed_over_line_is_one_link_and_a_line_end() {
        let link = read_handover("fc://search?q=fog\n").unwrap();
        assert_eq!(link.url, "fc://search?q=fog");
        assert_eq!(read_handover("fc://page/4/9\r\n").unwrap().url, "fc://page/4/9");
        assert_eq!(read_handover("fc://board/3").unwrap().url, "fc://board/3", "the line end is optional");
    }

    #[test]
    fn a_handed_over_line_with_anything_else_is_refused() {
        let long = format!("fc://search?q={}", "a".repeat(MAX_LINK_BYTES));
        let refused = [
            "",
            "\n",
            "/tmp/fc-project\n",
            "fc://x\n",
            " fc://board/3\n",
            "fc://board/3 \n",
            "fc://board/3\nfc://board/4\n",
            "fc://board/3\n\n",
            "fc://board/3\0",
            "fc://board/3\r\r\n",
            "--activate-link fc://board/3",
            "fc://board/\u{e9}\n",
            &long,
        ];
        for line in refused {
            assert!(read_handover(line).is_err(), "{line:?}");
        }
    }
}

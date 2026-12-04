//! A search as a link (DR12.1.5): `fc://search?q=fog+machine&kind=Note&label=12&sort=last_seen`. Pasting it in
//! the search box, or clicking it in a card, runs the same search. Links to results are the board and item links
//! rich text already uses (`fc://board/<id>`, `fc://item/<board>/<item>`).
//!
//! Keys: `q`, `kind` (repeated), `label` (repeated), `changed_by` (`user`, `agent:<client>`,
//! `member:<person>` or `member_agent:<person>:<client>` in a live room), `assigned_to`,
//! `after` and `before` (ms since the Unix epoch), `project`, `board`, `described` (`yes` or `no`), `sort`.
//! Unknown keys are ignored, so older builds still read newer links.

use super::args::{PersonFilter, SearchArgs, SearchSort};
use crate::author::Author;
use crate::ids::{LabelId, PersonId};
use crate::model::Id;
use crate::workspace::BoardId;

pub const SEARCH_LINK_PREFIX: &str = "fc://search";

/// The link of a search (without its limit).
pub fn to_link(args: &SearchArgs) -> String {
    let mut pairs: Vec<(&str, String)> = Vec::new();
    if !args.query.trim().is_empty() {
        pairs.push(("q", args.query.trim().to_owned()));
    }
    pairs.extend(args.kinds.iter().map(|kind| ("kind", kind.clone())));
    pairs.extend(args.labels.iter().map(|label| ("label", label.0.to_string())));
    match &args.person {
        Some(PersonFilter::ChangedBy { author: Author::User }) => pairs.push(("changed_by", "user".into())),
        Some(PersonFilter::ChangedBy { author: Author::Agent { client } }) => {
            pairs.push(("changed_by", format!("agent:{client}")));
        }
        Some(PersonFilter::ChangedBy { author: Author::Member { person } }) => {
            pairs.push(("changed_by", format!("member:{person}")));
        }
        Some(PersonFilter::ChangedBy { author: Author::MemberAgent { client, person } }) => {
            pairs.push(("changed_by", format!("member_agent:{person}:{client}")));
        }
        Some(PersonFilter::AssignedTo { person }) => pairs.push(("assigned_to", person.0.to_string())),
        None => {}
    }
    push_number(&mut pairs, "after", args.changed_after_ms);
    push_number(&mut pairs, "before", args.changed_before_ms);
    push_number(&mut pairs, "project", args.project);
    push_number(&mut pairs, "board", args.board);
    if let Some(is_described) = args.is_described {
        pairs.push(("described", if is_described { "yes" } else { "no" }.into()));
    }
    if args.sort != SearchSort::Relevance {
        pairs.push(("sort", sort_name(args.sort).into()));
    }
    let query: Vec<String> = pairs.iter().map(|(key, value)| format!("{key}={}", encode(value))).collect();
    if query.is_empty() {
        return SEARCH_LINK_PREFIX.to_owned();
    }
    format!("{SEARCH_LINK_PREFIX}?{}", query.join("&"))
}

/// The search a link describes, or `None` when the text isn't a search link.
pub fn from_link(link: &str) -> Option<SearchArgs> {
    let rest = link.trim().strip_prefix(SEARCH_LINK_PREFIX)?;
    let query = match rest {
        "" | "/" => "",
        _ => rest.strip_prefix('?').or_else(|| rest.strip_prefix("/?"))?,
    };
    let mut args = SearchArgs::default();
    for pair in query.split('&').filter(|pair| !pair.is_empty()) {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        read_pair(&mut args, key, &decode(value));
    }
    Some(args)
}

/// The link that opens one result: its board, or its item on the board.
pub fn target_link(board: BoardId, item: Option<Id>) -> String {
    match item {
        Some(item) => format!("fc://item/{board}/{item}"),
        None => format!("fc://board/{board}"),
    }
}

fn push_number(pairs: &mut Vec<(&str, String)>, key: &'static str, value: Option<u64>) {
    if let Some(value) = value {
        pairs.push((key, value.to_string()));
    }
}

fn read_pair(args: &mut SearchArgs, key: &str, value: &str) {
    let number = value.parse::<u64>().ok();
    match key {
        "q" => args.query = value.to_owned(),
        "kind" if !value.is_empty() => args.kinds.push(value.to_owned()),
        "label" => args.labels.extend(number.map(LabelId)),
        "changed_by" => args.person = changed_by(value),
        "assigned_to" => args.person = number.map(|id| PersonFilter::AssignedTo { person: PersonId(id) }),
        "after" => args.changed_after_ms = number,
        "before" => args.changed_before_ms = number,
        "project" => args.project = number,
        "board" => args.board = number,
        "described" => args.is_described = yes_or_no(value),
        "sort" => args.sort = SearchSort::ALL.into_iter().find(|sort| sort_name(*sort) == value).unwrap_or_default(),
        _ => {}
    }
}

fn changed_by(value: &str) -> Option<PersonFilter> {
    let author = if value == "user" {
        Author::User
    } else if let Some(client) = value.strip_prefix("agent:") {
        Author::Agent { client: client.to_owned() }
    } else if let Some(person) = value.strip_prefix("member:") {
        Author::Member { person: PersonId(person.parse().ok()?) }
    } else {
        member_agent(value.strip_prefix("member_agent:")?)?
    };
    Some(PersonFilter::ChangedBy { author })
}

/// `<person>:<client>` of a `member_agent:` filter.
fn member_agent(rest: &str) -> Option<Author> {
    let (person, client) = rest.split_once(':')?;
    Some(Author::MemberAgent { client: client.to_owned(), person: PersonId(person.parse().ok()?) })
}

fn yes_or_no(value: &str) -> Option<bool> {
    match value {
        "yes" => Some(true),
        "no" => Some(false),
        _ => None,
    }
}

fn sort_name(sort: SearchSort) -> &'static str {
    match sort {
        SearchSort::Relevance => "relevance",
        SearchSort::LastSeen => "last_seen",
        SearchSort::LastChanged => "last_changed",
    }
}

/// Percent-encodes everything but letters, digits and `-_.~`; a space becomes `+`.
fn encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(char::from(byte)),
            b' ' => out.push('+'),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// Reads `%XX` escapes and `+` as a space. A broken escape stays as written; invalid UTF-8 is replaced.
fn decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let escaped = bytes.get(index + 1..index + 3).and_then(|hex| std::str::from_utf8(hex).ok());
        match (bytes[index], escaped.and_then(|hex| u8::from_str_radix(hex, 16).ok())) {
            (b'%', Some(byte)) => {
                out.push(byte);
                index += 3;
            }
            (b'+', _) => {
                out.push(b' ');
                index += 1;
            }
            (other, _) => {
                out.push(other);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_search_round_trips_through_its_link() {
        let args = SearchArgs {
            query: "café & fog".into(),
            kinds: vec!["Note".into(), "To-do".into()],
            labels: vec![LabelId(12)],
            person: Some(PersonFilter::ChangedBy { author: Author::Agent { client: "kiro".into() } }),
            changed_after_ms: Some(5),
            project: Some(1),
            is_described: Some(false),
            sort: SearchSort::LastSeen,
            ..Default::default()
        };
        let link = to_link(&args);
        assert!(link.starts_with("fc://search?q=caf%C3%A9+%26+fog&kind=Note"), "{link}");
        assert_eq!(from_link(&link), Some(args));
    }

    #[test]
    fn only_search_links_are_read_and_unknown_keys_are_ignored() {
        assert_eq!(from_link("fc://board/3"), None);
        assert_eq!(from_link("https://example.com/?q=x"), None);
        let args = from_link("fc://search?q=moon&zoom=3&label=x").unwrap();
        assert_eq!(args, SearchArgs::words("moon"));
        assert_eq!(from_link("fc://search"), Some(SearchArgs::default()));
        assert_eq!(decode("100%"), "100%");
    }

    #[test]
    fn a_result_link_is_the_board_or_item_link() {
        assert_eq!(target_link(3, None), "fc://board/3");
        assert_eq!(target_link(3, Some(45)), "fc://item/3/45");
    }
}

//! Completions while typing rich text: `@` mentions (DR6.7), `/` commands (DR6.6) and `:` emoji search (DR6.9).
//!
//! Pure functions on (text, caret) so the rules are tested without a UI. The editor asks [`trigger_at`] after each
//! frame; when it returns a trigger, the editor shows a popup of choices filtered by the trigger's query and, when
//! one is picked, replaces the trigger with [`replace_trigger`].
//!
//! What a trigger needs before it opens:
//! - `@` at the start of a line's text, after whitespace or `(`, then handle characters (no space). `@{` allows
//!   spaces until the closing `}` (a full name).
//! - `/` as the first character of a plain line (no list, quote or heading marker), then letters, digits or spaces (up to [`MAX_SLASH_QUERY`]).
//! - `:` after whitespace or at the start, then at least [`MIN_EMOJI_QUERY`] letters, digits, `_` or `-`.

use super::edit::{Edited, Selection};
use super::lines::{LineKind, lines};
use super::tree::TextSize;
use super::edit::line_at;
use crate::workspace::BoardId;
use crate::model::Id;

/// Longest `/` query that keeps the popup open; past it the user is writing a sentence.
pub const MAX_SLASH_QUERY: usize = 24;
/// Letters after `:` before emoji suggestions show, so `a:b` and times like `10:30` never open it.
pub const MIN_EMOJI_QUERY: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TriggerKind {
    Mention,
    Slash,
    Emoji,
}

/// An open completion: its kind, where its trigger character is, and what was typed after it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trigger {
    pub kind: TriggerKind,
    /// Byte offset of the trigger character (`@`, `/` or `:`).
    pub start: usize,
    /// The text typed after the trigger, up to the caret (without the `{` of `@{`).
    pub query: String,
}

/// The completion the caret is in, if any.
pub fn trigger_at(text: &str, caret: usize) -> Option<Trigger> {
    if caret > text.len() || !text.is_char_boundary(caret) {
        return None;
    }
    let infos = lines(text);
    let line = &infos[line_at(&infos, caret)];
    if matches!(line.kind, LineKind::CodeLine | LineKind::CodeFence { .. }) || caret < line.content.start {
        return None;
    }
    let before = &text[line.content.start..caret];
    let is_plain_line = line.kind == LineKind::Paragraph(TextSize::Body);
    let slash = if is_plain_line { slash_trigger(before, line.content.start) } else { None };
    slash
        .or_else(|| mention_trigger(before, line.content.start))
        .or_else(|| emoji_trigger(before, line.content.start))
}

fn slash_trigger(before: &str, line_start: usize) -> Option<Trigger> {
    let query = before.strip_prefix('/')?;
    let is_query = query.chars().all(|c| c.is_alphanumeric() || c == ' ');
    if !is_query || query.len() > MAX_SLASH_QUERY || query.starts_with(' ') {
        return None;
    }
    Some(Trigger { kind: TriggerKind::Slash, start: line_start, query: query.to_owned() })
}

fn mention_trigger(before: &str, line_start: usize) -> Option<Trigger> {
    let at = before.rfind('@')?;
    if !can_start_word(&before[..at]) {
        return None;
    }
    let after = &before[at + 1..];
    let query = match after.strip_prefix('{') {
        Some(name) if !name.contains('}') => name,
        Some(_) => return None,
        None if after.chars().all(is_handle_char) => after,
        None => return None,
    };
    Some(Trigger { kind: TriggerKind::Mention, start: line_start + at, query: query.to_owned() })
}

fn emoji_trigger(before: &str, line_start: usize) -> Option<Trigger> {
    let colon = before.rfind(':')?;
    let query = &before[colon + 1..];
    let is_query = query.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-');
    if !is_query || query.chars().count() < MIN_EMOJI_QUERY || !can_start_word(&before[..colon]) {
        return None;
    }
    Some(Trigger { kind: TriggerKind::Emoji, start: line_start + colon, query: query.to_owned() })
}

/// After nothing, whitespace or `(`: where the inline parser lets a mention start.
fn can_start_word(before: &str) -> bool {
    before.chars().next_back().is_none_or(|c| c.is_whitespace() || c == '(')
}

fn is_handle_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '.')
}

/// Replaces the trigger and its query (up to `caret`) with `insert`. The caret goes to `insert`'s `caret` offset
/// inside it (its end for most choices).
pub fn replace_trigger(text: &str, trigger: &Trigger, caret: usize, insert: &Snippet) -> Edited {
    let end = caret.clamp(trigger.start, text.len());
    let mut edited = String::with_capacity(text.len() + insert.text.len());
    edited.push_str(&text[..trigger.start]);
    edited.push_str(&insert.text);
    edited.push_str(&text[end..]);
    let caret = trigger.start + insert.caret.min(insert.text.len());
    Edited { text: edited, selection: Selection::caret(caret) }
}

/// Text to insert and where the caret goes inside it (byte offset).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snippet {
    pub text: String,
    pub caret: usize,
}

impl Snippet {
    /// Text with the caret after it.
    pub fn new(text: impl Into<String>) -> Self {
        let text = text.into();
        let caret = text.len();
        Snippet { text, caret }
    }
}

/// A mention of `name` in the source: `@name` when the name is a handle, else `@{Full Name}`. Ends with a space.
pub fn mention_source(name: &str) -> String {
    let trimmed = name.trim();
    let is_handle = !trimmed.is_empty()
        && trimmed.chars().all(is_handle_char)
        && !trimmed.ends_with(['.', '-'])
        && trimmed.chars().next().is_some_and(char::is_alphanumeric);
    if is_handle { format!("@{trimmed} ") } else { format!("@{{{}}} ", trimmed.replace('}', "")) }
}

/// A link to a board in the source (DR6.8): `[Name](fc://board/<id>)`.
pub fn board_link_source(name: &str, board: BoardId) -> String {
    format!("[{}](fc://board/{board})", link_text(name))
}

/// A link to an item in the source (DR6.8): `[Name](fc://item/<board>/<item>)`.
pub fn item_link_source(name: &str, board: BoardId, item: Id) -> String {
    format!("[{}](fc://item/{board}/{item})", link_text(name))
}

/// A link's text with the characters that would end it early escaped.
fn link_text(name: &str) -> String {
    let trimmed = name.trim();
    let text = if trimmed.is_empty() { "Untitled" } else { trimmed };
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '[' | ']' | '\\' | '*' | '`' | '~' | '=' | '+' | '{' | '}' | '@' | '#' | '|') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// What a `/` command does once picked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlashAction {
    /// Replaces `/query` with `text` and puts the caret `caret` bytes into it.
    Insert { text: &'static str, caret: usize },
    /// Opens the mention list (`@`).
    Mention,
    /// Opens the emoji picker.
    Emoji,
    /// Opens the list of boards to link to.
    LinkBoard,
    /// Opens the list of items on the board to link to.
    LinkItem,
    /// Inserts today's date.
    Date,
    /// Opens the list of video cards to show in the text (documents, DR5.3.3).
    Video,
    /// Opens the list of picture cards (images and GIFs) to show in the text (documents, DR6.6).
    Image,
}

/// One entry of the `/` menu (DR6.6).
#[derive(Clone, Copy, Debug)]
pub struct SlashCommand {
    pub name: &'static str,
    /// More words the search matches.
    pub keywords: &'static str,
    pub action: SlashAction,
    /// Only offered in documents (toggles and tables, DR6.2).
    pub is_document_only: bool,
}

const fn slash(name: &'static str, keywords: &'static str, action: SlashAction) -> SlashCommand {
    SlashCommand { name, keywords, action, is_document_only: false }
}

const fn document_slash(name: &'static str, keywords: &'static str, action: SlashAction) -> SlashCommand {
    SlashCommand { name, keywords, action, is_document_only: true }
}

/// An insertion with the caret after it.
const fn insert(text: &'static str) -> SlashAction {
    SlashAction::Insert { text, caret: text.len() }
}

/// An insertion with the caret `caret` bytes into it.
const fn insert_at(text: &'static str, caret: usize) -> SlashAction {
    SlashAction::Insert { text, caret }
}

// A note can't hold a picture inline, so "Image" is offered in documents only, like "Video" (DR5.3.3).
/// The `/` menu, in the order it shows.
pub const SLASH_COMMANDS: [SlashCommand; 24] = [
    slash("Large heading", "h1 title", insert("# ")),
    slash("Heading", "h2 subtitle", insert("## ")),
    slash("Heading 3", "h3", insert("### ")),
    slash("Body text", "paragraph plain normal", insert("")),
    slash("Small text", "caption subtext", insert("-# ")),
    slash("Bulleted list", "bullet unordered ul", insert("- ")),
    slash("Numbered list", "ordered ol", insert("1. ")),
    slash("Checklist", "todo task checkbox", insert("- [ ] ")),
    slash("Quote", "blockquote", insert("> ")),
    slash("Code block", "pre snippet", insert_at("```\n\n```", 4)),
    slash("Callout", "info note", insert("! ")),
    slash("Warning callout", "caution", insert("!warning ")),
    slash("Success callout", "done ok", insert("!success ")),
    slash("Error callout", "danger", insert("!error ")),
    slash("Divider", "rule line separator hr", insert("---\n")),
    document_slash("Toggle", "fold collapse details", insert_at(":::+ \n\n:::", 5)),
    document_slash("Table", "grid", insert_at("| | |\n| --- | --- |\n| | |", 2)),
    document_slash("Image", "picture photo gif illustration", SlashAction::Image),
    document_slash("Video", "movie clip film embed", SlashAction::Video),
    slash("Emoji", "smiley", SlashAction::Emoji),
    slash("Mention a person", "@ people user", SlashAction::Mention),
    slash("Link to a board", "page internal", SlashAction::LinkBoard),
    slash("Link to an item", "card internal", SlashAction::LinkItem),
    slash("Date", "today time", SlashAction::Date),
];

impl SlashCommand {
    /// The text an `Insert` command puts in place of `/query`, or `None` for commands that open something.
    pub fn snippet(&self) -> Option<Snippet> {
        match self.action {
            SlashAction::Insert { text, caret } => Some(Snippet { text: text.to_owned(), caret }),
            SlashAction::Mention => Some(Snippet::new("@")),
            SlashAction::Emoji
            | SlashAction::LinkBoard
            | SlashAction::LinkItem
            | SlashAction::Date
            | SlashAction::Image
            | SlashAction::Video => None,
        }
    }
}

/// The `/` commands that match `query`, best first: names that start with it, then any word match.
pub fn slash_matches(query: &str, is_document: bool) -> Vec<&'static SlashCommand> {
    let offered = SLASH_COMMANDS.iter().filter(|command| is_document || !command.is_document_only);
    let mut found: Vec<(usize, &SlashCommand)> = offered
        .filter_map(|command| match_rank(query, command.name, command.keywords).map(|rank| (rank, command)))
        .collect();
    found.sort_by_key(|(rank, _)| *rank);
    found.into_iter().map(|(_, command)| command).collect()
}

/// How well `query` matches a choice: 0 when `name` starts with it, 1 when a word of the name or the keywords does,
/// 2 when it is anywhere in them, `None` when it isn't there. Case-insensitive.
pub fn match_rank(query: &str, name: &str, keywords: &str) -> Option<usize> {
    let query = query.trim().to_lowercase();
    let name = name.to_lowercase();
    if query.is_empty() || name.starts_with(&query) {
        return Some(0);
    }
    let keywords = keywords.to_lowercase();
    let mut words = name.split_whitespace().chain(keywords.split_whitespace());
    if words.any(|word| word.starts_with(&query)) {
        return Some(1);
    }
    if name.contains(&query) || keywords.contains(&query) {
        return Some(2);
    }
    None
}

/// `YYYY-MM-DD` for a time in seconds since the Unix epoch (UTC).
pub fn date_text(unix_secs: u64) -> String {
    let (year, month, day) = civil_date(unix_secs / 86_400);
    format!("{year:04}-{month:02}-{day:02}")
}

/// Year, month and day of a day count since 1970-01-01 (Howard Hinnant's `civil_from_days`).
fn civil_date(days: u64) -> (i64, u32, u32) {
    let shifted = i64::try_from(days).unwrap_or(i64::MAX / 2) + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = u32::try_from(day_of_year - (153 * month_index + 2) / 5 + 1).unwrap_or(1);
    let month = u32::try_from(if month_index < 10 { month_index + 3 } else { month_index - 9 }).unwrap_or(1);
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::richtext::inline::{RunRole, runs};
    use crate::richtext::lines::lines;

    fn trigger(text: &str) -> Option<Trigger> {
        trigger_at(text, text.len())
    }

    #[test]
    fn at_after_a_space_opens_mentions_with_what_was_typed() {
        let found = trigger("hi @an").unwrap();
        assert_eq!((found.kind, found.start, found.query.as_str()), (TriggerKind::Mention, 3, "an"));
        assert_eq!(trigger("@").unwrap().query, "");
        assert_eq!(trigger("ask @{Ana Ma").unwrap().query, "Ana Ma", "braces allow a full name");
    }

    #[test]
    fn at_inside_a_word_or_after_a_space_in_the_handle_opens_nothing() {
        assert_eq!(trigger("mail me@home"), None);
        assert_eq!(trigger("@ana and"), None);
        assert_eq!(trigger("@{Ana}"), None, "a closed full name is done");
    }

    #[test]
    fn slash_opens_only_at_the_start_of_a_line() {
        let found = trigger("first\n/head").unwrap();
        assert_eq!((found.kind, found.start, found.query.as_str()), (TriggerKind::Slash, 6, "head"));
        assert_eq!(trigger("  /bul").map(|found| found.start), Some(2), "an indented plain line counts");
        assert_eq!(trigger("- /bul"), None, "a list item already has its block style");
        assert_eq!(trigger("and/or"), None);
        assert_eq!(trigger("/ a"), None, "a space right after the slash is prose");
        assert_eq!(trigger(&format!("/{}", "a".repeat(MAX_SLASH_QUERY + 1))), None);
    }

    #[test]
    fn colon_needs_two_characters_and_a_word_start_for_emoji() {
        let found = trigger("so :sm").unwrap();
        assert_eq!((found.kind, found.start, found.query.as_str()), (TriggerKind::Emoji, 3, "sm"));
        assert_eq!(trigger("so :s"), None);
        assert_eq!(trigger("at 10:30"), None);
    }

    #[test]
    fn nothing_opens_inside_code() {
        assert_eq!(trigger("```\n@an"), None);
    }

    #[test]
    fn replacing_a_trigger_puts_the_caret_after_the_choice() {
        let text = "hi @an!";
        let found = trigger_at(text, 6).unwrap();
        let edited = replace_trigger(text, &found, 6, &Snippet::new(mention_source("Ana")));
        assert_eq!(edited.text, "hi @Ana !");
        assert_eq!(edited.selection, Selection::caret(8));
    }

    #[test]
    fn a_code_block_from_the_slash_menu_puts_the_caret_inside() {
        let found = trigger("/code").unwrap();
        let code = slash_matches("code", false)[0];
        let edited = replace_trigger("/code", &found, 5, &code.snippet().unwrap());
        assert_eq!(edited.text, "```\n\n```");
        assert_eq!(edited.selection, Selection::caret(4));
    }

    #[test]
    fn mentions_of_names_with_spaces_use_braces_and_parse_as_mentions() {
        assert_eq!(mention_source("ana"), "@ana ");
        assert_eq!(mention_source("Ana María"), "@{Ana María} ");
        for name in ["ana", "Ana María", "Me.", "x}y"] {
            let source = mention_source(name);
            let infos = lines(&source);
            let found = runs(&source, infos[0].content.clone());
            assert!(found.iter().any(|run| matches!(run.role, RunRole::Mention { .. })), "{source:?}");
        }
    }

    #[test]
    fn internal_link_sources_read_back_as_their_targets() {
        use crate::richtext::{LinkTarget, SpanContent, parse};
        let source = format!("{} {}", board_link_source("Cellar [old]", 12), item_link_source("Bat", 12, 345));
        let text = parse(&source);
        let spans = text.blocks[0].content().unwrap();
        let targets: Vec<_> = spans.iter().filter_map(|span| span.style.link.clone()).collect();
        assert_eq!(targets, vec![LinkTarget::Board { board: 12 }, LinkTarget::Item { board: 12, item: 345 }]);
        assert_eq!(spans[0].content, SpanContent::Text("Cellar [old]".into()));
    }

    #[test]
    fn slash_search_ranks_name_starts_first_and_hides_document_blocks_in_notes() {
        assert_eq!(slash_matches("he", false)[0].name, "Heading");
        assert_eq!(slash_matches("todo", false)[0].name, "Checklist", "keywords match too");
        assert!(slash_matches("table", false).is_empty());
        assert_eq!(slash_matches("table", true)[0].name, "Table");
        assert!(slash_matches("video", false).is_empty());
        assert_eq!(slash_matches("video", true)[0].name, "Video");
        assert!(slash_matches("image", false).is_empty(), "a note can't hold a picture inline");
        assert_eq!(slash_matches("image", true)[0].name, "Image");
        assert_eq!(slash_matches("photo", true)[0].name, "Image", "keywords match too");
        assert_eq!(slash_matches("", false).len(), SLASH_COMMANDS.len() - 4);
    }

    #[test]
    fn every_insert_command_makes_the_block_it_names() {
        use crate::richtext::{BlockKind, parse};
        for command in SLASH_COMMANDS {
            let SlashAction::Insert { .. } = command.action else { continue };
            let snippet = command.snippet().unwrap();
            let source = format!("{}word", &snippet.text[..snippet.caret]) + &snippet.text[snippet.caret..];
            let text = parse(&source);
            let kind = &text.blocks[0].kind;
            let is_expected = match command.name {
                "Large heading" | "Heading" | "Heading 3" => matches!(kind, BlockKind::Heading { .. }),
                "Body text" | "Small text" => matches!(kind, BlockKind::Paragraph { .. }),
                "Bulleted list" => matches!(kind, BlockKind::Bullet { .. }),
                "Numbered list" => matches!(kind, BlockKind::Numbered { .. }),
                "Checklist" => matches!(kind, BlockKind::Check { .. }),
                "Quote" => matches!(kind, BlockKind::Quote { .. }),
                "Code block" => matches!(kind, BlockKind::Code { .. }),
                "Callout" | "Warning callout" | "Success callout" | "Error callout" => {
                    matches!(kind, BlockKind::Callout { .. })
                }
                "Divider" => matches!(kind, BlockKind::Divider),
                "Toggle" => matches!(kind, BlockKind::Toggle { .. }),
                "Table" => matches!(kind, BlockKind::Table(_)),
                other => panic!("no expectation for {other}"),
            };
            assert!(is_expected, "{}: {source:?} gave {kind:?}", command.name);
        }
    }

    #[test]
    fn dates_are_iso_days_in_utc() {
        assert_eq!(date_text(0), "1970-01-01");
        assert_eq!(date_text(951_782_400), "2000-02-29");
        assert_eq!(date_text(1_795_305_600), "2026-11-22");
    }
}

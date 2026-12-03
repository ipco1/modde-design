//! Edits to an item's rich text by its structure (DR6.2): ticking a checklist box and opening or closing a toggle,
//! as a click on the card does. Wrapped by `Command::RichText` and serialized as
//! `{"type": "rich_text", "op": "check_toggle", ...}`; the MCP tool of an op is `rich_text_<op>`.
//!
//! Any other change to the text is a new Markdown source, sent with the kind's own update (`item_update`'s `text`
//! for notes and headings, `page_update`'s `content` for pages).
//!
//! To add an edit: a variant here, its arm in [`apply`], [`RichTextCommand::board`] and [`RichTextCommand::item`],
//! and its tool in `fc-mcp/src/tools/rich_text.rs`.

use super::edit;
use super::lines::LineKind;
use super::tree::{HeadingLevel, TextSize};
use crate::command::{CommandError, Outcome};
use crate::model::{Document, Id, ItemKind};
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum RichTextCommand {
    CheckToggle(RichTextCheckToggle),
    FoldToggle(RichTextFoldToggle),
}

/// Ticks or unticks one checklist item (`- [ ] `) in a note, heading or page, like clicking its box on the card.
/// `line` counts the Markdown source's lines from 0 (`rich_text_read` lists them).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RichTextCheckToggle {
    pub board: BoardId,
    pub item: Id,
    /// Source line of the checklist item, from 0.
    pub line: usize,
}

/// Opens or closes one toggle block (`::: Summary`) in a note, heading or page, like clicking its arrow.
/// `line` counts the Markdown source's lines from 0 and points at the toggle's first line.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RichTextFoldToggle {
    pub board: BoardId,
    pub item: Id,
    /// Source line of the toggle's summary, from 0.
    pub line: usize,
}

impl RichTextCommand {
    pub fn board(&self) -> BoardId {
        match self {
            RichTextCommand::CheckToggle(toggle) => toggle.board,
            RichTextCommand::FoldToggle(toggle) => toggle.board,
        }
    }

    pub fn item(&self) -> Id {
        match self {
            RichTextCommand::CheckToggle(toggle) => toggle.item,
            RichTextCommand::FoldToggle(toggle) => toggle.item,
        }
    }
}

/// The rich text an item kind shows as its main text: a note's or heading's text, a page's content, a ticket
/// card's description.
pub fn rich_text(kind: &ItemKind) -> Option<&str> {
    match kind {
        ItemKind::Note { text } | ItemKind::Text { text, .. } => Some(text),
        ItemKind::Page(page) => Some(&page.content),
        ItemKind::Ticket(ticket) => Some(&ticket.description),
        _ => None,
    }
}

fn rich_text_mut(kind: &mut ItemKind) -> Option<&mut String> {
    match kind {
        ItemKind::Note { text } | ItemKind::Text { text, .. } => Some(text),
        ItemKind::Page(page) => Some(&mut page.content),
        ItemKind::Ticket(ticket) => Some(&mut ticket.description),
        _ => None,
    }
}

/// What an agent reads of an item's rich text (`rich_text_read`): the source, the words, and each source line with
/// what it is, so `rich_text_check_toggle` and `rich_text_fold_toggle` can name a line.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RichTextRead {
    /// The Markdown source, as stored.
    pub source: String,
    /// The text without markup (search, word counts).
    pub plain_text: String,
    pub word_count: usize,
    pub lines: Vec<RichTextLine>,
    /// The parsed document tree.
    pub tree: super::RichText,
}

/// One source line of a rich text.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RichTextLine {
    /// Source line index, from 0.
    pub line: usize,
    /// `paragraph`, `small`, `heading_1`..`heading_3`, `quote`, `callout`, `bullet`, `numbered`, `check`, `divider`,
    /// `code`, `code_fence`, `toggle`, `toggle_end`, `table_row`.
    pub kind: String,
    /// For `check` lines: ticked. For `toggle` lines: open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_on: Option<bool>,
    /// The line's source, markup included.
    pub source: String,
}

/// Reads an item's rich text, or `None` when the item has none.
pub fn read(kind: &ItemKind) -> Option<RichTextRead> {
    let source = rich_text(kind)?;
    let tree = super::parse(source);
    let lines = super::lines::lines(source)
        .into_iter()
        .enumerate()
        .map(|(index, line)| {
            let (kind, is_on) = line_kind_name(line.kind);
            RichTextLine { line: index, kind: kind.to_owned(), is_on, source: source[line.range].to_owned() }
        })
        .collect();
    Some(RichTextRead {
        source: source.to_owned(),
        plain_text: tree.plain_text(),
        word_count: tree.word_count(),
        lines,
        tree,
    })
}

fn line_kind_name(kind: LineKind) -> (&'static str, Option<bool>) {
    match kind {
        LineKind::Paragraph(TextSize::Body) => ("paragraph", None),
        LineKind::Paragraph(TextSize::Small) => ("small", None),
        LineKind::Heading(HeadingLevel::One) => ("heading_1", None),
        LineKind::Heading(HeadingLevel::Two) => ("heading_2", None),
        LineKind::Heading(HeadingLevel::Three) => ("heading_3", None),
        LineKind::Quote => ("quote", None),
        LineKind::Callout(_) => ("callout", None),
        LineKind::Bullet(_) => ("bullet", None),
        LineKind::Numbered(_) => ("numbered", None),
        LineKind::Check { is_checked, .. } => ("check", Some(is_checked)),
        LineKind::Divider => ("divider", None),
        LineKind::CodeFence { .. } => ("code_fence", None),
        LineKind::CodeLine => ("code", None),
        LineKind::ToggleStart { is_open } => ("toggle", Some(is_open)),
        LineKind::ToggleEnd => ("toggle_end", None),
        LineKind::TableHeader | LineKind::TableDelimiter | LineKind::TableRow => ("table_row", None),
        LineKind::Video => ("video", None),
    }
}

/// Applies a rich text edit to the item on `doc`. On error nothing changes.
pub fn apply(doc: &mut Document, cmd: &RichTextCommand) -> Result<Outcome, CommandError> {
    let item_id = cmd.item();
    let Some(item) = doc.item_mut(item_id) else {
        return Err(CommandError(format!("item {item_id} does not exist")));
    };
    let Some(text) = rich_text_mut(&mut item.kind) else {
        return Err(CommandError(format!("item {item_id} has no rich text")));
    };
    let edited = match cmd {
        RichTextCommand::CheckToggle(toggle) => edit::toggle_check(text, toggle.line)
            .ok_or_else(|| CommandError(format!("line {} of item {item_id} is not a checklist item", toggle.line))),
        RichTextCommand::FoldToggle(toggle) => edit::toggle_fold(text, toggle.line)
            .ok_or_else(|| CommandError(format!("line {} of item {item_id} is not a toggle", toggle.line))),
    }?;
    *text = edited;
    Ok(Outcome::default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::author::{Author, Stamp};
    use crate::command::{self, Command, ItemCreate};
    use crate::workspace::Workspace;
    use crate::{V2, v2};

    fn workspace_with(kind: ItemKind) -> (Workspace, BoardId, Id) {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Manor");
        let create = ItemCreate {
            board,
            kind,
            pos: Some(V2::ZERO),
            size: Some(v2(200.0, 100.0)),
            name: None,
            wall: None,
            index: None,
        };
        let stamp = Stamp { by: Author::User, at_ms: 0 };
        let outcome = command::apply(&mut workspace, &Command::ItemCreate(create), &stamp).unwrap();
        (workspace, board, outcome.items[0])
    }

    fn run(workspace: &mut Workspace, cmd: RichTextCommand) -> Result<Outcome, CommandError> {
        let stamp = Stamp { by: Author::User, at_ms: 1 };
        command::apply(workspace, &Command::RichText(cmd), &stamp)
    }

    fn text_of(workspace: &Workspace, board: BoardId, item: Id) -> String {
        let item = workspace.board(board).unwrap().doc.item(item).unwrap();
        rich_text(&item.kind).unwrap().to_owned()
    }

    #[test]
    fn check_toggle_ticks_and_unticks_the_box_on_that_line() {
        let (mut workspace, board, item) = workspace_with(ItemKind::Note { text: "Props\n- [ ] candles".into() });
        let toggle = RichTextCheckToggle { board, item, line: 1 };
        run(&mut workspace, RichTextCommand::CheckToggle(toggle.clone())).unwrap();
        assert_eq!(text_of(&workspace, board, item), "Props\n- [x] candles");
        run(&mut workspace, RichTextCommand::CheckToggle(toggle)).unwrap();
        assert_eq!(text_of(&workspace, board, item), "Props\n- [ ] candles");
    }

    #[test]
    fn fold_toggle_opens_and_closes_a_toggle() {
        let (mut workspace, board, item) = workspace_with(ItemKind::Note { text: "::: Secret\nboo\n:::".into() });
        let toggle = RichTextFoldToggle { board, item, line: 0 };
        run(&mut workspace, RichTextCommand::FoldToggle(toggle)).unwrap();
        assert_eq!(text_of(&workspace, board, item), ":::+ Secret\nboo\n:::");
    }

    #[test]
    fn a_line_that_is_not_a_checklist_item_is_refused_and_nothing_changes() {
        let (mut workspace, board, item) = workspace_with(ItemKind::Note { text: "Props\n- [ ] candles".into() });
        let error = run(&mut workspace, RichTextCommand::CheckToggle(RichTextCheckToggle { board, item, line: 0 }));
        assert!(error.unwrap_err().0.contains("not a checklist item"));
        let error = run(&mut workspace, RichTextCommand::CheckToggle(RichTextCheckToggle { board, item, line: 9 }));
        assert!(error.is_err());
        assert_eq!(text_of(&workspace, board, item), "Props\n- [ ] candles");
    }

    #[test]
    fn headings_and_pages_have_rich_text_and_shapes_do_not() {
        let heading = ItemKind::Text { text: "- [ ] title".into(), font_size: 32.0 };
        let (mut workspace, board, item) = workspace_with(heading);
        run(&mut workspace, RichTextCommand::CheckToggle(RichTextCheckToggle { board, item, line: 0 })).unwrap();
        assert_eq!(text_of(&workspace, board, item), "- [x] title");

        let (mut workspace, board, item) = workspace_with(ItemKind::Ellipse);
        let error = run(&mut workspace, RichTextCommand::CheckToggle(RichTextCheckToggle { board, item, line: 0 }));
        assert!(error.unwrap_err().0.contains("has no rich text"));
    }

    #[test]
    fn read_lists_each_line_with_its_kind_and_state() {
        let note = ItemKind::Note { text: "# Props\n- [x] **candles**\n::: More\nfog\n:::".into() };
        let read = read(&note).unwrap();
        let kinds: Vec<(&str, Option<bool>)> = read.lines.iter().map(|line| (line.kind.as_str(), line.is_on)).collect();
        assert_eq!(
            kinds,
            [("heading_1", None), ("check", Some(true)), ("toggle", Some(false)), ("paragraph", None), ("toggle_end", None)]
        );
        assert_eq!(read.plain_text, "Props\ncandles\nMore\nfog");
        assert_eq!(read.word_count, 4);
        assert!(super::read(&ItemKind::Ellipse).is_none());
    }

    #[test]
    fn the_hashtag_setting_is_a_project_update_and_starts_off() {
        let (mut workspace, project, _) = workspace_with(ItemKind::Ellipse);
        assert!(!workspace.project_info(project).uses_hashtags);
        let update = crate::project_info::ProjectUpdate { project, uses_hashtags: Some(true), ..Default::default() };
        let cmd = Command::Project(crate::project_info::ProjectCommand::Update(update));
        command::apply(&mut workspace, &cmd, &Stamp { by: Author::User, at_ms: 2 }).unwrap();
        assert!(workspace.project_info(project).uses_hashtags);
    }

    #[test]
    fn a_toggle_counts_as_an_edit_of_the_item() {
        let (mut workspace, board, item) = workspace_with(ItemKind::Note { text: "- [ ] a".into() });
        run(&mut workspace, RichTextCommand::CheckToggle(RichTextCheckToggle { board, item, line: 0 })).unwrap();
        let item = workspace.board(board).unwrap().doc.item(item).unwrap();
        assert_eq!(item.edited.as_ref().map(|stamp| stamp.at_ms), Some(1));
    }
}

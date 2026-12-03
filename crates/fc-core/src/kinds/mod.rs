//! Item kinds with their own data and edits (DR5), one file per kind.
//!
//! Each file holds the kind's struct (wrapped by a tuple variant of `ItemKind`, such as
//! `ItemKind::Todo(TodoList)`), its command enum (wrapped by `Command::Todo(TodoCommand)`), the
//! args structs of those commands (their doc comments are the MCP tool descriptions) and the
//! `apply` function that runs them. To add an edit to a kind, add a variant to its command enum,
//! a match arm in its `apply`, and a tool in `fc-mcp/src/tools/<kind>.rs`.
//!
//! The MCP tool of a kind command is `<type>_<op>`: `{"type": "todo", "op": "task_add"}` is
//! `todo_task_add`.

pub mod audio;
pub mod bookmark;
pub mod comment;
pub mod drawing;
pub mod file;
pub mod font;
pub mod frame;
pub mod frame_preview;
pub mod free_wall;
pub mod group;
pub mod guide;
pub mod icon;
pub mod image;
pub mod image_stack;
pub mod kanban;
pub mod map;
pub mod page;
pub mod polygon;
pub mod swatch;
pub mod table;
pub mod todo;
pub mod zone;

pub use audio::{Audio, AudioCommand, LoopRegion};
pub use bookmark::{Bookmark, BookmarkCommand, EmbedProvider, WebEmbed};
pub use comment::{Comment, CommentCommand, CommentThread};
pub use drawing::{Drawing, DrawingCommand, Stroke, StrokePoint, StrokeTool};
pub use file::{Attachment, FileCommand};
pub use font::{FontCommand, FontSample};
pub use frame::{Frame, FrameCommand};
pub use frame_preview::FramePreview;
pub use free_wall::{FreeWall, FreeWallCommand};
pub use group::{Group, GroupCommand};
pub use guide::{GuideCommand, GuideStep, StepBack, StepFront};
pub use icon::Icon;
pub use image::{Adjust, Crop, ImageCommand, ImageEdits, Ratio};
pub use image_stack::{ImageStack, ImageStackCommand, ImageStackCreate, ImageStackSplit, StackImage};
pub use kanban::{Kanban, KanbanColumn, KanbanCommand, Ticket};
pub use map::{GeoPoint, MapCommand, Place};
pub use page::{Page, PageCommand};
pub use polygon::{Polygon, PolygonCommand};
pub use swatch::{ColorFormat, Swatch, SwatchCommand, SwatchStyle};
pub use table::{
    CellAlign, CellMerge, CellStyle, ChoiceOption, ColumnKind, FilterRule, Region, SortOrder, Table, TableColumn,
    TableCommand, TableFilter, TableRow,
};
pub use todo::{Task, TodoCommand, TodoList};
pub use zone::{Zone, ZoneCommand};

use crate::author::Stamp;
use crate::command::CommandError;
use crate::model::{Document, Id, ItemKind};

/// Declares a kind's command enum: internally tagged by `op`, one args struct per variant, each
/// with `board` and `item` fields. Generates `board()` and `item()`.
macro_rules! kind_command {
    ($(#[$doc:meta])* $name:ident { $($variant:ident($args:ident)),+ $(,)? }) => {
        $(#[$doc])*
        #[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
        #[serde(tag = "op", rename_all = "snake_case")]
        pub enum $name {
            $($variant($args)),+
        }

        impl $name {
            /// The board the edited item is on.
            pub fn board(&self) -> crate::workspace::BoardId {
                match self {
                    $($name::$variant(args) => args.board),+
                }
            }

            /// The edited item.
            pub fn item(&self) -> crate::model::Id {
                match self {
                    $($name::$variant(args) => args.item),+
                }
            }
        }
    };
}
pub(crate) use kind_command;

/// Checks a new item's kind data and fills in what the creator doesn't choose: part ids, comment
/// authors and dates (from `stamp`), a bookmark's domain. Called by `item_create`.
pub(crate) fn prepare_new(kind: &mut ItemKind, stamp: &Stamp) -> Result<(), CommandError> {
    match kind {
        ItemKind::Page(_) | ItemKind::File(_) | ItemKind::Swatch(_) | ItemKind::Font(_) => Ok(()),
        ItemKind::Bookmark(bookmark) => bookmark.prepare_new(),
        ItemKind::Map(place) => place.prepare_new(),
        ItemKind::ImageStack(stack) => stack.check(),
        ItemKind::Todo(list) => list.prepare_new(),
        ItemKind::Table(table) => table.prepare_new(),
        ItemKind::Kanban(kanban) => kanban.prepare_new(),
        ItemKind::Ticket(ticket) => ticket.check(),
        ItemKind::Drawing(drawing) => drawing.check(),
        ItemKind::Comment(thread) => {
            thread.prepare_new(stamp);
            Ok(())
        }
        ItemKind::Audio(audio) => audio.check(),
        ItemKind::Frame(frame) if !frame.role.is_artboard() => error("create sections and slices with design_apply"),
        // The cover is chosen with `frame_update`, which keeps one per board; a new frame starts as a plain one.
        ItemKind::Frame(frame) => {
            frame.is_cover = false;
            Ok(())
        }
        ItemKind::GuideStep(_) => Ok(()),
        ItemKind::FreeWall(_) | ItemKind::Zone(_) => Ok(()),
        ItemKind::Polygon(polygon) => polygon.check(),
        ItemKind::Icon(icon) => icon.check(),
        ItemKind::Group(_) => error("group items with group_create"),
        ItemKind::Note { .. }
        | ItemKind::Scene { .. }
        | ItemKind::Text { .. }
        | ItemKind::Rect { .. }
        | ItemKind::Ellipse
        | ItemKind::Path { .. }
        | ItemKind::Media { .. }
        | ItemKind::Wall { .. }
        | ItemKind::BoardRef { .. }
        | ItemKind::BoardShortcut { .. }
        | ItemKind::FramePreview(_) => Ok(()),
    }
}

/// The asset ids a kind's data names (its file, cover, preview pictures). Exhaustive, so a new kind says what it
/// stores in `assets/`; `item_create` checks each one is an asset id and not a path.
pub(crate) fn asset_ids(kind: &ItemKind) -> Vec<&str> {
    match kind {
        ItemKind::Media { asset, .. } => vec![asset.as_str()],
        ItemKind::Page(page) => page.cover.iter().map(String::as_str).collect(),
        ItemKind::Bookmark(bookmark) => bookmark.image.iter().chain(&bookmark.favicon).map(String::as_str).collect(),
        ItemKind::Map(place) => place.view.iter().map(String::as_str).collect(),
        ItemKind::File(attachment) => attachment.asset.iter().map(String::as_str).collect(),
        ItemKind::ImageStack(stack) => stack.images.iter().map(|image| image.asset.as_str()).collect(),
        ItemKind::Audio(audio) => audio.asset.iter().chain(&audio.cover).map(String::as_str).collect(),
        ItemKind::GuideStep(step) => step.front.image.iter().map(String::as_str).collect(),
        ItemKind::Comment(thread) => {
            thread.messages.iter().flat_map(|message| message.attachments.iter().map(String::as_str)).collect()
        }
        ItemKind::Note { .. }
        | ItemKind::Scene { .. }
        | ItemKind::Text { .. }
        | ItemKind::Rect { .. }
        | ItemKind::Ellipse
        | ItemKind::Path { .. }
        | ItemKind::Wall { .. }
        | ItemKind::BoardRef { .. }
        | ItemKind::BoardShortcut { .. }
        | ItemKind::FramePreview(_)
        | ItemKind::Swatch(_)
        | ItemKind::Font(_)
        | ItemKind::Todo(_)
        | ItemKind::Table(_)
        | ItemKind::Kanban(_)
        | ItemKind::Ticket(_)
        | ItemKind::Drawing(_)
        | ItemKind::Frame(_)
        | ItemKind::FreeWall(_)
        | ItemKind::Zone(_) => Vec::new(),
        | ItemKind::Polygon(_)
        | ItemKind::Icon(_)
        | ItemKind::Group(_) => Vec::new(),
    }
}

/// The kind data of item `item`, for a kind command.
pub(crate) fn kind_mut(doc: &mut Document, item: Id) -> Result<&mut ItemKind, CommandError> {
    match doc.item_mut(item) {
        Some(found) => Ok(&mut found.kind),
        None => Err(CommandError(format!("item {item} does not exist on this board"))),
    }
}

/// The error for a kind command sent to an item of another kind.
pub(crate) fn wrong_kind(item: Id, expected: &str, found: &ItemKind) -> CommandError {
    CommandError(format!("item {item} is a {}, not a {expected}", found.label()))
}

pub(crate) fn error<T>(message: impl Into<String>) -> Result<T, CommandError> {
    Err(CommandError(message.into()))
}

/// Moves the element at `from` so it ends at `to` (clamped to the end).
pub(crate) fn move_to<T>(list: &mut Vec<T>, from: usize, to: usize) {
    let element = list.remove(from);
    let to = to.min(list.len());
    list.insert(to, element);
}

/// Whether `url` is an absolute `http` or `https` URL, the only kinds the app opens.
pub fn is_web_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    let rest = lower.strip_prefix("https://").or_else(|| lower.strip_prefix("http://"));
    rest.is_some_and(|rest| !rest.is_empty() && !rest.starts_with('/'))
}

/// `YYYY-MM-DD` with a plausible month and day.
pub(crate) fn is_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    let digits = |range: std::ops::Range<usize>| bytes[range.clone()].iter().all(u8::is_ascii_digit);
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' || !digits(0..4) || !digits(5..7) || !digits(8..10) {
        return false;
    }
    let month: u8 = text[5..7].parse().unwrap_or(0);
    let day: u8 = text[8..10].parse().unwrap_or(0);
    (1..=12).contains(&month) && (1..=31).contains(&day)
}

/// `HH:MM`, 24-hour clock.
pub(crate) fn is_time(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.len() != 5 || bytes[2] != b':' || !bytes[0..2].iter().chain(&bytes[3..5]).all(u8::is_ascii_digit) {
        return false;
    }
    let hour: u8 = text[0..2].parse().unwrap_or(99);
    let minute: u8 = text[3..5].parse().unwrap_or(99);
    hour < 24 && minute < 60
}

/// `YYYY-MM-DDTHH:MM`, local time.
pub(crate) fn is_date_time(text: &str) -> bool {
    text.is_ascii() && text.len() == 16 && text.as_bytes()[10] == b'T' && is_date(&text[..10]) && is_time(&text[11..])
}

/// Checks an optional date field of a command: `null` clears it, a value must be `YYYY-MM-DD`.
pub(crate) fn check_date(field: &str, value: &Option<Option<String>>) -> Result<(), CommandError> {
    check_format(field, value, is_date, "YYYY-MM-DD")
}

pub(crate) fn check_format(
    field: &str,
    value: &Option<Option<String>>,
    is_valid: fn(&str) -> bool,
    format: &str,
) -> Result<(), CommandError> {
    match value {
        Some(Some(text)) if !is_valid(text) => error(format!("`{field}` must be {format}, got `{text}`")),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_urls_are_http_or_https_with_a_host() {
        assert!(is_web_url("https://example.com/a"));
        assert!(is_web_url("HTTP://example.com"));
        assert!(!is_web_url("javascript:alert(1)"));
        assert!(!is_web_url("file:///etc/passwd"));
        assert!(!is_web_url("https://"));
        assert!(!is_web_url("https:///path"));
    }

    #[test]
    fn dates_and_times_are_iso_shaped() {
        assert!(is_date("2026-11-22"));
        assert!(!is_date("2026-13-01"));
        assert!(!is_date("22/11/2026"));
        assert!(is_time("23:59"));
        assert!(!is_time("24:00"));
        assert!(is_date_time("2026-11-22T09:30"));
        assert!(!is_date_time("2026-11-22 09:30"));
    }

    #[test]
    fn move_to_clamps_to_the_end() {
        let mut list = vec!['a', 'b', 'c'];
        move_to(&mut list, 0, 9);
        assert_eq!(list, ['b', 'c', 'a']);
        move_to(&mut list, 2, 0);
        assert_eq!(list, ['a', 'b', 'c']);
    }
}

//! What a board card says about the board it opens (DR2.2.2 content summary, DR2.2.3 icon), the board's stable
//! link (DR2.3.5), and [`BoardInfo`], the same facts as data for the `board_info` MCP tool.
//!
//! A link is `fc://board/<id>/<slug>`. The id is what counts: the slug (from the name) is only there so the link
//! reads well, and a link with an old slug or none still opens the board.

mod activation;
pub use activation::LinkOpen;
pub(crate) use activation::{parse_decimal_id, parse_target};

use crate::board_icon::{self, ShownIcon};
use crate::color::ColorRef;
use crate::model::{Document, Item, ItemKind};
use crate::query::{BoardView, Crumb};
use crate::workspace::{BoardId, BoardKind};
use crate::MediaKind;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Scheme and path in front of a board's id in its link.
pub const LINK_PREFIX: &str = "fc://board/";
/// Longest slug in a link (characters); longer names are cut at a word.
const MAX_SLUG_CHARS: usize = 48;

/// How many items of each sort a board holds, as the board card counts them. Walls, drawings and connector lines
/// aren't counted (they arrange or mark up the cards).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BoardSummary {
    /// Boards inside, and shortcuts to boards.
    pub boards: usize,
    /// Pages (long documents).
    pub docs: usize,
    /// Images, GIFs and image stacks.
    pub images: usize,
    pub videos: usize,
    /// Files and audio.
    pub files: usize,
    /// Every other card: notes, links, to-dos, tables, swatches...
    pub cards: usize,
}

/// Which count of [`BoardSummary`] an item goes to, or `None` when it isn't counted.
fn summary_bucket(item: &Item) -> Option<fn(&mut BoardSummary) -> &mut usize> {
    // A hidden card isn't there for the reader (the project's documents board is one).
    if item.is_hidden {
        return None;
    }
    let bucket: fn(&mut BoardSummary) -> &mut usize = match &item.kind {
        ItemKind::Wall { .. }
        | ItemKind::Drawing(_)
        | ItemKind::Path { .. }
        | ItemKind::Frame(_)
        | ItemKind::Group(_)
        | ItemKind::FreeWall(_)
        | ItemKind::Zone(_) => return None,
        ItemKind::BoardRef { .. } | ItemKind::BoardShortcut { .. } => |summary| &mut summary.boards,
        ItemKind::FramePreview(_) => |summary| &mut summary.images,
        ItemKind::Page(_) => |summary| &mut summary.docs,
        ItemKind::Media { media: MediaKind::Video, .. } => |summary| &mut summary.videos,
        ItemKind::Media { .. } | ItemKind::ImageStack(_) => |summary| &mut summary.images,
        ItemKind::File(_) | ItemKind::Audio(_) => |summary| &mut summary.files,
        ItemKind::Note { .. }
        | ItemKind::Scene { .. }
        | ItemKind::Text { .. }
        | ItemKind::Rect { .. }
        | ItemKind::Ellipse
        | ItemKind::Polygon(_)
        | ItemKind::Icon(_)
        | ItemKind::Bookmark(_)
        | ItemKind::Map(_)
        | ItemKind::Swatch(_)
        | ItemKind::Font(_)
        | ItemKind::Todo(_)
        | ItemKind::Table(_)
        | ItemKind::Kanban(_)
        | ItemKind::Ticket(_)
        | ItemKind::Comment(_)
        | ItemKind::GuideStep(_) => |summary| &mut summary.cards,
    };
    Some(bucket)
}

impl BoardSummary {
    pub fn of(items: &[Item]) -> BoardSummary {
        let mut summary = BoardSummary::default();
        for bucket in items.iter().filter_map(summary_bucket) {
            *bucket(&mut summary) += 1;
        }
        summary
    }

    pub fn of_doc(doc: &Document) -> BoardSummary {
        BoardSummary::of(&doc.items)
    }

    pub fn is_empty(&self) -> bool {
        *self == BoardSummary::default()
    }

    /// "1 board, 7 cards, 1 doc": the non-zero counts, boards first, or "Empty".
    pub fn text(&self) -> String {
        let parts: Vec<String> = [
            (self.boards, "board", "boards"),
            (self.cards, "card", "cards"),
            (self.docs, "doc", "docs"),
            (self.images, "image", "images"),
            (self.videos, "video", "videos"),
            (self.files, "file", "files"),
        ]
        .into_iter()
        .filter(|(count, _, _)| *count > 0)
        .map(|(count, one, many)| if count == 1 { format!("1 {one}") } else { format!("{count} {many}") })
        .collect();
        if parts.is_empty() { "Empty".to_owned() } else { parts.join(", ") }
    }
}

/// The board's stable link, such as `fc://board/12/act-ii-the-cellar`.
pub fn board_link(board: BoardId, name: &str) -> String {
    let slug = slug(name);
    if slug.is_empty() { format!("{LINK_PREFIX}{board}") } else { format!("{LINK_PREFIX}{board}/{slug}") }
}

/// The board id in a link made by [`board_link`], whatever its slug. `None` for anything else.
pub fn parse_board_link(link: &str) -> Option<BoardId> {
    let rest = link.trim().strip_prefix(LINK_PREFIX)?;
    let id = rest.split(['/', '?', '#']).next()?;
    id.parse().ok()
}

/// Lower-case ASCII letters and digits of the name, words joined by `-`, cut at a word near `MAX_SLUG_CHARS`.
fn slug(name: &str) -> String {
    let mut slug = String::new();
    for word in name.split(|c: char| !c.is_ascii_alphanumeric()).filter(|word| !word.is_empty()) {
        if slug.len() + word.len() + 1 > MAX_SLUG_CHARS && !slug.is_empty() {
            break;
        }
        if !slug.is_empty() {
            slug.push('-');
        }
        slug.extend(word.chars().take(MAX_SLUG_CHARS).map(|c| c.to_ascii_lowercase()));
    }
    slug
}

/// A board as its card and crumb show it: name, icon, colour, what it holds and its link (`board_info`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BoardInfo {
    pub id: BoardId,
    pub name: String,
    pub kind: BoardKind,
    /// The icon shown, with an automatic icon already picked from the name.
    pub icon: ShownIcon,
    /// The card's accent colour (`null` = neutral).
    pub color: Option<ColorRef>,
    /// What the board holds, by sort.
    pub summary: BoardSummary,
    /// The summary as the card writes it, such as "1 board, 7 cards, 1 doc".
    pub summary_text: String,
    /// Stable link that opens the board (`frankencanvas fc://board/<id>` from a shell).
    pub link: String,
    /// Project → … → this board.
    pub path: Vec<Crumb>,
}

impl BoardInfo {
    /// The info of the board `view` reads (works on a live read and on one from disk alike).
    pub fn of(view: &BoardView) -> BoardInfo {
        let summary = BoardSummary::of(&view.items);
        BoardInfo {
            id: view.id,
            name: view.name.clone(),
            kind: view.kind,
            icon: board_icon::resolve(&view.settings.icon, &view.name, view.kind),
            color: view.settings.color,
            summary,
            summary_text: summary.text(),
            link: board_link(view.id, &view.name),
            path: view.path.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Command, ItemCreate, apply};
    use crate::math::V2;
    use crate::workspace::Workspace;
    use crate::{Author, Stamp};

    fn note(board: BoardId) -> Command {
        let kind = ItemKind::Note { text: "a".into() };
        Command::ItemCreate(ItemCreate { board, kind, pos: None, size: None, name: None, wall: None, index: None })
    }

    #[test]
    fn the_summary_counts_by_sort_and_skips_walls() {
        let mut ws = Workspace::default();
        let project = ws.add_project("Manor");
        ws.add_child(project, "Cellar", BoardKind::Board, V2::ZERO).unwrap();
        let stamp = Stamp::new(Author::User, 1);
        for _ in 0..7 {
            apply(&mut ws, &note(project), &stamp).unwrap();
        }
        let wall = Command::ItemCreate(ItemCreate {
            board: project,
            kind: ItemKind::Wall { title: "Fog".into() },
            pos: None,
            size: None,
            name: None,
            wall: None,
            index: None,
        });
        apply(&mut ws, &wall, &stamp).unwrap();
        let summary = BoardSummary::of_doc(&ws.board(project).unwrap().doc);
        assert_eq!(summary, BoardSummary { boards: 1, cards: 7, ..Default::default() });
        assert_eq!(summary.text(), "1 board, 7 cards");
    }

    #[test]
    fn an_empty_board_says_empty() {
        assert_eq!(BoardSummary::default().text(), "Empty");
    }

    #[test]
    fn a_link_round_trips_whatever_its_slug() {
        let link = board_link(12, "Act II · The cellar!");
        assert_eq!(link, "fc://board/12/act-ii-the-cellar");
        assert_eq!(parse_board_link(&link), Some(12));
        assert_eq!(parse_board_link("fc://board/12/old-name"), Some(12));
        assert_eq!(parse_board_link("fc://board/12"), Some(12));
        assert_eq!(board_link(3, "¿¿"), "fc://board/3");
        assert_eq!(parse_board_link("https://example.com/12"), None);
        assert_eq!(parse_board_link("fc://board/abc"), None);
    }

    #[test]
    fn a_long_name_gives_a_short_slug_cut_at_a_word() {
        let link = board_link(1, &"spooky ".repeat(20));
        let slug = link.trim_start_matches("fc://board/1/");
        assert!(slug.len() <= MAX_SLUG_CHARS && !slug.ends_with('-'), "{slug}");
    }
}

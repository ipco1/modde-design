//! The browser's data for its two lists, kept apart from the drawing so the rules can be tested: the pages' frame
//! and composition counts (MO3.1.1) and the frames list's rows and sort order (MO3.2.1).
//!
//! Both are rebuilt when the board changes or a second passes, not every frame: a board with a hundred frames would
//! otherwise be walked and sorted sixty times a second for a list that sits still.

use fc_core::{BoardId, BoardKind, Document, Id, Workspace, design_pages};

/// How long a page's counts live before they are read again, for the pages that aren't the open board and so
/// change without bumping the open board's revision (an agent working on another page).
pub const COUNTS_MAX_AGE_SECONDS: f64 = 1.0;

/// How the frames column shows the open page's frames (MO3.2.1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FramesView {
    /// Thumbnails with a caption, as in DaVinci's Media Pool.
    #[default]
    Thumbnails,
    /// One row per frame with its duration, fps and change date, sortable.
    List,
}

/// What the list is ordered by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FramesSort {
    /// The frames' order in the design space (the thumbnails' order).
    #[default]
    LayerOrder,
    Name,
    Duration,
    Fps,
    Changed,
}

/// One frame of the open page as the list shows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FrameRow {
    pub frame: Id,
    pub name: String,
    /// The default composition's length and frame rate; `None` for a frame nobody animated.
    pub composition: Option<(f32, f32)>,
    /// When the frame last changed, in milliseconds since 1970.
    pub changed_at_ms: Option<u64>,
    /// What the three columns read, made when the rows are read so drawing them costs no text per frame.
    pub labels: RowLabels,
}

/// The texts of a row: the duration, fps and change date ("2.0 s", "60", "3 d ago"; a dash for a missing one) and
/// the line under its name ("2.0 s · 60 fps", "Not animated").
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RowLabels {
    pub duration: String,
    pub fps: String,
    pub changed: String,
    pub meta: String,
}

/// One page of a design file as the pages column shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct PageRow {
    /// The board that holds the page's frames.
    pub board: BoardId,
    /// The page's name ("Page 1"), not the design file's.
    pub name: String,
    /// The design file the page belongs to (its first board) and the file's name.
    pub file: BoardId,
    pub file_name: String,
    pub frames: usize,
    /// How many of those frames are compositions.
    pub compositions: usize,
}

/// The rows of `frames`, in the order given, with their column texts as of `now_ms` (the change date reads "3 d ago").
pub fn frame_rows(doc: &Document, frames: &[Id], now_ms: u64) -> Vec<FrameRow> {
    let row = |frame: &Id| {
        let item = doc.item(*frame)?;
        let composition =
            doc.timeline.composition(*frame).map(|composition| (composition.duration_ms, composition.fps));
        let changed = item.edited.as_ref().or(item.created.as_ref());
        let changed_at_ms = changed.map(|stamp| stamp.at_ms);
        let labels = RowLabels {
            duration: composition
                .map_or_else(String::new, |(duration_ms, _)| format!("{:.1} s", duration_ms / 1_000.0)),
            fps: composition.map_or_else(|| "—".to_owned(), |(_, fps)| format!("{fps:.0}")),
            meta: composition.map_or_else(
                || "Not animated".to_owned(),
                |(duration_ms, fps)| format!("{:.1} s · {fps:.0} fps", duration_ms / 1_000.0),
            ),
            changed: changed_at_ms
                .map_or_else(|| "—".to_owned(), |at_ms| crate::dashboard::changed_label(at_ms, now_ms)),
        };
        Some(FrameRow { frame: *frame, name: item.name.clone(), composition, changed_at_ms, labels })
    };
    frames.iter().filter_map(row).collect()
}

/// Orders `rows` by `sort`, the other way round when `is_descending`. A frame without the value (no composition, no
/// date) goes last in both directions, so the animated frames stay together at the top. The order is stable, so
/// equal values keep the layer order.
pub fn sort_rows(rows: &mut [FrameRow], sort: FramesSort, is_descending: bool) {
    match sort {
        FramesSort::LayerOrder => {}
        FramesSort::Name => rows.sort_by(|a, b| {
            let ordering = a.name.to_lowercase().cmp(&b.name.to_lowercase());
            if is_descending { ordering.reverse() } else { ordering }
        }),
        FramesSort::Duration => rows.sort_by(|a, b| {
            let (a_ms, b_ms) = (a.composition.map(|value| value.0), b.composition.map(|value| value.0));
            compare_present(a_ms, b_ms, is_descending, f32::total_cmp)
        }),
        FramesSort::Fps => rows.sort_by(|a, b| {
            let (a_fps, b_fps) = (a.composition.map(|value| value.1), b.composition.map(|value| value.1));
            compare_present(a_fps, b_fps, is_descending, f32::total_cmp)
        }),
        FramesSort::Changed => {
            rows.sort_by(|a, b| compare_present(a.changed_at_ms, b.changed_at_ms, is_descending, u64::cmp));
        }
    }
}

/// Compares two values that may be missing: a missing one is after every present one in both directions.
fn compare_present<T>(
    a: Option<T>,
    b: Option<T>,
    is_descending: bool,
    compare: impl Fn(&T, &T) -> std::cmp::Ordering,
) -> std::cmp::Ordering {
    match (a, b) {
        (Some(a), Some(b)) if is_descending => compare(&a, &b).reverse(),
        (Some(a), Some(b)) => compare(&a, &b),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    }
}

/// What a click on a column title does: another column sorts by it, ascending; the same column flips to descending;
/// a third click goes back to the layer order.
pub fn next_sort(current: (FramesSort, bool), clicked: FramesSort) -> (FramesSort, bool) {
    match current {
        (sort, false) if sort == clicked => (clicked, true),
        (sort, true) if sort == clicked => (FramesSort::LayerOrder, false),
        _ => (clicked, false),
    }
}

/// Whether `name` is what the browser's search asks for: it holds the text, whatever the case; empty text is all.
pub fn matches_search(search: &str, name: &str) -> bool {
    let search = search.trim();
    search.is_empty() || name.to_lowercase().contains(&search.to_lowercase())
}

/// "5 frames · 2 animated", "1 frame", "3 frames · none animated".
pub fn page_summary(frames: usize, compositions: usize) -> String {
    let noun = if frames == 1 { "frame" } else { "frames" };
    match compositions {
        0 if frames == 0 => "No frames".to_owned(),
        0 => format!("{frames} {noun} · none animated"),
        count => format!("{frames} {noun} · {count} animated"),
    }
}

/// The pages of every design file of the project that holds `open`, file by file (oldest first) and each file's pages
/// in its own order. `open_doc` is the open board's document: the workspace copy of it is stale (AGENTS.md).
pub fn page_rows(ws: &Workspace, open: BoardId, open_doc: &Document) -> Vec<PageRow> {
    let project = ws.path(open).first().copied();
    let mut files: Vec<BoardId> = ws
        .boards
        .values()
        .filter(|board| board.kind == BoardKind::Design && ws.path(board.id).first().copied() == project)
        .filter_map(|board| design_pages::space_of(ws, board.id))
        .collect();
    files.sort_unstable();
    files.dedup();
    let mut rows = Vec::new();
    for file in files {
        let file_name = ws.board(file).map(|board| board.name.clone()).unwrap_or_default();
        for page in design_pages::read(ws, file).unwrap_or_default() {
            let Some(board) = ws.board(page.board) else { continue };
            let doc = if page.board == open { open_doc } else { &board.doc };
            let frames = crate::motion::top_frames(doc);
            let compositions = count_compositions(doc, &frames);
            let file_name = file_name.clone();
            rows.push(PageRow { board: page.board, name: page.name, file, file_name, frames: frames.len(), compositions });
        }
    }
    rows
}

/// Whether the rows come from more than one design file, which is when the pages column names each file.
pub fn has_several_files(rows: &[PageRow]) -> bool {
    rows.first().is_some_and(|first| rows.iter().any(|row| row.file != first.file))
}

/// How many of `frames` have a composition.
pub fn count_compositions(doc: &Document, frames: &[Id]) -> usize {
    frames.iter().filter(|frame| doc.timeline.composition(**frame).is_some()).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(name: &str, composition: Option<(f32, f32)>, changed_at_ms: Option<u64>) -> FrameRow {
        FrameRow { frame: 1, name: name.to_owned(), composition, changed_at_ms, ..Default::default() }
    }

    fn names(rows: &[FrameRow]) -> Vec<&str> {
        rows.iter().map(|row| row.name.as_str()).collect()
    }

    fn sample() -> Vec<FrameRow> {
        vec![
            row("Hero", Some((2_000.0, 60.0)), Some(300)),
            row("alpha", None, Some(100)),
            row("Footer", Some((500.0, 24.0)), None),
            row("Card", Some((1_000.0, 30.0)), Some(200)),
        ]
    }

    #[test]
    fn a_name_sorts_without_regard_to_case() {
        let mut rows = sample();
        sort_rows(&mut rows, FramesSort::Name, false);
        assert_eq!(names(&rows), ["alpha", "Card", "Footer", "Hero"]);
        sort_rows(&mut rows, FramesSort::Name, true);
        assert_eq!(names(&rows), ["Hero", "Footer", "Card", "alpha"]);
    }

    #[test]
    fn frames_without_a_composition_go_last_in_both_directions() {
        let mut rows = sample();
        sort_rows(&mut rows, FramesSort::Duration, false);
        assert_eq!(names(&rows), ["Footer", "Card", "Hero", "alpha"]);
        sort_rows(&mut rows, FramesSort::Duration, true);
        assert_eq!(names(&rows), ["Hero", "Card", "Footer", "alpha"]);
        sort_rows(&mut rows, FramesSort::Fps, false);
        assert_eq!(names(&rows), ["Footer", "Card", "Hero", "alpha"]);
    }

    #[test]
    fn frames_never_changed_go_last_when_sorting_by_date() {
        let mut rows = sample();
        sort_rows(&mut rows, FramesSort::Changed, false);
        assert_eq!(names(&rows), ["alpha", "Card", "Hero", "Footer"]);
        sort_rows(&mut rows, FramesSort::Changed, true);
        assert_eq!(names(&rows), ["Hero", "Card", "alpha", "Footer"]);
    }

    #[test]
    fn the_layer_order_leaves_the_rows_as_they_are() {
        let mut rows = sample();
        sort_rows(&mut rows, FramesSort::LayerOrder, true);
        assert_eq!(names(&rows), ["Hero", "alpha", "Footer", "Card"]);
    }

    #[test]
    fn equal_values_keep_the_layer_order() {
        let mut rows = vec![row("b", Some((1_000.0, 30.0)), None), row("a", Some((1_000.0, 30.0)), None)];
        sort_rows(&mut rows, FramesSort::Duration, false);
        assert_eq!(names(&rows), ["b", "a"]);
    }

    #[test]
    fn a_column_title_cycles_ascending_descending_and_back_to_the_layer_order() {
        let first = next_sort((FramesSort::LayerOrder, false), FramesSort::Duration);
        assert_eq!(first, (FramesSort::Duration, false));
        let second = next_sort(first, FramesSort::Duration);
        assert_eq!(second, (FramesSort::Duration, true));
        assert_eq!(next_sort(second, FramesSort::Duration), (FramesSort::LayerOrder, false));
        assert_eq!(next_sort(second, FramesSort::Name), (FramesSort::Name, false));
    }

    #[test]
    fn the_search_matches_a_part_of_a_name_without_regard_to_case() {
        assert!(matches_search("", "Checkout"));
        assert!(matches_search("  ", "Checkout"));
        assert!(matches_search("out", "Checkout"));
        assert!(matches_search("CHECK", "checkout button"));
        assert!(!matches_search("cart", "Checkout"));
    }

    #[test]
    fn a_row_reads_its_length_and_fps_or_that_it_is_not_animated() {
        let mut doc = fc_core::Document::default();
        let frame = doc.add_item(fc_core::ItemKind::Rect { radius: 0.0 }, fc_core::v2(0.0, 0.0), fc_core::v2(10.0, 10.0));
        let rows = frame_rows(&doc, &[frame], 0);
        assert_eq!(rows[0].labels.meta, "Not animated");
    }

    #[test]
    fn a_page_says_how_many_frames_it_has_and_how_many_are_compositions() {
        assert_eq!(page_summary(5, 2), "5 frames · 2 animated");
        assert_eq!(page_summary(1, 1), "1 frame · 1 animated");
        assert_eq!(page_summary(3, 0), "3 frames · none animated");
        assert_eq!(page_summary(0, 0), "No frames");
    }
}

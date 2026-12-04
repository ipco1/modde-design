//! The browser's pages (how many frames, how many compositions: MO3.1.1) and its frames list (MO3.2.1) on the whole
//! Motion screen.

use super::browser::{FramesSort, FramesView};
use super::tests::Harness;
use fc_core::design_pages::{CreatePage, PagesCommand};
use fc_core::design_tree::{DesignApply, DesignCommand};
use fc_core::{BoardKind, Command, command};
use serde_json::json;

/// Adds an un-animated top-level frame called `name` to the design space.
fn add_frame(harness: &mut Harness, name: &str, x: f32) {
    let ops = json!([{ "op": "insert", "node": { "type": "frame", "name": name, "x": x, "y": 0, "width": 200,
        "height": 100, "fill": "#FFFFFF" } }]);
    let apply: DesignApply = serde_json::from_value(json!({ "board": harness.space, "ops": ops })).unwrap();
    harness.app.dispatch(Command::Design(DesignCommand::Apply(apply))).unwrap();
    harness.app.commit_history();
    harness.frame(vec![]);
}

/// The top-level frame called `name`.
fn frame_named(harness: &Harness, name: &str) -> fc_core::Id {
    let frames = super::top_frames(&harness.app.doc);
    let item = frames.iter().filter_map(|frame| harness.app.doc.item(*frame)).find(|item| item.name == name);
    item.unwrap_or_else(|| panic!("no frame called {name}")).id
}

fn names_in_order(harness: &Harness) -> Vec<String> {
    harness.app.motion_ui.browser.row_names()
}

#[test]
fn a_page_says_how_many_frames_it_has_and_how_many_are_compositions() {
    let mut harness = Harness::new("pages-counter");
    harness.frame(vec![]);
    let pages = harness.app.motion_ui.browser.pages();
    assert_eq!(pages.len(), 1, "one design space");
    assert_eq!((pages[0].frames, pages[0].compositions), (1, 1), "the Card frame is animated");
    add_frame(&mut harness, "Plain", 500.0);
    harness.frame(vec![]);
    let pages = harness.app.motion_ui.browser.pages();
    assert_eq!((pages[0].frames, pages[0].compositions), (2, 1), "a frame nobody animated doesn't count");
    let summary = super::browser::page_summary(&pages[0]);
    assert_eq!(summary, "2 frames · 1 animated");
}

#[test]
fn animating_a_frame_moves_the_counter() {
    let mut harness = Harness::new("pages-animate");
    add_frame(&mut harness, "Plain", 500.0);
    let plain = frame_named(&harness, "Plain");
    super::open_composition(&mut harness.app, plain);
    harness.frame(vec![]);
    let pages = harness.app.motion_ui.browser.pages();
    assert_eq!((pages[0].frames, pages[0].compositions), (2, 2));
}

#[test]
fn the_list_view_shows_every_frame_with_its_duration_fps_and_sorts_by_a_column() {
    let mut harness = Harness::new("list-view");
    add_frame(&mut harness, "Alpha", 500.0);
    add_frame(&mut harness, "Zulu", 800.0);
    harness.app.motion_ui.browser.set_view(FramesView::List);
    harness.frame(vec![]);
    assert_eq!(names_in_order(&harness), ["Card", "Alpha", "Zulu"], "the layer order to begin with");
    let rows = harness.app.motion_ui.browser.rows();
    assert_eq!(rows[0].composition, Some((2_000.0, 60.0)), "the animated frame has its length and fps");
    assert_eq!(rows[1].composition, None);

    harness.app.motion_ui.browser.set_sort(FramesSort::Name, false);
    harness.frame(vec![]);
    assert_eq!(names_in_order(&harness), ["Alpha", "Card", "Zulu"]);
    harness.app.motion_ui.browser.set_sort(FramesSort::Name, true);
    harness.frame(vec![]);
    assert_eq!(names_in_order(&harness), ["Zulu", "Card", "Alpha"]);
    harness.app.motion_ui.browser.set_sort(FramesSort::Duration, false);
    harness.frame(vec![]);
    assert_eq!(names_in_order(&harness)[0], "Card", "the animated frame comes before the plain ones");
}

#[test]
fn the_list_follows_the_board_when_a_frame_is_added() {
    let mut harness = Harness::new("list-follows");
    harness.app.motion_ui.browser.set_view(FramesView::List);
    harness.frame(vec![]);
    assert_eq!(names_in_order(&harness), ["Card"]);
    add_frame(&mut harness, "Fresh", 500.0);
    harness.frame(vec![]);
    assert_eq!(names_in_order(&harness), ["Card", "Fresh"]);
}

#[test]
fn switching_the_view_back_to_thumbnails_draws_without_the_list() {
    let mut harness = Harness::new("list-back");
    harness.app.motion_ui.browser.set_view(FramesView::List);
    harness.frame(vec![]);
    harness.app.motion_ui.browser.set_view(FramesView::Thumbnails);
    harness.frame(vec![]);
    assert_eq!(harness.app.motion_ui.browser.view(), FramesView::Thumbnails);
}

#[test]
fn the_pages_column_lists_the_pages_of_the_design_file_not_the_file() {
    let mut harness = Harness::new("pages-names");
    harness.frame(vec![]);
    let pages = harness.app.motion_ui.browser.pages();
    assert_eq!(pages.len(), 1, "one page");
    assert_eq!(pages[0].name, "Page 1", "the page, not the file's name");
    assert_eq!(pages[0].file_name, "Screens");
    assert_eq!(super::browser::open_page_name(&harness.app), "Page 1", "the frames label says the page too");
    assert!(!harness.app.motion_ui.browser.names_files(), "one file needs no file header");
}

#[test]
fn a_second_page_of_the_file_is_listed_after_the_first_with_its_own_frames() {
    let mut harness = Harness::new("pages-two");
    let create = CreatePage { board: harness.space, name: None };
    let outcome = harness.app.dispatch(Command::DesignPages(PagesCommand::Create(create))).unwrap();
    let second = outcome.boards[0];
    harness.frame(vec![]);
    let pages = harness.app.motion_ui.browser.pages().to_vec();
    let names: Vec<&str> = pages.iter().map(|page| page.name.as_str()).collect();
    assert_eq!(names, ["Page 1", "Page 2"]);
    assert_eq!(pages[0].file, pages[1].file, "both pages are the same file's");
    assert_eq!((pages[0].frames, pages[1].frames), (1, 0), "each page counts its own frames");
    assert_eq!(pages[1].board, second);

    harness.app.open_board(second);
    super::enter(&mut harness.app);
    harness.frame(vec![]);
    assert_eq!(super::browser::open_page_name(&harness.app), "Page 2");
    assert!(super::top_frames(&harness.app.doc).is_empty(), "the frames column shows the open page's frames");
}

#[test]
fn several_design_files_are_told_apart_by_file_and_each_lists_its_pages() {
    let mut harness = Harness::new("pages-files");
    let other = command::BoardCreate {
        parent: harness.project,
        name: "Marketing".into(),
        kind: BoardKind::Design,
        at: None,
        wall: None,
        index: None,
    };
    harness.app.dispatch(Command::BoardCreate(other)).unwrap();
    harness.frame(vec![]);
    let pages = harness.app.motion_ui.browser.pages().to_vec();
    let listed: Vec<(&str, &str)> = pages.iter().map(|page| (page.file_name.as_str(), page.name.as_str())).collect();
    assert_eq!(listed, [("Screens", "Page 1"), ("Marketing", "Page 1")], "files in creation order");
    assert!(harness.app.motion_ui.browser.names_files(), "two files get a header each");
}

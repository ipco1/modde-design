//! Headless search UI: the index follows the open board, keys open the box and the find bar, opening a result
//! takes the camera there, find steps through the matches, and a search link opens the box.

use super::*;
use crate::canvas;
use eframe::egui::{Modifiers, Pos2, Rect, vec2};
use fc_core::ids::{ColumnId, RowId, TaskId};
use fc_core::kinds::{Bookmark, Page, Table, TableColumn, TableRow, Task, TodoList};
use fc_core::{BoardKind, Command, ItemKind, V2, command, v2};

const SCREEN: Rect = Rect::from_min_max(Pos2::ZERO, Pos2::new(1200.0, 800.0));

struct Harness {
    ctx: egui::Context,
    app: FrankApp,
    time_secs: f64,
}

impl Harness {
    fn new(name: &str) -> Harness {
        let dir = std::env::temp_dir().join(format!("fc-search-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir); // a leftover folder from an earlier run would add its boards
        let mut app = FrankApp::new(Some(dir));
        let create = command::ProjectCreate { name: "Manor".into() };
        let outcome = app.dispatch(Command::ProjectCreate(create)).unwrap();
        app.open_board(outcome.boards[0]);
        let mut harness = Harness { ctx: egui::Context::default(), app, time_secs: 0.0 };
        for _ in 0..12 {
            harness.frame(vec![]);
        }
        harness
    }

    /// One frame as the app runs it: shortcuts, the canvas, then the search UI.
    fn frame(&mut self, mut events: Vec<egui::Event>) {
        let modifiers = events.iter().find_map(|event| match event {
            egui::Event::Key { modifiers, .. } => Some(*modifiers),
            _ => None,
        });
        events.insert(0, egui::Event::ModifiersChanged(modifiers.unwrap_or_default()));
        self.time_secs += 1.0 / 60.0;
        let input = egui::RawInput {
            screen_rect: Some(SCREEN),
            time: Some(self.time_secs),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        let mut output = self.ctx.run_ui(input, |ui| {
            crate::shortcuts::handle(app, ui.ctx());
            canvas::show(app, ui);
            show(app, ui.ctx());
        });
        output.textures_delta.clear();
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        let event = |pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
        self.frame(vec![event(true)]);
        self.frame(vec![event(false)]);
    }

    fn note(&mut self, board: BoardId, text: &str, pos: V2) -> Id {
        let kind = ItemKind::Note { text: text.into() };
        let create = command::ItemCreate {
            board,
            kind,
            pos: Some(pos),
            size: None,
            name: None,
            wall: None,
            index: None,
        };
        self.app.dispatch(Command::ItemCreate(create)).unwrap().items[0]
    }

    /// One frame like [`Harness::frame`], returning how many marks behind words the cards painted.
    fn painted_marks(&mut self) -> usize {
        self.time_secs += 1.0 / 60.0;
        let input = egui::RawInput { screen_rect: Some(SCREEN), time: Some(self.time_secs), ..Default::default() };
        let app = &mut self.app;
        let mut output = self.ctx.run_ui(input, |ui| {
            canvas::show(app, ui);
            show(app, ui.ctx());
        });
        output.textures_delta.clear();
        let mark_color = crate::theme::accent().gamma_multiply(0.3);
        output.shapes.iter().map(|clipped| count_rects(&clipped.shape, mark_color)).sum()
    }

    /// The world point at the middle of the canvas.
    fn view_center(&self) -> V2 {
        self.app.canvas.cam.to_world(self.app.canvas.rect, self.app.canvas.rect.center())
    }
}

fn count_rects(shape: &egui::Shape, fill: egui::Color32) -> usize {
    match shape {
        egui::Shape::Rect(rect) => usize::from(rect.fill == fill),
        egui::Shape::Vec(shapes) => shapes.iter().map(|inner| count_rects(inner, fill)).sum(),
        _ => 0,
    }
}

fn is_near(a: V2, b: V2) -> bool {
    (a.x - b.x).abs() < 1.0 && (a.y - b.y).abs() < 1.0
}

#[test]
fn live_search_reads_the_open_board_and_follows_edits() {
    let mut harness = Harness::new("live");
    let board = harness.app.current;
    let note = harness.note(board, "Fog machine", v2(0.0, 0.0));
    let found = answer(&mut harness.app, &SearchArgs::words("fog"));
    assert_eq!(found.hits[0].item, Some(note), "the open board's document is searched, not the stale copy");
    let update = command::ItemUpdate { board, item: note, text: Some("Smoke".into()), ..Default::default() };
    harness.app.dispatch(Command::ItemUpdate(update)).unwrap();
    assert!(answer(&mut harness.app, &SearchArgs::words("fog")).hits.is_empty());
    assert_eq!(answer(&mut harness.app, &SearchArgs::words("smoke")).total, 1);
}

#[test]
fn ctrl_k_opens_the_search_box_and_escape_closes_it() {
    let mut harness = Harness::new("ctrl-k");
    harness.key(Key::K, Modifiers::COMMAND);
    assert!(harness.app.search_ui.panel.is_some());
    assert!(covers_canvas(&harness.app));
    harness.key(Key::Escape, Modifiers::NONE);
    assert!(harness.app.search_ui.panel.is_none());
}

#[test]
fn opening_a_result_on_another_board_centres_marks_and_selects_it() {
    let mut harness = Harness::new("open");
    let project = harness.app.current;
    let create = command::BoardCreate {
        parent: project,
        name: "Cellar".into(),
        kind: BoardKind::Board,
        at: None,
        wall: None,
        index: None,
    };
    let cellar = harness.app.dispatch(Command::BoardCreate(create)).unwrap().boards[0];
    let note = harness.note(cellar, "Hidden key", v2(900.0, 600.0));
    harness.frame(vec![]);
    let hit = answer(&mut harness.app, &SearchArgs::words("key")).hits.remove(0);
    open_result(&mut harness.app, hit.board, hit.item, false, vec!["key".to_owned()]);
    harness.frame(vec![]);
    assert_eq!(harness.app.current, cellar);
    assert_eq!(harness.app.sel.items, vec![note]);
    assert!(harness.app.search_ui.mark.is_some());
    let center = harness.app.doc.item(note).unwrap().transform.pos;
    assert!(is_near(harness.view_center(), center), "{:?} vs {center:?}", harness.view_center());
}

#[test]
fn find_in_the_board_steps_through_matches_in_reading_order() {
    let mut harness = Harness::new("find");
    let board = harness.app.current;
    let lower = harness.note(board, "ghost below", v2(0.0, 900.0));
    let upper = harness.note(board, "ghost above", v2(600.0, -400.0));
    harness.note(board, "nothing here", v2(0.0, 0.0));
    harness.key(Key::F, Modifiers::COMMAND);
    let find = harness.app.search_ui.find.as_mut().expect("Ctrl+F opens the find bar");
    find.query = "ghost".into();
    harness.frame(vec![]);
    let find = harness.app.search_ui.find.as_ref().unwrap();
    let matches: Vec<Id> = find.matches().iter().map(|(item, _)| *item).collect();
    assert_eq!(matches, vec![upper, lower]);
    assert!(is_near(harness.view_center(), v2(600.0, -400.0)), "the first match is on screen");
    let mut find = harness.app.search_ui.find.take().unwrap();
    find::step_to(&mut harness.app, &mut find, find::Step::Next);
    assert_eq!(find.current_item(), Some(lower));
    assert!(is_near(harness.view_center(), v2(0.0, 900.0)));
}

#[test]
fn a_search_link_opens_the_box_with_that_search() {
    let mut harness = Harness::new("link");
    assert!(!open_link(&mut harness.app, "https://example.com"));
    assert!(open_link(&mut harness.app, "fc://search?q=fog&kind=Note"));
    harness.frame(vec![]);
    let panel = harness.app.search_ui.panel.as_ref().unwrap();
    assert_eq!(panel.args.query, "fog");
    assert_eq!(panel.args.kinds, vec!["Note".to_owned()]);
}

#[test]
fn the_camera_keeps_a_readable_zoom_and_never_blows_up_a_small_card() {
    let rect = Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 800.0));
    let small = fc_core::Aabb::from_points(v2(0.0, 0.0), v2(100.0, 100.0));
    let mut cam = canvas::Camera { zoom: 0.1, ..Default::default() };
    mark::focus_camera(&mut cam, rect, small);
    assert!((cam.zoom - 0.6).abs() < 1e-3, "zoomed out too far: brought up to readable");
    let mut cam = canvas::Camera { zoom: 8.0, ..Default::default() };
    mark::focus_camera(&mut cam, rect, small);
    assert!((cam.zoom - 1.5).abs() < 1e-3, "zoomed in too far: brought back");
    let huge = fc_core::Aabb::from_points(v2(0.0, 0.0), v2(10_000.0, 10_000.0));
    let mut cam = canvas::Camera::default();
    mark::focus_camera(&mut cam, rect, huge);
    assert!(cam.zoom < 0.1, "a huge card fits");
}

#[test]
fn the_find_bar_marks_its_words_inside_the_matching_cards_only() {
    let mut harness = Harness::new("find-marks");
    let board = harness.app.current;
    let matching = harness.note(board, "ghost in the cellar", v2(0.0, 0.0));
    let other = harness.note(board, "nothing here", v2(600.0, 0.0));
    harness.key(Key::F, Modifiers::COMMAND);
    harness.app.search_ui.find.as_mut().expect("Ctrl+F opens the find bar").query = "GHOST".into();
    harness.frame(vec![]);
    harness.frame(vec![]);
    assert!(words_in(&harness.ctx, matching).is_some());
    assert!(words_in(&harness.ctx, other).is_none(), "a card that doesn't match isn't marked");
    assert_eq!(harness.painted_marks(), 1, "one mark behind the word");
    harness.app.search_ui.find = None;
    harness.frame(vec![]);
    assert!(words_in(&harness.ctx, matching).is_none(), "closing the bar clears the marks");
    assert_eq!(harness.painted_marks(), 0);
}

#[test]
fn an_opened_result_marks_its_words_until_the_ring_fades() {
    let mut harness = Harness::new("result-marks");
    let board = harness.app.current;
    let note = harness.note(board, "The hidden key and another key", v2(0.0, 0.0));
    // Reduced motion keeps the mark solid, so its colour can be compared exactly.
    harness.ctx.global_style_mut(|style| style.animation_time = 0.0);
    harness.frame(vec![]);
    open_result(&mut harness.app, board, Some(note), false, vec!["key".to_owned()]);
    harness.frame(vec![]);
    assert!(words_in(&harness.ctx, note).is_some());
    assert_eq!(harness.painted_marks(), 2, "both words are marked");
    for _ in 0..200 {
        harness.frame(vec![]);
    }
    assert!(harness.app.search_ui.mark.is_none(), "the mark is over");
    assert!(words_in(&harness.ctx, note).is_none());
    assert_eq!(harness.painted_marks(), 0);
}

#[test]
fn a_result_opened_without_a_query_marks_no_words() {
    let mut harness = Harness::new("recent-marks");
    let board = harness.app.current;
    let note = harness.note(board, "Anything", v2(0.0, 0.0));
    harness.frame(vec![]);
    open_result(&mut harness.app, board, Some(note), false, Vec::new());
    harness.frame(vec![]);
    assert!(words_in(&harness.ctx, note).is_none());
}
#[test]
fn a_document_result_opens_the_page_editor_and_the_documents_board_is_not_a_result() {
    let mut harness = Harness::new("document");
    let project = harness.app.current;
    let create = fc_core::project_pages::ProjectPageCreate {
        project,
        title: Some("Foggy plot".into()),
        content: None,
    };
    let created = fc_core::project_info::ProjectCommand::PageCreate(create);
    let outcome = harness.app.dispatch(Command::Project(created)).unwrap();
    let (pages, page) = (outcome.boards[0], outcome.items[0]);
    harness.frame(vec![]);
    let by_board_name = answer(&mut harness.app, &SearchArgs::words("documents"));
    assert!(by_board_name.hits.iter().all(|hit| hit.board != pages), "the hidden board has no canvas to open");
    let hit = answer(&mut harness.app, &SearchArgs::words("foggy")).hits.remove(0);
    assert_eq!((hit.board, hit.item), (pages, Some(page)));
    open_result(&mut harness.app, hit.board, hit.item, false, vec!["foggy".to_owned()]);
    harness.frame(vec![]);
    assert!(crate::page_editor::is_open(&harness.app));
    assert_eq!(harness.app.current, project, "the documents board is never opened as a canvas");
    assert!(harness.app.sel.items.is_empty(), "no card of the project's canvas gets selected");
}
/// The marks painted on one card of `kind` while the find bar looks for "ghost".
fn marks_on(name: &str, kind: ItemKind, size: V2) -> usize {
    let mut harness = Harness::new(name);
    let create = command::ItemCreate {
        board: harness.app.current,
        kind,
        pos: Some(v2(0.0, 0.0)),
        size: Some(size),
        name: None,
        wall: None,
        index: None,
    };
    harness.app.dispatch(Command::ItemCreate(create)).unwrap();
    harness.key(Key::F, Modifiers::COMMAND);
    harness.app.search_ui.find.as_mut().expect("Ctrl+F opens the find bar").query = "ghost".into();
    harness.frame(vec![]);
    harness.frame(vec![]);
    harness.painted_marks()
}

#[test]
fn a_page_card_marks_the_words_in_its_title_and_in_its_preview() {
    let page = Page {
        title: "Ghost stories".into(),
        content: "Two tales and one ghost in the cellar".into(),
        shows_preview: true,
        ..Default::default()
    };
    assert_eq!(marks_on("marks-page", ItemKind::Page(page), v2(320.0, 240.0)), 2);
}

#[test]
fn a_to_do_marks_the_words_of_its_tasks_but_not_its_hints() {
    let task = Task { id: TaskId(1), text: "Hang the ghost sheet".into(), ..Default::default() };
    let other = Task { id: TaskId(2), text: "Buy candles".into(), ..Default::default() };
    let list = TodoList { title: "Rituals".into(), tasks: vec![task, other] };
    assert_eq!(marks_on("marks-todo", ItemKind::Todo(list), v2(320.0, 200.0)), 1);
}

#[test]
fn a_table_marks_the_words_in_its_cells() {
    let column = TableColumn { id: ColumnId(1), ..TableColumn::named("Name") };
    let cells = |text: &str| [(ColumnId(1), text.to_owned())].into_iter().collect();
    let rows = vec![
        TableRow { id: RowId(1), cells: cells("a ghost"), ..Default::default() },
        TableRow { id: RowId(2), cells: cells("a candle"), ..Default::default() },
    ];
    let table = Table { columns: vec![column], rows, ..Default::default() };
    assert_eq!(marks_on("marks-table", ItemKind::Table(table), v2(400.0, 160.0)), 1);
}

#[test]
fn a_wall_marks_the_words_in_its_title() {
    assert_eq!(marks_on("marks-wall", ItemKind::Wall { title: "Ghost cards".into() }, v2(280.0, 200.0)), 1);
}

#[test]
fn a_link_card_marks_the_words_in_its_title_and_description() {
    let bookmark = Bookmark {
        url: "https://example.com/tours".into(),
        title: "Ghost tours".into(),
        description: "An evening with the ghost of the manor".into(),
        image: None,
        favicon: None,
        domain: "example.com".into(),
        shows_image: false,
        shows_text: true,
        aspect_ratio: None,
        embed: None,
    };
    assert_eq!(marks_on("marks-link", ItemKind::Bookmark(bookmark), v2(320.0, 200.0)), 2);
}

#[test]
fn a_card_that_does_not_match_gets_no_marks_even_when_a_line_has_the_word() {
    let page = Page { title: "Candles".into(), content: String::new(), ..Default::default() };
    assert_eq!(marks_on("marks-none", ItemKind::Page(page), v2(320.0, 240.0)), 0);
}

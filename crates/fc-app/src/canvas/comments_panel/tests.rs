use super::*;
use crate::canvas::camera::Camera;
use eframe::egui::{Pos2, Vec2};
use fc_core::kinds::CommentCommand;
use fc_core::kinds::comment::{CommentAdd, CommentStart};
use fc_core::v2;

fn test_app(name: &str) -> FrankApp {
    let dir = std::env::temp_dir().join(format!("fc-comments-panel-{name}-{}", std::process::id()));
    let mut app = FrankApp::new(Some(dir));
    app.canvas.rect = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0));
    app.canvas.cam = Camera {
        offset: Vec2::ZERO,
        zoom: 1.0,
    };
    app
}

/// A note and a thread an agent started on it, as the agent would over MCP.
fn note_with_agent_thread(app: &mut FrankApp) -> (Id, Id) {
    let create = fc_core::command::ItemCreate {
        board: app.current,
        kind: ItemKind::Note { text: "Hero".into() },
        pos: Some(v2(100.0, 100.0)),
        size: None,
        name: None,
        wall: None,
        index: None,
    };
    let note = app.dispatch(Command::ItemCreate(create)).unwrap().items[0];
    let start = CommentStart {
        board: app.current,
        item: Some(note),
        text: "Too dark?".into(),
        quote: None,
        spot: None,
        time: None,
        ..Default::default()
    };
    let agent = fc_core::Author::Agent { client: "kiro".into() };
    let command = Command::Comment(CommentCommand::Start(start));
    let key = fc_core::TransactionKey::Gesture;
    let thread = app.dispatch_as(command, agent, key).unwrap().items[0];
    (note, thread)
}

fn threads_in(app: &FrankApp, filter: ThreadFilter) -> Vec<Id> {
    let reads = crate::resume::comment_reads(&app.dashboard_ui.resume);
    let query = ThreadQuery { anchor: None, filter, ..Default::default() };
    fc_core::kinds::comment::list_threads(&app.doc, app.current, &query, reads)
        .iter()
        .map(|thread| thread.thread)
        .collect()
}

#[test]
fn selecting_an_unread_thread_marks_it_read_and_nothing_else_does() {
    let mut app = test_app("select");
    let (note, thread) = note_with_agent_thread(&mut app);
    assert_eq!(threads_in(&app, ThreadFilter::Unread), vec![thread]);
    app.sel.set(note);
    mark_selected_read(&mut app);
    assert_eq!(
        threads_in(&app, ThreadFilter::Unread),
        vec![thread],
        "selecting the note reads nothing"
    );
    app.sel.set(thread);
    mark_selected_read(&mut app);
    assert!(threads_in(&app, ThreadFilter::Unread).is_empty());
}

#[test]
fn mark_all_as_read_from_the_panel_reads_every_thread_of_the_board() {
    let mut app = test_app("mark-all");
    note_with_agent_thread(&mut app);
    note_with_agent_thread(&mut app);
    assert_eq!(threads_in(&app, ThreadFilter::Unread).len(), 2);
    run(&mut app, &egui::Context::default(), Action::MarkAllRead);
    assert!(threads_in(&app, ThreadFilter::Unread).is_empty());
}

#[test]
fn opening_a_row_selects_the_thread_centres_the_camera_on_it_and_reads_it() {
    let mut app = test_app("open");
    let (_, thread) = note_with_agent_thread(&mut app);
    let board = app.current;
    run(&mut app, &egui::Context::default(), Action::Open(board, thread));
    assert_eq!(app.sel.single(), Some(thread));
    assert_eq!(app.canvas.view.comments_panel.selected, Some((board, thread)));
    mark_selected_read(&mut app);
    assert!(threads_in(&app, ThreadFilter::Unread).is_empty());
}

#[test]
fn the_list_is_read_again_only_when_the_board_or_the_read_marks_change() {
    let mut app = test_app("refresh");
    let (_, thread) = note_with_agent_thread(&mut app);
    let mut state = PanelState::default();
    refresh(&app, &mut state);
    assert_eq!(state.list.as_ref().unwrap().threads.len(), 1);
    state.list.as_mut().unwrap().threads.clear();
    refresh(&app, &mut state);
    assert!(
        state.list.as_ref().unwrap().threads.is_empty(),
        "same board, same marks: the list stands"
    );
    app.sel.set(thread);
    mark_selected_read(&mut app);
    refresh(&app, &mut state);
    assert_eq!(
        state.list.as_ref().unwrap().threads.len(),
        1,
        "a read mark changes the key"
    );
    assert!(!state.list.as_ref().unwrap().threads[0].thread.is_unread);
}

#[test]
fn the_tabs_keep_unread_mine_and_resolved_threads_apart() {
    let mut app = test_app("tabs");
    let (_, thread) = note_with_agent_thread(&mut app);
    let (_, mine) = note_with_agent_thread(&mut app);
    let add = CommentAdd {
        board: app.current,
        item: mine,
        text: "I answer".into(),
        ..Default::default()
    };
    app.dispatch(Command::Comment(CommentCommand::Add(add))).unwrap();
    let mut state = PanelState::default();
    refresh(&app, &mut state);
    let listed = state.list.as_ref().unwrap();
    let names = |tab: Tab| -> Vec<Id> {
        visible_indexes(&listed.threads, tab)
            .iter()
            .map(|i| listed.threads[*i].thread.thread)
            .collect()
    };
    assert_eq!(names(Tab::All), vec![thread, mine]);
    assert_eq!(names(Tab::Mine), vec![mine]);
    assert_eq!(
        names(Tab::Unread),
        vec![thread, mine],
        "the agent's first message in each is still unread"
    );
    assert!(names(Tab::Resolved).is_empty());
}

/// A second board in the project, with an agent's thread on a note of its own.
fn second_board_with_agent_thread(app: &mut FrankApp) -> (BoardId, Id) {
    let project = app.current;
    let create = fc_core::command::BoardCreate {
        parent: project,
        name: "Footer".into(),
        kind: fc_core::BoardKind::Board,
        at: Some(v2(5000.0, 0.0)),
        wall: None,
        index: None,
    };
    let board = app.dispatch(Command::BoardCreate(create)).unwrap().boards[0];
    let create = fc_core::command::ItemCreate {
        board,
        kind: ItemKind::Note { text: "Links".into() },
        pos: Some(v2(300.0, 200.0)),
        size: None,
        name: None,
        wall: None,
        index: None,
    };
    let note = app.dispatch(Command::ItemCreate(create)).unwrap().items[0];
    let start = CommentStart { board, item: Some(note), text: "Smaller".into(), quote: None, spot: None, time: None, ..Default::default() };
    let agent = fc_core::Author::Agent { client: "kiro".into() };
    let command = Command::Comment(CommentCommand::Start(start));
    let thread = app.dispatch_as(command, agent, fc_core::TransactionKey::Gesture).unwrap().items[0];
    (board, thread)
}

#[test]
fn the_project_list_has_the_threads_of_every_board_and_the_board_list_only_the_open_one() {
    let mut app = test_app("project-list");
    let (_, here) = note_with_agent_thread(&mut app);
    let (footer, there) = second_board_with_agent_thread(&mut app);
    let mut state = PanelState::default();
    refresh(&app, &mut state);
    let places = |state: &PanelState| -> Vec<(BoardId, Id)> {
        let threads = &state.list.as_ref().unwrap().threads;
        threads.iter().map(|entry| (entry.board, entry.thread.thread)).collect()
    };
    assert_eq!(places(&state), vec![(app.current, here)], "the board scope lists the open board only");
    state.scope = Scope::Project;
    refresh(&app, &mut state);
    assert_eq!(places(&state), vec![(app.current, here), (footer, there)]);
    let names: Vec<&str> =
        state.list.as_ref().unwrap().threads.iter().map(|entry| entry.board_name.as_str()).collect();
    assert_eq!(names[1], "Footer");
}

#[test]
fn opening_a_row_of_another_board_opens_that_board_and_centres_the_thread() {
    let mut app = test_app("project-open");
    let first = app.current;
    note_with_agent_thread(&mut app);
    let (footer, there) = second_board_with_agent_thread(&mut app);
    run(&mut app, &egui::Context::default(), Action::Open(footer, there));
    assert_eq!(app.current, footer);
    assert_eq!(app.sel.single(), Some(there));
    assert_eq!(app.canvas.view.comments_panel.selected, Some((footer, there)));
    mark_selected_read(&mut app);
    let reads = crate::resume::comment_reads(&app.dashboard_ui.resume);
    assert!(read_up_to(reads, footer, there).is_some(), "opening the thread reads it");
    assert_ne!(first, footer);
}

#[test]
fn mark_all_as_read_in_the_project_list_reads_every_board_that_has_threads() {
    let mut app = test_app("project-mark-all");
    note_with_agent_thread(&mut app);
    let (footer, _) = second_board_with_agent_thread(&mut app);
    app.canvas.view.comments_panel.scope = Scope::Project;
    let mut state = std::mem::take(&mut app.canvas.view.comments_panel);
    refresh(&app, &mut state);
    app.canvas.view.comments_panel = state;
    run(&mut app, &egui::Context::default(), Action::MarkAllRead);
    let mut after = PanelState { scope: Scope::Project, ..PanelState::default() };
    refresh(&app, &mut after);
    let unread = after.list.as_ref().unwrap().threads.iter().filter(|entry| entry.thread.is_unread).count();
    assert_eq!(unread, 0, "both boards are read, including {footer}");
}

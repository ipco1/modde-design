use super::*;
use fc_core::command::ItemCreate;
use fc_core::{Command, ItemKind, v2};

fn test_app(name: &str) -> FrankApp {
    let dir = std::env::temp_dir().join(format!("fc-version-preview-{name}-{}", std::process::id()));
    FrankApp::new(Some(dir))
}

fn add_note(app: &mut FrankApp, text: &str) -> fc_core::Id {
    let create = ItemCreate {
        board: app.current,
        kind: ItemKind::Note { text: text.into() },
        pos: Some(v2(10.0, 10.0)),
        size: None,
        name: None,
        wall: None,
        index: None,
    };
    app.dispatch(Command::ItemCreate(create)).unwrap().items[0]
}

/// The app with one note, a version saved of it, and a second note added after.
fn app_with_an_older_version(name: &str) -> (FrankApp, Arc<Workspace>, fc_core::Id, fc_core::Id) {
    let mut app = test_app(name);
    let before = app.doc.items.len();
    let first = add_note(&mut app, "first");
    app.commit_history();
    let version = Arc::new(app.snapshot());
    let later = add_note(&mut app, "later");
    app.commit_history();
    assert_eq!(app.doc.items.len(), before + 2);
    (app, version, first, later)
}

fn start_viewing(app: &mut FrankApp, version: &Arc<Workspace>) {
    start(app, VersionId(1), "Before".to_owned(), 1_000, Arc::clone(version)).unwrap();
}

#[test]
fn viewing_a_version_shows_its_canvas_and_going_back_brings_the_board_and_camera_back() {
    let (mut app, version, first, later) = app_with_an_older_version("swap");
    let camera = app.canvas.cam;
    start_viewing(&mut app, &version);
    assert!(app.doc.item(first).is_some() && app.doc.item(later).is_none(), "the old canvas is shown");
    assert_eq!(app.versions_ui.previewing(), Some(VersionId(1)));
    app.canvas.cam.zoom = 3.0;
    leave(&mut app);
    assert!(app.doc.item(later).is_some(), "the board's own canvas is back");
    assert_eq!(app.canvas.cam.zoom, camera.zoom, "looking around moved nothing for good");
    assert!(!app.versions_ui.is_previewing());
}

#[test]
fn a_user_edit_is_refused_while_a_version_is_shown_and_the_board_is_unchanged() {
    let (mut app, version, _, later) = app_with_an_older_version("refuse");
    let count = app.doc.items.len();
    start_viewing(&mut app, &version);
    let create = ItemCreate {
        board: app.current,
        kind: ItemKind::Note { text: "no".into() },
        pos: None,
        size: None,
        name: None,
        wall: None,
        index: None,
    };
    assert!(app.dispatch(Command::ItemCreate(create)).is_err());
    app.undo();
    assert!(app.versions_ui.is_previewing(), "undo is refused too");
    leave(&mut app);
    assert_eq!(app.doc.items.len(), count, "nothing came or went");
    assert!(app.doc.item(later).is_some());
}

#[test]
fn a_save_while_a_version_is_shown_writes_the_boards_own_canvas() {
    let (mut app, version, _, later) = app_with_an_older_version("snapshot");
    start_viewing(&mut app, &version);
    let saved = app.snapshot();
    assert!(saved.board(app.current).unwrap().doc.item(later).is_some(), "the live canvas, not the old one");
}

#[test]
fn an_agents_read_sees_the_board_and_keeps_the_view_but_its_edit_ends_the_view_first() {
    let (mut app, version, _, later) = app_with_an_older_version("agent");
    let count = app.doc.items.len();
    start_viewing(&mut app, &version);
    let current = app.current;
    let seen = app.read_workspace(|ws| ws.board(current).is_some_and(|board| board.doc.item(later).is_some()));
    assert!(seen, "the read is of the board");
    assert!(app.versions_ui.is_previewing(), "a read leaves the view alone");
    assert!(app.doc.item(later).is_none(), "and the screen still shows the version");
    let create = ItemCreate {
        board: current,
        kind: ItemKind::Note { text: "from the agent".into() },
        pos: None,
        size: None,
        name: None,
        wall: None,
        index: None,
    };
    let agent = fc_core::Author::Agent { client: "kiro".into() };
    app.dispatch_as(Command::ItemCreate(create), agent, TransactionKey::Gesture).unwrap();
    assert!(!app.versions_ui.is_previewing(), "the edit ended the view");
    assert!(app.doc.item(later).is_some(), "and landed on the board, not on the old canvas");
    assert_eq!(app.doc.items.len(), count + 1);
}

#[test]
fn restoring_from_the_view_puts_the_old_canvas_on_the_board_and_one_undo_brings_the_later_state_back() {
    let (mut app, version, first, later) = app_with_an_older_version("restore");
    start_viewing(&mut app, &version);
    restore_viewed(&mut app);
    assert!(!app.versions_ui.is_previewing());
    assert!(app.doc.item(first).is_some() && app.doc.item(later).is_none(), "the board is the old one now");
    app.undo();
    assert!(app.doc.item(later).is_some(), "undo brings the later state back");
}

#[test]
fn duplicating_from_the_view_adds_a_board_with_the_old_canvas_and_leaves_the_current_one_alone() {
    let (mut app, version, first, later) = app_with_an_older_version("duplicate");
    let original = app.current;
    start_viewing(&mut app, &version);
    duplicate_viewed(&mut app);
    assert!(!app.versions_ui.is_previewing());
    assert_ne!(app.current, original, "the new board opened");
    assert!(app.doc.item(first).is_some() && app.doc.item(later).is_none());
    app.open_board(original);
    assert!(app.doc.item(later).is_some(), "the original keeps its later note");
}

#[test]
fn a_board_the_version_did_not_have_cannot_be_viewed() {
    let (mut app, version, _, _) = app_with_an_older_version("missing");
    let project = app.current;
    let create = fc_core::command::BoardCreate {
        parent: project,
        name: "Newer".into(),
        kind: fc_core::BoardKind::Board,
        at: None,
        wall: None,
        index: None,
    };
    let newer = app.dispatch(Command::BoardCreate(create)).unwrap().boards[0];
    app.open_board(newer);
    let error = start(&mut app, VersionId(1), "Before".into(), 1, version).unwrap_err();
    assert!(error.contains("didn't exist"), "{error}");
    assert!(!app.versions_ui.is_previewing());
}

#[test]
fn switching_board_while_viewing_ends_the_view() {
    let (mut app, version, _, later) = app_with_an_older_version("switch");
    let original = app.current;
    start_viewing(&mut app, &version);
    app.open_board(original);
    assert!(app.versions_ui.is_previewing(), "opening the same board changes nothing");
    let other = app.ws.projects.iter().copied().find(|id| *id != original);
    if let Some(other) = other {
        app.open_board(other);
        assert!(!app.versions_ui.is_previewing());
        app.open_board(original);
        assert!(app.doc.item(later).is_some());
    }
}

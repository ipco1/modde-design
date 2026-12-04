use super::*;
use crate::command::{self, BoardCreate, BoardDelete, ItemCreate, ItemUpdate, ItemsDelete};
use crate::journal::TransactionKey;
use crate::math::V2;
use crate::workspace::BoardKind;

fn user_at(at_ms: u64) -> Stamp {
    Stamp::new(Author::User, at_ms)
}

fn run(ws: &mut Workspace, cmd: Command) -> crate::command::Outcome {
    command::apply(ws, &cmd, &user_at(1_000)).unwrap()
}

fn note(ws: &mut Workspace, board: BoardId, text: &str) -> Id {
    let create = ItemCreate {
        board,
        kind: ItemKind::Note { text: text.into() },
        pos: Some(V2::ZERO),
        size: None,
        name: None,
        wall: None,
        index: None,
    };
    run(ws, Command::ItemCreate(create)).items[0]
}

fn text_of(ws: &Workspace, board: BoardId, item: Id) -> Option<String> {
    match &ws.board(board)?.doc.item(item)?.kind {
        ItemKind::Note { text } => Some(text.clone()),
        _ => None,
    }
}

/// A restore of version 1 that asks for nothing yet.
fn restore_nothing() -> VersionRestore {
    VersionRestore { version: VersionId(1), ..Default::default() }
}

fn setup() -> (Workspace, BoardId) {
    let mut ws = Workspace::default();
    let project = ws.add_project("Manor");
    (ws, project)
}

#[test]
fn a_saved_version_lists_newest_first_and_loads_back() {
    let dir = tempfile::tempdir().unwrap();
    let (mut ws, project) = setup();
    note(&mut ws, project, "first");
    let first = save(dir.path(), &ws, "Draft", VersionReason::Named, &user_at(10)).unwrap();
    note(&mut ws, project, "second");
    let second = save(dir.path(), &ws, "", VersionReason::Hourly, &user_at(20)).unwrap();
    let versions = list(dir.path()).unwrap();
    assert_eq!(versions.iter().map(|version| version.id).collect::<Vec<_>>(), vec![second.id, first.id]);
    assert_eq!(versions[1].title(), "Draft");
    assert_eq!(versions[1].project_names, vec!["Manor".to_owned()]);
    assert_eq!(load(dir.path(), first.id).unwrap().board(project).unwrap().doc.items.len(), 1);
}

#[test]
fn a_named_version_needs_a_name_and_two_in_the_same_millisecond_get_different_ids() {
    let dir = tempfile::tempdir().unwrap();
    let (ws, _) = setup();
    assert!(save(dir.path(), &ws, "  ", VersionReason::Named, &user_at(10)).is_err());
    let a = save(dir.path(), &ws, "", VersionReason::Hourly, &user_at(10)).unwrap();
    let b = save(dir.path(), &ws, "", VersionReason::Hourly, &user_at(10)).unwrap();
    assert_ne!(a.id, b.id);
}

#[test]
fn pruning_drops_the_oldest_automatic_versions_and_never_a_named_one() {
    let info = |id: u64, reason: VersionReason, bytes: u64| VersionInfo {
        id: VersionId(id),
        name: String::new(),
        reason,
        saved: user_at(id),
        bytes,
        project_names: Vec::new(),
        item_count: 0,
        board: None,
    };
    let mut index = vec![
        info(1, VersionReason::Named, 10),
        info(2, VersionReason::Hourly, 10),
        info(3, VersionReason::BeforeRestore, 10),
        info(4, VersionReason::Hourly, 10),
    ];
    assert_eq!(prune(&mut index, 2, u64::MAX), vec![VersionId(2)]);
    assert_eq!(prune(&mut index, 10, 15), vec![VersionId(3)]);
    assert_eq!(index.iter().map(|version| version.id.0).collect::<Vec<_>>(), vec![1, 4], "the last one stays");
}

#[test]
fn delete_and_rename_change_the_index() {
    let dir = tempfile::tempdir().unwrap();
    let (ws, _) = setup();
    let version = save(dir.path(), &ws, "", VersionReason::Hourly, &user_at(10)).unwrap();
    let renamed = rename(dir.path(), version.id, "Kept").unwrap();
    assert_eq!(renamed.reason, VersionReason::Named);
    delete(dir.path(), version.id).unwrap();
    assert!(list(dir.path()).unwrap().is_empty());
    assert!(load(dir.path(), version.id).is_err());
    assert!(delete(dir.path(), version.id).is_err());
}

#[test]
fn compare_lists_items_added_removed_and_changed_since_the_version() {
    let (mut ws, project) = setup();
    let kept = note(&mut ws, project, "kept");
    let edited = note(&mut ws, project, "old words");
    let removed = note(&mut ws, project, "gone");
    let version = ws.clone();
    let update = ItemUpdate { board: project, item: edited, text: Some("new words".into()), ..Default::default() };
    run(&mut ws, Command::ItemUpdate(update));
    run(&mut ws, Command::ItemsDelete(ItemsDelete { board: project, items: vec![removed] }));
    let added = note(&mut ws, project, "new");

    let diff = compare(&version, &ws, Some(project));
    assert_eq!(diff.items_added.iter().map(|row| row.item).collect::<Vec<_>>(), vec![added]);
    assert_eq!(diff.items_removed.iter().map(|row| row.item).collect::<Vec<_>>(), vec![removed]);
    assert_eq!(diff.items_changed.iter().map(|row| row.item).collect::<Vec<_>>(), vec![edited]);
    assert_eq!(diff.items_removed[0].label, "Note “gone”");
    assert!(diff.items_changed.iter().all(|row| row.item != kept));
    let other = ws.add_project("Other");
    let other_diff = compare(&version, &ws, Some(other));
    assert_eq!(other_diff.boards_added.iter().map(|row| row.board).collect::<Vec<_>>(), vec![other]);
    assert!(other_diff.items_added.is_empty() && other_diff.items_removed.is_empty());
}

#[test]
fn restoring_one_item_brings_back_its_old_content_with_the_same_id() {
    let (mut ws, project) = setup();
    let first = note(&mut ws, project, "first");
    let edited = note(&mut ws, project, "old words");
    let version = ws.clone();
    let update = ItemUpdate { board: project, item: edited, text: Some("new words".into()), ..Default::default() };
    run(&mut ws, Command::ItemUpdate(update));
    run(&mut ws, Command::ItemsDelete(ItemsDelete { board: project, items: vec![first] }));

    restore_item(&mut ws, &version, project, edited).unwrap();
    assert_eq!(text_of(&ws, project, edited).as_deref(), Some("old words"));
    restore_item(&mut ws, &version, project, first).unwrap();
    let order: Vec<Id> = ws.board(project).unwrap().doc.items.iter().map(|item| item.id).collect();
    assert_eq!(order, vec![first, edited], "back at its old place");
    assert!(restore_item(&mut ws, &version, project, 999).is_err());
}

#[test]
fn restoring_one_item_brings_its_comment_threads_along() {
    use crate::command::{ItemPos, ItemsMove};
    use crate::kinds::comment::{CommentCommand, CommentStart};
    use crate::math::v2;
    let (mut ws, project) = setup();
    let target = note(&mut ws, project, "Bat");
    let start = CommentCommand::Start(CommentStart {
        board: project,
        item: Some(target),
        text: "Darker?".into(),
        ..Default::default()
    });
    let thread = run(&mut ws, Command::Comment(start)).items[0];
    let version = ws.clone();
    let moves = vec![ItemPos { item: target, pos: v2(600.0, 0.0) }];
    run(&mut ws, Command::ItemsMove(ItemsMove { board: project, moves, time: 0.0, record: false }));
    let thread_x = |ws: &Workspace| ws.board(project).unwrap().doc.item(thread).unwrap().transform.pos.x;
    let version_thread_x = thread_x(&version);
    assert_ne!(thread_x(&ws), version_thread_x, "the thread followed the move");

    restore_item(&mut ws, &version, project, target).unwrap();

    assert_eq!(thread_x(&ws), version_thread_x, "the thread is next to the item again, not where it was left");
}
#[test]
fn restoring_a_project_replaces_its_boards_and_brings_a_deleted_project_back() {
    let (mut ws, project) = setup();
    let other = ws.add_project("Other");
    let create = BoardCreate {
        parent: project,
        name: "Cellar".into(),
        kind: BoardKind::Board,
        at: None,
        wall: None,
        index: None,
    };
    let cellar = run(&mut ws, Command::BoardCreate(create)).boards[0];
    let bones = note(&mut ws, cellar, "bones");
    let version = ws.clone();
    run(&mut ws, Command::BoardDelete(BoardDelete { board: project }));
    assert_eq!(ws.projects, vec![other]);

    let restored = restore_project(&mut ws, &version, project).unwrap();
    assert_eq!(restored.len(), 2);
    assert_eq!(ws.projects, vec![project, other]);
    assert_eq!(text_of(&ws, cellar, bones).as_deref(), Some("bones"));
    assert!(restore_project(&mut ws, &version, cellar).is_err(), "only projects");
}

#[test]
fn a_restore_undoes_like_any_change() {
    let (mut ws, project) = setup();
    let item = note(&mut ws, project, "old");
    let version = ws.clone();
    let update = ItemUpdate { board: project, item, text: Some("new".into()), ..Default::default() };
    run(&mut ws, Command::ItemUpdate(update));
    let mut journal = Journal::new(&ws);
    let request = VersionRestore { board: Some(project), item: Some(item), ..restore_nothing() };
    journal
        .apply_change(&mut ws, RESTORE_NAME, &user_at(5), TransactionKey::Gesture, |ws| restore(ws, &version, &request))
        .unwrap();
    journal.settle(&ws);
    assert_eq!(text_of(&ws, project, item).as_deref(), Some("old"));
    assert_eq!(journal.history()[0].info.commands[0].name, RESTORE_NAME);
    journal.undo_own(&mut ws, &Author::User);
    assert_eq!(text_of(&ws, project, item).as_deref(), Some("new"));
}

#[test]
fn a_big_or_deleting_agent_turn_wants_a_version_and_the_users_gestures_never_do() {
    let (mut ws, project) = setup();
    let mut journal = Journal::new(&ws);
    let kiro = Stamp::new(Author::Agent { client: "kiro".into() }, 1);
    let create = |text: &str| {
        Command::ItemCreate(ItemCreate {
            board: project,
            kind: ItemKind::Note { text: text.into() },
            pos: None,
            size: None,
            name: None,
            wall: None,
            index: None,
        })
    };
    let turn = TransactionKey::AgentTurn { turn: 1 };
    let first = journal.apply(&mut ws, &create("a"), &kiro, turn).unwrap().items[0];
    assert_eq!(wants_snapshot_before_turn(&journal), None);
    for _ in 1..BIG_TURN_OPERATIONS {
        journal.apply(&mut ws, &create("more"), &kiro, turn).unwrap();
    }
    assert_eq!(wants_snapshot_before_turn(&journal).as_deref(), Some("kiro"));

    let next = TransactionKey::AgentTurn { turn: 2 };
    journal
        .apply(&mut ws, &Command::ItemsDelete(ItemsDelete { board: project, items: vec![first] }), &kiro, next)
        .unwrap();
    assert_eq!(wants_snapshot_before_turn(&journal).as_deref(), Some("kiro"), "a delete is big");

    for _ in 0..BIG_TURN_OPERATIONS {
        journal.apply(&mut ws, &create("mine"), &user_at(2), TransactionKey::Gesture).unwrap();
    }
    assert_eq!(wants_snapshot_before_turn(&journal), None);
}

fn add_board(ws: &mut Workspace, parent: BoardId, name: &str) -> BoardId {
    let create = BoardCreate { parent, name: name.into(), kind: BoardKind::Board, at: None, wall: None, index: None };
    run(ws, Command::BoardCreate(create)).boards[0]
}

/// A project with a sub-board "Cellar" (and its card on the project) and a note on each.
fn manor_with_cellar() -> (Workspace, BoardId, BoardId) {
    let (mut ws, project) = setup();
    let cellar = add_board(&mut ws, project, "Cellar");
    note(&mut ws, project, "hall");
    note(&mut ws, cellar, "barrels");
    (ws, project, cellar)
}

#[test]
fn a_version_of_one_board_holds_only_that_board_and_lists_under_it() {
    let dir = tempfile::tempdir().unwrap();
    let (ws, project, cellar) = manor_with_cellar();
    let snapshot = board_snapshot(&ws, cellar).unwrap();
    assert_eq!(snapshot.boards.keys().copied().collect::<Vec<_>>(), vec![cellar], "the board and nothing else");
    assert!(snapshot.projects.is_empty(), "a board inside a project isn't a project");
    assert_eq!(board_snapshot(&ws, project).unwrap().projects, vec![project]);
    assert!(board_snapshot(&ws, 9_999).is_none());

    let reason = VersionReason::Named;
    let of_cellar = save_scoped(dir.path(), &ws, Some(cellar), "Before the flood", reason, &user_at(10)).unwrap();
    let of_project = save(dir.path(), &ws, "Whole", VersionReason::Named, &user_at(20)).unwrap();
    assert_eq!(of_cellar.board, Some(cellar));
    assert_eq!((of_cellar.project_names.clone(), of_cellar.item_count), (vec!["Cellar".to_owned()], 1));
    assert_eq!(of_project.board, None);
    let listed: Vec<_> = list_board(dir.path(), cellar).unwrap().into_iter().map(|version| version.id).collect();
    assert_eq!(listed, vec![of_cellar.id], "the project's version isn't one of the board's");
    assert!(list_board(dir.path(), project).unwrap().is_empty());
    assert!(save_scoped(dir.path(), &ws, Some(9_999), "x", VersionReason::Named, &user_at(30)).is_err());
}

#[test]
fn restoring_a_board_puts_back_its_canvas_and_keeps_the_boards_inside_it() {
    let (mut ws, project, cellar) = manor_with_cellar();
    let is_note = |item: &&crate::model::Item| matches!(item.kind, ItemKind::Note { .. });
    let hall = ws.board(project).unwrap().doc.items.iter().find(is_note).unwrap().id;
    let version = board_snapshot(&ws, project).unwrap();
    // Since the version: the note is edited, another is added, and a new board appears with its card.
    let update = ItemUpdate { board: project, item: hall, text: Some("hall, edited".into()), ..Default::default() };
    run(&mut ws, Command::ItemUpdate(update));
    let extra = note(&mut ws, project, "later");
    let attic = add_board(&mut ws, project, "Attic");

    restore_board(&mut ws, &version, project).unwrap();
    let doc = &ws.board(project).unwrap().doc;
    assert_eq!(text_of(&ws, project, hall).as_deref(), Some("hall"), "the old text is back");
    assert!(doc.item(extra).is_none(), "the later note is gone");
    let card_of = |board: BoardId| doc.items.iter().any(|item| item.kind == (ItemKind::BoardRef { board }));
    assert!(card_of(cellar), "the card of Cellar, which the version had, stays");
    assert!(card_of(attic), "the card of Attic, which the version lacked, stays so Attic isn't orphaned");
    assert!(ws.board(attic).is_some() && ws.board(cellar).is_some(), "boards inside are untouched");
    let after = note(&mut ws, project, "new after the restore");
    assert!(after > extra, "new items take fresh ids");
}

#[test]
fn restoring_a_board_drops_cards_of_boards_deleted_since_and_refuses_what_it_cannot_find() {
    let (mut ws, project, cellar) = manor_with_cellar();
    let version = board_snapshot(&ws, project).unwrap();
    run(&mut ws, Command::BoardDelete(BoardDelete { board: cellar }));
    restore_board(&mut ws, &version, project).unwrap();
    let doc = &ws.board(project).unwrap().doc;
    let has_cellar_card = doc.items.iter().any(|item| item.kind == (ItemKind::BoardRef { board: cellar }));
    assert!(!has_cellar_card, "no card for a gone board");
    assert!(restore_board(&mut ws, &version, 9_999).is_err(), "the version doesn't hold that board");
    let empty = Workspace::default();
    assert!(restore_board(&mut ws, &empty, project).is_err());
}

#[test]
fn a_version_of_one_board_cannot_replace_a_project_and_its_boards() {
    let (ws, project, _) = manor_with_cellar();
    let version = board_snapshot(&ws, project).unwrap();
    let mut now = ws.clone();
    let error = restore_project(&mut now, &version, project).unwrap_err();
    assert!(error.0.contains("one board only"), "{error}");
    assert_eq!(now, ws, "nothing changed");
}

#[test]
fn comparing_a_board_looks_at_that_board_only() {
    let (mut ws, project, cellar) = manor_with_cellar();
    let version = board_snapshot(&ws, cellar).unwrap();
    note(&mut ws, project, "somewhere else");
    note(&mut ws, cellar, "more barrels");
    let diff = compare_board(&version, &ws, cellar);
    assert_eq!(diff.items_added.len(), 1);
    assert_eq!(diff.items_added[0].board, cellar);
    assert!(diff.boards_added.is_empty() && diff.boards_removed.is_empty());
}

#[test]
fn restore_with_a_board_and_no_item_restores_the_board() {
    let (mut ws, project, _) = manor_with_cellar();
    let version = board_snapshot(&ws, project).unwrap();
    let extra = note(&mut ws, project, "later");
    let request = VersionRestore { board: Some(project), ..restore_nothing() };
    restore(&mut ws, &version, &request).unwrap();
    assert!(ws.board(project).unwrap().doc.item(extra).is_none());
    let nothing = restore_nothing();
    assert!(restore(&mut ws, &version, &nothing).is_err());
}
fn duplicate_request(project: Option<BoardId>, board: Option<BoardId>, name: &str) -> VersionRestore {
    VersionRestore { project, board, duplicate_as: Some(name.to_owned()), ..restore_nothing() }
}

#[test]
fn a_version_of_a_board_duplicates_as_a_new_board_next_to_it_and_changes_nothing_else() {
    let (mut ws, project, cellar) = manor_with_cellar();
    let version = board_snapshot(&ws, cellar).unwrap();
    let later = note(&mut ws, cellar, "added after the version");
    let before = ws.board(cellar).unwrap().doc.clone();
    let copies = restore(&mut ws, &version, &duplicate_request(None, Some(cellar), "Cellar, Tuesday")).unwrap();
    let [copy] = copies[..] else { panic!("one new board, got {copies:?}") };
    assert_ne!(copy, cellar);
    let new_board = ws.board(copy).unwrap();
    assert_eq!((new_board.name.as_str(), new_board.parent), ("Cellar, Tuesday", Some(project)));
    assert_eq!(new_board.doc.items.len(), 1, "what the version held: one note");
    assert!(new_board.doc.item(later).is_none());
    assert_eq!(ws.board(cellar).unwrap().doc, before, "the current board is untouched");
    let cards = &ws.board(project).unwrap().doc.items;
    let has_card = |board: BoardId| cards.iter().any(|item| item.kind == ItemKind::BoardRef { board });
    assert!(has_card(copy), "the new board has its card on the parent");
}

#[test]
fn a_board_duplicate_without_a_name_says_it_is_an_earlier_version_and_a_deleted_board_is_refused() {
    let (mut ws, _, cellar) = manor_with_cellar();
    let version = board_snapshot(&ws, cellar).unwrap();
    let copy = restore(&mut ws, &version, &duplicate_request(None, Some(cellar), " ")).unwrap()[0];
    assert_eq!(ws.board(copy).unwrap().name, "Cellar (earlier version)");
    ws.boards.remove(&cellar);
    assert!(restore(&mut ws, &version, &duplicate_request(None, Some(cellar), "x")).is_err());
}

#[test]
fn a_version_of_a_project_duplicates_as_a_new_project_with_fresh_board_ids() {
    let (mut ws, project, cellar) = manor_with_cellar();
    let version = ws.clone();
    note(&mut ws, cellar, "later");
    let boards_before = ws.boards.len();
    let copies = restore(&mut ws, &version, &duplicate_request(Some(project), None, "Manor, before")).unwrap();
    assert_eq!(copies.len(), 2, "the project and the cellar");
    assert_eq!(ws.boards.len(), boards_before + 2);
    assert!(copies.iter().all(|id| *id != project && *id != cellar), "ids are fresh");
    assert_eq!(ws.projects, vec![project, copies[0]], "right after the original");
    assert_eq!(ws.board(copies[0]).unwrap().name, "Manor, before");
    let new_cellar = ws.children(copies[0]).into_iter().next().unwrap();
    assert_eq!(ws.board(new_cellar).unwrap().doc.items.len(), 1, "the cellar as the version had it");
    assert_eq!(ws.board(cellar).unwrap().doc.items.len(), 2, "the current cellar keeps its later note");
}

#[test]
fn duplicating_refuses_an_item_a_one_board_version_of_a_project_and_a_missing_project() {
    let (mut ws, project, cellar) = manor_with_cellar();
    let item = note(&mut ws, cellar, "x");
    let board_version = board_snapshot(&ws, project).unwrap();
    let mut with_item = duplicate_request(None, Some(cellar), "x");
    with_item.item = Some(item);
    assert!(restore(&mut ws, &board_version, &with_item).is_err());
    let error = restore(&mut ws, &board_version, &duplicate_request(Some(project), None, "x")).unwrap_err();
    assert!(error.0.contains("one board only"), "{error}");
    assert!(restore(&mut ws, &board_version, &duplicate_request(Some(9_999), None, "x")).is_err());
    assert!(restore(&mut ws, &board_version, &duplicate_request(None, None, "x")).is_err());
}

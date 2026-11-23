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
    let request = VersionRestore { version: VersionId(1), project: None, board: Some(project), item: Some(item) };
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

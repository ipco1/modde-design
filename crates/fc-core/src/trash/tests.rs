use super::*;
use crate::command::{self, BoardCreate, BoardDelete, Command, ItemCreate, ItemsDelete, LinkCreate};
use crate::journal::{Journal, TransactionKey};
use crate::math::v2;
use crate::project_info::{ProjectCommand, ProjectUpdate};
use crate::workspace::BoardKind;

fn user_at(at_ms: u64) -> Stamp {
    Stamp::new(Author::User, at_ms)
}

fn user() -> Stamp {
    user_at(1_000)
}

fn run(ws: &mut Workspace, cmd: Command) -> Outcome {
    command::apply(ws, &cmd, &user()).unwrap()
}

fn note(ws: &mut Workspace, board: BoardId, text: &str, wall: Option<Id>) -> Id {
    let create = ItemCreate {
        board,
        kind: ItemKind::Note { text: text.into() },
        pos: Some(v2(0.0, 0.0)),
        size: None,
        name: None,
        wall,
        index: None,
    };
    run(ws, Command::ItemCreate(create)).items[0]
}

fn wall(ws: &mut Workspace, board: BoardId) -> Id {
    let create = ItemCreate {
        board,
        kind: ItemKind::Wall { title: "Refs".into() },
        pos: Some(v2(400.0, 0.0)),
        size: None,
        name: None,
        wall: None,
        index: None,
    };
    run(ws, Command::ItemCreate(create)).items[0]
}

fn child_board(ws: &mut Workspace, parent: BoardId, name: &str) -> BoardId {
    let create = BoardCreate { parent, name: name.into(), kind: BoardKind::Board, at: None, wall: None, index: None };
    run(ws, Command::BoardCreate(create)).boards[0]
}

fn delete(board: BoardId, items: Vec<Id>) -> Command {
    Command::ItemsDelete(ItemsDelete { board, items })
}

fn restore(entries: Vec<TrashId>) -> Command {
    Command::Trash(TrashCommand::Restore(TrashRestore { entries }))
}

fn doc(ws: &Workspace, board: BoardId) -> &Document {
    &ws.board(board).unwrap().doc
}

fn ids(ws: &Workspace, board: BoardId) -> Vec<Id> {
    doc(ws, board).items.iter().map(|item| item.id).collect()
}

fn setup() -> (Workspace, BoardId) {
    let mut ws = Workspace::default();
    let project = ws.add_project("Manor");
    (ws, project)
}

#[test]
fn a_deleted_note_goes_to_the_trash_and_comes_back_with_its_id_place_and_links() {
    let (mut ws, board) = setup();
    let first = note(&mut ws, board, "first", None);
    let doomed = note(&mut ws, board, "Buy candles", None);
    let last = note(&mut ws, board, "last", None);
    run(&mut ws, Command::LinkCreate(LinkCreate { board, from: first, to: doomed, label: None }));
    let before = doc(&ws, board).clone();

    run(&mut ws, delete(board, vec![doomed]));
    assert_eq!(ids(&ws, board), vec![first, last]);
    assert!(doc(&ws, board).links.is_empty(), "the link went with the note");
    let rows = list(&ws, &TrashListArgs::default());
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].label, "Note “Buy candles”");
    assert_eq!(rows[0].restores_to, RestoreTarget::OriginalPlace);

    let outcome = run(&mut ws, restore(vec![rows[0].entry]));
    assert_eq!(outcome.items, vec![doomed]);
    assert_eq!(doc(&ws, board).items, before.items, "same id, same place in the draw order");
    assert_eq!(doc(&ws, board).links, before.links);
    assert!(ws.trash.is_empty());
}

#[test]
fn a_deleted_wall_takes_its_cards_and_restores_them_stacked_in_order() {
    let (mut ws, board) = setup();
    let column = wall(&mut ws, board);
    let top = note(&mut ws, board, "top", Some(column));
    let bottom = note(&mut ws, board, "bottom", Some(column));
    run(&mut ws, delete(board, vec![column]));
    assert!(doc(&ws, board).items.is_empty());
    assert_eq!(list(&ws, &TrashListArgs::default())[0].label, "Wall “Refs”");

    let entry = ws.trash[0].id;
    run(&mut ws, restore(vec![entry]));
    assert_eq!(wall::children(doc(&ws, board), column), vec![top, bottom]);
}

#[test]
fn a_drawing_stuck_to_a_card_is_deleted_with_it_and_comes_back_with_undo_and_with_restore() {
    let (mut ws, board) = setup();
    let card = note(&mut ws, board, "Ghost", None);
    let stuck = crate::kinds::Drawing { attached_to: Some(card), ..Default::default() };
    let create = ItemCreate {
        board,
        kind: ItemKind::Drawing(stuck),
        pos: Some(v2(0.0, 0.0)),
        size: Some(v2(40.0, 40.0)),
        name: None,
        wall: None,
        index: None,
    };
    let drawing = run(&mut ws, Command::ItemCreate(create)).items[0];
    let mut journal = Journal::new(&ws);
    journal.apply(&mut ws, &delete(board, vec![card]), &user(), TransactionKey::Gesture).unwrap();
    journal.settle(&ws);
    assert!(ids(&ws, board).is_empty(), "the drawing went with its card");
    assert_eq!(ws.trash.len(), 1, "one trash entry holds both");

    journal.undo(&mut ws);
    assert_eq!(ids(&ws, board), vec![card, drawing]);

    run(&mut ws, delete(board, vec![card]));
    let entry = ws.trash[0].id;
    run(&mut ws, restore(vec![entry]));
    assert_eq!(ids(&ws, board), vec![card, drawing]);
    let ItemKind::Drawing(back) = &doc(&ws, board).item(drawing).unwrap().kind else { panic!("not a drawing") };
    assert_eq!(back.attached_to, Some(card), "still stuck to the card");
}

#[test]
fn a_card_restored_into_a_wall_that_was_deleted_since_lands_loose() {
    let (mut ws, board) = setup();
    let column = wall(&mut ws, board);
    let card = note(&mut ws, board, "card", Some(column));
    run(&mut ws, delete(board, vec![card]));
    run(&mut ws, delete(board, vec![column]));
    let card_entry = ws.trash[0].id;
    run(&mut ws, restore(vec![card_entry]));
    assert_eq!(doc(&ws, board).item(card).unwrap().parent, None);
}

#[test]
fn deleting_a_board_card_trashes_the_board_with_everything_inside() {
    let (mut ws, project) = setup();
    let cellar = child_board(&mut ws, project, "Cellar");
    let crypt = child_board(&mut ws, cellar, "Crypt");
    note(&mut ws, crypt, "bones", None);
    run(&mut ws, Command::BoardDelete(BoardDelete { board: cellar }));
    assert!(ws.board(cellar).is_none() && ws.board(crypt).is_none());
    let row = &list(&ws, &TrashListArgs::default())[0];
    assert_eq!(row.kind, TrashKind::Board);
    assert_eq!(row.label, "Board “Cellar”");
    assert_eq!(row.item_count, 3, "the card, the crypt's card and the note");

    let outcome = run(&mut ws, restore(vec![row.entry]));
    assert_eq!(outcome.boards, vec![cellar, crypt]);
    assert_eq!(ws.children(project), vec![cellar]);
    assert_eq!(ws.path(crypt), vec![project, cellar, crypt]);
    assert_eq!(doc(&ws, crypt).items.len(), 1);
}

#[test]
fn items_whose_board_is_gone_restore_to_the_project_root_tray() {
    let (mut ws, project) = setup();
    let cellar = child_board(&mut ws, project, "Cellar");
    let bones = note(&mut ws, cellar, "bones", None);
    run(&mut ws, delete(cellar, vec![bones]));
    run(&mut ws, Command::BoardDelete(BoardDelete { board: cellar }));
    let bones_entry = ws.trash[0].id;
    assert_eq!(list(&ws, &TrashListArgs::default())[1].restores_to, RestoreTarget::ProjectRoot);

    let outcome = run(&mut ws, restore(vec![bones_entry]));
    let tray = &doc(&ws, project).tray;
    let restored = tray.items.iter().find(|item| item.id == outcome.items[0]).unwrap();
    assert_eq!(restored.kind, ItemKind::Note { text: "bones".into() }, "it waits in the root board's tray");
}

fn tray_delete(board: BoardId, items: Vec<Id>) -> Command {
    Command::Tray(crate::tray::TrayCommand::Delete(crate::tray::TrayDelete { board, items }))
}

fn send_to_tray(board: BoardId, items: Vec<Id>) -> Command {
    Command::Tray(crate::tray::TrayCommand::Send(crate::tray::TraySend { board, items }))
}

#[test]
fn tray_entries_whose_board_is_gone_restore_to_the_project_root_tray_with_new_ids() {
    let (mut ws, project) = setup();
    let cellar = child_board(&mut ws, project, "Cellar");
    let bones = note(&mut ws, cellar, "bones", None);
    run(&mut ws, send_to_tray(cellar, vec![bones]));
    run(&mut ws, tray_delete(cellar, vec![bones]));
    run(&mut ws, Command::BoardDelete(BoardDelete { board: cellar }));
    let bones_entry = ws.trash.iter().find(|entry| matches!(&entry.content, Trashed::Items(items) if items.from_tray));
    let bones_entry = bones_entry.expect("the tray delete has its own entry").id;

    let outcome = run(&mut ws, restore(vec![bones_entry]));

    let tray = &doc(&ws, project).tray;
    assert_eq!(tray.items.len(), 1);
    assert_eq!(tray.items[0].kind, ItemKind::Note { text: "bones".into() });
    assert_eq!(outcome.items, vec![tray.items[0].id]);
}

#[test]
fn a_tray_entry_whose_id_came_back_some_other_way_is_restored_as_a_copy_in_the_tray() {
    let (mut ws, board) = setup();
    let fog = note(&mut ws, board, "fog", None);
    run(&mut ws, send_to_tray(board, vec![fog]));
    let on_canvas = ws.board(board).unwrap().doc.tray.items[0].clone();
    run(&mut ws, tray_delete(board, vec![fog]));
    // An older file can hold the same id on the canvas again.
    ws.board_mut(board).unwrap().doc.items.push(on_canvas);

    let entry = ws.trash[0].id;
    run(&mut ws, restore(vec![entry]));

    let tray = &doc(&ws, board).tray;
    assert_eq!(tray.items.len(), 1, "it waits in the tray");
    assert_ne!(tray.items[0].id, fog, "under a new id, so it clashes with nothing");
    assert_eq!(doc(&ws, board).items.len(), 1, "the one on the canvas is untouched");
}

#[test]
fn a_deleted_tray_card_comes_back_without_the_wall_that_was_deleted_on_its_own() {
    let (mut ws, board) = setup();
    let column = wall(&mut ws, board);
    let card = note(&mut ws, board, "top", Some(column));
    run(&mut ws, send_to_tray(board, vec![column]));
    run(&mut ws, tray_delete(board, vec![card]));
    run(&mut ws, tray_delete(board, vec![column]));
    let (card_entry, wall_entry) = (ws.trash[0].id, ws.trash[1].id);

    run(&mut ws, restore(vec![card_entry]));

    let restored = &doc(&ws, board).tray.items;
    assert_eq!(restored.len(), 1);
    assert_eq!(restored[0].parent, None, "its wall is still in the trash, so it stands alone");
    run(&mut ws, restore(vec![wall_entry]));
    assert_eq!(doc(&ws, board).tray.items.len(), 2);
}

#[test]
fn a_board_whose_parent_is_gone_comes_back_inside_the_project_root() {
    let (mut ws, project) = setup();
    let cellar = child_board(&mut ws, project, "Cellar");
    let crypt = child_board(&mut ws, cellar, "Crypt");
    run(&mut ws, Command::BoardDelete(BoardDelete { board: crypt }));
    run(&mut ws, Command::BoardDelete(BoardDelete { board: cellar }));
    let entry = ws.trash[0].id;
    run(&mut ws, restore(vec![entry]));
    assert_eq!(ws.path(crypt), vec![project, crypt]);
    assert_eq!(ws.children(project), vec![crypt]);
}

#[test]
fn a_deleted_project_comes_back_at_its_place_in_the_sidebar() {
    let mut ws = Workspace::default();
    let first = ws.add_project("First");
    let manor = ws.add_project("Manor");
    let last = ws.add_project("Last");
    let cellar = child_board(&mut ws, manor, "Cellar");
    run(&mut ws, Command::BoardDelete(BoardDelete { board: manor }));
    assert_eq!(ws.projects, vec![first, last]);
    assert!(ws.board(cellar).is_none());
    let row = &list(&ws, &TrashListArgs::default())[0];
    assert_eq!((row.kind, row.label.as_str(), row.project), (TrashKind::Project, "Project “Manor”", manor));

    run(&mut ws, restore(vec![row.entry]));
    assert_eq!(ws.projects, vec![first, manor, last]);
    assert_eq!(ws.path(cellar), vec![manor, cellar]);
}

#[test]
fn items_of_a_deleted_project_need_the_project_back_first() {
    let (mut ws, project) = setup();
    let other = ws.add_project("Other");
    let cellar = child_board(&mut ws, project, "Cellar");
    let bones = note(&mut ws, cellar, "bones", None);
    run(&mut ws, delete(cellar, vec![bones]));
    run(&mut ws, Command::BoardDelete(BoardDelete { board: project }));
    assert_eq!(list(&ws, &TrashListArgs::default())[1].restores_to, RestoreTarget::NeedsProject);
    let entry = ws.trash[0].id;
    let error = command::apply(&mut ws, &restore(vec![entry]), &user()).unwrap_err();
    assert!(error.0.contains("restore it from the trash first"), "{error}");
    assert_eq!(ws.trash.len(), 2, "nothing changed");
    assert_eq!(ws.projects, vec![other]);
}

#[test]
fn restoring_keeps_who_created_the_board_and_stamps_where_it_landed() {
    let (mut ws, project) = setup();
    let cellar = child_board(&mut ws, project, "Cellar");
    run(&mut ws, Command::BoardDelete(BoardDelete { board: cellar }));
    let entry = ws.trash[0].id;
    command::apply(&mut ws, &restore(vec![entry]), &user_at(9_000)).unwrap();
    assert_eq!(ws.board(cellar).unwrap().created, Some(user()));
    assert_eq!(ws.board(project).unwrap().changed, Some(user_at(9_000)));
}

#[test]
fn tabs_split_what_i_deleted_from_what_agents_deleted_and_empty_follows_the_tab() {
    let (mut ws, board) = setup();
    let mine = note(&mut ws, board, "mine", None);
    let theirs = note(&mut ws, board, "theirs", None);
    run(&mut ws, delete(board, vec![mine]));
    let agent = Stamp::new(Author::Agent { client: "kiro".into() }, 2_000);
    command::apply(&mut ws, &delete(board, vec![theirs]), &agent).unwrap();
    let by_me = TrashListArgs { deleted_by: Some(DeletedBy::Me), ..Default::default() };
    let by_others = TrashListArgs { deleted_by: Some(DeletedBy::Others), ..Default::default() };
    assert_eq!(list(&ws, &by_me)[0].label, "Note “mine”");
    assert_eq!(list(&ws, &by_others)[0].label, "Note “theirs”");

    let empty = TrashEmpty { project: Some(board), deleted_by: Some(DeletedBy::Others) };
    run(&mut ws, Command::Trash(TrashCommand::Empty(empty)));
    assert_eq!(list(&ws, &TrashListArgs::default()).len(), 1);
    assert_eq!(list(&ws, &by_others).len(), 0);
}

#[test]
fn delete_forever_removes_only_the_given_entries_and_refuses_unknown_ones() {
    let (mut ws, board) = setup();
    let a = note(&mut ws, board, "a", None);
    let b = note(&mut ws, board, "b", None);
    run(&mut ws, delete(board, vec![a]));
    run(&mut ws, delete(board, vec![b]));
    let first = ws.trash[0].id;
    run(&mut ws, Command::Trash(TrashCommand::Delete(TrashDelete { entries: vec![first] })));
    assert_eq!(ws.trash.len(), 1);
    let unknown = Command::Trash(TrashCommand::Delete(TrashDelete { entries: vec![first] }));
    assert!(command::apply(&mut ws, &unknown, &user()).is_err());
}

#[test]
fn entries_expire_after_their_projects_retention() {
    let (mut ws, board) = setup();
    let a = note(&mut ws, board, "a", None);
    command::apply(&mut ws, &delete(board, vec![a]), &user_at(0)).unwrap();
    let entry = &ws.trash[0];
    assert_eq!(expires_at_ms(&ws, entry), u64::from(DEFAULT_RETENTION_DAYS) * DAY_MS);
    assert_eq!(expire(&mut ws, 29 * DAY_MS), 0);

    let update = ProjectUpdate { trash_retention_days: Some(7), project: board, ..Default::default() };
    run(&mut ws, Command::Project(ProjectCommand::Update(update)));
    assert_eq!(expire(&mut ws, 7 * DAY_MS), 1);
    assert!(ws.trash.is_empty());
}

#[test]
fn a_retention_outside_one_day_to_ten_years_is_refused() {
    let (mut ws, board) = setup();
    for days in [0, MAX_RETENTION_DAYS + 1] {
        let update = ProjectUpdate { trash_retention_days: Some(days), project: board, ..Default::default() };
        assert!(command::apply(&mut ws, &Command::Project(ProjectCommand::Update(update)), &user()).is_err());
    }
}

#[test]
fn the_trash_drops_its_oldest_entries_past_its_item_budget_but_keeps_the_newest() {
    let (mut ws, board) = setup();
    for text in ["a", "b", "c"] {
        let item = note(&mut ws, board, text, None);
        run(&mut ws, delete(board, vec![item]));
    }
    keep_within_budget(&mut ws.trash, 2);
    let labels: Vec<String> = list(&ws, &TrashListArgs::default()).into_iter().map(|row| row.label).collect();
    assert_eq!(labels, ["Note “c”", "Note “b”"]);
    keep_within_budget(&mut ws.trash, 0);
    assert_eq!(ws.trash.len(), 1);
}

#[test]
fn undoing_a_delete_takes_the_entry_back_out_of_the_trash() {
    let (mut ws, board) = setup();
    let item = note(&mut ws, board, "a", None);
    let mut journal = Journal::new(&ws);
    journal.apply(&mut ws, &delete(board, vec![item]), &user(), TransactionKey::Gesture).unwrap();
    journal.settle(&ws);
    assert_eq!(ws.trash.len(), 1);
    journal.undo(&mut ws);
    assert!(ws.trash.is_empty());
    assert_eq!(ids(&ws, board), vec![item]);
}

#[test]
fn a_trash_survives_saving_and_loading() {
    let (mut ws, board) = setup();
    let item = note(&mut ws, board, "a", None);
    let now = crate::author::unix_ms_now();
    command::apply(&mut ws, &delete(board, vec![item]), &user_at(now)).unwrap();
    let back = Workspace::from_json(&ws.to_json()).unwrap();
    assert_eq!(back.trash, ws.trash);
}

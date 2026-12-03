use super::*;
use crate::command::{ItemCreate, ItemPos, ItemsMove, ProjectCreate};
use crate::math::{V2, v2};
use crate::model::{Id, ItemKind};
use crate::workspace::BoardId;

fn setup() -> (Workspace, BoardId, Journal) {
    let mut ws = Workspace::default();
    let board = ws.add_project("Manor");
    let journal = Journal::new(&ws);
    (ws, board, journal)
}

fn note(board: BoardId, text: &str) -> Command {
    Command::ItemCreate(ItemCreate {
        board,
        kind: ItemKind::Note { text: text.into() },
        pos: Some(V2::ZERO),
        size: None,
        name: None,
        wall: None,
        index: None,
    })
}

fn move_to(board: BoardId, item: Id, x: f32) -> Command {
    Command::ItemsMove(ItemsMove { board, moves: vec![ItemPos { item, pos: v2(x, 0.0) }], time: 0.0, record: false })
}

fn agent(turn: u64) -> (Stamp, TransactionKey) {
    (Stamp::new(Author::Agent { client: "kiro".into() }, 1_000 + turn), TransactionKey::AgentTurn { turn })
}

fn user() -> Stamp {
    Stamp::new(Author::User, 500)
}

fn note_count(ws: &Workspace, board: BoardId) -> usize {
    ws.board(board).unwrap().doc.items.len()
}

#[test]
fn a_gesture_of_several_commands_undoes_at_once() {
    let (mut ws, board, mut journal) = setup();
    let item = journal.apply(&mut ws, &note(board, "a"), &user(), TransactionKey::Gesture).unwrap().items[0];
    journal.settle(&ws);
    for x in [10.0, 20.0, 30.0] {
        journal.apply(&mut ws, &move_to(board, item, x), &user(), TransactionKey::Gesture).unwrap();
    }
    journal.settle(&ws);
    assert!(journal.undo(&mut ws));
    assert_eq!(ws.board(board).unwrap().doc.item(item).unwrap().transform.pos, V2::ZERO, "the whole drag");
    assert!(journal.undo(&mut ws));
    assert_eq!(note_count(&ws, board), 0);
}

#[test]
fn an_agent_turn_undoes_at_once_and_survives_settle() {
    let (mut ws, board, mut journal) = setup();
    let (stamp, turn) = agent(1);
    for text in ["a", "b", "c"] {
        journal.apply(&mut ws, &note(board, text), &stamp, turn).unwrap();
        assert!(!journal.settle(&ws), "the app being at rest doesn't close an agent turn");
    }
    let (next_stamp, next_turn) = agent(2);
    journal.apply(&mut ws, &note(board, "d"), &next_stamp, next_turn).unwrap();
    assert!(journal.undo(&mut ws));
    assert_eq!(note_count(&ws, board), 3, "turn 2 undone");
    assert!(journal.undo(&mut ws));
    assert_eq!(note_count(&ws, board), 0, "turn 1 undone in one step");
    assert!(journal.redo(&mut ws));
    assert_eq!(note_count(&ws, board), 3);
}

#[test]
fn a_user_edit_closes_the_agent_turn() {
    let (mut ws, board, mut journal) = setup();
    let (stamp, turn) = agent(1);
    journal.apply(&mut ws, &note(board, "agent"), &stamp, turn).unwrap();
    journal.apply(&mut ws, &note(board, "user"), &user(), TransactionKey::Gesture).unwrap();
    journal.settle(&ws);
    journal.undo(&mut ws);
    assert_eq!(note_count(&ws, board), 1, "only the user's note is undone");
    let ops: Vec<_> = journal.operations().collect();
    assert_ne!(ops[0].transaction, ops[1].transaction);
    assert_eq!(ops[0].stamp.by, Author::Agent { client: "kiro".into() });
}

#[test]
fn end_turn_closes_the_turn_so_the_same_number_starts_a_new_one() {
    let (mut ws, board, mut journal) = setup();
    let (stamp, turn) = agent(1);
    journal.apply(&mut ws, &note(board, "a"), &stamp, turn).unwrap();
    assert!(journal.end_turn(&ws));
    journal.apply(&mut ws, &note(board, "b"), &stamp, turn).unwrap();
    journal.undo(&mut ws);
    assert_eq!(note_count(&ws, board), 1);
}

#[test]
fn apply_all_is_all_or_nothing() {
    let (mut ws, board, mut journal) = setup();
    let bad = Command::ItemCreate(ItemCreate {
        board: 99,
        ..match note(board, "x") {
            Command::ItemCreate(create) => create,
            _ => unreachable!(),
        }
    });
    let before = ws.clone();
    assert!(journal.apply_all(&mut ws, &[note(board, "a"), bad], &user(), TransactionKey::Gesture).is_err());
    assert_eq!(ws, before);
    assert_eq!(journal.operations().count(), 0);
    let outcomes = journal.apply_all(&mut ws, &[note(board, "a"), note(board, "b")], &user(), TransactionKey::Gesture);
    assert_eq!(outcomes.unwrap().len(), 2);
    assert_eq!(journal.operations().count(), 2);
}

#[test]
fn a_failed_command_leaves_no_empty_transaction_open_and_no_undo() {
    let (mut ws, board, mut journal) = setup();
    let before = ws.clone();
    let missing_board = note(board + 100, "x");
    assert!(journal.apply(&mut ws, &missing_board, &user(), TransactionKey::Gesture).is_err());
    assert_eq!(ws, before);
    assert_eq!(journal.open_transaction(), None, "no empty transaction is left open");
    assert!(!journal.can_undo(), "nothing happened, so Undo stays off");
    assert!(journal.history().is_empty());

    // The failed attempt didn't use up a transaction id.
    journal.apply(&mut ws, &note(board, "a"), &user(), TransactionKey::Gesture).unwrap();
    assert_eq!(journal.history()[0].info.transaction, TransactionId(1));
}

#[test]
fn a_failed_command_leaves_the_transaction_that_was_already_open_as_it_was() {
    let (mut ws, board, mut journal) = setup();
    let (stamp, turn) = agent(1);
    journal.apply(&mut ws, &note(board, "a"), &stamp, turn).unwrap();
    let open = journal.open_transaction();

    assert!(journal.apply(&mut ws, &note(board + 100, "x"), &stamp, turn).is_err());

    assert_eq!(journal.open_transaction(), open);
    assert_eq!(journal.open_operation_count(), 1, "the failed command joined nothing");
    assert_eq!(journal.operations().count(), 1);
    assert!(journal.undo(&mut ws));
    assert_eq!(note_count(&ws, board), 0, "the turn still undoes whole");
}

#[test]
fn a_refused_command_of_someone_else_still_closes_the_open_gesture_and_opens_nothing() {
    let (mut ws, board, mut journal) = setup();
    journal.apply(&mut ws, &note(board, "mine"), &user(), TransactionKey::Gesture).unwrap();
    let (stamp, turn) = agent(1);

    assert!(journal.apply(&mut ws, &note(board + 100, "x"), &stamp, turn).is_err());

    assert_eq!(journal.open_transaction(), None, "the gesture is closed and the refusal opened no turn");
    assert_eq!(journal.history().len(), 1, "the user's gesture is one finished step");
    assert!(journal.can_undo_own(&Author::User));
    assert!(!journal.can_undo_own(&stamp.by), "the agent has nothing to undo");
}

#[test]
fn a_failed_change_that_is_not_a_command_leaves_no_empty_transaction_either() {
    let (mut ws, _, mut journal) = setup();
    let refused = |_: &mut Workspace| -> Result<(), CommandError> { Err(CommandError("no such version".into())) };
    let (stamp, turn) = agent(1);
    assert!(journal.apply_change(&mut ws, "version_restore", &stamp, turn, refused).is_err());
    assert_eq!(journal.open_transaction(), None);
    assert!(!journal.can_undo());
}

#[test]
fn the_log_keeps_the_newest_operations_within_its_budget() {
    let mut ws = Workspace::default();
    let mut journal = Journal::with_budget(&ws, LogBudget { operations: 3, bytes: usize::MAX });
    for index in 0..5 {
        let create = Command::ProjectCreate(ProjectCreate { name: format!("P{index}") });
        journal.apply(&mut ws, &create, &user(), TransactionKey::Gesture).unwrap();
    }
    let ids: Vec<u64> = journal.operations().map(|op| op.id.0).collect();
    assert_eq!(ids, [3, 4, 5]);

    let mut small = Journal::with_budget(&ws, LogBudget { operations: 100, bytes: 1 });
    let create = Command::ProjectCreate(ProjectCreate { name: "Huge".into() });
    small.apply(&mut ws, &create, &user(), TransactionKey::Gesture).unwrap();
    small.apply(&mut ws, &create, &user(), TransactionKey::Gesture).unwrap();
    assert_eq!(small.operations().count(), 1, "the newest stays even over the byte budget");
}

#[test]
fn undo_with_nothing_to_undo_changes_nothing() {
    let (mut ws, _, mut journal) = setup();
    let before = ws.clone();
    assert!(!journal.undo(&mut ws));
    assert!(!journal.redo(&mut ws));
    assert_eq!(ws, before);
}

// ------------------------------------------------------------------ undo per author (DR11.1, DR11.2)

fn kiro() -> Author {
    Author::Agent { client: "kiro".into() }
}

fn text_of(ws: &Workspace, board: BoardId, item: Id) -> Option<String> {
    match &ws.board(board)?.doc.item(item)?.kind {
        ItemKind::Note { text } => Some(text.clone()),
        _ => None,
    }
}

fn edit(board: BoardId, item: Id, text: &str) -> Command {
    Command::ItemUpdate(crate::command::ItemUpdate { board, item, text: Some(text.into()), ..Default::default() })
}

#[test]
fn the_users_undo_reverts_their_own_step_and_leaves_a_later_agent_turn() {
    let (mut ws, board, mut journal) = setup();
    let mine = journal.apply(&mut ws, &note(board, "mine"), &user(), TransactionKey::Gesture).unwrap().items[0];
    journal.settle(&ws);
    let (stamp, turn) = agent(1);
    let theirs = journal.apply(&mut ws, &note(board, "theirs"), &stamp, turn).unwrap().items[0];

    let report = journal.undo_own(&mut ws, &Author::User);
    assert_eq!(report.author, Some(Author::User));
    assert!(report.kept.is_empty());
    assert_eq!(text_of(&ws, board, mine), None);
    assert_eq!(text_of(&ws, board, theirs).as_deref(), Some("theirs"), "the agent's note stays");
    assert!(!journal.can_undo_own(&Author::User));
    assert!(journal.can_undo_own(&kiro()));

    journal.redo_own(&mut ws, &Author::User);
    assert_eq!(text_of(&ws, board, mine).as_deref(), Some("mine"));
}

#[test]
fn an_agent_turn_undoes_after_user_edits_and_reports_what_the_user_changed() {
    let (mut ws, board, mut journal) = setup();
    let (stamp, turn) = agent(1);
    let mut made = Vec::new();
    for text in ["a", "b", "c"] {
        made.push(journal.apply(&mut ws, &note(board, text), &stamp, turn).unwrap().items[0]);
    }
    journal.end_turn(&ws);
    let turn_id = journal.steps().last().unwrap().info.transaction;
    journal.apply(&mut ws, &edit(board, made[1], "the user's words"), &user(), TransactionKey::Gesture).unwrap();
    let own = journal.apply(&mut ws, &note(board, "user"), &user(), TransactionKey::Gesture).unwrap().items[0];
    journal.settle(&ws);

    let report = journal.undo_transaction(&mut ws, turn_id, &Author::User).unwrap();
    assert_eq!(report.author, Some(kiro()));
    assert_eq!(report.kept.len(), 1, "{report:?}");
    assert_eq!(report.kept[0].item, Some(made[1]));
    assert!(report.kept[0].reason.contains("changed later"), "{}", report.kept[0].reason);
    assert_eq!(text_of(&ws, board, made[0]), None);
    assert_eq!(text_of(&ws, board, made[1]).as_deref(), Some("the user's words"));
    assert_eq!(text_of(&ws, board, own).as_deref(), Some("user"));

    journal.redo_own(&mut ws, &Author::User);
    assert_eq!(text_of(&ws, board, made[0]).as_deref(), Some("a"), "the user's redo brings the turn back");
}

#[test]
fn undoing_a_turn_keeps_a_wall_the_user_put_a_card_in_since() {
    let (mut ws, board, mut journal) = setup();
    let (stamp, turn) = agent(1);
    let wall = Command::ItemCreate(ItemCreate {
        board,
        kind: ItemKind::Wall { title: "Refs".into() },
        pos: Some(V2::ZERO),
        size: None,
        name: None,
        wall: None,
        index: None,
    });
    let wall = journal.apply(&mut ws, &wall, &stamp, turn).unwrap().items[0];
    journal.end_turn(&ws);
    let turn_id = journal.steps().last().unwrap().info.transaction;
    let card = Command::ItemCreate(ItemCreate {
        wall: Some(wall),
        ..match note(board, "mine") {
            Command::ItemCreate(create) => create,
            _ => unreachable!(),
        }
    });
    journal.apply(&mut ws, &card, &user(), TransactionKey::Gesture).unwrap();
    journal.settle(&ws);

    let report = journal.undo_transaction(&mut ws, turn_id, &Author::User).unwrap();
    assert!(ws.board(board).unwrap().doc.item(wall).is_some(), "the wall stays");
    assert!(report.kept[0].reason.contains("cards were put in it"), "{report:?}");
}

#[test]
fn undoing_a_move_after_the_agent_added_a_card_keeps_the_card_and_moves_back() {
    let (mut ws, board, mut journal) = setup();
    let item = journal.apply(&mut ws, &note(board, "a"), &user(), TransactionKey::Gesture).unwrap().items[0];
    journal.settle(&ws);
    journal.apply(&mut ws, &move_to(board, item, 300.0), &user(), TransactionKey::Gesture).unwrap();
    journal.settle(&ws);
    let (stamp, turn) = agent(1);
    let theirs = journal.apply(&mut ws, &note(board, "theirs"), &stamp, turn).unwrap().items[0];
    journal.end_turn(&ws);

    journal.undo_own(&mut ws, &Author::User);
    let doc = &ws.board(board).unwrap().doc;
    assert_eq!(doc.item(item).unwrap().transform.pos, V2::ZERO);
    assert!(doc.item(theirs).is_some());
}

#[test]
fn undoing_a_reorder_puts_the_draw_order_back() {
    let (mut ws, board, mut journal) = setup();
    let first = journal.apply(&mut ws, &note(board, "a"), &user(), TransactionKey::Gesture).unwrap().items[0];
    let second = journal.apply(&mut ws, &note(board, "b"), &user(), TransactionKey::Gesture).unwrap().items[0];
    journal.settle(&ws);
    let reorder = Command::ItemsReorder(crate::command::ItemsReorder {
        board,
        items: vec![first],
        to: crate::command::Order::Front,
    });
    journal.apply(&mut ws, &reorder, &user(), TransactionKey::Gesture).unwrap();
    journal.settle(&ws);
    let order = |ws: &Workspace| ws.board(board).unwrap().doc.items.iter().map(|item| item.id).collect::<Vec<_>>();
    assert_eq!(order(&ws), vec![second, first]);
    journal.undo_own(&mut ws, &Author::User);
    assert_eq!(order(&ws), vec![first, second]);
}

#[test]
fn a_new_step_ends_only_its_own_authors_redo() {
    let (mut ws, board, mut journal) = setup();
    journal.apply(&mut ws, &note(board, "mine"), &user(), TransactionKey::Gesture).unwrap();
    journal.settle(&ws);
    journal.undo_own(&mut ws, &Author::User);
    let (stamp, turn) = agent(1);
    journal.apply(&mut ws, &note(board, "theirs"), &stamp, turn).unwrap();
    journal.end_turn(&ws);
    assert!(journal.can_redo_own(&Author::User), "an agent's change doesn't end the user's redo");
    journal.apply(&mut ws, &note(board, "again"), &user(), TransactionKey::Gesture).unwrap();
    journal.settle(&ws);
    assert!(!journal.can_redo_own(&Author::User));
}

#[test]
fn the_steps_keep_the_newest_within_their_budget() {
    let mut ws = Workspace::default();
    let board = ws.add_project("Manor");
    let budget = UndoBudget { steps: 2, weight: usize::MAX };
    let mut journal = Journal::new(&ws).with_undo_budget(budget);
    for text in ["a", "b", "c"] {
        journal.apply(&mut ws, &note(board, text), &user(), TransactionKey::Gesture).unwrap();
        journal.settle(&ws);
    }
    assert_eq!(journal.steps().count(), 2);
    assert!(journal.undo(&mut ws));
    assert!(journal.undo(&mut ws));
    assert!(!journal.undo(&mut ws), "the oldest step was dropped");
    assert_eq!(note_count(&ws, board), 1);

    let light = UndoBudget { steps: 100, weight: 1 };
    let mut journal = Journal::new(&ws).with_undo_budget(light);
    for text in ["d", "e"] {
        journal.apply(&mut ws, &note(board, text), &user(), TransactionKey::Gesture).unwrap();
        journal.settle(&ws);
    }
    assert_eq!(journal.steps().count(), 1, "the newest stays even over the weight budget");
}

#[test]
fn the_history_lists_transactions_newest_first_with_their_commands() {
    let (mut ws, board, mut journal) = setup();
    journal.apply(&mut ws, &note(board, "a"), &user(), TransactionKey::Gesture).unwrap();
    journal.settle(&ws);
    let (stamp, turn) = agent(1);
    for text in ["b", "c"] {
        journal.apply(&mut ws, &note(board, text), &stamp, turn).unwrap();
    }
    let rows = journal.history();
    assert_eq!(rows.len(), 2);
    assert!(rows[0].is_open);
    assert_eq!(rows[0].info.author, kiro());
    assert_eq!(rows[0].info.commands, vec![CommandCount { name: "item_create".into(), count: 2 }]);
    assert_eq!(rows[1].info.author, Author::User);
    journal.undo_own(&mut ws, &kiro());
    assert!(journal.history()[0].is_undone);
}

#[test]
fn undoing_a_transaction_that_isnt_in_the_history_is_an_error() {
    let (mut ws, _, mut journal) = setup();
    assert!(journal.undo_transaction(&mut ws, TransactionId(42), &Author::User).is_err());
}

#[test]
fn undoing_a_board_delete_brings_the_board_back_and_empties_the_trash_entry() {
    let (mut ws, project, mut journal) = setup();
    let create = Command::BoardCreate(crate::command::BoardCreate {
        parent: project,
        name: "Cellar".into(),
        kind: crate::workspace::BoardKind::Board,
        at: None,
        wall: None,
        index: None,
    });
    let cellar = journal.apply(&mut ws, &create, &user(), TransactionKey::Gesture).unwrap().boards[0];
    journal.apply(&mut ws, &note(cellar, "bones"), &user(), TransactionKey::Gesture).unwrap();
    journal.settle(&ws);
    let before = ws.clone();
    let delete = Command::BoardDelete(crate::command::BoardDelete { board: cellar });
    journal.apply(&mut ws, &delete, &user(), TransactionKey::Gesture).unwrap();
    journal.settle(&ws);
    journal.undo_own(&mut ws, &Author::User);
    assert_eq!(Workspace { next_id: before.next_id, ..ws.clone() }, before, "ids only grow");
    journal.redo_own(&mut ws, &Author::User);
    assert!(ws.board(cellar).is_none());
    assert_eq!(ws.trash.len(), 1);
}

#[test]
fn undoing_a_new_project_takes_it_off_the_project_list_and_redo_puts_it_back() {
    let mut ws = Workspace::default();
    let first = ws.add_project("First");
    let mut journal = Journal::new(&ws);
    let create = Command::ProjectCreate(ProjectCreate { name: "Crypt".into() });
    let crypt = journal.apply(&mut ws, &create, &user(), TransactionKey::Gesture).unwrap().boards[0];
    journal.settle(&ws);
    journal.undo_own(&mut ws, &Author::User);
    assert_eq!(ws.projects, vec![first]);
    assert!(ws.board(crypt).is_none());
    journal.redo_own(&mut ws, &Author::User);
    assert_eq!(ws.projects, vec![first, crypt]);
}

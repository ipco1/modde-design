use super::*;
use crate::author::Author;
use crate::command::{self, BoardCreate, Command, ItemCreate, ItemUpdate, ItemsDelete};
use crate::journal::{Journal, TransactionKey};
use crate::kinds::comment::{CommentCommand, CommentStart};
use crate::math::v2;
use crate::model::{Id, ItemKind};
use crate::project_info::{ProjectColorCreate, ProjectCommand};
use crate::workspace::BoardKind;

fn stamp() -> Stamp {
    Stamp::new(Author::User, 1_000)
}

fn run(ws: &mut Workspace, cmd: Command) -> Outcome {
    command::apply(ws, &cmd, &stamp()).unwrap()
}

fn branch_op(ws: &mut Workspace, op: BranchCommand) -> Outcome {
    run(ws, Command::Branch(op))
}

fn try_branch_op(ws: &mut Workspace, op: BranchCommand) -> Result<Outcome, CommandError> {
    command::apply(ws, &Command::Branch(op), &stamp())
}

fn note(ws: &mut Workspace, board: BoardId, text: &str) -> Id {
    let create = ItemCreate {
        board,
        kind: ItemKind::Note { text: text.into() },
        pos: Some(v2(0.0, 0.0)),
        size: None,
        name: None,
        wall: None,
        index: None,
    };
    run(ws, Command::ItemCreate(create)).items[0]
}

fn edit(ws: &mut Workspace, board: BoardId, item: Id, text: &str) {
    let update = ItemUpdate { board, item, text: Some(text.into()), ..Default::default() };
    run(ws, Command::ItemUpdate(update));
}

fn delete(ws: &mut Workspace, board: BoardId, item: Id) {
    run(ws, Command::ItemsDelete(ItemsDelete { board, items: vec![item] }));
}

fn text(ws: &Workspace, board: BoardId, item: Id) -> Option<String> {
    match &ws.board(board)?.doc.item(item)?.kind {
        ItemKind::Note { text } => Some(text.clone()),
        _ => None,
    }
}

fn child_board(ws: &mut Workspace, parent: BoardId, name: &str) -> BoardId {
    let create = BoardCreate { parent, name: name.into(), kind: BoardKind::Board, at: None, wall: None, index: None };
    run(ws, Command::BoardCreate(create)).boards[0]
}

fn create_branch(ws: &mut Workspace, project: BoardId, name: &str) -> BoardId {
    let create = BranchCreate { project, name: Some(name.into()) };
    branch_op(ws, BranchCommand::Create(create)).boards[0]
}

fn merge(ws: &mut Workspace, branch: BoardId, choices: Vec<Resolution>) -> Outcome {
    branch_op(ws, BranchCommand::Merge(BranchMerge { branch, choices }))
}

fn update(ws: &mut Workspace, branch: BoardId, choices: Vec<Resolution>) -> Outcome {
    branch_op(ws, BranchCommand::Update(BranchUpdate { branch, choices }))
}

fn keep(unit: &str, keep: Choice) -> Resolution {
    Resolution { unit: unit.into(), keep }
}

fn link(ws: &Workspace, branch: BoardId) -> &BranchLink {
    ws.board(branch).unwrap().branch.as_ref().unwrap()
}

/// "Manor" with a note "bones" on its canvas and a board "Cellar" holding a note "wine".
struct Manor {
    ws: Workspace,
    main: BoardId,
    bones: Id,
    cellar: BoardId,
    wine: Id,
}

fn manor() -> Manor {
    let mut ws = Workspace::default();
    let main = ws.add_project("Manor");
    let bones = note(&mut ws, main, "bones");
    let cellar = child_board(&mut ws, main, "Cellar");
    let wine = note(&mut ws, cellar, "wine");
    Manor { ws, main, bones, cellar, wine }
}

#[test]
fn a_branch_is_a_linked_copy_that_starts_in_step_with_its_main() {
    let Manor { mut ws, main, bones, cellar, wine } = manor();
    let branch = create_branch(&mut ws, main, "Night mode");

    assert!(ws.projects.contains(&branch));
    assert_eq!(ws.board(branch).unwrap().name, "Manor \u{b7} Night mode");
    let link = link(&ws, branch);
    assert_eq!((link.main, link.name.as_str(), link.state), (main, "Night mode", BranchState::Open));
    let branch_cellar = link.ids.boards[&cellar];
    assert_ne!(branch_cellar, cellar);
    // Item ids are per board and stay as they are.
    assert_eq!(text(&ws, branch, bones).as_deref(), Some("bones"));
    assert_eq!(text(&ws, branch_cellar, wine).as_deref(), Some("wine"));
    // New ids on the branch come from a block of their own.
    assert!(ws.board(branch).unwrap().doc.next_id >= ID_SPACE);
    assert!(ws.board(main).unwrap().doc.next_id < ID_SPACE);

    let review = review(&ws, branch).unwrap();
    assert!(review.rows.is_empty(), "{:?}", review.rows);
    assert_eq!((review.ahead, review.behind, review.conflicts), (0, 0, 0));
    let listed = list(&ws, &BranchListArgs::default());
    assert_eq!(listed.len(), 1);
    assert_eq!((listed[0].branch, listed[0].main, listed[0].main_name.as_str()), (branch, main, "Manor"));
}

#[test]
fn a_branch_of_a_branch_or_of_something_that_is_not_a_project_is_refused() {
    let Manor { mut ws, main, cellar, .. } = manor();
    let branch = create_branch(&mut ws, main, "A");
    for project in [branch, cellar, 999] {
        let create = BranchCommand::Create(BranchCreate { project, name: None });
        assert!(try_branch_op(&mut ws, create).is_err(), "project {project}");
    }
    assert!(try_branch_op(&mut ws, BranchCommand::Merge(BranchMerge { branch: main, choices: vec![] })).is_err());
}

#[test]
fn a_change_on_the_branch_only_goes_into_main_with_a_merge() {
    let Manor { mut ws, main, bones, .. } = manor();
    let branch = create_branch(&mut ws, main, "Night mode");
    edit(&mut ws, branch, bones, "bones, but darker");

    let review = review(&ws, branch).unwrap();
    assert_eq!(review.rows.len(), 1);
    let row = &review.rows[0];
    assert_eq!(row.unit, format!("item:{main}:{bones}"));
    assert_eq!((row.main, row.branch, row.is_conflict), (None, Some(ChangeKind::Changed), false));
    assert_eq!(row.board_name, "Manor");
    assert_eq!((review.ahead, review.behind), (1, 0));

    let outcome = merge(&mut ws, branch, vec![]);
    assert!(outcome.notes[0].starts_with("merged into main: 1 change"), "{:?}", outcome.notes);
    assert_eq!(text(&ws, main, bones).as_deref(), Some("bones, but darker"));
    assert_eq!(link(&ws, branch).state, BranchState::Merged);
    assert!(link(&ws, branch).merged.is_some());
    // In step now: a second merge has nothing to bring.
    assert!(self::review(&ws, branch).unwrap().rows.is_empty());
    assert!(merge(&mut ws, branch, vec![]).notes[0].contains("0 changes"));
}

#[test]
fn a_change_on_main_only_comes_into_the_branch_with_an_update() {
    let Manor { mut ws, main, bones, cellar, wine } = manor();
    let branch = create_branch(&mut ws, main, "Night mode");
    edit(&mut ws, cellar, wine, "wine and cheese");
    let fresh = note(&mut ws, main, "a new note on main");

    let review = review(&ws, branch).unwrap();
    assert_eq!((review.ahead, review.behind), (0, 2));
    let outcome = update(&mut ws, branch, vec![]);
    assert!(outcome.notes[0].starts_with("updated from main: 2 changes"), "{:?}", outcome.notes);

    let branch_cellar = link(&ws, branch).ids.boards[&cellar];
    assert_eq!(text(&ws, branch_cellar, wine).as_deref(), Some("wine and cheese"));
    assert_eq!(text(&ws, branch, fresh).as_deref(), Some("a new note on main"));
    assert_eq!(text(&ws, branch, bones).as_deref(), Some("bones"));
    assert!(self::review(&ws, branch).unwrap().rows.is_empty());
}

#[test]
fn a_unit_changed_on_both_sides_holds_the_merge_until_it_is_chosen() {
    let Manor { mut ws, main, bones, .. } = manor();
    let branch = create_branch(&mut ws, main, "Night mode");
    edit(&mut ws, main, bones, "main's bones");
    edit(&mut ws, branch, bones, "branch's bones");
    let unit = format!("item:{main}:{bones}");

    let review_before = review(&ws, branch).unwrap();
    assert_eq!(review_before.conflicts, 1);
    assert!(review_before.rows[0].is_conflict);

    // Held: nothing is applied, the conflict is listed.
    let outcome = merge(&mut ws, branch, vec![]);
    assert!(outcome.notes[0].starts_with("the merge is held: 1 conflict"), "{:?}", outcome.notes);
    assert!(outcome.notes[1].starts_with(&unit), "{:?}", outcome.notes);
    assert_eq!(text(&ws, main, bones).as_deref(), Some("main's bones"));
    assert_eq!(text(&ws, branch, bones).as_deref(), Some("branch's bones"));
    let held = review(&ws, branch).unwrap().pending.unwrap();
    assert_eq!((held.op, held.missing), (Op::Merge, 1));
    // Another operation can't start over it.
    assert!(try_branch_op(&mut ws, BranchCommand::Update(BranchUpdate { branch, choices: vec![] })).is_err());

    // Choosing finishes it.
    let resolve = BranchResolve { branch, choices: vec![keep(&unit, Choice::Branch)] };
    let done = branch_op(&mut ws, BranchCommand::Resolve(resolve));
    assert!(done.notes[0].contains("1 conflict settled"), "{:?}", done.notes);
    assert_eq!(text(&ws, main, bones).as_deref(), Some("branch's bones"));
    assert!(link(&ws, branch).pending.is_none());
    assert_eq!(link(&ws, branch).state, BranchState::Merged);
}

#[test]
fn cancelling_a_held_merge_leaves_main_and_the_branch_untouched() {
    let Manor { mut ws, main, bones, .. } = manor();
    let branch = create_branch(&mut ws, main, "Night mode");
    edit(&mut ws, main, bones, "main's bones");
    edit(&mut ws, branch, bones, "branch's bones");
    let other = note(&mut ws, branch, "only on the branch");
    merge(&mut ws, branch, vec![]);
    assert!(link(&ws, branch).pending.is_some());

    branch_op(&mut ws, BranchCommand::Cancel(BranchCancel { branch }));
    assert!(link(&ws, branch).pending.is_none());
    assert_eq!(text(&ws, main, bones).as_deref(), Some("main's bones"));
    assert_eq!(text(&ws, branch, bones).as_deref(), Some("branch's bones"));
    // The branch's own note was held back with the rest: nothing at all reached main.
    assert!(text(&ws, main, other).is_none());
    assert_eq!(link(&ws, branch).state, BranchState::Open);
    // Nothing to cancel twice, and nothing to resolve.
    assert!(try_branch_op(&mut ws, BranchCommand::Cancel(BranchCancel { branch })).is_err());
    let resolve = BranchResolve { branch, choices: vec![] };
    assert!(try_branch_op(&mut ws, BranchCommand::Resolve(resolve)).is_err());
}

#[test]
fn keeping_main_in_a_conflict_leaves_main_and_gives_the_branch_main_s_version() {
    let Manor { mut ws, main, bones, .. } = manor();
    let branch = create_branch(&mut ws, main, "Night mode");
    edit(&mut ws, main, bones, "main's bones");
    edit(&mut ws, branch, bones, "branch's bones");
    let unit = format!("item:{main}:{bones}");

    merge(&mut ws, branch, vec![keep(&unit, Choice::Main)]);
    assert_eq!(text(&ws, main, bones).as_deref(), Some("main's bones"));
    assert_eq!(text(&ws, branch, bones).as_deref(), Some("main's bones"));
    assert!(review(&ws, branch).unwrap().rows.is_empty());
}

#[test]
fn keeping_the_branch_in_an_update_conflict_leaves_the_branch_ahead_of_main() {
    let Manor { mut ws, main, bones, .. } = manor();
    let branch = create_branch(&mut ws, main, "Night mode");
    edit(&mut ws, main, bones, "main's bones");
    edit(&mut ws, branch, bones, "branch's bones");
    let unit = format!("item:{main}:{bones}");

    update(&mut ws, branch, vec![keep(&unit, Choice::Branch)]);
    assert_eq!(text(&ws, branch, bones).as_deref(), Some("branch's bones"));
    // The choice is remembered: the later merge brings the branch's version without asking again.
    let review = review(&ws, branch).unwrap();
    assert_eq!((review.ahead, review.behind, review.conflicts), (1, 0, 0));
    merge(&mut ws, branch, vec![]);
    assert_eq!(text(&ws, main, bones).as_deref(), Some("branch's bones"));
}

#[test]
fn cards_and_boards_made_on_the_branch_come_to_main_as_copies_with_their_cards() {
    let Manor { mut ws, main, .. } = manor();
    let branch = create_branch(&mut ws, main, "Night mode");
    let added = note(&mut ws, branch, "made on the branch");
    assert!(added >= ID_SPACE);
    let attic = child_board(&mut ws, branch, "Attic");
    let dust = note(&mut ws, attic, "dust");

    merge(&mut ws, branch, vec![]);
    assert_eq!(text(&ws, main, added).as_deref(), Some("made on the branch"));
    // The board came as a copy with its own id, paired with the branch's.
    let paired: Vec<(u64, u64)> =
        link(&ws, branch).ids.boards.iter().filter(|(_, branch_board)| **branch_board == attic).map(|(m, b)| (*m, *b)).collect();
    assert_eq!(paired.len(), 1);
    let main_attic = paired[0].0;
    assert_ne!(main_attic, attic);
    assert_eq!(ws.board(main_attic).unwrap().name, "Attic");
    assert_eq!(ws.board(main_attic).unwrap().parent, Some(main));
    assert_eq!(text(&ws, main_attic, dust).as_deref(), Some("dust"));
    let card = ws.board(main).unwrap().doc.items.iter().find(|item| item.kind == (ItemKind::BoardRef { board: main_attic }));
    assert!(card.is_some(), "main's canvas has the card of the new board");
    // The branch kept its own board.
    assert_eq!(ws.board(attic).unwrap().parent, Some(branch));
    assert!(review(&ws, branch).unwrap().rows.is_empty());
}

#[test]
fn a_card_deleted_on_the_branch_goes_from_main_and_deleted_on_both_is_no_conflict() {
    let Manor { mut ws, main, bones, cellar, wine } = manor();
    let branch = create_branch(&mut ws, main, "Night mode");
    delete(&mut ws, branch, bones);
    let branch_cellar = link(&ws, branch).ids.boards[&cellar];
    delete(&mut ws, branch_cellar, wine);
    delete(&mut ws, cellar, wine);

    let review = review(&ws, branch).unwrap();
    assert_eq!(review.conflicts, 0, "{:?}", review.rows);
    merge(&mut ws, branch, vec![]);
    assert!(text(&ws, main, bones).is_none());
    assert!(text(&ws, main, wine).is_none());
    assert!(text(&ws, cellar, wine).is_none());
}

#[test]
fn deleting_on_one_side_what_the_other_changed_is_a_conflict() {
    let Manor { mut ws, main, bones, .. } = manor();
    let branch = create_branch(&mut ws, main, "Night mode");
    delete(&mut ws, main, bones);
    edit(&mut ws, branch, bones, "still needed");
    let review = review(&ws, branch).unwrap();
    assert_eq!(review.conflicts, 1);
    assert_eq!((review.rows[0].main, review.rows[0].branch), (Some(ChangeKind::Removed), Some(ChangeKind::Changed)));
}

#[test]
fn colours_and_project_fields_merge_one_entry_at_a_time() {
    let Manor { mut ws, main, .. } = manor();
    let branch = create_branch(&mut ws, main, "Night mode");
    let color = |project, hex: &str| {
        let create = ProjectColorCreate { project, hex: hex.into(), name: Some(hex.into()), is_in_palette: true };
        Command::Project(ProjectCommand::ColorCreate(create))
    };
    run(&mut ws, color(main, "#112233"));
    run(&mut ws, color(branch, "#445566"));

    let review = review(&ws, branch).unwrap();
    assert_eq!((review.ahead, review.behind, review.conflicts), (1, 1, 0));
    update(&mut ws, branch, vec![]);
    merge(&mut ws, branch, vec![]);

    let names = |project: BoardId| -> Vec<String> {
        ws.project_info(project).colors.iter().map(|color| color.name.clone()).collect()
    };
    assert_eq!(names(main), ["#112233", "#445566"]);
    assert_eq!(names(branch), ["#112233", "#445566"]);
    // Ids are workspace-wide: no colour id is shared between the two projects.
    let ids = |project: BoardId| -> Vec<u64> { ws.project_info(project).colors.iter().map(|color| color.id.0).collect() };
    assert!(ids(main).iter().all(|id| !ids(branch).contains(id)));
    assert!(self::review(&ws, branch).unwrap().rows.is_empty());
}

#[test]
fn threads_on_the_branch_stay_with_it_and_come_along_when_their_layer_merges() {
    let Manor { mut ws, main, bones, .. } = manor();
    let branch = create_branch(&mut ws, main, "Night mode");
    let kept = note(&mut ws, branch, "kept");
    let doomed = note(&mut ws, branch, "doomed");
    let thread = |ws: &mut Workspace, item: Id, text: &str| {
        let start = CommentCommand::Start(CommentStart { board: branch, item: Some(item), text: text.into(), quote: None, spot: None, time: None, ..Default::default() });
        run(ws, Command::Comment(start)).items[0]
    };
    let on_kept = thread(&mut ws, kept, "Nice");
    let _on_doomed = thread(&mut ws, doomed, "Remove this?");
    let on_bones = thread(&mut ws, bones, "Darker?");
    delete(&mut ws, branch, doomed);

    // The branch started with no threads, and main shows none of these yet.
    let comments = |ws: &Workspace, board: BoardId| {
        ws.board(board).unwrap().doc.items.iter().filter(|item| matches!(item.kind, ItemKind::Comment(_))).count()
    };
    assert_eq!(comments(&ws, main), 0);
    assert_eq!(review(&ws, branch).unwrap().comments, 2);

    let outcome = merge(&mut ws, branch, vec![]);
    assert!(outcome.notes[0].contains("2 comment threads came along"), "{:?}", outcome.notes);
    assert_eq!(comments(&ws, main), 2);
    for thread in [on_kept, on_bones] {
        assert!(ws.board(main).unwrap().doc.item(thread).is_some(), "thread {thread}");
    }
    // The thread on the deleted layer stayed on the branch.
    assert_eq!(comments(&ws, branch), 3);
}

#[test]
fn rename_archive_and_delete_manage_the_branch_without_touching_main() {
    let Manor { mut ws, main, bones, .. } = manor();
    let branch = create_branch(&mut ws, main, "Night mode");

    branch_op(&mut ws, BranchCommand::Rename(BranchRename { branch, name: "  Dark  ".into() }));
    assert_eq!(link(&ws, branch).name, "Dark");
    assert_eq!(ws.board(branch).unwrap().name, "Manor \u{b7} Dark");
    assert!(try_branch_op(&mut ws, BranchCommand::Rename(BranchRename { branch, name: " ".into() })).is_err());

    branch_op(&mut ws, BranchCommand::Archive(BranchArchive { branch, is_archived: true }));
    assert_eq!(link(&ws, branch).state, BranchState::Archived);
    assert!(try_branch_op(&mut ws, BranchCommand::Merge(BranchMerge { branch, choices: vec![] })).is_err());
    assert!(try_branch_op(&mut ws, BranchCommand::Update(BranchUpdate { branch, choices: vec![] })).is_err());
    branch_op(&mut ws, BranchCommand::Archive(BranchArchive { branch, is_archived: false }));
    assert_eq!(link(&ws, branch).state, BranchState::Open);

    branch_op(&mut ws, BranchCommand::Delete(BranchDelete { branch }));
    assert!(ws.board(branch).is_none());
    assert!(!ws.projects.contains(&branch));
    assert!(list(&ws, &BranchListArgs::default()).is_empty());
    assert_eq!(text(&ws, main, bones).as_deref(), Some("bones"));
    assert!(!ws.trash.is_empty(), "the branch is in the trash and can be restored");
}

#[test]
fn a_merge_undoes_like_any_change() {
    let Manor { mut ws, main, bones, .. } = manor();
    let branch = create_branch(&mut ws, main, "Night mode");
    edit(&mut ws, branch, bones, "darker");
    let mut journal = Journal::new(&ws);
    let merge = Command::Branch(BranchCommand::Merge(BranchMerge { branch, choices: vec![] }));
    journal.apply(&mut ws, &merge, &stamp(), TransactionKey::Gesture).unwrap();
    assert_eq!(text(&ws, main, bones).as_deref(), Some("darker"));
    assert_eq!(link(&ws, branch).state, BranchState::Merged);

    assert!(journal.undo(&mut ws));
    assert_eq!(text(&ws, main, bones).as_deref(), Some("bones"));
    assert_eq!(link(&ws, branch).state, BranchState::Open);
    assert_eq!(self::review(&ws, branch).unwrap().ahead, 1);
}

#[test]
fn a_branch_survives_the_workspace_file_and_unit_ids_round_trip() {
    let Manor { mut ws, main, bones, .. } = manor();
    let branch = create_branch(&mut ws, main, "Night mode");
    edit(&mut ws, branch, bones, "darker");
    let reloaded = Workspace::from_json(&ws.to_json()).unwrap();
    assert_eq!(link(&reloaded, branch), link(&ws, branch));
    assert_eq!(self::review(&reloaded, branch).unwrap().ahead, 1);

    for text in ["board:12", "item:3:4", "link:3:9", "fields", "color:7", "font:8", "label:9", "variable:color/primary:x", "text_style:body"] {
        let key: UnitKey = text.parse().unwrap();
        assert_eq!(key.to_string(), text);
    }
    for bad in ["", "item:1", "item:a:b", "board", "x:1", "variable:"] {
        assert!(bad.parse::<UnitKey>().is_err(), "{bad:?}");
    }
    let command = Command::Branch(BranchCommand::Merge(BranchMerge {
        branch: 5,
        choices: vec![keep("item:1:2", Choice::Main)],
    }));
    let json = serde_json::to_value(&command).unwrap();
    assert_eq!(json["type"], "branch");
    assert_eq!(json["op"], "merge");
    assert_eq!(serde_json::from_value::<Command>(json).unwrap(), command);
}

#[test]
fn the_same_commands_on_the_same_workspace_give_the_same_ids() {
    let build = || {
        let Manor { mut ws, main, bones, cellar, wine } = manor();
        let branch = create_branch(&mut ws, main, "Night mode");
        let attic = child_board(&mut ws, branch, "Attic");
        note(&mut ws, attic, "dust");
        edit(&mut ws, cellar, wine, "more wine");
        edit(&mut ws, branch, bones, "darker");
        update(&mut ws, branch, vec![]);
        merge(&mut ws, branch, vec![]);
        ws
    };
    assert_eq!(build().to_json(), build().to_json());
}

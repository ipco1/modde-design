use super::*;
use crate::author::{Author, Stamp};
use crate::command::{self, Command, ItemCreate, ItemUpdate};
use crate::project_info::ProjectCommand;
use crate::kinds::Ticket;
use crate::math::V2;
use crate::project_info::ProjectUpdate;
use crate::workspace::BoardKind;

fn user() -> Stamp {
    Stamp::new(Author::User, 1)
}

fn run(ws: &mut Workspace, command: LabelCommand) -> Result<Outcome, CommandError> {
    command::apply(ws, &Command::Label(command), &user())
}

fn note(ws: &mut Workspace, board: BoardId, text: &str) -> Id {
    let kind = ItemKind::Note { text: text.into() };
    let create = ItemCreate { board, kind, pos: None, size: None, name: None, wall: None, index: None };
    command::apply(ws, &Command::ItemCreate(create), &user()).unwrap().items[0]
}

fn label(ws: &mut Workspace, project: BoardId, name: &str) -> LabelId {
    let create = LabelCreate { project, name: name.into(), color: None };
    run(ws, LabelCommand::Create(create)).unwrap().labels[0]
}

fn labels_of(ws: &Workspace, board: BoardId, item: Id) -> Vec<LabelId> {
    ws.board(board).unwrap().doc.item(item).unwrap().labels.clone()
}

/// A project with a child board.
fn project() -> (Workspace, BoardId, BoardId) {
    let mut ws = Workspace::default();
    let project = ws.add_project("Manor");
    let cellar = ws.add_child(project, "Cellar", BoardKind::Board, V2::ZERO).unwrap();
    (ws, project, cellar)
}

#[test]
fn a_label_is_created_from_any_board_of_its_project_and_its_name_is_unique_ignoring_case() {
    let (mut ws, project, cellar) = project();
    let fog = label(&mut ws, cellar, "  Fog ");
    let stored = &ws.project_info(project).labels;
    assert_eq!((stored[0].id, stored[0].name.as_str()), (fog, "Fog"));
    assert_eq!(stored[0].color, DEFAULT_COLOR);
    let again = LabelCreate { project, name: "fog".into(), color: None };
    let message = run(&mut ws, LabelCommand::Create(again)).unwrap_err().0;
    assert!(message.contains("already has"), "{message}");
    assert!(run(&mut ws, LabelCommand::Create(LabelCreate { project, name: " ".into(), color: None })).is_err());
}

#[test]
fn assigning_adds_each_label_once_and_unassigning_takes_it_off() {
    let (mut ws, project, _) = project();
    let fog = label(&mut ws, project, "Fog");
    let moon = label(&mut ws, project, "Moon");
    let item = note(&mut ws, project, "a");
    let assign = |labels| LabelCommand::Assign(LabelAssign { board: project, items: vec![item], labels });
    run(&mut ws, assign(vec![fog])).unwrap();
    run(&mut ws, assign(vec![moon, fog])).unwrap();
    assert_eq!(labels_of(&ws, project, item), vec![fog, moon]);
    let unassign = LabelUnassign { board: project, items: vec![item], labels: vec![fog] };
    run(&mut ws, LabelCommand::Unassign(unassign)).unwrap();
    assert_eq!(labels_of(&ws, project, item), vec![moon]);
}

#[test]
fn assigning_a_label_of_another_project_or_to_a_missing_item_is_refused() {
    let (mut ws, project, _) = project();
    let other = ws.add_project("Attic");
    let foreign = label(&mut ws, other, "Dust");
    let item = note(&mut ws, project, "a");
    let foreign_assign = LabelAssign { board: project, items: vec![item], labels: vec![foreign] };
    assert!(run(&mut ws, LabelCommand::Assign(foreign_assign)).is_err());
    let fog = label(&mut ws, project, "Fog");
    let missing = LabelAssign { board: project, items: vec![item, 999], labels: vec![fog] };
    assert!(run(&mut ws, LabelCommand::Assign(missing)).is_err());
    assert!(labels_of(&ws, project, item).is_empty(), "nothing changed");
}

#[test]
fn renaming_and_recolouring_keep_names_unique() {
    let (mut ws, project, _) = project();
    let fog = label(&mut ws, project, "Fog");
    label(&mut ws, project, "Moon");
    let red = ColorRef::Palette { name: PaletteColor::Red };
    let update = LabelUpdate { label: fog, name: Some("Mist".into()), color: Some(red) };
    run(&mut ws, LabelCommand::Update(update)).unwrap();
    let stored = &ws.project_info(project).labels[0];
    assert_eq!((stored.name.as_str(), stored.color), ("Mist", red));
    let clash = LabelUpdate { label: fog, name: Some("MOON".into()), color: None };
    assert!(run(&mut ws, LabelCommand::Update(clash)).is_err());
    let missing = LabelUpdate { label: LabelId(999), name: Some("x".into()), color: None };
    assert!(run(&mut ws, LabelCommand::Update(missing)).is_err());
}

#[test]
fn deleting_a_label_takes_it_off_items_and_tickets_on_every_board_of_the_project() {
    let (mut ws, project, cellar) = project();
    let fog = label(&mut ws, project, "Fog");
    let upstairs = note(&mut ws, project, "a");
    let downstairs = note(&mut ws, cellar, "b");
    for (board, item) in [(project, upstairs), (cellar, downstairs)] {
        run(&mut ws, LabelCommand::Assign(LabelAssign { board, items: vec![item], labels: vec![fog] })).unwrap();
    }
    let ticket = Ticket { title: "Dig".into(), labels: vec![fog], ..Default::default() };
    let create = ItemCreate {
        board: cellar,
        kind: ItemKind::Ticket(ticket),
        pos: None,
        size: None,
        name: None,
        wall: None,
        index: None,
    };
    let ticket = command::apply(&mut ws, &Command::ItemCreate(create), &user()).unwrap().items[0];

    run(&mut ws, LabelCommand::Delete(LabelDelete { label: fog })).unwrap();

    assert!(ws.project_info(project).labels.is_empty());
    assert!(labels_of(&ws, project, upstairs).is_empty());
    assert!(labels_of(&ws, cellar, downstairs).is_empty());
    let ItemKind::Ticket(ticket) = &ws.board(cellar).unwrap().doc.item(ticket).unwrap().kind else { panic!() };
    assert!(ticket.labels.is_empty());
}

#[test]
fn a_pack_adds_its_labels_once_and_keeps_existing_ones() {
    let (mut ws, project, _) = project();
    let high = label(&mut ws, project, "high");
    let ids = run(&mut ws, LabelCommand::PackAdd(LabelPackAdd { project, pack: LabelPack::Priority })).unwrap().labels;
    assert_eq!(ids.len(), 3);
    assert_eq!(ids[0], high, "the existing High is reused");
    assert_eq!(ws.project_info(project).labels.len(), 3);
    run(&mut ws, LabelCommand::PackAdd(LabelPackAdd { project, pack: LabelPack::Priority })).unwrap();
    assert_eq!(ws.project_info(project).labels.len(), 3, "adding it again adds nothing");
}

#[test]
fn usage_counts_items_per_board_across_the_project() {
    let (mut ws, project, cellar) = project();
    let fog = label(&mut ws, project, "Fog");
    let moon = label(&mut ws, project, "Moon");
    let first = note(&mut ws, project, "a");
    let second = note(&mut ws, cellar, "b");
    let third = note(&mut ws, cellar, "c");
    run(&mut ws, LabelCommand::Assign(LabelAssign { board: project, items: vec![first], labels: vec![fog] })).unwrap();
    let both = LabelAssign { board: cellar, items: vec![second, third], labels: vec![fog] };
    run(&mut ws, LabelCommand::Assign(both)).unwrap();

    let rows = usage(&ws, cellar, None);

    assert_eq!(rows.len(), 2);
    assert_eq!((rows[0].label.id, rows[0].count), (fog, 3));
    let per_board: Vec<(BoardId, usize)> = rows[0].boards.iter().map(|row| (row.board, row.count)).collect();
    assert_eq!(per_board, vec![(project, 1), (cellar, 2)]);
    assert_eq!((rows[1].label.id, rows[1].count), (moon, 0));
    let groups = items_with(&ws, project, fog, None);
    assert_eq!(groups.iter().map(|group| group.items.len()).sum::<usize>(), 3);
    assert_eq!(groups[1].items, vec![second, third]);
}

#[test]
fn an_open_boards_newer_copy_is_counted_instead_of_the_stored_one() {
    let (mut ws, project, _) = project();
    let fog = label(&mut ws, project, "Fog");
    let item = note(&mut ws, project, "a");
    let mut open = ws.board(project).unwrap().doc.clone();
    open.item_mut(item).unwrap().labels.push(fog);
    assert_eq!(usage(&ws, project, None)[0].count, 0);
    assert_eq!(usage(&ws, project, Some((project, &open)))[0].count, 1);
}

#[test]
fn with_hashtags_on_a_tag_links_the_item_to_the_label_of_that_name() {
    let (mut ws, project, _) = project();
    let fog = label(&mut ws, project, "Fog");
    let tagged = note(&mut ws, project, "A night of #fog and #moon");
    let plain = note(&mut ws, project, "no tags here");
    assert_eq!(usage(&ws, project, None)[0].count, 0, "hashtags are off by default");
    let turn_on = ProjectUpdate { project, uses_hashtags: Some(true), ..Default::default() };
    command::apply(&mut ws, &Command::Project(ProjectCommand::Update(turn_on)), &user()).unwrap();

    assert_eq!(items_with(&ws, project, fog, None)[0].items, vec![tagged]);
    assert_eq!(unlabelled_hashtags(&ws, project, None), vec!["moon".to_owned()]);
    let item = ws.board(project).unwrap().doc.item(plain).unwrap().clone();
    assert!(item_labels(&item, &ws.project_info(project).labels, true).is_empty());
    let edit = ItemUpdate { board: project, item: plain, text: Some("#{Fog} again".into()), ..Default::default() };
    command::apply(&mut ws, &Command::ItemUpdate(edit), &user()).unwrap();
    assert_eq!(usage(&ws, project, None)[0].count, 2);
}

#[test]
fn a_label_command_serializes_with_its_op_tag() {
    let assign = LabelCommand::Assign(LabelAssign { board: 1, items: vec![2], labels: vec![LabelId(3)] });
    let json = serde_json::to_value(Command::Label(assign)).unwrap();
    assert_eq!(json["type"], "label");
    assert_eq!(json["op"], "assign");
}

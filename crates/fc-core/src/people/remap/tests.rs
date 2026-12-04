//! Importing a project archive keeps its comment threads and brings its people (`project_import`).

use crate::author::{Author, Stamp};
use crate::command::{self, Command, Outcome};
use crate::ids::{ColumnId, PersonId, RowId};
use crate::kinds::comment::{Area, Presentation, Spot, TextQuote};
use crate::kinds::table::{ColumnKind, Table, TableColumn, TableRow};
use crate::kinds::{Comment, CommentThread, Frame, Kanban, KanbanColumn, Task, Ticket, TodoList};
use crate::math::{V2, v2};
use crate::model::{Id, Item, ItemKind, Reaction, Transform};
use crate::project_archive::ProjectImport;
use crate::project_info::{Person, ProjectCommand};
use crate::workspace::{BoardId, BoardKind, Workspace};

/// What the archive's boards hold, by the ids the archive gave them.
struct Archive {
    ws: Workspace,
    project: BoardId,
    cellar: BoardId,
    ana: PersonId,
    bo: PersonId,
    note: Id,
    frame: Id,
    comment_card: Id,
    pin: Id,
    todo: Id,
    kanban: Id,
    table: Id,
    tray_note: Id,
}

fn member(person: PersonId) -> Stamp {
    Stamp::new(Author::Member { person }, 5)
}

fn message(text: &str, by: Stamp, reaction_by: &[PersonId]) -> Comment {
    let reactions = vec![Reaction { emoji: "👻".into(), people: reaction_by.to_vec() }];
    Comment { id: crate::ids::CommentId(1), text: text.into(), posted: by, reactions, ..Default::default() }
}

/// "Manor" with the cellar board: a note with a comment card on some of its words, a frame with a pin thread on a
/// spot, a task, a ticket and a table cell for Ana, a message by Ana, and a note in the tray she made. Bo is in the
/// archive's people list and named nowhere.
fn archive() -> Archive {
    let mut ws = Workspace::default();
    let project = ws.add_project("Manor");
    let cellar = ws.add_child(project, "Cellar", BoardKind::Board, v2(400.0, 0.0)).unwrap();
    let ana = PersonId(ws.alloc_id());
    let bo = PersonId(ws.alloc_id());
    ws.people.push(Person { id: ana, name: "Ana".into() });
    ws.people.push(Person { id: bo, name: "Bo".into() });
    ws.people[0].name = "Isaac".into();
    let doc = &mut ws.board_mut(cellar).unwrap().doc;
    let size = v2(100.0, 100.0);

    let note = doc.add_item(ItemKind::Note { text: "The lantern is too dark".into() }, V2::ZERO, size);
    doc.item_mut(note).unwrap().created = Some(member(ana));
    doc.item_mut(note).unwrap().reactions = vec![Reaction { emoji: "🎃".into(), people: vec![ana, PersonId::LOCAL] }];
    let frame = doc.add_item(ItemKind::Frame(Frame::default()), v2(300.0, 0.0), size);

    let quote = TextQuote { text: "too dark".into(), ..Default::default() };
    let thread = CommentThread {
        messages: vec![message("Make it warmer", member(ana), &[ana, bo])],
        anchor: Some(note),
        quote: Some(quote),
        ..Default::default()
    };
    let comment_card = doc.add_item(ItemKind::Comment(thread), v2(500.0, 0.0), size);
    let pin_thread = CommentThread {
        messages: vec![
            message("Logo is too big", member(ana), &[]),
            message("Agreed", Stamp::new(Author::MemberAgent { client: "kiro".into(), person: bo }, 6), &[bo]),
        ],
        anchor: Some(frame),
        spot: Some(Spot { x: 0.5, y: 0.25 }),
        presentation: Presentation::Pin,
        area: Some(Area { x: 0.1, y: 0.1, width: 0.2, height: 0.2 }),
        ..Default::default()
    };
    let pin = doc.add_item(ItemKind::Comment(pin_thread), v2(320.0, 20.0), v2(24.0, 24.0));

    let task = Task { text: "Hang lanterns".into(), assignees: vec![ana, PersonId::LOCAL], ..Default::default() };
    let todo = doc.add_item(ItemKind::Todo(TodoList { tasks: vec![task], ..Default::default() }), V2::ZERO, size);
    let column = KanbanColumn { id: Default::default(), name: "To do".into(), color: None };
    let ticket = Ticket { title: "Fog".into(), assignees: vec![bo, ana], ..Default::default() };
    let kanban = Kanban { columns: vec![column], tickets: vec![ticket], ..Default::default() };
    let kanban = doc.add_item(ItemKind::Kanban(kanban), V2::ZERO, size);
    let owner = TableColumn { id: ColumnId(1), kind: ColumnKind::Person, ..TableColumn::named("Owner") };
    let cells = [(ColumnId(1), format!("{},{}", PersonId::LOCAL, ana))].into();
    let row = TableRow { id: RowId(1), cells, ..Default::default() };
    let table = Table { columns: vec![owner], rows: vec![row], ..Default::default() };
    let table = doc.add_item(ItemKind::Table(table), V2::ZERO, size);

    let tray_note = doc.alloc_id();
    let mut tray_item = Item::new(tray_note, "Tray".into(), ItemKind::Note { text: "later".into() }, Transform::new(V2::ZERO, size));
    tray_item.edited = Some(member(ana));
    doc.tray.items.push(tray_item);

    Archive { ws, project, cellar, ana, bo, note, frame, comment_card, pin, todo, kanban, table, tray_note }
}

/// The archive's workspace as the JSON an archive file holds, as `project_archive::read` hands it to the command.
fn import_command(archive: &Archive) -> Command {
    let workspace = serde_json::from_str(&archive.ws.to_json()).unwrap();
    Command::Project(ProjectCommand::Import(ProjectImport { workspace, name: None }))
}

fn import(ws: &mut Workspace, archive: &Archive) -> Outcome {
    command::apply(ws, &import_command(archive), &Stamp::default()).unwrap()
}

/// A workspace that already has people and boards, so fresh ids can't equal the archive's.
fn busy_workspace() -> Workspace {
    let mut ws = Workspace::default();
    ws.add_project("Lighthouse");
    ws.next_id = 100;
    ws
}

fn person_named(ws: &Workspace, name: &str) -> Vec<PersonId> {
    ws.people.iter().filter(|person| person.name == name).map(|person| person.id).collect()
}

fn item_of(ws: &Workspace, board: BoardId, item: Id) -> &Item {
    ws.board(board).unwrap().doc.item(item).unwrap()
}

#[test]
fn an_import_keeps_its_comment_cards_and_pin_threads_with_their_anchors() {
    let archive = archive();
    let mut ws = busy_workspace();
    let outcome = import(&mut ws, &archive);
    let cellar = outcome.boards[1];

    let ItemKind::Comment(card) = &item_of(&ws, cellar, archive.comment_card).kind else { panic!("a comment card") };
    assert_eq!(card.anchor, Some(archive.note), "an anchor keeps pointing at the same item id");
    assert_eq!(card.quote.as_ref().map(|quote| quote.text.as_str()), Some("too dark"));
    assert_eq!(card.messages[0].text, "Make it warmer");

    let ItemKind::Comment(pin) = &item_of(&ws, cellar, archive.pin).kind else { panic!("a pin thread") };
    assert_eq!(pin.anchor, Some(archive.frame));
    assert_eq!(pin.presentation, Presentation::Pin);
    assert_eq!(pin.spot, Some(Spot { x: 0.5, y: 0.25 }));
    assert_eq!(pin.area, Some(Area { x: 0.1, y: 0.1, width: 0.2, height: 0.2 }));
    assert_eq!(pin.messages.len(), 2);
}

#[test]
fn an_import_brings_the_people_it_names_once_and_rewrites_every_reference() {
    let archive = archive();
    let mut ws = busy_workspace();
    let outcome = import(&mut ws, &archive);
    let cellar = outcome.boards[1];

    let ana = person_named(&ws, "Ana");
    let bo = person_named(&ws, "Bo");
    assert_eq!((ana.len(), bo.len()), (1, 1), "each person comes in once");
    let (ana, bo) = (ana[0], bo[0]);
    assert!(ana != archive.ana && bo != archive.bo, "they get fresh ids from this workspace");
    assert_eq!(outcome.people, vec![ana, bo], "the outcome lists who was added, in the order they were named");
    assert_eq!(ws.people[0].name, "Me", "the local person keeps this workspace's name");

    let ItemKind::Todo(list) = &item_of(&ws, cellar, archive.todo).kind else { panic!() };
    assert_eq!(list.tasks[0].assignees, vec![ana, PersonId::LOCAL]);
    let ItemKind::Kanban(kanban) = &item_of(&ws, cellar, archive.kanban).kind else { panic!() };
    assert_eq!(kanban.tickets[0].assignees, vec![bo, ana]);
    let ItemKind::Table(table) = &item_of(&ws, cellar, archive.table).kind else { panic!() };
    assert_eq!(table.rows[0].cells[&ColumnId(1)], format!("0,{}", ana.0));

    let note = item_of(&ws, cellar, archive.note);
    assert_eq!(note.created, Some(member(ana)), "an item's author");
    assert_eq!(note.reactions[0].people, vec![ana, PersonId::LOCAL]);
    let tray = ws.board(cellar).unwrap().doc.tray.items.iter().find(|item| item.id == archive.tray_note).unwrap();
    assert_eq!(tray.edited, Some(member(ana)), "the Unsorted tray is rewritten too");

    let ItemKind::Comment(card) = &item_of(&ws, cellar, archive.comment_card).kind else { panic!() };
    assert_eq!(card.messages[0].posted, member(ana), "a comment's author");
    assert_eq!(card.messages[0].reactions[0].people, vec![ana, bo]);
    let ItemKind::Comment(pin) = &item_of(&ws, cellar, archive.pin).kind else { panic!() };
    let agent = Author::MemberAgent { client: "kiro".into(), person: bo };
    assert_eq!(pin.messages[1].posted.by, agent, "an agent's message keeps its client and names the new person");
}

#[test]
fn a_person_nobody_names_does_not_come_in() {
    let mut archive = archive();
    let doc = &mut archive.ws.board_mut(archive.cellar).unwrap().doc;
    let ItemKind::Kanban(kanban) = &mut doc.item_mut(archive.kanban).unwrap().kind else { panic!() };
    kanban.tickets[0].assignees = vec![archive.ana];
    let ItemKind::Comment(card) = &mut doc.item_mut(archive.comment_card).unwrap().kind else { panic!() };
    card.messages[0].reactions.clear();
    let ItemKind::Comment(pin) = &mut doc.item_mut(archive.pin).unwrap().kind else { panic!() };
    pin.messages.truncate(1);
    pin.messages[0].reactions.clear();
    let mut ws = busy_workspace();
    import(&mut ws, &archive);
    assert!(person_named(&ws, "Bo").is_empty());
    assert_eq!(person_named(&ws, "Ana").len(), 1);
}

#[test]
fn importing_the_same_archive_twice_adds_each_person_once() {
    let archive = archive();
    let mut ws = busy_workspace();
    let first = import(&mut ws, &archive);
    let people_after_first = ws.people.clone();
    let second = import(&mut ws, &archive);
    assert_eq!(ws.people, people_after_first, "the second import finds Ana and Bo by name");
    assert!(second.people.is_empty());
    let ana = person_named(&ws, "Ana")[0];
    let ItemKind::Todo(list) = &item_of(&ws, second.boards[1], archive.todo).kind else { panic!() };
    assert_eq!(list.tasks[0].assignees, vec![ana, PersonId::LOCAL], "both imports point at the same person");
    assert_ne!(first.boards[0], second.boards[0], "each import is its own project");
}

#[test]
fn a_person_already_here_is_reused_by_id_and_name_or_by_name_and_never_by_id_alone() {
    let archive = archive();

    // The same id and the same name.
    let mut same = Workspace { next_id: archive.ana.0, ..Workspace::default() };
    let ana_here = PersonId(same.alloc_id());
    assert_eq!(ana_here, archive.ana);
    same.people.push(Person { id: ana_here, name: "Ana".into() });
    import(&mut same, &archive);
    assert_eq!(person_named(&same, "Ana"), vec![archive.ana]);

    // The same name under another id, typed another way.
    let mut renamed = busy_workspace();
    renamed.people.push(Person { id: PersonId(50), name: " ana ".into() });
    let outcome = import(&mut renamed, &archive);
    let ItemKind::Todo(list) = &item_of(&renamed, outcome.boards[1], archive.todo).kind else { panic!() };
    assert_eq!(list.tasks[0].assignees, vec![PersonId(50), PersonId::LOCAL]);
    assert_eq!(renamed.people.iter().filter(|person| person.name.trim().eq_ignore_ascii_case("ana")).count(), 1);

    // The same id for somebody else: not the same person.
    let mut other = busy_workspace();
    other.people.push(Person { id: archive.ana, name: "Zed".into() });
    let outcome = import(&mut other, &archive);
    let ItemKind::Todo(list) = &item_of(&other, outcome.boards[1], archive.todo).kind else { panic!() };
    let assigned = list.tasks[0].assignees[0];
    assert_ne!(assigned, archive.ana);
    assert_eq!(other.people.iter().find(|person| person.id == assigned).unwrap().name, "Ana");
}

#[test]
fn a_person_the_archive_does_not_list_is_dropped_and_their_authorship_becomes_local() {
    let mut archive = archive();
    let stranger = PersonId(9_999);
    let doc = &mut archive.ws.board_mut(archive.cellar).unwrap().doc;
    let ItemKind::Todo(list) = &mut doc.item_mut(archive.todo).unwrap().kind else { panic!() };
    list.tasks[0].assignees = vec![stranger, archive.ana];
    let ItemKind::Comment(pin) = &mut doc.item_mut(archive.pin).unwrap().kind else { panic!() };
    pin.messages[0].posted = member(stranger);
    pin.messages[1].posted = Stamp::new(Author::MemberAgent { client: "kiro".into(), person: stranger }, 6);
    let mut ws = busy_workspace();
    let outcome = import(&mut ws, &archive);
    let cellar = outcome.boards[1];
    let ana = person_named(&ws, "Ana")[0];
    let ItemKind::Todo(list) = &item_of(&ws, cellar, archive.todo).kind else { panic!() };
    assert_eq!(list.tasks[0].assignees, vec![ana]);
    let ItemKind::Comment(pin) = &item_of(&ws, cellar, archive.pin).kind else { panic!() };
    assert_eq!(pin.messages[0].posted.by, Author::User);
    assert_eq!(pin.messages[1].posted.by, Author::Agent { client: "kiro".into() });
}

#[test]
fn an_archive_from_before_comments_and_people_imports_as_it_did() {
    let mut old = Workspace::default();
    let project = old.add_project("Old");
    let doc = &mut old.board_mut(project).unwrap().doc;
    doc.add_item(ItemKind::Note { text: "hi".into() }, V2::ZERO, v2(100.0, 100.0));
    let mut json: serde_json::Value = serde_json::from_str(&old.to_json()).unwrap();
    json.as_object_mut().unwrap().remove("people");
    let import = ProjectImport { workspace: json, name: Some("Imported".into()) };
    let mut ws = busy_workspace();
    let people_before = ws.people.clone();
    let cmd = Command::Project(ProjectCommand::Import(import));
    let outcome = command::apply(&mut ws, &cmd, &Stamp::default()).unwrap();
    assert_eq!(ws.board(outcome.boards[0]).unwrap().name, "Imported");
    assert_eq!(ws.board(outcome.boards[0]).unwrap().doc.items.len(), 1);
    assert_eq!(ws.people, people_before);
}

#[test]
fn duplicating_a_project_still_drops_its_comments_and_leaves_people_alone() {
    let archive = archive();
    let mut ws = busy_workspace();
    let imported = import(&mut ws, &archive);
    let people_before = ws.people.clone();
    let copy = command::apply(
        &mut ws,
        &Command::Project(ProjectCommand::Duplicate(crate::project_info::ProjectDuplicate {
            project: imported.boards[0],
            name: None,
        })),
        &Stamp::default(),
    )
    .unwrap();
    let copied = &ws.board(copy.boards[1]).unwrap().doc;
    assert!(copied.items.iter().all(|item| !matches!(item.kind, ItemKind::Comment(_))));
    assert!(ws.board(imported.boards[1]).unwrap().doc.items.iter().any(|item| matches!(item.kind, ItemKind::Comment(_))));
    assert_eq!(ws.people, people_before);
    let ItemKind::Todo(list) = &copied.item(archive.todo).unwrap().kind else { panic!() };
    assert_eq!(list.tasks[0].assignees, vec![person_named(&ws, "Ana")[0], PersonId::LOCAL]);
}

#[test]
fn an_exported_archive_file_restores_comments_and_people_in_another_workspace() {
    let from = tempfile::tempdir().unwrap();
    let to = tempfile::tempdir().unwrap();
    let archive = archive();
    let file = from.path().join("manor.fcproject");
    crate::project_archive::export(&archive.ws, archive.project, &from.path().join("assets"), &file).unwrap();
    let read = crate::project_archive::read(&file, &to.path().join("assets")).unwrap();
    let mut ws = busy_workspace();
    let outcome = command::apply(&mut ws, &read, &Stamp::default()).unwrap();
    let cellar = outcome.boards[1];
    let ana = person_named(&ws, "Ana");
    assert_eq!(ana.len(), 1);
    let ItemKind::Comment(pin) = &item_of(&ws, cellar, archive.pin).kind else { panic!("the pin thread is back") };
    assert_eq!(pin.messages[0].posted, member(ana[0]));
}

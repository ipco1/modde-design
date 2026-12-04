//! The workspace's people list: who can be assigned to a task or ticket (DR5.13, DR5.15) and mentioned (DR6.7).
//! It starts with the local user ("Me", `PersonId::LOCAL`). People are added by name, here and over MCP, until
//! accounts and invites exist (DR10).
//!
//! [`PeopleCommand`] is wrapped by `Command::People` and serialized as `{"type": "people", "op": "add", ...}`; the
//! MCP tool of an op is `people_<op>` (`people_add`, `people_rename`, `people_remove`).

mod remap;
mod remove;

pub(crate) use remap::{PersonResolver, remap_document};

use crate::command::{CommandError, Outcome};
use crate::ids::PersonId;
use crate::project_info::Person;
use crate::workspace::Workspace;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Longest name kept (characters); longer names are cut.
const MAX_NAME_CHARS: usize = 120;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum PeopleCommand {
    Add(PersonAdd),
    Rename(PersonRename),
    Remove(PersonRemove),
}

/// Adds someone to the people list, so tasks and tickets can be assigned to them and notes can mention them (the
/// "Add person" field under a task's or ticket's assignees). Returns the new person's id in `people`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PersonAdd {
    /// The name shown on assignee chips and mentions. Not empty.
    pub name: String,
}

/// Renames someone in the people list (also the local user, "Me").
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PersonRename {
    pub person: PersonId,
    /// Not empty.
    pub name: String,
}

/// Takes someone out of the people list (right-click a person in the assignees list, "Remove from people"). They
/// come off every task, ticket, table person cell and reaction on every board, and off what is in the trash. Their
/// `@mentions` in text stay as written. The local user ("Me") can't be removed, only renamed. Undo puts them back.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PersonRemove {
    pub person: PersonId,
}

/// Applies a people command. On error nothing is changed.
pub(crate) fn apply(ws: &mut Workspace, command: &PeopleCommand) -> Result<Outcome, CommandError> {
    match command {
        PeopleCommand::Add(add) => {
            let name = checked_name(&add.name)?;
            let id = PersonId(ws.alloc_id());
            ws.people.push(Person { id, name });
            Ok(Outcome { people: vec![id], ..Default::default() })
        }
        PeopleCommand::Rename(rename) => {
            let name = checked_name(&rename.name)?;
            let Some(person) = ws.people.iter_mut().find(|person| person.id == rename.person) else {
                return Err(CommandError(format!("person {} is not in the people list", rename.person)));
            };
            person.name = name;
            Ok(Outcome::default())
        }
        PeopleCommand::Remove(removal) => remove::remove(ws, removal.person),
    }
}

/// The names `text` (rich text, Markdown) mentions with `@handle` or `@{Full Name}`, as written, in the order of
/// their first mention and without repeats (ignoring case). Mentions inside code are not mentions.
pub fn mention_names(text: &str) -> Vec<String> {
    use crate::richtext::inline::{RunRole, runs};
    let mut found: Vec<String> = Vec::new();
    for line in crate::richtext::lines::lines(text) {
        for run in runs(text, line.content.clone()) {
            let RunRole::Mention { name } = run.role else { continue };
            let Some(name) = text.get(name) else { continue };
            if !found.iter().any(|known| known.to_lowercase() == name.to_lowercase()) {
                found.push(name.to_owned());
            }
        }
    }
    found
}

/// The people `text` mentions, in the order of their first mention. A mention matches a person whose name is the
/// same, ignoring case; mentions of no one are left out.
pub fn mentioned(text: &str, people: &[Person]) -> Vec<PersonId> {
    let mut found = Vec::new();
    for name in mention_names(text) {
        let person = people.iter().find(|person| person.name.to_lowercase() == name.to_lowercase());
        if let Some(person) = person
            && !found.contains(&person.id)
        {
            found.push(person.id);
        }
    }
    found
}

fn checked_name(name: &str) -> Result<String, CommandError> {
    let name: String = name.trim().chars().take(MAX_NAME_CHARS).collect();
    if name.is_empty() {
        return Err(CommandError("a person needs a name".into()));
    }
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::author::{Author, Stamp};
    use crate::command::{self, Command};

    #[test]
    fn mentions_name_people_by_handle_or_full_name_once_each() {
        let people = vec![
            Person { id: PersonId::LOCAL, name: "Isaac".into() },
            Person { id: PersonId(7), name: "Ana María".into() },
        ];
        let text = "@isaac and @{Ana María}: check this. @isaac again, @nobody, a@b.c";
        assert_eq!(mentioned(text, &people), vec![PersonId::LOCAL, PersonId(7)]);
        assert!(mentioned("`@isaac` in code", &people).is_empty());
    }

    fn run(ws: &mut Workspace, command: PeopleCommand) -> Result<Outcome, CommandError> {
        command::apply(ws, &Command::People(command), &Stamp::new(Author::User, 1))
    }

    #[test]
    fn an_added_person_gets_a_fresh_id_and_can_be_renamed() {
        let mut ws = Workspace::default();
        ws.add_project("Manor");
        let added = run(&mut ws, PeopleCommand::Add(PersonAdd { name: "  Ana Ruiz ".into() })).unwrap().people[0];
        assert_ne!(added, PersonId::LOCAL);
        assert_eq!(ws.people.iter().find(|person| person.id == added).unwrap().name, "Ana Ruiz");
        run(&mut ws, PeopleCommand::Rename(PersonRename { person: added, name: "Ana".into() })).unwrap();
        assert_eq!(ws.people.iter().find(|person| person.id == added).unwrap().name, "Ana");
    }

    #[test]
    fn a_person_needs_a_name_and_renaming_a_stranger_is_refused() {
        let mut ws = Workspace::default();
        assert!(run(&mut ws, PeopleCommand::Add(PersonAdd { name: "  ".into() })).is_err());
        let stranger = PersonRename { person: PersonId(77), name: "Bo".into() };
        assert!(run(&mut ws, PeopleCommand::Rename(stranger)).is_err());
        assert_eq!(ws.people.len(), 1, "only the local user");
    }

    #[test]
    fn an_added_person_can_be_assigned_to_a_task() {
        use crate::kinds::{TodoCommand, TodoList};
        let mut ws = Workspace::default();
        let board = ws.add_project("Manor");
        let person = run(&mut ws, PeopleCommand::Add(PersonAdd { name: "Ana".into() })).unwrap().people[0];
        let stamp = Stamp::new(Author::User, 1);
        let kind = crate::ItemKind::Todo(TodoList::default());
        let create = command::ItemCreate { board, kind, pos: None, size: None, name: None, wall: None, index: None };
        let list = command::apply(&mut ws, &Command::ItemCreate(create), &stamp).unwrap().items[0];
        let add = crate::kinds::todo::TodoTaskAdd { board, item: list, text: "Dig".into(), ..Default::default() };
        let task = command::apply(&mut ws, &Command::Todo(TodoCommand::TaskAdd(add)), &stamp).unwrap().parts[0];
        let assign = crate::kinds::todo::TodoTaskUpdate {
            board,
            item: list,
            task: crate::ids::TaskId(task),
            assignees: Some(vec![person]),
            ..Default::default()
        };
        command::apply(&mut ws, &Command::Todo(TodoCommand::TaskUpdate(assign)), &stamp).unwrap();
    }
    /// Ana, added to the people list, with a card of each kind that names a person by id.
    struct Cast {
        ws: Workspace,
        board: crate::BoardId,
        ana: PersonId,
        todo: crate::Id,
        kanban: crate::Id,
        ticket: crate::Id,
        table: crate::Id,
        note: crate::Id,
    }

    fn stamp() -> Stamp {
        Stamp::new(Author::User, 1)
    }

    fn cast() -> Cast {
        use crate::ids::{ColumnId, RowId};
        use crate::kinds::table::{ColumnKind, Table, TableColumn, TableRow};
        use crate::kinds::{Kanban, KanbanColumn, Task, Ticket, TodoList};
        let mut ws = Workspace::default();
        let board = ws.add_project("Manor");
        let ana = run(&mut ws, PeopleCommand::Add(PersonAdd { name: "Ana".into() })).unwrap().people[0];
        let mut create = |kind: crate::ItemKind| {
            let create = command::ItemCreate { board, kind, pos: None, size: None, name: None, wall: None, index: None };
            command::apply(&mut ws, &Command::ItemCreate(create), &stamp()).unwrap().items[0]
        };
        let task = Task { text: "Dig".into(), assignees: vec![PersonId::LOCAL, ana], ..Default::default() };
        let todo = create(crate::ItemKind::Todo(TodoList { tasks: vec![task], ..Default::default() }));
        let column = KanbanColumn { id: Default::default(), name: "To do".into(), color: None };
        let ticket_in_kanban = Ticket { title: "Fog".into(), assignees: vec![ana], ..Default::default() };
        let kanban = Kanban { columns: vec![column], tickets: vec![ticket_in_kanban], ..Default::default() };
        let kanban = create(crate::ItemKind::Kanban(kanban));
        let ticket = create(crate::ItemKind::Ticket(Ticket { title: "Bats".into(), assignees: vec![ana], ..Default::default() }));
        let owner = TableColumn { id: ColumnId(1), kind: ColumnKind::Person, ..TableColumn::named("Owner") };
        let cells = [(ColumnId(1), format!("{},{}", PersonId::LOCAL, ana))].into();
        let row = TableRow { id: RowId(1), cells, ..Default::default() };
        let table = create(crate::ItemKind::Table(Table { columns: vec![owner], rows: vec![row], ..Default::default() }));
        let note = create(crate::ItemKind::Note { text: "Boo".into() });
        let mut cast = Cast { ws, board, ana, todo, kanban, ticket, table, note };
        cast.react(PersonId::LOCAL, "👍");
        cast.react(ana, "👍");
        cast.react(ana, "👻");
        cast
    }

    impl Cast {
        fn react(&mut self, person: PersonId, emoji: &str) {
            use crate::reactions::{ReactionCommand, ReactionSet};
            let set = ReactionSet { board: self.board, item: self.note, emoji: Some(emoji.into()), person: Some(person) };
            command::apply(&mut self.ws, &Command::Reaction(ReactionCommand::Set(set)), &stamp()).unwrap();
        }

        fn doc(&self) -> &crate::Document {
            &self.ws.board(self.board).unwrap().doc
        }
    }

    #[test]
    fn removing_a_person_takes_them_off_every_task_ticket_cell_and_reaction() {
        use crate::ItemKind;
        let mut cast = cast();
        run(&mut cast.ws, PeopleCommand::Remove(PersonRemove { person: cast.ana })).unwrap();
        assert!(cast.ws.people.iter().all(|person| person.id != cast.ana));
        let doc = cast.doc();
        let ItemKind::Todo(list) = &doc.item(cast.todo).unwrap().kind else { panic!("a to-do list") };
        assert_eq!(list.tasks[0].assignees, vec![PersonId::LOCAL], "only the others stay on the task");
        let ItemKind::Kanban(kanban) = &doc.item(cast.kanban).unwrap().kind else { panic!("a kanban") };
        assert!(kanban.tickets[0].assignees.is_empty());
        let ItemKind::Ticket(ticket) = &doc.item(cast.ticket).unwrap().kind else { panic!("a ticket card") };
        assert!(ticket.assignees.is_empty());
        let ItemKind::Table(table) = &doc.item(cast.table).unwrap().kind else { panic!("a table") };
        assert_eq!(table.rows[0].cells[&table.columns[0].id], "0", "the person cell keeps the others' ids");
        let reactions = &doc.item(cast.note).unwrap().reactions;
        assert_eq!(reactions.len(), 1, "a reaction only they gave is gone");
        assert_eq!((reactions[0].emoji.as_str(), reactions[0].people.clone()), ("👍", vec![PersonId::LOCAL]));
    }

    #[test]
    fn removing_a_person_empties_a_person_cell_that_only_named_them_and_leaves_odd_cells_alone() {
        use crate::ItemKind;
        let mut cast = cast();
        let table = cast.table;
        let board = cast.board;
        let ItemKind::Table(before) = &cast.doc().item(table).unwrap().kind else { panic!("a table") };
        let column = before.columns[0].id;
        let ana = cast.ana;
        let doc = &mut cast.ws.board_mut(board).unwrap().doc;
        let ItemKind::Table(table) = &mut doc.item_mut(table).unwrap().kind else { panic!("a table") };
        table.rows[0].cells.insert(column, ana.0.to_string());
        let odd = crate::kinds::table::TableRow {
            id: crate::ids::RowId(2),
            cells: [(column, "Ana, Me".to_owned())].into(),
            ..Default::default()
        };
        table.rows.push(odd);
        run(&mut cast.ws, PeopleCommand::Remove(PersonRemove { person: ana })).unwrap();
        let ItemKind::Table(table) = &cast.doc().item(cast.table).unwrap().kind else { panic!("a table") };
        assert_eq!(table.rows[0].cells[&column], "", "a cell that only named them is empty");
        assert_eq!(table.rows[1].cells[&column], "Ana, Me", "text that is not a list of ids is not touched");
    }

    #[test]
    fn the_local_user_and_a_stranger_cannot_be_removed() {
        let mut cast = cast();
        let people_before = cast.ws.people.clone();
        let local = run(&mut cast.ws, PeopleCommand::Remove(PersonRemove { person: PersonId::LOCAL }));
        assert!(local.unwrap_err().0.contains("renamed"), "Me can only be renamed");
        assert!(run(&mut cast.ws, PeopleCommand::Remove(PersonRemove { person: PersonId(999) })).is_err());
        assert_eq!(cast.ws.people, people_before);
    }

    #[test]
    fn a_card_restored_from_the_trash_does_not_bring_a_removed_person_back() {
        use crate::ItemKind;
        let mut cast = cast();
        let delete = command::ItemsDelete { board: cast.board, items: vec![cast.todo] };
        command::apply(&mut cast.ws, &Command::ItemsDelete(delete), &stamp()).unwrap();
        run(&mut cast.ws, PeopleCommand::Remove(PersonRemove { person: cast.ana })).unwrap();
        let entries = cast.ws.trash.iter().map(|entry| entry.id).collect();
        let restore = crate::trash::TrashRestore { entries };
        let restore = Command::Trash(crate::trash::TrashCommand::Restore(restore));
        command::apply(&mut cast.ws, &restore, &stamp()).unwrap();
        let ItemKind::Todo(list) = &cast.doc().item(cast.todo).unwrap().kind else { panic!("a to-do list") };
        assert_eq!(list.tasks[0].assignees, vec![PersonId::LOCAL]);
    }
}

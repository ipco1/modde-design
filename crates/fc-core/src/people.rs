//! The workspace's people list: who can be assigned to a task or ticket (DR5.13, DR5.15) and mentioned (DR6.7).
//! It starts with the local user ("Me", `PersonId::LOCAL`). People are added by name, here and over MCP, until
//! accounts and invites exist (DR10).
//!
//! [`PeopleCommand`] is wrapped by `Command::People` and serialized as `{"type": "people", "op": "add", ...}`; the
//! MCP tool of an op is `people_<op>` (`people_add`, `people_rename`).
// ponytail: no removal yet. Removing someone means taking them off every task, ticket and comment on every board;
// it comes with the members list of DR10.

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
}

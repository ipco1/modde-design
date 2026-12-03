//! Taking someone out of the people list (`PeopleCommand::Remove`). A person is named by id in four places: the
//! assignees of a to-do task, kanban ticket and ticket card, the person cells of a table, and the reactions on an
//! item. All of them let go of the person on every board, and on what the trash holds, so restoring a deleted card
//! doesn't bring back someone who is gone. A mention in text is the name as typed, and stays as it is.

use crate::command::{CommandError, Outcome};
use crate::ids::PersonId;
use crate::kinds::table::{ColumnKind, cell};
use crate::model::{Document, Item, ItemKind};
use crate::trash::Trashed;
use crate::workspace::Workspace;

/// Removes `person` from the list and from everything that names them. Refuses the local user and a stranger.
pub(super) fn remove(ws: &mut Workspace, person: PersonId) -> Result<Outcome, CommandError> {
    if person == PersonId::LOCAL {
        return Err(CommandError("the local user (\"Me\") can be renamed but not removed".into()));
    }
    let Some(position) = ws.people.iter().position(|known| known.id == person) else {
        return Err(CommandError(format!("person {person} is not in the people list")));
    };
    ws.people.remove(position);
    for board in ws.boards.values_mut() {
        forget_in_document(&mut board.doc, person);
    }
    for entry in &mut ws.trash {
        match &mut entry.content {
            Trashed::Items(trashed) => {
                trashed.items.iter_mut().for_each(|trashed_item| forget_in_item(&mut trashed_item.item, person));
                trashed.boards.iter_mut().for_each(|board| forget_in_document(&mut board.doc, person));
            }
            Trashed::Project(project) => {
                project.boards.iter_mut().for_each(|board| forget_in_document(&mut board.doc, person));
            }
            Trashed::Composition(_) => {}
        }
    }
    Ok(Outcome::default())
}

fn forget_in_document(doc: &mut Document, person: PersonId) {
    doc.items.iter_mut().for_each(|item| forget_in_item(item, person));
}

fn forget_in_item(item: &mut Item, person: PersonId) {
    for reaction in &mut item.reactions {
        reaction.people.retain(|reacted| *reacted != person);
    }
    // A reaction nobody gave any more is gone, as when the last person takes theirs back (`reactions::set_reaction`).
    item.reactions.retain(|reaction| !reaction.people.is_empty());
    match &mut item.kind {
        ItemKind::Todo(list) => list.tasks.iter_mut().for_each(|task| task.assignees.retain(|other| *other != person)),
        ItemKind::Kanban(kanban) => {
            kanban.tickets.iter_mut().for_each(|ticket| ticket.assignees.retain(|other| *other != person));
        }
        ItemKind::Ticket(ticket) => ticket.assignees.retain(|other| *other != person),
        ItemKind::Table(table) => forget_in_table(table, person),
        // No person is named by id in these.
        ItemKind::Note { .. }
        | ItemKind::Scene { .. }
        | ItemKind::Text { .. }
        | ItemKind::Rect { .. }
        | ItemKind::Ellipse
        | ItemKind::Path { .. }
        | ItemKind::Media { .. }
        | ItemKind::Wall { .. }
        | ItemKind::BoardRef { .. }
        | ItemKind::BoardShortcut { .. }
        | ItemKind::Page(_)
        | ItemKind::Bookmark(_)
        | ItemKind::Map(_)
        | ItemKind::File(_)
        | ItemKind::ImageStack(_)
        | ItemKind::Swatch(_)
        | ItemKind::Font(_)
        | ItemKind::Drawing(_)
        | ItemKind::Comment(_)
        | ItemKind::Audio(_)
        | ItemKind::GuideStep(_)
        | ItemKind::Frame(_)
        | ItemKind::FreeWall(_)
        | ItemKind::Zone(_)
        | ItemKind::Polygon(_)
        | ItemKind::Group(_)
        | ItemKind::Icon(_)
        | ItemKind::FramePreview(_) => {}
    }
}

/// Takes the person's id out of the cells of every person column. A cell that isn't a list of ids is left as typed.
fn forget_in_table(table: &mut crate::kinds::Table, person: PersonId) {
    let person_columns: Vec<_> =
        table.columns.iter().filter(|column| column.kind == ColumnKind::Person).map(|column| column.id).collect();
    for row in &mut table.rows {
        for column in &person_columns {
            let Some(stored) = row.cells.get_mut(column) else { continue };
            let Some(mut people) = cell::people(stored) else { continue };
            let count_before = people.len();
            people.retain(|other| *other != person);
            if people.len() == count_before {
                continue;
            }
            let ids: Vec<String> = people.iter().map(|other| other.0.to_string()).collect();
            *stored = ids.join(",");
        }
    }
}

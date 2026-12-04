//! Duplicating a version as something new (I5.6): the version's project comes in as a new project, or its board as a
//! new board next to the current one. Nothing that exists now is replaced, so a person can compare the two or take
//! pieces from the old one.
//!
//! A project copy follows the project duplicate (`project_copy`: fresh board, colour, font and label ids, no comment
//! cards). A board copy keeps the board's canvas and settings, drops its cards for boards inside it (the version
//! holds only that board), its comment cards and its synced-copy groups, and gets a card on the parent's canvas.

use super::{VersionRestore, refers_to_missing_board};
use crate::command::CommandError;
use crate::model::{Document, Id, ItemKind};
use crate::workspace::{BOARD_CARD_SIZE, Board, BoardId, Workspace};

/// Adds what `request` names in `version` to `ws` as a new project or board called `name`. Returns the new boards.
pub(super) fn duplicate(
    ws: &mut Workspace,
    version: &Workspace,
    request: &VersionRestore,
    name: &str,
) -> Result<Vec<BoardId>, CommandError> {
    match (request.project, request.board, request.item) {
        (Some(project), None, None) => duplicate_project(ws, version, project, name),
        (None, Some(board), None) => duplicate_board(ws, version, board, name).map(|copy| vec![copy]),
        (_, _, Some(_)) => Err(CommandError("one item can't be duplicated as a board; restore it instead".into())),
        _ => Err(CommandError("give `project` or `board` to duplicate".into())),
    }
}

/// The name a copy gets when none is given.
fn copy_name(requested: &str, original: &str) -> String {
    let requested = requested.trim();
    if requested.is_empty() { format!("{original} (earlier version)") } else { requested.to_owned() }
}

fn duplicate_project(
    ws: &mut Workspace,
    version: &Workspace,
    project: BoardId,
    name: &str,
) -> Result<Vec<BoardId>, CommandError> {
    let Some(root) = version.board(project).filter(|root| root.parent.is_none()) else {
        return Err(CommandError(format!("board {project} isn't a project in that version")));
    };
    let boards = crate::project_copy::subtree(version, project);
    if refers_to_missing_board(version, &boards) {
        return Err(CommandError("that version holds one board only; duplicate the board instead".into()));
    }
    let name = copy_name(name, &root.name);
    // The version's ids may be in use now by other boards, so the copy is made in a scratch workspace whose counter
    // is past both, and only the new boards move over.
    let mut scratch = version.clone();
    scratch.next_id = scratch.next_id.max(ws.next_id);
    let copies = crate::project_copy::duplicate_project(&mut scratch, project, &name).map_err(CommandError)?;
    for id in &copies {
        if let Some(board) = scratch.boards.remove(id) {
            ws.boards.insert(*id, board);
        }
    }
    let first = copies.first().copied().ok_or_else(|| CommandError("the project has no boards".into()))?;
    let after = ws.projects.iter().position(|known| *known == project).map_or(ws.projects.len(), |index| index + 1);
    ws.projects.insert(after, first);
    ws.next_id = ws.next_id.max(scratch.next_id);
    for person in &version.people {
        if !ws.people.iter().any(|known| known.id == person.id) {
            ws.people.push(person.clone());
        }
    }
    Ok(copies)
}

fn duplicate_board(
    ws: &mut Workspace,
    version: &Workspace,
    board: BoardId,
    name: &str,
) -> Result<BoardId, CommandError> {
    let Some(source) = version.board(board) else {
        return Err(CommandError(format!("board {board} isn't in that version")));
    };
    let Some(current) = ws.board(board) else {
        return Err(CommandError(format!("board {board} is gone now; duplicate its project instead")));
    };
    let parent = current.parent;
    let id = ws.alloc_id();
    let name = copy_name(name, &source.name);
    let copy = Board {
        id,
        name: name.clone(),
        kind: source.kind,
        parent,
        doc: standalone_doc(&source.doc),
        settings: source.settings.clone(),
        project: source.project.clone().filter(|_| parent.is_none()),
        created: None,
        changed: None,
        branch: None,
    };
    ws.boards.insert(id, copy);
    match parent {
        Some(parent) => put_card_on(ws, parent, id, &name),
        None => {
            let after = ws.projects.iter().position(|known| *known == board).map_or(ws.projects.len(), |i| i + 1);
            ws.projects.insert(after, id);
        }
    }
    ws.next_id = ws.next_id.max(version.next_id);
    Ok(id)
}

/// The canvas of a copy that stands on its own: no cards for boards that belong to the original, no comment cards,
/// no synced-copy groups shared with the original.
fn standalone_doc(source: &Document) -> Document {
    let mut doc = source.clone();
    let gone: Vec<Id> = doc
        .items
        .iter()
        .filter(|item| matches!(item.kind, ItemKind::BoardRef { .. } | ItemKind::Comment(_)))
        .map(|item| item.id)
        .collect();
    doc.remove(&gone);
    for item in &mut doc.items {
        item.synced = None;
    }
    doc
}

/// Puts the card of board `child` on its parent's canvas, right of what is there.
fn put_card_on(ws: &mut Workspace, parent: BoardId, child: BoardId, name: &str) {
    let Some(doc) = ws.board_mut(parent).map(|parent| &mut parent.doc) else { return };
    let at = crate::command::free_spot(doc) + BOARD_CARD_SIZE * 0.5;
    let card = doc.add_item(ItemKind::BoardRef { board: child }, at, BOARD_CARD_SIZE);
    if let Some(item) = doc.item_mut(card) {
        item.name = name.to_owned();
    }
}

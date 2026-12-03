//! Boards a command changes without naming them. `command::stamp_changes` marks the board a command names and its
//! project as changed; this module finds the others, so "edited 5 min ago" on Home and in the History stays true:
//!
//! - deleting or moving a board changes the parent and the project it leaves (its card goes from there);
//! - moving a board changes the parent it lands in (its card appears there);
//! - editing a project colour changes the project that holds the colour.
//!
//! The boards a command leaves are found before it runs, because afterwards the tree is different (the deleted board
//! is gone and the moved one has another parent). The board a move lands in is found after it.

use crate::author::Stamp;
use crate::command::{BoardDelete, BoardMove, Command};
use crate::ids::ColorId;
use crate::project_info::ProjectCommand;
use crate::workspace::{BoardId, Workspace};

/// The boards `cmd` leaves changed that exist before it runs: call it before `apply_unstamped`.
pub(crate) fn changed_before(ws: &Workspace, cmd: &Command) -> Vec<BoardId> {
    match cmd {
        Command::BoardDelete(BoardDelete { board }) | Command::BoardMove(BoardMove { board, .. }) => {
            let parent = ws.board(*board).and_then(|found| found.parent);
            let project = ws.project_of(*board);
            // A project has no parent and is its own project: nothing above it changes.
            [parent, Some(project)].into_iter().flatten().filter(|above| above != board).collect()
        }
        Command::Project(ProjectCommand::ColorUpdate(update)) => project_with_color(ws, update.color).into_iter().collect(),
        _ => Vec::new(),
    }
}

/// The board `cmd` puts something in, which its own board doesn't name: the parent a moved board landed in. Call it
/// after `apply_unstamped`.
pub(crate) fn changed_after(ws: &Workspace, cmd: &Command) -> Option<BoardId> {
    let Command::BoardMove(BoardMove { board, .. }) = cmd else { return None };
    ws.board(*board).and_then(|moved| moved.parent)
}

/// Marks `boards` changed by `stamp`. A board that is gone (trashed with its parent) is skipped.
pub(crate) fn mark_changed(ws: &mut Workspace, boards: &[BoardId], stamp: &Stamp) {
    for board in boards {
        if let Some(found) = ws.board_mut(*board) {
            found.changed = Some(stamp.clone());
        }
    }
}

/// The project whose colours include `color`.
fn project_with_color(ws: &Workspace, color: ColorId) -> Option<BoardId> {
    let holds_color = |project: &&BoardId| ws.project_info(**project).colors.iter().any(|known| known.id == color);
    ws.projects.iter().find(holds_color).copied()
}

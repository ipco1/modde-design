//! The three-way comparison of a branch with its main: which units changed on which side.

use super::units::{Snapshot, UnitKey, snapshot};
use super::{BranchLink, link_of};
use crate::command::CommandError;
use crate::workspace::{BoardId, Workspace};
use std::collections::BTreeSet;

/// How a unit that differs between main and the branch stands against the base.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Status {
    /// Only main changed it: an update brings it into the branch.
    MainOnly,
    /// Only the branch changed it: a merge brings it into main.
    BranchOnly,
    /// Both changed it, differently.
    Conflict,
}

/// One unit that differs between main and the branch (0 = absent).
pub(super) struct Verdict {
    pub key: UnitKey,
    pub base: u64,
    pub main: u64,
    pub branch: u64,
    pub status: Status,
}

/// Main and a branch read into units, and what differs.
pub(super) struct Compared {
    pub main: Snapshot,
    pub branch: Snapshot,
    pub verdicts: Vec<Verdict>,
}

/// Reads main and the branch and lists every unit they disagree on. Items and links of a board that one side
/// doesn't have are left out: the board's own unit decides, and a board that comes in brings its cards with it.
pub(super) fn compare(ws: &Workspace, link: &BranchLink, branch: BoardId) -> Result<Compared, CommandError> {
    if ws.board(link.main).is_none_or(|main| main.parent.is_some()) {
        return Err(CommandError(format!("the main project {} of this branch is gone", link.main)));
    }
    let main = snapshot(ws, link.main, None);
    let inverse = link.ids.inverse();
    let branch_side = snapshot(ws, branch, Some(&inverse));
    let keys: BTreeSet<&UnitKey> =
        main.units.keys().chain(branch_side.units.keys()).chain(link.base.keys()).collect();
    let mut verdicts = Vec::new();
    for key in keys {
        let on_both_boards = match key {
            UnitKey::Item { board, .. } | UnitKey::Link { board, .. } => {
                main.has_board(*board) && branch_side.has_board(*board)
            }
            _ => true,
        };
        if !on_both_boards {
            continue;
        }
        let base = link.base.get(key).copied().unwrap_or(0);
        let (main_hash, branch_hash) = (main.hash(key), branch_side.hash(key));
        if main_hash == branch_hash {
            continue;
        }
        let status = if branch_hash == base {
            Status::MainOnly
        } else if main_hash == base {
            Status::BranchOnly
        } else {
            Status::Conflict
        };
        verdicts.push(Verdict { key: key.clone(), base, main: main_hash, branch: branch_hash, status });
    }
    Ok(Compared { main, branch: branch_side, verdicts })
}

/// [`compare`] for the branch `branch` of `ws`.
pub(super) fn compare_branch(ws: &Workspace, branch: BoardId) -> Result<(BranchLink, Compared), CommandError> {
    let link = link_of(ws, branch)?.clone();
    let compared = compare(ws, &link, branch)?;
    Ok((link, compared))
}

/// The label of a unit, from the side that has it.
pub(super) fn unit_label(compared: &Compared, key: &UnitKey) -> String {
    let found = compared.branch.units.get(key).or_else(|| compared.main.units.get(key));
    found.map_or_else(|| key.to_string(), |unit| unit.label.clone())
}

/// The name of a board given by main's id: main's board, or the branch's own board (one made on the branch has the
/// same id on both sides of the comparison).
pub(super) fn board_name(ws: &Workspace, link: &BranchLink, board: BoardId) -> String {
    let own = ws.board(board).or_else(|| link.ids.boards.get(&board).and_then(|branch| ws.board(*branch)));
    own.map_or_else(|| format!("board {board}"), |found| found.name.clone())
}

/// One line for a unit: "item:12:5 · Note \u{201c}Hi\u{201d} on \u{201c}Cellar\u{201d}".
pub(super) fn describe(ws: &Workspace, link: &BranchLink, compared: &Compared, key: &UnitKey) -> String {
    let label = unit_label(compared, key);
    match key {
        UnitKey::Item { board, .. } | UnitKey::Link { board, .. } => {
            format!("{key} \u{b7} {label} on \u{201c}{}\u{201d}", board_name(ws, link, *board))
        }
        _ => format!("{key} \u{b7} {label}"),
    }
}

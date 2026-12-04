//! Reading branches: the list (`branch_list`) and the review of one (`branch_review`, the review window).

use super::plan::{Compared, Status, board_name, compare, compare_branch, unit_label};
use super::units::UnitKey;
use super::{BranchLink, BranchState, Choice, Op, link_of};
use crate::author::Stamp;
use crate::model::ItemKind;
use crate::workspace::{BoardId, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;

/// Lists branches (Branches ▸ the list). Without `project`, every branch in the workspace.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BranchListArgs {
    /// A project: only its branches. Give a branch to list the branches of its main project.
    #[serde(default)]
    pub project: Option<BoardId>,
}

/// Reads what changed on a branch and on main since they last agreed, per board: the review window.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BranchReviewArgs {
    /// The branch (its project board).
    pub branch: BoardId,
}

/// The reads, for the live app (`Request::Branch`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "read", rename_all = "snake_case")]
pub enum BranchRead {
    List(BranchListArgs),
    Review(BranchReviewArgs),
}

/// Answers a read as JSON.
pub fn answer(ws: &Workspace, read: &BranchRead) -> Result<Value, String> {
    match read {
        BranchRead::List(args) => to_json(list(ws, args)),
        BranchRead::Review(args) => review(ws, args.branch).map_err(|e| e.0).and_then(to_json),
    }
}

fn to_json(value: impl Serialize) -> Result<Value, String> {
    serde_json::to_value(value).map_err(|e| e.to_string())
}

/// One branch in the list.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub struct BranchSummary {
    /// The branch's project board.
    pub branch: BoardId,
    /// The project it was branched from.
    pub main: BoardId,
    pub name: String,
    pub main_name: String,
    pub state: BranchState,
    pub created: Stamp,
    /// The last merge into main.
    pub merged: Option<Stamp>,
    /// Units changed on the branch since it and main last agreed (a merge would bring them in).
    pub ahead: usize,
    /// Units changed on main since (an update would bring them in).
    pub behind: usize,
    /// Units changed on both: each needs a choice.
    pub conflicts: usize,
    /// An update or merge is held for conflicts.
    pub held: Option<Op>,
}

/// The branches in `ws`, in the order of the projects.
pub fn list(ws: &Workspace, args: &BranchListArgs) -> Vec<BranchSummary> {
    let wanted_main = args.project.map(|project| {
        ws.board(project).and_then(|board| board.branch.as_ref()).map_or(project, |link| link.main)
    });
    let mut rows = Vec::new();
    for project in &ws.projects {
        let Some(link) = ws.board(*project).and_then(|board| board.branch.as_ref()) else { continue };
        if wanted_main.is_some_and(|main| main != link.main) {
            continue;
        }
        rows.push(summary(ws, *project, link));
    }
    rows
}

fn summary(ws: &Workspace, branch: BoardId, link: &BranchLink) -> BranchSummary {
    let (mut ahead, mut behind, mut conflicts) = (0, 0, 0);
    if let Ok(compared) = compare(ws, link, branch) {
        for verdict in &compared.verdicts {
            match verdict.status {
                Status::MainOnly => behind += 1,
                Status::BranchOnly => ahead += 1,
                Status::Conflict => {
                    ahead += 1;
                    behind += 1;
                    conflicts += 1;
                }
            }
        }
    }
    BranchSummary {
        branch,
        main: link.main,
        name: link.name.clone(),
        main_name: ws.board(link.main).map_or_else(String::new, |main| main.name.clone()),
        state: link.state,
        created: link.created.clone(),
        merged: link.merged.clone(),
        ahead,
        behind,
        conflicts,
        held: link.pending.as_ref().map(|held| held.op),
    }
}

/// How a side differs from the base for a unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    Added,
    Changed,
    Removed,
}

impl ChangeKind {
    /// `None`: the side still has what the base had.
    fn of(base: u64, now: u64) -> Option<ChangeKind> {
        match (base, now) {
            (base, now) if base == now => None,
            (0, _) => Some(ChangeKind::Added),
            (_, 0) => Some(ChangeKind::Removed),
            _ => Some(ChangeKind::Changed),
        }
    }
}

/// One unit that differs, as the review window lists it under its board.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub struct ChangeRow {
    /// The unit's id, for `branch_resolve`: `item:12:5`, `board:12`, `fields`, `color:7`…
    pub unit: String,
    /// The board it is on (main's id; a board made on the branch has its own). `None` for the project's fields,
    /// colours, fonts, labels, variables and text styles.
    pub board: Option<BoardId>,
    pub board_name: String,
    /// "Note “Buy candles”".
    pub label: String,
    /// What main did to it since the base; `None` when it didn't touch it.
    pub main: Option<ChangeKind>,
    /// What the branch did to it; `None` when it didn't touch it.
    pub branch: Option<ChangeKind>,
    /// Both sides changed it differently: it needs a choice.
    pub is_conflict: bool,
    /// The choice made so far for the held update or merge.
    pub keep: Option<Choice>,
}

/// A choice made so far.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub struct ChosenRow {
    pub unit: String,
    pub keep: Choice,
}

/// A held update or merge.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub struct PendingView {
    pub op: Op,
    pub chosen: Vec<ChosenRow>,
    /// Conflicts still without a choice.
    pub missing: usize,
}

/// What a review shows.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub struct BranchReview {
    pub branch: BoardId,
    pub main: BoardId,
    pub name: String,
    pub main_name: String,
    pub state: BranchState,
    /// Every unit that differs between main and the branch, grouped by board (rows of one board are together).
    pub rows: Vec<ChangeRow>,
    /// Units changed on the branch (a merge brings them in).
    pub ahead: usize,
    /// Units changed on main (an update brings them in).
    pub behind: usize,
    pub conflicts: usize,
    /// Comment threads on the branch a merge would bring over (their layer is in main).
    pub comments: usize,
    pub pending: Option<PendingView>,
}

/// What differs between a branch and its main, per board, with the conflicts marked (`branch_review`).
pub fn review(ws: &Workspace, branch: BoardId) -> Result<BranchReview, crate::command::CommandError> {
    let link = link_of(ws, branch)?.clone();
    let (_, compared) = compare_branch(ws, branch)?;
    let held = link.pending.as_ref();
    let mut rows: Vec<ChangeRow> = compared
        .verdicts
        .iter()
        .map(|verdict| {
            let key = &verdict.key;
            let board = key.board();
            ChangeRow {
                unit: key.to_string(),
                board,
                board_name: board.map_or_else(String::new, |board| board_name(ws, &link, board)),
                label: unit_label(&compared, key),
                main: ChangeKind::of(verdict.base, verdict.main),
                branch: ChangeKind::of(verdict.base, verdict.branch),
                is_conflict: verdict.status == Status::Conflict,
                keep: held.and_then(|held| held.choices.get(key).copied()),
            }
        })
        .collect();
    // Rows of one board together, the board's own change first; the project's rows first of all.
    rows.sort_by(|a, b| {
        let order = |row: &ChangeRow| (row.board, row.unit.parse::<UnitKey>().map(|key| key.rank()).unwrap_or(9));
        order(a).cmp(&order(b)).then_with(|| a.unit.cmp(&b.unit))
    });
    let (mut ahead, mut behind, mut conflicts) = (0, 0, 0);
    for verdict in &compared.verdicts {
        match verdict.status {
            Status::MainOnly => behind += 1,
            Status::BranchOnly => ahead += 1,
            Status::Conflict => {
                ahead += 1;
                behind += 1;
                conflicts += 1;
            }
        }
    }
    let pending = held.map(|held| PendingView {
        op: held.op,
        chosen: held
            .choices
            .iter()
            .map(|(unit, keep)| ChosenRow { unit: unit.to_string(), keep: *keep })
            .collect(),
        missing: rows.iter().filter(|row| row.is_conflict && row.keep.is_none()).count(),
    });
    Ok(BranchReview {
        branch,
        main: link.main,
        name: link.name.clone(),
        main_name: ws.board(link.main).map_or_else(String::new, |main| main.name.clone()),
        state: link.state,
        rows,
        ahead,
        behind,
        conflicts,
        comments: comments_to_bring(&compared),
        pending,
    })
}

/// How many threads of the branch a merge would bring over: the board and the layer they are about are in main
/// (or come in with the merge).
fn comments_to_bring(compared: &Compared) -> usize {
    let layers: BTreeSet<(BoardId, u64)> = compared
        .main
        .units
        .keys()
        .chain(compared.branch.units.keys())
        .filter_map(|key| match key {
            UnitKey::Item { board, item } => Some((*board, *item)),
            _ => None,
        })
        .collect();
    compared
        .branch
        .comments
        .iter()
        .filter(|(board, comment)| {
            let anchor = match &comment.kind {
                ItemKind::Comment(thread) => thread.anchor,
                _ => None,
            };
            compared.main.has_board(*board) && anchor.is_none_or(|anchor| layers.contains(&(*board, anchor)))
        })
        .count()
}

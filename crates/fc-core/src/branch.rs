//! Branches (DR I6.1–I6.10): a copy of a Design project to work on without touching the original (the *main*
//! project), then brought back by a review and a merge, Figma style.
//!
//! # Model
//!
//! A branch is a project of its own in the same workspace: [`project_copy`](crate::project_copy) makes it, and its
//! top-level board carries a [`BranchLink`] (`Board::branch`) with
//!
//! - `main`: the project it was branched from;
//! - `ids`: which new id every board, colour, font, label and synced group of the copy got (main → branch). Item,
//!   link and comment ids are per board and stay as they are, so they need no map;
//! - `base`: a fingerprint (a 64-bit hash) of every *unit* of main at branch time, and again after each update or
//!   merge for the units that were brought in step. It is what makes the merge three-way without keeping a second
//!   copy of main: a unit changed on one side only has a hash different from the base on that side only;
//! - `pending`: an update or merge held for conflicts, with the choices made so far (I6.10).
//!
//! A *unit* is the smallest thing that changes alone (`units.rs`): a board's own fields, one item, one link, the
//! project's fields, one project colour, font, label, variable or text style. Units are compared in main's ids, so
//! a branch unit is first translated back with the inverse of `ids`.
//!
//! # Three-way, per unit
//!
//! With `base`, `main` and `branch` hashes (0 = absent): equal on both sides → nothing; changed on one side only →
//! that side wins; changed on both and different → a *conflict* the user settles with [`Choice::Main`] or
//! [`Choice::Branch`]. [`BranchCommand::Update`] brings main's changes into the branch; [`BranchCommand::Merge`]
//! brings the branch's into main. Either one with an unsettled conflict is *held* (nothing at all is applied, so
//! cancelling leaves main and the branch exactly as they were): [`BranchCommand::Resolve`] adds choices, and the
//! operation finishes by itself once every conflict has one; [`BranchCommand::Cancel`] drops it.
//!
//! # Ids and sync
//!
//! The commands carry intent and ids, never values: every replica that applies the same command to the same
//! workspace gets the same result (code-style 8.2). New ids are drawn in sorted order. To keep the items of main and
//! of a branch apart, a branch's boards count their new item ids from a block of [`ID_SPACE`] ids of its own
//! (above every id in use when it was made), so a merge never meets two different items with one id.
//!
//! # Comments (I6.9)
//!
//! A branch starts with no comments (a project copy drops them). Threads made on the branch stay on the branch;
//! a merge brings a thread over when the layer it is about exists in main afterwards.
//!
//! # Limits (ponytail)
//!
//! - Draw order is not a unit: new items go where they were in the branch, but a z-order-only change doesn't merge.
//! - Deleting a unit on one side while the other changed it is a conflict like any other.
//! - A board deleted by a merge or update is gone, not in the trash; undo brings it back.
//! - Locked items are overwritten by a merge, which the user asked for by merging.

mod apply;
mod plan;
mod read;
mod units;

#[cfg(test)]
mod tests;

pub use read::{
    BranchListArgs, BranchRead, BranchReview, BranchReviewArgs, BranchSummary, ChangeKind, ChangeRow, ChosenRow,
    PendingView, answer, list, review,
};
pub use units::UnitKey;

use crate::author::Stamp;
use crate::command::{CommandError, Outcome};
use crate::project_copy::IdMap;
use crate::workspace::{BoardId, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// Ids a branch's boards hand out for new items before they could meet main's: 2^20 per branch.
pub const ID_SPACE: u64 = 1 << 20;

/// Where a branch stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BranchState {
    /// Being worked on.
    #[default]
    Open,
    /// Merged into main at least once.
    Merged,
    /// Put away: it can't be updated or merged until it is restored.
    Archived,
}

/// Which side keeps its version of a unit changed on both.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Choice {
    /// Main's version stays (an update brings it into the branch; a merge leaves main as it is).
    Main,
    /// The branch's version stays (a merge puts it in main; an update leaves the branch as it is).
    Branch,
}

/// The two operations that can be held.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Op {
    /// Bring main's changes into the branch.
    Update,
    /// Bring the branch's changes into main.
    Merge,
}

impl Op {
    pub(crate) fn verb(self) -> &'static str {
        match self {
            Op::Update => "update",
            Op::Merge => "merge",
        }
    }
}

/// An update or merge waiting for its conflicts to be settled.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pending {
    pub op: Op,
    /// What was chosen so far, by unit.
    pub choices: BTreeMap<UnitKey, Choice>,
}

/// The ids main's entities got in the branch: main → branch, as the copy made them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BranchIds {
    #[serde(deserialize_with = "crate::int_keys::btree")]
    pub boards: BTreeMap<u64, u64>,
    #[serde(deserialize_with = "crate::int_keys::btree")]
    pub colors: BTreeMap<u64, u64>,
    #[serde(deserialize_with = "crate::int_keys::btree")]
    pub fonts: BTreeMap<u64, u64>,
    #[serde(deserialize_with = "crate::int_keys::btree")]
    pub labels: BTreeMap<u64, u64>,
    #[serde(deserialize_with = "crate::int_keys::btree")]
    pub sync_groups: BTreeMap<u64, u64>,
}

impl BranchIds {
    fn from_copy(ids: &IdMap) -> BranchIds {
        let sorted = |map: &std::collections::HashMap<u64, u64>| -> BTreeMap<u64, u64> {
            map.iter().map(|(k, v)| (*k, *v)).collect()
        };
        BranchIds {
            boards: sorted(&ids.boards),
            colors: sorted(&ids.colors),
            fonts: sorted(&ids.fonts),
            labels: sorted(&ids.labels),
            sync_groups: sorted(&ids.sync_groups),
        }
    }

    /// main → branch.
    pub(crate) fn forward(&self) -> IdMap {
        let map = |ids: &BTreeMap<u64, u64>| -> HashMap<u64, u64> { ids.iter().map(|(k, v)| (*k, *v)).collect() };
        IdMap {
            boards: map(&self.boards),
            colors: map(&self.colors),
            fonts: map(&self.fonts),
            labels: map(&self.labels),
            sync_groups: map(&self.sync_groups),
        }
    }

    /// branch → main.
    pub(crate) fn inverse(&self) -> IdMap {
        let map = |ids: &BTreeMap<u64, u64>| -> HashMap<u64, u64> { ids.iter().map(|(k, v)| (*v, *k)).collect() };
        IdMap {
            boards: map(&self.boards),
            colors: map(&self.colors),
            fonts: map(&self.fonts),
            labels: map(&self.labels),
            sync_groups: map(&self.sync_groups),
        }
    }
}

/// What makes a project a branch (`Board::branch`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BranchLink {
    /// The project it was branched from.
    pub main: BoardId,
    /// The branch's own name, as the Branches list shows it (the project is "<main> · <name>").
    pub name: String,
    #[serde(default)]
    pub state: BranchState,
    pub created: Stamp,
    /// The last merge into main.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merged: Option<Stamp>,
    pub ids: BranchIds,
    /// The fingerprint of each unit as of the last time main and the branch agreed on it; absent = 0.
    pub base: BTreeMap<UnitKey, u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending: Option<Pending>,
}

// ------------------------------------------------------------------ commands

/// Everything a user does with branches, one op each (`branch_*` tools).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum BranchCommand {
    Create(BranchCreate),
    Update(BranchUpdate),
    Merge(BranchMerge),
    Resolve(BranchResolve),
    Cancel(BranchCancel),
    Rename(BranchRename),
    Archive(BranchArchive),
    Delete(BranchDelete),
}

impl BranchCommand {
    /// The branch the command acts on (its project board); `Create` acts on none yet.
    pub fn board(&self) -> Option<BoardId> {
        match self {
            BranchCommand::Create(_) => None,
            BranchCommand::Update(c) => Some(c.branch),
            BranchCommand::Merge(c) => Some(c.branch),
            BranchCommand::Resolve(c) => Some(c.branch),
            BranchCommand::Cancel(c) => Some(c.branch),
            BranchCommand::Rename(c) => Some(c.branch),
            BranchCommand::Archive(c) => Some(c.branch),
            BranchCommand::Delete(c) => Some(c.branch),
        }
    }
}

/// One conflict settled: the unit (an id from `branch_review`, such as `item:12:5`) and the side that stays.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Resolution {
    /// A unit's id from `branch_review`'s `rows`: `item:<board>:<item>`, `link:<board>:<link>`, `board:<board>`,
    /// `fields`, `color:<id>`, `font:<id>`, `label:<id>`, `variable:<name>` or `text_style:<name>`.
    pub unit: String,
    /// `main`: main's version stays. `branch`: the branch's version stays.
    pub keep: Choice,
}

/// Makes a branch of a project: a copy to work on, linked to the original so it can be reviewed and merged back
/// (Design project menu, Branches ▸ New branch). The copy is a project named "<project> · <name>" next to the
/// original, with no comments. Answers the branch project first in `boards`, then the boards inside it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BranchCreate {
    /// The project to branch (a top-level board that isn't a branch itself).
    pub project: BoardId,
    /// The branch's name. Default: "Branch".
    #[serde(default)]
    pub name: Option<String>,
}

/// Brings main's changes into the branch (Branches ▸ Update from main). Units changed only on main come in; a unit
/// changed on both sides is a conflict: without a choice for each in `choices` the update is held (nothing changes
/// yet; settle them with `branch_resolve`, or drop it with `branch_cancel`). Answers what it did, or the conflicts
/// it waits for, in `notes`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BranchUpdate {
    /// The branch (its project board).
    pub branch: BoardId,
    /// Conflicts settled up front.
    #[serde(default)]
    pub choices: Vec<Resolution>,
}

/// Brings the branch's changes into main (Branches ▸ Merge into main). Units changed only on the branch go to main;
/// a unit changed on both is a conflict, held until each has a choice (see `branch_update`). Comment threads made on
/// the branch come along when the layer they are about is in main. The branch stays, marked merged. Answers the
/// result or the conflicts in `notes`; undoes like any change.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BranchMerge {
    pub branch: BoardId,
    #[serde(default)]
    pub choices: Vec<Resolution>,
}

/// Settles conflicts of a held update or merge (the review window's Keep main / Keep branch). When every conflict
/// has a choice the operation finishes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BranchResolve {
    pub branch: BoardId,
    pub choices: Vec<Resolution>,
}

/// Drops the held update or merge: main and the branch stay exactly as they are (the review window's Cancel).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BranchCancel {
    pub branch: BoardId,
}

/// Renames a branch (Branches ▸ Rename).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BranchRename {
    pub branch: BoardId,
    pub name: String,
}

/// Puts a branch away, or brings it back (Branches ▸ Archive / Restore). An archived branch can't be updated or
/// merged.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BranchArchive {
    pub branch: BoardId,
    /// `true` archives; `false` restores it.
    pub is_archived: bool,
}

/// Deletes a branch and everything in it (Branches ▸ Delete). It goes to the trash like any project; main is not
/// touched.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BranchDelete {
    pub branch: BoardId,
}

// ------------------------------------------------------------------ apply

/// Applies a branch command. On error nothing is changed.
pub(crate) fn apply(ws: &mut Workspace, command: &BranchCommand, stamp: &Stamp) -> Result<Outcome, CommandError> {
    match command {
        BranchCommand::Create(create) => create_branch(ws, create, stamp),
        BranchCommand::Update(update) => start(ws, update.branch, Op::Update, &update.choices, stamp),
        BranchCommand::Merge(merge) => start(ws, merge.branch, Op::Merge, &merge.choices, stamp),
        BranchCommand::Resolve(resolve) => resolve_held(ws, resolve, stamp),
        BranchCommand::Cancel(cancel) => cancel_held(ws, cancel.branch),
        BranchCommand::Rename(rename) => rename_branch(ws, rename),
        BranchCommand::Archive(archive) => archive_branch(ws, archive),
        BranchCommand::Delete(delete) => delete_branch(ws, delete.branch, stamp),
    }
}

fn error<T>(message: impl Into<String>) -> Result<T, CommandError> {
    Err(CommandError(message.into()))
}

/// The link of `branch`, or why it isn't a branch.
pub(crate) fn link_of(ws: &Workspace, branch: BoardId) -> Result<&BranchLink, CommandError> {
    match ws.board(branch) {
        None => error(format!("board {branch} does not exist")),
        Some(board) => match &board.branch {
            Some(link) => Ok(link),
            None => error(format!("project {branch} is not a branch")),
        },
    }
}

fn link_mut(ws: &mut Workspace, branch: BoardId) -> Result<&mut BranchLink, CommandError> {
    link_of(ws, branch)?;
    Ok(ws.board_mut(branch).and_then(|board| board.branch.as_mut()).expect("checked"))
}

/// "Manor · Night mode": the name of a branch's project.
fn project_name(ws: &Workspace, main: BoardId, name: &str) -> String {
    let main_name = ws.board(main).map_or("Project", |board| board.name.as_str());
    format!("{main_name} \u{b7} {name}")
}

fn create_branch(ws: &mut Workspace, create: &BranchCreate, stamp: &Stamp) -> Result<Outcome, CommandError> {
    let Some(main) = ws.board(create.project).filter(|_| ws.projects.contains(&create.project)) else {
        return error(format!("board {} is not a project", create.project));
    };
    if main.branch.is_some() {
        return error("a branch can't be branched again; branch its main project");
    }
    let name = create.name.as_deref().map(str::trim).filter(|name| !name.is_empty()).unwrap_or("Branch").to_owned();
    let display = project_name(ws, create.project, &name);
    // Above every id in use, so items made on the branch can't meet main's (see the module docs).
    let highest = ws.boards.values().map(|board| board.doc.next_id).max().unwrap_or(1);
    let space_start = (highest / ID_SPACE + 1) * ID_SPACE;
    let base: BTreeMap<UnitKey, u64> = units::snapshot(ws, create.project, None)
        .units
        .into_iter()
        .map(|(key, unit)| (key, unit.hash))
        .collect();
    let (boards, ids) = crate::project_copy::duplicate_project_mapped(ws, create.project, &display)
        .map_err(|e| CommandError(format!("could not branch project {}: {e}", create.project)))?;
    for board in &boards {
        if let Some(copy) = ws.board_mut(*board) {
            copy.doc.next_id = copy.doc.next_id.max(space_start);
        }
    }
    let link = BranchLink {
        main: create.project,
        name,
        state: BranchState::Open,
        created: stamp.clone(),
        merged: None,
        ids: BranchIds::from_copy(&ids),
        base,
        pending: None,
    };
    let Some(&root) = boards.first() else { return error("the project has no boards") };
    if let Some(root) = ws.board_mut(root) {
        root.branch = Some(link);
    }
    Ok(Outcome { boards, ..Default::default() })
}

/// Starts an update or merge with the choices the caller already has (plus the ones held from before).
fn start(
    ws: &mut Workspace,
    branch: BoardId,
    op: Op,
    given: &[Resolution],
    stamp: &Stamp,
) -> Result<Outcome, CommandError> {
    let link = link_of(ws, branch)?;
    if link.state == BranchState::Archived {
        return error("the branch is archived; restore it first");
    }
    let mut choices = match &link.pending {
        Some(held) if held.op != op => {
            return error(format!("a {} is held on this branch; settle it or cancel it first", held.op.verb()));
        }
        Some(held) => held.choices.clone(),
        None => BTreeMap::new(),
    };
    add_choices(&mut choices, given)?;
    finish(ws, branch, op, choices, stamp)
}

fn resolve_held(ws: &mut Workspace, resolve: &BranchResolve, stamp: &Stamp) -> Result<Outcome, CommandError> {
    let link = link_of(ws, resolve.branch)?;
    let Some(held) = &link.pending else {
        return error("nothing is held on this branch; start with branch_update or branch_merge");
    };
    let (op, mut choices) = (held.op, held.choices.clone());
    add_choices(&mut choices, &resolve.choices)?;
    finish(ws, resolve.branch, op, choices, stamp)
}

fn add_choices(choices: &mut BTreeMap<UnitKey, Choice>, given: &[Resolution]) -> Result<(), CommandError> {
    for resolution in given {
        let key: UnitKey = resolution.unit.parse().map_err(|e: String| CommandError(e))?;
        choices.insert(key, resolution.keep);
    }
    Ok(())
}

/// Runs the operation with these choices: done, or held for the conflicts still without one.
fn finish(
    ws: &mut Workspace,
    branch: BoardId,
    op: Op,
    choices: BTreeMap<UnitKey, Choice>,
    stamp: &Stamp,
) -> Result<Outcome, CommandError> {
    match apply::run(ws, branch, op, &choices, stamp)? {
        apply::Done::Applied { main, notes } => {
            let boards = vec![if op == Op::Merge { main } else { branch }];
            Ok(Outcome { boards, notes, ..Default::default() })
        }
        apply::Done::Held { missing } => {
            let link = link_mut(ws, branch)?;
            link.pending = Some(Pending { op, choices });
            let mut notes = vec![format!(
                "the {} is held: {} conflict{} need a choice (branch_resolve with keep main or keep branch, or branch_cancel)",
                op.verb(),
                missing.len(),
                if missing.len() == 1 { "" } else { "s" },
            )];
            notes.extend(missing);
            Ok(Outcome { notes, ..Default::default() })
        }
    }
}

fn cancel_held(ws: &mut Workspace, branch: BoardId) -> Result<Outcome, CommandError> {
    let link = link_mut(ws, branch)?;
    if link.pending.take().is_none() {
        return error("nothing is held on this branch");
    }
    Ok(Outcome { notes: vec!["cancelled; main and the branch are as they were".to_owned()], ..Default::default() })
}

fn rename_branch(ws: &mut Workspace, rename: &BranchRename) -> Result<Outcome, CommandError> {
    let name = rename.name.trim();
    if name.is_empty() {
        return error("a branch's name can't be empty");
    }
    let main = link_of(ws, rename.branch)?.main;
    let display = project_name(ws, main, name);
    link_mut(ws, rename.branch)?.name = name.to_owned();
    if let Some(board) = ws.board_mut(rename.branch) {
        board.name = display;
    }
    Ok(Outcome::default())
}

fn archive_branch(ws: &mut Workspace, archive: &BranchArchive) -> Result<Outcome, CommandError> {
    let link = link_mut(ws, archive.branch)?;
    link.state = match (archive.is_archived, link.merged.is_some()) {
        (true, _) => BranchState::Archived,
        (false, true) => BranchState::Merged,
        (false, false) => BranchState::Open,
    };
    Ok(Outcome::default())
}

fn delete_branch(ws: &mut Workspace, branch: BoardId, stamp: &Stamp) -> Result<Outcome, CommandError> {
    link_of(ws, branch)?;
    crate::trash::delete_board(ws, branch, stamp)
}

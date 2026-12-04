//! Running an update or a merge: take the units that move, write them into the other side, bring the comment
//! threads over, and move the base forward for what is now in step.

use super::plan::{Status, compare, compare_branch};
use super::units::{Extracted, LIST_FIELDS, Snapshot, UnitKey, into_space, snapshot};
use super::{BranchLink, BranchState, Choice, Op};
use crate::author::Stamp;
use crate::command::CommandError;
use crate::ids::{ColorId, FontId, LabelId};
use crate::model::{Id, Item, ItemKind};
use crate::project_copy::{IdMap, subtree};
use crate::project_info::{Label, ProjectColor, ProjectFont, ProjectInfo};
use crate::variables::{TextStyle, Variable};
use crate::workspace::{Board, BoardId, Workspace};
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// What an update or merge came to.
pub(super) enum Done {
    /// Applied. `main` is the main project, for the outcome.
    Applied { main: BoardId, notes: Vec<String> },
    /// Not applied: these conflicts (one line each) still need a choice. Nothing was changed.
    Held { missing: Vec<String> },
}

/// Which side a unit is written into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Main,
    Branch,
}

/// Runs `op` on the branch with the choices made so far. Changes nothing unless every conflict has a choice.
pub(super) fn run(
    ws: &mut Workspace,
    branch: BoardId,
    op: Op,
    choices: &BTreeMap<UnitKey, Choice>,
    stamp: &Stamp,
) -> Result<Done, CommandError> {
    let (mut link, first) = compare_branch(ws, branch)?;
    let missing: Vec<String> = first
        .verdicts
        .iter()
        .filter(|verdict| verdict.status == Status::Conflict && !choices.contains_key(&verdict.key))
        .map(|verdict| super::plan::describe(ws, &link, &first, &verdict.key))
        .collect();
    if !missing.is_empty() {
        return Ok(Done::Held { missing });
    }

    // Things made on either side get a pair on the other, then the comparison is read again in the full id map.
    extend_ids(ws, &mut link, branch);
    let compared = compare(ws, &link, branch)?;
    let mut ctx = Ctx {
        main_root: link.main,
        branch_root: branch,
        forward: link.ids.forward(),
        stamp,
        touched: BTreeSet::new(),
        notes: Vec::new(),
    };
    let mut kept_branch: HashSet<UnitKey> = HashSet::new();
    let mut actions: Vec<(Target, &UnitKey)> = Vec::new();
    let mut settled = 0;
    for verdict in &compared.verdicts {
        let choice = choices.get(&verdict.key).copied();
        settled += usize::from(verdict.status == Status::Conflict);
        match (op, verdict.status, choice) {
            (Op::Update, Status::MainOnly, _) | (Op::Update, Status::Conflict, Some(Choice::Main)) => {
                actions.push((Target::Branch, &verdict.key));
            }
            (Op::Update, Status::Conflict, Some(Choice::Branch)) => {
                kept_branch.insert(verdict.key.clone());
            }
            (Op::Merge, Status::BranchOnly, _) | (Op::Merge, Status::Conflict, Some(Choice::Branch)) => {
                actions.push((Target::Main, &verdict.key));
            }
            // Main's version stays, and the branch takes it too, so the two agree.
            (Op::Merge, Status::Conflict, Some(Choice::Main)) => actions.push((Target::Branch, &verdict.key)),
            _ => {}
        }
    }
    let source_of = |target: Target| match target {
        Target::Main => &compared.branch,
        Target::Branch => &compared.main,
    };
    // Boards first, boards that go last, so every card finds its board.
    let rank = |(target, key): &(Target, &UnitKey)| {
        let is_gone = !source_of(*target).units.contains_key(*key);
        if matches!(key, UnitKey::Board(_)) && is_gone { 4 } else { key.rank() }
    };
    actions.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| a.1.cmp(b.1)));
    for (target, key) in &actions {
        put(ws, &mut ctx, source_of(*target), *target, key);
    }
    let (moved, left) = match op {
        Op::Merge => merge_comments(ws, &mut ctx, &compared.branch, &link.ids.inverse()),
        Op::Update => (0, 0),
    };
    finalize(ws, &ctx.touched);

    link.base = new_base(ws, &link, branch, &kept_branch);
    link.pending = None;
    if op == Op::Merge {
        link.state = BranchState::Merged;
        link.merged = Some(stamp.clone());
    }
    let mut notes = ctx.notes;
    notes.insert(0, summary(op, actions.len(), settled, moved, left));
    let main = link.main;
    if op == Op::Merge
        && let Some(main_project) = ws.board_mut(main)
    {
        // Main changed too: its "last edited" follows.
        main_project.changed = Some(stamp.clone());
    }
    if let Some(board) = ws.board_mut(branch) {
        board.branch = Some(link);
    }
    Ok(Done::Applied { main, notes })
}

fn summary(op: Op, changes: usize, conflicts: usize, comments: usize, comments_left: usize) -> String {
    let (what, into) = match op {
        Op::Update => ("updated from main", "the branch"),
        Op::Merge => ("merged into main", "main"),
    };
    let mut text = format!("{what}: {changes} change{} written to {into}", if changes == 1 { "" } else { "s" });
    if conflicts > 0 {
        text.push_str(&format!(", {conflicts} conflict{} settled", if conflicts == 1 { "" } else { "s" }));
    }
    if comments > 0 {
        text.push_str(&format!(", {comments} comment thread{} came along", if comments == 1 { "" } else { "s" }));
    }
    if comments_left > 0 {
        text.push_str(&format!(", {comments_left} stayed on the branch (their layer isn't in main)"));
    }
    text
}

/// The base after the operation: every unit main and the branch now agree on takes that value; a conflict settled
/// "keep branch" in an update takes main's (the branch is deliberately ahead); the rest stays as it was.
fn new_base(ws: &Workspace, link: &BranchLink, branch: BoardId, kept_branch: &HashSet<UnitKey>) -> BTreeMap<UnitKey, u64> {
    let main_now = snapshot(ws, link.main, None);
    let branch_now = snapshot(ws, branch, Some(&link.ids.inverse()));
    let keys: BTreeSet<&UnitKey> =
        main_now.units.keys().chain(branch_now.units.keys()).chain(link.base.keys()).collect();
    let mut base = BTreeMap::new();
    for key in keys {
        let (main, branch) = (main_now.hash(key), branch_now.hash(key));
        let old = link.base.get(key).copied().unwrap_or(0);
        let new = if main == branch || kept_branch.contains(key) { main } else { old };
        if new != 0 {
            base.insert(key.clone(), new);
        }
    }
    base
}

/// Pairs every board, colour, font, label and synced group that exists on one side only with a fresh id on the
/// other, in sorted order (code-style 8.2): main's new things get an id in the branch (to be written into it), and
/// the branch's new things get an id in main (a merge writes a *copy* into main; ids are workspace-wide, so the two
/// sides can't share one). The pairs join `link.ids`, so the next update or merge sees them as the same thing.
fn extend_ids(ws: &mut Workspace, link: &mut BranchLink, branch: BoardId) {
    let main_boards = subtree(ws, link.main);
    let branch_boards = subtree(ws, branch);
    let (main_things, branch_things) = (Things::of(ws, link.main, &main_boards), Things::of(ws, branch, &branch_boards));
    let ids = &mut link.ids;
    // Main's new things: the new id is the branch's, so the map (main → branch) gets `(main_id, new)`.
    for (map, found) in [
        (&mut ids.boards, &main_things.boards),
        (&mut ids.colors, &main_things.colors),
        (&mut ids.fonts, &main_things.fonts),
        (&mut ids.labels, &main_things.labels),
        (&mut ids.sync_groups, &main_things.sync_groups),
    ] {
        let unpaired: BTreeSet<u64> = found.iter().copied().filter(|id| !map.contains_key(id)).collect();
        for id in unpaired {
            map.insert(id, ws.alloc_id());
        }
    }
    // The branch's new things: the new id is main's, so the map gets `(new, branch_id)`.
    for (map, found) in [
        (&mut ids.boards, &branch_things.boards),
        (&mut ids.colors, &branch_things.colors),
        (&mut ids.fonts, &branch_things.fonts),
        (&mut ids.labels, &branch_things.labels),
        (&mut ids.sync_groups, &branch_things.sync_groups),
    ] {
        let paired: BTreeSet<u64> = map.values().copied().collect();
        let unpaired: BTreeSet<u64> = found.iter().copied().filter(|id| !paired.contains(id)).collect();
        for id in unpaired {
            map.insert(ws.alloc_id(), id);
        }
    }
}

/// The ids of one project's boards, colours, fonts, labels and synced groups.
struct Things {
    boards: BTreeSet<u64>,
    colors: BTreeSet<u64>,
    fonts: BTreeSet<u64>,
    labels: BTreeSet<u64>,
    sync_groups: BTreeSet<u64>,
}

impl Things {
    fn of(ws: &Workspace, root: BoardId, boards: &[BoardId]) -> Things {
        let info = ws.board(root).and_then(|board| board.project.as_ref());
        let sync_groups = boards
            .iter()
            .filter_map(|board| ws.board(*board))
            .flat_map(|board| &board.doc.items)
            .filter_map(|item| item.synced.map(|group| group.0))
            .collect();
        Things {
            boards: boards.iter().copied().collect(),
            colors: info.into_iter().flat_map(|info| &info.colors).map(|color| color.id.0).collect(),
            fonts: info.into_iter().flat_map(|info| &info.fonts).map(|font| font.id.0).collect(),
            labels: info.into_iter().flat_map(|info| &info.labels).map(|label| label.id.0).collect(),
            sync_groups,
        }
    }
}

// ------------------------------------------------------------------ writing units

/// What a run needs while it writes.
struct Ctx<'a> {
    main_root: BoardId,
    branch_root: BoardId,
    /// main → branch, for writing main's units into the branch.
    forward: IdMap,
    stamp: &'a Stamp,
    /// Boards (in the id of the side written) whose cards or lines changed and need tidying.
    touched: BTreeSet<BoardId>,
    notes: Vec<String>,
}

impl Ctx<'_> {
    fn root(&self, target: Target) -> BoardId {
        match target {
            Target::Main => self.main_root,
            Target::Branch => self.branch_root,
        }
    }

    /// A board's id (main's) in the side written.
    fn board(&self, target: Target, board: BoardId) -> BoardId {
        self.pick(target, |map| &map.boards, board)
    }

    fn pick(&self, target: Target, which: fn(&IdMap) -> &HashMap<u64, u64>, id: u64) -> u64 {
        match target {
            Target::Main => id,
            Target::Branch => which(&self.forward).get(&id).copied().unwrap_or(id),
        }
    }

    /// The unit as a `T` in the ids of the side written, or a note saying it couldn't be read.
    fn read<T: DeserializeOwned>(&mut self, target: Target, key: &UnitKey, unit: &Extracted) -> Option<T> {
        let mut value = unit.value.clone();
        if target == Target::Branch {
            into_space(&mut value, &self.forward);
        }
        match serde_json::from_value(value) {
            Ok(read) => Some(read),
            Err(error) => {
                self.notes.push(format!("{key} was skipped: {error}"));
                None
            }
        }
    }
}

/// Writes one unit of `source` (or its absence) into `target`.
fn put(ws: &mut Workspace, ctx: &mut Ctx<'_>, source: &Snapshot, target: Target, key: &UnitKey) {
    let unit = source.units.get(key);
    match key {
        UnitKey::Board(board) => put_board(ws, ctx, source, target, *board, unit),
        UnitKey::Item { board, item } => put_item(ws, ctx, target, key, (*board, *item), unit),
        UnitKey::Link { board, link } => put_link(ws, ctx, target, key, (*board, *link), unit),
        UnitKey::Fields => put_fields(ws, ctx, target, unit),
        UnitKey::Color(id) => {
            let own = ctx.pick(target, |map| &map.colors, *id);
            put_listed::<ProjectColor>(ws, ctx, target, (key, unit), |info| &mut info.colors, &|c| c.id.0 == own, &|c| {
                c.id = ColorId(own)
            });
        }
        UnitKey::Font(id) => {
            let own = ctx.pick(target, |map| &map.fonts, *id);
            put_listed::<ProjectFont>(ws, ctx, target, (key, unit), |info| &mut info.fonts, &|f| f.id.0 == own, &|f| {
                f.id = FontId(own)
            });
        }
        UnitKey::Label(id) => {
            let own = ctx.pick(target, |map| &map.labels, *id);
            put_listed::<Label>(ws, ctx, target, (key, unit), |info| &mut info.labels, &|l| l.id.0 == own, &|l| {
                l.id = LabelId(own)
            });
        }
        UnitKey::Variable(name) => {
            put_listed::<Variable>(ws, ctx, target, (key, unit), |info| &mut info.variables, &|v| v.name == *name, &|_| {});
        }
        UnitKey::TextStyle(name) => {
            put_listed::<TextStyle>(ws, ctx, target, (key, unit), |info| &mut info.text_styles, &|s| s.name == *name, &|_| {});
        }
    }
}

fn put_board(
    ws: &mut Workspace,
    ctx: &mut Ctx<'_>,
    source: &Snapshot,
    target: Target,
    board: BoardId,
    unit: Option<&Extracted>,
) {
    let id = ctx.board(target, board);
    let root = ctx.root(target);
    let Some(unit) = unit else {
        if id != root {
            ws.boards.remove(&id);
            ctx.touched.remove(&id);
        }
        return;
    };
    let Some(mut meta) = ctx.read::<Board>(target, &UnitKey::Board(board), unit) else { return };
    meta.id = id;
    meta.parent = meta.parent.map(|parent| ctx.board(target, parent));
    if let Some(existing) = ws.board_mut(id) {
        existing.kind = meta.kind;
        existing.parent = meta.parent;
        existing.settings = meta.settings;
        existing.doc.timeline = meta.doc.timeline;
        existing.doc.tray = meta.doc.tray;
        if id != root {
            existing.name = meta.name;
        }
        ctx.touched.insert(id);
        return;
    }
    // A board that comes in brings its cards and lines.
    let mut items: Vec<(usize, Item)> = Vec::new();
    let mut links = Vec::new();
    for (key, unit) in &source.units {
        match key {
            UnitKey::Item { board: on, .. } if *on == board => {
                if let Some(item) = ctx.read::<Item>(target, key, unit) {
                    items.push((unit.index, item));
                }
            }
            UnitKey::Link { board: on, .. } if *on == board => {
                if let Some(link) = ctx.read::<crate::link::Link>(target, key, unit) {
                    links.push((unit.index, link));
                }
            }
            _ => {}
        }
    }
    items.sort_by_key(|(index, _)| *index);
    links.sort_by_key(|(index, _)| *index);
    meta.doc.items = items.into_iter().map(|(_, item)| item).collect();
    meta.doc.links = links.into_iter().map(|(_, link)| link).collect();
    if target == Target::Branch {
        // The copy of a main board counts its new ids in the branch's own block (see the module docs of `branch.rs`).
        let main_next = ws.board(board).map_or(1, |main| main.doc.next_id);
        meta.doc.next_id = (main_next / super::ID_SPACE + 1) * super::ID_SPACE;
    }
    meta.created = Some(ctx.stamp.clone());
    meta.changed = Some(ctx.stamp.clone());
    ws.boards.insert(id, meta);
    ctx.touched.insert(id);
}

fn put_item(
    ws: &mut Workspace,
    ctx: &mut Ctx<'_>,
    target: Target,
    key: &UnitKey,
    (board, item): (BoardId, Id),
    unit: Option<&Extracted>,
) {
    let id = ctx.board(target, board);
    let new = match unit {
        Some(unit) => match ctx.read::<Item>(target, key, unit) {
            Some(new) => Some((new, unit.index)),
            None => return,
        },
        None => None,
    };
    let Some(doc) = ws.board_mut(id).map(|found| &mut found.doc) else { return };
    match new {
        None => doc.remove(&[item]),
        Some((new, index)) => match doc.items.iter().position(|found| found.id == item) {
            Some(at) => doc.items[at] = new,
            None => doc.items.insert(index.min(doc.items.len()), new),
        },
    }
    ctx.touched.insert(id);
}

fn put_link(
    ws: &mut Workspace,
    ctx: &mut Ctx<'_>,
    target: Target,
    key: &UnitKey,
    (board, link): (BoardId, Id),
    unit: Option<&Extracted>,
) {
    let id = ctx.board(target, board);
    let new = match unit {
        Some(unit) => match ctx.read::<crate::link::Link>(target, key, unit) {
            Some(new) => Some((new, unit.index)),
            None => return,
        },
        None => None,
    };
    let Some(doc) = ws.board_mut(id).map(|found| &mut found.doc) else { return };
    match new {
        None => doc.remove_link(link),
        Some((new, index)) => match doc.links.iter().position(|found| found.id == link) {
            Some(at) => doc.links[at] = new,
            None => doc.links.insert(index.min(doc.links.len()), new),
        },
    }
    ctx.touched.insert(id);
}

/// The project's own fields: everything but the lists that are units on their own.
fn put_fields(ws: &mut Workspace, ctx: &mut Ctx<'_>, target: Target, unit: Option<&Extracted>) {
    let Some(unit) = unit else { return };
    let Some(Value::Object(new_fields)) = ctx.read::<Value>(target, &UnitKey::Fields, unit) else { return };
    let Some(info) = ws.board_mut(ctx.root(target)).map(|board| board.project.get_or_insert_with(ProjectInfo::default))
    else {
        return;
    };
    let mut current = serde_json::to_value(&*info).unwrap_or(Value::Null);
    let Some(fields) = current.as_object_mut() else { return };
    fields.retain(|name, _| LIST_FIELDS.contains(&name.as_str()));
    fields.extend(new_fields);
    match serde_json::from_value::<ProjectInfo>(current) {
        Ok(new) => *info = new,
        Err(error) => ctx.notes.push(format!("fields was skipped: {error}")),
    }
}

/// One entry of a project list (colours, fonts, labels, variables, text styles): replaced where `is_target` finds
/// it, added at its place if it is new, removed if the source has none.
fn put_listed<T: DeserializeOwned>(
    ws: &mut Workspace,
    ctx: &mut Ctx<'_>,
    target: Target,
    (key, unit): (&UnitKey, Option<&Extracted>),
    list: fn(&mut ProjectInfo) -> &mut Vec<T>,
    is_target: &dyn Fn(&T) -> bool,
    prepare: &dyn Fn(&mut T),
) {
    let new = match unit {
        Some(unit) => match ctx.read::<T>(target, key, unit) {
            Some(mut new) => {
                prepare(&mut new);
                Some((new, unit.index))
            }
            None => return,
        },
        None => None,
    };
    let Some(info) = ws.board_mut(ctx.root(target)).and_then(|board| board.project.as_mut()) else { return };
    let entries = list(info);
    let at = entries.iter().position(|entry| is_target(entry));
    match (new, at) {
        (Some((new, _)), Some(at)) => entries[at] = new,
        (Some((new, index)), None) => entries.insert(index.min(entries.len()), new),
        (None, Some(at)) => {
            entries.remove(at);
        }
        (None, None) => {}
    }
}

// ------------------------------------------------------------------ comments

/// Brings the branch's comment threads into main when the layer they are about is there (`(moved, left)`). A thread
/// main already has (from an earlier merge) is replaced by the branch's, which may have new replies.
fn merge_comments(ws: &mut Workspace, ctx: &mut Ctx<'_>, branch: &Snapshot, inverse: &IdMap) -> (usize, usize) {
    let (mut moved, mut left) = (0, 0);
    for (board, comment) in &branch.comments {
        let Some(doc) = ws.board(*board).map(|found| &found.doc) else {
            left += 1;
            continue;
        };
        let is_orphan = matches!(
            &comment.kind,
            ItemKind::Comment(thread) if thread.anchor.is_some_and(|anchor| doc.item(anchor).is_none())
        );
        let mut value = serde_json::to_value(comment).unwrap_or(Value::Null);
        into_space(&mut value, inverse);
        let Ok(thread) = serde_json::from_value::<Item>(value) else {
            left += 1;
            continue;
        };
        if is_orphan {
            left += 1;
            continue;
        }
        let Some(doc) = ws.board_mut(*board).map(|found| &mut found.doc) else { continue };
        match doc.items.iter().position(|found| found.id == thread.id) {
            Some(at) => doc.items[at] = thread,
            None => doc.items.push(thread),
        }
        ctx.touched.insert(*board);
        moved += 1;
    }
    (moved, left)
}

// ------------------------------------------------------------------ tidying

/// After units were written into these boards: cards whose wall is gone leave it, lines whose ends are gone go,
/// frames and walls fit again, comment threads follow their layers, and the id counter passes every id in use.
fn finalize(ws: &mut Workspace, touched: &BTreeSet<BoardId>) {
    for board in touched {
        let Some(found) = ws.board_mut(*board) else { continue };
        let doc = &mut found.doc;
        let orphans: Vec<Id> = doc
            .items
            .iter()
            .filter(|item| item.parent.is_some_and(|wall| !crate::wall::is_wall(doc, wall)))
            .map(|item| item.id)
            .collect();
        for id in orphans {
            if let Some(item) = doc.item_mut(id) {
                item.parent = None;
            }
        }
        let exists: HashSet<Id> = doc.items.iter().map(|item| item.id).collect();
        doc.links.retain(|link| [link.from, link.to].iter().all(|end| end.item_id().is_none_or(|id| exists.contains(&id))));
        crate::kinds::frame::settle(doc, &Default::default(), crate::kinds::frame::Adoption::Explicit);
        let highest = doc.items.iter().map(|item| item.id).chain(doc.links.iter().map(|link| link.id)).max();
        doc.next_id = doc.next_id.max(highest.map_or(1, |id| id + 1));
        crate::wall::layout(doc);
        crate::kinds::comment::follow_anchors(doc);
    }
}

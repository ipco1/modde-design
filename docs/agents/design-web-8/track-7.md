# Design web track 7 · Branches (I6.1, I6.3, I6.4, I6.6–I6.10)

Nothing here was compiled or run (owner's rule for this run). The code was written against the signatures in the
tree at `7c64e5d`; the compile step should start with the list at the end.

## Model (my judgment, as the brief allowed)

A branch is a **project of its own in the same workspace**, made by `project_copy`, whose top-level board carries a
`BranchLink` (`Board::branch`, new field). Where I differ from the suggested model: `base` is **not a saved
snapshot**. It is a map of 64-bit fingerprints, one per *unit*. A three-way merge only needs to know, per unit,
whether each side still equals the base, not what the base held, so main is never stored twice and a merge is a pure
function of the workspace (a `Command` with no file on disk, deterministic, undoable, replayable; a version on disk
would have made merge like `version_restore`, which isn't a `Command`).

- **Units** (`branch/units.rs`): a board's own fields, one item, one link, the project's fields, one project colour,
  font, label, variable or text style. Compared in main's ids: a branch unit is first translated back with the
  inverse of the id map the copy made (`BranchIds`: boards, colours, fonts, labels, synced groups). Item, link and
  comment ids are per board and stay as they are.
- **Fingerprint** leaves out stamps (`created`, `edited`), the place of a card inside a wall (`history::without_layout`)
  and id counters. FNV-1a written by hand, so a saved base stays valid across builds.
- **Three-way** (`branch/plan.rs`): equal on both sides → nothing; changed on one side → that side wins; changed on
  both and different → conflict (a delete counts as a change).
- **Ids**: a branch's boards count new item ids from a block of 2^20 ids above everything in use when it was made
  (`ID_SPACE`), so a merge never meets two different items with one id. Boards, colours, fonts, labels and synced
  groups are workspace-wide, so a merge writes a **copy with a fresh id** into main (and an update does the same into
  the branch), and the pair joins `BranchIds` so the next operation sees them as one thing. New ids are drawn in
  sorted order (code-style 8.2).
- **Held operations (I6.10)**: `Update` and `Merge` take `choices`. If a conflict has none the whole operation is
  *held*: nothing is applied (so cancelling leaves main and the branch exactly as they were), `Board::branch.pending`
  stores the choices so far, `Resolve` adds more, and the operation finishes by itself when every conflict has one.
  `Cancel` drops it. The pending state is part of the board, so undo and replicas see it.
- **After an operation** the base moves forward only for units both sides now agree on (a conflict kept "branch" in an
  update moves to main's value: the branch is deliberately ahead). Keeping main in a merge also writes main's version
  into the branch, so the two agree and nothing is asked twice.
- **Comments (I6.9)**: a project copy drops comment cards, so a branch starts with none. Threads made on the branch
  stay on it; a merge brings over those whose layer is in main afterwards (the others are counted in the notes). They
  are not units; a thread main already has from an earlier merge is replaced by the branch's.

## Rows

| Row | Status | What |
|:--|:--|:--|
| I6.1 Create a branch | done | `branch_create` / `Command::Branch(Create)`; History ▸ Branches ▸ New branch (opens the branch) |
| I6.3 Update from main | done | `branch_update`; review window ▸ Update from main |
| I6.4 Resolve conflicts | done | `branch_resolve` or `choices` on update/merge; Keep main / Keep branch buttons per conflict |
| I6.6 Review changes | done | `branch_review` (per board, what each side did, conflict flags, comments that would come along); review window |
| I6.7 Merge | done | `branch_merge`; review window ▸ Merge into main |
| I6.8 View and manage | done | `branch_list`, `branch_rename`, `branch_archive`, `branch_delete` (to the trash); Branches tab row buttons |
| I6.9 Comments on a branch | done | see Comments above; `branch_review.comments`; merge notes |
| I6.10 Incomplete merges/updates | done | held state, `branch_resolve`, `branch_cancel` |

Partial: the entry is the **History window's Branches tab** (the sidebar's History row), not yet a line in a Design
project menu (see Requests). I6.2 (share a branch) and I6.5 (request a review) are out of scope (need accounts).

## Files

New: `crates/fc-core/src/branch.rs` (+ `branch/{units,plan,apply,read,tests}.rs`), `crates/fc-app/src/versions/branches.rs`,
`crates/fc-mcp/src/tools/branch.rs`, `crates/fc-mcp/tests/branch_tools.rs`.

Edited (small, additive): `fc-core`: `workspace.rs` (`Board::branch`), `history.rs` (`branch` in `board_meta`,
`is_same_board_meta`, `write_board_meta`; `board_meta` and `without_layout` are `pub(crate)`), `project_copy.rs`
(`duplicate_project_mapped` returns the id map; a copy drops `branch`), `versions/duplicate.rs` and `templates/place.rs`
(`branch: None` in a `Board` literal), `command.rs` (+ `Command::Branch`, 6 sites), `remote.rs` (`Request::Branch`, an
agent's `branch_delete` asks like a board delete), `items/mod.rs`, `items/sync.rs`, `lib.rs`. `fc-app`: `remote.rs`
and `remote/clients.rs` (the `Request::Branch` arms), `versions/mod.rs` (a Branches tab, the review window call).
`fc-mcp`: `tools/mod.rs`, `tests/handler.rs` (tool names). `.kiro/skills/mcp-parity/SKILL.md` (inventory).

## Commands and tools

`Command::Branch(BranchCommand)`, ops `create`, `update`, `merge`, `resolve`, `cancel`, `rename`, `archive`,
`delete` → tools `branch_create`, `branch_update`, `branch_merge`, `branch_resolve`, `branch_cancel`, `branch_rename`,
`branch_archive`, `branch_delete`. Reads: `branch_list`, `branch_review` (`Request::Branch { read }`, answered by
`fc_core::branch::answer`, live or from disk). 10 new tools.

## Tests written (not run)

`fc-core/src/branch/tests.rs` (15): a branch starts in step; refused branches; branch-only change merges; main-only
change updates; both sides hold the merge until chosen; cancel leaves both untouched; keep main / keep branch in a
merge and an update; cards and boards made on the branch merge as copies with fresh ids; deletes; delete vs change
conflict; colours merge per entry with disjoint ids; comment threads come along only when their layer does; rename,
archive, delete; merge undoes through `Journal`; file round trip and unit-id parsing; determinism (same commands, same
JSON). `fc-mcp/tests/branch_tools.rs` (5): the tools end to end, a held merge, resolve and cancel, refusals, manage.
`fc-app` `versions/branches.rs`: the row and tag labels.

## Ponytails (known ceilings)

- Draw order is not a unit: new cards land where they were in the other side, but a z-order-only change doesn't merge.
- A board deleted by a merge or an update is removed, not trashed; undo brings it back.
- Locked items are overwritten by a merge.
- Item kinds that point at a board other than through `BoardRef` (a design space card, a frame preview) keep pointing
  at main's board in a branch, as `project_duplicate` already does.
- The project's documents board (Pages) is not copied, as in `project_duplicate`.
- The branch list and the review are read on the UI thread, once per journal revision, only while the tab or the window
  is open. A worker would be next for a project with thousands of cards.
- Invented UI (not in the Pencil kit): the Branches tab and the review window; they reuse History's rows, the modal
  frame and kit buttons. Icons reused (`Tray` for Archive, `ArrowSquareOut` for Open); no new icon was added.

## Requests for the lead

1. A Branches line in the Design project menu (or the breadcrumb) that calls `versions::toggle` and picks the Branches
   tab, and a small "On branch X of Y" mark next to the project name. `VersionsState` has no public setter for the tab.
2. Hide or mark branch projects in Home and the sidebar (`BoardCommand`/`project_list` could skip `Board::branch.is_some()`
   or show a badge). Today a branch is listed as a project named "<main> · <name>".
3. Pencil frames for the Branches tab and the review window, if the owner wants them in the kit.
4. Compile watch list: see the final report.

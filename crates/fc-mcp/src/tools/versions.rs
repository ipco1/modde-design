//! Tools for the version history (DR11.3): list, save, compare, restore and delete versions of the project folder.
//! Versions live in `<project>/.history/`; the app also takes automatic ones (hourly while editing, before an
//! agent's big turn, before a restore). Restoring isn't a `Command` (the version is on disk), like `history_undo`.
//! `history_list` lives here too: the board activity, read from the project's saved operation record (DR10.8,
//! DR16.4.6).

use super::{Desc, Tool, parse, to_json};
use fc_core::journal::record::ActivityFilter;
use fc_core::remote::Request;
use fc_core::versions::{
    self, VersionCompare, VersionDelete, VersionDuplicate, VersionList, VersionRename, VersionRestore, VersionSave,
};

/// `history_list`: what changed, who and when, for this session and earlier ones (History › Changes).
pub(super) fn history_list_tool() -> Tool {
    Tool {
        name: "history_list",
        desc: Desc::Hand(
            "Lists what changed in the project, newest first, like the History window's Changes tab: each \
             transaction with who made it (the user or an agent), when, which commands, and the boards and items it \
             changed. It reads the project's saved record, so it answers for earlier sessions too. Filter by period \
             (`since`, `until`: a UTC date `2026-12-01`, a date and time `2026-12-01T14:30`, or ms since the epoch), \
             by `author` (user, agents, one agent), by `kinds` of change and by `board`. `is_undoable` rows can be \
             undone with history_transaction_undo; undone ones wait for a redo; the open one may still grow.",
        ),
        schema: || schemars::schema_for!(ActivityFilter),
        run: |server, args| {
            let filter = parse::<ActivityFilter>(args)?;
            server.history_list(&filter)
        },
    }
}

pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool {
            name: "version_list",
            desc: Desc::Hand(
                "Lists the saved versions of the project folder, newest first, like the History window's Versions tab: \
                 named ones and automatic ones (hourly while editing, before an agent's big turn, before a restore), \
                 with who saved each, when, its size and the projects it holds. With `board` it lists the versions saved for \
                 that board alone (`version_save` with `board`) instead of the whole-project ones.",
            ),
            schema: || schemars::schema_for!(VersionList),
            run: |server, args| {
                let list = parse::<VersionList>(args)?;
                let found = match list.board {
                    Some(board) => versions::list_board(server.root(), board)?,
                    None => versions::list(server.root())?.into_iter().filter(|info| info.board.is_none()).collect(),
                };
                to_json(found)
            },
        },
        Tool {
            name: "version_save",
            desc: Desc::Schema("Saves the project folder, or one board, as a named version."),
            schema: || schemars::schema_for!(VersionSave),
            run: |server, args| {
                let save = parse::<VersionSave>(args)?;
                server.version_save(&save.name, save.board)
            },
        },
        Tool {
            name: "version_compare",
            desc: Desc::Schema("Compares a version with now."),
            schema: || schemars::schema_for!(VersionCompare),
            run: |server, args| {
                let compare = parse::<VersionCompare>(args)?;
                let root = server.root().to_owned();
                let request = Request::VersionCompare { args: compare.clone() };
                server.query(&request, |now| {
                    let version = versions::load(&root, compare.version)?;
                    match compare.board {
                        Some(board) => to_json(versions::compare_board(&version, now, board)),
                        None => to_json(versions::compare(&version, now, compare.project)),
                    }
                })
            },
        },
        Tool {
            name: "version_restore",
            desc: Desc::Schema(
                "Restores a project, one board or one item from a version. With `duplicate_as` it adds the project \
                 or board as a new one instead (same as version_duplicate). Answers the boards it restored or added.",
            ),
            schema: || schemars::schema_for!(VersionRestore),
            run: |server, args| server.version_restore(parse::<VersionRestore>(args)?),
        },
        Tool {
            name: "version_duplicate",
            desc: Desc::Hand(
                "Adds a version's project as a new project, or its board as a new board next to the current one, \
                 without changing anything that exists now (the Versions tab's Duplicate as a new board). Use it to \
                 look at, compare with or take pieces from an earlier state. A version of one board can only be \
                 duplicated as that board. Answers the new boards' ids in `boards`; it undoes like any change.",
            ),
            schema: || schemars::schema_for!(VersionDuplicate),
            run: |server, args| {
                let duplicate = parse::<VersionDuplicate>(args)?;
                if duplicate.project.is_some() == duplicate.board.is_some() {
                    return Err("give `project` (copy it as a new project) or `board` (copy it as a new board)".into());
                }
                let restore = VersionRestore {
                    version: duplicate.version,
                    project: duplicate.project,
                    board: duplicate.board,
                    item: None,
                    duplicate_as: Some(duplicate.name),
                };
                server.version_restore(restore)
            },
        },
        Tool {
            name: "version_rename",
            desc: Desc::Schema("Renames a version. Naming an automatic version keeps it from being pruned."),
            schema: || schemars::schema_for!(VersionRename),
            run: |server, args| {
                let rename = parse::<VersionRename>(args)?;
                to_json(versions::rename(server.root(), rename.version, &rename.name)?)
            },
        },
        Tool {
            name: "version_delete",
            desc: Desc::Schema("Deletes a version for good."),
            schema: || schemars::schema_for!(VersionDelete),
            run: |server, args| {
                let delete = parse::<VersionDelete>(args)?;
                versions::delete(server.root(), delete.version)?;
                Ok(serde_json::json!({}))
            },
        },
    ]
}

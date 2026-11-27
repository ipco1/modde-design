//! Tools for projects, boards and items in general, plus history, queries, media and the live view.

use super::{Desc, NoArgs, Tool, command_tool, parse, to_json};
use crate::media::MediaImport;
use fc_core::command as cmd;
use fc_core::query::{self, BoardReadArgs, BoardSearchArgs, TreeArgs};
use fc_core::remote::{BoardOpen, Request, SelectionSet, ViewCommand, ViewSet};
use schemars::JsonSchema;
use serde::Deserialize;

/// Undoes one transaction by id from `history_list` (History panel, "Undo" on a row): an agent's whole turn even
/// after the user edited since, or one of the user's gestures. What someone changed since stays and is listed under
/// `kept`. The redo is yours (history_redo).
#[derive(Deserialize, JsonSchema)]
struct TransactionUndo {
    transaction: fc_core::ids::TransactionId,
}

/// A live-only tool sending `ViewCommand::$variant`.
macro_rules! view_tool {
    ($name:literal, $variant:ident) => {
        Tool {
            name: $name,
            desc: Desc::Schema(concat!("Live mode only: `", $name, "`.")),
            schema: || schemars::schema_for!($variant),
            run: |s, args| {
                let view = ViewCommand::$variant(parse::<$variant>(args)?);
                s.live_only(&Request::View { view })
            },
        }
    };
}

pub(super) fn tools() -> Vec<Tool> {
    vec![
        // Commands, 1:1 with fc_core::command::Command.
        command_tool!("project_create", ProjectCreate, cmd::ProjectCreate),
        command_tool!("board_create", BoardCreate, cmd::BoardCreate),
        command_tool!("board_rename", BoardRename, cmd::BoardRename),
        command_tool!("board_delete", BoardDelete, cmd::BoardDelete),
        command_tool!("board_move", BoardMove, cmd::BoardMove),
        command_tool!("item_create", ItemCreate, cmd::ItemCreate),
        command_tool!("path_create", PathCreate, cmd::PathCreate),
        command_tool!("item_update", ItemUpdate, cmd::ItemUpdate),
        command_tool!("item_transform", ItemTransform, cmd::ItemTransform),
        command_tool!("items_move", ItemsMove, cmd::ItemsMove),
        command_tool!("item_style", ItemStyle, cmd::ItemStyle),
        command_tool!("items_duplicate", ItemsDuplicate, cmd::ItemsDuplicate),
        command_tool!("items_delete", ItemsDelete, cmd::ItemsDelete),
        command_tool!("items_reorder", ItemsReorder, cmd::ItemsReorder),
        command_tool!("wall_insert", WallInsert, cmd::WallInsert),
        command_tool!("wall_detach", WallDetach, cmd::WallDetach),
        command_tool!("key_set", KeySet, cmd::KeySet),
        command_tool!("key_remove", KeyRemove, cmd::KeyRemove),
        // Queries: what the user can see.
        Tool {
            name: "workspace_tree",
            desc: Desc::Hand(
                "Lists the projects and the boards and folders inside them, with their ids, like the sidebar. \
                 Projects show their status and every board its last change.",
            ),
            schema: || schemars::schema_for!(TreeArgs),
            run: |s, args| {
                parse::<TreeArgs>(args)?;
                s.query(&Request::Tree, |ws| to_json(query::workspace_tree(ws)))
            },
        },
        Tool {
            name: "board_read",
            desc: Desc::Hand(
                "Reads everything on one board, like opening it: items in draw order (back to front, positions are \
                 centers), links, walls with their cards top to bottom, the breadcrumb path, the board's settings, its \
                 project's fields (status, colours, fonts, labels) and the people who can be assigned.",
            ),
            schema: || schemars::schema_for!(BoardReadArgs),
            run: |s, args| {
                let a = parse::<BoardReadArgs>(args)?;
                s.query(&Request::Read { board: a.board }, |ws| {
                    let view = query::board_read(ws, a.board).ok_or_else(|| format!("board {} does not exist", a.board));
                    view.and_then(to_json)
                })
            },
        },
        Tool {
            name: "board_search",
            desc: Desc::Hand("Finds boards whose name contains `query` (case-insensitive), like the sidebar search."),
            schema: || schemars::schema_for!(BoardSearchArgs),
            run: |s, args| {
                let a = parse::<BoardSearchArgs>(args)?;
                s.query(&Request::Search { query: a.query.clone() }, |ws| to_json(query::board_search(ws, &a.query)))
            },
        },
        // History.
        Tool {
            name: "history_undo",
            desc: Desc::Hand(
                "Undoes your own last turn: everything you changed in it, as one step. It never reverts the user's \
                 edits: what someone changed since stays, listed under `kept`. To undo another transaction (the \
                 user's, or an older turn), use history_list and history_transaction_undo. With the app running this \
                 is the app's history; otherwise it holds the changes made through this server since it last loaded \
                 the project.",
            ),
            schema: || schemars::schema_for!(NoArgs),
            run: |s, args| {
                parse::<NoArgs>(args)?;
                s.history(false)
            },
        },
        Tool {
            name: "history_redo",
            desc: Desc::Hand("Redoes what you undid last (your own history_undo or history_transaction_undo)."),
            schema: || schemars::schema_for!(NoArgs),
            run: |s, args| {
                parse::<NoArgs>(args)?;
                s.history(true)
            },
        },
        Tool {
            name: "history_list",
            desc: Desc::Hand(
                "Lists the recent transactions, newest first, like the History panel: who made each one (the user or \
                 an agent), when, how many operations and which commands. Undone ones wait for a redo; the open one \
                 may still grow.",
            ),
            schema: || schemars::schema_for!(NoArgs),
            run: |s, args| {
                parse::<NoArgs>(args)?;
                s.history_list()
            },
        },
        Tool {
            name: "history_transaction_undo",
            desc: Desc::Schema("Undoes one transaction by id."),
            schema: || schemars::schema_for!(TransactionUndo),
            run: |s, args| {
                let args = parse::<TransactionUndo>(args)?;
                s.undo_transaction(args.transaction)
            },
        },
        Tool {
            name: "history_checkpoint",
            desc: Desc::Hand(
                "Ends your turn: the changes you made since your last checkpoint become one undo step, and your next \
                 change starts a new one. Call it when you finish a request. Without it, a turn also ends after 60 s \
                 without changes or when the user edits in between.",
            ),
            schema: || schemars::schema_for!(NoArgs),
            run: |s, args| {
                parse::<NoArgs>(args)?;
                s.checkpoint()
            },
        },
        // Media.
        Tool {
            name: "media_import",
            desc: Desc::Schema("Imports images, GIFs and videos onto a board."),
            schema: || schemars::schema_for!(MediaImport),
            run: |s, args| crate::media::run(s, parse::<MediaImport>(args)?),
        },
        // Live only: things that exist only in a running app.
        view_tool!("board_open", BoardOpen),
        view_tool!("selection_set", SelectionSet),
        view_tool!("view_set", ViewSet),
        Tool {
            name: "app_status",
            desc: Desc::Hand(
                "Reports what the running app shows: the open board, the selected items, the zoom, the interface \
                 theme (light or dark) and whether the interface is hidden. Live mode only.",
            ),
            schema: || schemars::schema_for!(NoArgs),
            run: |s, args| {
                parse::<NoArgs>(args)?;
                s.live_only(&Request::Status)
            },
        },
    ]
}

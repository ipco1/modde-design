//! The tool registry: one table drives both `tools/list` and `tools/call`.

use crate::Server;
use crate::media::MediaImport;
use fc_core::command::{self as cmd, Command};
use fc_core::query::{self, BoardReadArgs, BoardSearchArgs, TreeArgs};
use fc_core::remote::{BoardOpen, Request, SelectionSet, ViewCommand, ViewSet};
use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Arguments of tools that take none.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NoArgs {}

/// Where a tool's description comes from.
pub enum Desc {
    /// The args struct's doc comment; the string is used if the struct has none.
    Schema(&'static str),
    /// A hand-written description (the struct's doc is about arguments, not the action).
    Hand(&'static str),
}

pub struct Tool {
    pub name: &'static str,
    pub desc: Desc,
    pub schema: fn() -> schemars::Schema,
    pub run: fn(&mut Server, Value) -> Result<Value, String>,
}

impl Tool {
    /// The `tools/list` entry.
    pub fn listing(&self) -> Value {
        let mut schema = serde_json::to_value((self.schema)()).unwrap_or_else(|_| json!({}));
        let from_schema = schema.get("description").and_then(Value::as_str).map(str::to_owned);
        let description = match self.desc {
            Desc::Hand(d) => d.to_owned(),
            Desc::Schema(fallback) => from_schema.unwrap_or_else(|| fallback.to_owned()),
        };
        if let Some(obj) = schema.as_object_mut() {
            // Keep `$defs`; drop the metadata that duplicates the tool's own fields.
            for k in ["$schema", "title", "description"] {
                obj.remove(k);
            }
            obj.insert("type".into(), json!("object"));
            obj.entry("properties").or_insert_with(|| json!({}));
        }
        json!({ "name": self.name, "description": description, "inputSchema": schema })
    }
}

/// MCP tool name of a command. Exhaustive on purpose: a new `Command` variant doesn't compile
/// until it has a tool here and in [`tools`].
pub fn tool_name(c: &Command) -> &'static str {
    match c {
        Command::ProjectCreate(_) => "project_create",
        Command::BoardCreate(_) => "board_create",
        Command::BoardRename(_) => "board_rename",
        Command::BoardDelete(_) => "board_delete",
        Command::BoardMove(_) => "board_move",
        Command::ItemCreate(_) => "item_create",
        Command::PathCreate(_) => "path_create",
        Command::ItemUpdate(_) => "item_update",
        Command::ItemTransform(_) => "item_transform",
        Command::ItemsMove(_) => "items_move",
        Command::ItemStyle(_) => "item_style",
        Command::ItemsDuplicate(_) => "items_duplicate",
        Command::ItemsDelete(_) => "items_delete",
        Command::ItemsReorder(_) => "items_reorder",
        Command::WallInsert(_) => "wall_insert",
        Command::WallDetach(_) => "wall_detach",
        Command::LinkCreate(_) => "link_create",
        Command::LinkUpdate(_) => "link_update",
        Command::LinkDelete(_) => "link_delete",
        Command::KeySet(_) => "key_set",
        Command::KeyRemove(_) => "key_remove",
    }
}

pub fn parse<T: DeserializeOwned>(args: Value) -> Result<T, String> {
    serde_json::from_value(args).map_err(|e| format!("invalid arguments: {e}"))
}

fn to_json(v: impl Serialize) -> Result<Value, String> {
    serde_json::to_value(v).map_err(|e| e.to_string())
}

/// A tool that wraps its args into `Command::$variant` (the args struct has the same name).
macro_rules! command_tool {
    ($name:literal, $variant:ident) => {
        Tool {
            name: $name,
            desc: Desc::Schema(concat!("Applies `", $name, "`.")),
            schema: || schemars::schema_for!(cmd::$variant),
            run: |s, args| {
                let c = Command::$variant(parse::<cmd::$variant>(args)?);
                debug_assert_eq!(tool_name(&c), $name);
                s.apply(c).and_then(to_json)
            },
        }
    };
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

pub fn tools() -> Vec<Tool> {
    vec![
        // Commands, 1:1 with fc_core::command::Command.
        command_tool!("project_create", ProjectCreate),
        command_tool!("board_create", BoardCreate),
        command_tool!("board_rename", BoardRename),
        command_tool!("board_delete", BoardDelete),
        command_tool!("board_move", BoardMove),
        command_tool!("item_create", ItemCreate),
        command_tool!("path_create", PathCreate),
        command_tool!("item_update", ItemUpdate),
        command_tool!("item_transform", ItemTransform),
        command_tool!("items_move", ItemsMove),
        command_tool!("item_style", ItemStyle),
        command_tool!("items_duplicate", ItemsDuplicate),
        command_tool!("items_delete", ItemsDelete),
        command_tool!("items_reorder", ItemsReorder),
        command_tool!("wall_insert", WallInsert),
        command_tool!("wall_detach", WallDetach),
        command_tool!("link_create", LinkCreate),
        command_tool!("link_update", LinkUpdate),
        command_tool!("link_delete", LinkDelete),
        command_tool!("key_set", KeySet),
        command_tool!("key_remove", KeyRemove),
        // Queries: what the user can see.
        Tool {
            name: "workspace_tree",
            desc: Desc::Hand("Lists the projects and the boards and folders inside them, with their ids, like the sidebar."),
            schema: || schemars::schema_for!(TreeArgs),
            run: |s, args| {
                parse::<TreeArgs>(args)?;
                s.query(&Request::Tree, |ws| to_json(query::workspace_tree(ws)))
            },
        },
        Tool {
            name: "board_read",
            desc: Desc::Hand(
                "Reads everything on one board, like opening it: items in draw order (back to front, positions are centers), \
                 links, walls with their cards top to bottom, and the breadcrumb path.",
            ),
            schema: || schemars::schema_for!(BoardReadArgs),
            run: |s, args| {
                let a = parse::<BoardReadArgs>(args)?;
                s.query(&Request::Read { board: a.board }, |ws| {
                    query::board_read(ws, a.board).ok_or_else(|| format!("board {} does not exist", a.board)).and_then(to_json)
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
                "Undoes the last change (Ctrl+Z). With the app running this is the app's undo; otherwise it undoes \
                 changes made through this server since it last loaded the project.",
            ),
            schema: || schemars::schema_for!(NoArgs),
            run: |s, args| {
                parse::<NoArgs>(args)?;
                s.history(false)
            },
        },
        Tool {
            name: "history_redo",
            desc: Desc::Hand("Redoes the last undone change (Ctrl+Shift+Z)."),
            schema: || schemars::schema_for!(NoArgs),
            run: |s, args| {
                parse::<NoArgs>(args)?;
                s.history(true)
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
            desc: Desc::Hand("Reports what the running app shows: the open board, the selected items and the zoom. Live mode only."),
            schema: || schemars::schema_for!(NoArgs),
            run: |s, args| {
                parse::<NoArgs>(args)?;
                s.live_only(&Request::Status)
            },
        },
    ]
}

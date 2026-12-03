//! Tools for organising a project (DR7): project labels (`Command::Label`), the Unsorted tray of a board
//! (`Command::Tray`), reactions (`Command::Reaction`) and favourites (`Command::Favourite`), plus their reads
//! (`label_usage`, `label_items`, `tray_read`, `favourite_list`), answered live by the app when it runs.

use super::{Desc, Tool, kind_tool, parse};
use crate::Server;
use fc_core::favourites::{FavouriteAdd, FavouriteCommand, FavouriteMove, FavouriteRemove};
use fc_core::labels::{LabelAssign, LabelCommand, LabelCreate, LabelDelete, LabelPackAdd, LabelUnassign, LabelUpdate};
use fc_core::organisation::{self, FavouriteListArgs, LabelItemsArgs, LabelUsageArgs, OrganisationRead, TrayReadArgs};
use fc_core::reactions::{ReactionCommand, ReactionSet};
use fc_core::remote::Request;
use fc_core::tray::{TrayAdd, TrayCommand, TrayDelete, TrayPlace, TraySend};
use serde_json::Value;

pub(super) fn tools() -> Vec<Tool> {
    vec![
        kind_tool!("label_create", Label, LabelCommand::Create, LabelCreate),
        kind_tool!("label_update", Label, LabelCommand::Update, LabelUpdate),
        kind_tool!("label_delete", Label, LabelCommand::Delete, LabelDelete),
        kind_tool!("label_assign", Label, LabelCommand::Assign, LabelAssign),
        kind_tool!("label_unassign", Label, LabelCommand::Unassign, LabelUnassign),
        kind_tool!("label_pack_add", Label, LabelCommand::PackAdd, LabelPackAdd),
        kind_tool!("tray_send", Tray, TrayCommand::Send, TraySend),
        kind_tool!("tray_place", Tray, TrayCommand::Place, TrayPlace),
        kind_tool!("tray_delete", Tray, TrayCommand::Delete, TrayDelete),
        kind_tool!("tray_add", Tray, TrayCommand::Add, TrayAdd),
        kind_tool!("reaction_set", Reaction, ReactionCommand::Set, ReactionSet),
        kind_tool!("favourite_add", Favourite, FavouriteCommand::Add, FavouriteAdd),
        kind_tool!("favourite_remove", Favourite, FavouriteCommand::Remove, FavouriteRemove),
        kind_tool!("favourite_move", Favourite, FavouriteCommand::Move, FavouriteMove),
        Tool {
            name: "label_usage",
            desc: Desc::Schema("Lists a project's labels with their usage."),
            schema: || schemars::schema_for!(LabelUsageArgs),
            run: |s, args| read(s, OrganisationRead::LabelUsage(parse(args)?)),
        },
        Tool {
            name: "label_items",
            desc: Desc::Schema("Lists the items with a label across the project."),
            schema: || schemars::schema_for!(LabelItemsArgs),
            run: |s, args| read(s, OrganisationRead::LabelItems(parse(args)?)),
        },
        Tool {
            name: "tray_read",
            desc: Desc::Schema("Reads a board's Unsorted tray."),
            schema: || schemars::schema_for!(TrayReadArgs),
            run: |s, args| read(s, OrganisationRead::Tray(parse(args)?)),
        },
        Tool {
            name: "favourite_list",
            desc: Desc::Schema("Lists the favourite boards and items."),
            schema: || schemars::schema_for!(FavouriteListArgs),
            run: |s, args| read(s, OrganisationRead::Favourites(parse(args)?)),
        },
    ]
}

/// MCP tool name of a label command.
pub(super) fn label_tool_name(cmd: &LabelCommand) -> &'static str {
    match cmd {
        LabelCommand::Create(_) => "label_create",
        LabelCommand::Update(_) => "label_update",
        LabelCommand::Delete(_) => "label_delete",
        LabelCommand::Assign(_) => "label_assign",
        LabelCommand::Unassign(_) => "label_unassign",
        LabelCommand::PackAdd(_) => "label_pack_add",
    }
}

/// MCP tool name of a tray command.
pub(super) fn tray_tool_name(cmd: &TrayCommand) -> &'static str {
    match cmd {
        TrayCommand::Send(_) => "tray_send",
        TrayCommand::Place(_) => "tray_place",
        TrayCommand::Delete(_) => "tray_delete",
        TrayCommand::Add(_) => "tray_add",
    }
}

/// MCP tool name of a reaction command.
pub(super) fn reaction_tool_name(cmd: &ReactionCommand) -> &'static str {
    match cmd {
        ReactionCommand::Set(_) => "reaction_set",
    }
}

/// MCP tool name of a favourites command.
pub(super) fn favourite_tool_name(cmd: &FavouriteCommand) -> &'static str {
    match cmd {
        FavouriteCommand::Add(_) => "favourite_add",
        FavouriteCommand::Remove(_) => "favourite_remove",
        FavouriteCommand::Move(_) => "favourite_move",
    }
}

/// A read, from the running app when there is one, else from the project file.
fn read(server: &mut Server, read: OrganisationRead) -> Result<Value, String> {
    let request = Request::Organisation { read: read.clone() };
    server.query(&request, |ws| organisation::read(ws, &read))
}

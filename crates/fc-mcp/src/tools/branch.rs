//! Tools for branches (`Command::Branch`, I6): make a branch of a Design project, read what changed on it and on
//! main, update it from main, merge it back, settle conflicts, rename, archive and delete it. The reads
//! (`branch_list`, `branch_review`) answer from the live app, or from the project on disk.

use super::{Desc, Tool, kind_tool, parse};
use fc_core::branch::{
    self, BranchArchive, BranchCancel, BranchCommand, BranchCreate, BranchDelete, BranchListArgs, BranchMerge,
    BranchRead, BranchRename, BranchResolve, BranchReviewArgs, BranchUpdate,
};
use fc_core::remote::Request;

pub(super) fn tools() -> Vec<Tool> {
    vec![
        kind_tool!("branch_create", Branch, BranchCommand::Create, BranchCreate),
        Tool {
            name: "branch_list",
            desc: Desc::Hand(
                "Lists the branches like the Branches tab: each branch's project and its main project, name, state \
                 (open, merged, archived), who made it and when, how many units changed on the branch (`ahead`), on \
                 main (`behind`) and on both (`conflicts`), and whether an update or merge is held for conflicts. \
                 Pass `project` (a main project or a branch) to list one project's branches.",
            ),
            schema: || schemars::schema_for!(BranchListArgs),
            run: |s, args| {
                let read = BranchRead::List(parse::<BranchListArgs>(args)?);
                let request = Request::Branch { read: read.clone() };
                s.query(&request, |ws| branch::answer(ws, &read))
            },
        },
        Tool {
            name: "branch_review",
            desc: Desc::Hand(
                "Reviews a branch like the review window: every unit that differs between the branch and its main, \
                 grouped by board, each with what main did to it and what the branch did (added, changed, removed) \
                 and whether it is a conflict. `unit` is the id to give branch_resolve. Also the held update or \
                 merge with the choices made so far, and how many comment threads a merge would bring over.",
            ),
            schema: || schemars::schema_for!(BranchReviewArgs),
            run: |s, args| {
                let read = BranchRead::Review(parse::<BranchReviewArgs>(args)?);
                let request = Request::Branch { read: read.clone() };
                s.query(&request, |ws| branch::answer(ws, &read))
            },
        },
        kind_tool!("branch_update", Branch, BranchCommand::Update, BranchUpdate),
        kind_tool!("branch_merge", Branch, BranchCommand::Merge, BranchMerge),
        kind_tool!("branch_resolve", Branch, BranchCommand::Resolve, BranchResolve),
        kind_tool!("branch_cancel", Branch, BranchCommand::Cancel, BranchCancel),
        kind_tool!("branch_rename", Branch, BranchCommand::Rename, BranchRename),
        kind_tool!("branch_archive", Branch, BranchCommand::Archive, BranchArchive),
        kind_tool!("branch_delete", Branch, BranchCommand::Delete, BranchDelete),
    ]
}

/// MCP tool name of a branch command.
pub(super) fn tool_name(cmd: &BranchCommand) -> &'static str {
    match cmd {
        BranchCommand::Create(_) => "branch_create",
        BranchCommand::Update(_) => "branch_update",
        BranchCommand::Merge(_) => "branch_merge",
        BranchCommand::Resolve(_) => "branch_resolve",
        BranchCommand::Cancel(_) => "branch_cancel",
        BranchCommand::Rename(_) => "branch_rename",
        BranchCommand::Archive(_) => "branch_archive",
        BranchCommand::Delete(_) => "branch_delete",
    }
}

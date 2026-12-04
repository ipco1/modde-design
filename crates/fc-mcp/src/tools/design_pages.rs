use super::{Desc, Tool, kind_tool, parse, to_json};
use crate::Server;
use fc_core::BoardId;
use fc_core::design_pages::{CreatePage, DesignPage, MovePage, PagesCommand, RenamePage, SetPageSeparator};
use fc_core::query::{TreeNode, workspace_tree};
use fc_core::remote::Request;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

pub(super) fn tools() -> Vec<Tool> {
    vec![
        kind_tool!("design_page_create", DesignPages, PagesCommand::Create, CreatePage),
        kind_tool!("design_page_rename", DesignPages, PagesCommand::Rename, RenamePage),
        kind_tool!("design_page_move", DesignPages, PagesCommand::Move, MovePage),
        kind_tool!("design_page_set_separator", DesignPages, PagesCommand::SetSeparator, SetPageSeparator),
        Tool {
            name: "design_pages_read",
            desc: Desc::Schema("Lists a design space's pages in sidebar order."),
            schema: || schemars::schema_for!(ReadPages),
            run: read,
        },
    ]
}

pub(super) fn tool_name(command: &PagesCommand) -> &'static str {
    match command {
        PagesCommand::Create(_) => "design_page_create",
        PagesCommand::Rename(_) => "design_page_rename",
        PagesCommand::Move(_) => "design_page_move",
        PagesCommand::SetSeparator(_) => "design_page_set_separator",
        PagesCommand::Import(_) => "design_import_file",
    }
}

#[derive(Deserialize, JsonSchema)]
struct ReadPages {
    /// Any page of the design space.
    board: BoardId,
}

fn read(server: &mut Server, args: Value) -> Result<Value, String> {
    let ReadPages { board } = parse(args)?;
    let tree = server.query(&Request::Tree, |ws| to_json(workspace_tree(ws)))?;
    let tree: Vec<TreeNode> = serde_json::from_value(tree).map_err(|error| error.to_string())?;
    let pages = find_pages(&tree, board).ok_or_else(|| format!("board {board} is not a design page"))?;
    Ok(json!({ "pages": pages }))
}

fn find_pages(tree: &[TreeNode], board: BoardId) -> Option<&[DesignPage]> {
    tree.iter().find_map(|node| {
        if node.design_pages.iter().any(|page| page.board == board) {
            Some(node.design_pages.as_slice())
        } else {
            find_pages(&node.children, board)
        }
    })
}

//! The reads behind the organisation tools (DR7.3–DR7.7): label usage and labelled items, a board's Unsorted tray,
//! the favourites. fc-mcp answers them offline from the project file, and the app answers them live
//! (`remote::Request::Organisation`) from its own workspace, so both read the same thing.

use crate::favourites;
use crate::ids::LabelId;
use crate::labels;
use crate::model::Item;
use crate::tray::Tray;
use crate::workspace::{BoardId, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "read", rename_all = "snake_case")]
pub enum OrganisationRead {
    LabelUsage(LabelUsageArgs),
    LabelItems(LabelItemsArgs),
    Tray(TrayReadArgs),
    Favourites(FavouriteListArgs),
}

/// Lists a project's labels with how many items use each, in total and per board (the label manager). With the
/// project's hashtag setting on, items count for a label when their text has a `#tag` of its name; `hashtags` lists
/// the project's tags that no label is named after yet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LabelUsageArgs {
    /// The project, or any board inside it.
    pub board: BoardId,
}

/// Lists the items with a label on every board of the project, grouped by board (filter by label, DR7.4.6). Pass a
/// group's items to `selection_set` after `board_open` to highlight them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LabelItemsArgs {
    /// The project, or any board inside it.
    pub board: BoardId,
    pub label: LabelId,
}

/// Reads a board's Unsorted tray (the tray panel): the entries it lists, with the cards stacked in tray walls and
/// stuck drawings, and the links waiting for their items. Put entries on the canvas with `tray_place`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TrayReadArgs {
    pub board: BoardId,
}

/// Lists the favourite boards and items (the sidebar's Favourites), oldest first. Open one with `board_open`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FavouriteListArgs {}

#[derive(Serialize)]
struct LabelUsageView {
    labels: Vec<labels::LabelUsage>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    hashtags: Vec<String>,
}

#[derive(Serialize)]
struct TrayView<'a> {
    /// The tray's entries (what its count counts), oldest first.
    entries: Vec<&'a Item>,
    count: usize,
    /// Every item and waiting link in the tray.
    tray: &'a Tray,
}

/// Answers a read on `ws`.
pub fn read(ws: &Workspace, read: &OrganisationRead) -> Result<Value, String> {
    let check_board = |board: BoardId| match ws.board(board) {
        Some(found) => Ok(found),
        None => Err(format!("board {board} does not exist")),
    };
    let value = match read {
        OrganisationRead::LabelUsage(args) => {
            check_board(args.board)?;
            let view = LabelUsageView {
                labels: labels::usage(ws, args.board, None),
                hashtags: labels::unlabelled_hashtags(ws, args.board, None),
            };
            serde_json::to_value(view)
        }
        OrganisationRead::LabelItems(args) => {
            check_board(args.board)?;
            if !ws.project_info(args.board).labels.iter().any(|label| label.id == args.label) {
                return Err(format!("label {} does not exist in this project", args.label));
            }
            serde_json::to_value(labels::items_with(ws, args.board, args.label, None))
        }
        OrganisationRead::Tray(args) => {
            let tray = &check_board(args.board)?.doc.tray;
            let view = TrayView { entries: tray.entries().collect(), count: tray.count(), tray };
            serde_json::to_value(view)
        }
        OrganisationRead::Favourites(_) => serde_json::to_value(favourites::list(ws, None)),
    };
    value.map_err(|e| e.to_string())
}

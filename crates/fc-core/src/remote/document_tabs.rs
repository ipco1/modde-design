//! View operations for a window's document strip. Tabs do not change the workspace.

use crate::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Read, open or close a tab for a board in the current workspace.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum DocumentTabs {
    #[default]
    List,
    /// Activate a board and keep it open in the tab strip.
    Open { board: BoardId },
    /// Close a tab, opening a neighboring tab if this one was active.
    Close { board: BoardId },
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DocumentTabsStatus {
    pub current_board: BoardId,
    pub tabs: Vec<BoardId>,
}

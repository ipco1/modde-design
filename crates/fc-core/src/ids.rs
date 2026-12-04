//! Id newtypes for things that must not be mixed up (code-style §3.1).
//!
//! Each is a `u64` in JSON (`#[serde(transparent)]`). Workspace-level ids (colours, fonts, labels,
//! people, synced groups) come from `Workspace::next_id`, so they are unique in the whole workspace.
//! Part ids (tasks, table columns and rows, kanban columns and tickets, comments) are unique inside
//! their item and allocated by [`next_part_id`].
//!
//! `Id` (item) and `BoardId` are still plain `u64` aliases (TODO: make them newtypes too).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

macro_rules! id_type {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(
            Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
        )]
        #[serde(transparent)]
        pub struct $name(pub u64);

        impl From<u64> for $name {
            fn from(id: u64) -> $name {
                $name(id)
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "{}", self.0)
            }
        }
    };
}

id_type!(
    /// A colour of a project (`ProjectInfo::colors`).
    ColorId
);
id_type!(
    /// A font of a project (`ProjectInfo::fonts`).
    FontId
);
id_type!(
    /// A label of a project (`ProjectInfo::labels`).
    LabelId
);
id_type!(
    /// A person in the workspace's people list (`Workspace::people`).
    PersonId
);
id_type!(
    /// A group of synced copies (DR4.6): items with the same group share their content.
    SyncGroupId
);
id_type!(
    /// A task of a to-do list.
    TaskId
);
id_type!(
    /// A column of a table or a kanban.
    ColumnId
);
id_type!(
    /// A row of a table.
    RowId
);
id_type!(
    /// A ticket of a kanban.
    TicketId
);
id_type!(
    /// A message of a comment thread.
    CommentId
);
id_type!(
    /// A recorded operation (one applied command).
    OperationId
);
id_type!(
    /// A transaction: the operations that undo together (one gesture, one agent turn).
    TransactionId
);
id_type!(
    /// An entry of the trash (`Workspace::trash`): what one delete removed.
    TrashId
);
id_type!(
    /// A saved version of the project folder (`.history/`), DR11.3. The milliseconds it was taken at.
    VersionId
);

id_type!(
    /// A template the user saved (`Workspace::templates`, DR9.3).
    TemplateId
);
id_type!(
    /// A step-by-step guide on a board (DR9.4): its steps share it, and progress counts them.
    GuideId
);

impl PersonId {
    /// The person using this computer. Present in every workspace, never allocated.
    pub const LOCAL: PersonId = PersonId(0);
}

/// Next free id among `existing` part ids: one more than the largest, starting at 1.
/// Ids of deleted parts can come back; parts are always addressed together with their item.
pub fn next_part_id(existing: impl Iterator<Item = u64>) -> u64 {
    existing.max().unwrap_or(0) + 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_plain_numbers_in_json() {
        assert_eq!(serde_json::to_string(&TaskId(7)).unwrap(), "7");
        assert_eq!(serde_json::from_str::<ColorId>("12").unwrap(), ColorId(12));
    }

    #[test]
    fn part_ids_start_at_one_and_follow_the_largest() {
        assert_eq!(next_part_id(std::iter::empty()), 1);
        assert_eq!(next_part_id([3, 9, 4].into_iter()), 10);
    }
}

//! Ruler guides (Design, A6.9, kit G-12): lines dragged out of a design space's rulers that stay on the board, a
//! vertical guide at an x or a horizontal one at a y. Stored in the board's settings (`BoardSettings::guides`), so
//! they are shared, saved and undone like the rest of the board.
//!
//! [`RulerGuideCommand`] is wrapped by `Command::RulerGuide`; the MCP tool of an op is `ruler_guide_<op>`. A new
//! guide's id can come from the command (`id`), so a repeated add is refused instead of making a second guide.

use crate::command::{CommandError, Outcome};
use crate::workspace::{BoardId, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Most guides one board keeps.
pub const MAX_GUIDES: usize = 500;
/// The farthest a guide sits from the origin (world units).
pub const MAX_POSITION: f32 = 1_000_000.0;

/// Which way a guide runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GuideAxis {
    /// A vertical line at `at` = x (dragged from the left ruler).
    Vertical,
    /// A horizontal line at `at` = y (dragged from the top ruler).
    Horizontal,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RulerGuide {
    pub id: u64,
    pub axis: GuideAxis,
    /// World x of a vertical guide, world y of a horizontal one.
    pub at: f32,
}

/// Ruler guide edits.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum RulerGuideCommand {
    Add(RulerGuideAdd),
    Move(RulerGuideMove),
    Remove(RulerGuideRemove),
}

impl RulerGuideCommand {
    pub fn board(&self) -> BoardId {
        match self {
            RulerGuideCommand::Add(add) => add.board,
            RulerGuideCommand::Move(moved) => moved.board,
            RulerGuideCommand::Remove(remove) => remove.board,
        }
    }
}

/// Adds a guide (drag out of a ruler in a design space). Returns its id in `parts`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RulerGuideAdd {
    pub board: BoardId,
    pub axis: GuideAxis,
    /// World x of a vertical guide, world y of a horizontal one.
    pub at: f32,
    /// The new guide's id. Default: one more than the board's highest.
    #[serde(default)]
    pub id: Option<u64>,
}

/// Moves a guide along its axis (drag it).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RulerGuideMove {
    pub board: BoardId,
    pub guide: u64,
    pub at: f32,
}

/// Removes a guide (drag it back onto its ruler).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RulerGuideRemove {
    pub board: BoardId,
    pub guide: u64,
}

fn check_position(at: f32) -> Result<f32, CommandError> {
    if at.is_finite() && at.abs() <= MAX_POSITION {
        return Ok(at);
    }
    Err(CommandError(format!("a guide sits within {MAX_POSITION} of the origin, not at {at}")))
}

pub(crate) fn apply(ws: &mut Workspace, cmd: &RulerGuideCommand) -> Result<Outcome, CommandError> {
    let board_id = cmd.board();
    let Some(board) = ws.board_mut(board_id) else {
        return Err(CommandError(format!("board {board_id} does not exist")));
    };
    let guides = &mut board.settings.guides;
    match cmd {
        RulerGuideCommand::Add(add) => {
            let at = check_position(add.at)?;
            if guides.len() >= MAX_GUIDES {
                return Err(CommandError(format!("a board keeps at most {MAX_GUIDES} guides")));
            }
            let id = add.id.unwrap_or_else(|| guides.iter().map(|guide| guide.id).max().unwrap_or(0) + 1);
            if guides.iter().any(|guide| guide.id == id) {
                return Err(CommandError(format!("guide {id} already exists")));
            }
            guides.push(RulerGuide { id, axis: add.axis, at });
            Ok(Outcome { parts: vec![id], ..Default::default() })
        }
        RulerGuideCommand::Move(moved) => {
            let at = check_position(moved.at)?;
            let Some(guide) = guides.iter_mut().find(|guide| guide.id == moved.guide) else {
                return Err(CommandError(format!("guide {} does not exist", moved.guide)));
            };
            guide.at = at;
            Ok(Outcome::default())
        }
        RulerGuideCommand::Remove(remove) => {
            let count = guides.len();
            guides.retain(|guide| guide.id != remove.guide);
            if guides.len() == count {
                return Err(CommandError(format!("guide {} does not exist", remove.guide)));
            }
            Ok(Outcome::default())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::author::{Author, Stamp};
    use crate::command::{self, Command};

    fn stamp() -> Stamp {
        Stamp { by: Author::User, at_ms: 0 }
    }

    fn run(workspace: &mut Workspace, cmd: RulerGuideCommand) -> Result<Outcome, CommandError> {
        command::apply(workspace, &Command::RulerGuide(cmd), &stamp())
    }

    #[test]
    fn guides_are_added_moved_and_removed() {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Design");
        let add = RulerGuideAdd { board, axis: GuideAxis::Vertical, at: 120.0, id: None };
        let id = run(&mut workspace, RulerGuideCommand::Add(add)).unwrap().parts[0];
        run(&mut workspace, RulerGuideCommand::Move(RulerGuideMove { board, guide: id, at: 64.0 })).unwrap();
        let guides = &workspace.board(board).unwrap().settings.guides;
        assert_eq!(guides, &vec![RulerGuide { id, axis: GuideAxis::Vertical, at: 64.0 }]);
        run(&mut workspace, RulerGuideCommand::Remove(RulerGuideRemove { board, guide: id })).unwrap();
        assert!(workspace.board(board).unwrap().settings.guides.is_empty());
    }

    #[test]
    fn a_repeated_id_a_missing_guide_and_a_bad_position_are_refused() {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Design");
        let add = RulerGuideAdd { board, axis: GuideAxis::Horizontal, at: 10.0, id: Some(7) };
        run(&mut workspace, RulerGuideCommand::Add(add.clone())).unwrap();
        assert!(run(&mut workspace, RulerGuideCommand::Add(add)).is_err());
        assert!(run(&mut workspace, RulerGuideCommand::Move(RulerGuideMove { board, guide: 9, at: 1.0 })).is_err());
        let far = RulerGuideAdd { board, axis: GuideAxis::Horizontal, at: f32::NAN, id: None };
        assert!(run(&mut workspace, RulerGuideCommand::Add(far)).is_err());
    }
}

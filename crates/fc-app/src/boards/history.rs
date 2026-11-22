//! Back and forward between boards for the session (DR2.3.3), like a browser's history.
//!
//! The history watches which board is open instead of being told about every way to open one (a card, a crumb,
//! the sidebar, a link, an agent's `board_open`): [`NavHistory::observe`] runs once per frame with the open board.
//! Going back or forward opens a board too; [`NavHistory::back`] and [`NavHistory::forward`] move the cursor first,
//! so the next `observe` sees the board it expects and records nothing.

use fc_core::{BoardId, Workspace};

/// Most boards kept behind the open one (and ahead of it). Older ones fall off.
// ponytail: 100 boards is a long session; each entry is 8 bytes.
pub const MAX_HISTORY: usize = 100;

#[derive(Debug, Default)]
pub struct NavHistory {
    /// Boards opened before the open one, oldest first.
    behind: Vec<BoardId>,
    /// Boards left by going back, the next one last.
    ahead: Vec<BoardId>,
    /// The open board as of the last `observe`.
    shown: Option<BoardId>,
}

impl NavHistory {
    /// Records that `current` is open. A new board pushes the previous one behind and clears the boards ahead.
    pub fn observe(&mut self, current: BoardId) {
        let Some(shown) = self.shown else {
            self.shown = Some(current);
            return;
        };
        if shown == current {
            return;
        }
        self.behind.push(shown);
        if self.behind.len() > MAX_HISTORY {
            self.behind.remove(0);
        }
        self.ahead.clear();
        self.shown = Some(current);
    }

    pub fn can_go_back(&self, ws: &Workspace) -> bool {
        self.behind.iter().any(|board| ws.board(*board).is_some())
    }

    pub fn can_go_forward(&self, ws: &Workspace) -> bool {
        self.ahead.iter().any(|board| ws.board(*board).is_some())
    }

    /// The board to open to go back, skipping deleted boards. `None` when there is none.
    pub fn back(&mut self, ws: &Workspace) -> Option<BoardId> {
        while let Some(board) = self.behind.pop() {
            if ws.board(board).is_none() {
                continue;
            }
            if let Some(shown) = self.shown {
                self.ahead.push(shown);
            }
            self.shown = Some(board);
            return Some(board);
        }
        None
    }

    /// The board to open to go forward, skipping deleted boards. `None` when there is none.
    pub fn forward(&mut self, ws: &Workspace) -> Option<BoardId> {
        while let Some(board) = self.ahead.pop() {
            if ws.board(board).is_none() {
                continue;
            }
            if let Some(shown) = self.shown {
                self.behind.push(shown);
            }
            self.shown = Some(board);
            return Some(board);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::{BoardKind, v2};

    /// A project with two child boards.
    fn three_boards() -> (Workspace, [BoardId; 3]) {
        let mut ws = Workspace::default();
        let project = ws.add_project("Manor");
        let cellar = ws.add_child(project, "Cellar", BoardKind::Board, v2(0.0, 0.0)).unwrap();
        let attic = ws.add_child(project, "Attic", BoardKind::Board, v2(400.0, 0.0)).unwrap();
        (ws, [project, cellar, attic])
    }

    #[test]
    fn back_and_forward_walk_the_boards_in_the_order_they_were_opened() {
        let (ws, [project, cellar, attic]) = three_boards();
        let mut history = NavHistory::default();
        for board in [project, cellar, attic] {
            history.observe(board);
        }
        assert_eq!(history.back(&ws), Some(cellar));
        history.observe(cellar);
        assert_eq!(history.back(&ws), Some(project));
        history.observe(project);
        assert!(!history.can_go_back(&ws));
        assert_eq!(history.forward(&ws), Some(cellar));
        history.observe(cellar);
        assert_eq!(history.forward(&ws), Some(attic));
        assert!(!history.can_go_forward(&ws));
    }

    #[test]
    fn opening_a_new_board_after_going_back_drops_the_boards_ahead() {
        let (ws, [project, cellar, attic]) = three_boards();
        let mut history = NavHistory::default();
        history.observe(project);
        history.observe(cellar);
        assert_eq!(history.back(&ws), Some(project));
        history.observe(project);
        history.observe(attic);
        assert!(!history.can_go_forward(&ws));
        assert_eq!(history.back(&ws), Some(project));
    }

    #[test]
    fn deleted_boards_are_skipped() {
        let (mut ws, [project, cellar, attic]) = three_boards();
        let mut history = NavHistory::default();
        for board in [project, cellar, attic] {
            history.observe(board);
        }
        ws.boards.remove(&cellar);
        assert_eq!(history.back(&ws), Some(project));
    }

    #[test]
    fn the_history_keeps_at_most_its_budget() {
        let (ws, [project, cellar, _]) = three_boards();
        let mut history = NavHistory::default();
        for step in 0..(MAX_HISTORY * 2) {
            history.observe(if step % 2 == 0 { project } else { cellar });
        }
        let mut steps_back = 0;
        while history.back(&ws).is_some() {
            steps_back += 1;
        }
        assert_eq!(steps_back, MAX_HISTORY);
    }
}

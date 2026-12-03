//! A second window over the same workspace (DR2.2.6, `boards/window.rs`).
//!
//! The app is written for one open board: `FrankApp` holds that board's `Document` outside the workspace, with its
//! camera, selection and caches. A second window gets its own of those in a [`WindowView`] and swaps them in while
//! it draws, so every function that reads `app.doc`, `app.canvas` or `app.sel` works unchanged on the window's board,
//! and every change still goes through `dispatch` on the one workspace and the one journal.
//!
//! Sharing and not sharing:
//! - Shared on purpose: the workspace, the undo journal, `app.media` (so two windows draw from one decode cache and
//!   one video playback budget, and a board shown twice costs its pictures once), the tool and the preferences.
//! - Per window: the board, its `CanvasState` (camera, board index, drag, text editing), the selection, the frame
//!   and mask caches of Design, the page editor of a document window, and the `doc_revision` the caches key on.
//!
//! Swapping moves a few structs and one `Document`; it never walks a board. A window's caches rebuild only when the
//! model changed since it last drew (`model_revision`), never per frame.

use super::{FrankApp, Selection};
use crate::canvas::CanvasState;
use crate::design::frames::FrameCache;
use crate::design::groups::MaskCache;
use crate::page_editor::PageEditorState;
use fc_core::BoardId;
use std::collections::HashSet;

/// What one extra window keeps while it isn't being drawn.
pub struct WindowView {
    /// The board the window shows. For a document window, the project's documents board.
    pub board: BoardId,
    pub canvas: CanvasState,
    pub sel: Selection,
    /// The `doc_revision` of this window's own caches.
    pub doc_revision: u64,
    pub frames: FrameCache,
    pub masks: MaskCache,
    pub page_editor: PageEditorState,
    /// The `model_revision` the window last drew at. `u64::MAX` before its first frame.
    seen_model_revision: u64,
    /// The `history_epoch` the window last drew at.
    seen_history_epoch: u64,
}

impl WindowView {
    pub fn new(board: BoardId) -> Self {
        let mut canvas = CanvasState::default();
        canvas.restore_camera(board);
        WindowView {
            board,
            canvas,
            sel: Selection::default(),
            doc_revision: 0,
            frames: FrameCache::default(),
            masks: MaskCache::default(),
            page_editor: PageEditorState::default(),
            seen_model_revision: u64::MAX,
            seen_history_epoch: 0,
        }
    }
}

impl FrankApp {
    /// Runs `draw` with the window's board, camera, selection and caches in place of the main window's, then puts
    /// the main window's back. If the window's commands deleted the main window's board, the main window leaves it
    /// for its nearest surviving ancestor, as it does after any command.
    pub(crate) fn draw_in_window<T>(&mut self, view: &mut WindowView, draw: impl FnOnce(&mut FrankApp) -> T) -> T {
        let main_path = self.ws.path(self.current);
        let epoch_at_start = self.history_epoch;
        self.swap_view(view);
        if view.seen_history_epoch != self.history_epoch {
            // An undo ran while this window wasn't drawing: its edit buffer holds text the undo took away.
            crate::canvas::stop_editing(self);
        }
        if view.seen_model_revision != self.model_revision {
            self.doc_revision = self.doc_revision.wrapping_add(1);
            self.prune_selection();
        }
        let model_at_start = self.model_revision;
        let result = draw(self);
        view.seen_model_revision = self.model_revision;
        view.seen_history_epoch = self.history_epoch;
        self.swap_view(view);
        if self.history_epoch != epoch_at_start {
            // The draw undid something: the main window's own edit ends too.
            crate::canvas::stop_editing(self);
        }
        if self.ws.board(self.current).is_none() {
            self.after_ws_change(&main_path);
        } else if self.model_revision != model_at_start {
            self.doc_revision = self.doc_revision.wrapping_add(1);
            self.prune_selection();
        }
        result
    }

    /// Exchanges the window's view with the one in `self`: the open `Document` goes back into the workspace and the
    /// other board's comes out, without counting as a change of the model.
    fn swap_view(&mut self, view: &mut WindowView) {
        self.put_doc();
        std::mem::swap(&mut self.current, &mut view.board);
        std::mem::swap(&mut self.canvas, &mut view.canvas);
        std::mem::swap(&mut self.sel, &mut view.sel);
        std::mem::swap(&mut self.doc_revision, &mut view.doc_revision);
        std::mem::swap(&mut self.design_ui.frames, &mut view.frames);
        std::mem::swap(&mut self.design_ui.masks, &mut view.masks);
        std::mem::swap(&mut self.page_editor_ui, &mut view.page_editor);
        if let Some(board) = self.ws.board_mut(self.current) {
            self.doc = std::mem::take(&mut board.doc);
        }
    }

    /// Forgets selected items that a command (in another window) deleted.
    fn prune_selection(&mut self) {
        if self.sel.items.is_empty() {
            return;
        }
        let existing: HashSet<_> = self.doc.items.iter().map(|item| item.id).collect();
        self.sel.items.retain(|id| existing.contains(id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::command::{BoardCreate, ItemCreate};
    use fc_core::{BoardKind, Command, ItemKind, v2};

    fn app(name: &str) -> FrankApp {
        let dir = std::env::temp_dir().join(format!("fc-swap-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        FrankApp::new(Some(dir))
    }

    fn child(app: &mut FrankApp, name: &str) -> BoardId {
        let create = BoardCreate {
            parent: app.current,
            name: name.into(),
            kind: BoardKind::Board,
            at: Some(v2(5000.0, 0.0)),
            wall: None,
            index: None,
        };
        app.dispatch(Command::BoardCreate(create)).unwrap().boards[0]
    }

    fn note(app: &mut FrankApp, text: &str) -> fc_core::Id {
        let create = ItemCreate {
            board: app.current,
            kind: ItemKind::Note { text: text.into() },
            pos: Some(v2(0.0, 0.0)),
            size: None,
            name: None,
            wall: None,
            index: None,
        };
        app.dispatch(Command::ItemCreate(create)).unwrap().items[0]
    }

    #[test]
    fn a_window_draws_its_own_board_and_leaves_the_main_window_as_it_was() {
        let mut app = app("own-board");
        let main_board = app.current;
        let cellar = child(&mut app, "Cellar");
        let main_items = app.doc.items.len();
        let mut view = WindowView::new(cellar);
        let seen = app.draw_in_window(&mut view, |app| (app.current, app.doc.items.len()));
        assert_eq!(seen, (cellar, 0), "the window sees the cellar's empty canvas");
        assert_eq!(app.current, main_board);
        assert_eq!(app.doc.items.len(), main_items);
        assert_eq!(view.board, cellar);
    }

    #[test]
    fn a_command_from_a_window_changes_the_shared_workspace_and_the_main_window_sees_it() {
        let mut app = app("shared");
        let cellar = child(&mut app, "Cellar");
        let mut view = WindowView::new(cellar);
        let before = app.model_revision;
        let ghost = app.draw_in_window(&mut view, |app| note(app, "boo"));
        assert!(app.model_revision > before);
        assert!(app.ws.board(cellar).unwrap().doc.item(ghost).is_some(), "the note is on the cellar board");
        app.open_board(cellar);
        assert!(app.doc.item(ghost).is_some(), "the main window opens the cellar and finds it");
    }

    #[test]
    fn a_window_and_the_main_window_on_the_same_board_see_each_others_changes() {
        let mut app = app("same-board");
        let mut view = WindowView::new(app.current);
        let main_revision = app.doc_revision;
        let ghost = app.draw_in_window(&mut view, |app| note(app, "boo"));
        assert!(app.doc.item(ghost).is_some(), "the main window's document holds the note");
        assert_ne!(app.doc_revision, main_revision, "so its caches rebuild");
    }

    #[test]
    fn a_window_keeps_its_revision_while_nothing_changes() {
        let mut app = app("steady");
        let cellar = child(&mut app, "Cellar");
        let mut view = WindowView::new(cellar);
        app.draw_in_window(&mut view, |_| {});
        let revision = view.doc_revision;
        let main_revision = app.doc_revision;
        for _ in 0..3 {
            app.draw_in_window(&mut view, |_| {});
        }
        assert_eq!(view.doc_revision, revision, "no change, no cache rebuild in the window");
        assert_eq!(app.doc_revision, main_revision, "nor in the main window");
    }

    #[test]
    fn deleting_the_main_windows_board_from_a_window_sends_the_main_window_up() {
        let mut app = app("deleted");
        let project = app.current;
        let cellar = child(&mut app, "Cellar");
        app.open_board(cellar);
        let mut view = WindowView::new(project);
        app.draw_in_window(&mut view, |app| {
            let delete = fc_core::command::BoardDelete { board: cellar };
            app.dispatch(Command::BoardDelete(delete)).unwrap();
        });
        assert_eq!(app.current, project, "the main window falls back to the cellar's parent");
        assert!(app.ws.board(cellar).is_none());
    }

    #[test]
    fn an_undo_ends_text_editing_in_every_window_so_a_stale_edit_never_writes_the_undone_text_back() {
        let mut app = app("undo-editing");
        let cellar = child(&mut app, "Cellar");
        let mut view = WindowView::new(cellar);
        let ghost = app.draw_in_window(&mut view, |app| {
            let ghost = note(app, "boo");
            app.canvas.start_editing(ghost, crate::canvas::Field::Main);
            ghost
        });
        app.canvas.start_editing(ghost, crate::canvas::Field::Main);
        app.commit_history();
        app.undo();
        assert!(app.canvas.editing.is_none(), "the window that undid stops editing now");
        assert!(view.canvas.editing.is_some(), "the other window is not drawing");
        app.draw_in_window(&mut view, |_| {});
        assert!(view.canvas.editing.is_none(), "the other window stops when it next draws");
    }

    #[test]
    fn a_window_that_undoes_ends_the_main_windows_editing_too() {
        let mut app = app("undo-from-window");
        let cellar = child(&mut app, "Cellar");
        let ghost = note(&mut app, "boo");
        app.commit_history();
        app.canvas.start_editing(ghost, crate::canvas::Field::Main);
        let mut view = WindowView::new(cellar);
        app.draw_in_window(&mut view, |app| app.undo());
        assert!(app.canvas.editing.is_none(), "the main window's edit buffer is stale after the undo");
    }

    #[test]
    fn a_documents_board_is_never_opened_as_a_canvas() {
        let mut app = app("pages");
        let project = app.current;
        let create = fc_core::project_pages::ProjectPageCreate { project, title: Some("Plot".into()), content: None };
        let command = Command::Project(fc_core::project_info::ProjectCommand::PageCreate(create));
        let pages = app.dispatch(command).unwrap().boards[0];
        app.open_board(pages);
        assert_eq!(app.current, project);
    }
}

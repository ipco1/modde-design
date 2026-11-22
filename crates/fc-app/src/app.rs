//! App state and frame loop. OWNER: lead (integration). Agents: do not edit; ask the lead.
//!
//! Workspace / current board contract:
//! - `ws` holds every board. The board being shown is `current`.
//! - While a board is shown, its `Document` lives in `self.doc` (taken out of `ws`),
//!   so the canvas code can borrow it freely. `ws.boards[current].doc` is stale meanwhile.
//! - **MCP parity:** every user action is a `fc_core::Command` applied with [`FrankApp::dispatch`]
//!   (see `.kiro/skills/mcp-parity/SKILL.md`). UI code must not mutate `doc`/`ws` directly.
//! - Undo history is workspace-wide (`History<Workspace>`), committed when the user is at rest.

use crate::canvas::CanvasState;
use crate::icons::Icon;
use crate::media::MediaCache;
use crate::{breadcrumb, canvas, demo, import, inspector, projects, remote, story, theme, toolbar};
use eframe::egui::{self, Key, KeyboardShortcut, Modifiers};
use fc_core::{BoardId, Command, CommandError, Document, History, Id, Outcome, Workspace, command, project};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Select,
    Hand,
    Note,
    Wall,
    Board,
    Connect,
    Text,
    Scene,
    Rect,
    Ellipse,
    Pen,
}

impl Tool {
    /// (tool, icon, name, shortcut, hint)
    pub const ALL: [(Tool, Icon, &'static str, Key, &'static str); 11] = [
        (Tool::Select, Icon::Cursor, "Select", Key::V, "Click to select, drag to move. Double-click a board to open it."),
        (Tool::Hand, Icon::Hand, "Hand", Key::H, "Drag to pan. Scroll pans, Ctrl+scroll zooms."),
        (Tool::Note, Icon::Note, "Note", Key::N, "Click to drop a note."),
        (Tool::Wall, Icon::Columns, "Wall", Key::W, "Click to add a wall. Drop cards on it to stack them."),
        (Tool::Board, Icon::SquaresFour, "Board", Key::B, "Click to add a board inside this one."),
        (Tool::Connect, Icon::FlowArrow, "Connect", Key::C, "Drag from one card to another."),
        (Tool::Text, Icon::TextT, "Text", Key::T, "Click to add a text label."),
        (Tool::Scene, Icon::FilmSlate, "Scene", Key::S, "Click to add a story scene."),
        (Tool::Rect, Icon::Square, "Rectangle", Key::R, "Drag to draw a rectangle."),
        (Tool::Ellipse, Icon::Circle, "Ellipse", Key::O, "Drag to draw an ellipse."),
        (Tool::Pen, Icon::PenNib, "Pen", Key::P, "Click for corners, drag for curves."),
    ];

}

#[derive(Default)]
pub struct Selection {
    pub items: Vec<Id>,
    pub link: Option<Id>,
}

impl Selection {
    pub fn set(&mut self, id: Id) {
        self.items = vec![id];
        self.link = None;
    }
    pub fn clear(&mut self) {
        self.items.clear();
        self.link = None;
    }
    pub fn single(&self) -> Option<Id> {
        (self.items.len() == 1).then(|| self.items[0])
    }
}

pub struct FrankApp {
    /// Project folder (workspace.json + assets/).
    pub root: PathBuf,
    pub ws: Workspace,
    pub current: BoardId,
    /// The current board's canvas (see module docs).
    pub doc: Document,
    pub history: History<Workspace>,
    pub status: String,
    pub sel: Selection,
    pub tool: Tool,
    pub canvas: CanvasState,
    pub media: MediaCache,
    pub projects_ui: projects::ProjectsState,
    pub import_ui: import::ImportState,
    pub show_inspector: bool,
    pub show_projects: bool,
    /// Animation clock (kept for animated props; the Motion timeline UI is parked).
    pub time: f32,
    pub record: bool,
    pub story: Option<story::StoryState>,
    /// MCP live-mode socket. Started on the first frame (needs the egui context), see `remote.rs`.
    pub remote: Option<remote::RemoteServer>,
    dirty_since_save: bool,
    /// Set by every change to the model since the last undo commit. While it is false, `at_rest` skips the commit,
    /// whose comparison with the last snapshot walks the whole workspace (and idle frames keep coming while videos
    /// and GIFs play).
    has_uncommitted_changes: bool,
}

impl FrankApp {
    pub fn new(root: Option<PathBuf>) -> Self {
        let root = root.unwrap_or_else(project::default_root);
        let (ws, status) = match project::load(&root) {
            Ok(Some(ws)) if !ws.projects.is_empty() => (ws, format!("Opened {}", root.display())),
            Ok(_) => (demo::workspace(), "New workspace".to_owned()),
            Err(e) => (demo::workspace(), format!("Could not open {}: {e}", root.display())),
        };
        let current = ws.projects[0];
        let assets = project::assets_dir(&root);
        let mut app = FrankApp {
            media: MediaCache::new(assets),
            root,
            history: History::new(&Workspace::default()),
            doc: Document::default(),
            ws,
            current,
            status,
            sel: Selection::default(),
            tool: Tool::Select,
            canvas: CanvasState::default(),
            projects_ui: projects::ProjectsState::default(),
            import_ui: import::ImportState::default(),
            show_inspector: false,
            show_projects: true,
            time: 0.0,
            record: false,
            story: None,
            remote: None,
            dirty_since_save: false,
            has_uncommitted_changes: false,
        };
        app.history.reset(&app.ws);
        app.take_doc();
        // Normalize walls of files written by older builds (derived layout, not a user action).
        fc_core::wall::layout(&mut app.doc);
        app.has_uncommitted_changes = true;
        app
    }

    fn take_doc(&mut self) {
        if let Some(b) = self.ws.board_mut(self.current) {
            self.doc = std::mem::take(&mut b.doc);
        }
    }

    fn put_doc(&mut self) {
        if let Some(b) = self.ws.board_mut(self.current) {
            b.doc = std::mem::take(&mut self.doc);
        }
    }

    /// Applies a user action. The single path that changes the model (UI and MCP live mode).
    /// On error nothing changes and the message goes to the status line.
    pub fn dispatch(&mut self, cmd: Command) -> Result<Outcome, CommandError> {
        let path_before = self.ws.path(self.current);
        self.put_doc();
        let r = command::apply(&mut self.ws, &cmd);
        self.after_ws_change(&path_before);
        match &r {
            Ok(_) => self.dirty_since_save = true,
            Err(e) => self.status = e.to_string(),
        }
        r
    }

    /// After the workspace changed under the current doc (command, undo, redo): re-take the current
    /// doc, or leave a board that no longer exists for its nearest surviving ancestor.
    fn after_ws_change(&mut self, path_before: &[BoardId]) {
        self.has_uncommitted_changes = true;
        if self.ws.board(self.current).is_none() {
            let fallback = path_before.iter().rev().copied().find(|b| self.ws.board(*b).is_some());
            let target = fallback.or_else(|| self.ws.projects.first().copied()).unwrap_or_else(|| self.ws.add_project("Untitled"));
            self.current = target;
            self.take_doc();
            self.sel.clear();
            self.story = None;
            self.canvas.editing = None;
            self.canvas.pen.clear();
            self.canvas.restore_camera(target);
        } else {
            self.take_doc();
        }
        let doc = &self.doc;
        self.sel.items.retain(|id| doc.item(*id).is_some());
        self.sel.link = self.sel.link.filter(|l| doc.links.iter().any(|x| x.id == *l));
    }

    /// Records an undo step now (each MCP live command is its own step).
    pub fn commit_history(&mut self) {
        self.put_doc();
        if self.history.commit(&self.ws) {
            self.dirty_since_save = true;
        }
        self.take_doc();
        self.has_uncommitted_changes = false;
    }

    /// Switches the canvas to another board (keeps a camera per board).
    pub fn open_board(&mut self, id: BoardId) {
        if id == self.current || self.ws.board(id).is_none() {
            return;
        }
        self.canvas.remember_camera(self.current);
        self.put_doc();
        self.current = id;
        self.take_doc();
        fc_core::wall::layout(&mut self.doc);
        self.has_uncommitted_changes = true;
        self.sel.clear();
        self.story = None;
        self.canvas.editing = None;
        self.canvas.pen.clear();
        self.canvas.restore_camera(id);
    }

    /// Opens the parent board, if any.
    pub fn go_up(&mut self) {
        if let Some(p) = self.ws.board(self.current).and_then(|b| b.parent) {
            self.open_board(p);
        }
    }

    /// A full copy of the workspace with the current doc in place (for saving / thumbnails).
    pub fn snapshot(&self) -> Workspace {
        let mut ws = self.ws.clone();
        if let Some(b) = ws.board_mut(self.current) {
            b.doc = self.doc.clone();
        }
        ws
    }

    pub fn save(&mut self) {
        self.status = match project::save(&self.root, &self.snapshot()) {
            Ok(()) => {
                self.dirty_since_save = false;
                format!("Saved to {}", self.root.display())
            }
            Err(e) => format!("Save failed: {e}"),
        };
    }

    pub fn delete_selection(&mut self) {
        let board = self.current;
        if let Some(link) = self.sel.link.take() {
            let _ = self.dispatch(Command::LinkDelete(command::LinkDelete { board, link }));
        }
        let items = std::mem::take(&mut self.sel.items);
        if !items.is_empty() {
            // Deleting a board card deletes that board and everything inside it.
            let _ = self.dispatch(Command::ItemsDelete(command::ItemsDelete { board, items }));
        }
    }

    pub fn duplicate_selection(&mut self) {
        let items = self.sel.items.clone();
        if items.is_empty() {
            return;
        }
        if let Ok(out) = self.dispatch(Command::ItemsDuplicate(command::ItemsDuplicate { board: self.current, items, offset: None }))
            && !out.items.is_empty()
        {
            self.sel.items = out.items;
        }
    }

    pub fn undo(&mut self) {
        let path = self.ws.path(self.current);
        self.put_doc();
        self.history.undo(&mut self.ws);
        self.after_ws_change(&path);
        self.canvas.editing = None;
        self.dirty_since_save = true;
    }

    pub fn redo(&mut self) {
        let path = self.ws.path(self.current);
        self.put_doc();
        self.history.redo(&mut self.ws);
        self.after_ws_change(&path);
        self.canvas.editing = None;
        self.dirty_since_save = true;
    }

    pub fn set_tool(&mut self, tool: Tool) {
        if self.tool == Tool::Pen && tool != Tool::Pen {
            canvas::finish_pen(self, false);
        }
        self.tool = tool;
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        let cmd = |k| KeyboardShortcut::new(Modifiers::COMMAND, k);
        let cmd_shift = |k| KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, k);
        let (redo, undo, save, dup, up) = ctx.input_mut(|i| {
            (
                i.consume_shortcut(&cmd_shift(Key::Z)) || i.consume_shortcut(&cmd(Key::Y)),
                i.consume_shortcut(&cmd(Key::Z)),
                i.consume_shortcut(&cmd(Key::S)),
                i.consume_shortcut(&cmd(Key::D)),
                i.consume_shortcut(&KeyboardShortcut::new(Modifiers::ALT, Key::ArrowUp)),
            )
        });
        if save {
            self.save();
        }
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        if redo {
            self.redo();
        }
        if undo {
            self.undo();
        }
        if dup {
            self.duplicate_selection();
        }
        if up {
            self.go_up();
        }
        let (del, esc, enter, fit, plain) = ctx.input(|i| {
            let plain = i.modifiers.is_none();
            (
                i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace),
                i.key_pressed(Key::Escape),
                i.key_pressed(Key::Enter),
                i.modifiers.shift && i.key_pressed(Key::Num1),
                plain,
            )
        });
        if plain {
            for (tool, _, _, key, _) in Tool::ALL {
                if ctx.input(|i| i.key_pressed(key)) {
                    self.set_tool(tool);
                }
            }
        }
        if del {
            self.delete_selection();
        }
        if enter || esc {
            if self.tool == Tool::Pen && !self.canvas.pen.is_empty() {
                canvas::finish_pen(self, false);
            } else if esc {
                self.sel.clear();
                self.set_tool(Tool::Select);
            }
        }
        if fit {
            self.canvas.fit_requested = true;
        }
    }

    /// Records an undo step and autosaves when the user is at rest.
    fn at_rest(&mut self, ctx: &egui::Context) {
        let busy = ctx.input(|i| i.pointer.any_down()) || ctx.egui_wants_keyboard_input();
        if busy {
            return;
        }
        if self.has_uncommitted_changes {
            self.commit_history();
        }
        if self.dirty_since_save {
            self.save();
        }
    }
}

impl eframe::App for FrankApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // Canvas colour behind the floating islands (no dark strips in the panel margins).
        ui.painter().rect_filled(ui.max_rect(), 0.0, theme::CANVAS_BG);
        self.shortcuts(&ctx);
        import::handle_os_drops(self, &ctx);
        import::poll(self, &ctx);
        remote::poll(self, &ctx);

        if self.show_projects {
            egui::Panel::left("projects")
                .default_size(248.0)
                .min_size(200.0)
                .frame(theme::island_frame())
                .show(ui, |ui| projects::show(self, ui));
        }
        if self.show_inspector {
            egui::Panel::right("inspector")
                .default_size(272.0)
                .min_size(240.0)
                .frame(theme::island_frame())
                .show(ui, |ui| inspector::show(self, ui));
        }
        egui::CentralPanel::no_frame().show(ui, |ui| {
            canvas::show(self, ui);
            let rect = self.canvas.rect;
            breadcrumb::show(self, ui, rect);
            toolbar::show(self, ui, rect);
            import::paint_drop_overlay(self, ui, rect);
        });

        story::window(self, &ctx);
        self.media.end_frame();
        self.at_rest(&ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::ItemKind;

    #[test]
    fn at_rest_commits_an_undo_step_only_after_a_change() {
        let dir = std::env::temp_dir().join(format!("fc-app-at-rest-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = FrankApp::new(Some(dir.clone()));
        let ctx = egui::Context::default();
        app.at_rest(&ctx); // commits whatever loading normalised
        let loaded = app.snapshot();
        app.history.reset(&loaded);

        app.at_rest(&ctx);
        assert!(!app.history.can_undo(), "an idle frame records nothing");
        assert!(!app.has_uncommitted_changes);

        let note = command::ItemCreate {
            board: app.current,
            kind: ItemKind::Note { text: "Hi".into() },
            pos: None,
            size: None,
            name: None,
            wall: None,
            index: None,
        };
        app.dispatch(Command::ItemCreate(note)).unwrap();
        assert!(app.has_uncommitted_changes);
        app.at_rest(&ctx);
        assert!(app.history.can_undo(), "the command became an undo step");
        assert!(!app.has_uncommitted_changes);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

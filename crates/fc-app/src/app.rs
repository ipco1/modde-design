use crate::canvas::CanvasState;
use crate::{canvas, demo, inspector, story, theme, timeline};
use eframe::egui::{self, Key, KeyboardShortcut, Modifiers, RichText};
use fc_core::{Document, History, Id};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Select,
    Hand,
    Note,
    Scene,
    Connect,
    Text,
    Rect,
    Ellipse,
    Pen,
}

impl Tool {
    /// (tool, icon, name, shortcut, hint)
    pub const ALL: [(Tool, &'static str, &'static str, Key, &'static str); 9] = [
        (Tool::Select, "⬉", "Select", Key::V, "Click to select, drag to move. Double-click to edit text."),
        (Tool::Hand, "✋", "Hand", Key::H, "Drag to pan. Scroll pans, Ctrl+scroll zooms."),
        (Tool::Note, "🗒", "Note", Key::N, "Click to drop a note (Milanote)."),
        (Tool::Scene, "🎬", "Scene", Key::S, "Click to add a story scene (Storyflow)."),
        (Tool::Connect, "➡", "Connect", Key::C, "Drag from one item to another. Drop on empty space to branch."),
        (Tool::Text, "T", "Text", Key::T, "Click to add a text label."),
        (Tool::Rect, "⬛", "Rectangle", Key::R, "Drag to draw a rectangle. Shift keeps it square."),
        (Tool::Ellipse, "⚫", "Ellipse", Key::O, "Drag to draw an ellipse. Shift keeps it round."),
        (Tool::Pen, "✒", "Pen", Key::P, "Click for corners, drag for curves. Click the first point to close, Enter/Esc to finish."),
    ];

    pub fn info(self) -> (&'static str, &'static str, &'static str) {
        let (_, icon, name, _, hint) = Tool::ALL.iter().find(|t| t.0 == self).copied().expect("all tools listed");
        (icon, name, hint)
    }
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
    pub doc: Document,
    pub history: History,
    pub path: String,
    pub status: String,
    pub sel: Selection,
    pub tool: Tool,
    pub canvas: CanvasState,
    pub time: f32,
    pub playing: bool,
    pub record: bool,
    pub story: Option<story::StoryState>,
    pub timeline_ui: timeline::TimelineState,
}

impl FrankApp {
    pub fn new(path: Option<PathBuf>) -> Self {
        let (doc, path, status) = match path {
            Some(p) if p.exists() => match load(&p) {
                Ok(doc) => (doc, p, "Opened".to_owned()),
                Err(e) => (Document::default(), p, format!("Could not open: {e}")),
            },
            Some(p) => (Document::default(), p, "New file".to_owned()),
            None => (demo::build(), PathBuf::from("untitled.frank.json"), "Demo board loaded".to_owned()),
        };
        let mut canvas = CanvasState::default();
        canvas.fit_requested = true;
        FrankApp {
            history: History::new(&doc),
            doc,
            path: path.display().to_string(),
            status,
            sel: Selection::default(),
            tool: Tool::Select,
            canvas,
            time: 0.0,
            playing: false,
            record: false,
            story: None,
            timeline_ui: timeline::TimelineState::default(),
        }
    }

    fn replace_doc(&mut self, doc: Document) {
        self.doc = doc;
        self.history.reset(&self.doc);
        self.sel.clear();
        self.story = None;
        self.canvas.editing = None;
        self.canvas.pen.clear();
        self.canvas.fit_requested = true;
        self.time = 0.0;
    }

    pub fn save(&mut self) {
        self.status = match std::fs::write(&self.path, self.doc.to_json()) {
            Ok(()) => format!("Saved {}", self.path),
            Err(e) => format!("Save failed: {e}"),
        };
    }

    pub fn open(&mut self) {
        match load(&PathBuf::from(&self.path)) {
            Ok(doc) => {
                self.replace_doc(doc);
                self.status = format!("Opened {}", self.path);
            }
            Err(e) => self.status = format!("Open failed: {e}"),
        }
    }

    pub fn delete_selection(&mut self) {
        if let Some(link) = self.sel.link.take() {
            self.doc.remove_link(link);
        }
        let ids = std::mem::take(&mut self.sel.items);
        self.doc.remove(&ids);
    }

    pub fn duplicate_selection(&mut self) {
        let ids = self.doc.duplicate(&self.sel.items, fc_core::v2(24.0, 24.0));
        if !ids.is_empty() {
            self.sel.items = ids;
        }
    }

    pub fn undo(&mut self) {
        self.history.undo(&mut self.doc);
        self.after_history_jump();
    }

    pub fn redo(&mut self) {
        self.history.redo(&mut self.doc);
        self.after_history_jump();
    }

    fn after_history_jump(&mut self) {
        let doc = &self.doc;
        self.sel.items.retain(|id| doc.item(*id).is_some());
        self.sel.link = self.sel.link.filter(|l| doc.links.iter().any(|x| x.id == *l));
        self.canvas.editing = None;
    }

    pub fn set_tool(&mut self, tool: Tool) {
        if self.tool == Tool::Pen && tool != Tool::Pen {
            canvas::finish_pen(self, false);
        }
        self.tool = tool;
    }

    fn advance_time(&mut self, ctx: &egui::Context) {
        if !self.playing {
            return;
        }
        let dt = ctx.input(|i| i.stable_dt).min(0.1);
        let dur = self.doc.timeline.duration.max(0.1);
        self.time += dt;
        if self.time > dur {
            if self.doc.timeline.looping {
                self.time %= dur;
            } else {
                self.time = dur;
                self.playing = false;
            }
        }
        ctx.request_repaint();
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        let cmd = |k| KeyboardShortcut::new(Modifiers::COMMAND, k);
        let cmd_shift = |k| KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, k);
        let (redo, undo, save, open, dup) = ctx.input_mut(|i| {
            (
                i.consume_shortcut(&cmd_shift(Key::Z)) || i.consume_shortcut(&cmd(Key::Y)),
                i.consume_shortcut(&cmd(Key::Z)),
                i.consume_shortcut(&cmd(Key::S)),
                i.consume_shortcut(&cmd(Key::O)),
                i.consume_shortcut(&cmd(Key::D)),
            )
        });
        if save {
            self.save();
        }
        if open {
            self.open();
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
        let (del, esc, enter, space, home, fit, key, plain) = ctx.input(|i| {
            let plain = i.modifiers.is_none();
            (
                i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace),
                i.key_pressed(Key::Escape),
                i.key_pressed(Key::Enter),
                i.key_pressed(Key::Space),
                i.key_pressed(Key::Home),
                plain && i.key_pressed(Key::F),
                plain && i.key_pressed(Key::K),
                plain,
            )
        });
        if key {
            timeline::key_selection(self);
        }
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
        if space {
            self.playing = !self.playing;
        }
        if home {
            self.time = 0.0;
        }
        if fit {
            self.canvas.fit_requested = true;
        }
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("🎃 Frankencanvas").strong().color(theme::PUMPKIN).size(16.0));
            ui.separator();
            ui.menu_button("File", |ui| {
                if ui.button("New board").clicked() {
                    self.replace_doc(Document::default());
                    ui.close();
                }
                if ui.button("Load demo board").clicked() {
                    self.replace_doc(demo::build());
                    ui.close();
                }
                ui.separator();
                if ui.button("Open (Ctrl+O)").clicked() {
                    self.open();
                    ui.close();
                }
                if ui.button("Save (Ctrl+S)").clicked() {
                    self.save();
                    ui.close();
                }
            });
            ui.menu_button("Edit", |ui| {
                if ui.add_enabled(self.history.can_undo(), egui::Button::new("Undo (Ctrl+Z)")).clicked() {
                    self.undo();
                }
                if ui.add_enabled(self.history.can_redo(), egui::Button::new("Redo (Ctrl+Shift+Z)")).clicked() {
                    self.redo();
                }
                ui.separator();
                let has_sel = !self.sel.items.is_empty();
                if ui.add_enabled(has_sel, egui::Button::new("Duplicate (Ctrl+D)")).clicked() {
                    self.duplicate_selection();
                }
                if ui.add_enabled(has_sel || self.sel.link.is_some(), egui::Button::new("Delete (Del)")).clicked() {
                    self.delete_selection();
                }
            });
            ui.menu_button("View", |ui| {
                if ui.button("Zoom to fit (F)").clicked() {
                    self.canvas.fit_requested = true;
                    ui.close();
                }
                if ui.button("Zoom 100%").clicked() {
                    self.canvas.set_zoom_centered(1.0);
                    ui.close();
                }
            });
            ui.separator();
            if ui.button("▶ Play story").on_hover_text("Walk through the Storyflow scenes").clicked() {
                self.story = story::StoryState::start(&self.doc);
                if self.story.is_none() {
                    self.status = "Add a Scene (S) to play a story".into();
                }
            }
            ui.separator();
            ui.label("File:");
            ui.add(egui::TextEdit::singleline(&mut self.path).desired_width(220.0));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(&self.status).color(theme::TEXT_DIM));
            });
        });
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        ui.vertical_centered(|ui| {
            for (tool, icon, name, key, hint) in Tool::ALL {
                let btn = egui::Button::new(RichText::new(icon).size(18.0))
                    .selected(self.tool == tool)
                    .min_size(egui::vec2(36.0, 36.0));
                let resp = ui.add(btn).on_hover_text(format!("{name} ({key:?})\n{hint}"));
                if resp.clicked() {
                    self.set_tool(tool);
                }
                if matches!(tool, Tool::Hand | Tool::Connect) {
                    ui.separator();
                }
            }
        });
    }

    /// Records an undo step whenever the user is at rest.
    fn commit_history(&mut self, ctx: &egui::Context) {
        let busy = ctx.input(|i| i.pointer.any_down()) || ctx.egui_wants_keyboard_input();
        if !busy && !self.playing {
            self.history.commit(&self.doc);
        }
    }
}

fn load(path: &std::path::Path) -> Result<Document, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    Document::from_json(&text).map_err(|e| e.to_string())
}

impl eframe::App for FrankApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.advance_time(&ctx);
        self.shortcuts(&ctx);

        egui::Panel::top("top_bar").show(ui, |ui| self.top_bar(ui));
        egui::Panel::left("tools").exact_size(52.0).resizable(false).show(ui, |ui| self.toolbar(ui));
        egui::Panel::right("inspector")
            .default_size(290.0)
            .min_size(240.0)
            .show(ui, |ui| inspector::show(self, ui));
        egui::Panel::bottom("timeline")
            .default_size(200.0)
            .min_size(120.0)
            .resizable(true)
            .show(ui, |ui| timeline::show(self, ui));
        egui::CentralPanel::no_frame().show(ui, |ui| canvas::show(self, ui));

        story::window(self, &ctx);
        self.commit_history(&ctx);
    }
}

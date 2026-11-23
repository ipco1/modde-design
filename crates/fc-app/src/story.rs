//! Storyflow preview: walk the scene graph by clicking choices.

use crate::app::FrankApp;
use crate::theme;
use eframe::egui::{self, RichText};
use fc_core::{Document, Id, ItemKind};

pub struct StoryState {
    pub current: Id,
    trail: Vec<Id>,
}

impl StoryState {
    // ponytail: no "Play story" entry point while the mood board is the focus (see docs/TODO.md).
    #[allow(dead_code)]
    pub fn start(doc: &Document) -> Option<Self> {
        doc.story_start().map(|current| StoryState { current, trail: Vec::new() })
    }
}

pub fn window(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(state) = &app.story else { return };
    let current = state.current;
    let Some(item) = app.doc.item(current) else {
        app.story = None;
        return;
    };
    let (title, body) = match &item.kind {
        ItemKind::Scene { title, body } => (title.clone(), body.clone()),
        ItemKind::Note { text } => (item.name.clone(), text.clone()),
        _ => (item.name.clone(), String::new()),
    };
    let choices: Vec<(Id, String)> = app
        .doc
        .outgoing(current)
        .filter_map(|l| {
            let target = app.doc.item(l.to.item_id()?)?;
            let label = if l.label.is_empty() {
                match &target.kind {
                    ItemKind::Scene { title, .. } => title.clone(),
                    _ => target.name.clone(),
                }
            } else {
                l.label.clone()
            };
            Some((target.id, label))
        })
        .collect();

    let mut open = true;
    let mut go: Option<Id> = None;
    let mut back = false;
    let mut restart = false;
    egui::Window::new("▶ Story preview")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_width(380.0)
        .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-310.0, 50.0))
        .show(ctx, |ui| {
            ui.label(RichText::new(&title).heading().color(theme::warning()));
            ui.add_space(4.0);
            ui.label(&body);
            ui.add_space(10.0);
            if choices.is_empty() {
                ui.label(RichText::new("— The End —").italics().color(theme::text_secondary()));
            }
            for (to, label) in &choices {
                if ui.button(RichText::new(format!("➡ {label}")).color(theme::success())).clicked() {
                    go = Some(*to);
                }
            }
            ui.separator();
            ui.horizontal(|ui| {
                if ui.add_enabled(!app.story.as_ref().is_some_and(|s| s.trail.is_empty()), egui::Button::new("⬅ Back")).clicked() {
                    back = true;
                }
                if ui.button("⟲ Restart").clicked() {
                    restart = true;
                }
            });
        });

    let rect = app.canvas.rect;
    if let Some(state) = &mut app.story {
        if let Some(to) = go {
            state.trail.push(state.current);
            state.current = to;
        } else if back && let Some(prev) = state.trail.pop() {
            state.current = prev;
        } else if restart {
            state.trail.clear();
            state.current = app.doc.story_start().unwrap_or(state.current);
        }
        if (go.is_some() || back || restart)
            && let Some(item) = app.doc.item(state.current)
        {
            let pos = app.doc.transform_at(item, app.time).pos;
            app.canvas.cam.center_on(rect, pos);
        }
    }
    if !open {
        app.story = None;
    }
}

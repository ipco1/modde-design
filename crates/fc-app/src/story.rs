//! Storyflow preview: walk the scene graph by clicking choices. A kit window over the canvas's top-right corner;
//! each step centres the camera on the scene. Viewing only: it changes nothing (UI-only).

use crate::app::FrankApp;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize};
use eframe::egui::{self, RichText, vec2};

/// The window's content width, and its gap from the canvas's top-right corner (points).
const CONTENT_WIDTH: f32 = 360.0;
const WINDOW_GAP: f32 = 16.0;
/// Gap between the scene's text and its choices, and between choices.
const PART_GAP: f32 = 12.0;
const CHOICE_GAP: f32 = 4.0;
use fc_core::{Document, Id, ItemKind};

pub struct StoryState {
    pub current: Id,
    trail: Vec<Id>,
}

impl StoryState {
    // ponytail: no "Play story" entry point while the mood board is the focus (see docs/TODO.md).
    #[expect(dead_code, reason = "the story preview has no entry point until story mode returns")]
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
                fc_core::richtext::plain_text(&l.label)
            };
            Some((target.id, label))
        })
        .collect();

    let mut open = true;
    let mut go: Option<Id> = None;
    let mut back = false;
    let mut restart = false;
    let can_go_back = app.story.as_ref().is_some_and(|story| !story.trail.is_empty());
    egui::Window::new("Story preview")
        .id(egui::Id::unique("fc-story-preview"))
        .title_bar(false)
        .frame(widgets::modal_frame())
        .collapsible(false)
        .resizable(false)
        .pivot(egui::Align2::RIGHT_TOP)
        .default_pos(app.canvas.rect.right_top() + vec2(-WINDOW_GAP, WINDOW_GAP))
        .constrain_to(app.canvas.rect)
        .show(ctx, |ui| {
            ui.set_width(CONTENT_WIDTH);
            if widgets::modal_title_bar(ui, "Story preview").clicked() {
                open = false;
            }
            let heading = RichText::new(&title).font(theme::semibold(theme::UI_LG)).color(theme::text_primary());
            ui.add(egui::Label::new(heading).wrap());
            ui.add_space(CHOICE_GAP);
            let text = RichText::new(&body).font(theme::regular(theme::UI_MD)).color(theme::text_primary());
            ui.add(egui::Label::new(text).wrap());
            ui.add_space(PART_GAP);
            if choices.is_empty() {
                ui.label(RichText::new("The end").font(theme::medium(theme::UI_SM)).color(theme::text_secondary()));
            }
            for (to, label) in &choices {
                let arrow = Some(Icon::ArrowRight);
                let choice = widgets::button(ui, ButtonKind::Secondary, ButtonSize::Medium, arrow, label);
                if choice.clicked() {
                    go = Some(*to);
                }
                ui.add_space(CHOICE_GAP);
            }
            window_footer(ui, |ui| {
                let restart_icon = Some(Icon::ArrowCounterClockwise);
                if widgets::button(ui, ButtonKind::Ghost, ButtonSize::Small, restart_icon, "Restart").clicked() {
                    restart = true;
                }
                let back_button = ui.add_enabled_ui(can_go_back, |ui| {
                    widgets::button(ui, ButtonKind::Ghost, ButtonSize::Small, Some(Icon::ArrowLeft), "Back")
                });
                if back_button.inner.clicked() {
                    back = true;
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

/// The kit modal's footer for a window: a hairline, then the buttons right to left in one row as tall as a
/// button. (`widgets::modal_footer` takes all the height an auto-sized window offers.)
// ponytail: move to widgets.rs, or make `modal_footer` allocate one row.
pub(crate) fn window_footer(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(PART_GAP);
    widgets::separator(ui);
    ui.add_space(PART_GAP);
    let size = vec2(ui.available_width(), widgets::BUTTON_HEIGHT_MD);
    ui.allocate_ui_with_layout(size, egui::Layout::right_to_left(egui::Align::Center), add);
}

//! Headless tests of the templates area: frames drawn with the library, the preview, the suggestions, the save
//! dialog and the step view open, and the flows they run (preview, use, cancel, save, suggestions off).

use super::preview::{self, Action};
use super::*;
use crate::canvas;
use eframe::egui::{self, Pos2, Rect, vec2};
use fc_core::templates::SystemTemplate;
use fc_core::{ItemKind, command};

struct Harness {
    ctx: egui::Context,
    app: FrankApp,
    time_secs: f64,
    dir: std::path::PathBuf,
}

impl Harness {
    /// An app on a fresh, empty project board.
    fn new(name: &str) -> Harness {
        let dir = std::env::temp_dir().join(format!("fc-templates-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = FrankApp::new(Some(dir.clone()));
        let create = command::ProjectCreate { name: "Test".into() };
        let outcome = app.dispatch(Command::ProjectCreate(create)).unwrap();
        app.open_board(outcome.boards[0]);
        let mut harness = Harness { ctx: egui::Context::default(), app, time_secs: 0.0, dir };
        harness.frames(STARTUP_FRAMES);
        harness
    }

    fn frame(&mut self, events: Vec<egui::Event>) {
        self.time_secs += 1.0 / 60.0;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))),
            time: Some(self.time_secs),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        let mut output = self.ctx.run_ui(input, |ui| {
            canvas::show(app, ui);
            show(app, ui.ctx());
        });
        output.textures_delta.clear(); // no renderer in tests
    }

    fn frames(&mut self, count: usize) {
        for _ in 0..count {
            self.frame(vec![]);
        }
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Frames the canvas takes to settle its startup fit.
const STARTUP_FRAMES: usize = 12;

const MOOD_BOARD: TemplateRef = TemplateRef::System(SystemTemplate::MoodBoard);

#[test]
fn a_preview_draws_on_the_empty_board_and_applies_only_when_used() {
    let mut harness = Harness::new("preview-use");
    preview::start(&mut harness.app, MOOD_BOARD, true);
    harness.frames(2);
    assert!(harness.app.templates_ui.preview.is_some());
    assert!(harness.app.doc.items.is_empty(), "previewing applies nothing");
    assert!(harness.app.canvas.cam.zoom < 1.0, "the view fits the previewed content");

    preview::finish(&mut harness.app, Action::Use, true);
    harness.frames(1);
    assert!(harness.app.templates_ui.preview.is_none());
    assert!(!harness.app.doc.items.is_empty(), "the template's cards are on the board");
}

#[test]
fn a_cancelled_preview_leaves_the_board_empty_and_a_busy_board_gets_no_preview() {
    let mut harness = Harness::new("preview-cancel");
    preview::start(&mut harness.app, MOOD_BOARD, true);
    preview::finish(&mut harness.app, Action::Cancel, true);
    assert!(harness.app.doc.items.is_empty());

    let board = harness.app.current;
    apply(&mut harness.app, MOOD_BOARD, board, false);
    preview::start(&mut harness.app, TemplateRef::System(SystemTemplate::Storyboard), true);
    assert!(harness.app.templates_ui.preview.is_none(), "only an empty board previews");
}

#[test]
fn turning_the_sample_choice_off_rebuilds_the_preview_with_fewer_cards() {
    let mut harness = Harness::new("preview-sample");
    preview::start(&mut harness.app, MOOD_BOARD, true);
    let with_samples = harness.app.templates_ui.preview.as_ref().unwrap().doc.items.len();
    preview::finish(&mut harness.app, Action::None, false);
    let without = harness.app.templates_ui.preview.as_ref().unwrap().doc.items.len();
    assert!(without < with_samples, "{without} < {with_samples}");
}

#[test]
fn suggestions_show_on_an_empty_board_until_closed_or_turned_off() {
    let mut harness = Harness::new("suggest");
    assert!(suggest::is_shown(&harness.app));
    harness.app.templates_ui.dismissed.insert(harness.app.current);
    assert!(!suggest::is_shown(&harness.app));
    harness.app.templates_ui.dismissed.clear();
    let off = fc_core::templates::TemplateSuggestionsSet { is_on: false };
    harness.app.dispatch(Command::Template(TemplateCommand::SuggestionsSet(off))).unwrap();
    assert!(!suggest::is_shown(&harness.app));
}

#[test]
fn the_suggestions_follow_the_boards_name_and_ask_again_when_it_changes() {
    let mut harness = Harness::new("suggest-name");
    // An empty project root shows Home's own templates instead, so the bar is tested on a board inside it.
    let create = command::BoardCreate {
        parent: harness.app.current,
        name: "Untitled".into(),
        kind: Default::default(),
        at: None,
        wall: None,
        index: None,
    };
    let board = harness.app.dispatch(Command::BoardCreate(create)).unwrap().boards[0];
    harness.app.open_board(board);
    harness.frames(2);
    let rename = command::BoardRename { board, name: "Teaser storyboard".into() };
    harness.app.dispatch(Command::BoardRename(rename)).unwrap();
    harness.frames(2);
    let offered = harness.app.templates_ui.suggested.as_ref().expect("the bar asked").templates.clone();
    assert_eq!(offered[0], TemplateRef::System(SystemTemplate::Storyboard));

    let rename = command::BoardRename { board, name: "Pitch deck".into() };
    harness.app.dispatch(Command::BoardRename(rename)).unwrap();
    harness.frames(2);
    let offered = harness.app.templates_ui.suggested.as_ref().expect("the bar asked").templates.clone();
    assert_eq!(offered[0], TemplateRef::System(SystemTemplate::PitchDeck));
}

#[test]
fn renaming_one_of_my_templates_asks_the_suggestions_again_even_when_the_count_is_the_same() {
    let mut harness = Harness::new("suggest-library");
    let create = command::BoardCreate {
        parent: harness.app.current,
        name: "Zine".into(),
        kind: Default::default(),
        at: None,
        wall: None,
        index: None,
    };
    let board = harness.app.dispatch(Command::BoardCreate(create)).unwrap().boards[0];
    harness.app.open_board(board);
    let mut saved = Vec::new();
    for name in ["Older", "Newer"] {
        let save = serde_json::from_value(serde_json::json!({ "board": board, "name": name })).unwrap();
        harness.app.dispatch(Command::Template(TemplateCommand::Save(save))).unwrap();
        saved.push(harness.app.ws.templates.templates.last().unwrap().id);
    }
    harness.frames(2);
    let offered = harness.app.templates_ui.suggested.as_ref().expect("the bar asked").templates.clone();
    assert_eq!(offered[0], TemplateRef::User(saved[1]), "no name matches, so the latest comes first");

    let rename = serde_json::from_value(serde_json::json!({ "template": saved[0], "name": "Zine layout" })).unwrap();
    harness.app.dispatch(Command::Template(TemplateCommand::Update(rename))).unwrap();
    harness.frames(2);
    let offered = harness.app.templates_ui.suggested.as_ref().expect("the bar asked").templates.clone();
    assert_eq!(offered[0], TemplateRef::User(saved[0]), "the renamed template now matches the board's name");
}

#[test]
fn the_library_previews_the_chosen_template_and_use_applies_it_and_closes() {
    let mut harness = Harness::new("library");
    open_library(&mut harness.app);
    harness.frames(2);
    let library = harness.app.templates_ui.library.take().unwrap();
    library::handle(&mut harness.app, library, library::Request::Choose(MOOD_BOARD));
    harness.frames(2);
    assert!(harness.app.templates_ui.preview.is_some(), "the empty board previews it");
    let library = harness.app.templates_ui.library.take().unwrap();
    library::handle(&mut harness.app, library, library::Request::Use);
    assert!(harness.app.templates_ui.library.is_none());
    assert!(!harness.app.doc.items.is_empty());
}

#[test]
fn save_as_template_saves_the_board_into_my_templates() {
    let mut harness = Harness::new("save");
    let board = harness.app.current;
    apply(&mut harness.app, MOOD_BOARD, board, true);
    let board = harness.app.current;
    open_save_dialog(&mut harness.app, board);
    harness.frames(2);
    let dialog = harness.app.templates_ui.save.take().unwrap();
    save::save(&mut harness.app, dialog);
    let saved = &harness.app.ws.templates.templates;
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].name, "Test", "named after the board");
}

#[test]
fn the_step_view_and_the_guide_cards_draw_and_a_step_view_edit_is_a_command() {
    let mut harness = Harness::new("steps");
    let guide = TemplateRef::System(SystemTemplate::ThreeActStory);
    let board = harness.app.current;
    apply(&mut harness.app, guide, board, true);
    harness.frames(3);
    let first = harness.app.doc.items.iter().find(|item| matches!(item.kind, ItemKind::GuideStep(_))).unwrap().id;
    open_step_view(&mut harness.app, first);
    harness.frames(2);
    assert!(harness.app.templates_ui.step_view.is_some());
    let center = harness.app.doc.item(first).unwrap().transform.pos;
    let screen = harness.app.canvas.cam.to_screen(harness.app.canvas.rect, center);
    harness.frame(vec![egui::Event::PointerMoved(screen)]);
    let update = fc_core::kinds::guide::GuideStepUpdate {
        board: harness.app.current,
        item: first,
        is_done: Some(true),
        ..Default::default()
    };
    harness.app.dispatch(Command::Guide(fc_core::kinds::GuideCommand::StepUpdate(update))).unwrap();
    harness.frames(1);
    let doc = &harness.app.doc;
    let step = fc_core::kinds::guide::step(doc.item(first).unwrap()).unwrap();
    assert_eq!(fc_core::kinds::guide::progress(doc, step.guide).done, 1);
}

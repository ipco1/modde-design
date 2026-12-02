//! A headless Settings window for tests: an app on a throwaway project, one frame at a time, and the texts painted.
//!
//! The preferences are shared by the whole process (`prefs.rs`), and tests run in parallel. So a test checks a
//! preference change through `prefs::patch` on its own `Prefs` where it can, and a test that has to change the
//! shared ones takes [`shared_preferences_turn`] for its whole length.

use crate::app::FrankApp;
use eframe::egui::{self, Pos2, Rect, Vec2};

/// The one lock for the process's shared preferences: every Settings test that changes them holds it.
pub(crate) static SHARED_PREFERENCES: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Takes the turn on the shared preferences, also after a test that held it failed.
pub(crate) fn shared_preferences_turn() -> std::sync::MutexGuard<'static, ()> {
    SHARED_PREFERENCES.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A window large enough for the 880 × 620 modal.
const SCREEN: Vec2 = Vec2::new(1440.0, 900.0);

pub(crate) struct Harness {
    pub ctx: egui::Context,
    pub app: FrankApp,
    time_secs: f64,
}

impl Harness {
    /// An app with Settings open on `section`.
    pub fn open_at(name: &str, section: super::Section) -> Self {
        let dir = std::env::temp_dir().join(format!("fc-settings-test-{}-{name}", std::process::id()));
        // A leftover folder from an earlier run would only hold an older project; starting clean keeps runs equal.
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = FrankApp::new(Some(dir));
        super::open_at(&mut app, section);
        let mut harness = Harness { ctx: egui::Context::default(), app, time_secs: 0.0 };
        for _ in 0..2 {
            harness.frame(vec![]);
        }
        harness
    }

    /// One frame of the shortcuts and the Settings window with `events`. Returns every text painted.
    pub fn frame(&mut self, events: Vec<egui::Event>) -> Vec<String> {
        self.time_secs += 1.0 / 60.0;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)),
            time: Some(self.time_secs),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        let mut output = self.ctx.run_ui(input, |ui| {
            crate::shortcuts::handle(app, ui.ctx());
            super::show(app, ui.ctx());
        });
        output.textures_delta.clear();
        painted_texts(&output)
    }
}

fn painted_texts(output: &egui::FullOutput) -> Vec<String> {
    let mut texts = Vec::new();
    for clipped in &output.shapes {
        collect_texts(&clipped.shape, &mut texts);
    }
    texts
}

fn collect_texts(shape: &egui::Shape, texts: &mut Vec<String>) {
    match shape {
        egui::Shape::Text(text) => texts.push(text.galley.text().to_owned()),
        egui::Shape::Vec(shapes) => {
            for shape in shapes {
                collect_texts(shape, texts);
            }
        }
        _ => {}
    }
}

#[test]
fn every_section_is_listed_and_the_open_one_shows_its_title() {
    let mut harness = Harness::open_at("sections", super::Section::Canvas);
    let texts = harness.frame(vec![]);
    for section in super::GROUPS.iter().flat_map(|(_, sections)| sections.iter()) {
        assert!(texts.iter().any(|text| text == section.label()), "{} is listed", section.label());
    }
    assert!(texts.iter().any(|text| text == "Show the dot grid"), "the Canvas page is open: {texts:?}");
}

#[test]
fn ctrl_comma_opens_settings() {
    let mut harness = Harness::open_at("ctrl-comma", super::Section::General);
    harness.app.settings.is_open = false;
    let press = egui::Event::Key {
        key: egui::Key::Comma,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    };
    harness.frame(vec![egui::Event::ModifiersChanged(egui::Modifiers::COMMAND), press]);
    assert!(harness.app.settings.is_open);
}

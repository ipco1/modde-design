//! Settings inside a whole app frame (the board, the panels and every window), headless: clicks inside the window
//! act only on the window, never on the board under it, and its Close button closes it.

use crate::app::FrankApp;
use eframe::egui::{self, Modifiers, PointerButton, Pos2, Rect, Vec2, pos2};
use fc_core::{Command, ItemKind, command, v2};

/// Tall, so the canvas menu (taller than a laptop screen) shows every row.
const SCREEN: Vec2 = Vec2::new(1920.0, 2000.0);
/// Seconds between two clicks, so egui never reads them as a double-click.
const CLICK_PAUSE_SECS: f64 = 1.0;

struct AppHarness {
    ctx: egui::Context,
    app: FrankApp,
    time_secs: f64,
    /// The window in egui points (a real window shrinks in points as the interface scale grows).
    screen: Vec2,
}

impl AppHarness {
    /// An app on a board covered by one huge rectangle, so any click that reaches the board selects it.
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("fc-settings-app-test-{}-{name}", std::process::id()));
        // A leftover folder from an earlier run would only hold an older project; starting clean keeps runs equal.
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = FrankApp::new(Some(dir));
        let project = app.dispatch(Command::ProjectCreate(command::ProjectCreate { name: "Test".into() })).unwrap();
        app.open_board(project.boards[0]);
        let note = command::ItemCreate {
            board: app.current,
            kind: ItemKind::Rect { radius: 0.0 },
            pos: Some(v2(0.0, 0.0)),
            size: Some(v2(4_000.0, 4_000.0)),
            name: None,
            wall: None,
            index: None,
        };
        app.dispatch(Command::ItemCreate(note)).unwrap();
        let mut harness = AppHarness { ctx: egui::Context::default(), app, time_secs: 0.0, screen: SCREEN };
        for _ in 0..6 {
            harness.frame(vec![]);
        }
        harness.app.sel.clear();
        harness
    }

    fn frame(&mut self, events: Vec<egui::Event>) {
        self.frame_texts(events);
    }

    /// One frame; every text painted with the centre of its rect.
    fn frame_texts(&mut self, events: Vec<egui::Event>) -> Vec<(String, Pos2)> {
        self.frame_painted(events).into_iter().map(|text| (text.text, text.center)).collect()
    }

    /// One frame; every text painted, with where and in which colour.
    fn frame_painted(&mut self, events: Vec<egui::Event>) -> Vec<Painted> {
        self.time_secs += 1.0 / 60.0;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.screen)),
            time: Some(self.time_secs),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        let mut output = self.ctx.run_ui(input, |ui| app.frame_ui(ui));
        output.textures_delta.clear(); // no renderer in tests
        let mut texts = Vec::new();
        for clipped in &output.shapes {
            collect_texts(&clipped.shape, &mut texts);
        }
        texts
    }

    fn click(&mut self, pos: Pos2) {
        self.time_secs += CLICK_PAUSE_SECS;
        self.frame(vec![egui::Event::PointerMoved(pos)]);
        let button = PointerButton::Primary;
        let modifiers = Modifiers::NONE;
        let press = egui::Event::PointerButton { pos, button, pressed: true, modifiers };
        self.frame(vec![egui::Event::PointerMoved(pos), press]);
        let release = egui::Event::PointerButton { pos, button, pressed: false, modifiers };
        self.frame(vec![egui::Event::PointerMoved(pos), release]);
        self.frame(vec![]);
    }

    /// The Settings window's rect on screen: centred, 880 × 620.
    fn window(&self) -> Rect {
        Rect::from_center_size(Rect::from_min_size(Pos2::ZERO, self.screen).center(), Vec2::new(880.0, 620.0))
    }
}

/// A text the frame painted.
struct Painted {
    text: String,
    center: Pos2,
    color: egui::Color32,
}

fn collect_texts(shape: &egui::Shape, texts: &mut Vec<Painted>) {
    match shape {
        egui::Shape::Text(text) => {
            let rect = Rect::from_min_size(text.pos, text.galley.size());
            let color = text.galley.job.sections.first().map_or(text.fallback_color, |section| section.format.color);
            texts.push(Painted { text: text.galley.text().to_owned(), center: rect.center(), color });
        }
        egui::Shape::Vec(shapes) => {
            for shape in shapes {
                collect_texts(shape, texts);
            }
        }
        _ => {}
    }
}

#[test]
fn the_close_button_closes_the_window() {
    let mut harness = AppHarness::new("close");
    super::open_at(&mut harness.app, super::Section::General);
    harness.frame(vec![]);
    let window = harness.window();
    harness.click(pos2(window.right() - 8.0 - 16.0, window.top() + 24.0));
    assert!(!harness.app.settings.is_open, "the X closes Settings");
    assert!(harness.app.sel.items.is_empty(), "the click didn't reach the board");
}

#[test]
fn a_click_on_a_section_in_the_list_never_reaches_the_board() {
    let mut harness = AppHarness::new("nav-click");
    super::open_at(&mut harness.app, super::Section::General);
    harness.frame(vec![]);
    let window = harness.window();
    // The list's third row (Appearance): header 48, top padding 8, two group headers and two items above it.
    for y in (100..400).step_by(20) {
        harness.click(pos2(window.left() + 100.0, window.top() + y as f32));
    }
    assert!(harness.app.settings.is_open);
    assert!(harness.app.sel.items.is_empty(), "no click inside the window selected the note under it");
}


/// The interface scale and the theme are shared by the whole process; tests that change them take turns.
static SHARED_PREFERENCES: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn set_interface_scale(harness: &mut AppHarness, scale: f32) {
    let set = fc_core::remote::PrefsSet { interface_scale: Some(scale), ..Default::default() };
    crate::prefs::apply_set(&set).expect("a scale in range");
    // A real window shrinks in points as the interface grows.
    harness.screen = Vec2::new(1920.0, 1010.0) / scale;
    for _ in 0..3 {
        harness.frame(vec![]);
    }
}

#[test]
fn every_scale_segment_and_the_close_button_answer_at_every_interface_scale() {
    let _turn = SHARED_PREFERENCES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    for scale in [1.0_f32, 1.1, 1.25, 0.9] {
        let mut harness = AppHarness::new(&format!("scale-{scale}"));
        set_interface_scale(&mut harness, scale);
        super::open_at(&mut harness.app, super::Section::Appearance);
        let texts = harness.frame_texts(vec![]);
        for (label, wanted) in [("90 %", 0.9), ("100 %", 1.0), ("110 %", 1.1), ("125 %", 1.25)] {
            if wanted == scale {
                continue;
            }
            let center = texts.iter().find(|(text, _)| text == label).map(|(_, center)| *center).expect(label);
            // The segment's right part, where the review's clicks were lost.
            harness.click(center + Vec2::new(10.0, 0.0));
            assert_eq!(crate::prefs::get().interface_scale, wanted, "{label} at {scale}");
            assert!(harness.app.sel.items.is_empty(), "the click on {label} at {scale} didn't reach the board");
            set_interface_scale(&mut harness, scale);
        }
        let window = harness.window();
        harness.click(pos2(window.right() - 24.0, window.top() + 24.0));
        assert!(!harness.app.settings.is_open, "the X closes Settings at {scale}");
    }
    let mut harness = AppHarness::new("scale-reset");
    set_interface_scale(&mut harness, 1.0);
}

#[test]
fn picking_a_theme_in_the_app_menu_never_selects_the_card_under_it() {
    let _turn = SHARED_PREFERENCES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut harness = AppHarness::new("theme-menu");
    let before = crate::theme::mode();
    harness.click(pos2(32.0, 22.0));
    let mut texts = harness.frame_texts(vec![]);
    for label in ["Preferences", "Theme"] {
        let center = texts.iter().find(|(text, _)| text == label).map(|(_, center)| *center).expect(label);
        // Submenus open on hover after a short delay.
        for _ in 0..20 {
            harness.time_secs += 0.05;
            texts = harness.frame_texts(vec![egui::Event::PointerMoved(center)]);
        }
    }
    let wanted = match before {
        crate::theme::ThemeMode::Light => "Dark",
        crate::theme::ThemeMode::Dark => "Light",
    };
    let row = texts.iter().find(|(text, _)| text == wanted).map(|(_, center)| *center).expect(wanted);
    let board = harness.app.canvas.rect;
    assert!(board.contains(row), "the row sits over the board, so a click that leaks would select the rectangle");
    harness.click(row);
    assert_ne!(crate::theme::mode(), before, "the theme changed");
    assert!(harness.app.sel.items.is_empty(), "the click on the menu row didn't select the rectangle under it");
    crate::theme::set_mode(&harness.ctx, before);
}

#[test]
fn the_app_menu_is_dark_in_the_light_theme_too() {
    let _turn = SHARED_PREFERENCES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut harness = AppHarness::new("dark-menu");
    let before = crate::theme::mode();
    crate::theme::set_mode(&harness.ctx, crate::theme::ThemeMode::Light);
    harness.click(pos2(32.0, 22.0));
    let painted = harness.frame_painted(vec![]);
    let settings = painted.iter().find(|text| text.text == "Settings…").expect("the app menu is open");
    assert_eq!(settings.color, crate::theme::overlay_text(), "rows are light text on the dark surface");
    let quit = painted.iter().find(|text| text.text == "Ctrl+Q").expect("Quit shows its shortcut");
    assert_eq!(quit.color, crate::theme::overlay_text_secondary());
    crate::theme::set_mode(&harness.ctx, before);
}

#[test]
fn the_empty_canvas_menu_keeps_its_top_level_short_and_adds_through_a_submenu() {
    let mut harness = AppHarness::new("canvas-menu");
    let pos = pos2(300.0, 150.0);
    harness.time_secs += CLICK_PAUSE_SECS;
    harness.frame(vec![egui::Event::PointerMoved(pos)]);
    let button = PointerButton::Secondary;
    let modifiers = Modifiers::NONE;
    harness.frame(vec![egui::Event::PointerMoved(pos), egui::Event::PointerButton { pos, button, pressed: true, modifiers }]);
    harness.frame(vec![egui::Event::PointerMoved(pos), egui::Event::PointerButton { pos, button, pressed: false, modifiers }]);
    let texts: Vec<String> = harness.frame_texts(vec![]).into_iter().map(|(text, _)| text).collect();
    for wanted in ["Paste", "Add", "Select all", "View", "Board background", "Present", "Board settings…"] {
        assert!(texts.iter().any(|text| text == wanted), "{wanted} in {texts:?}");
    }
    assert!(!texts.iter().any(|text| text == "New note"), "the New … entries wait in Add ›");
    assert!(!texts.iter().any(|text| text == "Preferences…"), "preferences live in the app menu");
}

//! A whole app frame (the board, the panels and every window) run headless, for the click tests of Settings ›
//! Agent and MCP, Notifications and Language and region, and their captures. Each frame keeps the texts painted
//! with where and in which colour, and the shapes, so a test can find a control by its label and click it.

use crate::app::FrankApp;
use eframe::egui::{self, Modifiers, PointerButton, Pos2, Rect, Vec2, pos2};
use fc_core::{Command, ItemKind, command, v2};

/// A laptop-sized window.
pub const SCREEN: Vec2 = Vec2::new(1440.0, 900.0);
/// Seconds between two clicks, so egui never reads them as a double-click.
const CLICK_PAUSE_SECS: f64 = 1.0;

/// The preferences are shared by the whole process; the tests of these sections that change them take turns.
pub static SHARED_PREFERENCES: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// A text a frame painted.
#[derive(Clone, Debug)]
pub struct Painted {
    pub text: String,
    pub rect: Rect,
    pub color: egui::Color32,
}

pub struct AppHarness {
    pub ctx: egui::Context,
    pub app: FrankApp,
    pub time_secs: f64,
    pub screen: Vec2,
    /// The last frame's output, for captures.
    pub last_output: Option<egui::FullOutput>,
    /// Every texture the frames uploaded, for captures (fonts, icons).
    pub textures: egui::TexturesDelta,
}

impl AppHarness {
    /// An app on a board covered by one huge rectangle, so any click that reaches the board selects it.
    pub fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("fc-settings-d-{}-{name}", std::process::id()));
        // A leftover folder from an earlier run would only hold an older project; starting clean keeps runs equal.
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = FrankApp::new(Some(dir));
        let project = app.dispatch(Command::ProjectCreate(command::ProjectCreate { name: "Test".into() })).unwrap();
        app.open_board(project.boards[0]);
        let cover = command::ItemCreate {
            board: app.current,
            kind: ItemKind::Rect { radius: 0.0 },
            pos: Some(v2(0.0, 0.0)),
            size: Some(v2(4_000.0, 4_000.0)),
            name: None,
            wall: None,
            index: None,
        };
        app.dispatch(Command::ItemCreate(cover)).unwrap();
        let mut harness = AppHarness {
            ctx: egui::Context::default(),
            app,
            time_secs: 0.0,
            screen: SCREEN,
            last_output: None,
            textures: egui::TexturesDelta::default(),
        };
        for _ in 0..6 {
            harness.frame(vec![]);
        }
        harness.app.sel.clear();
        harness
    }

    /// An app with Settings open on `section`.
    pub fn open_at(name: &str, section: super::super::Section) -> Self {
        let mut harness = AppHarness::new(name);
        super::super::open_at(&mut harness.app, section);
        for _ in 0..3 {
            harness.frame(vec![]);
        }
        harness
    }

    /// One frame with `events`; every text painted.
    pub fn frame(&mut self, events: Vec<egui::Event>) -> Vec<Painted> {
        self.time_secs += 1.0 / 60.0;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.screen)),
            time: Some(self.time_secs),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        let mut output = self.ctx.run_ui(input, |ui| app.frame_ui(ui));
        let delta = std::mem::take(&mut output.textures_delta);
        self.textures.append(delta);
        let mut texts = Vec::new();
        for clipped in &output.shapes {
            collect_texts(&clipped.shape, &mut texts);
        }
        self.last_output = Some(output);
        texts
    }

    /// A few frames, so the windows settle.
    pub fn settle(&mut self) -> Vec<Painted> {
        let mut texts = Vec::new();
        for _ in 0..3 {
            texts = self.frame(vec![]);
        }
        texts
    }

    pub fn click(&mut self, pos: Pos2) {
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

    /// Where `label` was painted last frame (the first match, or the `nth` one).
    pub fn find(&mut self, label: &str) -> Painted {
        self.find_nth(label, 0)
    }

    pub fn find_nth(&mut self, label: &str, nth: usize) -> Painted {
        let texts = self.settle();
        let found = texts.iter().filter(|text| text.text == label).nth(nth).cloned();
        found.unwrap_or_else(|| panic!("{label:?} (#{nth}) is not painted: {:?}", names(&texts)))
    }

    /// Clicks the control at the right end of the row whose label is `label`: a switch, a select, a segment.
    pub fn click_row_control(&mut self, label: &str) {
        let row = self.find(label);
        let window = self.window();
        // Controls sit at the row's right edge: the page's right padding is 32 px.
        let control_x = window.right() - 32.0 - 14.0;
        self.click(pos2(control_x, row.rect.bottom() + 1.0));
    }

    /// Clicks the text `label` where it was painted.
    pub fn click_text(&mut self, label: &str) {
        let painted = self.find(label);
        self.click(painted.rect.center());
    }

    /// Whether `label` is painted this frame.
    pub fn shows(&mut self, label: &str) -> bool {
        self.settle().iter().any(|text| text.text == label)
    }

    /// The Settings window's rect on screen: centred, 880 × 620.
    pub fn window(&self) -> Rect {
        Rect::from_center_size(Rect::from_min_size(Pos2::ZERO, self.screen).center(), Vec2::new(880.0, 620.0))
    }

    /// Whether the board under the window was selected by a click (it must never be).
    pub fn board_was_clicked(&self) -> bool {
        !self.app.sel.items.is_empty()
    }
}

fn names(texts: &[Painted]) -> Vec<&str> {
    texts.iter().map(|text| text.text.as_str()).collect()
}

fn collect_texts(shape: &egui::Shape, texts: &mut Vec<Painted>) {
    match shape {
        egui::Shape::Text(text) => {
            let rect = Rect::from_min_size(text.pos, text.galley.size());
            let color = text.galley.job.sections.first().map_or(text.fallback_color, |section| section.format.color);
            let color = text.override_text_color.unwrap_or(color);
            texts.push(Painted { text: text.galley.text().to_owned(), rect, color });
        }
        egui::Shape::Vec(shapes) => {
            for shape in shapes {
                collect_texts(shape, texts);
            }
        }
        _ => {}
    }
}

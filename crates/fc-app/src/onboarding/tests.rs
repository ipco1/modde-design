//! The onboarding's rules, and its steps and tips clicked through a whole headless app frame.

use super::*;
use crate::settings::agent::full_app::AppHarness;
use fc_core::ids::PersonId;

/// Holds the turn on the shared preferences and puts back what the onboarding changes.
struct PrefsKept {
    has_finished_onboarding: bool,
    cursor_color: u8,
    _turn: std::sync::MutexGuard<'static, ()>,
}

impl PrefsKept {
    fn take() -> Self {
        let turn = crate::settings::tests::shared_preferences_turn();
        let prefs = crate::prefs::get();
        PrefsKept {
            has_finished_onboarding: prefs.has_finished_onboarding,
            cursor_color: prefs.cursor_color,
            _turn: turn,
        }
    }
}

impl Drop for PrefsKept {
    fn drop(&mut self) {
        let (finished, color) = (self.has_finished_onboarding, self.cursor_color);
        crate::prefs::update(|prefs| {
            prefs.has_finished_onboarding = finished;
            prefs.cursor_color = color;
        });
    }
}

fn person_zero_name(app: &FrankApp) -> String {
    let person = app.ws.people.iter().find(|person| person.id == PersonId::LOCAL);
    person.map(|person| person.name.clone()).unwrap_or_default()
}

#[test]
fn a_first_run_that_never_finished_it_opens_on_welcome_and_any_other_start_stays_closed() {
    let _kept = PrefsKept::take();
    crate::prefs::update(|prefs| prefs.has_finished_onboarding = false);
    assert_eq!(OnboardingState::at_start(true).step, Some(Step::Welcome));
    assert_eq!(OnboardingState::at_start(false).step, None, "a folder with projects in it");
    crate::prefs::update(|prefs| prefs.has_finished_onboarding = true);
    assert_eq!(OnboardingState::at_start(true).step, None, "finished once on this computer");
}

#[test]
fn the_steps_go_forward_and_back_in_order_and_back_stops_at_welcome() {
    assert_eq!(Step::Welcome.next(), Some(Step::Profile));
    assert_eq!(Step::Agent.next(), Some(Step::Start));
    assert_eq!(Step::Start.next(), None);
    assert_eq!(Step::Profile.previous(), Some(Step::Welcome));
    assert_eq!(Step::Welcome.previous(), None);
}

#[test]
fn the_last_step_names_what_its_button_does() {
    assert_eq!(main_button_label(Step::Start, StartChoice::Sample), "Open the sample project");
    assert_eq!(main_button_label(Step::Start, StartChoice::EmptyBoard), "Create the board");
    assert_eq!(main_button_label(Step::Modes, StartChoice::EmptyBoard), "Continue");
}

#[test]
fn a_colour_out_of_the_person_colours_is_refused() {
    let set = PrefsSet { cursor_color: Some(crate::widgets::PERSON_COLOR_COUNT as u8), ..Default::default() };
    assert!(crate::prefs::check(&set).is_err());
    let set = PrefsSet { cursor_color: Some(3), ..Default::default() };
    assert!(crate::prefs::check(&set).is_ok());
    let mut prefs = crate::prefs::Prefs::default();
    crate::prefs::patch(&mut prefs, &set);
    assert_eq!(prefs.cursor_color, 3);
}

#[test]
fn clicking_through_every_step_renames_you_starts_an_empty_board_and_remembers_it_was_seen() {
    let _kept = PrefsKept::take();
    crate::prefs::update(|prefs| prefs.has_finished_onboarding = false);
    let mut harness = AppHarness::new("onboarding-walk");
    let projects_before = harness.app.ws.projects.len();
    open_tour(&mut harness.app);
    assert!(harness.shows("Welcome to Modde"));
    assert!(harness.shows("No account needed. Projects stay on this computer."));
    harness.click_text("Get started");
    assert_eq!(harness.app.onboarding_ui.step, Some(Step::Profile));
    assert!(harness.shows("Make it yours"));
    harness.app.onboarding_ui.name = "Ana Ruiz".to_owned();
    let colour = harness.find_nth("Your colour", 0).rect;
    // The third swatch: 32 px targets 8 px apart, under the label.
    harness.click(pos2(colour.left() + 16.0 + 2.0 * 40.0, colour.bottom() + 10.0 + 16.0));
    assert_eq!(crate::prefs::get().cursor_color, 2, "the third colour is yours");
    harness.click_text("Continue");
    assert_eq!(person_zero_name(&harness.app), "Ana Ruiz", "leaving Make it yours renames person 0");
    assert!(harness.shows("Three modes, one project"));
    harness.click_text("Back");
    assert_eq!(harness.app.onboarding_ui.step, Some(Step::Profile));
    harness.click_text("Continue");
    harness.click_text("Continue");
    assert!(harness.shows("Work next to your agent"));
    assert!(harness.shows("MCP config"));
    harness.click_text("Skip for now");
    assert!(harness.shows("How do you want to start?"));
    harness.click_text("Start with an empty board");
    assert!(harness.shows("Create the board"));
    harness.click_text("Create the board");
    assert!(!covers_window(&harness.app));
    assert!(crate::prefs::get().has_finished_onboarding);
    assert_eq!(harness.app.ws.projects.len(), projects_before + 1, "a new project");
    assert_eq!(harness.app.ws.projects.last().copied(), Some(harness.app.current), "and its board is open");
}

#[test]
fn the_tips_point_at_the_toolbar_the_modes_and_share_then_stop() {
    let _kept = PrefsKept::take();
    let mut harness = AppHarness::new("onboarding-tips");
    harness.app.onboarding_ui.tip = Some(coach::Tip::first());
    assert!(harness.shows("Add anything to the board"));
    assert!(harness.shows("1 of 3"));
    harness.click_text("Next");
    assert!(harness.shows("Switch modes"));
    harness.click_text("Next");
    assert!(harness.shows("Share and connect agents"));
    harness.click_text("Done");
    assert!(!harness.shows("Share and connect agents"));
    assert_eq!(harness.app.onboarding_ui.tip, None);
}

#[test]
fn skip_setup_closes_it_keeps_the_typed_name_and_starts_no_tips() {
    let _kept = PrefsKept::take();
    crate::prefs::update(|prefs| prefs.has_finished_onboarding = false);
    let mut harness = AppHarness::new("onboarding-skip");
    open_tour(&mut harness.app);
    harness.click_text("Get started");
    harness.app.onboarding_ui.name = "Sam".to_owned();
    harness.click_text("Skip setup");
    assert!(!covers_window(&harness.app));
    assert_eq!(harness.app.onboarding_ui.tip, None);
    assert_eq!(person_zero_name(&harness.app), "Sam");
    assert!(crate::prefs::get().has_finished_onboarding);
}

#[test]
fn while_it_is_open_canvas_keys_leave_the_board_alone() {
    let mut harness = AppHarness::new("onboarding-keys");
    open_tour(&mut harness.app);
    harness.settle();
    let items_before = harness.app.doc.items.len();
    harness.app.sel.items = harness.app.doc.items.iter().map(|item| item.id).collect();
    let delete = egui::Event::Key {
        key: Key::Delete,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    harness.frame(vec![delete]);
    harness.settle();
    assert_eq!(harness.app.doc.items.len(), items_before, "Delete did not reach the board under it");
}

/// Every step and the first tip, light and dark, rasterized headless and printed as `ONBOARDING-CAPTURE <name>
/// <png in hex>` lines, for comparing with the pen on a machine without a window to show the app in.
/// `cargo test -p fc-app onboarding_captures -- --ignored --nocapture --test-threads=1`
#[cfg(unix)]
#[test]
#[ignore = "prints captures; run by hand"]
fn onboarding_captures() {
    let _kept = PrefsKept::take();
    let shots = [
        ("O-01", Some(Step::Welcome)),
        ("O-02", Some(Step::Profile)),
        ("O-03", Some(Step::Modes)),
        ("O-04", Some(Step::Agent)),
        ("O-05", Some(Step::Start)),
        ("O-06", None),
    ];
    for (mode, suffix) in [(theme::ThemeMode::Light, "light"), (theme::ThemeMode::Dark, "dark")] {
        for (name, step) in shots {
            let mut harness = AppHarness::with_textures(&format!("onboarding-capture-{name}-{suffix}"), true);
            theme::set_mode(&harness.ctx, mode);
            match step {
                Some(step) => {
                    open_tour(&mut harness.app);
                    harness.app.onboarding_ui.step = Some(step);
                    harness.app.onboarding_ui.name = "Ana Ruiz".to_owned();
                }
                None => harness.app.onboarding_ui.tip = Some(coach::Tip::first()),
            }
            harness.frame(vec![egui::Event::PointerMoved(pos2(2.0, 890.0))]);
            for _ in 0..30 {
                harness.frame(vec![]);
            }
            let (pixels, width, height) = crate::settings::agent::captures::rasterize(&mut harness);
            let image = image::RgbaImage::from_fn(width as u32, height as u32, |x, y| {
                let pixel = pixels[y as usize * width + x as usize];
                let channel = |value: f32| (value * 255.0).round() as u8;
                image::Rgba([channel(pixel[0]), channel(pixel[1]), channel(pixel[2]), 255])
            });
            let mut png = Vec::new();
            image.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
            let hex: String = png.iter().map(|byte| format!("{byte:02x}")).collect();
            println!("ONBOARDING-CAPTURE {name}-{suffix} {hex}");
            theme::set_mode(&harness.ctx, theme::ThemeMode::Light);
        }
    }
}

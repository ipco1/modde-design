//! Tests of the window, General, Appearance, About and Account, and of their preferences (`prefs::patch` and
//! `prefs::check` on local values: the shared preferences are global and tests run in parallel).

use super::Section;
use eframe::egui;
use super::tests::Harness;
use crate::prefs::{self, Prefs, ReduceMotion, StartPlace};
use fc_core::remote::PrefsSet;

fn shows(texts: &[String], wanted: &str) -> bool {
    texts.iter().any(|text| text == wanted)
}

#[test]
fn the_window_has_its_header_and_close_closes_it() {
    let mut harness = Harness::open_at("header", Section::General);
    let texts = harness.frame(vec![]);
    assert!(shows(&texts, "Settings"), "{texts:?}");
    assert!(shows(&texts, "Sign in"), "the Account group reads Sign in while signed out");
    let press = egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    harness.frame(vec![press]);
    assert!(!harness.app.settings.is_open, "Esc closes the window");
}

#[test]
fn general_shows_startup_projects_and_updates() {
    let mut harness = Harness::open_at("general", Section::General);
    let texts = harness.frame(vec![]);
    for wanted in ["Startup", "Open on start", "The last board", "Restore zoom and position", "Projects folder"] {
        assert!(shows(&texts, wanted), "{wanted} in {texts:?}");
    }
    for wanted in ["Autosave", "On", "Check for updates automatically", "Check now", "Not checked yet."] {
        assert!(shows(&texts, wanted), "{wanted} in {texts:?}");
    }
    let root = harness.app.root.display().to_string();
    assert!(shows(&texts, &root), "the projects folder row shows the open folder");
    assert!(shows(&texts, &format!("Version {}", super::updates::VERSION)));
}

#[test]
fn appearance_shows_the_three_themes_the_scales_and_reduce_motion() {
    let mut harness = Harness::open_at("appearance", Section::Appearance);
    let texts = harness.frame(vec![]);
    for wanted in ["Theme", "Light", "Dark", "System", "Interface scale", "90 %", "125 %", "Follow the system"] {
        assert!(shows(&texts, wanted), "{wanted} in {texts:?}");
    }
    assert!(shows(&texts, "Show undo and redo buttons"));
}

#[test]
fn about_names_the_app_and_its_licence() {
    let mut harness = Harness::open_at("about", Section::About);
    let texts = harness.frame(vec![]);
    assert!(shows(&texts, "Modde Design"), "{texts:?}");
    assert!(shows(&texts, &format!("Version {} · AGPL-3.0", super::updates::VERSION)));
    for wanted in ["What's new", "Help and documentation", "Report a problem", "Licences"] {
        assert!(shows(&texts, wanted), "{wanted} in {texts:?}");
    }
}

#[test]
fn account_says_you_are_not_signed_in() {
    let mut harness = Harness::open_at("account", Section::Account);
    let texts = harness.frame(vec![]);
    assert!(shows(&texts, "You are not signed in"), "{texts:?}");
    assert!(shows(&texts, "Create an account"));
}

#[test]
fn general_and_appearance_preferences_patch_only_the_fields_sent() {
    let mut local = Prefs::default();
    let set = PrefsSet {
        opens_on_start: Some(StartPlace::Home),
        restores_board_view: Some(false),
        checks_for_updates: Some(false),
        theme_follows_system: Some(true),
        interface_scale: Some(1.25),
        reduce_motion: Some(ReduceMotion::On),
        ..PrefsSet::default()
    };
    prefs::patch(&mut local, &set);
    assert_eq!(local.opens_on_start, StartPlace::Home);
    assert!(!local.restores_board_view);
    assert!(!local.checks_for_updates);
    assert!(local.theme_follows_system);
    assert_eq!(local.interface_scale, 1.25);
    assert_eq!(local.reduce_motion, ReduceMotion::On);
    assert!(local.shows_undo_redo, "a field not sent keeps its value");
    prefs::patch(&mut local, &PrefsSet { projects_folder: Some(Some("/tmp/x".to_owned())), ..PrefsSet::default() });
    assert_eq!(local.projects_folder.as_deref(), Some("/tmp/x"));
    prefs::patch(&mut local, &PrefsSet { projects_folder: Some(None), ..PrefsSet::default() });
    assert_eq!(local.projects_folder, None, "null goes back to the default folder");
}

#[test]
fn an_interface_scale_out_of_range_or_not_a_number_is_refused() {
    for scale in [0.5, 0.89, 1.26, 4.0, f32::NAN, f32::INFINITY] {
        let set = PrefsSet { interface_scale: Some(scale), ..PrefsSet::default() };
        assert!(prefs::check(&set).is_err(), "{scale}");
    }
    for scale in [0.9, 1.0, 1.1, 1.25] {
        let set = PrefsSet { interface_scale: Some(scale), ..PrefsSet::default() };
        assert!(prefs::check(&set).is_ok(), "{scale}");
    }
}

#[test]
fn a_projects_folder_must_be_an_existing_absolute_folder() {
    let relative = PrefsSet { projects_folder: Some(Some("projects".to_owned())), ..PrefsSet::default() };
    assert!(prefs::check(&relative).is_err());
    let missing = std::env::temp_dir().join("fc-settings-no-such-folder-9f1c");
    let missing = PrefsSet { projects_folder: Some(Some(missing.display().to_string())), ..PrefsSet::default() };
    assert!(prefs::check(&missing).is_err());
    let existing = std::env::temp_dir().display().to_string();
    assert!(prefs::check(&PrefsSet { projects_folder: Some(Some(existing)), ..PrefsSet::default() }).is_ok());
    assert!(prefs::check(&PrefsSet { projects_folder: Some(None), ..PrefsSet::default() }).is_ok());
}

#[test]
fn a_prefs_file_from_before_settings_keeps_the_new_defaults() {
    let loaded: Prefs = serde_json::from_str(r#"{"theme":"dark","shows_undo_redo":false}"#).unwrap();
    assert_eq!(loaded.opens_on_start, StartPlace::LastBoard);
    assert!(loaded.restores_board_view);
    assert!(loaded.checks_for_updates);
    assert!(!loaded.theme_follows_system);
    assert_eq!(loaded.interface_scale, 1.0);
    assert_eq!(loaded.reduce_motion, ReduceMotion::FollowSystem);
}

#[test]
fn prefs_set_reads_the_new_fields_in_snake_case() {
    let json = r#"{"opens_on_start":"home","reduce_motion":"follow_system","interface_scale":1.1,"projects_folder":null}"#;
    let set: PrefsSet = serde_json::from_str(json).unwrap();
    assert_eq!(set.opens_on_start, Some(StartPlace::Home));
    assert_eq!(set.reduce_motion, Some(ReduceMotion::FollowSystem));
    assert_eq!(set.interface_scale, Some(1.1));
    assert_eq!(set.projects_folder, Some(None), "null clears the folder");
}


#[test]
fn change_folder_asks_for_the_picker_after_the_frame_instead_of_opening_it_inside_the_window() {
    let mut harness = super::canvas::harness::SectionHarness::open_at("change-folder", Section::General);
    harness.click_text("Change…");
    // The click's frame only asks; `settings::after_frame` opens the picker over the native window, which a
    // headless frame doesn't have, so nothing blocks here.
    assert!(harness.app.settings.wants_projects_folder);
    assert!(!harness.board_was_touched());
}

#[test]
fn the_interface_scale_control_is_the_pens_settings_segmented_control() {
    let mut harness = super::canvas::harness::SectionHarness::open_at("scale-control", Section::Appearance);
    let texts = harness.frame(vec![]);
    let find = |label: &str| texts.iter().find(|text| text.text == label).unwrap_or_else(|| panic!("{label}"));
    for label in ["90 %", "100 %", "110 %", "125 %"] {
        assert_eq!(find(label).font_size, 11.0, "pen: 11 px Medium labels");
    }
    // From the track's left edge (2 px inset, 10 px padding before the first label) to the page's right padding.
    let track_left = find("90 %").rect.left() - 12.0;
    let track_right = harness.window().right() - 32.0;
    let width = track_right - track_left;
    // Pen `GC1vh`: 214 px (Pencil measures Inter a little differently from egui).
    assert!((width - 214.0).abs() <= 4.0, "the control is {width} px wide");
}

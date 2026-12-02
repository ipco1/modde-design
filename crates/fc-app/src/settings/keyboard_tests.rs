//! Settings › Keyboard shortcuts in a whole app frame: every control and state clicked as a person would, the keys
//! pressed afterwards on the board, the owner's scenario MOP4, and the captures next to the pen's.

use super::super::Section;
use super::super::canvas::harness::{SectionHarness, capture_dir, names};
use eframe::egui::{Key, Modifiers, Pos2, pos2};
use fc_core::remote::{PrefsSet, ShortcutSet};
use std::collections::BTreeMap;

/// The shortcut set is shared by the whole process: these tests take turns and leave the defaults behind.
static SHORTCUTS: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Holds the turn on the shortcut set; restores the defaults when it starts and when it ends.
struct ShortcutsTurn {
    _turn: std::sync::MutexGuard<'static, ()>,
}

impl ShortcutsTurn {
    fn take() -> Self {
        let turn = SHORTCUTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        restore_defaults();
        ShortcutsTurn { _turn: turn }
    }
}

impl Drop for ShortcutsTurn {
    fn drop(&mut self) {
        restore_defaults();
    }
}

fn restore_defaults() {
    let set = PrefsSet { restores_default_shortcuts: Some(true), ..Default::default() };
    crate::prefs::apply_set(&set).expect("restoring is always valid");
}

const COMMAND_SHIFT: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);

fn shortcuts_page(name: &str) -> SectionHarness {
    SectionHarness::open_at(&format!("keyboard-{name}"), Section::Keyboard)
}

/// Where the search field is: the bar's left end, 16 px under the top of the page.
fn search_field(harness: &SectionHarness) -> Pos2 {
    let window = harness.window();
    // 216 px list + 1 px line + 32 px padding; 48 px header + 1 px line + 8 + 16 px padding + half the field.
    pos2(window.left() + 217.0 + 32.0 + 40.0, window.top() + 49.0 + 8.0 + 16.0 + 12.0)
}

/// Types `text` into the search field, replacing what is there.
fn search(harness: &mut SectionHarness, text: &str) {
    let field = search_field(harness);
    harness.click(field);
    harness.key(Key::A, Modifiers::COMMAND);
    harness.key(Key::Backspace, Modifiers::NONE);
    harness.frame(vec![eframe::egui::Event::Text(text.to_owned())]);
    // Click away from the field, on the page's empty bottom, so it no longer has the keyboard.
    let window = harness.window();
    harness.click(pos2(window.left() + 400.0, window.bottom() - 10.0));
}

/// The centre of the key caps on the row titled `label`.
fn keys_of(harness: &mut SectionHarness, label: &str) -> Pos2 {
    let texts = harness.frame(vec![]);
    let Some(title) = texts.iter().find(|text| text.text == label) else {
        panic!("{label} is not painted: {:?}", names(&texts))
    };
    let on_the_row = texts.iter().filter(|text| {
        (text.rect.center().y - title.rect.center().y).abs() < 4.0 && text.rect.left() > title.rect.right() + 40.0
    });
    let Some(cap) = on_the_row.min_by(|a, b| a.rect.left().total_cmp(&b.rect.left())) else {
        panic!("{label} has no keys painted")
    };
    cap.rect.center()
}

/// Clicks the switch at the right end of the row titled `label`.
fn click_switch_of(harness: &mut SectionHarness, label: &str) {
    let row = harness.find_nth(label, 0);
    let window = harness.window();
    // The page's right padding is 32 px, the row's 8 px, and the switch is 28 px wide.
    harness.click(pos2(window.right() - 32.0 - 8.0 - 14.0, row.y));
}

/// Presses `key` with `modifiers` on the board, with Settings closed.
fn press_on_board(harness: &mut SectionHarness, key: Key, modifiers: Modifiers) {
    harness.app.settings.is_open = false;
    harness.frame(vec![]);
    harness.key(key, modifiers);
}

fn shows(harness: &mut SectionHarness, label: &str) -> bool {
    names(&harness.frame(vec![])).contains(&label)
}

fn custom_keys(id: &str) -> Option<Vec<String>> {
    crate::prefs::get().custom_shortcuts.get(id).cloned()
}

#[test]
fn the_page_draws_the_pens_bar_groups_and_rows() {
    let _turn = ShortcutsTurn::take();
    let mut harness = shortcuts_page("pen");
    let texts = harness.frame(vec![]);
    let wanted_texts = ["Search shortcuts", "After Effects (default)", "Restore defaults", "Tools", "Select", "Hand", "Note"];
    for wanted in wanted_texts {
        assert!(names(&texts).contains(&wanted), "{wanted} in {:?}", names(&texts));
    }
    let select = harness.find_nth("Select", 0);
    let hand = harness.find_nth("Hand", 0);
    assert_eq!(hand.y - select.y, 36.0, "a row is 36 px tall");
    assert!(names(&texts).contains(&"V") && names(&texts).contains(&"H"), "the tool keys show as caps");
}

#[test]
fn recorded_keys_fire_their_action_and_the_old_keys_no_longer_do() {
    let _turn = ShortcutsTurn::take();
    let mut harness = shortcuts_page("record");
    search(&mut harness, "my tasks");
    let keys = keys_of(&mut harness, "Show or hide My tasks");
    harness.click(keys);
    assert!(shows(&mut harness, "Press the new keys…"));
    harness.key(Key::Y, COMMAND_SHIFT);
    assert!(!shows(&mut harness, "Press the new keys…"));
    assert_eq!(custom_keys("app.my_tasks"), Some(vec!["Ctrl+Shift+Y".to_owned()]));
    assert_eq!(crate::prefs::get().shortcut_set, ShortcutSet::Custom);
    assert!(shows(&mut harness, "Y"), "the row shows its new keys");
    assert!(!crate::my_tasks::is_open(&harness.app), "the recorded keys didn't also run the shortcut");
    assert!(!harness.board_was_touched(), "no press reached the board under the window");

    press_on_board(&mut harness, Key::T, COMMAND_SHIFT);
    assert!(!crate::my_tasks::is_open(&harness.app), "the old keys do nothing");
    press_on_board(&mut harness, Key::Y, COMMAND_SHIFT);
    assert!(crate::my_tasks::is_open(&harness.app), "the new keys open My tasks");
}

#[test]
fn esc_while_recording_cancels_and_keeps_settings_open() {
    let _turn = ShortcutsTurn::take();
    let mut harness = shortcuts_page("cancel");
    search(&mut harness, "my tasks");
    let keys = keys_of(&mut harness, "Show or hide My tasks");
    harness.click(keys);
    harness.key(Key::Escape, Modifiers::NONE);
    assert!(!shows(&mut harness, "Press the new keys…"));
    assert!(harness.app.settings.is_open, "Esc stopped the recording, not the window");
    assert_eq!(custom_keys("app.my_tasks"), None);
}

#[test]
fn taken_keys_name_their_shortcut_and_use_for_moves_them() {
    let _turn = ShortcutsTurn::take();
    let mut harness = shortcuts_page("conflict");
    search(&mut harness, "my tasks");
    let keys = keys_of(&mut harness, "Show or hide My tasks");
    harness.click(keys);
    harness.key(Key::K, Modifiers::COMMAND);
    assert!(shows(&mut harness, "Ctrl+K is already used by Search."));
    assert!(shows(&mut harness, "Use for Show or hide My tasks"));
    harness.click_text("Cancel");
    assert!(!shows(&mut harness, "Ctrl+K is already used by Search."));
    assert_eq!(custom_keys("app.my_tasks"), None, "Cancel changes nothing");

    let keys = keys_of(&mut harness, "Show or hide My tasks");
    harness.click(keys);
    harness.key(Key::K, Modifiers::COMMAND);
    harness.click_text("Use for Show or hide My tasks");
    assert_eq!(custom_keys("app.my_tasks"), Some(vec!["Ctrl+K".to_owned()]));
    assert_eq!(custom_keys("app.search"), Some(Vec::new()), "Search lost the keys");
    assert!(!harness.board_was_touched());
}

#[test]
fn keys_copy_uses_can_only_be_cancelled() {
    let _turn = ShortcutsTurn::take();
    let mut harness = shortcuts_page("fixed");
    search(&mut harness, "duplicate");
    let keys = keys_of(&mut harness, "Duplicate");
    harness.click(keys);
    harness.key(Key::C, Modifiers::COMMAND);
    assert!(shows(&mut harness, "Ctrl+C is already used by Copy, which can't change."));
    assert!(!shows(&mut harness, "Use for Duplicate"));
}

#[test]
fn the_switch_turns_a_shortcut_off_and_its_keys_do_nothing() {
    let _turn = ShortcutsTurn::take();
    let mut harness = shortcuts_page("switch");
    search(&mut harness, "hide the interface");
    click_switch_of(&mut harness, "Hide the interface");
    assert!(crate::prefs::get().shortcuts_off.contains("view.hide_interface"));
    assert!(!crate::prefs::is_shortcut_on("view.hide_interface"));
    assert!(!harness.board_was_touched());
    press_on_board(&mut harness, Key::Backslash, Modifiers::COMMAND);
    assert!(!crate::topbar::is_interface_hidden(&harness.app), "an off shortcut does nothing");

    crate::settings::open_at(&mut harness.app, Section::Keyboard);
    click_switch_of(&mut harness, "Hide the interface");
    assert!(crate::prefs::is_shortcut_on("view.hide_interface"));
    press_on_board(&mut harness, Key::Backslash, Modifiers::COMMAND);
    assert!(crate::topbar::is_interface_hidden(&harness.app));
}

#[test]
fn the_reset_arrow_on_a_changed_row_gives_back_its_default_keys() {
    let _turn = ShortcutsTurn::take();
    let custom = BTreeMap::from([("app.my_tasks".to_owned(), Some(vec!["Ctrl+Shift+Y".to_owned()]))]);
    crate::prefs::apply_set(&PrefsSet { custom_shortcuts: Some(custom), ..Default::default() }).unwrap();
    let mut harness = shortcuts_page("reset");
    search(&mut harness, "my tasks");
    let keys = keys_of(&mut harness, "Show or hide My tasks");
    harness.frame(vec![eframe::egui::Event::PointerMoved(keys)]);
    // The arrow sits 12 px left of the caps (6 px of cap padding), 24 px wide.
    let reset = pos2(keys.x - 6.0 - 12.0 - 12.0 - 4.0, keys.y);
    harness.click(reset);
    assert_eq!(custom_keys("app.my_tasks"), None);
    assert!(shows(&mut harness, "T"), "the row shows Ctrl Shift T again");
}

#[test]
fn search_finds_actions_by_name_or_keys_and_says_when_nothing_matches() {
    let _turn = ShortcutsTurn::take();
    let mut harness = shortcuts_page("search");
    search(&mut harness, "dup");
    assert!(shows(&mut harness, "Duplicate") && shows(&mut harness, "Duplicate layers"));
    assert!(!shows(&mut harness, "Select"), "rows that don't match are hidden");
    search(&mut harness, "ctrl+shift+t");
    assert!(shows(&mut harness, "Show or hide My tasks"));
    search(&mut harness, "xyz");
    assert!(shows(&mut harness, "No shortcut matches “xyz”"));
    assert!(shows(&mut harness, "Search by action or by keys, like Ctrl+D."));
}

#[test]
fn the_set_select_switches_between_after_effects_and_custom() {
    let _turn = ShortcutsTurn::take();
    let mut harness = shortcuts_page("set");
    harness.click_text("After Effects (default)");
    harness.click_text("Custom");
    assert_eq!(crate::prefs::get().shortcut_set, ShortcutSet::Custom);
    harness.click_text("Custom");
    harness.click_text("After Effects (default)");
    assert_eq!(crate::prefs::get().shortcut_set, ShortcutSet::AfterEffects);
    assert!(!harness.board_was_touched(), "the menu's rows didn't reach the board");
}

#[test]
fn restore_defaults_asks_first_and_only_restore_clears_the_changes() {
    let _turn = ShortcutsTurn::take();
    let custom = BTreeMap::from([("app.my_tasks".to_owned(), Some(vec!["Ctrl+Shift+Y".to_owned()]))]);
    let off = BTreeMap::from([("view.present".to_owned(), false)]);
    let set = PrefsSet { custom_shortcuts: Some(custom), shortcuts_on: Some(off), ..Default::default() };
    crate::prefs::apply_set(&set).unwrap();
    let mut harness = shortcuts_page("restore");
    harness.click_text("Restore defaults");
    assert!(shows(&mut harness, "Restore every shortcut?"));
    assert!(shows(&mut harness, "Your changes to 2 shortcuts go back to the After Effects defaults."));
    harness.click_text("Cancel");
    assert!(!shows(&mut harness, "Restore every shortcut?"));
    assert_eq!(crate::shortcuts::user_set::changed_count(&crate::prefs::get()), 2);
    harness.click_text("Restore defaults");
    harness.click_text("Restore");
    let prefs = crate::prefs::get();
    assert_eq!(crate::shortcuts::user_set::changed_count(&prefs), 0);
    assert_eq!(prefs.shortcut_set, ShortcutSet::AfterEffects);
    assert!(harness.app.settings.is_open, "the window stays open behind the question");
    assert!(!harness.board_was_touched());
}

#[test]
fn question_mark_opens_settings_on_keyboard_shortcuts() {
    let _turn = ShortcutsTurn::take();
    let mut harness = shortcuts_page("question-mark");
    harness.app.settings.section = Section::General;
    press_on_board(&mut harness, Key::Questionmark, Modifiers::SHIFT);
    assert!(harness.app.settings.is_open);
    assert_eq!(harness.app.settings.section, Section::Keyboard);
}

/// Owner scenario MOP4 (`docs/ROADMAP.md`): change three shortcuts, keep the set, go back to the After Effects set
/// and to the custom one again, each checked by pressing the keys on the board.
#[test]
fn mop4_change_three_shortcuts_keep_the_set_and_go_back_to_after_effects() {
    let _turn = ShortcutsTurn::take();
    let mut harness = shortcuts_page("mop4");
    let changes = [
        ("my tasks", "Show or hide My tasks", Key::Y, COMMAND_SHIFT),
        ("hide the interface", "Hide the interface", Key::I, Modifiers::COMMAND.plus(Modifiers::ALT)),
        ("present", "Present", Key::F8, Modifiers::NONE),
    ];
    for (query, label, key, modifiers) in changes {
        search(&mut harness, query);
        let keys = keys_of(&mut harness, label);
        harness.click(keys);
        harness.key(key, modifiers);
    }
    let prefs = crate::prefs::get();
    assert_eq!(prefs.shortcut_set, ShortcutSet::Custom);
    assert_eq!(prefs.custom_shortcuts.len(), 3, "{:?}", prefs.custom_shortcuts);
    let saved = serde_json::to_string(&prefs).unwrap();
    assert!(saved.contains("\"custom_shortcuts\"") && saved.contains("Ctrl+Alt+I"), "the set goes into prefs.json");

    press_on_board(&mut harness, Key::I, Modifiers::COMMAND.plus(Modifiers::ALT));
    assert!(crate::topbar::is_interface_hidden(&harness.app), "the custom keys work");
    press_on_board(&mut harness, Key::I, Modifiers::COMMAND.plus(Modifiers::ALT));
    assert!(!crate::topbar::is_interface_hidden(&harness.app));

    crate::settings::open_at(&mut harness.app, Section::Keyboard);
    harness.click_text("Custom");
    harness.click_text("After Effects (default)");
    assert_eq!(crate::prefs::get().shortcut_set, ShortcutSet::AfterEffects);
    assert_eq!(crate::prefs::get().custom_shortcuts.len(), 3, "the custom set is kept");
    press_on_board(&mut harness, Key::I, Modifiers::COMMAND.plus(Modifiers::ALT));
    assert!(!crate::topbar::is_interface_hidden(&harness.app), "the custom keys rest");
    press_on_board(&mut harness, Key::Backslash, Modifiers::COMMAND);
    assert!(crate::topbar::is_interface_hidden(&harness.app), "After Effects' keys are back");
    press_on_board(&mut harness, Key::Backslash, Modifiers::COMMAND);

    crate::settings::open_at(&mut harness.app, Section::Keyboard);
    harness.click_text("After Effects (default)");
    harness.click_text("Custom");
    press_on_board(&mut harness, Key::Y, COMMAND_SHIFT);
    assert!(crate::my_tasks::is_open(&harness.app), "picking the custom set brings its keys back");
    assert!(!harness.board_was_touched());
}

#[test]
fn capture_the_page_and_its_states_in_both_themes() {
    let Some(folder) = capture_dir() else { return };
    let _turn = ShortcutsTurn::take();
    for (mode, theme_name) in [(crate::theme::ThemeMode::Light, "light"), (crate::theme::ThemeMode::Dark, "dark")] {
        let capture = |harness: &mut SectionHarness, state: &str| {
            harness.frame(vec![eframe::egui::Event::PointerGone]);
            harness.settle();
            harness.capture(&folder.join(format!("08-keyboard-app-{state}-{theme_name}.png")));
        };
        let mut harness = shortcuts_page(&format!("capture-{theme_name}"));
        crate::theme::set_mode(&harness.ctx, mode);
        // The pen's screen: Hide the interface is off.
        let off = BTreeMap::from([("view.hide_interface".to_owned(), false)]);
        crate::prefs::apply_set(&PrefsSet { shortcuts_on: Some(off), ..Default::default() }).unwrap();
        capture(&mut harness, "default");
        search(&mut harness, "dup");
        capture(&mut harness, "search");
        search(&mut harness, "xyz");
        capture(&mut harness, "no-match");
        search(&mut harness, "my tasks");
        let keys = keys_of(&mut harness, "Show or hide My tasks");
        harness.click(keys);
        capture(&mut harness, "recording");
        harness.key(Key::K, Modifiers::COMMAND);
        capture(&mut harness, "conflict");
        harness.click_text("Cancel");
        harness.click_text("Restore defaults");
        capture(&mut harness, "restore-confirm");
        harness.click_text("Cancel");
        restore_defaults();
    }
    crate::theme::set_mode(&eframe::egui::Context::default(), crate::theme::ThemeMode::Light);
}

/// MCP parity: an agent's `prefs_set` over the live socket lists the shortcuts, rebinds one, turns one off and
/// restores the defaults, as the page's rows do.
#[cfg(unix)]
#[test]
fn an_agent_rebinds_turns_off_lists_and_restores_shortcuts_over_the_live_socket() {
    use fc_core::remote::{ClientHello, Request, ViewCommand};
    let _turn = ShortcutsTurn::take();
    let mut harness = super::super::agent::full_app::AppHarness::new("keyboard-agent");
    let agent = ClientHello { client: "Kiro".into(), session: 1, fc_mcp_version: crate::remote::APP_VERSION.into() };
    let mut ask = |set: PrefsSet| {
        let request = Request::View { view: ViewCommand::PrefsSet(set) };
        harness.ask(request, Some(agent.clone()))
    };
    let listed = ask(PrefsSet { lists_shortcuts: Some(true), ..Default::default() });
    assert!(listed.ok, "{:?}", listed.error);
    let shortcuts = listed.result["shortcuts"].as_array().expect("the answer lists the shortcuts");
    let duplicate = shortcuts.iter().find(|shortcut| shortcut["id"] == "edit.duplicate").expect("edit.duplicate");
    assert_eq!(duplicate["keys"], serde_json::json!(["Ctrl+D"]));

    let custom = BTreeMap::from([("edit.duplicate".to_owned(), Some(vec!["Ctrl+J".to_owned()]))]);
    let off = BTreeMap::from([("view.present".to_owned(), false)]);
    let changed = ask(PrefsSet { custom_shortcuts: Some(custom), shortcuts_on: Some(off), ..Default::default() });
    assert!(changed.ok, "{:?}", changed.error);
    assert_eq!(changed.result["custom_shortcuts"]["edit.duplicate"], serde_json::json!(["Ctrl+J"]));
    assert_eq!(changed.result["shortcut_set"], "custom");
    assert!(!crate::prefs::is_shortcut_on("view.present"));

    let taken = BTreeMap::from([("app.my_tasks".to_owned(), Some(vec!["Ctrl+K".to_owned()]))]);
    let refused = ask(PrefsSet { custom_shortcuts: Some(taken), ..Default::default() });
    assert!(!refused.ok);
    assert!(refused.error.unwrap_or_default().contains("already used by Search"));

    let restored = ask(PrefsSet { restores_default_shortcuts: Some(true), ..Default::default() });
    assert!(restored.ok);
    assert_eq!(restored.result["shortcut_set"], "after_effects");
    assert!(restored.result.get("custom_shortcuts").is_none(), "nothing custom is left");
}

/// One frame of the whole app's key handling in which `key` goes down with `modifiers` held.
fn press_in(app: &mut crate::app::FrankApp, ctx: &eframe::egui::Context, key: Key, modifiers: Modifiers) {
    let press = eframe::egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
    let events = vec![eframe::egui::Event::ModifiersChanged(modifiers), press];
    let input = eframe::egui::RawInput { events, ..Default::default() };
    let mut output = ctx.run_ui(input, |ui| crate::shortcuts::handle(app, ui.ctx()));
    output.textures_delta.clear(); // no renderer in tests
}

/// The user's keys reach Motion's own map (After Effects' keys) too: a rebound Motion shortcut fires there and its
/// After Effects key no longer does; back on the After Effects set, the old key works again.
#[test]
fn a_rebound_motion_shortcut_fires_in_motion_and_its_after_effects_key_no_longer_does() {
    let _turn = ShortcutsTurn::take();
    let dir = std::env::temp_dir().join(format!("fc-keyboard-test-{}-motion", std::process::id()));
    let mut app = crate::app::FrankApp::new(Some(dir));
    crate::motion::enter(&mut app);
    assert!(crate::motion::is_active(&app), "Motion is on");
    let ctx = eframe::egui::Context::default();
    let custom = BTreeMap::from([("motion.graph_editor".to_owned(), Some(vec!["Ctrl+Alt+G".to_owned()]))]);
    crate::prefs::apply_set(&PrefsSet { custom_shortcuts: Some(custom), ..Default::default() }).unwrap();

    press_in(&mut app, &ctx, Key::F3, Modifiers::SHIFT);
    assert!(!app.motion_ui.timeline.shows_graph, "Shift+F3 no longer opens the graph editor");
    press_in(&mut app, &ctx, Key::G, Modifiers::COMMAND.plus(Modifiers::ALT));
    assert!(app.motion_ui.timeline.shows_graph, "Ctrl+Alt+G opens it");

    let after_effects = PrefsSet { shortcut_set: Some(ShortcutSet::AfterEffects), ..Default::default() };
    crate::prefs::apply_set(&after_effects).unwrap();
    press_in(&mut app, &ctx, Key::G, Modifiers::COMMAND.plus(Modifiers::ALT));
    assert!(app.motion_ui.timeline.shows_graph, "the custom keys rest with the After Effects set");
    press_in(&mut app, &ctx, Key::F3, Modifiers::SHIFT);
    assert!(!app.motion_ui.timeline.shows_graph, "Shift+F3 toggles it again");
}

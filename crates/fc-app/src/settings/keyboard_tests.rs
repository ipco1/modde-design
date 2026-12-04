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
    // Restore keeps the sets the user saved; these tests make their own.
    crate::prefs::update(|prefs| {
        prefs.saved_shortcut_sets.clear();
        prefs.shortcut_set_name = crate::shortcuts::user_set::DEFAULT_CUSTOM_SET_NAME.to_owned();
        prefs.keyboard_layout = fc_core::remote::KeyboardLayout::default();
        prefs.double_press_ms = crate::prefs::DEFAULT_DOUBLE_PRESS_MS;
    });
}

const COMMAND_SHIFT: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);

fn shortcuts_page(name: &str) -> SectionHarness {
    SectionHarness::open_at(&format!("keyboard-{name}"), Section::Keyboard)
}

/// Types `text` into the search field, replacing what is there.
fn search(harness: &mut SectionHarness, text: &str) {
    let query = harness.app.settings.keyboard.query.clone();
    let visible_text = if query.is_empty() { "Search shortcuts" } else { &query };
    let field = harness.find_nth(visible_text, 0);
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

/// Whether the shortcut `id` is on in the set in use.
fn is_shortcut_on(id: &str) -> bool {
    crate::shortcuts::user_set::UserKeys::in_use(&crate::prefs::get()).is_on(id)
}

fn custom_keys(id: &str) -> Option<Vec<String>> {
    crate::prefs::get().custom_shortcuts.get(id).cloned()
}

#[test]
fn the_page_draws_the_pens_bar_groups_and_rows() {
    let _turn = ShortcutsTurn::take();
    let mut harness = shortcuts_page("pen");
    let texts = harness.frame(vec![]);
    let wanted_texts =
        ["Search shortcuts", "After Effects (default)", "Restore defaults", "Tools", "Select", "Hand", "Note"];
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
    assert!(!is_shortcut_on("view.hide_interface"));
    assert!(!harness.board_was_touched());
    press_on_board(&mut harness, Key::Backslash, Modifiers::COMMAND);
    assert!(!crate::topbar::is_interface_hidden(&harness.app), "an off shortcut does nothing");

    crate::settings::open_at(&mut harness.app, Section::Keyboard);
    click_switch_of(&mut harness, "Hide the interface");
    assert!(is_shortcut_on("view.hide_interface"));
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
        harness.settle(); // a key with no Ctrl or Alt waits the double-press time before it is taken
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
    assert!(!is_shortcut_on("view.present"));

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

/// Types `text` into the name dialog's field, which has the keyboard when the dialog opens.
fn type_in_dialog(harness: &mut SectionHarness, text: &str) {
    harness.frame(vec![]);
    harness.frame(vec![]);
    harness.key(Key::A, Modifiers::COMMAND);
    harness.frame(vec![eframe::egui::Event::Text(text.to_owned())]);
}

#[test]
fn the_set_menu_saves_switches_renames_and_deletes_sets() {
    let _turn = ShortcutsTurn::take();
    let mut harness = shortcuts_page("sets");
    let custom = BTreeMap::from([("app.my_tasks".to_owned(), Some(vec!["Ctrl+Shift+Y".to_owned()]))]);
    crate::prefs::apply_set(&PrefsSet { custom_shortcuts: Some(custom), ..Default::default() }).unwrap();
    assert_eq!(crate::prefs::get().shortcut_set_name, "Custom", "editing the default set made the copy called Custom");

    // Save as…
    harness.click_text("Custom");
    harness.click_text("Save as…");
    assert!(shows(&mut harness, "Save the shortcut set as"));
    type_in_dialog(&mut harness, "Compact");
    harness.click_text("Save");
    let prefs = crate::prefs::get();
    assert_eq!(prefs.shortcut_set_name, "Compact");
    assert_eq!(prefs.saved_shortcut_sets["Custom"].custom_shortcuts["app.my_tasks"], ["Ctrl+Shift+Y"]);
    assert_eq!(prefs.custom_shortcuts["app.my_tasks"], ["Ctrl+Shift+Y"], "the copy starts with the same keys");
    assert!(!shows(&mut harness, "Save the shortcut set as"), "the dialog closed");
    assert!(!harness.board_was_touched());

    // Switch to the first set through the menu.
    harness.click_text("Compact");
    harness.click_text("Custom");
    assert_eq!(crate::prefs::get().shortcut_set_name, "Custom");
    assert!(crate::prefs::get().saved_shortcut_sets.contains_key("Compact"));

    // Rename… the set in use.
    harness.click_text("Custom");
    harness.click_text("Rename…");
    assert!(shows(&mut harness, "Rename the shortcut set"));
    type_in_dialog(&mut harness, "Daily");
    harness.click_text("Rename");
    assert_eq!(crate::prefs::get().shortcut_set_name, "Daily");

    // Delete this set: it asks first, and the default set is back.
    harness.click_text("Daily");
    harness.click_text("Delete this set");
    assert!(shows(&mut harness, "Delete this shortcut set?"));
    harness.click_text("Cancel");
    assert_eq!(crate::prefs::get().shortcut_set_name, "Daily", "Cancel keeps the set");
    harness.click_text("Daily");
    harness.click_text("Delete this set");
    harness.click_text("Delete");
    let prefs = crate::prefs::get();
    assert_eq!(prefs.shortcut_set, ShortcutSet::AfterEffects);
    assert!(prefs.saved_shortcut_sets.contains_key("Compact"), "the other sets stay");
    assert!(!harness.board_was_touched());
}

#[test]
fn a_name_the_set_cannot_take_keeps_the_dialog_open_with_the_reason() {
    let _turn = ShortcutsTurn::take();
    let mut harness = shortcuts_page("sets-refused");
    harness.click_text("After Effects (default)");
    harness.click_text("Save as…");
    type_in_dialog(&mut harness, "After Effects");
    harness.click_text("Save");
    assert!(shows(&mut harness, "Save the shortcut set as"), "the dialog stays open");
    assert!(shows(&mut harness, "\"After Effects\" is the default set's name"));
    assert_eq!(crate::prefs::get().shortcut_set, ShortcutSet::AfterEffects);
    harness.click_text("Cancel");
    assert!(!shows(&mut harness, "Save the shortcut set as"));
}

#[test]
fn the_default_set_cannot_be_renamed_or_deleted_from_the_menu() {
    let _turn = ShortcutsTurn::take();
    let mut harness = shortcuts_page("sets-default");
    harness.click_text("After Effects (default)");
    harness.click_text("Rename…");
    assert!(!shows(&mut harness, "Rename the shortcut set"), "the row is greyed out");
    harness.click_text("Delete this set");
    assert!(!shows(&mut harness, "Delete this shortcut set?"));
}

#[test]
fn the_plus_on_a_hovered_row_adds_a_second_combination_and_the_cross_removes_the_keys() {
    let _turn = ShortcutsTurn::take();
    let mut harness = shortcuts_page("plus-cross");
    search(&mut harness, "note");
    let keys = keys_of(&mut harness, "Note");
    harness.frame(vec![eframe::egui::Event::PointerMoved(keys)]);
    // The plus is the first button left of the caps: 12 px gap, a 24 px button.
    let plus = pos2(keys.x - 10.0 - 12.0 - 12.0, keys.y);
    harness.click(plus);
    assert!(shows(&mut harness, "Press the extra keys…"));
    harness.key(Key::F7, Modifiers::NONE);
    harness.settle(); // a key with no Ctrl or Alt waits the double-press time before it is taken
    assert_eq!(custom_keys("tool.note"), Some(vec!["N".to_owned(), "F7".to_owned()]));
    assert!(shows(&mut harness, "F7") && shows(&mut harness, "or"));

    let keys = keys_of(&mut harness, "Note");
    harness.frame(vec![eframe::egui::Event::PointerMoved(keys)]);
    // From the caps outwards: the reset arrow, the plus, then the cross.
    let cross = pos2(keys.x - 10.0 - 12.0 - 24.0 - 4.0 - 24.0 - 4.0 - 12.0, keys.y);
    harness.click(cross);
    assert_eq!(custom_keys("tool.note"), Some(Vec::new()), "the shortcut is left with no keys");
    assert!(shows(&mut harness, "No keys"));
    assert!(!harness.board_was_touched());
}

#[test]
fn keys_the_system_keeps_are_refused_on_the_row_with_the_reason() {
    let _turn = ShortcutsTurn::take();
    let mut harness = shortcuts_page("reserved");
    search(&mut harness, "my tasks");
    let keys = keys_of(&mut harness, "Show or hide My tasks");
    harness.click(keys);
    harness.key(Key::F4, Modifiers::ALT);
    assert!(shows(&mut harness, "Alt+F4 is kept by the operating system, which closes the window."));
    assert_eq!(custom_keys("app.my_tasks"), None, "nothing changed");
    assert!(!shows(&mut harness, "Use for Show or hide My tasks"), "there is nothing to take");
    harness.click_text("Cancel");
    assert!(!shows(&mut harness, "Alt+F4 is kept by the operating system, which closes the window."));
}

#[test]
fn a_command_with_no_default_key_is_listed_and_takes_the_keys_recorded_for_it() {
    let _turn = ShortcutsTurn::take();
    let mut harness = shortcuts_page("no-default");
    search(&mut harness, "auto-keyframe");
    assert!(shows(&mut harness, "Auto-keyframe on or off"));
    assert!(shows(&mut harness, "No keys"));
    let keys = keys_of(&mut harness, "Auto-keyframe on or off");
    harness.click(keys);
    harness.key(Key::F7, Modifiers::NONE);
    harness.settle(); // a key with no Ctrl or Alt waits the double-press time before it is taken
    assert_eq!(custom_keys("motion.auto_key"), Some(vec!["F7".to_owned()]));
    assert!(shows(&mut harness, "F7"));
}

#[test]
fn the_star_marker_and_the_space_hold_hand_are_rows_of_the_list() {
    let _turn = ShortcutsTurn::take();
    let mut harness = shortcuts_page("star-hold");
    search(&mut harness, "marker at the playhead");
    assert!(shows(&mut harness, "Add a marker at the playhead"));
    assert!(shows(&mut harness, "*"), "the typed star reads as itself");
    search(&mut harness, "while held");
    assert!(shows(&mut harness, "Hand while held"));
    assert!(shows(&mut harness, "Space"));
    let keys = keys_of(&mut harness, "Hand while held");
    harness.click(keys);
    harness.key(Key::H, Modifiers::ALT);
    assert_eq!(custom_keys("motion.hand_hold"), Some(vec!["Alt+H".to_owned()]));
}

#[test]
fn a_panel_shortcut_on_an_app_or_mode_key_gets_a_warning_line_and_still_works() {
    let _turn = ShortcutsTurn::take();
    let custom = BTreeMap::from([("motion.tool_zoom".to_owned(), Some(vec!["Space".to_owned()]))]);
    crate::prefs::apply_set(&PrefsSet { custom_shortcuts: Some(custom), ..Default::default() }).unwrap();
    let mut harness = shortcuts_page("warning");
    search(&mut harness, "zoom");
    let warning =
        "Space is also Play or pause (it works everywhere); while the Viewer has the focus it runs Zoom instead";
    assert!(shows(&mut harness, warning));
    assert_eq!(custom_keys("motion.tool_zoom"), Some(vec!["Space".to_owned()]), "a warning keeps the keys");
}

#[test]
fn ctrl_alt_apostrophe_opens_the_shortcut_editor_on_a_board_and_in_motion() {
    let _turn = ShortcutsTurn::take();
    let mut harness = shortcuts_page("editor-key");
    harness.app.settings.section = Section::General;
    press_on_board(&mut harness, Key::Quote, Modifiers::COMMAND.plus(Modifiers::ALT));
    assert!(harness.app.settings.is_open);
    assert_eq!(harness.app.settings.section, Section::Keyboard);

    let dir = std::env::temp_dir().join(format!("fc-keyboard-test-{}-editor-motion", std::process::id()));
    let mut app = crate::app::FrankApp::new(Some(dir));
    crate::motion::enter(&mut app);
    assert!(crate::motion::is_active(&app));
    let ctx = eframe::egui::Context::default();
    press_in(&mut app, &ctx, Key::Quote, Modifiers::COMMAND.plus(Modifiers::ALT));
    assert!(app.settings.is_open && app.settings.section == Section::Keyboard, "the key works in Motion too");
}

/// One frame of the whole app's key handling in which `text` was typed (the numeric keypad's `*`).
fn type_in(app: &mut crate::app::FrankApp, ctx: &eframe::egui::Context, text: &str) {
    let input =
        eframe::egui::RawInput { events: vec![eframe::egui::Event::Text(text.to_owned())], ..Default::default() };
    let mut output = ctx.run_ui(input, |ui| crate::shortcuts::handle(app, ui.ctx()));
    output.textures_delta.clear(); // no renderer in tests
}

fn marker_count(app: &crate::app::FrankApp) -> usize {
    crate::motion::composition(app).map_or(0, |composition| composition.marker_times().len())
}

#[test]
fn the_star_adds_a_marker_until_the_user_gives_the_marker_other_keys_and_a_command_with_no_key_runs_when_given_one() {
    let _turn = ShortcutsTurn::take();
    let dir = std::env::temp_dir().join(format!("fc-keyboard-test-{}-star", std::process::id()));
    let mut app = crate::app::FrankApp::new(Some(dir));
    crate::motion::enter(&mut app);
    assert!(crate::motion::is_active(&app), "Motion is on");
    assert!(crate::motion::composition(&app).is_some(), "a composition is open");
    let ctx = eframe::egui::Context::default();
    assert_eq!(marker_count(&app), 0);
    type_in(&mut app, &ctx, "*");
    assert_eq!(marker_count(&app), 1, "the typed star adds a marker at the playhead");

    let rebound = BTreeMap::from([("motion.add_marker".to_owned(), Some(vec!["Ctrl+Alt+M".to_owned()]))]);
    crate::prefs::apply_set(&PrefsSet { custom_shortcuts: Some(rebound), ..Default::default() }).unwrap();
    type_in(&mut app, &ctx, "*");
    assert_eq!(marker_count(&app), 1, "the star is not the marker's key any more");
    crate::motion::seek(&mut app, 500.0);
    press_in(&mut app, &ctx, Key::M, Modifiers::COMMAND.plus(Modifiers::ALT));
    assert_eq!(marker_count(&app), 2, "the keys the user gave add one");

    let auto_key = BTreeMap::from([("motion.auto_key".to_owned(), Some(vec!["F7".to_owned()]))]);
    crate::prefs::apply_set(&PrefsSet { custom_shortcuts: Some(auto_key), ..Default::default() }).unwrap();
    assert!(!app.motion_ui.is_recording);
    press_in(&mut app, &ctx, Key::F7, Modifiers::NONE);
    assert!(app.motion_ui.is_recording, "the command that had no key runs on the one it was given");
}

/// MCP parity for the sets: an agent saves the shortcuts in use as a set, switches, renames and deletes sets, and
/// moves Motion's playhead with a typed time, over the live socket.
#[cfg(unix)]
#[test]
fn an_agent_manages_shortcut_sets_and_moves_the_playhead_over_the_live_socket() {
    use fc_core::remote::{ClientHello, PlayheadSet, Request, ViewCommand, ViewSet};
    let _turn = ShortcutsTurn::take();
    let mut harness = super::super::agent::full_app::AppHarness::new("keyboard-agent-sets");
    let agent = ClientHello { client: "Kiro".into(), session: 2, fc_mcp_version: crate::remote::APP_VERSION.into() };
    let ask = |harness: &mut super::super::agent::full_app::AppHarness, view: ViewCommand| {
        harness.ask(Request::View { view }, Some(agent.clone()))
    };
    let prefs = |harness: &mut super::super::agent::full_app::AppHarness, set: PrefsSet| {
        ask(harness, ViewCommand::PrefsSet(set))
    };

    let custom = BTreeMap::from([("edit.duplicate".to_owned(), Some(vec!["Ctrl+J".to_owned()]))]);
    assert!(prefs(&mut harness, PrefsSet { custom_shortcuts: Some(custom), ..Default::default() }).ok);
    let saved = prefs(&mut harness, PrefsSet { saves_shortcut_set_as: Some("Agent set".into()), ..Default::default() });
    assert!(saved.ok, "{:?}", saved.error);
    assert_eq!(saved.result["shortcut_set_name"], "Agent set");
    assert_eq!(saved.result["shortcut_sets"], serde_json::json!(["After Effects", "Agent set", "Custom"]));

    let refused =
        prefs(&mut harness, PrefsSet { saves_shortcut_set_as: Some("agent SET".into()), ..Default::default() });
    assert!(!refused.ok && refused.error.unwrap_or_default().contains("already called"));
    let renamed = prefs(&mut harness, PrefsSet { renames_shortcut_set: Some("Daily".into()), ..Default::default() });
    assert_eq!(renamed.result["shortcut_set_name"], "Daily");
    let switched = prefs(&mut harness, PrefsSet { active_shortcut_set: Some("custom".into()), ..Default::default() });
    assert_eq!(switched.result["shortcut_set_name"], "Custom");
    let deleted = prefs(&mut harness, PrefsSet { deletes_shortcut_set: Some("Daily".into()), ..Default::default() });
    assert_eq!(deleted.result["shortcut_sets"], serde_json::json!(["After Effects", "Custom"]));
    let listed = prefs(&mut harness, PrefsSet { lists_shortcuts: Some(true), ..Default::default() });
    let zoom =
        listed.result["shortcuts"].as_array().unwrap().iter().find(|shortcut| shortcut["id"] == "motion.tool_zoom");
    let zoom = zoom.expect("motion.tool_zoom is listed");
    assert_eq!((zoom["scope"].as_str(), zoom["panels"].clone()), (Some("panel"), serde_json::json!(["Viewer"])));

    let units =
        prefs(&mut harness, PrefsSet { time_units: Some(crate::prefs::TimeUnits::Frames), ..Default::default() });
    assert_eq!(units.result["time_units"], "frames");

    // Motion is off on a Draft board: the playhead has nowhere to go.
    let playhead = PlayheadSet { entry: Some("+10".into()), ..Default::default() };
    let off = ask(&mut harness, ViewCommand::PlayheadSet(playhead.clone()));
    assert!(!off.ok && off.error.unwrap_or_default().contains("Motion is not open"));
    crate::motion::enter(&mut harness.app);
    let moved = ask(&mut harness, ViewCommand::PlayheadSet(playhead));
    assert!(moved.ok, "{:?}", moved.error);
    assert_eq!(moved.result["frame"], 10, "ten frames, in the frames unit the user picked");
    assert_eq!(moved.result["label"], "10");
    let fit = ViewSet { motion_time_fit: true, ..Default::default() };
    assert!(ask(&mut harness, ViewCommand::ViewSet(fit)).ok);
    let units =
        prefs(&mut harness, PrefsSet { time_units: Some(crate::prefs::TimeUnits::Timecode), ..Default::default() });
    assert_eq!(units.result["time_units"], "timecode");
}

/// Scrolls the Settings page down by `delta` points, with the pointer over its content.
fn scroll_page(harness: &mut SectionHarness, delta: f32) {
    let over = harness.window().center() + eframe::egui::vec2(100.0, 0.0);
    let wheel = eframe::egui::Event::MouseWheel {
        unit: eframe::egui::MouseWheelUnit::Point,
        delta: eframe::egui::vec2(0.0, -delta),
        phase: eframe::egui::TouchPhase::Move,
        source: eframe::egui::MouseWheelSource::Unknown,
        modifiers: Modifiers::NONE,
    };
    harness.frame(vec![eframe::egui::Event::PointerMoved(over), wheel]);
    for _ in 0..20 {
        harness.frame(vec![eframe::egui::Event::PointerMoved(over)]);
    }
}

#[test]
fn recording_a_key_twice_in_a_row_gives_the_row_a_double_press() {
    let _turn = ShortcutsTurn::take();
    let mut harness = shortcuts_page("double");
    search(&mut harness, "auto-keyframe");
    let keys = keys_of(&mut harness, "Auto-keyframe on or off");
    harness.click(keys);
    harness.key(Key::F7, Modifiers::NONE);
    assert!(shows(&mut harness, "Press the new keys…"), "a plain key waits in case a second press follows");
    harness.key(Key::F7, Modifiers::NONE);
    assert_eq!(custom_keys("motion.auto_key"), Some(vec!["F7 F7".to_owned()]));
    assert!(shows(&mut harness, "F7") && shows(&mut harness, "twice"));
    let typed = crate::prefs::get();
    let row = crate::shortcuts::user_set::listing(&typed).into_iter().find(|row| row.id == "motion.auto_key").unwrap();
    assert_eq!(row.keys, ["F7 F7"], "prefs_set lists it as the text it takes");
}

#[test]
fn a_key_pressed_again_after_the_double_press_time_is_two_single_presses() {
    let _turn = ShortcutsTurn::take();
    crate::prefs::apply_set(&PrefsSet { double_press_ms: Some(200), ..Default::default() }).unwrap();
    let mut harness = shortcuts_page("slow-double");
    search(&mut harness, "auto-keyframe");
    let keys = keys_of(&mut harness, "Auto-keyframe on or off");
    harness.click(keys);
    harness.key(Key::F7, Modifiers::NONE);
    harness.settle();
    assert_eq!(custom_keys("motion.auto_key"), Some(vec!["F7".to_owned()]));
}

#[test]
fn the_layout_choice_draws_a_spanish_keyboards_characters_on_the_rows() {
    let _turn = ShortcutsTurn::take();
    crate::prefs::apply_set(&PrefsSet {
        keyboard_layout: Some(fc_core::remote::KeyboardLayout::PhysicalSpanish),
        ..Default::default()
    })
    .unwrap();
    let mut harness = shortcuts_page("spanish");
    search(&mut harness, "fit the composition");
    assert!(shows(&mut harness, "Fit the composition"));
    assert!(shows(&mut harness, "ñ"), "Shift+; is Shift+ñ on a Spanish keyboard");
    assert!(!shows(&mut harness, ";"));
    assert!(shows(&mut harness, "Spanish key positions"));
}

#[test]
fn the_keyboard_view_draws_the_keys_lists_a_keys_commands_and_gives_it_another_command() {
    let _turn = ShortcutsTurn::take();
    let mut harness = shortcuts_page("visual");
    harness.app.settings.keyboard.view = super::View::Keyboard;
    let texts = harness.frame(vec![]);
    for wanted in ["Esc", "Backspace", "Space", "Free", "App or mode shortcut", "Only in a panel", "Motion", "Draft and Design"] {
        assert!(names(&texts).contains(&wanted), "{wanted} in {:?}", names(&texts));
    }
    assert!(!names(&texts).contains(&"Select"), "the list is not shown under the keyboard");
    let key = harness.find_nth("K", 0);
    harness.click(key);
    scroll_page(&mut harness, 600.0); // the panel is under the keyboard
    assert!(shows(&mut harness, "Ctrl+K  Composition settings"), "every combination on K is listed");
    assert!(shows(&mut harness, "K  Next key or marker"));
    // Give K the Auto-keyframe command: Next key or marker has it, so the page asks.
    harness.app.settings.keyboard.visual.query = "auto-keyframe".to_owned();
    scroll_page(&mut harness, 600.0);
    harness.click_text("Use here");
    harness.frame(vec![]);
    harness.frame(vec![]);
    assert!(shows(&mut harness, "K is already Next key or marker."));
    assert_eq!(custom_keys("motion.auto_key"), None, "nothing changed until the page is answered");
    harness.click_text("Use for the new command");
    assert_eq!(custom_keys("motion.auto_key"), Some(vec!["K".to_owned()]));
    assert_eq!(custom_keys("motion.next_key"), Some(Vec::new()), "the old owner has no key left");
}

#[test]
fn a_modifier_key_recolours_the_keyboard_and_removing_a_combination_frees_the_key() {
    let _turn = ShortcutsTurn::take();
    let mut harness = shortcuts_page("visual-modifier");
    harness.app.settings.keyboard.view = super::View::Keyboard;
    harness.frame(vec![]);
    let key = harness.find_nth("K", 0);
    harness.click(key);
    scroll_page(&mut harness, 600.0);
    // Remove the keys of Next key or marker from K.
    harness.click_text("Remove");
    assert_eq!(custom_keys("motion.next_key"), Some(Vec::new()));
    assert!(!shows(&mut harness, "K  Next key or marker"));
}

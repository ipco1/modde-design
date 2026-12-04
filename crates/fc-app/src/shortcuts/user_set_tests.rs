use super::*;
use crate::motion::focus::MotionPanel;
use crate::shortcuts::Group;
use crate::shortcuts::catalog::Level;
use std::collections::{BTreeMap, BTreeSet};

fn keys(changes: &[(&str, Option<&[&str]>)]) -> PrefsSet {
    let custom = changes
        .iter()
        .map(|(id, chords)| (id.to_string(), chords.map(|chords| chords.iter().map(|text| text.to_string()).collect())))
        .collect();
    PrefsSet { custom_shortcuts: Some(custom), ..Default::default() }
}

fn switches(changes: &[(&str, bool)]) -> PrefsSet {
    let on = changes.iter().map(|(id, is_on)| (id.to_string(), *is_on)).collect();
    PrefsSet { shortcuts_on: Some(on), ..Default::default() }
}

fn changed(prefs: &Prefs, set: &PrefsSet) -> Prefs {
    check(prefs, set).expect("the change is valid");
    let mut prefs = prefs.clone();
    patch(&mut prefs, set);
    prefs
}

fn entry(id: &str) -> &'static Entry {
    catalog::entry(id).unwrap_or_else(|| panic!("no entry {id}"))
}

#[test]
fn every_shortcut_has_its_own_id_a_name_and_a_dotted_snake_case_id() {
    let mut seen = BTreeSet::new();
    for entry in catalog::entries() {
        assert!(seen.insert(entry.id), "{} is listed twice", entry.id);
        assert!(!entry.name.is_empty(), "{} has no name", entry.id);
        let (area, action) = entry.id.split_once('.').unwrap_or_else(|| panic!("{} has no area", entry.id));
        let is_snake = |part: &str| {
            let is_id_byte = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_';
            !part.is_empty() && part.bytes().all(is_id_byte)
        };
        assert!(is_snake(area) && is_snake(action), "{} is not snake case", entry.id);
        // After Effects gives some Motion commands no key; they are listed so the user can give them one.
        assert!(!entry.defaults.is_empty() || entry.id.starts_with("motion."), "{} has no default keys", entry.id);
    }
}

#[test]
fn the_list_is_in_group_order_starting_with_the_tools() {
    let groups: Vec<Group> = catalog::entries().iter().map(|entry| entry.group).collect();
    assert!(groups.windows(2).all(|pair| pair[0] <= pair[1]));
    assert_eq!(catalog::entries()[0].id, "tool.select");
    assert!(catalog::entries().iter().any(|entry| entry.group == Group::MotionPlayback));
}

#[test]
fn the_default_set_has_no_two_shortcuts_on_the_same_keys_in_one_map() {
    let defaults = UserKeys::default();
    for entry in catalog::entries() {
        for chord in &entry.defaults {
            if let Some(other) = defaults.taken_by(entry, *chord) {
                panic!("{} and {} both use {}", entry.id, other.id, chord::label(chord));
            }
        }
    }
}

#[test]
fn every_default_chord_reads_back_from_its_text() {
    for entry in catalog::entries() {
        for keys in &entry.defaults {
            let text = chord::label(keys);
            let read = chord::parse(&text).unwrap_or_else(|error| panic!("{}: {error}", entry.id));
            assert_eq!(chord::normalized_chord(read), chord::normalized_chord(*keys), "{} {text}", entry.id);
        }
    }
}

#[test]
fn an_old_prefs_file_with_disabled_shortcuts_still_loads_and_turns_them_off_by_id() {
    let dir = std::env::temp_dir().join(format!("fc-shortcuts-legacy-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("prefs.json");
    let old_file = r#"{"theme":"dark","shows_undo_redo":false,"disabled_shortcuts":["Ctrl+D","N","Shift+1","Gone+Q"]}"#;
    std::fs::write(&path, old_file).unwrap();
    let prefs = crate::prefs::load(&path);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(prefs.theme, crate::theme::ThemeMode::Dark);
    assert!(!prefs.shows_undo_redo);
    let off: Vec<&str> = prefs.shortcuts_off.iter().map(String::as_str).collect();
    // The old file named keys, so Motion's Ctrl+D and N were off too; they stay off.
    let expected =
        ["edit.duplicate", "motion.duplicate_layers", "motion.work_area_end_here", "tool.note", "view.fit_board"];
    assert_eq!(off, expected);
    assert_eq!(prefs.shortcut_set, ShortcutSet::Custom);
    assert!(prefs.disabled_shortcuts.is_empty());
    let saved = serde_json::to_string(&prefs).unwrap();
    assert!(!saved.contains("disabled_shortcuts"), "the old key is never written again");
    let keys = UserKeys::in_use(&prefs);
    assert!(!keys.is_on("edit.duplicate") && keys.is_on("edit.undo"));
}

#[test]
fn new_keys_pick_the_custom_set_and_keys_like_the_defaults_are_not_stored() {
    let prefs = changed(&Prefs::default(), &keys(&[("edit.duplicate", Some(&["ctrl + j"]))]));
    assert_eq!(prefs.shortcut_set, ShortcutSet::Custom);
    assert_eq!(prefs.custom_shortcuts["edit.duplicate"], ["Ctrl+J"]);
    let keys_now = UserKeys::in_use(&prefs);
    assert_eq!(keys_now.keys_of(entry("edit.duplicate")), [chord::parse("Ctrl+J").unwrap()]);
    let back = changed(&prefs, &keys(&[("edit.duplicate", Some(&["Ctrl+D"]))]));
    assert!(back.custom_shortcuts.is_empty());
}

#[test]
fn null_gives_a_shortcut_its_default_keys_back() {
    let prefs = changed(&Prefs::default(), &keys(&[("app.my_tasks", Some(&["Ctrl+Shift+Y"]))]));
    let prefs = changed(&prefs, &keys(&[("app.my_tasks", None)]));
    assert!(prefs.custom_shortcuts.is_empty());
    assert_eq!(changed_count(&prefs), 0);
}

#[test]
fn an_empty_list_leaves_a_shortcut_with_no_keys() {
    let prefs = changed(&Prefs::default(), &keys(&[("view.present", Some(&[]))]));
    assert!(UserKeys::in_use(&prefs).keys_of(entry("view.present")).is_empty());
}

#[test]
fn a_switch_turns_a_shortcut_off_and_on_by_id() {
    let prefs = changed(&Prefs::default(), &switches(&[("view.hide_interface", false)]));
    assert!(!UserKeys::in_use(&prefs).is_on("view.hide_interface"));
    assert_eq!(prefs.shortcut_set, ShortcutSet::Custom);
    let prefs = changed(&prefs, &switches(&[("view.hide_interface", true)]));
    assert!(prefs.shortcuts_off.is_empty());
}

#[test]
fn the_default_set_keeps_the_custom_one_but_uses_the_default_keys() {
    let prefs = changed(&Prefs::default(), &keys(&[("edit.duplicate", Some(&["Ctrl+J"]))]));
    let prefs = changed(&prefs, &switches(&[("view.present", false)]));
    let set = PrefsSet { shortcut_set: Some(ShortcutSet::AfterEffects), ..Default::default() };
    let prefs = changed(&prefs, &set);
    assert_eq!(changed_count(&prefs), 2, "the custom set is still saved");
    let in_use = UserKeys::in_use(&prefs);
    assert_eq!(in_use.keys_of(entry("edit.duplicate")), entry("edit.duplicate").defaults.as_slice());
    assert!(in_use.is_on("view.present"));
    let custom = PrefsSet { shortcut_set: Some(ShortcutSet::Custom), ..Default::default() };
    let prefs = changed(&prefs, &custom);
    assert!(!UserKeys::in_use(&prefs).is_on("view.present"));
}

#[test]
fn restore_defaults_clears_the_custom_set_before_the_rest_of_the_call() {
    let prefs = changed(&Prefs::default(), &keys(&[("edit.duplicate", Some(&["Ctrl+J"]))]));
    let prefs = changed(&prefs, &switches(&[("view.present", false)]));
    let restore = PrefsSet { restores_default_shortcuts: Some(true), ..Default::default() };
    let prefs = changed(&prefs, &restore);
    assert_eq!(prefs.shortcut_set, ShortcutSet::AfterEffects);
    assert_eq!(changed_count(&prefs), 0);
}

#[test]
fn keys_another_shortcut_uses_are_refused_with_its_name() {
    let error = check(&Prefs::default(), &keys(&[("app.my_tasks", Some(&["Ctrl+K"]))])).unwrap_err();
    assert!(error.contains("Ctrl+K is already used by Search (app.search)"), "{error}");
}

#[test]
fn keys_are_free_when_the_same_call_moves_or_turns_off_their_owner() {
    let swap = keys(&[("app.my_tasks", Some(&["Ctrl+K"])), ("app.search", Some(&["Ctrl+Shift+K"]))]);
    let error = check(&Prefs::default(), &swap).unwrap_err();
    assert!(error.starts_with("Ctrl+Shift+K is already used by Place an image (design.place_image)"), "{error}");
    let swap = keys(&[("app.my_tasks", Some(&["Ctrl+K"])), ("app.search", Some(&["Ctrl+Alt+Shift+K"]))]);
    assert_eq!(check(&Prefs::default(), &swap), Ok(()));
    let mut off_first = keys(&[("app.my_tasks", Some(&["Ctrl+K"]))]);
    off_first.shortcuts_on = Some(BTreeMap::from([("app.search".to_owned(), false)]));
    assert_eq!(check(&Prefs::default(), &off_first), Ok(()));
}

#[test]
fn motion_and_the_board_have_separate_maps() {
    // Ctrl+K is Search on boards and Composition settings in Motion: no conflict between them.
    let ctrl_k = chord::parse("Ctrl+K").unwrap();
    assert!(UserKeys::default().taken_by(entry("motion.composition_settings"), ctrl_k).is_none());
    let taken = UserKeys::default().taken_by(entry("app.my_tasks"), ctrl_k).map(|other| other.id);
    assert_eq!(taken, Some("app.search"));
    let save = catalog::entry("app.save").unwrap();
    assert!(save.maps.board && save.maps.motion);
}

#[test]
fn bad_changes_are_refused_and_change_nothing() {
    let long = "K".repeat(10_000);
    let cases = [
        keys(&[("no.such_shortcut", Some(&["Ctrl+J"]))]),
        keys(&[("edit.duplicate", Some(&["Ctrl+Nope"]))]),
        keys(&[("edit.duplicate", Some(&[long.as_str()]))]),
        keys(&[("edit.duplicate", Some(&["Ctrl+é"]))]),
        keys(&[("edit.duplicate", Some(&["Escape"]))]),
        keys(&[("edit.duplicate", Some(&["F13", "F14", "F15", "F16", "F17"]))]),
        keys(&[("edit.copy", Some(&["Ctrl+J"]))]),
        switches(&[("edit.paste", false)]),
        switches(&[("ünïcode", false)]),
    ];
    for set in cases {
        assert!(check(&Prefs::default(), &set).is_err(), "{set:?} was accepted");
    }
}

#[test]
fn the_listing_shows_every_shortcut_with_the_keys_in_use() {
    let prefs = changed(&Prefs::default(), &keys(&[("edit.duplicate", Some(&["Ctrl+J"]))]));
    let listing = listing(&prefs);
    assert_eq!(listing.len(), catalog::entries().len());
    let duplicate = listing.iter().find(|shortcut| shortcut.id == "edit.duplicate").unwrap();
    assert_eq!(duplicate.keys, ["Ctrl+J"]);
    assert!(!duplicate.has_default_keys && duplicate.is_on && duplicate.can_change);
    assert_eq!(duplicate.group, "Edit");
    let copy = listing.iter().find(|shortcut| shortcut.id == "edit.copy").unwrap();
    assert!(!copy.can_change);
}

const NO_DEFAULT_KEY: [&str; 12] = [
    "motion.auto_key",
    "motion.add_keys",
    "motion.style_fade_in",
    "motion.style_slide_in_below",
    "motion.style_slide_in_left",
    "motion.style_scale_in",
    "motion.style_fade_out",
    "motion.style_slide_out_down",
    "motion.stagger",
    "motion.repeat_mode",
    "motion.export_now",
    "motion.render_queue_start",
];

#[test]
fn commands_after_effects_gives_no_key_are_listed_and_can_be_given_one() {
    for id in NO_DEFAULT_KEY {
        let entry = entry(id);
        assert!(entry.defaults.is_empty(), "{id} has default keys");
        assert!(entry.can_change(), "{id} can't be changed");
        let given = changed(&Prefs::default(), &keys(&[(id, Some(&["Ctrl+Alt+Shift+9"]))]));
        assert_eq!(UserKeys::in_use(&given).keys_of(entry), [chord::parse("Ctrl+Alt+Shift+9").unwrap()], "{id}");
    }
    let listing = listing(&Prefs::default());
    let auto_key = listing.iter().find(|shortcut| shortcut.id == "motion.auto_key").unwrap();
    assert!(auto_key.keys.is_empty() && auto_key.can_change && auto_key.is_on);
}

#[test]
fn the_star_marker_is_a_shortcut_with_a_typed_default_and_can_take_other_keys() {
    let marker = entry("motion.add_marker");
    assert_eq!(marker.typed, Some("*"));
    assert_eq!(marker.defaults, [chord::parse("Shift+8").unwrap()], "the list shows the nearest key combination");
    let prefs = changed(&Prefs::default(), &keys(&[("motion.add_marker", Some(&["Ctrl+Alt+M"]))]));
    assert_eq!(UserKeys::in_use(&prefs).keys_of(marker), [chord::parse("Ctrl+Alt+M").unwrap()]);
    let off = changed(&Prefs::default(), &switches(&[("motion.add_marker", false)]));
    assert!(!UserKeys::in_use(&off).is_on("motion.add_marker"));
}

#[test]
fn the_space_hold_hand_is_a_held_shortcut_that_shares_space_with_play_without_a_conflict() {
    let hold = entry("motion.hand_hold");
    assert_eq!(hold.kind, EntryKind::Held);
    assert_eq!(hold.defaults, [chord::parse("Space").unwrap()]);
    let play = entry("motion.play_pause");
    assert!(!catalog::conflicts(hold, play) && !catalog::conflicts(play, hold));
    // Another held key can still be refused when two holds share it.
    let prefs = changed(&Prefs::default(), &keys(&[("motion.hand_hold", Some(&["Alt+H"]))]));
    assert_eq!(UserKeys::chords_in_use(&prefs, "motion.hand_hold"), [chord::parse("Alt+H").unwrap()]);
    let off = changed(&Prefs::default(), &switches(&[("motion.hand_hold", false)]));
    assert!(UserKeys::chords_in_use(&off, "motion.hand_hold").is_empty(), "turned off, nothing holds the hand");
}

#[test]
fn the_keys_in_use_for_one_id_follow_the_set_without_building_it_all() {
    let defaults = Prefs::default();
    assert_eq!(UserKeys::chords_in_use(&defaults, "motion.go_to_start").len(), 2);
    assert!(UserKeys::chords_in_use(&defaults, "no.such_id").is_empty());
    let prefs = changed(&defaults, &keys(&[("motion.go_to_start", Some(&["F10"]))]));
    assert_eq!(UserKeys::chords_in_use(&prefs, "motion.go_to_start"), [chord::parse("F10").unwrap()]);
    let default_set =
        changed(&prefs, &PrefsSet { shortcut_set: Some(ShortcutSet::AfterEffects), ..Default::default() });
    assert_eq!(UserKeys::chords_in_use(&default_set, "motion.go_to_start").len(), 2);
}

#[test]
fn keys_the_system_keeps_are_refused_with_the_reason() {
    for text in ["Alt+F4", "Alt+Tab", "Ctrl+Alt+Delete", "Alt+Space", "Ctrl+Alt+F3"] {
        let error = check(&Prefs::default(), &keys(&[("edit.duplicate", Some(&[text]))])).unwrap_err();
        assert!(error.contains("kept by the operating system"), "{text}: {error}");
    }
    assert!(check(&Prefs::default(), &keys(&[("edit.duplicate", Some(&["Escape"]))])).is_err());
    assert_eq!(check(&Prefs::default(), &keys(&[("edit.duplicate", Some(&["Ctrl+Alt+D"]))])), Ok(()));
}

#[test]
fn a_shortcut_can_have_several_keys_and_none() {
    let prefs = changed(&Prefs::default(), &keys(&[("edit.duplicate", Some(&["Ctrl+J", "Ctrl+Shift+J"]))]));
    assert_eq!(UserKeys::in_use(&prefs).keys_of(entry("edit.duplicate")).len(), 2);
    let none = changed(&prefs, &keys(&[("edit.duplicate", Some(&[]))]));
    assert!(UserKeys::in_use(&none).keys_of(entry("edit.duplicate")).is_empty());
}

#[test]
fn two_panels_may_use_the_same_keys_but_a_panel_may_not_take_an_app_or_mode_key() {
    // `Z` is Zoom in the viewer; the timeline's "Bring the playhead into view" may use it too.
    let z = chord::parse("Z").unwrap();
    let playhead = entry("motion.show_playhead");
    assert!(UserKeys::default().taken_by(playhead, z).is_none(), "another panel's key isn't a conflict");
    changed(&Prefs::default(), &keys(&[("motion.show_playhead", Some(&["Z"]))]));
    // Two shortcuts of the timeline can't.
    let error = check(&Prefs::default(), &keys(&[("motion.show_playhead", Some(&["="]))])).unwrap_err();
    assert!(error.contains("already used by Zoom the time in"), "{error}");
    // Two mode-level shortcuts can't either.
    let error = check(&Prefs::default(), &keys(&[("motion.go_to_end", Some(&["Space"]))])).unwrap_err();
    assert!(error.contains("already used by Play or pause"), "{error}");
}

#[test]
fn a_panel_shortcut_covering_an_app_or_mode_shortcut_is_a_warning_not_a_conflict() {
    // Space plays in Motion's own map; a viewer shortcut on Space wins while the viewer has the focus.
    let prefs = changed(&Prefs::default(), &keys(&[("motion.tool_zoom", Some(&["Space"]))]));
    let listed = warnings(&prefs);
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert!(listed[0].contains("Space is also Play or pause") && listed[0].contains("Zoom instead"), "{listed:?}");
    let keys_now = UserKeys::in_use(&prefs);
    let zoom = entry("motion.tool_zoom");
    assert_eq!(
        keys_now.shadowed_by(zoom, chord::parse("Space").unwrap()).map(|other| other.id),
        Some("motion.play_pause")
    );
    assert!(super::warnings(&Prefs::default()).is_empty(), "the default set covers nothing");
}

#[test]
fn undo_and_the_shortcut_editor_are_app_level_and_conflict_with_everything_in_the_mode() {
    assert_eq!(entry("edit.undo").level, Level::App);
    assert_eq!(entry("app.shortcut_editor").level, Level::App);
    let error = check(&Prefs::default(), &keys(&[("motion.play_pause", Some(&["Ctrl+Z"]))])).unwrap_err();
    assert!(error.contains("already used by Undo"), "{error}");
    let on_an_app_key = check(&Prefs::default(), &keys(&[("motion.tool_zoom", Some(&["Ctrl+Alt+'"]))]));
    assert_eq!(on_an_app_key, Ok(()), "a panel shortcut on an app key is only a warning");
}

#[test]
fn every_motion_shortcut_has_the_level_its_group_says() {
    assert_eq!(entry("motion.play_pause").level, Level::Mode);
    assert_eq!(entry("motion.new_composition").level, Level::Mode);
    assert_eq!(entry("motion.tool_hand").level.panels(), [MotionPanel::Viewer]);
    assert_eq!(entry("motion.viewer_fit").level.panels(), [MotionPanel::Viewer]);
    assert_eq!(entry("motion.time_zoom_in").level.panels(), [MotionPanel::Timeline]);
    assert_eq!(entry("motion.easy_ease").level.panels(), [MotionPanel::Timeline]);
    assert_eq!(entry("motion.reveal_position").level.panels(), [MotionPanel::Timeline, MotionPanel::Viewer]);
    assert_eq!(entry("tool.note").level, Level::Mode);
    let listed = listing(&Prefs::default());
    let zoom = listed.iter().find(|shortcut| shortcut.id == "motion.tool_zoom").unwrap();
    assert_eq!((zoom.scope, zoom.panels.as_slice()), ("panel", ["Viewer"].as_slice()));
    let undo = listed.iter().find(|shortcut| shortcut.id == "edit.undo").unwrap();
    assert_eq!(undo.scope, "app");
}

fn set_call(build: impl FnOnce(&mut PrefsSet)) -> PrefsSet {
    let mut set = PrefsSet::default();
    build(&mut set);
    set
}

#[test]
fn changing_the_default_set_makes_a_copy_called_custom_that_keeps_its_changes() {
    let prefs = changed(&Prefs::default(), &keys(&[("edit.duplicate", Some(&["Ctrl+J"]))]));
    assert_eq!(prefs.shortcut_set, ShortcutSet::Custom);
    assert_eq!(prefs.shortcut_set_name, "Custom");
    assert_eq!(active_set_name(&prefs), "Custom");
    assert_eq!(set_names(&prefs), ["After Effects", "Custom"]);
    let default_again =
        changed(&prefs, &set_call(|set| set.active_shortcut_set = Some("after effects (default)".into())));
    assert_eq!(active_set_name(&default_again), "After Effects");
    assert_eq!(changed_count(&default_again), 1, "the copy keeps its change");
}

#[test]
fn save_as_keeps_the_set_in_use_and_starts_a_copy_under_the_new_name() {
    let prefs = changed(&Prefs::default(), &keys(&[("edit.duplicate", Some(&["Ctrl+J"]))]));
    let saved = changed(&prefs, &set_call(|set| set.saves_shortcut_set_as = Some("  Compact  ".into())));
    assert_eq!(active_set_name(&saved), "Compact");
    assert_eq!(saved.custom_shortcuts["edit.duplicate"], ["Ctrl+J"], "the copy starts with the same keys");
    assert_eq!(saved.saved_shortcut_sets["Custom"].custom_shortcuts["edit.duplicate"], ["Ctrl+J"]);
    assert_eq!(set_names(&saved), ["After Effects", "Compact", "Custom"]);
    // A change now goes into the copy only.
    let edited = changed(&saved, &keys(&[("edit.duplicate", Some(&["Ctrl+Alt+J"]))]));
    assert_eq!(edited.custom_shortcuts["edit.duplicate"], ["Ctrl+Alt+J"]);
    assert_eq!(edited.saved_shortcut_sets["Custom"].custom_shortcuts["edit.duplicate"], ["Ctrl+J"]);
}

#[test]
fn save_as_from_the_default_set_starts_a_copy_with_no_changes() {
    let prefs = changed(&Prefs::default(), &set_call(|set| set.saves_shortcut_set_as = Some("Mine".into())));
    assert_eq!(active_set_name(&prefs), "Mine");
    assert_eq!(changed_count(&prefs), 0);
    assert_eq!(prefs.shortcut_set, ShortcutSet::Custom);
    assert_eq!(set_names(&prefs), ["After Effects", "Mine"], "an empty Custom set isn't kept");
}

#[test]
fn switching_to_a_saved_set_swaps_it_with_the_one_in_use_and_back() {
    let first = changed(&Prefs::default(), &keys(&[("edit.duplicate", Some(&["Ctrl+J"]))]));
    let both = changed(&first, &set_call(|set| set.saves_shortcut_set_as = Some("Second".into())));
    let both = changed(&both, &keys(&[("view.present", Some(&["F8"]))]));
    assert_eq!(active_set_name(&both), "Second");
    let to_first = changed(&both, &set_call(|set| set.active_shortcut_set = Some("custom".into())));
    assert_eq!(active_set_name(&to_first), "Custom");
    assert!(to_first.custom_shortcuts.contains_key("edit.duplicate"));
    assert!(!to_first.custom_shortcuts.contains_key("view.present"), "the other set's keys rest");
    let back = changed(&to_first, &set_call(|set| set.active_shortcut_set = Some("Second".into())));
    assert_eq!(back.custom_shortcuts["view.present"], ["F8"]);
    assert_eq!(set_names(&back), ["After Effects", "Second", "Custom"]);
}

#[test]
fn a_set_can_be_renamed_and_the_default_cannot() {
    let prefs = changed(&Prefs::default(), &keys(&[("edit.duplicate", Some(&["Ctrl+J"]))]));
    let renamed = changed(&prefs, &set_call(|set| set.renames_shortcut_set = Some("Mine".into())));
    assert_eq!(active_set_name(&renamed), "Mine");
    assert_eq!(renamed.custom_shortcuts.len(), 1);
    let default_set = changed(&renamed, &set_call(|set| set.active_shortcut_set = Some("After Effects".into())));
    let error = check(&default_set, &set_call(|set| set.renames_shortcut_set = Some("Mine too".into()))).unwrap_err();
    assert!(error.contains("default set can't be renamed"), "{error}");
}

#[test]
fn set_names_are_checked_and_never_repeat() {
    let prefs = changed(&Prefs::default(), &set_call(|set| set.saves_shortcut_set_as = Some("Mine".into())));
    let long = "x".repeat(MAX_SET_NAME_CHARS + 1);
    let bad = ["", "   ", "After Effects", "after effects (default)", "mine", " MINE ", "tab\tname", long.as_str()];
    for name in bad {
        let save = set_call(|set| set.saves_shortcut_set_as = Some(name.to_owned()));
        assert!(check(&prefs, &save).is_err(), "{name:?} was accepted for Save as");
        let rename = set_call(|set| set.renames_shortcut_set = Some(name.to_owned()));
        let is_own_name_in_other_case = name.trim().eq_ignore_ascii_case("mine");
        assert_eq!(check(&prefs, &rename).is_ok(), is_own_name_in_other_case, "{name:?} for Rename");
    }
    let unicode = set_call(|set| set.saves_shortcut_set_as = Some("Ñandú ✦".into()));
    assert_eq!(check(&prefs, &unicode), Ok(()));
    let exact = set_call(|set| set.saves_shortcut_set_as = Some("x".repeat(MAX_SET_NAME_CHARS)));
    assert_eq!(check(&prefs, &exact), Ok(()), "the longest name is accepted");
}

#[test]
fn a_set_in_the_same_call_as_its_keys_gets_them() {
    let both = PrefsSet {
        saves_shortcut_set_as: Some("Mine".into()),
        custom_shortcuts: Some(BTreeMap::from([("edit.duplicate".to_owned(), Some(vec!["Ctrl+J".to_owned()]))])),
        ..Default::default()
    };
    let prefs = changed(&Prefs::default(), &both);
    assert_eq!(active_set_name(&prefs), "Mine");
    assert_eq!(prefs.custom_shortcuts["edit.duplicate"], ["Ctrl+J"]);
}

#[test]
fn deleting_a_saved_set_removes_it_and_deleting_the_one_in_use_goes_back_to_the_default() {
    let prefs = changed(&Prefs::default(), &keys(&[("edit.duplicate", Some(&["Ctrl+J"]))]));
    let two = changed(&prefs, &set_call(|set| set.saves_shortcut_set_as = Some("Second".into())));
    let removed = changed(&two, &set_call(|set| set.deletes_shortcut_set = Some("custom".into())));
    assert_eq!(set_names(&removed), ["After Effects", "Second"]);
    let in_use = changed(&removed, &set_call(|set| set.deletes_shortcut_set = Some("Second".into())));
    assert_eq!(in_use.shortcut_set, ShortcutSet::AfterEffects);
    assert_eq!(changed_count(&in_use), 0);
    assert_eq!(set_names(&in_use), ["After Effects", "Custom"]);
    for name in ["After Effects", "no such set"] {
        assert!(check(&in_use, &set_call(|set| set.deletes_shortcut_set = Some(name.to_owned()))).is_err(), "{name}");
    }
    assert!(check(&in_use, &set_call(|set| set.active_shortcut_set = Some("no such set".into()))).is_err());
}

#[test]
fn deleting_the_set_in_use_never_takes_the_name_of_a_saved_one() {
    let prefs = changed(&Prefs::default(), &keys(&[("edit.duplicate", Some(&["Ctrl+J"]))]));
    let saved = changed(&prefs, &set_call(|set| set.saves_shortcut_set_as = Some("Second".into())));
    // "Custom" is a saved set now; deleting "Second" leaves an empty working set that mustn't be called "Custom".
    let after = changed(&saved, &set_call(|set| set.deletes_shortcut_set = Some("Second".into())));
    assert_eq!(after.shortcut_set_name, "Custom 2");
    assert_eq!(set_names(&after), ["After Effects", "Custom 2", "Custom"]);
}

#[test]
fn the_number_of_saved_sets_is_bounded() {
    let mut prefs = changed(&Prefs::default(), &keys(&[("edit.duplicate", Some(&["Ctrl+J"]))]));
    for number in 0..MAX_SAVED_SETS {
        let save = set_call(|set| set.saves_shortcut_set_as = Some(format!("Set {number}")));
        prefs = changed(&prefs, &save);
    }
    assert_eq!(prefs.saved_shortcut_sets.len(), MAX_SAVED_SETS);
    let one_more = set_call(|set| set.saves_shortcut_set_as = Some("One more".into()));
    let error = check(&prefs, &one_more).unwrap_err();
    assert!(error.contains("at most"), "{error}");
}

#[test]
fn saved_sets_survive_a_round_trip_through_the_preferences_file() {
    let prefs = changed(&Prefs::default(), &keys(&[("edit.duplicate", Some(&["Ctrl+J"]))]));
    let prefs = changed(&prefs, &set_call(|set| set.saves_shortcut_set_as = Some("Second".into())));
    let text = serde_json::to_string(&prefs).unwrap();
    let back: Prefs = serde_json::from_str(&text).unwrap();
    assert_eq!(back, prefs);
    assert_eq!(set_names(&back), ["After Effects", "Second", "Custom"]);
    // A file from before sets has none, and the custom set is called Custom.
    let old: Prefs =
        serde_json::from_str(r#"{"shortcut_set": "custom", "custom_shortcuts": {"edit.duplicate": ["Ctrl+J"]}}"#)
            .unwrap();
    assert_eq!(old.shortcut_set_name, "Custom");
    assert!(old.saved_shortcut_sets.is_empty());
}

#[test]
fn restore_defaults_keeps_the_saved_sets() {
    let prefs = changed(&Prefs::default(), &keys(&[("edit.duplicate", Some(&["Ctrl+J"]))]));
    let two = changed(&prefs, &set_call(|set| set.saves_shortcut_set_as = Some("Second".into())));
    let restored = changed(&two, &PrefsSet { restores_default_shortcuts: Some(true), ..Default::default() });
    assert_eq!(restored.shortcut_set, ShortcutSet::AfterEffects);
    assert_eq!(restored.saved_shortcut_sets.len(), 1, "a saved set is the user's own work");
}

#[test]
fn a_bad_set_operation_changes_nothing() {
    let prefs = changed(&Prefs::default(), &keys(&[("edit.duplicate", Some(&["Ctrl+J"]))]));
    let mut after = prefs.clone();
    let bad = set_call(|set| {
        set.saves_shortcut_set_as = Some("After Effects".into());
        set.custom_shortcuts = Some(BTreeMap::from([("view.present".to_owned(), Some(vec!["F8".to_owned()]))]));
    });
    assert!(check(&prefs, &bad).is_err());
    patch(&mut after, &bad);
    assert_eq!(after, prefs, "patch skips a call whose set operation can't be done");
}

#[test]
fn a_double_press_is_a_key_written_twice_and_lists_next_to_the_single_keys() {
    let prefs = changed(&Prefs::default(), &keys(&[("motion.auto_key", Some(&["U U", "F7"]))]));
    assert_eq!(prefs.custom_shortcuts["motion.auto_key"], ["U U", "F7"]);
    let in_use = UserKeys::in_use(&prefs);
    let auto_key = entry("motion.auto_key");
    assert_eq!(in_use.doubles_of("motion.auto_key").len(), 1);
    assert_eq!(in_use.keys_of(auto_key).len(), 1, "F7 is the one single key");
    let listed = listing(&prefs);
    let row = listed.iter().find(|row| row.id == "motion.auto_key").unwrap();
    assert_eq!(row.keys, ["F7", "U U"]);
    // Only the double press, no single key: the shortcut has no key of its own.
    let only_double = changed(&Prefs::default(), &keys(&[("motion.auto_key", Some(&["Shift+U Shift+U"]))]));
    assert!(UserKeys::in_use(&only_double).keys_of(auto_key).is_empty());
    assert_eq!(UserKeys::chords_in_use(&only_double, "motion.auto_key"), Vec::new());
    let presses = UserKeys::presses_in_use(&only_double, "motion.auto_key");
    assert!(presses[0].is_double);
}

#[test]
fn a_double_press_taken_by_another_shortcut_is_refused_and_a_tool_takes_none() {
    let taken = changed(&Prefs::default(), &keys(&[("motion.auto_key", Some(&["U U"]))]));
    let error = check(&taken, &keys(&[("motion.add_keys", Some(&["U U"]))])).unwrap_err();
    assert!(error.contains("Auto-keyframe"), "{error}");
    // The same key as a single press is another key: it is free.
    check(&taken, &keys(&[("motion.add_keys", Some(&["F8"]))])).expect("a single key is free");
    // A tool and a held key are read as they go down.
    let error = check(&Prefs::default(), &keys(&[("tool.note", Some(&["N N"]))])).unwrap_err();
    assert!(error.contains("double press"), "{error}");
    assert!(check(&Prefs::default(), &keys(&[("motion.auto_key", Some(&["U S"]))])).is_err(), "two different keys");
}

#[test]
fn the_double_press_time_is_a_checked_preference() {
    let ok = PrefsSet { double_press_ms: Some(600), ..Default::default() };
    crate::prefs::check(&ok).expect("600 ms is in range");
    for ms in [0, 100, 1001, 60_000] {
        let bad = PrefsSet { double_press_ms: Some(ms), ..Default::default() };
        let error = crate::prefs::check(&bad).unwrap_err();
        assert!(error.contains("double_press_ms"), "{ms}: {error}");
    }
    let mut prefs = Prefs::default();
    assert_eq!(prefs.double_press_ms, crate::prefs::DEFAULT_DOUBLE_PRESS_MS);
    crate::prefs::patch(&mut prefs, &ok);
    assert_eq!(prefs.double_press_ms, 600);
    // A preferences file from before the setting has the default.
    let old: Prefs = serde_json::from_str("{}").unwrap();
    assert_eq!(old.double_press_ms, 400);
}

#[test]
fn the_keyboard_layout_takes_the_spanish_and_latin_american_choices() {
    use fc_core::remote::KeyboardLayout;
    for layout in [KeyboardLayout::PhysicalSpanish, KeyboardLayout::PhysicalLatam] {
        let set = PrefsSet { keyboard_layout: Some(layout), ..Default::default() };
        let mut prefs = Prefs::default();
        crate::prefs::patch(&mut prefs, &set);
        assert_eq!(prefs.keyboard_layout, layout);
        let text = serde_json::to_string(&prefs).unwrap();
        let back: Prefs = serde_json::from_str(&text).unwrap();
        assert_eq!(back.keyboard_layout, layout, "it survives the file");
        assert!(layout.is_physical());
    }
    assert!(!KeyboardLayout::System.is_physical());
}

#[test]
fn the_commands_the_backend_has_are_all_in_the_list_and_the_new_keys_are_free_in_motions_map() {
    for id in [
        "motion.previous_layer_edge",
        "motion.next_layer_edge",
        "motion.search_layers",
        "motion.parent_column",
        "motion.layer_in_to_start",
        "motion.layer_out_to_end",
        "motion.playback_speed",
        "motion.sequence_layers",
        "motion.reverse_keys",
        "motion.duplicate_composition",
        "motion.style_rotate_in",
        "motion.style_bounce_in",
        "motion.style_blur_in",
    ] {
        assert!(catalog::entry(id).is_some(), "{id} is not in the shortcut editor");
    }
    // The ones with no key in After Effects have none here either.
    for id in ["motion.playback_speed", "motion.sequence_layers", "motion.reverse_keys", "motion.duplicate_composition"] {
        assert!(entry(id).defaults.is_empty(), "{id}");
    }
}

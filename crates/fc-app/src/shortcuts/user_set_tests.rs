use super::*;
use crate::shortcuts::Group;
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
        assert!(!entry.defaults.is_empty(), "{} has no default keys", entry.id);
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

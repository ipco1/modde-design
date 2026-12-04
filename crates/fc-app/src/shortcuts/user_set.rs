//! The user's shortcut sets (MO27.1, Settings › Keyboard shortcuts): which set is in use, the keys the user gave
//! shortcuts and the shortcuts turned off. They live in the preferences (`prefs.rs`: `shortcut_set`,
//! `custom_shortcuts`, `shortcuts_off`, `shortcut_set_name`, `saved_shortcut_sets`), so they follow the user into
//! every project, and `prefs_set` changes them the way the Settings rows do: both go through [`check`] and
//! [`patch`].
//!
//! The default set ("After Effects") can't be edited: while it is in use every shortcut is on with its default
//! keys. A change makes a named copy of it, the custom set, which keeps the user's changes on top of the defaults,
//! also while the default set is picked again. Save as keeps the set in use under its name and starts a copy;
//! switching to a saved set swaps it with the custom one, so the custom fields always hold the set last used.

use super::catalog::{self, Entry, EntryKind};
use super::chord;
use crate::prefs::Prefs;
use eframe::egui::KeyboardShortcut;
use fc_core::remote::{PrefsSet, ShortcutSet};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Key combinations one shortcut may have (After Effects gives some two; four leaves room).
pub const MAX_CHORDS_PER_SHORTCUT: usize = 4;
/// The default set's name, as `prefs_set` writes it. The select in Settings says [`DEFAULT_SET_LABEL`].
pub const DEFAULT_SET_NAME: &str = "After Effects";
/// What the set select shows for the default set.
pub const DEFAULT_SET_LABEL: &str = "After Effects (default)";
/// The custom set's name until the user renames it.
pub const DEFAULT_CUSTOM_SET_NAME: &str = "Custom";
/// Longest set name, in characters.
pub const MAX_SET_NAME_CHARS: usize = 40;
/// Saved sets besides the default and the custom one: a bound on what one preferences file grows to.
pub const MAX_SAVED_SETS: usize = 32;

/// A saved shortcut set: the changes it makes to the defaults.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedShortcutSet {
    /// The keys of the shortcuts it changes, by shortcut id.
    #[serde(default)]
    pub custom_shortcuts: BTreeMap<String, Vec<String>>,
    /// The shortcuts it turns off, by id.
    #[serde(default)]
    pub shortcuts_off: BTreeSet<String>,
}

/// The keys each shortcut has now. Built from the preferences once per frame in which a key went down, and by the
/// Settings page once per frame while it shows.
#[derive(Clone, Debug, Default)]
pub struct UserKeys {
    custom: HashMap<&'static str, Vec<KeyboardShortcut>>,
    /// The keys each shortcut answers when pressed twice in a row (`"U U"`, MO27.1.8), by id. The shortcut's
    /// single-press keys are in `custom`.
    doubles: HashMap<&'static str, Vec<KeyboardShortcut>>,
    off: HashSet<&'static str>,
}

impl UserKeys {
    /// The keys in use: the defaults while the default set is picked, the custom set otherwise.
    pub fn in_use(prefs: &Prefs) -> Self {
        match prefs.shortcut_set {
            ShortcutSet::AfterEffects => UserKeys::default(),
            ShortcutSet::Custom => UserKeys::saved(prefs),
        }
    }

    /// The custom set as saved, whichever set is in use: what a change made now builds on.
    pub fn saved(prefs: &Prefs) -> Self {
        let mut keys = UserKeys::default();
        for (id, chords) in &prefs.custom_shortcuts {
            // An id or a chord that no longer reads (a file from another version) is skipped: that shortcut keeps
            // its default keys.
            let Some(entry) = catalog::entry(id) else { continue };
            let presses: Vec<chord::Press> = chords.iter().filter_map(|text| chord::parse_press(text).ok()).collect();
            let normalized = |press: &chord::Press| chord::normalized_chord(press.chord);
            let doubles: Vec<KeyboardShortcut> = presses.iter().filter(|p| p.is_double).map(normalized).collect();
            keys.custom.insert(entry.id, presses.iter().filter(|p| !p.is_double).map(normalized).collect());
            if !doubles.is_empty() {
                keys.doubles.insert(entry.id, doubles);
            }
        }
        for id in &prefs.shortcuts_off {
            if let Some(entry) = catalog::entry(id) {
                keys.off.insert(entry.id);
            }
        }
        keys
    }

    /// The keys the shortcut `id` has in the set in use, without building the whole set: for the code that asks about
    /// one shortcut every frame (a held key, a menu's label). Empty for an unknown id and for a shortcut turned off.
    pub fn chords_in_use(prefs: &Prefs, id: &str) -> Vec<KeyboardShortcut> {
        let Some(entry) = catalog::entry(id) else { return Vec::new() };
        if prefs.shortcut_set == ShortcutSet::AfterEffects {
            return entry.defaults.clone();
        }
        if prefs.shortcuts_off.contains(id) {
            return Vec::new();
        }
        match prefs.custom_shortcuts.get(id) {
            Some(texts) => Self::presses_of_texts(texts).filter(|press| !press.is_double).map(normalized_press).collect(),
            None => entry.defaults.clone(),
        }
    }

    /// The presses (single or double) the shortcut `id` has in the set in use: what a menu's hint shows first.
    pub fn presses_in_use(prefs: &Prefs, id: &str) -> Vec<chord::Press> {
        let Some(entry) = catalog::entry(id) else { return Vec::new() };
        let single = |chord: &KeyboardShortcut| chord::Press { chord: *chord, is_double: false };
        let defaults = || entry.defaults.iter().map(single).collect();
        if prefs.shortcut_set == ShortcutSet::AfterEffects {
            return defaults();
        }
        if prefs.shortcuts_off.contains(id) {
            return Vec::new();
        }
        match prefs.custom_shortcuts.get(id) {
            Some(texts) => Self::presses_of_texts(texts).collect(),
            None => defaults(),
        }
    }

    fn presses_of_texts(texts: &[String]) -> impl Iterator<Item = chord::Press> + '_ {
        texts.iter().filter_map(|text| chord::parse_press(text).ok())
    }

    /// Whether the shortcut `id` has its default keys in the set in use.
    pub fn has_default_keys(prefs: &Prefs, id: &str) -> bool {
        prefs.shortcut_set == ShortcutSet::AfterEffects || !prefs.custom_shortcuts.contains_key(id)
    }

    pub fn is_on(&self, id: &str) -> bool {
        !self.off.contains(id)
    }

    /// The keys the user gave `id`, if they changed them.
    pub fn custom(&self, id: &str) -> Option<&[KeyboardShortcut]> {
        self.custom.get(id).map(Vec::as_slice)
    }

    /// The keys `entry` has: the user's, or its defaults.
    pub fn keys_of<'a>(&'a self, entry: &'a Entry) -> &'a [KeyboardShortcut] {
        self.custom(entry.id).unwrap_or(&entry.defaults)
    }

    /// The keys `entry` answers when pressed twice in a row: the user's, none by default.
    pub fn doubles_of(&self, id: &str) -> &[KeyboardShortcut] {
        self.doubles.get(id).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Every way `entry` fires: its single keys, then its double presses.
    pub fn presses_of(&self, entry: &Entry) -> Vec<chord::Press> {
        let singles = self.keys_of(entry).iter().map(|chord| chord::Press { chord: *chord, is_double: false });
        let doubles = self.doubles_of(entry.id).iter().map(|chord| chord::Press { chord: *chord, is_double: true });
        singles.chain(doubles).collect()
    }

    /// The other shortcut that is on and already answers `chord` pressed twice where `entry` works, if any.
    pub fn taken_double_by(&self, entry: &Entry, chord: KeyboardShortcut) -> Option<&'static Entry> {
        let chord = chord::normalized_chord(chord);
        catalog::entries().iter().find(|other| {
            catalog::conflicts(entry, other)
                && self.is_on(other.id)
                && self.doubles_of(other.id).iter().any(|keys| chord::normalized_chord(*keys) == chord)
        })
    }

    /// The other shortcut that is on and already answers `chord` where `entry` works, if any (MO27.1.4): one in the
    /// same map whose level doesn't keep it apart (two panels' shortcuts only conflict in a panel they share).
    pub fn taken_by(&self, entry: &Entry, chord: KeyboardShortcut) -> Option<&'static Entry> {
        let chord = chord::normalized_chord(chord);
        catalog::entries().iter().find(|other| {
            catalog::conflicts(entry, other)
                && self.is_on(other.id)
                && self.keys_of(other).iter().any(|keys| chord::normalized_chord(*keys) == chord)
        })
    }

    /// The app or mode shortcut that is on and answers `chord` where `entry`, a panel's shortcut, takes it over
    /// while its panel has the focus: a warning, not a conflict (MO27.1.4).
    pub fn shadowed_by(&self, entry: &Entry, chord: KeyboardShortcut) -> Option<&'static Entry> {
        let chord = chord::normalized_chord(chord);
        catalog::entries().iter().find(|other| {
            catalog::shadows(entry, other)
                && self.is_on(other.id)
                && self.keys_of(other).iter().any(|keys| chord::normalized_chord(*keys) == chord)
        })
    }
}

fn normalized_press(press: chord::Press) -> KeyboardShortcut {
    chord::normalized_chord(press.chord)
}

/// One shortcut in `prefs_set`'s answer when it asks for `lists_shortcuts`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ShortcutListing {
    pub id: &'static str,
    pub name: &'static str,
    pub group: &'static str,
    /// The keys in use, as `custom_shortcuts` takes them ("Ctrl+D").
    pub keys: Vec<String>,
    pub is_on: bool,
    pub has_default_keys: bool,
    /// Copy, Cut and Paste can't be changed.
    pub can_change: bool,
    /// `app` (everywhere), `mode` (in one mode's map) or `panel` (only while a Motion panel has the focus).
    pub scope: &'static str,
    /// The Motion panels a `panel` shortcut works in.
    pub panels: Vec<&'static str>,
}

/// Every shortcut with the keys in use.
pub fn listing(prefs: &Prefs) -> Vec<ShortcutListing> {
    let keys = UserKeys::in_use(prefs);
    catalog::entries()
        .iter()
        .map(|entry| ShortcutListing {
            id: entry.id,
            name: entry.name,
            group: entry.group.label(),
            keys: keys.presses_of(entry).iter().map(chord::press_label).collect(),
            is_on: keys.is_on(entry.id),
            has_default_keys: keys.custom(entry.id).is_none(),
            can_change: entry.can_change(),
            scope: entry.level.name(),
            panels: entry.level.panels().iter().map(|panel| panel.label()).collect(),
        })
        .collect()
}

/// The names of every set, the default one first, then the custom one, then the saved ones by name.
pub fn set_names(prefs: &Prefs) -> Vec<String> {
    let mut names = vec![DEFAULT_SET_NAME.to_owned(), prefs.shortcut_set_name.clone()];
    names.extend(prefs.saved_shortcut_sets.keys().cloned());
    names
}

/// The name of the set in use.
pub fn active_set_name(prefs: &Prefs) -> &str {
    match prefs.shortcut_set {
        ShortcutSet::AfterEffects => DEFAULT_SET_NAME,
        ShortcutSet::Custom => &prefs.shortcut_set_name,
    }
}

/// What the set select shows for `name`.
pub fn set_label(name: &str) -> &str {
    if name == DEFAULT_SET_NAME { DEFAULT_SET_LABEL } else { name }
}

/// Every shortcut of the custom set whose keys cover another one's in a panel, as sentences for `prefs_set`'s answer
/// (a warning: the keys still work, the panel's wins while it has the focus).
pub fn warnings(prefs: &Prefs) -> Vec<String> {
    let keys = UserKeys::in_use(prefs);
    let mut warnings = Vec::new();
    for entry in catalog::entries() {
        if keys.custom(entry.id).is_none() || !keys.is_on(entry.id) {
            continue;
        }
        for chord in keys.keys_of(entry) {
            if let Some(other) = keys.shadowed_by(entry, *chord) {
                warnings.push(shadow_message(entry, other, chord));
            }
        }
    }
    warnings
}

/// "Ctrl+D also is Duplicate; while the Timeline has the focus, Ctrl+D runs Delete keys."
pub fn shadow_message(entry: &Entry, other: &Entry, chord: &KeyboardShortcut) -> String {
    let panels: Vec<&str> = entry.level.panels().iter().map(|panel| panel.label()).collect();
    format!(
        "{keys} is also {other} (it works everywhere); while the {panels} has the focus it runs {this} instead",
        keys = chord::label(chord),
        other = other.name,
        panels = panels.join(" or the "),
        this = entry.name,
    )
}

/// How many shortcuts the custom set changes (other keys, or turned off): what Restore defaults undoes.
pub fn changed_count(prefs: &Prefs) -> usize {
    let custom = prefs.custom_shortcuts.keys();
    let off = prefs.shortcuts_off.iter().filter(|id| !prefs.custom_shortcuts.contains_key(*id));
    custom.count() + off.count()
}

/// Whether `set` carries any shortcut field.
fn touches_shortcuts(set: &PrefsSet) -> bool {
    set.shortcut_set.is_some()
        || set.custom_shortcuts.is_some()
        || set.shortcuts_on.is_some()
        || set.restores_default_shortcuts.is_some()
        || set.active_shortcut_set.is_some()
        || set.saves_shortcut_set_as.is_some()
        || set.renames_shortcut_set.is_some()
        || set.deletes_shortcut_set.is_some()
}

/// Refuses an unknown id, a chord that doesn't read, a shortcut that can't change, keys the system keeps, a set
/// name that is bad or taken, and keys another shortcut that is on already uses (unless the same call frees them).
pub fn check(prefs: &Prefs, set: &PrefsSet) -> Result<(), String> {
    if !touches_shortcuts(set) {
        return Ok(());
    }
    let named_ids = set.custom_shortcuts.iter().flat_map(|custom| custom.keys());
    let named_ids = named_ids.chain(set.shortcuts_on.iter().flat_map(|on| on.keys()));
    for id in named_ids {
        let Some(entry) = catalog::entry(id) else {
            return Err(format!("no shortcut has the id \"{id}\"; prefs_set with lists_shortcuts lists them"));
        };
        if !entry.can_change() {
            return Err(format!("{} ({id}) can't be changed", entry.name));
        }
    }
    for (id, chords) in set.custom_shortcuts.iter().flatten() {
        let Some(chords) = chords else { continue };
        if chords.len() > MAX_CHORDS_PER_SHORTCUT {
            return Err(format!("a shortcut has at most {MAX_CHORDS_PER_SHORTCUT} key combinations"));
        }
        for text in chords {
            let press = chord::parse_press(text)?;
            check_chord(&press.chord)?;
            // A held key and a tool's key are read as they go down, so a second quick press can't mean anything.
            let kind = catalog::entry(id).map(|entry| entry.kind);
            if press.is_double && matches!(kind, Some(EntryKind::Held | EntryKind::Tool(_))) {
                return Err(format!("\"{text}\" is a double press, which {id} doesn't answer; give it a single key"));
            }
        }
    }
    let mut changed = prefs.clone();
    run_set_operations(&mut changed, set)?;
    patch_keys(&mut changed, set);
    if changed.shortcut_set == ShortcutSet::AfterEffects {
        return Ok(());
    }
    let keys = UserKeys::saved(&changed);
    let touched_ids = set.custom_shortcuts.iter().flat_map(|custom| custom.keys());
    let turned_on = set.shortcuts_on.iter().flatten().filter(|(_, is_on)| **is_on).map(|(id, _)| id);
    for id in touched_ids.chain(turned_on) {
        let Some(entry) = catalog::entry(id) else { continue };
        if !keys.is_on(entry.id) {
            continue;
        }
        for chord in keys.doubles_of(entry.id) {
            if let Some(other) = keys.taken_double_by(entry, *chord) {
                let (keys, name, other_id) = (chord::label(chord), other.name, other.id);
                return Err(format!(
                    "{keys} {keys} is already used by {name} ({other_id}); give it other keys or turn it off in the same call"
                ));
            }
        }
        for chord in keys.keys_of(entry) {
            if let Some(other) = keys.taken_by(entry, *chord) {
                let keys = chord::label(chord);
                let (name, other_id) = (other.name, other.id);
                return Err(format!(
                    "{keys} is already used by {name} ({other_id}); give it other keys or turn it off in the same call"
                ));
            }
        }
    }
    Ok(())
}

/// Refuses Esc (it cancels) and the keys the operating system keeps (MO27.1.7), with the reason.
pub fn check_chord(chord: &KeyboardShortcut) -> Result<(), String> {
    if chord.logical_key == eframe::egui::Key::Escape {
        return Err("Esc is kept for cancelling and can't be a shortcut's key".to_owned());
    }
    match chord::reserved_reason(chord) {
        Some(reason) => Err(format!("{} is kept by the operating system, which {reason}", chord::label(chord))),
        None => Ok(()),
    }
}

/// Writes `set`'s shortcut fields into `prefs`: Restore defaults first, then the set operations (switch, save as,
/// rename, delete), then the keys and the switches, then the set. A change of keys or of a switch picks the custom
/// set, unless `shortcut_set` says otherwise.
pub fn patch(prefs: &mut Prefs, set: &PrefsSet) {
    // `check` refused what can't be done before anything was written, so an error here means a caller that skipped it.
    if run_set_operations(prefs, set).is_err() {
        return;
    }
    patch_keys(prefs, set);
}

/// Restore defaults, then the set operations of one call, in the order a person would do them: switch to a set, save
/// a copy, rename, delete.
fn run_set_operations(prefs: &mut Prefs, set: &PrefsSet) -> Result<(), String> {
    if set.restores_default_shortcuts == Some(true) {
        prefs.custom_shortcuts.clear();
        prefs.shortcuts_off.clear();
        prefs.shortcut_set = ShortcutSet::AfterEffects;
    }
    if let Some(name) = &set.active_shortcut_set {
        switch_to(prefs, name)?;
    }
    if let Some(name) = &set.saves_shortcut_set_as {
        save_as(prefs, name)?;
    }
    if let Some(name) = &set.renames_shortcut_set {
        rename(prefs, name)?;
    }
    if let Some(name) = &set.deletes_shortcut_set {
        delete(prefs, name)?;
    }
    Ok(())
}

fn patch_keys(prefs: &mut Prefs, set: &PrefsSet) {
    let mut is_changed = false;
    for (id, chords) in set.custom_shortcuts.iter().flatten() {
        let Some(entry) = catalog::entry(id) else { continue };
        is_changed = true;
        let Some(chords) = chords else {
            prefs.custom_shortcuts.remove(entry.id);
            continue;
        };
        let presses: Vec<chord::Press> = chords
            .iter()
            .filter_map(|text| chord::parse_press(text).ok())
            .map(|press| chord::Press { chord: chord::normalized_chord(press.chord), ..press })
            .collect();
        let singles: Vec<KeyboardShortcut> = presses.iter().filter(|p| !p.is_double).map(|p| p.chord).collect();
        let defaults: Vec<KeyboardShortcut> = entry.defaults.iter().copied().map(chord::normalized_chord).collect();
        if presses.iter().all(|press| !press.is_double) && singles == defaults {
            prefs.custom_shortcuts.remove(entry.id);
        } else {
            prefs.custom_shortcuts.insert(entry.id.to_owned(), presses.iter().map(chord::press_label).collect());
        }
    }
    for (id, is_on) in set.shortcuts_on.iter().flatten() {
        let Some(entry) = catalog::entry(id) else { continue };
        is_changed = true;
        if *is_on {
            prefs.shortcuts_off.remove(entry.id);
        } else {
            prefs.shortcuts_off.insert(entry.id.to_owned());
        }
    }
    if is_changed {
        prefs.shortcut_set = ShortcutSet::Custom;
    }
    if let Some(shortcut_set) = set.shortcut_set {
        prefs.shortcut_set = shortcut_set;
    }
}

/// Whether two set names are the same one: sets are told apart without regard to case, so "mine" and "Mine" can't
/// both exist.
fn is_same_name(first: &str, second: &str) -> bool {
    first.trim().to_lowercase() == second.trim().to_lowercase()
}

fn is_default_name(name: &str) -> bool {
    is_same_name(name, DEFAULT_SET_NAME) || is_same_name(name, DEFAULT_SET_LABEL)
}

/// The set's data as the custom fields hold it.
fn working_set(prefs: &Prefs) -> SavedShortcutSet {
    SavedShortcutSet { custom_shortcuts: prefs.custom_shortcuts.clone(), shortcuts_off: prefs.shortcuts_off.clone() }
}

/// Whether the set has no changes to the defaults.
fn is_empty(set: &SavedShortcutSet) -> bool {
    set.custom_shortcuts.is_empty() && set.shortcuts_off.is_empty()
}

/// The saved set called `name`, as it is stored.
fn saved_key(prefs: &Prefs, name: &str) -> Option<String> {
    prefs.saved_shortcut_sets.keys().find(|saved| is_same_name(saved, name)).cloned()
}

/// Makes `name` the set in use: the default one, the custom one, or a saved one (it swaps places with the custom
/// one, which keeps its changes under its name).
fn switch_to(prefs: &mut Prefs, name: &str) -> Result<(), String> {
    if is_default_name(name) {
        prefs.shortcut_set = ShortcutSet::AfterEffects;
        return Ok(());
    }
    if is_same_name(name, &prefs.shortcut_set_name) {
        prefs.shortcut_set = ShortcutSet::Custom;
        return Ok(());
    }
    let Some(key) = saved_key(prefs, name) else {
        let names = set_names(prefs).join(", ");
        return Err(format!("no shortcut set is called \"{}\"; the sets are {names}", name.trim()));
    };
    let Some(saved) = prefs.saved_shortcut_sets.remove(&key) else { return Ok(()) };
    let kept = working_set(prefs);
    if !is_empty(&kept) {
        prefs.saved_shortcut_sets.insert(prefs.shortcut_set_name.clone(), kept);
    }
    prefs.custom_shortcuts = saved.custom_shortcuts;
    prefs.shortcuts_off = saved.shortcuts_off;
    prefs.shortcut_set_name = key;
    prefs.shortcut_set = ShortcutSet::Custom;
    Ok(())
}

/// A name a set may take: not empty, not too long, not a control character, not the default's, and not another
/// set's (`own` is the one being renamed, which may keep its own name in another case).
fn check_set_name(prefs: &Prefs, name: &str, own: Option<&str>) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("a shortcut set needs a name".to_owned());
    }
    if name.chars().count() > MAX_SET_NAME_CHARS {
        return Err(format!("a shortcut set's name is at most {MAX_SET_NAME_CHARS} characters"));
    }
    if name.chars().any(char::is_control) {
        return Err("a shortcut set's name can't hold control characters".to_owned());
    }
    if is_default_name(name) {
        return Err(format!("\"{DEFAULT_SET_NAME}\" is the default set's name"));
    }
    let is_taken = |other: &str| is_same_name(other, name) && own.is_none_or(|own| !is_same_name(own, other));
    let is_name_used =
        is_taken(&prefs.shortcut_set_name) || prefs.saved_shortcut_sets.keys().any(|saved| is_taken(saved));
    if is_name_used {
        return Err(format!("a shortcut set is already called \"{name}\""));
    }
    Ok(name.to_owned())
}

/// Save as: the set in use stays under its name and a copy of it, called `name`, becomes the set in use.
fn save_as(prefs: &mut Prefs, name: &str) -> Result<(), String> {
    let name = check_set_name(prefs, name, None)?;
    if prefs.saved_shortcut_sets.len() >= MAX_SAVED_SETS {
        return Err(format!("at most {MAX_SAVED_SETS} shortcut sets are kept; delete one first"));
    }
    let kept = working_set(prefs);
    if !is_empty(&kept) {
        prefs.saved_shortcut_sets.insert(prefs.shortcut_set_name.clone(), kept);
    }
    // A copy of the default set is empty: it changes nothing yet.
    if prefs.shortcut_set == ShortcutSet::AfterEffects {
        prefs.custom_shortcuts.clear();
        prefs.shortcuts_off.clear();
    }
    prefs.shortcut_set_name = name;
    prefs.shortcut_set = ShortcutSet::Custom;
    Ok(())
}

/// Gives the set in use another name. The default set can't be renamed.
fn rename(prefs: &mut Prefs, name: &str) -> Result<(), String> {
    if prefs.shortcut_set == ShortcutSet::AfterEffects {
        return Err("the default set can't be renamed; pick a set of your own first, or use Save as".to_owned());
    }
    let own = prefs.shortcut_set_name.clone();
    prefs.shortcut_set_name = check_set_name(prefs, name, Some(&own))?;
    Ok(())
}

/// Deletes the set called `name`. Deleting the set in use goes back to the default set. The default set stays.
fn delete(prefs: &mut Prefs, name: &str) -> Result<(), String> {
    if is_default_name(name) {
        return Err("the default set can't be deleted".to_owned());
    }
    if is_same_name(name, &prefs.shortcut_set_name) {
        prefs.custom_shortcuts.clear();
        prefs.shortcuts_off.clear();
        prefs.shortcut_set = ShortcutSet::AfterEffects;
        // The empty custom set that is left goes by "Custom", or by the first "Custom 2", "Custom 3"… no saved set has.
        let numbered = (2..).map(|number| format!("{DEFAULT_CUSTOM_SET_NAME} {number}"));
        let candidates = std::iter::once(DEFAULT_CUSTOM_SET_NAME.to_owned()).chain(numbered);
        let free = candidates.into_iter().find(|candidate| saved_key(prefs, candidate).is_none());
        prefs.shortcut_set_name = free.unwrap_or_else(|| DEFAULT_CUSTOM_SET_NAME.to_owned());
        return Ok(());
    }
    match saved_key(prefs, name) {
        Some(key) => {
            prefs.saved_shortcut_sets.remove(&key);
            Ok(())
        }
        None => Err(format!("no shortcut set is called \"{}\"", name.trim())),
    }
}

/// Moves the first file format's `disabled_shortcuts` (shortcuts turned off, named by their keys) to
/// `shortcuts_off` (by id), in the custom set. A label no shortcut has any more is dropped.
pub fn migrate_legacy(prefs: &mut Prefs) {
    if prefs.disabled_shortcuts.is_empty() {
        return;
    }
    let disabled = std::mem::take(&mut prefs.disabled_shortcuts);
    for entry in catalog::entries() {
        let is_disabled = catalog::legacy_labels(entry).iter().any(|label| disabled.contains(label));
        if is_disabled && entry.kind != EntryKind::Fixed {
            prefs.shortcuts_off.insert(entry.id.to_owned());
        }
    }
    if !prefs.shortcuts_off.is_empty() {
        prefs.shortcut_set = ShortcutSet::Custom;
    }
}

#[cfg(test)]
#[path = "user_set_tests.rs"]
mod tests;

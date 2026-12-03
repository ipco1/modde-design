//! The user's shortcut set (MO27.1, Settings › Keyboard shortcuts): which set is in use, the keys the user gave
//! shortcuts and the shortcuts turned off. It lives in the preferences (`prefs.rs`: `shortcut_set`,
//! `custom_shortcuts`, `shortcuts_off`), so it follows the user into every project, and `prefs_set` changes it the
//! way the Settings rows do: both go through [`check`] and [`patch`].
//!
//! The default set ("After Effects") can't be edited: while it is in use every shortcut is on with its default
//! keys. A change switches to the custom set, which keeps the user's changes on top of the defaults, also while
//! the default set is picked again.

use super::catalog::{self, Entry, EntryKind};
use super::chord;
use crate::prefs::Prefs;
use eframe::egui::KeyboardShortcut;
use fc_core::remote::{PrefsSet, ShortcutSet};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

/// Key combinations one shortcut may have (After Effects gives some two; four leaves room).
pub const MAX_CHORDS_PER_SHORTCUT: usize = 4;

/// The keys each shortcut has now. Built from the preferences once per frame in which a key went down, and by the
/// Settings page once per frame while it shows.
#[derive(Clone, Debug, Default)]
pub struct UserKeys {
    custom: HashMap<&'static str, Vec<KeyboardShortcut>>,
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
            let chords = chords.iter().filter_map(|text| chord::parse(text).ok()).map(chord::normalized_chord);
            keys.custom.insert(entry.id, chords.collect());
        }
        for id in &prefs.shortcuts_off {
            if let Some(entry) = catalog::entry(id) {
                keys.off.insert(entry.id);
            }
        }
        keys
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

    /// The other shortcut that is on and already answers `chord` in a map `entry` shares, if any.
    pub fn taken_by(&self, entry: &Entry, chord: KeyboardShortcut) -> Option<&'static Entry> {
        let chord = chord::normalized_chord(chord);
        catalog::entries().iter().find(|other| {
            other.id != entry.id
                && other.maps.overlap(entry.maps)
                && !self.shares_default_redo_alias(entry, other, chord)
                && self.is_on(other.id)
                && self.keys_of(other).iter().any(|keys| chord::normalized_chord(*keys) == chord)
        })
    }

    fn shares_default_redo_alias(&self, first: &Entry, second: &Entry, chord: KeyboardShortcut) -> bool {
        // The default Ctrl+Y opens Outlines only on the Design canvas and stays Redo elsewhere.
        matches!((first.id, second.id), ("edit.redo", "design.outlines") | ("design.outlines", "edit.redo"))
            && self.custom(first.id).is_none()
            && self.custom(second.id).is_none()
            && chord == chord::normalized_chord(super::command(eframe::egui::Key::Y))
    }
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
            keys: keys.keys_of(entry).iter().map(chord::label).collect(),
            is_on: keys.is_on(entry.id),
            has_default_keys: keys.custom(entry.id).is_none(),
            can_change: entry.can_change(),
        })
        .collect()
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
}

/// Refuses an unknown id, a chord that doesn't read, a shortcut that can't change, and keys another shortcut
/// that is on already uses (unless the same call frees them).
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
    for chords in set.custom_shortcuts.iter().flat_map(|custom| custom.values()).flatten() {
        if chords.len() > MAX_CHORDS_PER_SHORTCUT {
            return Err(format!("a shortcut has at most {MAX_CHORDS_PER_SHORTCUT} key combinations"));
        }
        for text in chords {
            let chord = chord::parse(text)?;
            if chord.logical_key == eframe::egui::Key::Escape {
                return Err("Esc is kept for cancelling and can't be a shortcut's key".to_owned());
            }
        }
    }
    let mut changed = prefs.clone();
    patch(&mut changed, set);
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

/// Writes `set`'s shortcut fields into `prefs`: Restore defaults first, then the keys and the switches, then the
/// set. A change of keys or of a switch picks the custom set, unless `shortcut_set` says otherwise.
pub fn patch(prefs: &mut Prefs, set: &PrefsSet) {
    if set.restores_default_shortcuts == Some(true) {
        prefs.custom_shortcuts.clear();
        prefs.shortcuts_off.clear();
        prefs.shortcut_set = ShortcutSet::AfterEffects;
    }
    let mut is_changed = false;
    for (id, chords) in set.custom_shortcuts.iter().flatten() {
        let Some(entry) = catalog::entry(id) else { continue };
        is_changed = true;
        let Some(chords) = chords else {
            prefs.custom_shortcuts.remove(entry.id);
            continue;
        };
        let chords: Vec<KeyboardShortcut> =
            chords.iter().filter_map(|text| chord::parse(text).ok()).map(chord::normalized_chord).collect();
        let defaults: Vec<KeyboardShortcut> = entry.defaults.iter().copied().map(chord::normalized_chord).collect();
        if chords == defaults {
            prefs.custom_shortcuts.remove(entry.id);
        } else {
            prefs.custom_shortcuts.insert(entry.id.to_owned(), chords.iter().map(chord::label).collect());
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

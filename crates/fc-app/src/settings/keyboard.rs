//! Settings › Keyboard shortcuts (pen `QLbyW`; rows `Settings/ShortcutRow` `E5iD0L`; states: recording `RrppN`,
//! conflict `dhe5L`, search `EWiIu`, no match `g5PgPL`, restore confirm `jwk3g`).
//!
//! The top bar searches by action or keys, picks the set (After Effects, the default, or one of the user's own:
//! save as, rename, delete in `keyboard_sets.rs`) and restores the defaults after a `Settings/Confirm`. Under it,
//! every shortcut by group (`shortcuts::catalog`), also the ones with no default key: click a row's keys and press
//! new ones (Esc cancels); the plus on a hovered row adds another combination and the cross removes the keys; keys
//! another shortcut uses name it and offer to take them; keys the system keeps are refused with the reason; a panel
//! shortcut that covers an app one gets a warning line; the arrow on a changed row gives its default keys back; the
//! switch turns it off.
//!
//! MCP parity: every change is a `PrefsSet` (`shortcut_set`, `custom_shortcuts`, `shortcuts_on`,
//! `restores_default_shortcuts`) applied through `super::apply`, the same path `prefs_set` takes, so its checks
//! (unknown ids, keys taken) are the same for both. What a row is showing (recording, a conflict) is UI state here.

#[path = "keyboard_row.rs"]
mod row;
#[path = "keyboard_sets.rs"]
mod sets;

use super::rows::{self, Confirm, ConfirmAnswer};
use crate::app::FrankApp;
use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::shortcuts::catalog::{self, Entry, Level};
use crate::shortcuts::chord;
use crate::shortcuts::user_set::{self, UserKeys};
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize, SelectOption};
use eframe::egui::{self, Event, Key, KeyboardShortcut, Sense, Ui, pos2, vec2};
use fc_core::remote::{KeyboardLayout, PrefsSet};
use row::{RowAction, RowState, RowView};
use sets::NameDialog;
use std::collections::BTreeMap;

/// The bar over the list (pen `Toolbar`): 16 px above, 8 below, 8 between its controls; the set select is 192 wide.
const TOOLBAR_PADDING_TOP: f32 = 16.0;
const TOOLBAR_PADDING_BOTTOM: f32 = 8.0;
const TOOLBAR_GAP: f32 = 8.0;
const SET_SELECT_WIDTH: f32 = 192.0;
/// A group's title (pen: 16 px above, 8 from the left, 4 below an 11 px SemiBold label on a 14 px line).
const GROUP_PADDING_TOP: f32 = 16.0;
const GROUP_PADDING_LEFT: f32 = 8.0;
const GROUP_PADDING_BOTTOM: f32 = 4.0;
const GROUP_LINE_HEIGHT: f32 = 14.0;
/// The no-match state (pen `Empty`): 32 px above and below, 4 between a 24 px icon and two lines.
const EMPTY_PADDING_Y: f32 = 32.0;
const EMPTY_GAP: f32 = 4.0;
const EMPTY_ICON_SIZE: f32 = 24.0;
const EMPTY_TITLE_LINE_HEIGHT: f32 = 16.0;
const EMPTY_HINT_LINE_HEIGHT: f32 = 14.0;

/// The section's UI state: nothing here is saved.
#[derive(Default)]
pub struct KeyboardState {
    /// The search field's text.
    query: String,
    /// The row waiting for new keys.
    recording: Option<&'static str>,
    /// Keys pressed while a row records, for [`show`] to take on the next frame.
    recorded: Option<KeyboardShortcut>,
    /// A row whose new keys another shortcut already uses.
    conflict: Option<Conflict>,
    /// A row whose new keys the system keeps.
    refusal: Option<Refusal>,
    /// The recording row adds a combination to its keys instead of replacing them (the plus button).
    adds_keys: bool,
    is_confirming_restore: bool,
    /// The Save as and Rename dialog of the set menu.
    name_dialog: Option<NameDialog>,
    is_confirming_delete: bool,
}

/// Keys the user pressed for `id` that `other` already answers.
#[derive(Clone, Copy, Debug)]
struct Conflict {
    id: &'static str,
    chord: KeyboardShortcut,
    other: &'static Entry,
    /// The keys were meant as one more combination, not as the only one.
    adds: bool,
}

/// Keys the user pressed for `id` that the operating system keeps (MO27.1.7).
#[derive(Clone, Copy, Debug)]
struct Refusal {
    id: &'static str,
    chord: KeyboardShortcut,
    reason: &'static str,
}

impl KeyboardState {
    /// While a row records, takes every key press of the frame: the first key (with its modifiers) becomes the
    /// row's new keys and Esc stops recording. Nothing else sees those keys, so no shortcut fires and no field types.
    /// Call before any shortcut or widget runs. Returns whether it took the frame's keys. `is_page_open` says the
    /// page shows; recording stops when it doesn't.
    pub fn capture_keys(&mut self, ctx: &egui::Context, is_page_open: bool) -> bool {
        if self.recording.is_none() {
            return false;
        }
        if !is_page_open {
            self.recording = None;
            self.recorded = None;
            self.adds_keys = false;
            return false;
        }
        let layout = crate::prefs::get().keyboard_layout;
        ctx.input_mut(|input| {
            for event in &input.events {
                let Event::Key { key, physical_key, pressed: true, repeat: false, modifiers } = event else { continue };
                if *key == Key::Escape {
                    self.recording = None;
                    self.recorded = None;
                    self.adds_keys = false;
                    break;
                }
                let key = crate::shortcuts::shortcut_key(*key, *physical_key, layout);
                if !chord::is_modifier_key(key) && self.recorded.is_none() {
                    self.recorded = Some(KeyboardShortcut::new(chord::normalized(*modifiers), key));
                }
            }
            input.events.retain(|event| {
                !matches!(event, Event::Key { .. } | Event::Text(_) | Event::Copy | Event::Cut | Event::Paste(_))
            });
        });
        true
    }
}

pub fn show(app: &mut FrankApp, ui: &mut Ui) {
    finish_recording(app);
    let prefs = crate::prefs::get();
    let keys = UserKeys::in_use(&prefs);
    keyboard_layout(app, ui, prefs.keyboard_layout);
    toolbar(app, ui, &prefs);
    let query = app.settings.keyboard.query.trim().to_lowercase();
    let shown: Vec<&'static Entry> =
        catalog::entries().iter().filter(|entry| matches_query(entry, &keys, &query)).collect();
    if shown.is_empty() {
        no_match(ui, app.settings.keyboard.query.trim());
    }
    let mut actions = Vec::new();
    let mut group = None;
    for entry in shown {
        if group != Some(entry.group) {
            group = Some(entry.group);
            group_title(ui, tr(entry.group.label()));
        }
        let view = row_view(&app.settings.keyboard, entry, &keys);
        if let Some(action) = row::show(ui, &view) {
            actions.push((entry, action));
        }
    }
    for (entry, action) in actions {
        run_action(app, entry, action);
    }
    restore_confirm(app, ui.ctx(), &prefs);
    sets::name_dialog(app, ui.ctx());
    sets::delete_confirm(app, ui.ctx(), &prefs);
}

fn keyboard_layout(app: &mut FrankApp, ui: &mut Ui, mut layout: KeyboardLayout) {
    // ponytail: system labels or US key positions; text entry and native clipboard shortcuts still follow the OS.
    let options = [
        SelectOption { value: KeyboardLayout::System, label: "System layout" },
        SelectOption { value: KeyboardLayout::PhysicalUs, label: "US key positions" },
    ];
    let changed = super::rows::row(ui, "Keyboard layout", "Applies to app shortcuts, not text entry.", |ui| {
        widgets::select(ui, "fc-shortcut-layout", &mut layout, &options, SET_SELECT_WIDTH).changed()
    });
    if changed {
        super::apply(app, &PrefsSet { keyboard_layout: Some(layout), ..Default::default() });
    }
}

/// The search field, the set select and Restore defaults.
fn toolbar(app: &mut FrankApp, ui: &mut Ui, prefs: &crate::prefs::Prefs) {
    ui.add_space(TOOLBAR_PADDING_TOP);
    let width = ui.available_width();
    let bar = ui.allocate_ui_with_layout(
        vec2(width, theme::FIELD_HEIGHT),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = TOOLBAR_GAP;
            let can_restore = user_set::changed_count(prefs) > 0;
            // ponytail: Restore defaults is greyed while nothing differs from the defaults (the pen has no such
            // state); a dialog that would restore 0 shortcuts says nothing.
            let restore = ui.add_enabled_ui(can_restore, |ui| {
                widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, "Restore defaults")
            });
            let picked_set = sets::set_select(ui, prefs, SET_SELECT_WIDTH);
            let search_width = ui.available_width();
            widgets::Input::search(&mut app.settings.keyboard.query)
                .hint("Search shortcuts")
                .width(search_width)
                .id_salt("fc-shortcuts-search")
                .show(ui);
            (restore.inner.clicked(), picked_set)
        },
    );
    ui.add_space(TOOLBAR_PADDING_BOTTOM);
    let (wants_restore, picked_set) = bar.inner;
    if wants_restore {
        app.settings.keyboard.is_confirming_restore = true;
    }
    if let Some(action) = picked_set {
        sets::run(app, action, prefs);
    }
}

/// Whether `entry` matches the search: its name, its group or its keys contain `query` (already lower case).
fn matches_query(entry: &Entry, keys: &UserKeys, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    if entry.name.to_lowercase().contains(query) || entry.group.label().to_lowercase().contains(query) {
        return true;
    }
    if keys.keys_of(entry).iter().any(|keys| chord::label(keys).to_lowercase().contains(query)) {
        return true;
    }
    // The typed `*` also answers a search for `*` while it has its default keys.
    entry.typed.is_some_and(|text| query == text && keys.custom(entry.id).is_none())
}

/// A group's title (`Tools`, `Edit`).
fn group_title(ui: &mut Ui, title: &str) {
    let height = GROUP_PADDING_TOP + GROUP_LINE_HEIGHT + GROUP_PADDING_BOTTOM;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let line_center = rect.bottom() - GROUP_PADDING_BOTTOM - GROUP_LINE_HEIGHT / 2.0;
    let font = theme::semibold(theme::UI_XS);
    let position = pos2(rect.left() + GROUP_PADDING_LEFT, line_center);
    ui.painter().text(position, egui::Align2::LEFT_CENTER, title, font, theme::text_secondary());
}

/// The no-match state: "No shortcut matches “xyz”" and how to search.
fn no_match(ui: &mut Ui, query: &str) {
    let height = EMPTY_PADDING_Y * 2.0
        + EMPTY_ICON_SIZE
        + EMPTY_GAP
        + EMPTY_TITLE_LINE_HEIGHT
        + EMPTY_GAP
        + EMPTY_HINT_LINE_HEIGHT;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let painter = ui.painter();
    let icon_top = rect.top() + EMPTY_PADDING_Y;
    let icon_rect = egui::Rect::from_center_size(
        pos2(rect.center().x, icon_top + EMPTY_ICON_SIZE / 2.0),
        egui::Vec2::splat(EMPTY_ICON_SIZE),
    );
    icons::paint(painter, icon_rect, Icon::MagnifyingGlass, theme::icon_secondary());
    let title_center = icon_rect.bottom() + EMPTY_GAP + EMPTY_TITLE_LINE_HEIGHT / 2.0;
    let title = format!("No shortcut matches “{query}”");
    let title_font = theme::medium(theme::UI_SM);
    let center = egui::Align2::CENTER_CENTER;
    painter.text(pos2(rect.center().x, title_center), center, title, title_font, theme::text_primary());
    let hint_center = title_center + EMPTY_TITLE_LINE_HEIGHT / 2.0 + EMPTY_GAP + EMPTY_HINT_LINE_HEIGHT / 2.0;
    let hint = "Search by action or by keys, like Ctrl+D.";
    let hint_font = theme::regular(theme::UI_XS);
    painter.text(pos2(rect.center().x, hint_center), center, hint, hint_font, theme::text_secondary());
}

/// What `entry`'s row shows this frame.
fn row_view<'a>(state: &KeyboardState, entry: &'a Entry, keys: &'a UserKeys) -> RowView<'a> {
    let row_state = match (state.recording, state.conflict, state.refusal) {
        (Some(id), _, _) if id == entry.id => RowState::Recording { adds: state.adds_keys },
        (_, Some(conflict), _) if conflict.id == entry.id => RowState::Conflict {
            chord: conflict.chord,
            other_name: conflict.other.name,
            can_take: conflict.other.can_change(),
        },
        (_, _, Some(refusal)) if refusal.id == entry.id => {
            RowState::Reserved { chord: refusal.chord, reason: refusal.reason }
        }
        _ => RowState::Idle,
    };
    let has_custom_keys = keys.custom(entry.id).is_some();
    RowView {
        entry,
        keys: keys.keys_of(entry),
        is_on: keys.is_on(entry.id),
        has_custom_keys,
        state: row_state,
        warning: if has_custom_keys { shadow_warning(entry, keys) } else { None },
        can_add: keys.keys_of(entry).len() < user_set::MAX_CHORDS_PER_SHORTCUT,
    }
}

/// The line under a panel shortcut whose keys cover an app or mode shortcut's (MO27.1.4): a warning, the keys work.
fn shadow_warning(entry: &Entry, keys: &UserKeys) -> Option<String> {
    if !matches!(entry.level, Level::Panel(_)) || !keys.is_on(entry.id) {
        return None;
    }
    let shadowed = keys.keys_of(entry).iter().find_map(|chord| Some((chord, keys.shadowed_by(entry, *chord)?)));
    shadowed.map(|(chord, other)| user_set::shadow_message(entry, other, chord))
}

fn run_action(app: &mut FrankApp, entry: &'static Entry, action: RowAction) {
    let state = &mut app.settings.keyboard;
    match action {
        RowAction::Record | RowAction::AddKeys => {
            state.conflict = None;
            state.refusal = None;
            state.recorded = None;
            // A second click on the recording box stops recording.
            let is_same_row = state.recording == Some(entry.id);
            state.adds_keys = action == RowAction::AddKeys;
            state.recording = if is_same_row { None } else { Some(entry.id) };
        }
        RowAction::SetOn(is_on) => {
            let shortcuts_on = BTreeMap::from([(entry.id.to_owned(), is_on)]);
            super::apply(app, &PrefsSet { shortcuts_on: Some(shortcuts_on), ..Default::default() });
        }
        RowAction::Reset => {
            let custom = BTreeMap::from([(entry.id.to_owned(), None)]);
            super::apply(app, &PrefsSet { custom_shortcuts: Some(custom), ..Default::default() });
        }
        RowAction::Remove => super::apply(app, &keys_set(&[(entry, Vec::new())])),
        RowAction::CancelConflict => {
            state.conflict = None;
            state.refusal = None;
        }
        RowAction::TakeKeys => take_conflicting_keys(app),
    }
}

/// Gives the recorded keys to their row, or holds them as a conflict when another shortcut that is on uses them,
/// or refuses them when the system keeps them.
fn finish_recording(app: &mut FrankApp) {
    let state = &mut app.settings.keyboard;
    let (Some(id), Some(recorded)) = (state.recording, state.recorded) else { return };
    let adds = state.adds_keys;
    state.recording = None;
    state.recorded = None;
    state.adds_keys = false;
    let Some(entry) = catalog::entry(id) else { return };
    if let Some(reason) = chord::reserved_reason(&recorded) {
        state.refusal = Some(Refusal { id, chord: recorded, reason });
        return;
    }
    // The change goes into the custom set as saved, so that is what the keys must be free in.
    let saved = UserKeys::saved(&crate::prefs::get());
    if let Some(other) = saved.taken_by(entry, recorded) {
        state.conflict = Some(Conflict { id, chord: recorded, other, adds });
        return;
    }
    let keys = keys_after_recording(&crate::prefs::get(), entry, recorded, adds);
    super::apply(app, &keys_set(&[(entry, keys)]));
}

/// The keys `entry` has once `recorded` is added to them, or replaces them.
fn keys_after_recording(
    prefs: &crate::prefs::Prefs,
    entry: &Entry,
    recorded: KeyboardShortcut,
    adds: bool,
) -> Vec<KeyboardShortcut> {
    if !adds {
        return vec![recorded];
    }
    // Added to the keys the custom set has for it (the change goes into the custom set, whichever set is in use).
    let mut keys = UserKeys::saved(prefs).keys_of(entry).to_vec();
    let recorded_normalized = chord::normalized_chord(recorded);
    if !keys.iter().any(|existing| chord::normalized_chord(*existing) == recorded_normalized) {
        keys.push(recorded);
    }
    keys
}

/// The conflict's "Use for …": the row gets the keys and the other shortcut loses them.
fn take_conflicting_keys(app: &mut FrankApp) {
    let Some(conflict) = app.settings.keyboard.conflict.take() else { return };
    let Some(entry) = catalog::entry(conflict.id) else { return };
    let prefs = crate::prefs::get();
    let saved = UserKeys::saved(&prefs);
    let taken = chord::normalized_chord(conflict.chord);
    let other_keys: Vec<KeyboardShortcut> =
        saved.keys_of(conflict.other).iter().copied().filter(|keys| chord::normalized_chord(*keys) != taken).collect();
    let keys = keys_after_recording(&prefs, entry, conflict.chord, conflict.adds);
    super::apply(app, &keys_set(&[(entry, keys), (conflict.other, other_keys)]));
}

/// A `prefs_set` that gives each entry its keys.
fn keys_set(changes: &[(&Entry, Vec<KeyboardShortcut>)]) -> PrefsSet {
    let custom = changes
        .iter()
        .map(|(entry, keys)| (entry.id.to_owned(), Some(keys.iter().map(chord::label).collect())))
        .collect();
    PrefsSet { custom_shortcuts: Some(custom), ..Default::default() }
}

/// "Restore every shortcut?" while it is asked.
fn restore_confirm(app: &mut FrankApp, ctx: &egui::Context, prefs: &crate::prefs::Prefs) {
    if !app.settings.keyboard.is_confirming_restore {
        return;
    }
    let count = user_set::changed_count(prefs);
    let body = match count {
        1 => "Your change to 1 shortcut goes back to the After Effects defaults.".to_owned(),
        count => format!("Your changes to {count} shortcuts go back to the After Effects defaults."),
    };
    let question =
        Confirm { title: "Restore every shortcut?", body: &body, confirm_label: "Restore", is_danger: false };
    let Some(answer) = rows::confirm(ctx, "restore-shortcuts", &question) else { return };
    app.settings.keyboard.is_confirming_restore = false;
    if answer == ConfirmAnswer::Confirmed {
        app.settings.keyboard.conflict = None;
        super::apply(app, &PrefsSet { restores_default_shortcuts: Some(true), ..Default::default() });
    }
}

#[cfg(test)]
#[path = "keyboard_tests.rs"]
mod tests;

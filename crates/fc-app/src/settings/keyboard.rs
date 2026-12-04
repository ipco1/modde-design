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
#[path = "keyboard_visual.rs"]
mod visual;

use super::rows::{self, Confirm, ConfirmAnswer};
use crate::app::FrankApp;
use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::shortcuts::catalog::{self, Entry, Level};
use crate::shortcuts::chord::{self, Press};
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
    /// The same keys came a second time within the double-press time: the row gets a double press (MO27.1.8).
    recorded_is_double: bool,
    /// When `recorded` went down (egui's input time, seconds): a key with no Ctrl or Alt waits for the double-press
    /// time before it is taken, in case a second press follows.
    recorded_at: f64,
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
    /// The list, or the drawn keyboard (MO27.1.6).
    view: View,
    /// The drawn keyboard's own state.
    visual: visual::VisualState,
}

/// Which way Settings › Keyboard shortcuts shows the shortcuts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum View {
    #[default]
    List,
    Keyboard,
}

/// Keys the user pressed for `id` that `other` already answers.
#[derive(Clone, Copy, Debug)]
struct Conflict {
    id: &'static str,
    chord: KeyboardShortcut,
    /// The keys were meant as a double press of `chord`.
    is_double: bool,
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
            self.cancel_recording();
            return false;
        }
        let (layout, window_ms) = crate::prefs::with(|prefs| (prefs.keyboard_layout, prefs.double_press_ms));
        let platform = chord::Platform::current();
        ctx.input_mut(|input| {
            let now = input.time;
            for event in &input.events {
                let Event::Key { key, physical_key, pressed: true, repeat: false, modifiers } = event else { continue };
                if *key == Key::Escape {
                    self.cancel_recording();
                    break;
                }
                // A Mac's Control key has no chord (MO27.1.11): a press with it is not a shortcut to record.
                if platform == chord::Platform::Mac && modifiers.ctrl {
                    continue;
                }
                let key = crate::shortcuts::shortcut_key(*key, *physical_key, layout);
                if chord::is_modifier_key(key) {
                    continue;
                }
                let pressed = KeyboardShortcut::new(chord::normalized(*modifiers), key);
                match self.recorded {
                    None => {
                        self.recorded = Some(pressed);
                        self.recorded_at = now;
                    }
                    Some(first) => {
                        let is_second = first == pressed && (now - self.recorded_at) * 1000.0 <= f64::from(window_ms);
                        self.recorded_is_double |= is_second;
                    }
                }
            }
            input.events.retain(|event| {
                !matches!(event, Event::Key { .. } | Event::Text(_) | Event::Copy | Event::Cut | Event::Paste(_))
            });
        });
        true
    }

    fn cancel_recording(&mut self) {
        self.recording = None;
        self.recorded = None;
        self.recorded_is_double = false;
        self.adds_keys = false;
    }
}

pub fn show(app: &mut FrankApp, ui: &mut Ui) {
    finish_recording(app, ui.ctx());
    let prefs = crate::prefs::get();
    let keys = UserKeys::in_use(&prefs);
    let look = chord::Look::of(&prefs);
    keyboard_layout(app, ui, prefs.keyboard_layout);
    double_press_time(app, ui, prefs.double_press_ms);
    view_switch(app, ui);
    toolbar(app, ui, &prefs);
    if app.settings.keyboard.view == View::Keyboard {
        visual::show(app, ui, &keys, look);
    } else {
        list(app, ui, &keys, look);
    }
    restore_confirm(app, ui.ctx(), &prefs);
    sets::name_dialog(app, ui.ctx());
    sets::delete_confirm(app, ui.ctx(), &prefs);
}

/// Every shortcut by group, as rows.
fn list(app: &mut FrankApp, ui: &mut Ui, keys: &UserKeys, look: chord::Look) {
    let query = app.settings.keyboard.query.trim().to_lowercase();
    let shown: Vec<&'static Entry> =
        catalog::entries().iter().filter(|entry| matches_query(entry, keys, &query)).collect();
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
        let view = row_view(&app.settings.keyboard, entry, keys, look);
        if let Some(action) = row::show(ui, &view) {
            actions.push((entry, action));
        }
    }
    for (entry, action) in actions {
        run_action(app, entry, action);
    }
}

/// How the shortcuts show: the list, or the drawn keyboard (MO27.1.6).
fn view_switch(app: &mut FrankApp, ui: &mut Ui) {
    // ponytail: the pen has no visual keyboard; this switch and `keyboard_visual.rs` are built after the kit's
    // segmented control and key caps, and need the owner's design.
    let mut view = app.settings.keyboard.view;
    let segments = [
        widgets::Segment::new(View::List, widgets::SegmentContent::Text("List")),
        widgets::Segment::new(View::Keyboard, widgets::SegmentContent::Text("Keyboard")),
    ];
    super::rows::row(ui, "Show shortcuts as", "A list by group, or a drawn keyboard coloured by what each key does.", |ui| {
        widgets::segmented(ui, &mut view, &segments);
    });
    app.settings.keyboard.view = view;
}

/// The gap that makes two presses of a key a double press (MO27.1.8).
fn double_press_time(app: &mut FrankApp, ui: &mut Ui, mut ms: u32) {
    const CHOICES: [(u32, &str); 5] = [(200, "0.2 s"), (300, "0.3 s"), (400, "0.4 s (default)"), (600, "0.6 s"), (800, "0.8 s")];
    let mut options: Vec<SelectOption<'_, u32>> =
        CHOICES.iter().map(|(value, label)| SelectOption { value: *value, label }).collect();
    let custom = format!("{:.2} s", f64::from(ms) / 1000.0);
    if !CHOICES.iter().any(|(value, _)| *value == ms) {
        options.push(SelectOption { value: ms, label: &custom });
    }
    let hint = "The longest gap between two presses of a double press, like UU or SS.";
    let changed = super::rows::row(ui, "Double-press time", hint, |ui| {
        widgets::select(ui, "fc-shortcut-double-press", &mut ms, &options, SET_SELECT_WIDTH).changed()
    });
    if changed {
        super::apply(app, &PrefsSet { double_press_ms: Some(ms), ..Default::default() });
    }
}

fn keyboard_layout(app: &mut FrankApp, ui: &mut Ui, mut layout: KeyboardLayout) {
    // ponytail: system labels or key positions of the US layout, drawn as the US, Spanish or Latin American
    // keyboard prints them; text entry and native clipboard shortcuts still follow the OS.
    let options = [
        SelectOption { value: KeyboardLayout::System, label: "System layout" },
        SelectOption { value: KeyboardLayout::PhysicalUs, label: "US key positions" },
        SelectOption { value: KeyboardLayout::PhysicalSpanish, label: "Spanish key positions" },
        SelectOption { value: KeyboardLayout::PhysicalLatam, label: "Latin American key positions" },
    ];
    let hint = "Key positions keep After Effects' keys where they sit on a US keyboard. Applies to app shortcuts, not text entry.";
    let changed = super::rows::row(ui, "Keyboard layout", hint, |ui| {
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
    if keys.presses_of(entry).iter().any(|press| chord::press_label(press).to_lowercase().contains(query)) {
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
fn row_view<'a>(state: &KeyboardState, entry: &'a Entry, keys: &'a UserKeys, look: chord::Look) -> RowView<'a> {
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
        doubles: keys.doubles_of(entry.id),
        look,
        is_on: keys.is_on(entry.id),
        has_custom_keys,
        state: row_state,
        warning: if has_custom_keys { shadow_warning(entry, keys) } else { None },
        can_add: keys.presses_of(entry).len() < user_set::MAX_CHORDS_PER_SHORTCUT,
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
/// or refuses them when the system keeps them. A key without Ctrl or Alt waits for the double-press time first, in
/// case it is pressed again (UU, SS: MO27.1.8); a second press makes it a double press at once.
fn finish_recording(app: &mut FrankApp, ctx: &egui::Context) {
    let state = &mut app.settings.keyboard;
    let (Some(id), Some(recorded)) = (state.recording, state.recorded) else { return };
    let can_double = !recorded.modifiers.command && !recorded.modifiers.alt;
    if can_double && !state.recorded_is_double {
        let window_s = f64::from(crate::prefs::with(|prefs| prefs.double_press_ms)) / 1000.0;
        let waited_s = ctx.input(|input| input.time) - state.recorded_at;
        if waited_s < window_s {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(window_s - waited_s));
            return;
        }
    }
    let press = Press { chord: recorded, is_double: state.recorded_is_double };
    let adds = state.adds_keys;
    state.cancel_recording();
    let Some(entry) = catalog::entry(id) else { return };
    if let Some(reason) = chord::reserved_reason(&recorded) {
        state.refusal = Some(Refusal { id, chord: recorded, reason });
        return;
    }
    // A held key or a tool's key is read as it goes down: it takes no double press, so the press is a single one.
    let press = if matches!(entry.kind, catalog::EntryKind::Held | catalog::EntryKind::Tool(_)) {
        Press { is_double: false, ..press }
    } else {
        press
    };
    // The change goes into the custom set as saved, so that is what the keys must be free in.
    let saved = UserKeys::saved(&crate::prefs::get());
    let other = if press.is_double { saved.taken_double_by(entry, recorded) } else { saved.taken_by(entry, recorded) };
    if let Some(other) = other {
        state.conflict = Some(Conflict { id, chord: recorded, is_double: press.is_double, other, adds });
        return;
    }
    let keys = keys_after_recording(&crate::prefs::get(), entry, press, adds);
    super::apply(app, &keys_set(&[(entry, keys)]));
}

/// The keys `entry` has once `recorded` is added to them, or replaces them, as `prefs_set` writes them.
fn keys_after_recording(prefs: &crate::prefs::Prefs, entry: &Entry, recorded: Press, adds: bool) -> Vec<String> {
    if !adds {
        return vec![chord::press_label(&recorded)];
    }
    // Added to the keys the custom set has for it (the change goes into the custom set, whichever set is in use).
    let mut keys = presses_labels(&UserKeys::saved(prefs).presses_of(entry));
    let recorded_label = chord::press_label(&Press { chord: chord::normalized_chord(recorded.chord), ..recorded });
    if !keys.contains(&recorded_label) {
        keys.push(recorded_label);
    }
    keys
}

fn presses_labels(presses: &[Press]) -> Vec<String> {
    presses.iter().map(|press| chord::press_label(&Press { chord: chord::normalized_chord(press.chord), ..*press })).collect()
}

/// The conflict's "Use for …": the row gets the keys and the other shortcut loses them.
fn take_conflicting_keys(app: &mut FrankApp) {
    let Some(conflict) = app.settings.keyboard.conflict.take() else { return };
    let Some(entry) = catalog::entry(conflict.id) else { return };
    let prefs = crate::prefs::get();
    let saved = UserKeys::saved(&prefs);
    let taken = Press { chord: chord::normalized_chord(conflict.chord), is_double: conflict.is_double };
    let other_keys: Vec<String> = saved
        .presses_of(conflict.other)
        .into_iter()
        .map(|press| Press { chord: chord::normalized_chord(press.chord), ..press })
        .filter(|press| *press != taken)
        .map(|press| chord::press_label(&press))
        .collect();
    let keys = keys_after_recording(&prefs, entry, Press { chord: conflict.chord, is_double: conflict.is_double }, conflict.adds);
    super::apply(app, &keys_set(&[(entry, keys), (conflict.other, other_keys)]));
}

/// A `prefs_set` that gives each entry its keys.
fn keys_set(changes: &[(&Entry, Vec<String>)]) -> PrefsSet {
    let custom = changes.iter().map(|(entry, keys)| (entry.id.to_owned(), Some(keys.clone()))).collect();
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

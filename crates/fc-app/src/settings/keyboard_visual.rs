//! Settings › Keyboard shortcuts as a drawn keyboard (MO27.1.6): every key coloured by what it does with the
//! modifiers picked on the Ctrl, Alt and Shift keys, as After Effects' keyboard shortcut editor does.
//!
//! A grey key is free; a tinted one runs an app or mode shortcut; an outlined one only runs shortcuts of a Motion panel
//! (spec: the colours follow the app's one-accent rule, not After Effects' purple and green). A dot on a free key
//! says other modifiers do something on it. Hovering a key lists every combination on it; clicking it picks it, and
//! the panel under the keyboard lists its commands, removes one, or gives a command to the key with the picked
//! modifiers. Every change is a `PrefsSet`, and a key another command has is held as the same conflict the list
//! shows, answered here too.
//!
//! The keys are the US layout's positions, named as the keyboard picked in "Keyboard layout" prints them
//! (`chord::key_cap`), so a Spanish keyboard reads `ñ` where After Effects' `;` is.
// ponytail: the pen kit has no visual keyboard (MO27.1.6 is P1); this is built after the kit's key caps and
// segmented control, and drag-a-command-onto-a-key is a search and a click instead. Draw order, size and colours
// are mine until the owner designs it.

use super::{KeyboardState, RowAction};
use crate::app::FrankApp;
use crate::i18n::tr;
use crate::shortcuts::catalog::{self, Entry, Level};
use crate::shortcuts::chord::{self, Look};
use crate::shortcuts::user_set::UserKeys;
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize, TooltipExt};
use eframe::egui::{self, Align2, Key, KeyboardShortcut, Modifiers, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

/// Gap between two keys, and above the legend and the panel (points).
const KEY_GAP: f32 = 3.0;
const SECTION_GAP: f32 = 12.0;
/// The widest a key unit gets, so the keyboard doesn't fill a very wide window with huge keys.
const MAX_UNIT: f32 = 44.0;
/// A key's width in units for the whole keyboard: the main block (15) and the navigation block (3) with a half gap.
const KEYBOARD_UNITS: f32 = 18.5;
const KEYBOARD_ROWS: f32 = 6.5;
/// Fill of a key that runs an app or mode shortcut, as a share of the accent.
const TINT: f32 = 0.30;
const LEGEND_SWATCH: f32 = 14.0;
/// Commands listed under the keyboard to give the key, at most.
const MAX_PICKS: usize = 6;
const DOT: f32 = 3.0;

/// The keyboard's own state: nothing here is saved.
#[derive(Default)]
pub struct VisualState {
    map: MapChoice,
    /// The modifiers picked on the Ctrl, Alt and Shift keys.
    pub(super) modifiers: Modifiers,
    pub(super) selected: Option<Key>,
    /// What the command search holds.
    pub(super) query: String,
}

/// Which keyboard map the keys show: Motion has its own, Draft and Design share one (MO27.1.3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum MapChoice {
    #[default]
    Motion,
    Board,
}

impl MapChoice {
    fn has(self, entry: &Entry) -> bool {
        match self {
            MapChoice::Motion => entry.maps.motion,
            MapChoice::Board => entry.maps.board,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mod {
    Ctrl,
    Alt,
    Shift,
}

/// One cell of the drawn keyboard.
#[derive(Clone, Copy)]
enum Part {
    /// A key that can have shortcuts, with the label it shows when it isn't the key's own name, and its width.
    Key(Key, Option<&'static str>, f32),
    /// A modifier key: it picks the modifiers the colours are for.
    Modifier(Mod, &'static str, f32),
    /// A key no shortcut can use (an operating system key, Caps Lock).
    Dead(&'static str, f32),
    Gap(f32),
}

/// A row of parts, starting `x` units from the left and `y` units from the top.
struct Row {
    x: f32,
    y: f32,
    parts: &'static [Part],
}

const fn k(key: Key) -> Part {
    Part::Key(key, None, 1.0)
}

const fn wide(key: Key, label: &'static str, width: f32) -> Part {
    Part::Key(key, Some(label), width)
}

/// The ANSI keyboard: the main block and the navigation block, as After Effects' reference draws them.
const ROWS: &[Row] = &[
    Row {
        x: 0.0,
        y: 0.0,
        parts: &[
            wide(Key::Escape, "Esc", 1.0),
            Part::Gap(1.0),
            k(Key::F1),
            k(Key::F2),
            k(Key::F3),
            k(Key::F4),
            Part::Gap(0.5),
            k(Key::F5),
            k(Key::F6),
            k(Key::F7),
            k(Key::F8),
            Part::Gap(0.5),
            k(Key::F9),
            k(Key::F10),
            k(Key::F11),
            k(Key::F12),
        ],
    },
    Row {
        x: 0.0,
        y: 1.5,
        parts: &[
            k(Key::Backtick),
            k(Key::Num1),
            k(Key::Num2),
            k(Key::Num3),
            k(Key::Num4),
            k(Key::Num5),
            k(Key::Num6),
            k(Key::Num7),
            k(Key::Num8),
            k(Key::Num9),
            k(Key::Num0),
            k(Key::Minus),
            k(Key::Equals),
            wide(Key::Backspace, "Backspace", 2.0),
        ],
    },
    Row {
        x: 0.0,
        y: 2.5,
        parts: &[
            wide(Key::Tab, "Tab", 1.5),
            k(Key::Q),
            k(Key::W),
            k(Key::E),
            k(Key::R),
            k(Key::T),
            k(Key::Y),
            k(Key::U),
            k(Key::I),
            k(Key::O),
            k(Key::P),
            k(Key::OpenBracket),
            k(Key::CloseBracket),
            wide(Key::Backslash, "\\", 1.5),
        ],
    },
    Row {
        x: 0.0,
        y: 3.5,
        parts: &[
            Part::Dead("Caps", 1.75),
            k(Key::A),
            k(Key::S),
            k(Key::D),
            k(Key::F),
            k(Key::G),
            k(Key::H),
            k(Key::J),
            k(Key::K),
            k(Key::L),
            k(Key::Semicolon),
            k(Key::Quote),
            wide(Key::Enter, "Enter", 2.25),
        ],
    },
    Row {
        x: 0.0,
        y: 4.5,
        parts: &[
            Part::Modifier(Mod::Shift, "Shift", 2.25),
            k(Key::Z),
            k(Key::X),
            k(Key::C),
            k(Key::V),
            k(Key::B),
            k(Key::N),
            k(Key::M),
            k(Key::Comma),
            k(Key::Period),
            k(Key::Slash),
            Part::Modifier(Mod::Shift, "Shift", 2.75),
        ],
    },
    Row {
        x: 0.0,
        y: 5.5,
        parts: &[
            Part::Modifier(Mod::Ctrl, "Ctrl", 1.25),
            Part::Dead("Win", 1.25),
            Part::Modifier(Mod::Alt, "Alt", 1.25),
            wide(Key::Space, "Space", 6.25),
            Part::Modifier(Mod::Alt, "Alt", 1.25),
            Part::Dead("Win", 1.25),
            Part::Dead("Menu", 1.25),
            Part::Modifier(Mod::Ctrl, "Ctrl", 1.25),
        ],
    },
    Row {
        x: 15.5,
        y: 1.5,
        parts: &[wide(Key::Insert, "Ins", 1.0), wide(Key::Home, "Home", 1.0), wide(Key::PageUp, "PgUp", 1.0)],
    },
    Row {
        x: 15.5,
        y: 2.5,
        parts: &[wide(Key::Delete, "Del", 1.0), wide(Key::End, "End", 1.0), wide(Key::PageDown, "PgDn", 1.0)],
    },
    Row { x: 16.5, y: 4.5, parts: &[k(Key::ArrowUp)] },
    Row { x: 15.5, y: 5.5, parts: &[k(Key::ArrowLeft), k(Key::ArrowDown), k(Key::ArrowRight)] },
];

/// The modifiers `modifiers` picks, as a chord stores them.
fn chord_of(key: Key, modifiers: Modifiers) -> KeyboardShortcut {
    KeyboardShortcut::new(chord::normalized(modifiers), key)
}

/// The shortcuts of `map` that are on and fire on exactly `chord`, in the catalog's order.
fn entries_on(keys: &UserKeys, chord: KeyboardShortcut, map: MapChoice) -> Vec<&'static Entry> {
    let chord = chord::normalized_chord(chord);
    let is_on = |entry: &&Entry| {
        map.has(entry)
            && keys.is_on(entry.id)
            && keys.keys_of(entry).iter().any(|keys| chord::normalized_chord(*keys) == chord)
    };
    catalog::entries().iter().filter(is_on).collect()
}

/// Every combination on `key` with some shortcut of `map` that is on: the chord and the shortcut, fewest modifiers
/// first.
fn combos_of(keys: &UserKeys, key: Key, map: MapChoice) -> Vec<(KeyboardShortcut, &'static Entry)> {
    let mut combos = Vec::new();
    for entry in catalog::entries().iter().filter(|entry| map.has(entry) && keys.is_on(entry.id)) {
        for chord in keys.keys_of(entry) {
            let chord = chord::normalized_chord(*chord);
            if chord.logical_key == key {
                combos.push((chord, entry));
            }
        }
    }
    let weight = |chord: &KeyboardShortcut| {
        let modifiers = chord.modifiers;
        let (command, alt, shift) = (u8::from(modifiers.command), u8::from(modifiers.alt), u8::from(modifiers.shift));
        (command + alt + shift, command, alt, shift)
    };
    combos.sort_by_key(|(chord, _)| weight(chord));
    combos
}

/// What a key is for with the picked modifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Use {
    /// No shortcut. `has_others` says some other modifiers do something on this key.
    Free { has_others: bool },
    /// An app or mode shortcut (it works whichever panel has the focus).
    Everywhere,
    /// Only shortcuts of a Motion panel.
    Panel,
}

fn use_of(keys: &UserKeys, key: Key, modifiers: Modifiers, map: MapChoice) -> Use {
    let on_it = entries_on(keys, chord_of(key, modifiers), map);
    if on_it.is_empty() {
        return Use::Free { has_others: !combos_of(keys, key, map).is_empty() };
    }
    if on_it.iter().all(|entry| matches!(entry.level, Level::Panel(_))) { Use::Panel } else { Use::Everywhere }
}

pub fn show(app: &mut FrankApp, ui: &mut Ui, keys: &UserKeys, look: Look) {
    ui.add_space(SECTION_GAP);
    map_switch(app, ui);
    ui.add_space(SECTION_GAP);
    draw_keyboard(app, ui, keys, look);
    ui.add_space(SECTION_GAP);
    legend(ui);
    ui.add_space(SECTION_GAP);
    let state = &app.settings.keyboard.visual;
    let (map, modifiers, selected) = (state.map, state.modifiers, state.selected);
    let mut actions = Vec::new();
    refusal_line(app, ui, &mut actions);
    if let Some(key) = selected {
        key_panel(app, ui, keys, look, (key, modifiers, map), &mut actions);
    } else {
        let hint = "Click a key to see its commands, or to give it one. Ctrl, Alt and Shift change the colours.";
        ui.label(egui::RichText::new(hint).size(theme::UI_XS).color(theme::text_secondary()));
    }
    for action in actions {
        run(app, action);
    }
}

fn map_switch(app: &mut FrankApp, ui: &mut Ui) {
    let mut map = app.settings.keyboard.visual.map;
    let segments = [
        widgets::Segment::new(MapChoice::Motion, widgets::SegmentContent::Text("Motion")),
        widgets::Segment::new(MapChoice::Board, widgets::SegmentContent::Text("Draft and Design")),
    ];
    if widgets::segmented(ui, &mut map, &segments).changed() {
        let state = &mut app.settings.keyboard.visual;
        state.map = map;
        state.selected = None;
    }
}

fn draw_keyboard(app: &mut FrankApp, ui: &mut Ui, keys: &UserKeys, look: Look) {
    let width = ui.available_width();
    let unit = ((width - KEY_GAP * (KEYBOARD_UNITS - 1.0)) / KEYBOARD_UNITS).clamp(16.0, MAX_UNIT);
    let pitch = unit + KEY_GAP;
    let size = vec2(KEYBOARD_UNITS * pitch - KEY_GAP, KEYBOARD_ROWS * pitch - KEY_GAP);
    let (area, _) = ui.allocate_exact_size(vec2(width, size.y), Sense::hover());
    let origin = pos2(area.center().x - size.x / 2.0, area.top());
    let state = &mut app.settings.keyboard.visual;
    let (map, modifiers) = (state.map, state.modifiers);
    for row in ROWS {
        let mut x = row.x;
        for part in row.parts {
            let (cells, kind) = match *part {
                Part::Key(_, _, cells) | Part::Modifier(_, _, cells) | Part::Dead(_, cells) | Part::Gap(cells) => {
                    (cells, *part)
                }
            };
            let left = origin.x + x * pitch;
            let rect = Rect::from_min_size(pos2(left, origin.y + row.y * pitch), vec2(cells * pitch - KEY_GAP, unit));
            x += cells;
            match kind {
                Part::Gap(_) => {}
                Part::Dead(label, _) => paint_cap(ui, rect, label, CapLook::Dead),
                Part::Modifier(modifier, label, _) => {
                    let is_picked = match modifier {
                        Mod::Ctrl => modifiers.command,
                        Mod::Alt => modifiers.alt,
                        Mod::Shift => modifiers.shift,
                    };
                    let id = ui.scope_id().with(("fc-visual-modifier", row.y as u32, rect.left() as u32));
                    let response = ui.interact(rect, id, Sense::click());
                    paint_cap(ui, rect, label, if is_picked { CapLook::Picked } else { CapLook::Plain });
                    if response.clicked() {
                        let picked = &mut state.modifiers;
                        match modifier {
                            Mod::Ctrl => picked.command = !picked.command,
                            Mod::Alt => picked.alt = !picked.alt,
                            Mod::Shift => picked.shift = !picked.shift,
                        }
                    }
                }
                Part::Key(key, label, _) => {
                    let name = label.unwrap_or_else(|| chord::key_cap(key, look.layout));
                    let usage = use_of(keys, key, modifiers, map);
                    let is_selected = state.selected == Some(key);
                    let id = ui.scope_id().with(("fc-visual-key", key));
                    let response = ui.interact(rect, id, Sense::click());
                    paint_cap(ui, rect, name, CapLook::Key { usage, is_selected });
                    if response.clicked() {
                        state.selected = if is_selected { None } else { Some(key) };
                        state.query.clear();
                    }
                    let tip = key_tooltip(keys, key, map, look);
                    response.on_hover_cursor(egui::CursorIcon::PointingHand).tooltip(&tip);
                }
            }
        }
    }
}

/// What hovering a key says: every combination on it and what it runs.
fn key_tooltip(keys: &UserKeys, key: Key, map: MapChoice, look: Look) -> String {
    let combos = combos_of(keys, key, map);
    if combos.is_empty() {
        return format!("{}: free", chord::key_cap(key, look.layout));
    }
    let lines: Vec<String> = combos
        .iter()
        .map(|(chord, entry)| format!("{}  {}", chord::display_label(chord, look), tr(entry.name)))
        .collect();
    lines.join("\n")
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CapLook {
    Key { usage: Use, is_selected: bool },
    /// A modifier key that is not picked.
    Plain,
    /// A modifier key that is picked.
    Picked,
    /// A key no shortcut can use.
    Dead,
}

fn paint_cap(ui: &Ui, rect: Rect, label: &str, look: CapLook) {
    let painter = ui.painter();
    let radius = theme::RADIUS_SM;
    let (fill, stroke, text_color, selected) = match look {
        CapLook::Key { usage, is_selected } => {
            let (fill, stroke) = match usage {
                Use::Free { .. } => (theme::bg_input(), Stroke::new(1.0, theme::border())),
                Use::Everywhere => (theme::accent().gamma_multiply(TINT), Stroke::new(1.0, theme::accent())),
                Use::Panel => (theme::bg_input(), Stroke::new(1.5, theme::accent())),
            };
            (fill, stroke, theme::text_primary(), is_selected)
        }
        CapLook::Plain => (theme::bg_hover(), Stroke::new(1.0, theme::border()), theme::text_secondary(), false),
        CapLook::Picked => (theme::accent(), Stroke::new(1.0, theme::accent()), egui::Color32::WHITE, false),
        CapLook::Dead => (theme::bg_hover(), Stroke::NONE, theme::text_tertiary(), false),
    };
    painter.rect_filled(rect, radius, fill);
    if stroke != Stroke::NONE {
        painter.rect_stroke(rect, radius, stroke, StrokeKind::Inside);
    }
    if selected {
        painter.rect_stroke(rect, radius, Stroke::new(2.0, theme::text_primary()), StrokeKind::Inside);
    }
    let font = theme::medium(theme::UI_XS);
    let clip = painter.with_clip_rect(rect);
    clip.text(rect.center(), Align2::CENTER_CENTER, label, font, text_color);
    if matches!(look, CapLook::Key { usage: Use::Free { has_others: true }, .. }) {
        painter.circle_filled(pos2(rect.right() - DOT - 2.0, rect.top() + DOT + 2.0), DOT, theme::accent());
    }
}

/// What the colours mean.
fn legend(ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = SECTION_GAP;
        let entries = [
            ("Free", CapLook::Key { usage: Use::Free { has_others: false }, is_selected: false }),
            ("App or mode shortcut", CapLook::Key { usage: Use::Everywhere, is_selected: false }),
            ("Only in a panel", CapLook::Key { usage: Use::Panel, is_selected: false }),
            ("Free here, used with other modifiers", CapLook::Key { usage: Use::Free { has_others: true }, is_selected: false }),
        ];
        for (text, look) in entries {
            let (rect, _) = ui.allocate_exact_size(vec2(LEGEND_SWATCH, LEGEND_SWATCH), Sense::hover());
            paint_cap(ui, rect, "", look);
            ui.label(egui::RichText::new(tr(text)).size(theme::UI_XS).color(theme::text_secondary()));
        }
    });
}

/// What the panel under the keyboard asks the page to do, once the frame is drawn.
enum Action {
    /// Give `entry` one more combination: the picked modifiers and key.
    Assign(&'static Entry, KeyboardShortcut),
    /// Take `chord` away from `entry`.
    Remove(&'static Entry, KeyboardShortcut),
    /// Answer a conflict or a refused key held from an assignment.
    Answer(&'static Entry, RowAction),
}

/// The commands on the picked key, and a search to give the key (with the picked modifiers) another command.
fn key_panel(
    app: &mut FrankApp,
    ui: &mut Ui,
    keys: &UserKeys,
    look: Look,
    (key, modifiers, map): (Key, Modifiers, MapChoice),
    actions: &mut Vec<Action>,
) {
    let target = chord_of(key, modifiers);
    let title = chord::display_label(&target, look);
    ui.label(egui::RichText::new(title).size(theme::UI_SM).strong().color(theme::text_primary()));
    ui.add_space(4.0);
    let combos = combos_of(keys, key, map);
    if combos.is_empty() {
        let hint = "No shortcut uses this key in this map.";
        ui.label(egui::RichText::new(hint).size(theme::UI_XS).color(theme::text_secondary()));
    }
    for (chord, entry) in combos {
        ui.horizontal(|ui| {
            let name = format!("{}  {}", chord::display_label(&chord, look), tr(entry.name));
            ui.label(egui::RichText::new(name).size(theme::UI_SM).color(theme::text_primary()));
            let scope = match entry.level {
                Level::Panel(panels) => panels.iter().map(|panel| panel.label()).collect::<Vec<_>>().join(" or "),
                Level::App | Level::Mode => tr("Everywhere").to_owned(),
            };
            ui.label(egui::RichText::new(scope).size(theme::UI_XS).color(theme::text_secondary()));
            if entry.can_change()
                && widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, "Remove").clicked()
            {
                actions.push(Action::Remove(entry, chord));
            }
        });
    }
    ui.add_space(SECTION_GAP);
    let heading = format!("Give {} a command", chord::display_label(&target, look));
    ui.label(egui::RichText::new(heading).size(theme::UI_SM).strong().color(theme::text_primary()));
    ui.add_space(4.0);
    let query = &mut app.settings.keyboard.visual.query;
    widgets::Input::search(query).hint("Search commands").id_salt("fc-visual-assign").show(ui);
    let words = query.trim().to_lowercase();
    if words.is_empty() {
        return;
    }
    let picks = catalog::entries()
        .iter()
        .filter(|entry| map.has(entry) && entry.can_change() && picks_match(entry, &words))
        .take(MAX_PICKS);
    for entry in picks {
        ui.horizontal(|ui| {
            let group = format!("{}  ·  {}", tr(entry.name), tr(entry.group.label()));
            ui.label(egui::RichText::new(group).size(theme::UI_SM).color(theme::text_primary()));
            if widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, "Use here").clicked() {
                actions.push(Action::Assign(entry, target));
            }
        });
    }
}

fn picks_match(entry: &Entry, words: &str) -> bool {
    entry.name.to_lowercase().contains(words) || entry.group.label().to_lowercase().contains(words)
}

/// The line about a key an assignment couldn't take: the system keeps it, or another command has it.
fn refusal_line(app: &mut FrankApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    let state = &app.settings.keyboard;
    let look = Look::current();
    if let Some(refusal) = state.refusal {
        let Some(entry) = catalog::entry(refusal.id) else { return };
        let message = format!("{} is kept by the operating system, which {}.", chord::display_label(&refusal.chord, look), refusal.reason);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(message).size(theme::UI_XS).color(theme::danger()));
            if widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, "Cancel").clicked() {
                actions.push(Action::Answer(entry, RowAction::CancelConflict));
            }
        });
    }
    if let Some(conflict) = state.conflict {
        let Some(entry) = catalog::entry(conflict.id) else { return };
        let message = format!(
            "{} is already {}.",
            chord::display_label(&conflict.chord, look),
            tr(conflict.other.name)
        );
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(message).size(theme::UI_XS).color(theme::danger()));
            if conflict.other.can_change()
                && widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, "Use for the new command").clicked()
            {
                actions.push(Action::Answer(entry, RowAction::TakeKeys));
            }
            if widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, "Cancel").clicked() {
                actions.push(Action::Answer(entry, RowAction::CancelConflict));
            }
        });
    }
}

fn run(app: &mut FrankApp, action: Action) {
    match action {
        Action::Assign(entry, chord) => start_assigning(&mut app.settings.keyboard, entry, chord),
        Action::Remove(entry, chord) => remove(app, entry, chord),
        Action::Answer(entry, answer) => super::run_action(app, entry, answer),
    }
}

/// Hands `chord` to the row-recording path as if it had just been pressed for `entry`: it adds a combination, and
/// a taken or kept key becomes the conflict or the refusal the list shows (answered by [`refusal_line`] here).
fn start_assigning(state: &mut KeyboardState, entry: &'static Entry, chord: KeyboardShortcut) {
    state.conflict = None;
    state.refusal = None;
    state.recording = Some(entry.id);
    state.recorded = Some(chord);
    state.recorded_is_double = false;
    // Already waited: there is no second press to expect.
    state.recorded_at = f64::NEG_INFINITY;
    state.adds_keys = true;
}

fn remove(app: &mut FrankApp, entry: &'static Entry, chord: KeyboardShortcut) {
    let saved = UserKeys::saved(&crate::prefs::get());
    let gone = chord::normalized_chord(chord);
    let kept: Vec<chord::Press> =
        saved.presses_of(entry).into_iter().filter(|press| chord::normalized_chord(press.chord) != gone || press.is_double).collect();
    super::super::apply(app, &super::keys_set(&[(entry, super::presses_labels(&kept))]));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shortcuts::user_set::UserKeys;

    fn chord_for(text: &str) -> KeyboardShortcut {
        chord::parse(text).unwrap()
    }

    #[test]
    fn a_key_is_coloured_by_what_the_picked_modifiers_do() {
        let keys = UserKeys::default();
        // Ctrl+K opens the composition settings: a mode shortcut. K alone goes to the next key: also the mode's.
        assert_eq!(use_of(&keys, Key::K, Modifiers::COMMAND, MapChoice::Motion), Use::Everywhere);
        // `=` zooms the time: a Timeline shortcut, so it only works in that panel.
        assert_eq!(use_of(&keys, Key::Equals, Modifiers::NONE, MapChoice::Motion), Use::Panel);
        // Alt+Q does nothing, but Q alone is the shape tool: a dot says other modifiers do something.
        assert_eq!(use_of(&keys, Key::Q, Modifiers::ALT, MapChoice::Motion), Use::Free { has_others: true });
        assert_eq!(use_of(&keys, Key::F12, Modifiers::NONE, MapChoice::Motion), Use::Free { has_others: false });
    }

    #[test]
    fn the_two_maps_colour_the_same_key_for_what_each_runs() {
        let keys = UserKeys::default();
        // P reveals the position in Motion and is the pen in Design; Ctrl+K searches in Draft (no Motion key).
        let motion = entries_on(&keys, chord_for("P"), MapChoice::Motion);
        assert!(motion.iter().any(|entry| entry.id == "motion.reveal_position"));
        let board = entries_on(&keys, chord_for("P"), MapChoice::Board);
        assert!(board.iter().all(|entry| !entry.id.starts_with("motion.")));
        assert!(board.iter().any(|entry| entry.id == "tool.pen"), "{:?}", board.iter().map(|e| e.id).collect::<Vec<_>>());
    }

    #[test]
    fn a_shortcut_turned_off_or_moved_leaves_its_old_key_grey() {
        let mut prefs =
            crate::prefs::Prefs { shortcut_set: fc_core::remote::ShortcutSet::Custom, ..Default::default() };
        prefs.custom_shortcuts.insert("motion.show_playhead".to_owned(), vec!["Ctrl+Alt+D".to_owned()]);
        prefs.shortcuts_off.insert("motion.tool_zoom".to_owned());
        let keys = UserKeys::in_use(&prefs);
        assert_eq!(use_of(&keys, Key::D, Modifiers::NONE, MapChoice::Motion), Use::Free { has_others: true });
        assert_eq!(use_of(&keys, Key::D, Modifiers::COMMAND | Modifiers::ALT, MapChoice::Motion), Use::Panel);
        assert_eq!(use_of(&keys, Key::Z, Modifiers::NONE, MapChoice::Motion), Use::Free { has_others: true });
    }

    #[test]
    fn a_keys_combinations_list_the_fewest_modifiers_first() {
        let keys = UserKeys::default();
        let combos = combos_of(&keys, Key::K, MapChoice::Motion);
        let labels: Vec<String> = combos.iter().map(|(chord, _)| chord::label(chord)).collect();
        assert_eq!(labels.first().map(String::as_str), Some("K"));
        assert!(labels.iter().any(|label| label == "Ctrl+K"));
        let weights: Vec<usize> = labels.iter().map(|label| label.matches('+').count()).collect();
        assert!(weights.windows(2).all(|pair| pair[0] <= pair[1]), "{labels:?}");
    }

    #[test]
    fn every_key_of_the_keyboard_is_drawn_once_and_a_row_fits_the_width() {
        let mut seen = std::collections::HashSet::new();
        for row in ROWS {
            let width: f32 = row
                .parts
                .iter()
                .map(|part| match part {
                    Part::Key(_, _, w) | Part::Modifier(_, _, w) | Part::Dead(_, w) | Part::Gap(w) => *w,
                })
                .sum();
            assert!(row.x + width <= KEYBOARD_UNITS + 0.001, "a row is {width} wide at {}", row.x);
            for part in row.parts {
                if let Part::Key(key, _, _) = part {
                    assert!(seen.insert(*key), "{key:?} is drawn twice");
                }
            }
        }
        assert!(row_main_width(0) <= 15.001 && (row_main_width(1) - 15.0).abs() < 0.001);
    }

    fn row_main_width(index: usize) -> f32 {
        ROWS[index]
            .parts
            .iter()
            .map(|part| match part {
                Part::Key(_, _, w) | Part::Modifier(_, _, w) | Part::Dead(_, w) | Part::Gap(w) => *w,
            })
            .sum()
    }
}

//! Keyboard shortcuts. Each area keeps its own list of bindings next to the code they run
//! (`pub const BINDINGS: &[Binding]` in its module); this file only joins the lists and matches keys.
//!
//! The app calls [`handle`] once per frame, before any widget runs, so consumed shortcuts never reach a widget.
//! To add a shortcut: add a [`Binding`] line to your area's `BINDINGS` (or start that list and add it to [`AREAS`]),
//! with a new stable `id` (`<area>.<action>`, never renamed or reused: the user's set names shortcuts by it), the
//! `name` Settings › Keyboard shortcuts lists and its [`Group`]. A binding's `run` is a plain `fn(&mut FrankApp)`, so
//! there is no central enum of actions to edit. The tools' one-key shortcuts come from `tool::TOOLS`; their ids
//! and names are in `catalog::tool_id_and_name`.
//!
//! The user can give any shortcut other keys or turn it off (MO27.1, `user_set.rs`); [`handle`] reads their set
//! from the preferences. A shortcut that is off doesn't consume its keys, so they reach the widgets.
//!
//! Consumed combinations match their modifiers exactly: Ctrl+Z never fires on Ctrl+Shift+Z, so the order of the
//! lists doesn't decide which one wins. Bindings that fire in the same frame run tool keys first, then the areas
//! in [`AREAS`] order, then each list in its own order.
//!
//! Every binding is a UI action that ends in a `Command` (or a view change), so MCP parity is kept by the
//! functions the bindings call, not by this file. Changing the keys themselves is `prefs_set`.

pub mod catalog;
pub mod chord;
pub mod user_set;

use crate::app::FrankApp;
use crate::motion::focus::MotionPanel;
use crate::tool::{TOOLS, ToolInfo};
use crate::{app, boards, breadcrumb, canvas, clipboard, dashboard};
use eframe::egui::{self, Key, KeyboardShortcut, Modifiers};
use fc_core::remote::KeyboardLayout;
use std::sync::OnceLock;
use user_set::UserKeys;

/// The keys that fire a binding by default. A user's own keys for it always match their modifiers exactly, and
/// are consumed when the default keys are.
#[derive(Clone, Copy, Debug)]
pub enum Keys {
    /// Any of these combinations, with exactly these modifiers. Consumed from the input, so widgets (text fields)
    /// never see them.
    Consume(&'static [KeyboardShortcut]),
    /// Any of these keys, whatever modifiers are held. Not consumed.
    Pressed(&'static [Key]),
    /// Any of these keys while Shift is held (other modifiers are ignored). Not consumed. Several keys for one
    /// action: Shift+1 reads as `!` on some layouts.
    Shift(&'static [Key]),
    /// The key with no modifier held. Not consumed.
    #[expect(dead_code, reason = "for one-key shortcuts of phase 2 areas; tool keys come from `tool::TOOLS`")]
    Plain(Key),
    /// Any of these combinations, with exactly these modifiers. Not consumed, so a text field that has the keyboard
    /// still gets them (arrows, Ctrl+A, Shift+Enter); pair it with `Scope::Canvas`.
    Exact(&'static [KeyboardShortcut]),
    /// A character typed rather than a key pressed: `*` from the numeric keypad has no key of its own, so it only
    /// arrives as text. Not consumed. The chord is what Settings lists and what the user's own keys replace
    /// (a typed character can't be recorded as a chord).
    Typed(&'static str, KeyboardShortcut),
    /// Keys that count while they are held down (the Hand's Space): never fired as a press. The code that asks reads
    /// them with [`is_held`]; Settings lists and rebinds them like any shortcut.
    Held(&'static [KeyboardShortcut]),
}

impl Keys {
    /// Whether a press of these keys is taken out of the input.
    fn is_consumed(self) -> bool {
        matches!(self, Keys::Consume(_))
    }
}

/// When a binding may fire. A binding that may not fire is also not consumed, so the focused widget still gets its
/// keys (a text field keeps its own Ctrl+Z).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// Also while a text field has the keyboard.
    Always,
    /// While no text field has the keyboard, also over a window that covers the canvas (page editor, dashboard).
    App,
    /// Only while no text field has the keyboard and nothing covers the canvas, so neither typing nor keys meant for
    /// the page editor, the dashboard, the image viewer or a prompt act on the board under them.
    Canvas,
    /// Only on an uncovered Design canvas with no text field focused.
    DesignCanvas,
}

impl Scope {
    fn may_fire(self, keyboard: Keyboard) -> bool {
        match self {
            Scope::Always => true,
            Scope::App => !keyboard.is_typing,
            Scope::Canvas => !keyboard.is_typing && !keyboard.is_canvas_covered,
            Scope::DesignCanvas => Scope::Canvas.may_fire(keyboard) && keyboard.is_design,
        }
    }
}

/// The groups of Settings › Keyboard shortcuts, in the order it lists them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Group {
    Tools,
    Edit,
    View,
    Boards,
    App,
    /// Draft only: making cards and moving them.
    Draft,
    Design,
    MotionPlayback,
    MotionTools,
    MotionViewer,
    MotionTimeline,
    MotionProperties,
    MotionKeyframes,
    MotionAnimation,
    MotionLayers,
    MotionCompositions,
}

impl Group {
    /// The group's title in the list.
    pub fn label(self) -> &'static str {
        match self {
            Group::Tools => "Tools",
            Group::Edit => "Edit",
            Group::View => "View",
            Group::Boards => "Boards",
            Group::App => "App",
            Group::Draft => "Draft",
            Group::Design => "Design",
            Group::MotionPlayback => "Motion · Playback",
            Group::MotionTools => "Motion · Tools",
            Group::MotionViewer => "Motion · Viewer",
            Group::MotionTimeline => "Motion · Timeline",
            Group::MotionProperties => "Motion · Properties",
            Group::MotionKeyframes => "Motion · Keyframes",
            Group::MotionAnimation => "Motion · Animation",
            Group::MotionLayers => "Motion · Layers",
            Group::MotionCompositions => "Motion · Compositions",
        }
    }
}

/// Who has the keyboard this frame.
#[derive(Clone, Copy, Debug, Default)]
struct Keyboard {
    is_design: bool,
    layout: KeyboardLayout,
    /// A text field has it, or typing on a selected note just started editing it.
    is_typing: bool,
    /// A window over the canvas has it (page editor, dashboard, image viewer, URL prompt, eyedropper).
    is_canvas_covered: bool,
    /// The Motion panel with the keyboard focus; `None` outside Motion and before a click (MO27.1.3).
    focus: Option<MotionPanel>,
}

#[derive(Clone, Copy, Debug)]
pub struct Binding {
    /// Stable id: the user's set and `prefs_set` name the shortcut by it. Never renamed or reused.
    pub id: &'static str,
    /// What it does, as Settings › Keyboard shortcuts lists it ("Duplicate").
    pub name: &'static str,
    pub group: Group,
    pub keys: Keys,
    pub scope: Scope,
    pub run: fn(&mut FrankApp),
}

/// Every area's bindings on Draft and Design boards. A new area adds its list here once.
pub(crate) const AREAS: &[&[Binding]] = &[
    crate::design::overlay::BINDINGS,
    app::BINDINGS,
    clipboard::BINDINGS,
    breadcrumb::BINDINGS,
    canvas::BINDINGS,
    canvas::SELECTION_BINDINGS,
    boards::BINDINGS,
    dashboard::BINDINGS,
    crate::search::BINDINGS,
    crate::versions::BINDINGS,
    crate::my_tasks::BINDINGS,
    crate::topbar::BINDINGS,
    crate::present::BINDINGS,
    crate::prefs_window::BINDINGS,
    crate::settings::BINDINGS,
    crate::design::BINDINGS,
    crate::design::groups::BINDINGS,
    crate::design::components::BINDINGS,
    crate::design::keys::BINDINGS,
    crate::design::figma_keys::BINDINGS,
    crate::design::actions::BINDINGS,
    crate::design::code_export::BINDINGS,
];

/// The bindings while Motion is on: its own map (After Effects' keys), plus save, undo, redo, the top bar's and
/// the shortcuts list's.
pub(crate) const MOTION_AREAS: &[&[Binding]] =
    &[app::BINDINGS, crate::topbar::BINDINGS, crate::prefs_window::BINDINGS, crate::motion::keys::BINDINGS, crate::motion::view_aids::BINDINGS];

/// The shortcut `key` with the platform's command key (Ctrl, or ⌘ on a Mac).
pub const fn command(key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(Modifiers::COMMAND, key)
}

/// The shortcut `key` with the command key and Shift.
pub const fn command_shift(key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), key)
}

/// Runs the tools and bindings whose keys were pressed this frame.
pub fn handle(app: &mut FrankApp, ctx: &egui::Context) {
    // Settings › Keyboard shortcuts is recording new keys: every key goes to it and no shortcut fires.
    let is_shortcuts_page_open =
        crate::settings::is_open(app) && app.settings.section == crate::settings::Section::Keyboard;
    if app.settings.keyboard.capture_keys(ctx, is_shortcuts_page_open) {
        return;
    }
    let is_canvas_covered = is_canvas_covered(app, ctx) || is_escape_for_popup(ctx);
    if canvas::keyboard::handle_marquee(app, ctx, is_canvas_covered) {
        return;
    }
    // Typing a letter on a selected note starts editing it (DR5.1.1) instead of picking a tool.
    let is_typing =
        ctx.egui_wants_keyboard_input() || (!is_canvas_covered && canvas::start_typing_on_selection(app, ctx));
    let is_motion = crate::motion::is_active(app);
    if is_motion {
        crate::motion::focus::follow_clicks(&mut app.motion_ui, ctx);
        // Ctrl+C and Ctrl+V aren't key presses in egui (`take_clipboard_events`), so they are read before the
        // idle-frame return below.
        if !ctx.egui_wants_keyboard_input() {
            crate::motion::keys::take_clipboard_events(app, ctx);
        }
    }
    // Nothing can fire in a frame where no key went down, so idle frames read no preferences and build no lists.
    if !has_key_or_text_press(ctx) {
        return;
    }
    let prefs = crate::prefs::get();
    let user = UserKeys::in_use(&prefs);
    let layout = prefs.keyboard_layout;
    let is_design = crate::design::is_design_board(app);
    let keyboard = Keyboard { is_typing, is_canvas_covered, is_design, layout, focus: None };
    let doubled = double_presses(ctx, layout, prefs.double_press_ms);
    // Motion has its own map (After Effects' keys); only save, undo, redo and the top bar's stay.
    if is_motion {
        let focus = app.motion_ui.focus.focused();
        let keyboard = Keyboard { is_typing: ctx.egui_wants_keyboard_input(), layout, focus, ..Default::default() };
        for binding in fired_bindings(ctx, motion_bindings(), keyboard, &user, &doubled) {
            (binding.run)(app);
        }
        return;
    }
    if Scope::Canvas.may_fire(keyboard) {
        // Several tool keys in one frame: the last tool in the table wins.
        let picked = ctx.input(|input| TOOLS.iter().rev().find(|info| is_tool_key_pressed(input, info, &user, layout)));
        if let Some(info) = picked {
            crate::tool::press_key(app, ctx, info.tool);
        }
    }
    let navigation_before = navigation_presses(ctx);
    let fired = fired_bindings(ctx, bindings(), keyboard, &user, &doubled);
    // A key a Design shortcut took (Tab picks the next layer) must not also move egui's focus into a widget, which
    // would then own the arrows and every later key. On a Draft board Tab keeps moving through the widgets.
    if is_design && navigation_presses(ctx) < navigation_before {
        ctx.memory_mut(|memory| memory.move_focus(egui::FocusDirection::None));
    }
    for binding in fired {
        (binding.run)(app);
    }
}

/// How many presses of the keys egui moves its focus with (Tab and the arrows, without Ctrl or Alt) are still in
/// this frame's input. Fewer after the shortcuts ran means one of them was consumed.
fn navigation_presses(ctx: &egui::Context) -> usize {
    let is_navigation = |event: &egui::Event| match event {
        egui::Event::Key { key, pressed: true, modifiers, .. } => {
            let is_key = matches!(key, Key::Tab | Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight);
            is_key && !modifiers.command && !modifiers.alt
        }
        _ => false,
    };
    ctx.input(|input| input.events.iter().filter(|event| is_navigation(event)).count())
}

/// Whether a key went down or a character was typed this frame (`*` on the numeric keypad is only a character).
fn has_key_or_text_press(ctx: &egui::Context) -> bool {
    let is_press = |event: &egui::Event| matches!(event, egui::Event::Key { pressed: true, .. } | egui::Event::Text(_));
    ctx.input(|input| input.events.iter().any(is_press))
}

/// Whether the keys of the held shortcut `id` (the Hand's Space) are down now: any of the user's keys for it, each
/// with the modifiers it names held (more may be held too, as Space+Shift still pans).
pub fn is_held(input: &egui::InputState, id: &str) -> bool {
    let chords = crate::prefs::with(|prefs| UserKeys::chords_in_use(prefs, id));
    is_any_held(input, &chords)
}

/// Whether any of `chords` is down: its key, and each modifier it names.
fn is_any_held(input: &egui::InputState, chords: &[KeyboardShortcut]) -> bool {
    let held = chord::normalized(input.modifiers);
    chords.iter().any(|chord| {
        let needs = chord.modifiers;
        let has_modifiers =
            (!needs.command || held.command) && (!needs.alt || held.alt) && (!needs.shift || held.shift);
        has_modifiers && input.key_down(chord.logical_key)
    })
}

/// The keys of the shortcut `id` in the set in use, as a menu or tooltip shows them ("Ctrl+Shift+C"; the first
/// combination when it has several). Empty when it has none or is off (MO27.1.9).
pub fn hint(id: &str) -> String {
    crate::prefs::with(|prefs| hint_in(prefs, id))
}

/// [`hint`] for the set in `prefs`.
fn hint_in(prefs: &crate::prefs::Prefs, id: &str) -> String {
    let presses = UserKeys::presses_in_use(prefs, id);
    // A typed character reads as itself while it has its default keys (`*`, not Shift+8).
    let has_default_keys = UserKeys::has_default_keys(prefs, id);
    let typed = catalog::entry(id).and_then(|entry| entry.typed).filter(|_| has_default_keys && !presses.is_empty());
    let look = chord::Look::of(prefs);
    match (typed, presses.first()) {
        (Some(text), _) => text.to_owned(),
        // Ctrl and Alt read Cmd and Option on a Mac, and a Spanish keyboard's keys read as it prints them (MO27.1.10, 11).
        (None, Some(press)) => {
            let label = chord::display_label(&press.chord, look);
            if press.is_double { format!("{label} {label}") } else { label }
        }
        (None, None) => String::new(),
    }
}

/// `name` with its keys in brackets, `Text (Ctrl+T)`; just `name` when the shortcut has none.
pub fn with_hint(name: &str, id: &str) -> String {
    let keys = hint(id);
    if keys.is_empty() { name.to_owned() } else { format!("{name} ({keys})") }
}

/// Whether the keys that pick `info`'s tool were pressed: its own key with no modifier, or the user's keys for it.
fn is_tool_key_pressed(input: &egui::InputState, info: &ToolInfo, user: &UserKeys, layout: KeyboardLayout) -> bool {
    let (id, _) = catalog::tool_id_and_name(info.tool);
    if !user.is_on(id) {
        return false;
    }
    match user.custom(id) {
        Some(chords) => chords.iter().any(|chord| is_exact_press(input, chord, layout)),
        None => is_exact_press(input, &info.shortcut(), layout),
    }
}

/// Whether `chord` went down with exactly its modifiers.
fn is_exact_press(input: &egui::InputState, chord: &KeyboardShortcut, layout: KeyboardLayout) -> bool {
    input.modifiers.matches_exact(chord.modifiers) && key_pressed(input, chord.logical_key, layout)
}

pub(crate) fn shortcut_key(key: Key, physical_key: Option<Key>, layout: KeyboardLayout) -> Key {
    if layout.is_physical() { physical_key.unwrap_or(key) } else { key }
}

fn key_pressed(input: &egui::InputState, wanted: Key, layout: KeyboardLayout) -> bool {
    input.events.iter().any(|event| {
        matches!(
            event,
            egui::Event::Key { key, physical_key, pressed: true, .. }
                if shortcut_key(*key, *physical_key, layout) == wanted
        )
    })
}

/// Whether Escape went down while a popup (a menu, a flyout, a dropdown) is open. The popup closes on that press
/// (egui reads it later in the frame, after the shortcuts), so the canvas's Escape, which would also clear the
/// selection and go back to the Select tool, waits for the next press.
fn is_escape_for_popup(ctx: &egui::Context) -> bool {
    ctx.input(|input| input.key_pressed(Key::Escape)) && egui::Popup::is_any_open(ctx)
}

/// Whether a window over the canvas, or a card open for editing (a table, a kanban, a to-do list), owns the keys
/// this frame, so canvas keys (Delete, arrows, Escape, tool keys) must not act on the board or the selection.
fn is_canvas_covered(app: &FrankApp, ctx: &egui::Context) -> bool {
    app.dashboard_ui.is_open
        || crate::onboarding::covers_window(app)
        || crate::my_tasks::is_open(app)
        || app.canvas.editing.is_some()
        || crate::page_editor::is_open(app)
        || crate::image_viewer::is_open(app)
        || crate::web::has_prompt(app)
        || crate::search::covers_canvas(app)
        || crate::swatch_font::eyedropper::is_picking(ctx)
        || crate::canvas::cards::is_details_open(ctx)
        || crate::topbar::covers_canvas(app)
        || crate::present::is_locked(app)
        || crate::motion::lightbox::is_open(app)
        || crate::settings::is_open(app)
}

/// Every area's bindings, in [`AREAS`] order. Joined once: the lists are constants, so a key press needs no new
/// `Vec`.
pub fn bindings() -> &'static [Binding] {
    static JOINED: OnceLock<Vec<Binding>> = OnceLock::new();
    JOINED.get_or_init(|| AREAS.iter().flat_map(|area| area.iter().copied()).collect())
}

/// Motion's bindings, in [`MOTION_AREAS`] order, joined once like [`bindings`].
fn motion_bindings() -> &'static [Binding] {
    static JOINED: OnceLock<Vec<Binding>> = OnceLock::new();
    JOINED.get_or_init(|| MOTION_AREAS.iter().flat_map(|area| area.iter().copied()).collect())
}

/// The bindings whose keys fired and whose scope lets them run, in list order. Consuming bindings are checked
/// first, so a consumed combination (Ctrl+S) can't also fire a plain key (S) further down the list. A binding that
/// may not run, or that the user turned off, leaves its keys in the input for the widget that has the keyboard.
///
/// A Motion panel's bindings are checked before the app's and the mode's while that panel has the focus, so a panel
/// key the user put on an app or mode key takes it over, as the warning in Settings says (MO27.1.3). A double press
/// the user gave a binding (`doubled` holds the chords pressed twice this frame) is taken before any single press,
/// so the second press of "U U" doesn't also fire a plain U.
fn fired_bindings(
    ctx: &egui::Context,
    bindings: &[Binding],
    keyboard: Keyboard,
    user: &UserKeys,
    doubled: &[KeyboardShortcut],
) -> Vec<Binding> {
    let may_run = |binding: &Binding| {
        binding.scope.may_fire(keyboard) && user.is_on(binding.id) && is_in_focused_panel(binding.id, keyboard.focus)
    };
    let layout = keyboard.layout;
    let mut has_fired = vec![false; bindings.len()];
    let mut order: Vec<usize> = (0..bindings.len()).collect();
    if keyboard.focus.is_some() {
        // Stable: panel bindings first, each group in list order.
        order.sort_by_key(|&index| !is_panel_binding(bindings[index].id));
    }
    ctx.input_mut(|input| {
        if !doubled.is_empty() {
            for &index in &order {
                let binding = &bindings[index];
                let hit = user.doubles_of(binding.id).iter().find(|chord| doubled.contains(chord));
                let Some(chord) = hit.filter(|_| may_run(binding)) else { continue };
                if binding.keys.is_consumed() {
                    consume_exact(input, chord, layout);
                }
                has_fired[index] = true;
            }
        }
        for &index in &order {
            let binding = &bindings[index];
            if !binding.keys.is_consumed() || !may_run(binding) {
                continue;
            }
            let chords = user.custom(binding.id).unwrap_or(match binding.keys {
                Keys::Consume(shortcuts) => shortcuts,
                _ => &[],
            });
            if chords.iter().any(|chord| consume_exact(input, chord, layout)) {
                has_fired[index] = true;
            }
        }
    });
    ctx.input(|input| {
        for (index, binding) in bindings.iter().enumerate() {
            if binding.keys.is_consumed() || !may_run(binding) {
                continue;
            }
            if let Some(chords) = user.custom(binding.id) {
                has_fired[index] |= chords.iter().any(|chord| is_exact_press(input, chord, layout));
                continue;
            }
            has_fired[index] |= match binding.keys {
                Keys::Consume(_) => false,
                Keys::Pressed(keys) => keys.iter().any(|key| key_pressed(input, *key, layout)),
                Keys::Shift(keys) => input.modifiers.shift && keys.iter().any(|key| key_pressed(input, *key, layout)),
                Keys::Plain(key) => input.modifiers.is_none() && key_pressed(input, key, layout),
                Keys::Exact(shortcuts) => shortcuts.iter().any(|shortcut| is_exact_press(input, shortcut, layout)),
                Keys::Typed(text, _) => {
                    input.events.iter().any(|event| matches!(event, egui::Event::Text(typed) if typed == text))
                }
                Keys::Held(_) => false,
            };
        }
    });
    bindings.iter().zip(has_fired).filter(|(_, fired)| *fired).map(|(binding, _)| *binding).collect()
}

/// Whether the binding `id` belongs to a Motion panel (MO27.1.3's most specific level).
fn is_panel_binding(id: &str) -> bool {
    matches!(catalog::entry(id).map(|entry| entry.level), Some(catalog::Level::Panel(_)))
}

/// The chords that went down twice in a row within `window_ms` (MO27.1.8): a key pressed, and the same one pressed
/// again before any other key and before the window ran out. A third press starts over. Key repeats don't count.
/// The last press is kept between frames in egui's memory, so the check reads the input's own clock.
fn double_presses(ctx: &egui::Context, layout: KeyboardLayout, window_ms: u32) -> Vec<KeyboardShortcut> {
    let (now, presses) = ctx.input(|input| {
        let presses: Vec<KeyboardShortcut> = input
            .events
            .iter()
            .filter_map(|event| match event {
                egui::Event::Key { key, physical_key, modifiers, pressed: true, repeat: false } => {
                    Some(KeyboardShortcut::new(chord::normalized(*modifiers), shortcut_key(*key, *physical_key, layout)))
                }
                _ => None,
            })
            .collect();
        (input.time, presses)
    });
    if presses.is_empty() {
        return Vec::new();
    }
    // egui may run a frame's code twice (a second pass): the same frame must answer the same, not see its own
    // presses as the second of a double press.
    let frame = ctx.cumulative_frame_nr();
    let kept = LAST_PRESS.with(|kept| kept.borrow().clone());
    if kept.frame == Some(frame) {
        return kept.doubled;
    }
    let mut last = kept.last;
    let mut doubled = Vec::new();
    for chord in presses {
        match last {
            Some((previous, at)) if previous == chord && (now - at) * 1000.0 <= f64::from(window_ms) => {
                doubled.push(chord);
                last = None;
            }
            _ => last = Some((chord, now)),
        }
    }
    LAST_PRESS.with(|kept| *kept.borrow_mut() = LastPress { last, frame: Some(frame), doubled: doubled.clone() });
    doubled
}

thread_local! {
    // The app's UI runs on one thread, so the last press lives there (egui's temporary data didn't keep it
    // between frames in the tests).
    static LAST_PRESS: std::cell::RefCell<LastPress> = std::cell::RefCell::new(LastPress::default());
}

/// What [`double_presses`] keeps between frames: the last press, and the answer of the frame it was last asked in.
#[derive(Clone, Default)]
struct LastPress {
    last: Option<(KeyboardShortcut, f64)>,
    frame: Option<u64>,
    doubled: Vec<KeyboardShortcut>,
}

/// Whether the panel with the focus may run the shortcut `id`: a shortcut of the app or of the mode always may; one
/// of a panel only when that panel has the focus, or none has it yet (MO27.1.3).
fn is_in_focused_panel(id: &str, focus: Option<MotionPanel>) -> bool {
    let Some(focus) = focus else { return true };
    match catalog::entry(id).map(|entry| entry.level) {
        Some(catalog::Level::Panel(panels)) => crate::motion::focus::allows(Some(focus), panels),
        Some(catalog::Level::App | catalog::Level::Mode) | None => true,
    }
}

/// Consumes the presses of `shortcut` whose modifiers match it exactly. egui's `consume_shortcut` ignores extra
/// Shift and Alt, so Ctrl+Z would also take Ctrl+Shift+Z.
fn consume_exact(input: &mut egui::InputState, shortcut: &KeyboardShortcut, layout: KeyboardLayout) -> bool {
    let is_press = |event: &egui::Event| {
        matches!(
            event,
            egui::Event::Key { key, physical_key, modifiers, pressed: true, .. }
                if shortcut_key(*key, *physical_key, layout) == shortcut.logical_key
                    && modifiers.matches_exact(shortcut.modifiers)
        )
    };
    let count_before = input.events.len();
    input.events.retain(|event| !is_press(event));
    input.events.len() < count_before
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tool::Tool;
    use fc_core::{Command, ItemKind, command, v2};

    struct Harness {
        ctx: egui::Context,
        app: FrankApp,
        _dir: std::path::PathBuf,
    }

    impl Harness {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("fc-shortcuts-test-{}-{name}", std::process::id()));
            let app = FrankApp::new(Some(dir.clone()));
            Harness { ctx: egui::Context::default(), app, _dir: dir }
        }

        /// One frame in which `key` goes down with `modifiers` held.
        fn press(&mut self, key: Key, modifiers: Modifiers) {
            let app = &mut self.app;
            let mut output = self.ctx.run_ui(key_press(key, modifiers), |ui| handle(app, ui.ctx()));
            output.textures_delta.clear(); // no renderer in tests
        }
    }

    fn test_binding(id: &'static str, keys: Keys, scope: Scope) -> Binding {
        Binding { id, name: "Test", group: Group::Edit, keys, scope, run: |_| {} }
    }

    fn key_press(key: Key, modifiers: Modifiers) -> egui::RawInput {
        let event = egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
        let events = vec![egui::Event::ModifiersChanged(modifiers), event];
        egui::RawInput { events, ..Default::default() }
    }

    #[test]
    fn a_tool_key_picks_the_tool_and_escape_goes_back_to_select() {
        let mut harness = Harness::new("tools");
        harness.press(Key::N, Modifiers::NONE);
        assert_eq!(harness.app.tool, Tool::Note);
        harness.press(Key::Escape, Modifiers::NONE);
        assert_eq!(harness.app.tool, Tool::Select);
    }

    #[test]
    fn a_tool_key_with_a_modifier_does_not_pick_the_tool() {
        let mut harness = Harness::new("modifier");
        harness.press(Key::N, Modifiers::SHIFT);
        assert_eq!(harness.app.tool, Tool::Select);
    }

    #[test]
    fn command_z_undoes_and_command_shift_z_redoes() {
        let mut harness = Harness::new("undo");
        let board = harness.app.current;
        let before = harness.app.doc.items.len();
        let create = command::ItemCreate {
            board,
            kind: ItemKind::Note { text: "a".into() },
            pos: Some(v2(0.0, 0.0)),
            size: None,
            name: None,
            wall: None,
            index: None,
        };
        harness.app.dispatch(Command::ItemCreate(create)).unwrap();
        harness.app.commit_history();
        harness.press(Key::Z, Modifiers::COMMAND);
        assert_eq!(harness.app.doc.items.len(), before);
        harness.press(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT);
        assert_eq!(harness.app.doc.items.len(), before + 1);
    }

    #[test]
    fn command_shift_z_never_fires_the_command_z_binding_whatever_the_order() {
        let ctx = egui::Context::default();
        const UNDO_KEYS: &[KeyboardShortcut] = &[command(Key::Z)];
        const REDO_KEYS: &[KeyboardShortcut] = &[command_shift(Key::Z)];
        let undo = test_binding("test.undo", Keys::Consume(UNDO_KEYS), Scope::Canvas);
        let redo = test_binding("test.redo", Keys::Consume(REDO_KEYS), Scope::Canvas);
        let mut fired = Vec::new();
        let none = UserKeys::default();
        let input = key_press(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT);
        let mut output = ctx.run_ui(input, |ui| {
            fired = fired_bindings(ui.ctx(), &[undo, redo], Keyboard::default(), &none, &[]);
        });
        output.textures_delta.clear();
        assert_eq!(fired.len(), 1);
        assert!(matches!(fired[0].keys, Keys::Consume(shortcuts) if shortcuts[0].modifiers.shift));
    }

    /// The ids that fire for `key` with `modifiers` on a Design (or Draft) board.
    fn fired_on_board(key: Key, modifiers: Modifiers, is_design: bool) -> Vec<&'static str> {
        let ctx = egui::Context::default();
        let mut ids = Vec::new();
        let keyboard = Keyboard { is_design, ..Default::default() };
        let mut output = ctx.run_ui(key_press(key, modifiers), |ui| {
            ids = fired_bindings(ui.ctx(), bindings(), keyboard, &UserKeys::default(), &[])
                .into_iter()
                .map(|binding| binding.id)
                .collect();
        });
        output.textures_delta.clear();
        ids
    }

    #[test]
    fn ctrl_y_redoes_on_the_design_canvas_and_outlines_has_figmas_key() {
        assert_eq!(fired_on_board(Key::Y, Modifiers::COMMAND, true), ["edit.redo"]);
        assert_eq!(fired_on_board(Key::Y, Modifiers::COMMAND, false), ["edit.redo"]);
        assert_eq!(fired_on_board(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT, true), ["edit.redo"]);
        let outlines = Modifiers::COMMAND | Modifiers::SHIFT;
        assert_eq!(fired_on_board(Key::O, outlines, true), ["design.outlines"]);
        assert!(fired_on_board(Key::O, outlines, false).is_empty(), "outlines are Design's");
        assert_eq!(fired_on_board(Key::O, Modifiers::COMMAND | Modifiers::ALT, true), ["design.outline_stroke"]);
        assert_eq!(fired_on_board(Key::Quote, Modifiers::COMMAND, true), ["design.pixel_grid"]);
        assert!(fired_on_board(Key::Quote, Modifiers::COMMAND, false).is_empty());
    }

    #[test]
    fn figmas_align_distribute_and_stacking_keys_fire_on_the_design_canvas_only() {
        let alt_shift = Modifiers::ALT | Modifiers::SHIFT;
        let command_shift = Modifiers::COMMAND | Modifiers::SHIFT;
        let cases: [(Key, Modifiers, &str); 11] = [
            (Key::A, Modifiers::ALT, "design.align_left"),
            (Key::D, Modifiers::ALT, "design.align_right"),
            (Key::W, Modifiers::ALT, "design.align_top"),
            (Key::S, Modifiers::ALT, "design.align_bottom"),
            (Key::H, Modifiers::ALT, "design.align_horizontal_centres"),
            (Key::V, Modifiers::ALT, "design.align_vertical_centres"),
            (Key::H, alt_shift, "design.distribute_horizontal"),
            (Key::V, alt_shift, "design.distribute_vertical"),
            (Key::A, alt_shift, "design.remove_auto_layout"),
            (Key::CloseCurlyBracket, command_shift, "design.bring_to_front"),
            (Key::OpenCurlyBracket, command_shift, "design.send_to_back"),
        ];
        for (key, modifiers, id) in cases {
            assert_eq!(fired_on_board(key, modifiers, true), [id], "{id}");
            assert!(fired_on_board(key, modifiers, false).is_empty(), "{id} is Design's");
        }
        assert_eq!(fired_on_board(Key::CloseBracket, Modifiers::COMMAND, true), ["edit.bring_forward"]);
        assert_eq!(fired_on_board(Key::OpenBracket, Modifiers::COMMAND, false), ["edit.send_backward"]);
        assert_eq!(fired_on_board(Key::CloseBracket, command_shift, true), ["design.bring_to_front"]);
    }

    #[test]
    fn the_design_keys_added_by_separate_tracks_each_fire_one_binding() {
        let ctrl_alt = Modifiers::COMMAND | Modifiers::ALT;
        let ctrl_alt_shift = ctrl_alt | Modifiers::SHIFT;
        let cases: [(Key, Modifiers, &str); 6] = [
            (Key::I, Modifiers::NONE, "design.eyedropper"),
            (Key::C, ctrl_alt, "design.copy_as_html"),
            (Key::C, ctrl_alt_shift, "design.copy_as_tailwind"),
            (Key::R, ctrl_alt_shift, "design.copy_as_react"),
            (Key::V, ctrl_alt_shift, "design.combine_variants"),
            (Key::V, ctrl_alt, "edit.paste_style"),
        ];
        for (key, modifiers, id) in cases {
            assert_eq!(fired_on_board(key, modifiers, true), [id], "{id}");
        }
        // C is a tool key (Line in Draft, the comment tool in Design), handled by `tool::press_key`, not a binding.
        assert!(fired_on_board(Key::C, Modifiers::NONE, true).is_empty());
    }

    /// Pairs of ids whose default keys match on the board's map (Draft and Design), as `"first + second"`.
    fn board_clashes() -> Vec<String> {
        let entries = catalog::entries();
        let mut clashes = Vec::new();
        for (index, first) in entries.iter().enumerate() {
            for second in &entries[index + 1..] {
                let is_shared = first.maps.board && second.maps.board && catalog::conflicts(first, second);
                let shares_keys = first.defaults.iter().any(|keys| {
                    second.defaults.iter().any(|other| chord::normalized_chord(*keys) == chord::normalized_chord(*other))
                });
                if is_shared && shares_keys {
                    clashes.push(format!("{} + {}", first.id, second.id));
                }
            }
        }
        clashes
    }

    #[test]
    fn no_two_bindings_of_the_board_share_default_keys() {
        assert_eq!(board_clashes(), Vec::<String>::new());
    }

    #[test]
    fn t4_physical_us_routes_consuming_shortcuts_by_position_not_character() {
        let run = |layout| {
            let ctx = egui::Context::default();
            let mut fired = Vec::new();
            let mut input = key_press(Key::Z, Modifiers::COMMAND);
            if let Some(egui::Event::Key { physical_key, .. }) = input.events.last_mut() {
                *physical_key = Some(Key::Y);
            }
            let keyboard = Keyboard { layout, ..Default::default() };
            let mut output = ctx.run_ui(input, |ui| {
                fired = fired_bindings(ui.ctx(), bindings(), keyboard, &UserKeys::default(), &[])
                    .into_iter()
                    .map(|binding| binding.id)
                    .collect();
            });
            output.textures_delta.clear();
            fired
        };
        assert_eq!(run(KeyboardLayout::System), ["edit.undo"]);
        assert_eq!(run(KeyboardLayout::PhysicalUs), ["edit.redo"]);
    }

    #[test]
    fn while_typing_a_canvas_shortcut_stays_in_the_input_for_the_text_field() {
        let ctx = egui::Context::default();
        const UNDO_KEYS: &[KeyboardShortcut] = &[command(Key::Z)];
        let undo = test_binding("test.undo", Keys::Consume(UNDO_KEYS), Scope::App);
        let typing = Keyboard { is_typing: true, ..Default::default() };
        let mut fired = Vec::new();
        let mut is_left_for_widgets = false;
        let mut output = ctx.run_ui(key_press(Key::Z, Modifiers::COMMAND), |ui| {
            fired = fired_bindings(ui.ctx(), &[undo], typing, &UserKeys::default(), &[]);
            is_left_for_widgets = ui.input(|input| input.key_pressed(Key::Z));
        });
        output.textures_delta.clear();
        assert!(fired.is_empty());
        assert!(is_left_for_widgets, "the text field's own undo still gets Ctrl+Z");
    }

    #[test]
    fn canvas_keys_do_not_act_on_the_board_under_the_dashboard() {
        let mut harness = Harness::new("covered");
        let board = harness.app.current;
        let create = command::ItemCreate {
            board,
            kind: ItemKind::Rect { radius: 0.0 },
            pos: Some(v2(0.0, 0.0)),
            size: None,
            name: None,
            wall: None,
            index: None,
        };
        let id = harness.app.dispatch(Command::ItemCreate(create)).unwrap().items[0];
        harness.app.sel.set(id);
        harness.app.dashboard_ui.is_open = true;
        harness.press(Key::Delete, Modifiers::NONE);
        harness.press(Key::N, Modifiers::NONE);
        assert!(harness.app.doc.item(id).is_some(), "Delete under the dashboard keeps the item");
        assert_eq!(harness.app.tool, Tool::Select, "tool keys wait until the dashboard closes");
        harness.press(Key::H, Modifiers::COMMAND | Modifiers::SHIFT);
        assert!(!harness.app.dashboard_ui.is_open, "the dashboard's own toggle still works over it");
    }

    #[test]
    fn escape_closes_an_open_popup_and_the_next_escape_clears_the_selection() {
        let mut harness = Harness::new("popup-escape");
        let board = harness.app.current;
        let create = command::ItemCreate {
            board,
            kind: ItemKind::Rect { radius: 0.0 },
            pos: Some(v2(0.0, 0.0)),
            size: None,
            name: None,
            wall: None,
            index: None,
        };
        let id = harness.app.dispatch(Command::ItemCreate(create)).unwrap().items[0];
        harness.app.sel.set(id);
        harness.app.tool = Tool::Hand;
        // A menu is open: the frame before shows it, so egui's memory holds it when the key goes down.
        let mut output = harness.ctx.run_ui(egui::RawInput::default(), |ui| {
            egui::Popup::open_id(ui.ctx(), egui::Id::unique("fc-test-menu"));
        });
        output.textures_delta.clear();
        harness.press(Key::Escape, Modifiers::NONE);
        assert_eq!(harness.app.sel.items, vec![id], "the first Escape belongs to the menu");
        assert_eq!(harness.app.tool, Tool::Hand, "and does not go back to Select either");
        // Nothing shows the menu any more, so egui has dropped it and the next Escape is the canvas's.
        harness.press(Key::Escape, Modifiers::NONE);
        assert!(harness.app.sel.items.is_empty());
        assert_eq!(harness.app.tool, Tool::Select);
    }

    #[test]
    fn shift_enter_does_not_also_fire_the_plain_enter_binding() {
        let shift_enter = key_press(Key::Enter, Modifiers::SHIFT);
        let ctx = egui::Context::default();
        let mut fired = Vec::new();
        let mut output = ctx.run_ui(shift_enter, |ui| {
            fired = fired_bindings(ui.ctx(), canvas::BINDINGS, Keyboard::default(), &UserKeys::default(), &[]);
        });
        output.textures_delta.clear();
        assert!(fired.is_empty(), "plain Enter (end the pen path) is not Shift+Enter");
    }

    /// The ids of the Motion bindings that fire for `events` with the user's keys `user` and `focus` on a panel.
    fn motion_fired(events: Vec<egui::Event>, focus: Option<MotionPanel>, user: &UserKeys) -> Vec<&'static str> {
        let ctx = egui::Context::default();
        let motion: Vec<Binding> = MOTION_AREAS.iter().flat_map(|area| area.iter().copied()).collect();
        let keyboard = Keyboard { focus, ..Default::default() };
        let mut ids = Vec::new();
        let mut output = ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| {
            ids = fired_bindings(ui.ctx(), &motion, keyboard, user, &[]).into_iter().map(|binding| binding.id).collect();
        });
        output.textures_delta.clear();
        ids
    }

    fn key_events(key: Key, modifiers: Modifiers) -> Vec<egui::Event> {
        key_press(key, modifiers).events
    }

    fn user_keys(json: &str) -> UserKeys {
        let mut prefs: crate::prefs::Prefs = serde_json::from_str(json).expect("prefs json");
        prefs.shortcut_set = fc_core::remote::ShortcutSet::Custom;
        UserKeys::in_use(&prefs)
    }

    #[test]
    fn a_typed_star_adds_a_marker_and_a_rebound_marker_answers_only_its_own_keys() {
        let typed = vec![egui::Event::Text("*".to_owned())];
        assert_eq!(motion_fired(typed.clone(), None, &UserKeys::default()), ["motion.add_marker"]);
        let other_text = vec![egui::Event::Text("8".to_owned())];
        assert!(motion_fired(other_text, None, &UserKeys::default()).is_empty());

        let rebound = user_keys(r#"{"custom_shortcuts": {"motion.add_marker": ["Ctrl+Alt+M"]}}"#);
        assert!(motion_fired(typed, None, &rebound).is_empty(), "the typed star is the default keys only");
        let keys = key_events(Key::M, Modifiers::COMMAND | Modifiers::ALT);
        assert_eq!(motion_fired(keys, None, &rebound), ["motion.add_marker"]);
    }

    #[test]
    fn a_marker_turned_off_ignores_the_typed_star() {
        let off = user_keys(r#"{"shortcuts_off": ["motion.add_marker"]}"#);
        assert!(motion_fired(vec![egui::Event::Text("*".to_owned())], None, &off).is_empty());
    }

    #[test]
    fn a_panel_shortcut_fires_only_while_its_panel_has_the_focus() {
        let none = UserKeys::default();
        // `=` zooms the timeline's time: a Timeline shortcut.
        let zoom = || key_events(Key::Equals, Modifiers::NONE);
        assert_eq!(motion_fired(zoom(), None, &none), ["motion.time_zoom_in"], "nothing focused yet: it fires");
        assert_eq!(motion_fired(zoom(), Some(MotionPanel::Timeline), &none), ["motion.time_zoom_in"]);
        assert!(motion_fired(zoom(), Some(MotionPanel::Viewer), &none).is_empty());
        assert!(motion_fired(zoom(), Some(MotionPanel::Browser), &none).is_empty());
        // `.` zooms the viewer: a Viewer shortcut.
        let viewer_zoom = || key_events(Key::Period, Modifiers::NONE);
        assert_eq!(motion_fired(viewer_zoom(), Some(MotionPanel::Viewer), &none), ["motion.viewer_zoom_in"]);
        assert!(motion_fired(viewer_zoom(), Some(MotionPanel::Timeline), &none).is_empty());
    }

    #[test]
    fn layer_and_property_keys_work_from_the_viewer_and_the_timeline() {
        let none = UserKeys::default();
        let position = || key_events(Key::P, Modifiers::NONE);
        for panel in [MotionPanel::Viewer, MotionPanel::Timeline] {
            assert_eq!(motion_fired(position(), Some(panel), &none), ["motion.reveal_position"]);
        }
        assert!(motion_fired(position(), Some(MotionPanel::Browser), &none).is_empty());
    }

    #[test]
    fn a_mode_or_app_shortcut_fires_whatever_panel_has_the_focus() {
        let none = UserKeys::default();
        for panel in [MotionPanel::Viewer, MotionPanel::Timeline, MotionPanel::Browser, MotionPanel::Queue] {
            let play = motion_fired(key_events(Key::Space, Modifiers::NONE), Some(panel), &none);
            assert_eq!(play, ["motion.play_pause"], "{panel:?}");
            let undo = motion_fired(key_events(Key::Z, Modifiers::COMMAND), Some(panel), &none);
            assert_eq!(undo, ["edit.undo"], "{panel:?}");
        }
    }

    #[test]
    fn the_backslash_is_a_motion_shortcut_and_the_shortcut_editor_is_an_app_one() {
        let none = UserKeys::default();
        let backslash = motion_fired(key_events(Key::Backslash, Modifiers::NONE), None, &none);
        assert_eq!(backslash, ["motion.focus_other_panel"]);
        let editor = motion_fired(key_events(Key::Quote, Modifiers::COMMAND | Modifiers::ALT), None, &none);
        assert_eq!(editor, ["app.shortcut_editor"]);
    }

    #[test]
    fn a_command_without_a_default_key_fires_once_the_user_gives_it_one() {
        let none = UserKeys::default();
        assert!(
            motion_fired(key_events(Key::K, Modifiers::COMMAND | Modifiers::ALT | Modifiers::SHIFT), None, &none)
                .is_empty()
        );
        let assigned = user_keys(r#"{"custom_shortcuts": {"motion.auto_key": ["Ctrl+Alt+Shift+K"]}}"#);
        let keys = key_events(Key::K, Modifiers::COMMAND | Modifiers::ALT | Modifiers::SHIFT);
        assert_eq!(motion_fired(keys, None, &assigned), ["motion.auto_key"]);
    }

    #[test]
    fn a_text_event_counts_as_something_that_can_fire() {
        let ctx = egui::Context::default();
        let mut has_text = false;
        let input = egui::RawInput { events: vec![egui::Event::Text("*".to_owned())], ..Default::default() };
        let mut output = ctx.run_ui(input, |ui| has_text = has_key_or_text_press(ui.ctx()));
        output.textures_delta.clear();
        assert!(has_text);
        let mut has_idle = true;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| has_idle = has_key_or_text_press(ui.ctx()));
        output.textures_delta.clear();
        assert!(!has_idle);
    }

    /// Whether `chords` are held down in a frame where `keys` are down with `modifiers`.
    fn held_with(chords: &[KeyboardShortcut], keys: &[Key], modifiers: Modifiers) -> bool {
        let ctx = egui::Context::default();
        let mut events = vec![egui::Event::ModifiersChanged(modifiers)];
        for key in keys {
            events.push(egui::Event::Key { key: *key, physical_key: None, pressed: true, repeat: false, modifiers });
        }
        let mut is_held = false;
        let mut output = ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| {
            is_held = ui.input(|input| is_any_held(input, chords));
        });
        output.textures_delta.clear();
        is_held
    }

    #[test]
    fn a_held_shortcut_is_down_with_its_key_and_the_modifiers_it_names() {
        let space = [KeyboardShortcut::new(Modifiers::NONE, Key::Space)];
        assert!(held_with(&space, &[Key::Space], Modifiers::NONE));
        assert!(held_with(&space, &[Key::Space], Modifiers::SHIFT), "more modifiers than it names still hold it");
        assert!(!held_with(&space, &[Key::H], Modifiers::NONE));
        let ctrl_space = [command(Key::Space)];
        assert!(held_with(&ctrl_space, &[Key::Space], Modifiers::COMMAND));
        assert!(!held_with(&ctrl_space, &[Key::Space], Modifiers::NONE));
        assert!(!held_with(&[], &[Key::Space], Modifiers::NONE), "a hold with no keys never holds");
    }

    #[test]
    fn menus_read_the_keys_of_the_set_in_use() {
        let defaults = crate::prefs::Prefs::default();
        assert_eq!(hint_in(&defaults, "motion.add_to_render_queue"), "Ctrl+M");
        assert_eq!(hint_in(&defaults, "motion.add_marker"), "*", "a typed character reads as itself");
        assert_eq!(hint_in(&defaults, "motion.auto_key"), "", "no default key, nothing to show");
        let json = r#"{"shortcut_set": "custom", "custom_shortcuts": {"motion.add_to_render_queue": ["Ctrl+Alt+Q"],
            "motion.add_marker": ["Ctrl+Alt+M"], "motion.auto_key": ["F7"]}, "shortcuts_off": ["motion.go_to_end"]}"#;
        let custom: crate::prefs::Prefs = serde_json::from_str(json).unwrap();
        assert_eq!(hint_in(&custom, "motion.add_to_render_queue"), "Ctrl+Alt+Q");
        assert_eq!(hint_in(&custom, "motion.add_marker"), "Ctrl+Alt+M");
        assert_eq!(hint_in(&custom, "motion.auto_key"), "F7");
        assert_eq!(hint_in(&custom, "motion.go_to_end"), "", "a shortcut turned off shows no keys");
        assert_eq!(hint_in(&custom, "motion.go_to_start"), "Home");
        assert_eq!(hint_in(&custom, "no.such_id"), "");
    }

    /// The ids of the Motion bindings that fire for `events` when `doubled` chords were pressed twice.
    fn motion_fired_doubled(events: Vec<egui::Event>, doubled: &[KeyboardShortcut], user: &UserKeys) -> Vec<&'static str> {
        let ctx = egui::Context::default();
        let motion: Vec<Binding> = MOTION_AREAS.iter().flat_map(|area| area.iter().copied()).collect();
        let mut ids = Vec::new();
        let mut output = ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| {
            ids = fired_bindings(ui.ctx(), &motion, Keyboard::default(), user, doubled)
                .into_iter()
                .map(|binding| binding.id)
                .collect();
        });
        output.textures_delta.clear();
        ids
    }

    #[test]
    fn a_panel_key_put_on_an_app_key_wins_while_its_panel_has_the_focus() {
        // The Timeline's "Bring the playhead into view" on Ctrl+Z, which is the app's undo (MO27.1.3).
        let user = user_keys(r#"{"custom_shortcuts": {"motion.show_playhead": ["Ctrl+Z"], "motion.reveal_position": ["Ctrl+Z"]}}"#);
        let undo = || key_events(Key::Z, Modifiers::COMMAND);
        let in_timeline = motion_fired(undo(), Some(MotionPanel::Timeline), &user);
        assert!(in_timeline.contains(&"motion.show_playhead") && !in_timeline.contains(&"edit.undo"), "{in_timeline:?}");
        // From the browser the panel's key is not in reach, so the app's keeps its keys.
        assert_eq!(motion_fired(undo(), Some(MotionPanel::Browser), &user), ["edit.undo"]);
        // The viewer is not the Timeline's panel, but position works there too: the viewer gets that one.
        let in_viewer = motion_fired(undo(), Some(MotionPanel::Viewer), &user);
        assert_eq!(in_viewer, ["motion.reveal_position"]);
    }

    #[test]
    fn a_double_press_fires_only_the_binding_given_it_and_takes_the_second_press() {
        let user = user_keys(r#"{"custom_shortcuts": {"motion.auto_key": ["U U"]}}"#);
        let doubled = [KeyboardShortcut::new(Modifiers::NONE, Key::U)];
        let second_press = key_events(Key::U, Modifiers::NONE);
        assert_eq!(motion_fired_doubled(second_press.clone(), &doubled, &user), ["motion.auto_key"]);
        // A single U (not doubled) never fires the double, and the default U binding is still there.
        assert_eq!(motion_fired_doubled(second_press, &[], &user), ["motion.reveal_animated"]);
    }

    #[test]
    fn two_quick_presses_of_a_key_are_doubled_unless_the_gap_or_another_key_breaks_them() {
        // The last press is kept for the thread: each run starts later than the one before.
        let base = std::cell::Cell::new(10.0);
        let doubled_after = |gap_s: f64, between: Option<Key>, window_ms: u32| {
            base.set(base.get() + 100.0);
            let start = base.get();
            let ctx = egui::Context::default();
            let frame = |time: f64, key: Key| {
                // The key goes up in the same frame: egui ignores a press of a key it still holds down.
                let mut events = key_press(key, Modifiers::NONE).events;
                let release = egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: false,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                };
                events.push(release);
                let input = egui::RawInput { time: Some(time), events, ..Default::default() };
                let mut doubled = Vec::new();
                let mut output =
                    ctx.run_ui(input, |ui| doubled = double_presses(ui.ctx(), KeyboardLayout::System, window_ms));
                output.textures_delta.clear();
                doubled
            };
            frame(start, Key::U);
            if let Some(key) = between {
                frame(start + 0.05, key);
            }
            frame(start + gap_s, Key::U)
        };
        let u = KeyboardShortcut::new(Modifiers::NONE, Key::U);
        assert_eq!(doubled_after(0.2, None, 400), [u]);
        assert!(doubled_after(0.6, None, 400).is_empty(), "past the window");
        assert_eq!(doubled_after(0.6, None, 800), [u], "the window is a preference");
        assert!(doubled_after(0.2, Some(Key::S), 400).is_empty(), "another key in between");
    }

    #[test]
    fn a_spanish_or_latin_american_layout_matches_by_position_like_the_us_one() {
        let event = |layout| {
            let key = Key::Semicolon;
            // On a Spanish keyboard the key at the US `;` position types `ñ`: egui reports another logical key.
            let press = egui::Event::Key {
                key: Key::N,
                physical_key: Some(key),
                pressed: true,
                repeat: false,
                modifiers: Modifiers::SHIFT,
            };
            let ctx = egui::Context::default();
            let fit = bindings_for_test("motion.time_fit");
            let mut fired = 0usize;
            let input = egui::RawInput { events: vec![press], ..Default::default() };
            let mut output = ctx.run_ui(input, |ui| {
                fired = fired_bindings(ui.ctx(), &[fit], Keyboard { layout, ..Default::default() }, &UserKeys::default(), &[])
                    .len();
            });
            output.textures_delta.clear();
            fired
        };
        assert_eq!(event(KeyboardLayout::System), 0, "by what it types, the key is not `;`");
        for layout in [KeyboardLayout::PhysicalUs, KeyboardLayout::PhysicalSpanish, KeyboardLayout::PhysicalLatam] {
            assert_eq!(event(layout), 1, "{layout:?}");
        }
    }

    fn bindings_for_test(id: &str) -> Binding {
        *motion_bindings().iter().find(|binding| binding.id == id).expect("binding")
    }
}

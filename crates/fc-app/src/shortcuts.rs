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
    // Design takes Ctrl+Y before the cross-mode redo alias. Ctrl+Shift+Z still redoes in Design.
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
    crate::design::actions::BINDINGS,
];

/// The bindings while Motion is on: its own map (After Effects' keys), plus save, undo, redo, the top bar's and
/// the shortcuts list's.
pub(crate) const MOTION_AREAS: &[&[Binding]] =
    &[app::BINDINGS, crate::topbar::BINDINGS, crate::prefs_window::BINDINGS, crate::motion::keys::BINDINGS];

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
    let is_typing = ctx.egui_wants_keyboard_input()
        || (!is_canvas_covered && canvas::start_typing_on_selection(app, ctx));
    // Nothing can fire in a frame where no key went down, so idle frames read no preferences and build no lists.
    if !has_key_press(ctx) {
        return;
    }
    let prefs = crate::prefs::get();
    let user = UserKeys::in_use(&prefs);
    let layout = prefs.keyboard_layout;
    let keyboard = Keyboard { is_typing, is_canvas_covered, is_design: crate::design::is_design_board(app), layout };
    // Motion has its own map (After Effects' keys); only save, undo, redo and the top bar's stay.
    if crate::motion::is_active(app) {
        let keyboard = Keyboard { is_typing: ctx.egui_wants_keyboard_input(), layout, ..Default::default() };
        for binding in fired_bindings(ctx, motion_bindings(), keyboard, &user) {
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
    for binding in fired_bindings(ctx, bindings(), keyboard, &user) {
        (binding.run)(app);
    }
}

/// Whether a key went down this frame.
fn has_key_press(ctx: &egui::Context) -> bool {
    ctx.input(|input| input.events.iter().any(|event| matches!(event, egui::Event::Key { pressed: true, .. })))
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
    match layout {
        KeyboardLayout::System => key,
        KeyboardLayout::PhysicalUs => physical_key.unwrap_or(key),
    }
}

fn key_pressed(input: &egui::InputState, wanted: Key, layout: KeyboardLayout) -> bool {
    input.events.iter().any(|event| matches!(
        event,
        egui::Event::Key { key, physical_key, pressed: true, .. }
            if shortcut_key(*key, *physical_key, layout) == wanted
    ))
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
fn fired_bindings(ctx: &egui::Context, bindings: &[Binding], keyboard: Keyboard, user: &UserKeys) -> Vec<Binding> {
    let may_run = |binding: &Binding| binding.scope.may_fire(keyboard) && user.is_on(binding.id);
    let layout = keyboard.layout;
    let mut has_fired = vec![false; bindings.len()];
    ctx.input_mut(|input| {
        for (index, binding) in bindings.iter().enumerate() {
            if !binding.keys.is_consumed() || !may_run(binding) {
                continue;
            }
            let chords = user.custom(binding.id).unwrap_or(match binding.keys {
                Keys::Consume(shortcuts) => shortcuts,
                _ => &[],
            });
            has_fired[index] = chords.iter().any(|chord| consume_exact(input, chord, layout));
        }
    });
    ctx.input(|input| {
        for (index, binding) in bindings.iter().enumerate() {
            if binding.keys.is_consumed() || !may_run(binding) {
                continue;
            }
            if let Some(chords) = user.custom(binding.id) {
                has_fired[index] = chords.iter().any(|chord| is_exact_press(input, chord, layout));
                continue;
            }
            has_fired[index] = match binding.keys {
                Keys::Consume(_) => false,
                Keys::Pressed(keys) => keys.iter().any(|key| key_pressed(input, *key, layout)),
                Keys::Shift(keys) => input.modifiers.shift && keys.iter().any(|key| key_pressed(input, *key, layout)),
                Keys::Plain(key) => input.modifiers.is_none() && key_pressed(input, key, layout),
                Keys::Exact(shortcuts) => shortcuts.iter().any(|shortcut| is_exact_press(input, shortcut, layout)),
            };
        }
    });
    bindings.iter().zip(has_fired).filter(|(_, fired)| *fired).map(|(binding, _)| *binding).collect()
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
            fired = fired_bindings(ui.ctx(), &[undo, redo], Keyboard::default(), &none);
        });
        output.textures_delta.clear();
        assert_eq!(fired.len(), 1);
        assert!(matches!(fired[0].keys, Keys::Consume(shortcuts) if shortcuts[0].modifiers.shift));
    }

    #[test]
    fn t4_design_outlines_takes_ctrl_y_only_in_design_and_preserves_shift_redo() {
        let run = |key, modifiers, is_design| {
            let ctx = egui::Context::default();
            let mut ids = Vec::new();
            let keyboard = Keyboard { is_design, ..Default::default() };
            let mut output = ctx.run_ui(key_press(key, modifiers), |ui| {
                ids = fired_bindings(ui.ctx(), bindings(), keyboard, &UserKeys::default())
                    .into_iter().map(|binding| binding.id).collect();
            });
            output.textures_delta.clear();
            ids
        };
        assert_eq!(run(Key::Y, Modifiers::COMMAND, true), ["design.outlines"]);
        assert_eq!(run(Key::Y, Modifiers::COMMAND, false), ["edit.redo"]);
        assert_eq!(run(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT, true), ["edit.redo"]);
        assert_eq!(run(Key::Quote, Modifiers::COMMAND, true), ["design.pixel_grid"]);
        assert!(run(Key::Quote, Modifiers::COMMAND, false).is_empty());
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
                fired = fired_bindings(ui.ctx(), bindings(), keyboard, &UserKeys::default())
                    .into_iter().map(|binding| binding.id).collect();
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
            fired = fired_bindings(ui.ctx(), &[undo], typing, &UserKeys::default());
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
            fired = fired_bindings(ui.ctx(), canvas::BINDINGS, Keyboard::default(), &UserKeys::default());
        });
        output.textures_delta.clear();
        assert!(fired.is_empty(), "plain Enter (end the pen path) is not Shift+Enter");
    }
}

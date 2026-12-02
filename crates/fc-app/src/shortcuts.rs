//! Keyboard shortcuts. Each area keeps its own list of bindings next to the code they run
//! (`pub const BINDINGS: &[Binding]` in its module); this file only joins the lists and matches keys.
//!
//! The app calls [`handle`] once per frame, before any widget runs, so consumed shortcuts never reach a widget.
//! To add a shortcut: add a [`Binding`] line to your area's `BINDINGS` (or start that list and add it to [`AREAS`]).
//! A binding's `run` is a plain `fn(&mut FrankApp)`, so there is no central enum of actions to edit.
//! The tools' one-key shortcuts come from `tool::TOOLS`, so a new tool gets its key there.
//!
//! Consumed combinations match their modifiers exactly: Ctrl+Z never fires on Ctrl+Shift+Z, so the order of the
//! lists doesn't decide which one wins. Bindings that fire in the same frame run tool keys first, then the areas
//! in [`AREAS`] order, then each list in its own order.
//!
//! Every binding is a UI action that ends in a `Command` (or a view change), so MCP parity is kept by the
//! functions the bindings call, not by this file.

use crate::app::FrankApp;
use crate::tool::TOOLS;
use crate::{app, boards, breadcrumb, canvas, clipboard, dashboard};
use eframe::egui::{self, Key, KeyboardShortcut, Modifiers};

/// The keys that fire a binding.
#[derive(Clone, Copy, Debug)]
pub enum Keys {
    /// Any of these combinations, with exactly these modifiers. Consumed from the input, so widgets (text fields)
    /// never see them.
    Consume(&'static [KeyboardShortcut]),
    /// Any of these keys, whatever modifiers are held. Not consumed.
    Pressed(&'static [Key]),
    /// The key while Shift is held (other modifiers are ignored). Not consumed.
    Shift(Key),
    /// The key with no modifier held. Not consumed.
    #[expect(dead_code, reason = "for one-key shortcuts of phase 2 areas; tool keys come from `tool::TOOLS`")]
    Plain(Key),
    /// Any of these combinations, with exactly these modifiers. Not consumed, so a text field that has the keyboard
    /// still gets them (arrows, Ctrl+A, Shift+Enter); pair it with `Scope::Canvas`.
    Exact(&'static [KeyboardShortcut]),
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
}

impl Scope {
    fn may_fire(self, keyboard: Keyboard) -> bool {
        match self {
            Scope::Always => true,
            Scope::App => !keyboard.is_typing,
            Scope::Canvas => !keyboard.is_typing && !keyboard.is_canvas_covered,
        }
    }
}

/// Who has the keyboard this frame.
#[derive(Clone, Copy, Debug, Default)]
struct Keyboard {
    /// A text field has it, or typing on a selected note just started editing it.
    is_typing: bool,
    /// A window over the canvas has it (page editor, dashboard, image viewer, URL prompt, eyedropper).
    is_canvas_covered: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Binding {
    pub keys: Keys,
    pub scope: Scope,
    pub run: fn(&mut FrankApp),
}

/// Every area's bindings. A new area adds its list here once.
const AREAS: &[&[Binding]] = &[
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
    let is_canvas_covered = is_canvas_covered(app, ctx);
    // Typing a letter on a selected note starts editing it (DR5.1.1) instead of picking a tool.
    let is_typing = ctx.egui_wants_keyboard_input()
        || (!is_canvas_covered && canvas::start_typing_on_selection(app, ctx));
    let keyboard = Keyboard { is_typing, is_canvas_covered };
    // Motion has its own map (After Effects' keys); only save, undo, redo and the top bar's stay.
    if crate::motion::is_active(app) {
        let keyboard = Keyboard { is_typing: ctx.egui_wants_keyboard_input(), is_canvas_covered: false };
        let motion: Vec<Binding> = [app::BINDINGS, crate::topbar::BINDINGS, crate::motion::keys::BINDINGS]
            .iter()
            .flat_map(|area| area.iter().copied())
            .collect();
        for binding in fired_bindings(ctx, &motion, keyboard) {
            (binding.run)(app);
        }
        return;
    }
    if Scope::Canvas.may_fire(keyboard) {
        let picked = ctx.input(|input| {
            // Several tool keys in one frame: the last tool in the table wins.
            TOOLS.iter().rev().find(|info| input.modifiers.is_none() && input.key_pressed(info.key))
        });
        // A tool key the user turned off (DR18) picks nothing.
        let picked = picked.filter(|info| crate::prefs::is_shortcut_on(&crate::prefs_window::tool_key_label(info.key)));
        if let Some(info) = picked {
            crate::tool::press_key(app, ctx, info.tool);
        }
    }
    for binding in fired_bindings(ctx, &bindings(), keyboard) {
        (binding.run)(app);
    }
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
        || crate::topbar::covers_canvas(app)
        || crate::present::is_locked(app)
        || crate::motion::lightbox::is_open(app)
        || crate::settings::is_open(app)
}

/// Every area's bindings, in [`AREAS`] order.
pub fn bindings() -> Vec<Binding> {
    AREAS.iter().flat_map(|area| area.iter().copied()).collect()
}

/// The bindings whose keys fired and whose scope lets them run, in list order. Consuming bindings are checked
/// first, so a consumed combination (Ctrl+S) can't also fire a plain key (S) further down the list. A binding that
/// may not run leaves its keys in the input for the widget that has the keyboard.
fn fired_bindings(ctx: &egui::Context, bindings: &[Binding], keyboard: Keyboard) -> Vec<Binding> {
    let mut has_fired = vec![false; bindings.len()];
    ctx.input_mut(|input| {
        for (index, binding) in bindings.iter().enumerate() {
            if let Keys::Consume(shortcuts) = binding.keys
                && binding.scope.may_fire(keyboard)
            {
                has_fired[index] = shortcuts.iter().any(|shortcut| consume_exact(input, shortcut));
            }
        }
    });
    ctx.input(|input| {
        for (index, binding) in bindings.iter().enumerate() {
            if !binding.scope.may_fire(keyboard) {
                continue;
            }
            has_fired[index] |= match binding.keys {
                Keys::Consume(_) => false,
                Keys::Pressed(keys) => keys.iter().any(|key| input.key_pressed(*key)),
                Keys::Shift(key) => input.modifiers.shift && input.key_pressed(key),
                Keys::Plain(key) => input.modifiers.is_none() && input.key_pressed(key),
                Keys::Exact(shortcuts) => shortcuts.iter().any(|shortcut| {
                    input.modifiers.matches_exact(shortcut.modifiers) && input.key_pressed(shortcut.logical_key)
                }),
            };
        }
    });
    let fired = bindings.iter().zip(has_fired).filter(|(_, fired)| *fired).map(|(binding, _)| *binding);
    // A shortcut the user turned off (DR18) doesn't run. ponytail: its keys were still consumed above.
    fired.filter(|binding| crate::prefs::is_shortcut_on(&crate::prefs_window::keys_label(binding.keys))).collect()
}

/// Consumes the presses of `shortcut` whose modifiers match it exactly. egui's `consume_shortcut` ignores extra
/// Shift and Alt, so Ctrl+Z would also take Ctrl+Shift+Z.
fn consume_exact(input: &mut egui::InputState, shortcut: &KeyboardShortcut) -> bool {
    let is_press = |event: &egui::Event| {
        matches!(
            event,
            egui::Event::Key { key, modifiers, pressed: true, .. }
                if *key == shortcut.logical_key && modifiers.matches_exact(shortcut.modifiers)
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
        let undo = Binding { keys: Keys::Consume(UNDO_KEYS), scope: Scope::Canvas, run: |_| {} };
        let redo = Binding { keys: Keys::Consume(REDO_KEYS), scope: Scope::Canvas, run: |_| {} };
        let mut fired = Vec::new();
        let input = key_press(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT);
        let mut output = ctx.run_ui(input, |ui| fired = fired_bindings(ui.ctx(), &[undo, redo], Keyboard::default()));
        output.textures_delta.clear();
        assert_eq!(fired.len(), 1);
        assert!(matches!(fired[0].keys, Keys::Consume(shortcuts) if shortcuts[0].modifiers.shift));
    }

    #[test]
    fn while_typing_a_canvas_shortcut_stays_in_the_input_for_the_text_field() {
        let ctx = egui::Context::default();
        const UNDO_KEYS: &[KeyboardShortcut] = &[command(Key::Z)];
        let undo = Binding { keys: Keys::Consume(UNDO_KEYS), scope: Scope::App, run: |_| {} };
        let typing = Keyboard { is_typing: true, is_canvas_covered: false };
        let mut fired = Vec::new();
        let mut is_left_for_widgets = false;
        let mut output = ctx.run_ui(key_press(Key::Z, Modifiers::COMMAND), |ui| {
            fired = fired_bindings(ui.ctx(), &[undo], typing);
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
    fn shift_enter_does_not_also_fire_the_plain_enter_binding() {
        let shift_enter = key_press(Key::Enter, Modifiers::SHIFT);
        let ctx = egui::Context::default();
        let mut fired = Vec::new();
        let mut output = ctx.run_ui(shift_enter, |ui| {
            fired = fired_bindings(ui.ctx(), canvas::BINDINGS, Keyboard::default());
        });
        output.textures_delta.clear();
        assert!(fired.is_empty(), "plain Enter (end the pen path) is not Shift+Enter");
    }
}

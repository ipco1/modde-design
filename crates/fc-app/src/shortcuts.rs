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

/// When a binding may fire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// Also while a text field has the keyboard.
    Always,
    /// Only while no text field has the keyboard, so typing never triggers it.
    Canvas,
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
    // Typing a letter on a selected note starts editing it (DR5.1.1) instead of picking a tool.
    let is_typing = ctx.egui_wants_keyboard_input() || canvas::start_typing_on_selection(app, ctx);
    if !is_typing {
        let picked = ctx.input(|input| {
            // Several tool keys in one frame: the last tool in the table wins.
            TOOLS.iter().rev().find(|info| input.modifiers.is_none() && input.key_pressed(info.key))
        });
        if let Some(info) = picked {
            crate::tool::press_key(app, ctx, info.tool);
        }
    }
    for binding in fired_bindings(ctx, &bindings()) {
        if binding.scope == Scope::Always || !is_typing {
            (binding.run)(app);
        }
    }
}

/// Every area's bindings, in [`AREAS`] order.
pub fn bindings() -> Vec<Binding> {
    AREAS.iter().flat_map(|area| area.iter().copied()).collect()
}

/// The bindings whose keys fired, in list order. Consuming bindings are checked first, so a consumed combination
/// (Ctrl+S) can't also fire a plain key (S) further down the list.
fn fired_bindings(ctx: &egui::Context, bindings: &[Binding]) -> Vec<Binding> {
    let mut has_fired = vec![false; bindings.len()];
    ctx.input_mut(|input| {
        for (index, binding) in bindings.iter().enumerate() {
            if let Keys::Consume(shortcuts) = binding.keys {
                has_fired[index] = shortcuts.iter().any(|shortcut| consume_exact(input, shortcut));
            }
        }
    });
    ctx.input(|input| {
        for (index, binding) in bindings.iter().enumerate() {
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
    bindings.iter().zip(has_fired).filter(|(_, fired)| *fired).map(|(binding, _)| *binding).collect()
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
        let mut output = ctx.run_ui(input, |ui| fired = fired_bindings(ui.ctx(), &[undo, redo]));
        output.textures_delta.clear();
        assert_eq!(fired.len(), 1);
        assert!(matches!(fired[0].keys, Keys::Consume(shortcuts) if shortcuts[0].modifiers.shift));
    }
}

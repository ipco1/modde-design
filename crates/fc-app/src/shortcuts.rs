//! Keyboard shortcuts: one ordered list of bindings, each a key combination, a scope and an action.
//!
//! The app calls [`handle`] once per frame, before any widget runs, so consumed shortcuts never reach a widget.
//! To add a shortcut: add an [`Action`] variant, its arm in [`run`], and a [`Binding`] line in [`bindings`].
//! The tools' one-key shortcuts come from `tool::TOOLS`, so a new tool gets its key there.
//!
//! Every action here is a UI action that ends in a `Command` (or a view change), so MCP parity is kept by the
//! functions the actions call, not by this file.

use crate::app::FrankApp;
use crate::canvas::{self, PathEnd};
use crate::tool::{TOOLS, Tool};
use eframe::egui::{self, Key, KeyboardShortcut, Modifiers};

/// The keys that fire a binding.
#[derive(Clone, Copy, Debug)]
pub enum Keys {
    /// Any of these combinations, consumed from the input so widgets (text fields) never see them. They are checked
    /// in order and the first match wins: egui matches Ctrl+Shift+Z against Ctrl+Z too, so list it first.
    Consume(&'static [KeyboardShortcut]),
    /// Any of these keys, whatever modifiers are held. Not consumed.
    Pressed(&'static [Key]),
    /// The key while Shift is held (other modifiers are ignored). Not consumed.
    Shift(Key),
    /// The key with no modifier held. Not consumed.
    Plain(Key),
}

/// When a binding may fire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// Also while a text field has the keyboard.
    Always,
    /// Only while no text field has the keyboard, so typing never triggers it.
    Canvas,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Save,
    Undo,
    Redo,
    Duplicate,
    /// Open the parent board.
    GoUp,
    PickTool(Tool),
    /// Delete the selected items or link.
    Delete,
    /// End the pen path in progress, or else clear the selection and go back to the Select tool.
    Escape,
    /// End the pen path in progress.
    Enter,
    FitBoard,
}

#[derive(Clone, Copy, Debug)]
pub struct Binding {
    pub keys: Keys,
    pub scope: Scope,
    pub action: Action,
}

const fn command(key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(Modifiers::COMMAND, key)
}

const fn command_shift(key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), key)
}

const REDO_KEYS: &[KeyboardShortcut] = &[command_shift(Key::Z), command(Key::Y)];
const UNDO_KEYS: &[KeyboardShortcut] = &[command(Key::Z)];
const SAVE_KEYS: &[KeyboardShortcut] = &[command(Key::S)];
const DUPLICATE_KEYS: &[KeyboardShortcut] = &[command(Key::D)];
const GO_UP_KEYS: &[KeyboardShortcut] = &[KeyboardShortcut::new(Modifiers::ALT, Key::ArrowUp)];

/// Every binding. Actions that fire in the same frame run in this order.
pub fn bindings() -> Vec<Binding> {
    let binding = |keys, scope, action| Binding { keys, scope, action };
    let mut list = vec![
        binding(Keys::Consume(SAVE_KEYS), Scope::Always, Action::Save),
        // Redo before Undo: see `Keys::Consume`.
        binding(Keys::Consume(REDO_KEYS), Scope::Canvas, Action::Redo),
        binding(Keys::Consume(UNDO_KEYS), Scope::Canvas, Action::Undo),
        binding(Keys::Consume(DUPLICATE_KEYS), Scope::Canvas, Action::Duplicate),
        binding(Keys::Consume(GO_UP_KEYS), Scope::Canvas, Action::GoUp),
    ];
    list.extend(TOOLS.iter().map(|info| binding(Keys::Plain(info.key), Scope::Canvas, Action::PickTool(info.tool))));
    list.extend([
        binding(Keys::Pressed(&[Key::Delete, Key::Backspace]), Scope::Canvas, Action::Delete),
        // Escape before Enter, so pressing both ends a pen path without also clearing the selection.
        binding(Keys::Pressed(&[Key::Escape]), Scope::Canvas, Action::Escape),
        binding(Keys::Pressed(&[Key::Enter]), Scope::Canvas, Action::Enter),
        binding(Keys::Shift(Key::Num1), Scope::Canvas, Action::FitBoard),
    ]);
    list
}

/// Runs the actions whose keys were pressed this frame.
pub fn handle(app: &mut FrankApp, ctx: &egui::Context) {
    let fired = fired_bindings(ctx, &bindings());
    let is_typing = ctx.egui_wants_keyboard_input();
    for binding in fired {
        if binding.scope == Scope::Always || !is_typing {
            run(app, binding.action);
        }
    }
}

/// The bindings whose keys fired, in list order. Consuming bindings are checked first, so a consumed combination
/// (Ctrl+S) can't also fire a plain key (S) further down the list.
fn fired_bindings(ctx: &egui::Context, bindings: &[Binding]) -> Vec<Binding> {
    let mut has_fired = vec![false; bindings.len()];
    ctx.input_mut(|input| {
        for (index, binding) in bindings.iter().enumerate() {
            if let Keys::Consume(shortcuts) = binding.keys {
                has_fired[index] = shortcuts.iter().any(|shortcut| input.consume_shortcut(shortcut));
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
            };
        }
    });
    bindings.iter().zip(has_fired).filter(|(_, fired)| *fired).map(|(binding, _)| *binding).collect()
}

fn run(app: &mut FrankApp, action: Action) {
    match action {
        Action::Save => app.save(),
        Action::Undo => app.undo(),
        Action::Redo => app.redo(),
        Action::Duplicate => app.duplicate_selection(),
        Action::GoUp => app.go_up(),
        Action::PickTool(tool) => app.set_tool(tool),
        Action::Delete => app.delete_selection(),
        Action::Escape => {
            if is_drawing_a_path(app) {
                canvas::finish_pen(app, PathEnd::Open);
            } else {
                app.sel.clear();
                app.set_tool(Tool::Select);
            }
        }
        Action::Enter => {
            if is_drawing_a_path(app) {
                canvas::finish_pen(app, PathEnd::Open);
            }
        }
        Action::FitBoard => app.canvas.fit_requested = true,
    }
}

fn is_drawing_a_path(app: &FrankApp) -> bool {
    app.tool == Tool::Pen && !app.canvas.pen.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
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
            let event = egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
            let events = vec![egui::Event::ModifiersChanged(modifiers), event];
            let input = egui::RawInput { events, ..Default::default() };
            let app = &mut self.app;
            let mut output = self.ctx.run_ui(input, |ui| handle(app, ui.ctx()));
            output.textures_delta.clear(); // no renderer in tests
        }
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
    fn redo_is_listed_before_undo_so_command_shift_z_never_undoes() {
        let list = bindings();
        let position = |action| list.iter().position(|binding| binding.action == action).unwrap();
        assert!(position(Action::Redo) < position(Action::Undo));
    }
}

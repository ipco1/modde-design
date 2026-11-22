//! Copy, cut, paste, duplicate and delete of the selection (DR4.5, DR4.7).
//!
//! [`handle`] runs once per frame right after the shortcuts, before any widget, so it can take the copy, cut and
//! paste events egui collects. Today it does nothing; duplicate and delete work through [`BINDINGS`].
//! Every change still goes through a `Command` (`FrankApp::duplicate_selection`, `FrankApp::delete_selection`).

use crate::app::FrankApp;
use crate::shortcuts::{Binding, Keys, Scope, command};
use eframe::egui::{self, Key};

/// Duplicate (Ctrl+D) and delete (Delete, Backspace) of the selection.
pub const BINDINGS: &[Binding] = &[
    Binding { keys: Keys::Consume(&[command(Key::D)]), scope: Scope::Canvas, run: FrankApp::duplicate_selection },
    Binding {
        keys: Keys::Pressed(&[Key::Delete, Key::Backspace]),
        scope: Scope::Canvas,
        run: FrankApp::delete_selection,
    },
];

/// What the clipboard area remembers between frames (copied items, paste offsets).
#[derive(Debug, Default)]
pub struct ClipboardState {}

/// Copy, cut and paste for this frame. Nothing yet.
pub fn handle(_app: &mut FrankApp, _ctx: &egui::Context) {}

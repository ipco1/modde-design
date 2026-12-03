//! Keys that act on the selection while no text field has the keyboard:
//! - Ctrl+A (⌘A) selects every item, or a selected wall's cards (DR4.2.4);
//! - Shift+Enter adds an empty item of the same kind next to the selected one, Ctrl+Enter also links them
//!   (DR4.1.5);
//! - the arrow keys move children of an auto layout along its flow (`design/flow.rs`); anything else they nudge
//!   by Settings › Canvas › Nudge's small step, with Shift by its big step
//!   (DR4.3.2; `prefs.rs` `nudge_small_px`, `nudge_big_px`: 1 and 10 world units by default).
//!
//! The keys are matched exactly and not consumed, so a text field that has the keyboard still gets them.

use super::create::{self, NextLink};
use super::{emit, select};
use crate::app::FrankApp;
use crate::shortcuts::{Binding, Group, Keys, Scope, command};
use eframe::egui::{Key, KeyboardShortcut, Modifiers};
use fc_core::{Command, Id, V2, command as cmd, v2};
use std::collections::HashSet;

/// The default nudge steps (`prefs.rs`), for tests: one arrow press moves the selection this far (world units)...
#[cfg(test)]
pub const NUDGE_STEP: f32 = 1.0;
/// ...and this far with Shift (world units).
#[cfg(test)]
pub const NUDGE_BIG_STEP: f32 = 10.0;

const fn plain(key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(Modifiers::NONE, key)
}

const fn shift(key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(Modifiers::SHIFT, key)
}

pub const BINDINGS: &[Binding] = &[
    Binding {
        id: "edit.select_all",
        name: "Select all",
        group: Group::Edit,
        keys: Keys::Exact(&[command(Key::A)]),
        scope: Scope::Canvas,
        run: select::select_all_or_contents,
    },
    Binding {
        id: "draft.create_next",
        name: "Create the next card (Design: select the parent)",
        group: Group::Draft,
        keys: Keys::Exact(&[shift(Key::Enter)]),
        scope: Scope::Canvas,
        // In a design space Shift+Enter selects the parent layers instead, as in Figma.
        run: |app| {
            if crate::design::is_design_board(app) {
                crate::design::pick::select_parents(app);
            } else {
                create::create_next(app, NextLink::None);
            }
        },
    },
    Binding {
        id: "draft.create_next_linked",
        name: "Create the next card, linked",
        group: Group::Draft,
        keys: Keys::Exact(&[command(Key::Enter)]),
        scope: Scope::Canvas,
        run: |app| create::create_next(app, NextLink::Arrow),
    },
    Binding {
        id: "edit.nudge_left",
        name: "Nudge left",
        group: Group::Edit,
        keys: Keys::Exact(&[plain(Key::ArrowLeft)]),
        scope: Scope::Canvas,
        run: |app| nudge(app, -1.0, 0.0),
    },
    Binding {
        id: "edit.nudge_right",
        name: "Nudge right",
        group: Group::Edit,
        keys: Keys::Exact(&[plain(Key::ArrowRight)]),
        scope: Scope::Canvas,
        run: |app| nudge(app, 1.0, 0.0),
    },
    Binding {
        id: "edit.nudge_up",
        name: "Nudge up",
        group: Group::Edit,
        keys: Keys::Exact(&[plain(Key::ArrowUp)]),
        scope: Scope::Canvas,
        run: |app| nudge(app, 0.0, -1.0),
    },
    Binding {
        id: "edit.nudge_down",
        name: "Nudge down",
        group: Group::Edit,
        keys: Keys::Exact(&[plain(Key::ArrowDown)]),
        scope: Scope::Canvas,
        run: |app| nudge(app, 0.0, 1.0),
    },
    Binding {
        id: "edit.nudge_left_big",
        name: "Nudge left, big step",
        group: Group::Edit,
        keys: Keys::Exact(&[shift(Key::ArrowLeft)]),
        scope: Scope::Canvas,
        run: |app| nudge_big(app, -1.0, 0.0),
    },
    Binding {
        id: "edit.nudge_right_big",
        name: "Nudge right, big step",
        group: Group::Edit,
        keys: Keys::Exact(&[shift(Key::ArrowRight)]),
        scope: Scope::Canvas,
        run: |app| nudge_big(app, 1.0, 0.0),
    },
    Binding {
        id: "edit.nudge_up_big",
        name: "Nudge up, big step",
        group: Group::Edit,
        keys: Keys::Exact(&[shift(Key::ArrowUp)]),
        scope: Scope::Canvas,
        run: |app| nudge_big(app, 0.0, -1.0),
    },
    Binding {
        id: "edit.nudge_down_big",
        name: "Nudge down, big step",
        group: Group::Edit,
        keys: Keys::Exact(&[shift(Key::ArrowDown)]),
        scope: Scope::Canvas,
        run: |app| nudge_big(app, 0.0, 1.0),
    },
];


fn nudge(app: &mut FrankApp, x: f32, y: f32) {
    if crate::design::flow::reorder_with_arrow(app, v2(x, y), false) {
        return;
    }
    let step = crate::prefs::get().nudge_small_px;
    nudge_by(app, v2(x, y) * step);
}

fn nudge_big(app: &mut FrankApp, x: f32, y: f32) {
    if crate::design::flow::reorder_with_arrow(app, v2(x, y), true) {
        return;
    }
    let step = crate::prefs::get().nudge_big_px;
    nudge_by(app, v2(x, y) * step);
}

fn nudge_by(app: &mut FrankApp, delta: V2) {
    if !crate::design::vector_edit::nudge_point(app, delta) {
        move_selection_by(app, delta);
    }
}

/// Moves the selected items by `delta` (world units) in one `items_move`. Cards stacked in a wall keep their place
/// in it, and locked items stay.
pub fn move_selection_by(app: &mut FrankApp, delta: V2) {
    let selected: HashSet<Id> = app.sel.items.iter().copied().collect();
    let moves: Vec<cmd::ItemPos> = app
        .doc
        .items
        .iter()
        .filter(|item| selected.contains(&item.id) && item.parent.is_none() && !item.is_locked)
        .map(|item| cmd::ItemPos { item: item.id, pos: app.doc.transform_at(item, app.time).pos + delta })
        .collect();
    if moves.is_empty() {
        return;
    }
    let items_move = cmd::ItemsMove { board: app.current, moves, time: app.time, record: app.record };
    emit(app, Command::ItemsMove(items_move));
}

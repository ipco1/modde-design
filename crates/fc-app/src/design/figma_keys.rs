//! Design keys that Figma has for actions the app already ran from a menu or the panel: align and distribute the
//! selection (Alt+W A S D H V, Alt+Shift+H V), bring to the front and send to the back (Ctrl+Shift+] and [),
//! remove auto layout (Alt+Shift+A). Each runs the command its menu row runs, so an agent gets the same result from
//! `arrange_align`, `arrange_distribute`, `items_reorder` and `layout_remove`.
//!
//! One step forward and backward (Ctrl+] and [) are second keys of `edit.bring_forward` and `edit.send_backward`
//! (`clipboard/mod.rs`).

use super::is_design_board;
use crate::app::FrankApp;
use crate::canvas;
use crate::shortcuts::{Binding, Group, Keys, Scope, command_shift};
use eframe::egui::{Key, KeyboardShortcut, Modifiers};
use fc_core::arrange::{AlignEdge, ArrangeCommand, Axis, ItemsAlign, ItemsDistribute};
use fc_core::auto_layout::{LayoutCommand, LayoutRemove};
use fc_core::command::Order;
use fc_core::kinds::Frame;
use fc_core::{Command, ItemKind};

const fn alt(key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(Modifiers::ALT, key)
}

const ALT_SHIFT: Modifiers = Modifiers::ALT.plus(Modifiers::SHIFT);

pub const BINDINGS: &[Binding] = &[
    Binding {
        id: "design.align_left",
        name: "Align left",
        group: Group::Design,
        keys: Keys::Consume(&[alt(Key::A)]),
        scope: Scope::DesignCanvas,
        run: |app| align_selection(app, AlignEdge::Left),
    },
    Binding {
        id: "design.align_right",
        name: "Align right",
        group: Group::Design,
        keys: Keys::Consume(&[alt(Key::D)]),
        scope: Scope::DesignCanvas,
        run: |app| align_selection(app, AlignEdge::Right),
    },
    Binding {
        id: "design.align_top",
        name: "Align top",
        group: Group::Design,
        keys: Keys::Consume(&[alt(Key::W)]),
        scope: Scope::DesignCanvas,
        run: |app| align_selection(app, AlignEdge::Top),
    },
    Binding {
        id: "design.align_bottom",
        name: "Align bottom",
        group: Group::Design,
        keys: Keys::Consume(&[alt(Key::S)]),
        scope: Scope::DesignCanvas,
        run: |app| align_selection(app, AlignEdge::Bottom),
    },
    Binding {
        id: "design.align_horizontal_centres",
        name: "Align horizontal centres",
        group: Group::Design,
        keys: Keys::Consume(&[alt(Key::H)]),
        scope: Scope::DesignCanvas,
        run: |app| align_selection(app, AlignEdge::Center),
    },
    Binding {
        id: "design.align_vertical_centres",
        name: "Align vertical centres",
        group: Group::Design,
        keys: Keys::Consume(&[alt(Key::V)]),
        scope: Scope::DesignCanvas,
        run: |app| align_selection(app, AlignEdge::Middle),
    },
    Binding {
        id: "design.distribute_horizontal",
        name: "Distribute horizontal spacing",
        group: Group::Design,
        keys: Keys::Consume(&[KeyboardShortcut::new(ALT_SHIFT, Key::H)]),
        scope: Scope::DesignCanvas,
        run: |app| distribute_selection(app, Axis::Horizontal),
    },
    Binding {
        id: "design.distribute_vertical",
        name: "Distribute vertical spacing",
        group: Group::Design,
        keys: Keys::Consume(&[KeyboardShortcut::new(ALT_SHIFT, Key::V)]),
        scope: Scope::DesignCanvas,
        run: |app| distribute_selection(app, Axis::Vertical),
    },
    Binding {
        id: "design.bring_to_front",
        name: "Bring to front",
        group: Group::Design,
        // Shift turns `]` into `}` on a US layout, and egui reports the typed character's key.
        keys: Keys::Consume(&[command_shift(Key::CloseBracket), command_shift(Key::CloseCurlyBracket)]),
        scope: Scope::DesignCanvas,
        run: |app| crate::clipboard::reorder(app, Order::Front),
    },
    Binding {
        id: "design.send_to_back",
        name: "Send to back",
        group: Group::Design,
        keys: Keys::Consume(&[command_shift(Key::OpenBracket), command_shift(Key::OpenCurlyBracket)]),
        scope: Scope::DesignCanvas,
        run: |app| crate::clipboard::reorder(app, Order::Back),
    },
    Binding {
        id: "design.remove_auto_layout",
        name: "Remove auto layout",
        group: Group::Design,
        keys: Keys::Consume(&[KeyboardShortcut::new(ALT_SHIFT, Key::A)]),
        scope: Scope::DesignCanvas,
        run: remove_auto_layout,
    },
];

/// Lines the selection up on `edge` (`arrange_align`): several layers on the box around them, one layer in a
/// frame on that frame, as Figma does. One layer on the board, with no frame to line up on, has nothing to do.
pub fn align_selection(app: &mut FrankApp, edge: AlignEdge) {
    if !is_design_board(app) {
        return;
    }
    let items = app.sel.items.clone();
    let to = match items.as_slice() {
        [only] => app.doc.item(*only).and_then(|item| item.frame),
        _ => None,
    };
    if items.len() < 2 && to.is_none() {
        return;
    }
    let align = ItemsAlign { board: app.current, items, edge, to, inset: 0.0 };
    canvas::emit(app, Command::Arrange(ArrangeCommand::Align(align)));
}

/// Spreads three or more layers so the gaps between them are equal (`arrange_distribute`).
pub fn distribute_selection(app: &mut FrankApp, axis: Axis) {
    if !is_design_board(app) || app.sel.items.len() < 3 {
        return;
    }
    let distribute = ItemsDistribute { board: app.current, items: app.sel.items.clone(), axis };
    canvas::emit(app, Command::Arrange(ArrangeCommand::Distribute(distribute)));
}

/// Turns auto layout off on the selected frames (`layout_remove`); their children stay where they are.
pub fn remove_auto_layout(app: &mut FrankApp) {
    if !is_design_board(app) {
        return;
    }
    let frames: Vec<_> = app
        .sel
        .items
        .iter()
        .copied()
        .filter(|id| {
            matches!(app.doc.item(*id).map(|item| &item.kind), Some(ItemKind::Frame(Frame { layout: Some(_), .. })))
        })
        .collect();
    for item in frames {
        let remove = LayoutRemove { board: app.current, item };
        canvas::emit(app, Command::Layout(LayoutCommand::Remove(remove)));
    }
}

//! Design's layer keys, Figma's: Tab and Shift+Tab select the next and previous sibling, Shift+H and Shift+V flip
//! the selection, Ctrl+R renames the selected layers (one, or many with a pattern). The multi-selection's resize
//! and rotate handles (`canvas/drag.rs`) send their `design_apply` through here too.
//!
//! Selecting is view state (`selection_set` over MCP); a flip and a rename are one `design_apply` each
//! (`Command::Design`), the command agents use.

use crate::app::FrankApp;
use crate::canvas;
use crate::shortcuts::{Binding, Group, Keys, Scope};
use crate::theme;
use crate::widgets;
use eframe::egui::{self, Key, KeyboardShortcut, Modifiers};
use fc_core::design_tree::apply::UpdateOp;
use fc_core::design_tree::flip::{FlipAxis, FlipOp};
use fc_core::design_tree::spec::NodeProps;
use fc_core::design_tree::transform::{ResizeOp, RotateOp};
use fc_core::design_tree::{DesignApply, DesignCommand, DesignOp, NodeRef};
use fc_core::{Command, Id};

/// Most characters a layer name gets from the rename window.
const MAX_NAME_CHARS: usize = 200;
/// Width of the rename window (screen points).
const RENAME_WIDTH: f32 = 360.0;

pub const BINDINGS: &[Binding] = &[
    Binding {
        id: "design.next_layer",
        name: "Select the next layer",
        group: Group::Design,
        keys: Keys::Consume(&[KeyboardShortcut::new(Modifiers::NONE, Key::Tab)]),
        scope: Scope::Canvas,
        run: |app| select_sibling(app, Step::Next),
    },
    Binding {
        id: "design.previous_layer",
        name: "Select the previous layer",
        group: Group::Design,
        keys: Keys::Consume(&[KeyboardShortcut::new(Modifiers::SHIFT, Key::Tab)]),
        scope: Scope::Canvas,
        run: |app| select_sibling(app, Step::Previous),
    },
    Binding {
        id: "design.flip_horizontal",
        name: "Flip horizontal",
        group: Group::Design,
        keys: Keys::Consume(&[KeyboardShortcut::new(Modifiers::SHIFT, Key::H)]),
        scope: Scope::Canvas,
        run: |app| flip_selection(app, FlipAxis::Horizontal),
    },
    Binding {
        id: "design.flip_vertical",
        name: "Flip vertical",
        group: Group::Design,
        keys: Keys::Consume(&[KeyboardShortcut::new(Modifiers::SHIFT, Key::V)]),
        scope: Scope::Canvas,
        run: |app| flip_selection(app, FlipAxis::Vertical),
    },
    Binding {
        id: "design.rename",
        name: "Rename layers",
        group: Group::Design,
        keys: Keys::Consume(&[crate::shortcuts::command(Key::R)]),
        scope: Scope::Canvas,
        run: open_rename,
    },
];

/// Which way Tab walks the siblings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Next,
    Previous,
}

/// The rename window's state: the layers it renames and the name typed.
#[derive(Default)]
pub struct RenameState {
    targets: Vec<Id>,
    pattern: String,
    is_focused: bool,
}

/// Selects the sibling after (or before) the selected layer, in layer order, wrapping at the ends.
pub fn select_sibling(app: &mut FrankApp, step: Step) {
    if !super::is_design_board(app) {
        return;
    }
    let Some(current) = app.sel.items.last().copied() else { return };
    let siblings = app.design_ui.tree.siblings(current);
    let Some(index) = siblings.iter().position(|sibling| *sibling == current) else { return };
    let count = siblings.len();
    let next = match step {
        Step::Next => (index + 1) % count,
        Step::Previous => (index + count - 1) % count,
    };
    let sibling = siblings[next];
    app.sel.set(sibling);
}

/// Mirrors the selection across the centre of its box (Shift+H, Shift+V).
pub fn flip_selection(app: &mut FrankApp, axis: FlipAxis) {
    if !super::is_design_board(app) || app.sel.items.is_empty() {
        return;
    }
    let nodes = app.sel.items.iter().map(|id| NodeRef::Id(*id)).collect();
    let op = DesignOp::Flip(FlipOp { nodes, axis });
    let apply = DesignApply { board: app.current, ops: vec![op] };
    canvas::emit(app, Command::Design(DesignCommand::Apply(apply)));
}

/// Maps `items` from the world box `from` to `to` (the multi-selection's resize handles), as one `design_apply`.
pub fn resize_nodes(app: &mut FrankApp, items: &[Id], from: fc_core::Aabb, to: fc_core::Aabb) {
    let world_box = |bounds: fc_core::Aabb| fc_core::design_tree::WorldBox {
        x: bounds.min.x,
        y: bounds.min.y,
        width: bounds.max.x - bounds.min.x,
        height: bounds.max.y - bounds.min.y,
    };
    let nodes = items.iter().map(|id| NodeRef::Id(*id)).collect();
    let op = DesignOp::Resize(ResizeOp { nodes, from: world_box(from), to: world_box(to) });
    let apply = DesignApply { board: app.current, ops: vec![op] };
    canvas::emit(app, Command::Design(DesignCommand::Apply(apply)));
}

/// Turns `items` around `center` by `angle` radians (the multi-selection's rotate handle), as one `design_apply`.
pub fn rotate_nodes(app: &mut FrankApp, items: &[Id], center: fc_core::V2, angle: f32) {
    let nodes = items.iter().map(|id| NodeRef::Id(*id)).collect();
    let op = DesignOp::Rotate(RotateOp { nodes, center, angle });
    let apply = DesignApply { board: app.current, ops: vec![op] };
    canvas::emit(app, Command::Design(DesignCommand::Apply(apply)));
}

/// The command that gives the layer `item` the rotation `rotation` (radians). A frame or a group turns its content
/// with it as one piece (the same `design_apply` rotate the multi-selection's handle sends); any other layer just
/// takes the new angle.
pub fn set_rotation_command(board: fc_core::BoardId, item: &fc_core::Item, rotation: f32) -> Command {
    let has_content = fc_core::kinds::frame::is_frame(&item.kind) || fc_core::kinds::group::is_group(&item.kind);
    if !has_content {
        let turn = fc_core::command::ItemTransform { board, item: item.id, rotation: Some(rotation), ..Default::default() };
        return Command::ItemTransform(turn);
    }
    let angle = rotation - item.transform.rotation;
    let op = DesignOp::Rotate(RotateOp { nodes: vec![NodeRef::Id(item.id)], center: item.transform.pos, angle });
    Command::Design(DesignCommand::Apply(DesignApply { board, ops: vec![op] }))
}

/// Opens the rename window for the selected layers (Ctrl+R).
pub fn open_rename(app: &mut FrankApp) {
    if !super::is_design_board(app) || app.sel.items.is_empty() {
        return;
    }
    let targets = app.sel.items.clone();
    let pattern = match targets.as_slice() {
        [only] => app.doc.item(*only).map(|item| item.name.clone()).unwrap_or_default(),
        _ => "$& $n".to_owned(),
    };
    app.design_ui.rename = RenameState { targets, pattern, is_focused: false };
}

/// The names `pattern` gives `count` layers named `current`: `$n` counts up from 1, `$N` down to 1, `$&` is the
/// layer's own name (Figma's batch rename).
pub fn batch_names(pattern: &str, current: &[String]) -> Vec<String> {
    let count = current.len();
    current
        .iter()
        .enumerate()
        .map(|(index, name)| {
            let named = pattern
                .replace("$&", name)
                .replace("$n", &(index + 1).to_string())
                .replace("$N", &(count - index).to_string());
            named.trim().chars().take(MAX_NAME_CHARS).collect()
        })
        .collect()
}

/// Draws the rename window while it has layers to rename.
pub fn show_rename(app: &mut FrankApp, ctx: &egui::Context) {
    if app.design_ui.rename.targets.is_empty() {
        return;
    }
    let mut is_done = false;
    let mut is_cancelled = false;
    let count = app.design_ui.rename.targets.len();
    let state = &mut app.design_ui.rename;
    let modal = egui::Modal::new(egui::Id::unique("fc-design-rename"))
        .frame(widgets::modal_frame())
        .backdrop_color(theme::overlay_scrim())
        .show(ctx, |ui| {
            ui.set_width(RENAME_WIDTH);
            let title = if count == 1 { "Rename layer".to_owned() } else { format!("Rename {count} layers") };
            ui.label(egui::RichText::new(title).font(theme::semibold(theme::UI_LG)).color(theme::text_primary()));
            let field = egui::TextEdit::singleline(&mut state.pattern).desired_width(f32::INFINITY);
            let response = ui.add(field);
            if !state.is_focused {
                response.request_focus();
                state.is_focused = true;
            }
            if count > 1 {
                let hint = "$& is the current name, $n counts up from 1, $N counts down.";
                ui.label(egui::RichText::new(hint).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
            }
            is_done = response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
            ui.horizontal(|ui| {
                let primary = widgets::ButtonKind::Primary;
                is_done |= widgets::button(ui, primary, widgets::ButtonSize::Medium, None, "Rename").clicked();
                let secondary = widgets::ButtonKind::Secondary;
                is_cancelled = widgets::button(ui, secondary, widgets::ButtonSize::Medium, None, "Cancel").clicked();
            });
        });
    if is_cancelled || modal.should_close() {
        app.design_ui.rename = RenameState::default();
        return;
    }
    if is_done {
        rename(app);
    }
}

/// Renames the window's layers by its pattern, as one `design_apply`.
fn rename(app: &mut FrankApp) {
    let state = std::mem::take(&mut app.design_ui.rename);
    let current: Vec<String> =
        state.targets.iter().map(|id| app.doc.item(*id).map(|item| item.name.clone()).unwrap_or_default()).collect();
    let names = batch_names(&state.pattern, &current);
    let ops = state
        .targets
        .iter()
        .zip(names)
        .filter(|(_, name)| !name.is_empty())
        .map(|(id, name)| {
            let props = NodeProps { name: Some(name), ..NodeProps::default() };
            DesignOp::Update(UpdateOp { node: NodeRef::Id(*id), props })
        })
        .collect::<Vec<_>>();
    if ops.is_empty() {
        return;
    }
    let apply = DesignApply { board: app.current, ops };
    canvas::emit(app, Command::Design(DesignCommand::Apply(apply)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_batch_rename_pattern_numbers_up_and_down_and_keeps_the_current_name() {
        let current = vec!["Row".to_owned(), "Row".to_owned(), "Card".to_owned()];
        assert_eq!(batch_names("Item $n", &current), ["Item 1", "Item 2", "Item 3"]);
        assert_eq!(batch_names("$& / $N", &current), ["Row / 3", "Row / 2", "Card / 1"]);
        assert_eq!(batch_names("  ", &current), ["", "", ""]);
    }
}

//! The component sections of the design properties panel (kit `Props/Instance`, `Props/ComponentMain`,
//! `Props/ComponentSet`, `Props/ComponentProperty`; the rows are in the Pencil frame `05d · Design components
//! system`):
//!
//! - an instance: `instance.rs` (header, swap, variants, properties, Changes list, Mixed, missing main);
//! - a main or a set: `main_panel.rs` (description, usage, variant properties, properties);
//! - a layer inside a main: `binding.rs` (which property drives its text and visibility, Make slot);
//! - a layer inside an instance: `instance.rs` (`part_panel`) and `slots.rs`.
//!
//! Every edit is one `design_apply` (`instance_set`, `instance_reset`, `variant_*`, `component_properties`,
//! `property_bind`, `slot`, `detach`), as agents send them.

mod binding;
pub(super) mod instance;
mod main_panel;
mod properties;
mod slots;
mod variants;

use super::{hint, section, wide_button};
use crate::app::FrankApp;
use crate::canvas;
use crate::design::component_picker::Kind;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::panel::HeaderAction;
use eframe::egui;
use fc_core::components::{ComponentRole, Group};
use fc_core::design_tree::{DesignApply, DesignCommand, DesignOp};
use fc_core::{BoardId, Command, Id, Item};

/// Width of a property's field (a select, a text field) next to its label (screen points).
const FIELD_WIDTH: f32 = 136.0;

/// What a section asks for once the panel is drawn.
enum Action {
    Op(Box<DesignOp>),
    /// Several operations as one undo step.
    Ops(Vec<DesignOp>),
    /// Open another page and select a node there.
    OpenPage(BoardId, Id),
    /// Open a picker or popover at a screen point.
    OpenPicker(Kind, egui::Pos2),
    SelectInstances(Id),
    AddVariant(Id),
    CopyAsInstance(Id),
    /// Reset one group of a layer of an instance.
    Reset(Id, Group),
}

/// The sections for a main, a set, an instance or a node inside either. Nothing for other items.
pub(super) fn section_for(app: &mut FrankApp, ui: &mut egui::Ui, item: &Item) {
    let mut actions = Vec::new();
    match item.component.clone() {
        None => binding::section_for(&app.doc, app.doc_revision, ui, item, &mut actions),
        Some(ComponentRole::Instance(_)) => {
            instance::panel(app, ui, &[item.id]);
            binding::section_for(&app.doc, app.doc_revision, ui, item, &mut actions);
            slots::part_section(&app.doc, ui, item, &mut actions);
        }
        Some(ComponentRole::Main(main)) => {
            let wants_focus = app.design_ui.component_sets.take_focus(item.id);
            main_panel::main_panel(app, ui, item, (&main, wants_focus), &mut actions);
        }
        Some(ComponentRole::Set(set)) => main_panel::set_panel(app, ui, item, &set, &mut actions),
        Some(ComponentRole::Part(part)) => {
            instance::part_panel(app, ui, item, part.source);
            slots::part_section(&app.doc, ui, item, &mut actions);
        }
    }
    run(app, actions);
}

/// Sends what the sections asked for.
fn run(app: &mut FrankApp, actions: Vec<Action>) {
    for action in actions {
        match action {
            Action::Op(op) => {
                let apply = DesignApply {
                    board: app.current,
                    ops: vec![*op],
                };
                canvas::emit(app, Command::Design(DesignCommand::Apply(apply)));
            }
            Action::Ops(ops) => {
                crate::design::components::apply_ops(app, ops, None);
            }
            Action::OpenPage(page, id) => {
                crate::design::open_design_space(app, page);
                app.sel.set(id);
            }
            Action::OpenPicker(kind, at) => crate::design::component_picker::open(app, kind, at),
            Action::SelectInstances(node) => crate::design::component_actions::select_all_instances(app, node),
            Action::AddVariant(node) => crate::design::component_actions::add_variant(app, node),
            Action::CopyAsInstance(node) => crate::design::component_actions::copy_as_instance(app, node),
            Action::Reset(node, group) => crate::design::component_actions::reset(app, node, Some(vec![group]), None),
        }
    }
}

/// The panel of a multi-selection of frames and components: "Combine as variants", and for several instances the
/// properties they share (`instance.rs`).
pub(super) fn combine_section(app: &mut FrankApp, ui: &mut egui::Ui) {
    let instances = crate::design::component_actions::selected_instances(app);
    if !instances.is_empty() {
        instance::panel(app, ui, &instances);
        return;
    }
    if crate::design::components::combinable(&app.doc, &app.sel.items).is_empty() {
        return;
    }
    section(ui, "Components", |ui| {
        if wide_button(ui, "Combine as variants (Ctrl+Alt+Shift+V)", true) {
            crate::design::components::combine_selection(app);
        }
    });
}

/// An operation to send.
fn op(op: DesignOp) -> Action {
    Action::Op(Box::new(op))
}

/// A component's name as a section title: violet, as the kit's `Props/Component` has it.
fn title(name: &str) -> (&str, egui::Color32) {
    (name, theme::text_component())
}

/// What the header buttons of an instance do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum InstanceButton {
    More,
    Detach,
    ResetChanges,
    GoToMain,
}

/// The header buttons of an instance, rightmost first, so they read Go to main, Reset, Detach, "…" left to right
/// (kit `Props/Instance`). Detach is left out for a copy of a component of another page, and Go to main for several
/// instances (`go_to_main` is `None`; `Some(false)` is a missing main).
pub(super) fn instance_buttons(
    can_detach: bool,
    has_changes: bool,
    go_to_main: Option<bool>,
) -> Vec<(InstanceButton, HeaderAction<'static>)> {
    let mut buttons = vec![(InstanceButton::More, HeaderAction::new(Icon::DotsThree, "More"))];
    if can_detach {
        buttons.push((
            InstanceButton::Detach,
            HeaderAction::new(Icon::LinkBreak, "Detach instance (Ctrl+Alt+B)"),
        ));
    }
    let reset = HeaderAction::new(Icon::ArrowCounterClockwise, "Reset all changes").enabled(has_changes);
    buttons.push((InstanceButton::ResetChanges, reset));
    if let Some(has_main) = go_to_main {
        let go = HeaderAction::new(Icon::Target, "Go to main component").enabled(has_main);
        buttons.push((InstanceButton::GoToMain, go));
    }
    buttons
}

/// The one button of a copy of a component of another page: the way to its source.
fn go_to_actions(is_linked: bool) -> Vec<HeaderAction<'static>> {
    if is_linked {
        vec![HeaderAction::new(Icon::Target, "Go to main component")]
    } else {
        Vec::new()
    }
}

/// What a copy of a component of another page says. The way to its source is the header's Go to main button.
fn linked_hint(ui: &mut egui::Ui) {
    hint(ui, "A copy of a component of another page. Change it there.");
}

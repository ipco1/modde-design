//! The component section of the design properties panel (kit G-06, `Props/Component`): for an instance its main's
//! name in violet as the section's title with the buttons Go to main component, Reset all changes and Detach beside
//! it, a select per variant property of its set, and a field per component property (a switch for a boolean, a text
//! field, a select of mains for an instance swap).
//! For a main, its variant values (editable, with "Add variant") and its properties (add, rename, default, delete);
//! for a node inside an instance, a way to its main. An instance also swaps its own main, to one of this page or of
//! another.
//!
//! Every edit is one `design_apply` (`instance_set`, `variant_*`, `component_properties`, `reset_overrides`,
//! `detach`, `slot`), as agents send them. The variant fields are `component/variants.rs`, the property fields
//! `component/properties.rs`, the slot and description parts `component/slots.rs`.

mod properties;
mod slots;
mod variants;

use super::panel::titled_section;
use super::{hint, section, section_with_action, wide_button};
use crate::app::FrankApp;
use crate::canvas;
use crate::theme;
use crate::icons::Icon;
use crate::widgets::panel::HeaderAction;
use crate::widgets::{self, SelectOption};
use eframe::egui;
use fc_core::components::{self, ComponentProperty, ComponentRole, PropertyKind, PropertyValue};
use fc_core::design_tree::apply::{DetachOp, InstanceResetOp, InstanceSetOp};
use fc_core::design_tree::{DesignApply, DesignCommand, DesignOp, NodeRef};
use fc_core::{BoardId, Command, Document, Id, Item};
use std::collections::BTreeMap;

/// Width of a property's field (a select, a text field) next to its label (screen points).
const FIELD_WIDTH: f32 = 136.0;

/// What the section asks for once the panel is drawn.
enum Action {
    Op(Box<DesignOp>),
    /// An operation, then select the node it named with this key.
    OpSelect(Box<DesignOp>, &'static str),
    Select(Id),
    /// Open another page and select a node there.
    OpenPage(BoardId, Id),
    /// Swap an instance to a component of another page.
    SwapToPage { instance: Id, page: BoardId, main: Id },
}

/// The section, for a main, a set, an instance or a node inside an instance. Nothing for other items.
pub(super) fn section_for(app: &mut FrankApp, ui: &mut egui::Ui, item: &Item) {
    let mut actions = Vec::new();
    let Some(role) = item.component.clone() else {
        // A plain frame inside a main can be made a slot.
        slots::frame_section(&app.doc, ui, item, &mut actions);
        run(app, actions);
        return;
    };
    if matches!(role, ComponentRole::Instance(_)) {
        crate::design::assets::refresh_library_pages(app);
    }
    match &role {
        ComponentRole::Instance(instance) => {
            let library = crate::design::assets::library_pages(app);
            instance_section(&app.doc, ui, item, instance, library, &mut actions);
        }
        ComponentRole::Main(main) => main_section(&app.doc, ui, item, main, &mut actions),
        ComponentRole::Set(set) => {
            let go_to_source = set.linked.as_ref().map(|link| Action::OpenPage(link.page, link.source));
            titled_section(ui, title(&item.name), &go_to_actions(go_to_source.is_some()), |ui, responses| {
                let count = app.doc.items.iter().filter(|other| other.frame == Some(item.id)).count();
                hint(ui, &format!("Component set, {count} variants"));
                match go_to_source {
                    Some(go) => {
                        linked_hint(ui);
                        if responses[0].clicked() {
                            actions.push(go);
                        }
                    }
                    None => {
                        variants::set_rows(ui, item, &mut actions);
                        slots::description_row(ui, item.id, set.description.as_deref(), &mut actions);
                    }
                }
            });
            if set.linked.is_none() {
                section(ui, "Properties", |ui| properties::editor(ui, &app.doc, item, &set.properties, &mut actions));
            }
        }
        ComponentRole::Part(part) => {
            let go = (Icon::Target, "Go to main component");
            section_with_action(ui, "Inside an instance", go, |ui, response| {
                hint(ui, "Changes here are kept as overrides of the instance.");
                if response.clicked() {
                    actions.push(Action::Select(part.source));
                }
            });
            slots::part_section(&app.doc, ui, item, &mut actions);
        }
    }
    run(app, actions);
}

/// Sends what the section asked for.
fn run(app: &mut FrankApp, actions: Vec<Action>) {
    for action in actions {
        match action {
            Action::Op(op) => {
                let apply = DesignApply { board: app.current, ops: vec![*op] };
                canvas::emit(app, Command::Design(DesignCommand::Apply(apply)));
            }
            Action::OpSelect(op, key) => {
                crate::design::components::apply_ops(app, vec![*op], Some(key));
            }
            Action::Select(id) => app.sel.set(id),
            Action::OpenPage(page, id) => {
                crate::design::open_design_space(app, page);
                app.sel.set(id);
            }
            Action::SwapToPage { instance, page, main } => {
                crate::design::components::swap_to_page(app, instance, page, main);
            }
        }
    }
}

/// The panel of a multi-selection of frames and components: "Combine as variants".
pub(super) fn combine_section(app: &mut FrankApp, ui: &mut egui::Ui) {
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
    Detach,
    ResetChanges,
    GoToMain,
}

/// The header buttons of an instance, rightmost first, so they read Go to main, Reset, Detach left to right (the
/// kit has the first and the last). Detach is left out for a copy of a component of another page.
pub(super) fn instance_buttons(
    can_detach: bool,
    has_changes: bool,
    has_main: bool,
) -> Vec<(InstanceButton, HeaderAction<'static>)> {
    let mut buttons = Vec::new();
    if can_detach {
        buttons.push((InstanceButton::Detach, HeaderAction::new(Icon::LinkBreak, "Detach instance (Ctrl+Alt+B)")));
    }
    let reset = HeaderAction::new(Icon::ArrowCounterClockwise, "Reset all changes").enabled(has_changes);
    buttons.push((InstanceButton::ResetChanges, reset));
    let go = HeaderAction::new(Icon::Target, "Go to main component").enabled(has_main);
    buttons.push((InstanceButton::GoToMain, go));
    buttons
}

/// The one button of a copy of a component of another page: the way to its source.
fn go_to_actions(is_linked: bool) -> Vec<HeaderAction<'static>> {
    if is_linked { vec![HeaderAction::new(Icon::Target, "Go to main component")] } else { Vec::new() }
}

fn instance_section(
    doc: &Document,
    ui: &mut egui::Ui,
    item: &Item,
    instance: &components::Instance,
    library: &[crate::design::components::LibraryPage],
    actions: &mut Vec<Action>,
) {
    let main = doc.item(instance.main);
    let main_name = main.map_or_else(|| "Missing main component".to_owned(), |main| main.name.clone());
    let node = NodeRef::Id(item.id);
    let has_changes = components::has_changes(doc, item.id);
    let buttons = instance_buttons(instance.source.is_none(), has_changes, main.is_some());
    let header: Vec<HeaderAction<'static>> = buttons.iter().map(|(_, action)| *action).collect();
    titled_section(ui, title(&main_name), &header, |ui, responses| {
        for ((button, _), response) in buttons.iter().zip(responses) {
            if !response.clicked() {
                continue;
            }
            match button {
                InstanceButton::Detach => actions.push(op(DesignOp::Detach(DetachOp { node: node.clone() }))),
                InstanceButton::ResetChanges => {
                    let reset = InstanceResetOp { node: node.clone(), groups: None, properties: None };
                    actions.push(op(DesignOp::InstanceReset(reset)));
                }
                InstanceButton::GoToMain => actions.push(go_to_main(doc, instance.main)),
            }
        }
        if instance.source.is_none() {
            variants::swap_row(ui, doc, item.id, instance.main, library, actions);
        }
        variant_rows(doc, ui, item.id, instance.main, actions);
        let definitions = definitions(doc, instance.main);
        for definition in &definitions {
            let value = instance.properties.get(&definition.name).unwrap_or(&definition.default);
            if let Some(value) = property_row(doc, ui, item.id, definition, value) {
                let properties = BTreeMap::from([(definition.name.clone(), value)]);
                actions.push(op(DesignOp::InstanceSet(InstanceSetOp {
                    node: node.clone(),
                    component: None,
                    variant: BTreeMap::new(),
                    properties,
                    overrides: BTreeMap::new(),
                    exposed: None,
                })));
            }
        }
    });
}

fn main_section(
    doc: &Document,
    ui: &mut egui::Ui,
    item: &Item,
    main: &components::MainComponent,
    actions: &mut Vec<Action>,
) {
    let instances: Vec<Id> = doc
        .items
        .iter()
        .filter(|other| components::instance(other).is_some_and(|instance| instance.main == item.id))
        .map(|other| other.id)
        .collect();
    let go_to_source = main.linked.as_ref().map(|link| Action::OpenPage(link.page, link.source));
    titled_section(ui, title(&item.name), &go_to_actions(go_to_source.is_some()), |ui, responses| {
        hint(ui, "Main component");
        match go_to_source {
            Some(go) => {
                linked_hint(ui);
                if responses[0].clicked() {
                    actions.push(go);
                }
            }
            None => {
                variants::main_rows(ui, doc, item, main, actions);
                slots::description_row(ui, item.id, main.description.as_deref(), actions);
            }
        }
        hint(ui, &format!("{} instances on this space", instances.len()));
        if let Some(first) = instances.first()
            && wide_button(ui, "Select an instance", true)
        {
            actions.push(Action::Select(*first));
        }
    });
    if main.linked.is_none() {
        let definitions = definitions(doc, item.id);
        section(ui, "Properties", |ui| properties::editor(ui, doc, item, &definitions, actions));
    }
}

/// What a copy of a component of another page says. The way to its source is the header's Go to main button.
fn linked_hint(ui: &mut egui::Ui) {
    hint(ui, "A copy of a component of another page. Change it there.");
}

/// The way to an instance's main: select it here, or open the page it lives on.
fn go_to_main(doc: &Document, main: Id) -> Action {
    match doc.item(main).and_then(components::linked) {
        Some(link) => Action::OpenPage(link.page, link.source),
        None => Action::Select(main),
    }
}

/// The properties of a main: its own, else its set's.
fn definitions(doc: &Document, main: Id) -> Vec<ComponentProperty> {
    let Some(item) = doc.item(main) else { return Vec::new() };
    if let Some(ComponentRole::Main(data)) = &item.component
        && !data.properties.is_empty()
    {
        return data.properties.clone();
    }
    match item.frame.and_then(|set| doc.item(set)).and_then(|set| set.component.as_ref()) {
        Some(ComponentRole::Set(set)) => set.properties.clone(),
        _ => Vec::new(),
    }
}

/// A select per variant property of the main's set, each listing the values its variants have.
fn variant_rows(doc: &Document, ui: &mut egui::Ui, instance: Id, main: Id, actions: &mut Vec<Action>) {
    let Some(ComponentRole::Main(current)) = doc.item(main).and_then(|main| main.component.as_ref()) else { return };
    let Some(set) = doc.item(main).and_then(|main| main.frame) else { return };
    let mut values: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for variant in doc.items.iter().filter(|other| other.frame == Some(set)) {
        let Some(ComponentRole::Main(other)) = &variant.component else { continue };
        for (name, value) in &other.variant {
            let list = values.entry(name.clone()).or_default();
            if !list.contains(value) {
                list.push(value.clone());
            }
        }
    }
    for (name, options) in &values {
        let Some(chosen) = current.variant.get(name) else { continue };
        let mut picked = options.iter().position(|option| option == chosen).unwrap_or_default();
        let choices: Vec<SelectOption<'_, usize>> =
            options.iter().enumerate().map(|(index, label)| SelectOption { value: index, label }).collect();
        let changed = widgets::property_row(ui, name, |ui| {
            widgets::select(ui, ("fc-variant", instance, name.as_str()), &mut picked, &choices, FIELD_WIDTH).changed()
        });
        if changed {
            let variant = BTreeMap::from([(name.clone(), options[picked].clone())]);
            actions.push(op(DesignOp::InstanceSet(InstanceSetOp {
                node: NodeRef::Id(instance),
                component: None,
                variant,
                properties: BTreeMap::new(),
                overrides: BTreeMap::new(),
                exposed: None,
            })));
        }
    }
}

/// One component property's field; returns the new value when the user changed it.
fn property_row(
    doc: &Document,
    ui: &mut egui::Ui,
    instance: Id,
    definition: &ComponentProperty,
    value: &PropertyValue,
) -> Option<PropertyValue> {
    widgets::property_row(ui, &definition.name, |ui| match (definition.kind, value) {
        (PropertyKind::Boolean, PropertyValue::Bool(is_on)) => {
            let mut is_on = *is_on;
            widgets::switch(ui, &mut is_on, "").changed().then_some(PropertyValue::Bool(is_on))
        }
        (PropertyKind::Text, PropertyValue::Text(text)) => {
            let mut text = text.clone();
            let field = egui::TextEdit::singleline(&mut text).desired_width(FIELD_WIDTH);
            ui.add(field).changed().then_some(PropertyValue::Text(text))
        }
        (PropertyKind::InstanceSwap, PropertyValue::Component(current)) => {
            let mains: Vec<(Id, String)> = doc
                .items
                .iter()
                .filter(|item| components::is_main(item))
                .map(|item| (item.id, item.name.clone()))
                .collect();
            let mut picked = *current;
            let choices: Vec<SelectOption<'_, Id>> =
                mains.iter().map(|(id, name)| SelectOption { value: *id, label: name.as_str() }).collect();
            let salt = ("fc-swap", instance, definition.name.as_str());
            let changed = widgets::select(ui, salt, &mut picked, &choices, FIELD_WIDTH).changed();
            changed.then_some(PropertyValue::Component(picked))
        }
        _ => {
            hint(ui, "—");
            None
        }
    })
}

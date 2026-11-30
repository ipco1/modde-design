//! The component section of the design properties panel (kit G-06, `Props/Component`): for an instance its main's
//! name in violet, Go to main component, Reset all changes and Detach, a select per variant property of its set, and
//! a field per component property (a switch for a boolean, a text field, a select of mains for an instance swap).
//! For a main, its variant and its properties; for a node inside an instance, a way to its main.
//!
//! Every edit is one `design_apply` (`instance_set`, `reset_overrides`, `detach`), as agents send them.

use super::super::{hint, section, wide_button};
use crate::app::FrankApp;
use crate::canvas;
use crate::theme;
use crate::widgets::{self, SelectOption};
use eframe::egui::{self, RichText};
use fc_core::components::{self, ComponentProperty, ComponentRole, PropertyKind, PropertyValue};
use fc_core::design_tree::apply::{DetachOp, InstanceSetOp, ResetOverridesOp};
use fc_core::design_tree::{DesignApply, DesignCommand, DesignOp, NodeRef};
use fc_core::{Command, Document, Id, Item};
use std::collections::BTreeMap;

/// Width of a property's field (a select, a text field) next to its label (screen points).
const FIELD_WIDTH: f32 = 136.0;

/// What the section asks for once the panel is drawn.
enum Action {
    Op(Box<DesignOp>),
    Select(Id),
}

/// The section, for a main, a set, an instance or a node inside an instance. Nothing for other items.
pub(super) fn section_for(app: &mut FrankApp, ui: &mut egui::Ui, item: &Item) {
    let Some(role) = item.component.clone() else { return };
    let mut actions = Vec::new();
    match &role {
        ComponentRole::Instance(instance) => instance_section(&app.doc, ui, item, instance, &mut actions),
        ComponentRole::Main(main) => main_section(&app.doc, ui, item, main, &mut actions),
        ComponentRole::Set(set) => {
            section(ui, "Component set", |ui| {
                let count = app.doc.items.iter().filter(|other| other.frame == Some(item.id)).count();
                hint(ui, &format!("{count} variants"));
                properties_list(ui, &set.properties);
            });
        }
        ComponentRole::Part(part) => {
            section(ui, "Inside an instance", |ui| {
                hint(ui, "Changes here are kept as overrides of the instance.");
                if wide_button(ui, "Go to main component", true) {
                    actions.push(Action::Select(part.source));
                }
            });
        }
    }
    for action in actions {
        match action {
            Action::Op(op) => {
                let apply = DesignApply { board: app.current, ops: vec![*op] };
                canvas::emit(app, Command::Design(DesignCommand::Apply(apply)));
            }
            Action::Select(id) => app.sel.set(id),
        }
    }
}

/// An operation to send.
fn op(op: DesignOp) -> Action {
    Action::Op(Box::new(op))
}

fn title(ui: &mut egui::Ui, name: &str) {
    let text = RichText::new(name).font(theme::semibold(theme::UI_SM)).color(theme::text_component());
    ui.label(text);
}

fn instance_section(
    doc: &Document,
    ui: &mut egui::Ui,
    item: &Item,
    instance: &components::Instance,
    actions: &mut Vec<Action>,
) {
    let main = doc.item(instance.main);
    let main_name = main.map_or_else(|| "Missing main component".to_owned(), |main| main.name.clone());
    let node = NodeRef::Id(item.id);
    section(ui, "Instance", |ui| {
        title(ui, &main_name);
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
                })));
            }
        }
        if main.is_some() && wide_button(ui, "Go to main component", true) {
            actions.push(Action::Select(instance.main));
        }
        let has_changes = !instance.overrides.is_empty() || !instance.properties.is_empty();
        if wide_button(ui, "Reset all changes", has_changes) {
            actions.push(op(DesignOp::ResetOverrides(ResetOverridesOp { node: node.clone(), keys: None })));
        }
        if instance.source.is_none() && wide_button(ui, "Detach instance (Ctrl+Alt+B)", true) {
            actions.push(op(DesignOp::Detach(DetachOp { node: node.clone() })));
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
    section(ui, "Main component", |ui| {
        title(ui, &item.name);
        for (name, value) in &main.variant {
            widgets::property_row(ui, name, |ui| hint(ui, value));
        }
        properties_list(ui, &definitions(doc, item.id));
        hint(ui, &format!("{} instances on this space", instances.len()));
        if let Some(first) = instances.first()
            && wide_button(ui, "Select an instance", true)
        {
            actions.push(Action::Select(*first));
        }
    });
}

fn properties_list(ui: &mut egui::Ui, definitions: &[ComponentProperty]) {
    for definition in definitions {
        let kind = match definition.kind {
            PropertyKind::Boolean => "Boolean",
            PropertyKind::Text => "Text",
            PropertyKind::InstanceSwap => "Instance swap",
        };
        widgets::property_row(ui, &definition.name, |ui| hint(ui, &format!("{kind} · {}", definition.target)));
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

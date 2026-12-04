//! The property popover (kit `Popover/EditProperty`): a component property's name, kind, default and, for an
//! instance swap, the preferred values the swap picker lists first. A slot's preferred components use the same list
//! (`Kind::SlotPreferred`).
//!
//! The name and the text default send their change when the field loses focus (Enter or a click elsewhere), never per
//! key. Each change is one `design_apply`: `component_properties` (`update`: `rename`, `default`, `preferred`) or
//! `slot` (`preferred`).

use super::component_picker::{Kind, Open, Outcome};
use super::components::apply_ops;
use crate::app::FrankApp;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, IconButtonSize, SelectOption};
use eframe::egui::{self, Key, Modifiers};
use fc_core::components::{self, ComponentProperty, ComponentRole, PropertyKind, PropertyValue};
use fc_core::design_tree::apply::{ComponentPropertiesOp, PropertyUpdate, SlotOp};
use fc_core::design_tree::{DesignOp, NodeRef};
use fc_core::{Document, Id};

/// Width of the popover (screen points); the kit's is 188 wide with 12 px of padding.
const WIDTH: f32 = 224.0;
/// Width of a field next to its label.
const FIELD_WIDTH: f32 = 128.0;
/// Rows of preferred values the list shows before it scrolls.
const LIST_HEIGHT: f32 = 168.0;

/// The property `name` as the main or set `component` defines it.
fn definition_of(doc: &Document, component: Id, name: &str) -> Option<ComponentProperty> {
    let own = match doc.item(component).and_then(components::role) {
        Some(ComponentRole::Main(main)) => main.properties.clone(),
        Some(ComponentRole::Set(set)) => set.properties.clone(),
        _ => Vec::new(),
    };
    let found = own.into_iter().find(|definition| definition.name == name);
    found.or_else(|| {
        components::definitions(doc, component)
            .into_iter()
            .find(|definition| definition.name == name)
    })
}

fn properties_op(component: Id, update: PropertyUpdate) -> DesignOp {
    DesignOp::ComponentProperties(ComponentPropertiesOp {
        node: NodeRef::Id(component),
        add: Vec::new(),
        update: vec![update],
        delete: Vec::new(),
        description: None,
    })
}

fn update_of(name: &str) -> PropertyUpdate {
    PropertyUpdate {
        name: name.to_owned(),
        rename: None,
        default: None,
        target: None,
        preferred: None,
    }
}

/// This page's mains for the default select and the preferred list: id and name.
fn mains(doc: &Document) -> Vec<(Id, String)> {
    doc.items
        .iter()
        .filter(|item| components::is_main(item) && components::linked(item).is_none())
        .map(|item| (item.id, super::component_actions::main_label(doc, item)))
        .collect()
}

pub(super) fn show(app: &mut FrankApp, ctx: &egui::Context, open: &mut Open) -> Outcome {
    let escape = ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
    let kind = open.kind.clone();
    let mut is_closed = escape;
    let area = egui::Area::new(egui::Id::unique("fc-component-property-popover"))
        .order(egui::Order::Foreground)
        .fixed_pos(open.at)
        .constrain(true)
        .show(ctx, |ui| {
            widgets::popover_frame().show(ui, |ui| {
                ui.set_width(WIDTH);
                ui.spacing_mut().item_spacing.y = 8.0;
                let title = match kind {
                    Kind::SlotPreferred { .. } => "Preferred components",
                    _ => "Edit property",
                };
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(title)
                            .font(theme::semibold(theme::UI_MD))
                            .color(theme::text_primary()),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        is_closed |= widgets::icon_button(ui, Icon::X, IconButtonSize::Small, false, "Close").clicked();
                    });
                });
                match &kind {
                    Kind::EditProperty { component, property } => {
                        if let Some(renamed) = property_fields(app, ui, open, *component, property) {
                            open.kind = Kind::EditProperty {
                                component: *component,
                                property: renamed,
                            };
                        }
                    }
                    Kind::SlotPreferred { slot } => slot_preferred_list(app, ui, *slot),
                    Kind::Swap { .. } | Kind::SwapProperty { .. } | Kind::SlotFill { .. } => {}
                }
            });
        });
    let is_outside_click = !open.is_fresh
        && ctx.input(|input| input.pointer.any_pressed())
        && ctx
            .pointer_interact_pos()
            .is_some_and(|pointer| !area.response.rect.contains(pointer));
    if is_closed || is_outside_click {
        Outcome::Close
    } else {
        Outcome::Keep
    }
}

/// The fields of one property. Returns the property's new name when it was renamed, so the popover follows it.
fn property_fields(
    app: &mut FrankApp,
    ui: &mut egui::Ui,
    open: &mut Open,
    component: Id,
    name: &str,
) -> Option<String> {
    let definition = definition_of(&app.doc, component, name)?;
    if open.is_fresh {
        open.buffer = definition.name.clone();
        open.default_buffer = match &definition.default {
            PropertyValue::Text(text) => text.clone(),
            PropertyValue::Bool(_) | PropertyValue::Component(_) => String::new(),
        };
    }
    let mut renamed = None;
    widgets::property_row(ui, "Name", |ui| {
        let field = widgets::Input::new(&mut open.buffer)
            .width(FIELD_WIDTH)
            .id_salt("fc-property-name")
            .show(ui);
        let new_name = open.buffer.trim().to_owned();
        if field.lost_focus() && !new_name.is_empty() && new_name != definition.name {
            let update = PropertyUpdate {
                rename: Some(new_name.clone()),
                ..update_of(&definition.name)
            };
            apply_ops(app, vec![properties_op(component, update)], None);
            renamed = Some(new_name);
        }
    });
    widgets::property_row(ui, "Kind", |ui| {
        let label = match definition.kind {
            PropertyKind::Boolean => "Boolean",
            PropertyKind::Text => "Text",
            PropertyKind::InstanceSwap => "Instance swap",
        };
        ui.label(
            egui::RichText::new(label)
                .font(theme::regular(theme::UI_SM))
                .color(theme::text_primary()),
        );
    });
    let current_name = renamed.clone().unwrap_or_else(|| definition.name.clone());
    default_row(app, ui, open, component, &current_name, &definition);
    if definition.kind == PropertyKind::InstanceSwap {
        preferred_list(
            app,
            ui,
            &PreferredFor::Property {
                component,
                name: current_name,
            },
            &definition.preferred,
        );
    }
    renamed
}

fn default_row(
    app: &mut FrankApp,
    ui: &mut egui::Ui,
    open: &mut Open,
    component: Id,
    name: &str,
    definition: &ComponentProperty,
) {
    let mut change = None;
    widgets::property_row(ui, "Default", |ui| match &definition.default {
        PropertyValue::Bool(is_on) => {
            let mut value = *is_on;
            if widgets::switch(ui, &mut value, "").changed() {
                change = Some(PropertyValue::Bool(value));
            }
        }
        PropertyValue::Text(text) => {
            let field = widgets::Input::new(&mut open.default_buffer)
                .width(FIELD_WIDTH)
                .id_salt("fc-property-default")
                .show(ui);
            if field.lost_focus() && open.default_buffer != *text {
                change = Some(PropertyValue::Text(open.default_buffer.clone()));
            }
        }
        PropertyValue::Component(current) => {
            let list = mains(&app.doc);
            let options: Vec<SelectOption<'_, Id>> = list
                .iter()
                .map(|(id, label)| SelectOption {
                    value: *id,
                    label: label.as_str(),
                })
                .collect();
            let mut picked = *current;
            if widgets::select(ui, "fc-property-default-swap", &mut picked, &options, FIELD_WIDTH).changed() {
                change = Some(PropertyValue::Component(picked));
            }
        }
    });
    if let Some(value) = change {
        let update = PropertyUpdate {
            default: Some(value),
            ..update_of(name)
        };
        apply_ops(app, vec![properties_op(component, update)], None);
    }
}

/// What a list of preferred values belongs to.
enum PreferredFor {
    Property { component: Id, name: String },
    Slot(Id),
}

/// "Preferred values": every main of this page with a check; the checked ones come first in the pickers.
fn preferred_list(app: &mut FrankApp, ui: &mut egui::Ui, owner: &PreferredFor, preferred: &[Id]) {
    ui.label(
        egui::RichText::new("Preferred values")
            .font(theme::semibold(theme::UI_SM))
            .color(theme::text_primary()),
    );
    let list = mains(&app.doc);
    let mut toggled = None;
    egui::ScrollArea::vertical()
        .max_height(LIST_HEIGHT)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            for (id, label) in &list {
                let mut is_checked = preferred.contains(id);
                if widgets::checkbox(ui, &mut is_checked, label).changed() {
                    toggled = Some((*id, is_checked));
                }
            }
            if list.is_empty() {
                ui.label(egui::RichText::new("No components on this page.").color(theme::text_secondary()));
            }
        });
    let Some((id, is_checked)) = toggled else { return };
    let mut next: Vec<Id> = preferred.to_vec();
    next.retain(|other| *other != id);
    if is_checked {
        next.push(id);
    }
    let refs: Vec<NodeRef> = next.into_iter().map(NodeRef::Id).collect();
    let op = match owner {
        PreferredFor::Property { component, name } => properties_op(
            *component,
            PropertyUpdate {
                preferred: Some(refs),
                ..update_of(name)
            },
        ),
        PreferredFor::Slot(slot) => DesignOp::Slot(SlotOp {
            node: NodeRef::Id(*slot),
            slot: None,
            children: None,
            preferred: Some(refs),
        }),
    };
    apply_ops(app, vec![op], None);
}

/// The preferred components of a slot of a main, from the layer's Component property section.
fn slot_preferred_list(app: &mut FrankApp, ui: &mut egui::Ui, slot: Id) {
    let preferred = slot_preferred_in_main(&app.doc, slot);
    preferred_list(app, ui, &PreferredFor::Slot(slot), &preferred);
}

/// The preferred components stored for a slot frame of a main.
pub fn slot_preferred_in_main(doc: &Document, slot: Id) -> Vec<Id> {
    let mut current = doc.item(slot).and_then(fc_core::design_tree::tree_parent);
    for _ in 0..fc_core::kinds::frame::MAX_DEPTH {
        let Some(item) = current.and_then(|id| doc.item(id)) else {
            return Vec::new();
        };
        if let Some(ComponentRole::Main(main)) = &item.component {
            return main.slot_preferred.get(&slot).cloned().unwrap_or_default();
        }
        current = fc_core::design_tree::tree_parent(item);
    }
    Vec::new()
}

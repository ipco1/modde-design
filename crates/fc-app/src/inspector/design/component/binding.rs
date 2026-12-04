//! The "Component property" section of a layer inside a main component (kit `Props/ComponentProperty`, C5.6, C7):
//! which property drives the layer's text, its visibility or (a nested instance) its main, with a button that makes a
//! property from the field, and "Make slot" for an empty frame. A slot shows its name, a way back, and its preferred
//! components.
//!
//! Each action is one `design_apply`: `property_bind` (bind, unbind, create) or `slot`.

use super::super::{hint, section, wide_button};
use super::Action;
use crate::design::component_picker::Kind;
use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets::{self, MenuRowKind};
use eframe::egui::{self, Align2, Sense, vec2};
use fc_core::components::{self, ComponentProperty, PropertyKind, Tree};
use fc_core::design_tree::apply::{BindField, PropertyBindOp, SlotOp};
use fc_core::design_tree::{DesignOp, NodeRef};
use fc_core::{Document, Id, Item, ItemKind};

/// Width of a binding row's field (screen points): the label takes a third of the 216 px column.
const FIELD_WIDTH: f32 = 136.0;
/// Width of the "create a property" button next to a field, and the gap a row puts between its widgets.
const CREATE_BUTTON: f32 = 24.0;
const ROW_GAP: f32 = 8.0;
/// Height of the chip of a bound property (4 px grid).
const CHIP_HEIGHT: f32 = 24.0;

/// Where a layer sits in its main: the main and the layer's key path below it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Home {
    main: Id,
    path: String,
}

/// The main (not a copy of another page's) a layer is inside, and its path. Built from the whole page's tree, so it
/// is cached per board revision.
fn home_of(doc: &Document, node: Id) -> Option<Home> {
    let tree = Tree::of(doc);
    let index = components::ItemIndex::of(doc);
    let main = tree.enclosing_main(&index, doc, node)?;
    if main == node || doc.item(main).is_some_and(|item| components::linked(item).is_some()) {
        return None;
    }
    let path = tree.path(doc, main, node)?;
    Some(Home { main, path })
}

fn cached_home(ctx: &egui::Context, doc: &Document, revision: u64, node: Id) -> Option<Home> {
    let key = egui::Id::unique("fc-binding-home").with(node);
    let cached: Option<(u64, Option<Home>)> = ctx.data(|data| data.get_temp(key));
    if let Some((cached_revision, home)) = cached
        && cached_revision == revision
    {
        return home;
    }
    let home = home_of(doc, node);
    ctx.data_mut(|data| data.insert_temp(key, (revision, home.clone())));
    home
}

/// The property of `kind` that drives the layer at `path`.
fn bound<'a>(definitions: &'a [ComponentProperty], path: &str, kind: PropertyKind) -> Option<&'a ComponentProperty> {
    definitions
        .iter()
        .find(|definition| definition.kind == kind && definition.target == path)
}

/// The section for a layer inside a main. Nothing elsewhere.
pub(super) fn section_for(doc: &Document, revision: u64, ui: &mut egui::Ui, item: &Item, actions: &mut Vec<Action>) {
    match &item.component {
        Some(
            components::ComponentRole::Main(_) | components::ComponentRole::Set(_) | components::ComponentRole::Part(_),
        ) => {
            return;
        }
        // A nested instance of an instance is that instance's part: its swap belongs to the outer instance.
        Some(components::ComponentRole::Instance(inner)) if inner.source.is_some() => return,
        Some(components::ComponentRole::Instance(_)) | None => {}
    }
    let Some(home) = cached_home(&ui.ctx().clone(), doc, revision, item.id) else {
        return;
    };
    let definitions = components::definitions(doc, home.main);
    section(ui, "Component property", |ui| {
        let layer = Layer {
            item,
            node: NodeRef::Id(item.id),
            path: home.path.as_str(),
            definitions: &definitions,
        };
        if let ItemKind::Text { .. } = item.kind {
            property_row(ui, &layer, ("Text", PropertyKind::Text, BindField::Text), actions);
        }
        property_row(
            ui,
            &layer,
            ("Visible", PropertyKind::Boolean, BindField::Visible),
            actions,
        );
        if components::instance(item).is_some() {
            property_row(
                ui,
                &layer,
                ("Swap", PropertyKind::InstanceSwap, BindField::Swap),
                actions,
            );
        }
        slot_rows(doc, ui, item, actions);
    });
}

/// A property for a field, not yet made: the layer's name, or "Visible"/"Swap" text when it has none, made unique.
fn free_name(definitions: &[ComponentProperty], wanted: &str) -> String {
    let base = if wanted.trim().is_empty() {
        "Property"
    } else {
        wanted.trim()
    };
    let numbered = (2..).map(|number| format!("{base} {number}"));
    std::iter::once(base.to_owned())
        .chain(numbered)
        .find(|name| !definitions.iter().any(|definition| definition.name == *name))
        .expect("the candidates never run out")
}

/// The layer a section edits and the properties of its main.
struct Layer<'a> {
    item: &'a Item,
    node: NodeRef,
    /// The layer's key path in the main.
    path: &'a str,
    definitions: &'a [ComponentProperty],
}

/// One row: the field's label, the kind of property that can drive it, and the field.
type Field<'a> = (&'a str, PropertyKind, BindField);

fn property_row(ui: &mut egui::Ui, layer: &Layer<'_>, (label, kind, field): Field<'_>, actions: &mut Vec<Action>) {
    let (item, definitions, node) = (layer.item, layer.definitions, &layer.node);
    let current = bound(definitions, layer.path, kind);
    let bind = |property: String, unbind: bool| {
        Action::Op(Box::new(DesignOp::PropertyBind(PropertyBindOp {
            node: node.clone(),
            field,
            property,
            unbind,
        })))
    };
    widgets::property_row(ui, label, |ui| match current {
        Some(definition) => {
            if chip(ui, &definition.name, Icon::ArrowsClockwise, "Unbind from the property") {
                actions.push(bind(definition.name.clone(), true));
            }
        }
        None => {
            let existing: Vec<&ComponentProperty> = definitions.iter().filter(|d| d.kind == kind).collect();
            let width = FIELD_WIDTH - CREATE_BUTTON - ROW_GAP;
            widgets::select_menu(ui, ("fc-bind", item.id, label), "Not bound", width, |ui| {
                if existing.is_empty() {
                    ui.label(egui::RichText::new("No property of this kind yet").color(theme::text_secondary()));
                }
                for definition in &existing {
                    if widgets::menu_row_verbatim(ui, MenuRowKind::Default, None, &definition.name, "").clicked() {
                        actions.push(bind(definition.name.clone(), false));
                        ui.close();
                    }
                }
            });
            let create = widgets::icon_button(
                ui,
                Icon::PlusCircle,
                widgets::IconButtonSize::Small,
                false,
                "Create property",
            );
            if create.clicked() {
                let wanted = if kind == PropertyKind::Text {
                    item.name.as_str()
                } else {
                    label
                };
                actions.push(bind(free_name(definitions, wanted), false));
            }
        }
    });
}

/// A violet chip with a name and a trailing icon button. Returns true when the icon button was clicked.
fn chip(ui: &mut egui::Ui, text: &str, icon: Icon, tooltip: &str) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(FIELD_WIDTH, CHIP_HEIGHT), Sense::click());
    let painter = ui.painter();
    painter.rect_filled(rect, theme::RADIUS_MD, theme::selection_component_subtle());
    let text_at = egui::pos2(rect.left() + 8.0, rect.center().y);
    painter.text(
        text_at,
        Align2::LEFT_CENTER,
        text,
        theme::regular(theme::UI_SM),
        theme::text_component(),
    );
    let icon_rect = egui::Rect::from_center_size(
        egui::pos2(rect.right() - 12.0, rect.center().y),
        egui::Vec2::splat(theme::ICON_SIZE),
    );
    icons::paint(painter, icon_rect, icon, theme::text_component());
    response.on_hover_text(tooltip).clicked()
}

/// The Make slot button of an empty frame, and the rows of a slot.
fn slot_rows(doc: &Document, ui: &mut egui::Ui, item: &Item, actions: &mut Vec<Action>) {
    let ItemKind::Frame(frame) = &item.kind else { return };
    if !frame.role.is_artboard() {
        return;
    }
    let node = NodeRef::Id(item.id);
    if frame.slot {
        let slot_op = |slot| {
            Action::Op(Box::new(DesignOp::Slot(SlotOp {
                node: node.clone(),
                slot: Some(slot),
                children: None,
                preferred: None,
            })))
        };
        if chip(ui, &format!("Slot · {}", item.name), Icon::X, "Remove slot") {
            actions.push(slot_op(false));
        }
        let preferred = crate::design::component_property_popover::slot_preferred_in_main(doc, item.id);
        let label = preferred_label(doc, &preferred);
        widgets::property_row(ui, "Preferred", |ui| {
            let response = widgets::select_field(ui, &label, FIELD_WIDTH, false);
            if response.clicked() {
                let anchor = super::instance::popover_anchor(&response);
                actions.push(Action::OpenPicker(Kind::SlotPreferred { slot: item.id }, anchor));
            }
        });
        hint(ui, "Empty in the main. Each instance fills its own.");
        return;
    }
    let is_empty = !doc.items.iter().any(|other| other.frame == Some(item.id));
    if wide_button(ui, "Make slot", is_empty) {
        actions.push(Action::Op(Box::new(DesignOp::Slot(SlotOp {
            node,
            slot: Some(true),
            children: None,
            preferred: None,
        }))));
    }
    if !is_empty {
        hint(ui, "Move its layers out first: a slot is empty in the component.");
    }
}

/// "Icon, Badge", or "None": the preferred components as the field shows them.
fn preferred_label(doc: &Document, preferred: &[Id]) -> String {
    let names: Vec<&str> = preferred
        .iter()
        .filter_map(|id| doc.item(*id))
        .map(|item| item.name.as_str())
        .collect();
    if names.is_empty() {
        "None".to_owned()
    } else {
        names.join(", ")
    }
}

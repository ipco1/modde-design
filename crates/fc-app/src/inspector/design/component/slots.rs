//! The slot and description parts of the component panel: "Make slot" / "Remove slot" on a frame inside a main
//! component, "Add" and "Clear content" on an instance's copy of a slot, and the Description field of a main or set.
//!
//! Every edit is one `design_apply` operation, as agents send them: `slot`, `insert` (with the slot as parent) and
//! `component_properties` (`design_tree/apply/components/slots.rs`, `properties.rs`). Layers dropped or pasted into a
//! slot go through the same `move` and paste commands as any frame.

use super::super::{hint, section, wide_button};
use super::variants::commit_field;
use super::{Action, FIELD_WIDTH, op};
use crate::widgets;
use eframe::egui;
use fc_core::components;
use fc_core::design_tree::apply::{ComponentPropertiesOp, ComponentSpec, InsertOp, SlotOp};
use fc_core::design_tree::{DesignOp, NodeProps, NodeRef, NodeSpec, NodeType};
use fc_core::{Document, Id, Item, ItemKind};

/// Most components the slot's "Add" rows list.
// ponytail: invented UI (the kit has no slot panel): a row per main of the page, the first few. A picker with search
// belongs with the assets quick insert (G2.4) when that lands.
const MAX_ADD_ROWS: usize = 6;

/// The Description field of a main or a set (G10.3): what the component is for, as context for agents.
pub(super) fn description_row(ui: &mut egui::Ui, component: Id, current: Option<&str>, actions: &mut Vec<Action>) {
    let salt = ("fc-component-description", component);
    let typed = widgets::property_row(ui, "Description", |ui| {
        commit_field(ui, salt, current.unwrap_or(""), FIELD_WIDTH)
    });
    if let Some(description) = typed {
        let properties = ComponentPropertiesOp {
            node: NodeRef::Id(component),
            add: Vec::new(),
            update: Vec::new(),
            delete: Vec::new(),
            description: Some(description),
        };
        actions.push(op(DesignOp::ComponentProperties(properties)));
    }
}

/// The Slot section of a plain frame inside a main component: Make slot, or Remove slot. Nothing for a frame
/// elsewhere.
pub(super) fn frame_section(doc: &Document, ui: &mut egui::Ui, item: &Item, actions: &mut Vec<Action>) {
    let ItemKind::Frame(frame) = &item.kind else { return };
    if !frame.role.is_artboard() || !is_in_editable_main(doc, item) {
        return;
    }
    let node = NodeRef::Id(item.id);
    section(ui, "Slot", |ui| {
        if frame.slot {
            hint(ui, "Every instance fills this slot with its own content. Its layout and style follow this frame.");
            if wide_button(ui, "Remove slot", true) {
                actions.push(op(DesignOp::Slot(SlotOp { node, slot: Some(false), children: None, preferred: None })));
            }
        } else {
            let is_empty = !doc.items.iter().any(|other| other.frame == Some(item.id));
            hint(ui, "A slot is an empty frame that each instance fills with its own content.");
            if wide_button(ui, "Make slot", is_empty) {
                actions.push(op(DesignOp::Slot(SlotOp { node, slot: Some(true), children: None, preferred: None })));
            }
            if !is_empty {
                hint(ui, "Move its layers out first: a slot is empty in the component.");
            }
        }
    });
}

/// The Slot section of an instance's copy of a slot: add a component to it, or clear what it holds. Layers can also be
/// dragged in the layers panel or pasted into it.
pub(super) fn part_section(doc: &Document, ui: &mut egui::Ui, item: &Item, actions: &mut Vec<Action>) {
    if !components::is_slot_part(item) {
        return;
    }
    let node = NodeRef::Id(item.id);
    section(ui, "Slot", |ui| {
        hint(ui, "This instance's own content goes here. The slot's layout and style follow the main component.");
        let mains = doc.items.iter().filter(|main| components::is_main(main) && !main.is_hidden).take(MAX_ADD_ROWS);
        for main in mains {
            if wide_button(ui, &format!("Add {}", main.name), true) {
                actions.push(op(DesignOp::Insert(InsertOp {
                    parent: Some(node.clone()),
                    index: None,
                    node: NodeSpec {
                        node_type: NodeType::Instance,
                        key: None,
                        props: NodeProps::default(),
                        children: Vec::new(),
                        component: ComponentSpec { component: Some(NodeRef::Id(main.id)), ..ComponentSpec::default() },
                    },
                })));
            }
        }
        let has_content = doc.items.iter().any(|other| other.frame == Some(item.id));
        if wide_button(ui, "Clear content", has_content) {
            actions.push(op(DesignOp::Slot(SlotOp { node, slot: None, children: Some(Vec::new()), preferred: None })));
        }
    });
}

/// Whether the frame is inside a main component of this page that can be edited (not a copy of another page's).
fn is_in_editable_main(doc: &Document, item: &Item) -> bool {
    let mut current = item.group.or(item.frame);
    for _ in 0..fc_core::kinds::frame::MAX_DEPTH {
        let Some(holder) = current.and_then(|id| doc.item(id)) else { return false };
        if components::is_main(holder) {
            return components::linked(holder).is_none();
        }
        current = holder.group.or(holder.frame);
    }
    false
}

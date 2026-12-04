//! The slot and description parts of the component panels: the Description field of a main or set, and the Slot
//! section of an instance's copy of a slot (Fill slot opens the slot picker, Reset slot clears the content). Making a
//! frame a slot is in `binding.rs`, with the layer's other component properties.
//!
//! Every edit is one `design_apply` operation, as agents send them: `component_properties` (`description`), `insert`
//! with the slot as parent (the picker) and `instance_reset` with the `slot` group.

use super::super::{hint, section, wide_button};
use super::{Action, op};
use crate::design::component_picker::Kind;
use crate::theme;
use eframe::egui;
use fc_core::components::{self, Group};
use fc_core::design_tree::apply::ComponentPropertiesOp;
use fc_core::design_tree::{DesignOp, NodeRef};
use fc_core::{Document, Id, Item};

/// Lines the description box shows.
const DESCRIPTION_ROWS: usize = 2;

/// The Description field of a main or a set (G10.3): what the component is for, as context for agents. It sends its
/// text when the field loses focus.
pub(super) fn description_row(ui: &mut egui::Ui, component: Id, current: Option<&str>, actions: &mut Vec<Action>) {
    let id = ui.make_persistent_id(("fc-component-description", component));
    let current = current.unwrap_or("");
    let mut buffer: String = ui.data(|data| data.get_temp(id)).unwrap_or_else(|| current.to_owned());
    let field = egui::TextEdit::multiline(&mut buffer)
        .hint_text(egui::RichText::new("Add a description").color(theme::text_secondary()))
        .font(theme::regular(theme::UI_SM))
        .desired_rows(DESCRIPTION_ROWS)
        .desired_width(f32::INFINITY);
    let response = ui.add(field);
    if response.has_focus() {
        ui.data_mut(|data| data.insert_temp(id, buffer));
        return;
    }
    ui.data_mut(|data| data.remove_temp::<String>(id));
    if response.lost_focus() && buffer != current {
        let properties = ComponentPropertiesOp {
            node: NodeRef::Id(component),
            add: Vec::new(),
            update: Vec::new(),
            delete: Vec::new(),
            description: Some(buffer),
        };
        actions.push(op(DesignOp::ComponentProperties(properties)));
    }
}

/// The Slot section of an instance's copy of a slot: Fill slot opens the picker, Reset slot clears what the instance
/// put there. Layers can also be dragged in the layers panel or pasted into it.
pub(super) fn part_section(doc: &Document, ui: &mut egui::Ui, item: &Item, actions: &mut Vec<Action>) {
    if !components::is_slot_part(item) {
        return;
    }
    section(ui, "Slot", |ui| {
        // ponytail: invented (the kit shows the slot picker, not what opens it): a button in the slot's panel.
        hint(
            ui,
            "This instance's own content goes here. The slot's layout and style follow the main component.",
        );
        let anchor = ui.next_widget_position();
        if wide_button(ui, "Fill slot…", true) {
            let at = anchor - egui::vec2(crate::theme::PANEL_RIGHT_WIDTH + 256.0, 0.0);
            actions.push(Action::OpenPicker(Kind::SlotFill { slot: item.id }, at));
        }
        let has_content = doc.items.iter().any(|other| other.frame == Some(item.id));
        if wide_button(ui, "Reset slot", has_content) {
            actions.push(Action::Reset(item.id, Group::Slot));
        }
    });
}

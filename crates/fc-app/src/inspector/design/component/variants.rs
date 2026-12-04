//! The variant parts of the component panels: a variant main's own values (kit `Props/ComponentMain`), a set's
//! "Default" and "Variant properties" rows with the warning for repeated combinations (`Props/ComponentSet`, C5.4).
//!
//! Every edit is one `design_apply` operation: `variant_set`, `variant_rename` (`design_tree/apply/components/
//! variants.rs`).

use super::super::{hint, section_with_actions};
use super::{Action, FIELD_WIDTH, op};
use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets::panel::HeaderAction;
use crate::widgets::{self, MenuRowKind, SelectOption};
use eframe::egui::{self, Align2, Sense, vec2};
use fc_core::components::{ComponentRole, MainComponent};
use fc_core::design_tree::NodeRef;
use fc_core::design_tree::apply::{VariantRenameOp, VariantSetOp};
use fc_core::{Document, Id, Item};
use std::collections::BTreeMap;

/// Space between the name and the value field of a variant row (screen points).
const FIELD_GAP: f32 = 8.0;
/// Height of a variant property's row (4 px grid) and the inset of its handle.
const ROW_HEIGHT: f32 = 28.0;
const ROW_INSET: f32 = 8.0;
const ROW_GAP: f32 = 8.0;
/// Name of a variant property made by "Add variant property", and its value (Figma's).
const NEW_PROPERTY: &str = "Property";
const NEW_VALUE: &str = "Default";

/// A text field that sends its text when the user leaves it (Enter, or a click elsewhere), not on every key: a
/// rename that fails half-typed (an empty or repeated name) would undo the typing.
pub(super) fn commit_field(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    current: &str,
    width: f32,
) -> Option<String> {
    commit_field_focused(ui, id_salt, current, width, false)
}

/// [`commit_field`] that takes the keyboard focus when `wants_focus` (a variant just added: its value is typed
/// next).
pub(super) fn commit_field_focused(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    current: &str,
    width: f32,
    wants_focus: bool,
) -> Option<String> {
    let id = ui.make_persistent_id(id_salt);
    let mut buffer: String = ui.data(|data| data.get_temp(id)).unwrap_or_else(|| current.to_owned());
    let response = ui.add(egui::TextEdit::singleline(&mut buffer).desired_width(width));
    if wants_focus {
        response.request_focus();
    }
    if response.has_focus() {
        ui.data_mut(|data| data.insert_temp(id, buffer));
        return None;
    }
    ui.data_mut(|data| data.remove_temp::<String>(id));
    let text = buffer.trim();
    (response.lost_focus() && text != current).then(|| text.to_owned())
}

/// A main's variant values as two fields per property (name, value). Inside a set the property's name is the
/// set's: it changes for every variant from the set's "Variant properties" rows.
pub(super) fn main_rows(
    ui: &mut egui::Ui,
    doc: &Document,
    item: &Item,
    (main, wants_focus): (&MainComponent, bool),
    actions: &mut Vec<Action>,
) {
    let node = NodeRef::Id(item.id);
    for (name, value) in &main.variant {
        ui.horizontal(|ui| {
            let width = ((ui.available_width() - FIELD_GAP) / 2.0).max(FIELD_WIDTH / 2.0);
            ui.add_enabled_ui(!is_in_set(doc, item), |ui| {
                if let Some(new_name) = commit_field(ui, ("fc-variant-name", item.id, name), name, width) {
                    actions.push(op(fc_core::design_tree::DesignOp::VariantRename(VariantRenameOp {
                        node: node.clone(),
                        property: name.clone(),
                        to: Some(new_name),
                        values: BTreeMap::new(),
                    })));
                }
            });
            if let Some(new_value) =
                commit_field_focused(ui, ("fc-variant-value", item.id, name), value, width, wants_focus)
            {
                let values = BTreeMap::from([(name.clone(), new_value)]);
                actions.push(op(fc_core::design_tree::DesignOp::VariantSet(VariantSetOp {
                    node: node.clone(),
                    values,
                    remove: Vec::new(),
                    make_default: false,
                })));
            }
        });
    }
    if !is_in_set(doc, item) {
        hint(ui, "Combine components as variants with Ctrl+Alt+Shift+V.");
    }
}

/// The variants of a set: their ids and values, in the set's order (the first is the default).
fn variants_of(doc: &Document, set: Id) -> Vec<(Id, BTreeMap<String, String>)> {
    doc.items
        .iter()
        .filter(|item| item.frame == Some(set) && item.group.is_none())
        .filter_map(|item| match &item.component {
            Some(ComponentRole::Main(main)) => Some((item.id, main.variant.clone())),
            _ => None,
        })
        .collect()
}

/// "primary, default": a variant's values as a row shows them.
fn values_label(values: &BTreeMap<String, String>) -> String {
    values.values().cloned().collect::<Vec<_>>().join(", ")
}

/// The "Default" row of a set: which variant a new instance shows. Picking another moves it to the top left.
pub(super) fn default_row(ui: &mut egui::Ui, doc: &Document, set: &Item, actions: &mut Vec<Action>) {
    let variants = variants_of(doc, set.id);
    let Some((first, values)) = variants.first() else {
        return;
    };
    let labels: Vec<String> = variants.iter().map(|(_, values)| values_label(values)).collect();
    let mut picked = 0;
    let options: Vec<SelectOption<'_, usize>> = labels
        .iter()
        .enumerate()
        .map(|(index, label)| SelectOption { value: index, label })
        .collect();
    let _ = first;
    let is_changed = widgets::property_row(ui, "Default", |ui| {
        widgets::select(ui, ("fc-default-variant", set.id), &mut picked, &options, FIELD_WIDTH).changed()
    });
    if is_changed && picked != 0 {
        let make_default = VariantSetOp {
            node: NodeRef::Id(variants[picked].0),
            values: BTreeMap::new(),
            remove: Vec::new(),
            make_default: true,
        };
        actions.push(op(fc_core::design_tree::DesignOp::VariantSet(make_default)));
    }
    let _ = values;
}

/// The properties of a set's variants, each with how many values it has. Repeated combinations get a warning.
pub(super) fn variant_properties(doc: &Document, ui: &mut egui::Ui, set: &Item, actions: &mut Vec<Action>) {
    let variants = variants_of(doc, set.id);
    let mut values: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (_, variant) in &variants {
        for (name, value) in variant {
            let list = values.entry(name.clone()).or_default();
            if !list.contains(value) {
                list.push(value.clone());
            }
        }
    }
    let add = HeaderAction::new(Icon::Plus, "Add variant property");
    section_with_actions(ui, "Variant properties", &[add], |ui, responses| {
        if responses[0].clicked() {
            actions.push(op_for_all(&variants, |id| add_property_op(id, &free_name(&values))));
        }
        for (name, list) in &values {
            variant_property_row(ui, set.id, name, list.len(), &variants, actions);
        }
        if values.is_empty() {
            hint(ui, "No variant properties yet.");
        }
        if let Some(text) = duplicate_warning(&variants) {
            warning(ui, &text);
        }
    });
}

/// One operation per variant of the set, so a change to a property reaches all of them in one undo step.
fn op_for_all(
    variants: &[(Id, BTreeMap<String, String>)],
    make: impl Fn(Id) -> fc_core::design_tree::DesignOp,
) -> Action {
    Action::Ops(variants.iter().map(|(id, _)| make(*id)).collect())
}

fn add_property_op(variant: Id, name: &str) -> fc_core::design_tree::DesignOp {
    let values = BTreeMap::from([(name.to_owned(), NEW_VALUE.to_owned())]);
    fc_core::design_tree::DesignOp::VariantSet(VariantSetOp {
        node: NodeRef::Id(variant),
        values,
        remove: Vec::new(),
        make_default: false,
    })
}

/// `Property`, `Property 2`… the first name the set's variants don't have.
fn free_name(existing: &BTreeMap<String, Vec<String>>) -> String {
    let numbered = (2..).map(|number| format!("{NEW_PROPERTY} {number}"));
    std::iter::once(NEW_PROPERTY.to_owned())
        .chain(numbered)
        .find(|name| !existing.contains_key(name))
        .expect("the candidates never run out")
}

/// One row (kit `Props/ComponentSet` Variant properties): handle, diamond, name, "4 values", and a "…" menu.
fn variant_property_row(
    ui: &mut egui::Ui,
    set: Id,
    name: &str,
    value_count: usize,
    variants: &[(Id, BTreeMap<String, String>)],
    actions: &mut Vec<Action>,
) {
    let renaming = ui.make_persistent_id(("fc-renaming-variant-property", set, name));
    let is_renaming: bool = ui.data(|data| data.get_temp(renaming)).unwrap_or(false);
    if is_renaming {
        if let Some(new_name) = commit_field(ui, ("fc-variant-property-name", set, name), name, FIELD_WIDTH) {
            ui.data_mut(|data| data.insert_temp(renaming, false));
            let rename = VariantRenameOp {
                node: NodeRef::Id(set),
                property: name.to_owned(),
                to: Some(new_name),
                values: BTreeMap::new(),
            };
            actions.push(op(fc_core::design_tree::DesignOp::VariantRename(rename)));
        }
        return;
    }
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::hover());
    let painter = ui.painter();
    let handle = egui::Rect::from_center_size(
        egui::pos2(rect.left() + ROW_INSET + theme::ICON_SIZE / 2.0, rect.center().y),
        egui::Vec2::splat(theme::ICON_SIZE),
    );
    icons::paint(painter, handle, Icon::DotsSixVertical, theme::icon_disabled());
    let diamond = handle.translate(vec2(theme::ICON_SIZE + ROW_GAP / 2.0, 0.0));
    icons::paint(painter, diamond, Icon::Diamond, theme::selection_component());
    let name_at = egui::pos2(diamond.right() + ROW_GAP, rect.center().y);
    painter.text(
        name_at,
        Align2::LEFT_CENTER,
        name,
        theme::regular(theme::UI_SM),
        theme::text_primary(),
    );
    let more_rect = egui::Rect::from_center_size(
        egui::pos2(rect.right() - theme::ICON_BUTTON_SIZE / 2.0, rect.center().y),
        egui::Vec2::splat(theme::ICON_BUTTON_SIZE),
    );
    let count = format!("{value_count} {}", if value_count == 1 { "value" } else { "values" });
    let count_at = egui::pos2(more_rect.left() - ROW_GAP / 2.0, rect.center().y);
    painter.text(
        count_at,
        Align2::RIGHT_CENTER,
        count,
        theme::regular(theme::UI_SM),
        theme::text_secondary(),
    );
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(more_rect));
    let more = widgets::icon_button(
        &mut child,
        Icon::DotsThree,
        widgets::IconButtonSize::Small,
        false,
        "More",
    );
    egui::Popup::menu(&more)
        .frame(widgets::overlay::menu_frame())
        .width(176.0)
        .show(|ui| {
            if widgets::menu_row(ui, MenuRowKind::Default, None, "Rename property", "").clicked() {
                ui.data_mut(|data| data.insert_temp(renaming, true));
                ui.close();
            }
            if widgets::menu_row(ui, MenuRowKind::Danger, None, "Delete property", "").clicked() {
                actions.push(op_for_all(variants, |id| {
                    fc_core::design_tree::DesignOp::VariantSet(VariantSetOp {
                        node: NodeRef::Id(id),
                        values: BTreeMap::new(),
                        remove: vec![name.to_owned()],
                        make_default: false,
                    })
                }));
                ui.close();
            }
        });
}

/// "2 variants are Type=primary, State=hover. Rename one so instances can pick it.", for the first repeated
/// combination.
fn duplicate_warning(variants: &[(Id, BTreeMap<String, String>)]) -> Option<String> {
    for (index, (_, values)) in variants.iter().enumerate() {
        let repeats = variants.iter().skip(index).filter(|(_, other)| other == values).count();
        if repeats > 1 {
            let combination: Vec<String> = values.iter().map(|(name, value)| format!("{name}={value}")).collect();
            return Some(format!(
                "{repeats} variants are {}. Rename one so instances can pick it.",
                combination.join(", ")
            ));
        }
    }
    None
}

/// A warning box (`Notice`-like, inside a panel): the warning icon and the text on the input fill.
fn warning(ui: &mut egui::Ui, text: &str) {
    let width = ui.available_width();
    let wrap = width - 2.0 * ROW_INSET - theme::ICON_SIZE - ROW_GAP;
    let galley = ui.painter().layout(
        text.to_owned(),
        theme::regular(theme::UI_SM),
        theme::text_primary(),
        wrap,
    );
    let (rect, _) = ui.allocate_exact_size(vec2(width, galley.size().y + 2.0 * ROW_INSET), Sense::hover());
    ui.painter().rect_filled(rect, theme::RADIUS_MD, theme::bg_input());
    let icon_rect = egui::Rect::from_min_size(
        rect.min + vec2(ROW_INSET, ROW_INSET),
        egui::Vec2::splat(theme::ICON_SIZE),
    );
    icons::paint(ui.painter(), icon_rect, Icon::Warning, theme::warning());
    ui.painter().galley(
        egui::pos2(icon_rect.right() + ROW_GAP, rect.top() + ROW_INSET),
        galley,
        theme::text_primary(),
    );
}

fn is_in_set(doc: &Document, item: &Item) -> bool {
    item.frame
        .and_then(|frame| doc.item(frame))
        .is_some_and(|holder| matches!(holder.component, Some(ComponentRole::Set(_))))
}

//! Fills (gradients), effects (shadows, blurs) and the width of each side of the border of a Design
//! multi-selection (B5.1). A list the layers share shows with the same rows as a single layer; layers whose lists
//! differ show "Mixed", and the "+" button still adds to every one of them. Each change is one `design_apply` batch
//! with one update per layer (`fills`, `effects` and `stroke_widths` of `NodeProps`).

use super::super::super::design_paint::{NEW_BLUR, PaintVariables, effect_rows, fill_list, new_fill_choices};
use super::super::super::menu_popup;
use super::super::{hint, section, section_with_action, wide_button};
use super::super::MAX_STROKE_WIDTH;
use super::{Action, field, number_updates, uniform, updates};
use crate::icons::Icon;
use eframe::egui;
use fc_core::design_tree::spec::NumberValue;
use fc_core::design_tree::{DesignOp, NodeProps};
use fc_core::paint::{
    Effect, EffectKind, Fill, Shadow, SideWidths, SideWidthsUpdate, takes_effects, takes_fill_layers,
};
use fc_core::{Item, ItemKind};

/// The side fields in the order they are laid out, with the index in `SideWidths::to_array` and the label.
const SIDE_FIELDS: [(usize, &str); 4] = [(0, "Top"), (1, "Right"), (2, "Bottom"), (3, "Left")];

pub(super) fn section_for(
    ui: &mut egui::Ui,
    context: &PaintVariables<'_>,
    items: &[&Item],
    actions: &mut Vec<Action>,
) {
    if items.iter().all(|item| takes_fill_layers(&item.kind)) {
        fills_section(ui, context, items, actions);
    }
    if items.iter().all(|item| takes_effects(&item.kind)) {
        effects_section(ui, context, items, actions);
    }
    if items.iter().all(|item| takes_sides(item)) {
        stroke_section(ui, items, actions);
    }
}

/// Only rectangles and frames take a border width per side.
fn takes_sides(item: &Item) -> bool {
    matches!(item.kind, ItemKind::Rect { .. } | ItemKind::Frame(_))
}

fn fills_section(ui: &mut egui::Ui, context: &PaintVariables<'_>, items: &[&Item], actions: &mut Vec<Action>) {
    section_with_action(ui, "Fills", (Icon::Plus, "Add a fill to every layer"), |ui, add| {
        let mut added = None;
        menu_popup(add, |ui| {
            for (label, fill) in new_fill_choices(items[0].style.fill) {
                if ui.button(label).clicked() {
                    added = Some(fill);
                }
            }
        });
        let Some(mut fills) = shared_fills(items) else {
            hint(ui, "Mixed: the layers have different fills.");
            if let Some(fill) = &added {
                actions.push(Ok(append_fill(items, fill)));
            }
            if wide_button(ui, "Remove all fills", true) {
                actions.push(Ok(replace_fills(items, &[])));
            }
            return;
        };
        if fills.is_empty() && added.is_none() {
            hint(ui, "Gradients and solid fills stack over the base fill.");
        }
        let mut is_changed = fill_list(ui, items[0].id, &mut fills, context);
        if let Some(fill) = added {
            fills.push(fill);
            is_changed = true;
        }
        if is_changed {
            actions.push(Ok(replace_fills(items, &fills)));
        }
    });
}

fn effects_section(ui: &mut egui::Ui, context: &PaintVariables<'_>, items: &[&Item], actions: &mut Vec<Action>) {
    section_with_action(ui, "Effects", (Icon::Plus, "Add an effect to every layer"), |ui, add| {
        let mut added = None;
        menu_popup(add, |ui| {
            let choices = [
                ("Drop shadow", EffectKind::DropShadow(Shadow::new_drop())),
                ("Inner shadow", EffectKind::InnerShadow(Shadow::new_drop())),
                ("Layer blur", EffectKind::LayerBlur { radius: NEW_BLUR }),
                ("Background blur", EffectKind::BackgroundBlur { radius: NEW_BLUR }),
            ];
            for (label, kind) in choices {
                if ui.button(label).clicked() {
                    added = Some(Effect { kind, is_visible: true });
                }
            }
        });
        let Some(mut effects) = shared_effects(items) else {
            hint(ui, "Mixed: the layers have different effects.");
            if let Some(effect) = &added {
                actions.push(Ok(append_effect(items, effect)));
            }
            if wide_button(ui, "Remove all effects", true) {
                actions.push(Ok(replace_effects(items, &[])));
            }
            return;
        };
        if effects.is_empty() && added.is_none() {
            hint(ui, "Shadows and blurs.");
        }
        let mut is_changed = false;
        let mut removed = None;
        for (index, effect) in effects.iter_mut().enumerate() {
            ui.push_id(("fc-design-bulk-effect", items[0].id, index), |ui| {
                is_changed |= effect_rows(ui, effect, &mut removed, index, context);
            });
        }
        if let Some(index) = removed {
            effects.remove(index);
            is_changed = true;
        }
        if let Some(effect) = added {
            effects.push(effect);
            is_changed = true;
        }
        if is_changed {
            actions.push(Ok(replace_effects(items, &effects)));
        }
    });
}

fn stroke_section(ui: &mut egui::Ui, items: &[&Item], actions: &mut Vec<Action>) {
    section(ui, "Stroke width", |ui| {
        let largest = |item: &Item| sides_of(item).largest();
        let all_sides = uniform(items, largest).map(|value| value.to_string());
        if let Some(expression) = field(ui, "All sides", all_sides, "0") {
            actions.push(all_sides_updates(items, &expression));
        }
        for (side, label) in SIDE_FIELDS {
            let shown = uniform(items, |item| sides_of(item).to_array()[side]).map(|value| value.to_string());
            if let Some(expression) = field(ui, label, shown, "0") {
                actions.push(side_updates(items, side, label, &expression));
            }
        }
    });
}

/// The fills every layer has when they all have the same, else `None` (shown as "Mixed").
pub(super) fn shared_fills(items: &[&Item]) -> Option<Vec<Fill>> {
    let fills_of =
        |item: &Item| -> Vec<Fill> { item.paint.as_ref().map(|paint| paint.fills.clone()).unwrap_or_default() };
    uniform(items, fills_of)
}

/// The effects every layer has when they all have the same, else `None` (shown as "Mixed").
pub(super) fn shared_effects(items: &[&Item]) -> Option<Vec<Effect>> {
    let effects_of =
        |item: &Item| -> Vec<Effect> { item.paint.as_ref().map(|paint| paint.effects.clone()).unwrap_or_default() };
    uniform(items, effects_of)
}

/// Gives every layer exactly these fills.
pub(super) fn replace_fills(items: &[&Item], fills: &[Fill]) -> Vec<DesignOp> {
    updates(items, |_| NodeProps { fills: Some(fills.to_vec()), ..NodeProps::default() })
}

/// Puts `fill` on top of every layer's own fills.
pub(super) fn append_fill(items: &[&Item], fill: &Fill) -> Vec<DesignOp> {
    updates(items, |item| {
        let mut fills = item.paint.as_ref().map(|paint| paint.fills.clone()).unwrap_or_default();
        fills.push(fill.clone());
        NodeProps { fills: Some(fills), ..NodeProps::default() }
    })
}

/// Gives every layer exactly these effects.
pub(super) fn replace_effects(items: &[&Item], effects: &[Effect]) -> Vec<DesignOp> {
    updates(items, |_| NodeProps { effects: Some(effects.to_vec()), ..NodeProps::default() })
}

/// Adds `effect` after every layer's own effects.
pub(super) fn append_effect(items: &[&Item], effect: &Effect) -> Vec<DesignOp> {
    updates(items, |item| {
        let mut effects = item.paint.as_ref().map(|paint| paint.effects.clone()).unwrap_or_default();
        effects.push(effect.clone());
        NodeProps { effects: Some(effects), ..NodeProps::default() }
    })
}

/// The width of each side of a layer's border: its own per side, or its one width on all four.
pub(super) fn sides_of(item: &Item) -> SideWidths {
    let own = item.paint.as_ref().and_then(|paint| paint.stroke.sides);
    own.unwrap_or(SideWidths::uniform(item.style.stroke_width))
}

/// Sets one width for all four sides of every layer, from a number or an expression (`2`, `Mixed+1`).
pub(super) fn all_sides_updates(items: &[&Item], expression: &str) -> Action {
    let largest = |item: &Item| sides_of(item).largest();
    number_updates(items, expression, "All sides", &(0.0..=MAX_STROKE_WIDTH), largest, |_, value| NodeProps {
        stroke_width: Some(NumberValue::Number(value)),
        ..NodeProps::default()
    })
}

/// Sets one side (an index into `SideWidths::to_array`) of every layer's border. Each layer is sent its four
/// widths, so the sides left alone keep what they have, also on a layer whose border had one width on all sides.
pub(super) fn side_updates(items: &[&Item], side: usize, label: &str, expression: &str) -> Action {
    let current = move |item: &Item| sides_of(item).to_array()[side];
    number_updates(items, expression, label, &(0.0..=MAX_STROKE_WIDTH), current, move |item, value| {
        let mut widths = sides_of(item).to_array();
        widths[side] = value;
        let [top, right, bottom, left] = widths.map(Some);
        NodeProps { stroke_widths: Some(SideWidthsUpdate { top, right, bottom, left }), ..NodeProps::default() }
    })
}

/// The props the update of the layer `id` in `ops` sets (for tests).
#[cfg(test)]
pub(super) fn props_for(ops: &[DesignOp], id: fc_core::Id) -> Option<&NodeProps> {
    ops.iter().find_map(|op| match op {
        DesignOp::Update(update) if update.node == fc_core::design_tree::NodeRef::Id(id) => Some(&update.props),
        _ => None,
    })
}

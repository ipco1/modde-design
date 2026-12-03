//! Opacity, radius and corners of a Design multi-selection (B5.1). A value the layers share shows as it is, any
//! other as "Mixed". An edit goes to every selected layer that has the property: opacity to all of them, the radius
//! to rectangles, frames and images, as the single-layer panel does. Each commit is one `design_apply` batch.

use super::super::super::section;
use super::{Action, field, number_updates, uniform};
use crate::icons::Icon;
use crate::widgets::{self, IconButtonSize};
use eframe::egui;
use fc_core::corners::{MAX_RADIUS, radii_of, takes_corner_radii};
use fc_core::design_tree::NodeProps;
use fc_core::design_tree::spec::NumberValue;
use fc_core::{Item, ItemKind};

/// The corner fields in the order they are laid out, with the index in `CornerRadii::to_array` and the label.
const CORNER_FIELDS: [(usize, &str); 4] =
    [(0, "Top left"), (1, "Top right"), (3, "Bottom left"), (2, "Bottom right")];
/// Decimals kept when an opacity is shown as a percentage, so `0.3 * 100` doesn't show as 30.000002.
const PERCENT_SCALE: f32 = 100.0;

pub(super) fn section_for(ui: &mut egui::Ui, items: &[&Item], actions: &mut Vec<Action>) {
    section(ui, "Appearance", |ui| {
        let opacity = uniform(items, percent).map(|value| value.to_string());
        if let Some(expression) = field(ui, "Opacity", opacity, "100") {
            actions.push(opacity_updates(items, &expression));
        }
        let rounded = radius_items(items);
        if !rounded.is_empty() {
            radius_rows(ui, &rounded, actions);
        }
    });
}

fn radius_rows(ui: &mut egui::Ui, rounded: &[&Item], actions: &mut Vec<Action>) {
    let shown = shared_radius(rounded).map(|value| value.to_string());
    if let Some(expression) = field(ui, "Radius", shown, "0") {
        actions.push(radius_updates(rounded, &expression));
    }
    let toggle_id = ui.make_persistent_id("bulk-independent-corners");
    let has_own_corners = rounded.iter().any(|item| item.corners.is_some());
    let is_open = ui.data(|data| data.get_temp::<bool>(toggle_id)).unwrap_or(has_own_corners);
    let tooltip = "Independent corners";
    let toggle = widgets::property_row(ui, "Corners", |ui| {
        widgets::icon_button(ui, Icon::CornersOut, IconButtonSize::Small, is_open, tooltip)
    });
    if toggle.clicked() {
        ui.data_mut(|data| data.insert_temp(toggle_id, !is_open));
    }
    if !is_open {
        return;
    }
    for (corner, label) in CORNER_FIELDS {
        let shown = shared_corner(rounded, corner).map(|value| value.to_string());
        if let Some(expression) = field(ui, label, shown, "0") {
            actions.push(corner_updates(rounded, corner, label, &expression));
        }
    }
}

/// An item's opacity as a percentage with at most two decimals.
pub(super) fn percent(item: &Item) -> f32 {
    (item.transform.opacity * 100.0 * PERCENT_SCALE).round() / PERCENT_SCALE
}

/// Sets every layer's opacity from a percentage or an expression (`50`, `Mixed-10`, `80%`).
pub(super) fn opacity_updates(items: &[&Item], expression: &str) -> Action {
    number_updates(items, expression, "Opacity", &(0.0..=100.0), percent, |_, value| NodeProps {
        opacity: Some(value / 100.0),
        ..NodeProps::default()
    })
}

/// The layers that have corners to round: rectangles, frames (not sections or slices) and images.
pub(super) fn radius_items<'a>(items: &[&'a Item]) -> Vec<&'a Item> {
    let has_corners = |item: &&Item| {
        takes_corner_radii(&item.kind) && !matches!(&item.kind, ItemKind::Frame(frame) if !frame.role.is_artboard())
    };
    items.iter().copied().filter(has_corners).collect()
}

/// The one radius the layers share, when each has four equal corners and they all match.
pub(super) fn shared_radius(rounded: &[&Item]) -> Option<f32> {
    let radii = uniform(rounded, radii_of)?;
    radii.is_uniform().then_some(radii.top_left)
}

/// The radius of one corner (an index into `CornerRadii::to_array`) when every layer has the same.
pub(super) fn shared_corner(rounded: &[&Item], corner: usize) -> Option<f32> {
    uniform(rounded, |item| radii_of(item).to_array()[corner])
}

/// Gives each rounded layer one radius for its four corners.
pub(super) fn radius_updates(rounded: &[&Item], expression: &str) -> Action {
    let largest = |item: &Item| radii_of(item).largest();
    number_updates(rounded, expression, "Radius", &(0.0..=MAX_RADIUS), largest, |_, value| NodeProps {
        radius: Some(NumberValue::Number(value)),
        ..NodeProps::default()
    })
}

/// Gives one corner of each rounded layer a radius; the other corners stay as they are.
pub(super) fn corner_updates(rounded: &[&Item], corner: usize, label: &str, expression: &str) -> Action {
    let current = move |item: &Item| radii_of(item).to_array()[corner];
    number_updates(rounded, expression, label, &(0.0..=MAX_RADIUS), current, move |_, value| NodeProps {
        corner_radii: Some(super::super::corners::one_corner(corner, value)),
        ..NodeProps::default()
    })
}

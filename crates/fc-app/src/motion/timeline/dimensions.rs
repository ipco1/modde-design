//! Position, Scale X/Y and Anchor Point as one row with two values (MO9.4, After Effects): the row has one key
//! diamond and one key per instant for both axes, each value is scrubbed or typed on its own, and a right-click
//! "Separate dimensions" splits the row into its X and Y rows (a check there joins them again). The tracks stay one
//! per axis in the model; a layer only remembers which pairs it separated (`TimeLayer::separated`, `layer_update`).
//!
//! Also the value cells of every numeric property row (a plain row is a pair of one), so a value scrubs the same
//! wherever it is.

use super::super::edit::{self, Change};
use super::super::properties::DiamondState;
use super::rows::RowEvent;
use crate::app::FrankApp;
use crate::theme;
use eframe::egui::{self, Align2, Color32, Rect, Stroke, Ui, pos2, vec2};
use fc_core::Id;
use fc_core::motion::composition::{Composition, DimensionPair, KeyValue, Property, TimeLayer};

/// The pair `property` is half of while it shows as one row on `layer`.
pub fn unified_pair(layer: Option<&TimeLayer>, property: Property) -> Option<DimensionPair> {
    DimensionPair::of(property).filter(|pair| !layer.is_some_and(|layer| layer.is_separated(*pair)))
}

/// The properties a property row stands for: both halves of its unified pair, else just `property`.
pub fn row_properties(layer: Option<&TimeLayer>, property: Property) -> Vec<Property> {
    match unified_pair(layer, property) {
        Some(pair) => pair.properties().to_vec(),
        None => vec![property],
    }
}

/// `properties` as rows: the vertical half of a unified pair folds into the row of the horizontal one.
pub fn shown_properties(layer: Option<&TimeLayer>, properties: &[Property]) -> Vec<Property> {
    let mut shown = Vec::with_capacity(properties.len());
    for &property in properties {
        let row = unified_pair(layer, property).map_or(property, |pair| pair.properties()[0]);
        if !shown.contains(&row) {
            shown.push(row);
        }
    }
    shown
}

/// The name of a unified row (After Effects' words).
pub fn pair_label(pair: DimensionPair) -> &'static str {
    match pair {
        DimensionPair::Position => "Position",
        // ponytail: "Scale" is the proportional row; this one is the squash and stretch on top of it.
        DimensionPair::Scale => "Scale X/Y",
        DimensionPair::Anchor => "Anchor Point",
    }
}

/// The ◆ of a row at the playhead: filled when every property of the row has a key there, an outline when any is
/// animated.
pub fn diamond_state(composition: &Composition, node: Id, properties: &[Property], time_ms: f32) -> DiamondState {
    let states: Vec<DiamondState> = properties
        .iter()
        .map(|property| super::super::properties::diamond_state(composition, node, *property, time_ms))
        .collect();
    if states.iter().all(|state| *state == DiamondState::KeyHere) {
        DiamondState::KeyHere
    } else if states.iter().any(|state| *state != DiamondState::NotAnimated) {
        DiamondState::Animated
    } else {
        DiamondState::NotAnimated
    }
}

/// How wide one value is, and the gap that holds the comma between the two of a pair (points).
const CELL_WIDTH: f32 = 54.0;
const CELL_GAP: f32 = 8.0;

/// How a property's number is shown and scrubbed: the factor from the stored number to the shown one, the speed of
/// a drag in shown units per point, and its unit.
fn shape(property: Property) -> (f32, f64, &'static str) {
    match property {
        Property::Scale | Property::Opacity | Property::ScaleX | Property::ScaleY => (100.0, 0.5, "%"),
        Property::Rotation => (1.0, 0.5, "°"),
        _ => (1.0, 1.0, ""),
    }
}

/// What a plain design edit of `property` receives (the panel's rule): the step of a move or a turn, the factor of
/// the opacity; `None` for the properties whose change is always a key.
fn design_step(property: Property, before: f32, after: f32) -> Option<f32> {
    match property {
        Property::Opacity if before > 0.0 => Some(after / before),
        Property::Opacity => Some(after),
        Property::X | Property::Y | Property::Rotation | Property::Width | Property::Height => Some(after - before),
        _ => None,
    }
}

/// The values of a row, drawn from `x` and scrubbed or typed one by one; a change becomes a [`RowEvent::SetValue`].
#[expect(clippy::too_many_arguments, reason = "one row's cells; a struct would only rename the same values")]
pub(super) fn value_cells(
    app: &FrankApp,
    ui: &mut Ui,
    x: f32,
    center_y: f32,
    composition: &Composition,
    node: Id,
    properties: &[Property],
    events: &mut Vec<RowEvent>,
) {
    let time_ms = app.motion_ui.playhead_ms;
    let last = properties.len() - 1;
    for (index, &property) in properties.iter().enumerate() {
        let KeyValue::Number(stored) = edit::current_value(app, composition, node, property, time_ms) else { continue };
        let left = x + index as f32 * (CELL_WIDTH + CELL_GAP);
        let rect = Rect::from_min_size(pos2(left, center_y - 10.0), vec2(CELL_WIDTH, 20.0));
        let (factor, speed, unit) = shape(property);
        let mut shown = stored * factor;
        let mut drag = egui::DragValue::new(&mut shown).speed(speed);
        // A pair shows its unit once, after the second value ("100, 100 %"); the comma sits in the gap.
        let has_unit = !unit.is_empty() && index == last;
        drag = if factor == 1.0 && unit.is_empty() {
            drag.custom_formatter(|number, _| format!("{number:+.1}"))
        } else if unit == "%" {
            drag.max_decimals(0).suffix(if has_unit { " %" } else { "" })
        } else {
            drag.max_decimals(1).suffix(unit)
        };
        let changed = ui
            .scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                flat_field(ui);
                ui.push_id(("row-value", node, property), |ui| ui.add_sized(rect.size(), drag)).inner.changed()
            })
            .inner;
        if changed {
            let after = shown / factor;
            let change = Change { key: KeyValue::Number(after), design_step: design_step(property, stored, after) };
            events.push(RowEvent::SetValue { node, property, change });
        }
        if index < last {
            let comma = pos2(left + CELL_WIDTH + CELL_GAP * 0.5 - 1.0, center_y);
            ui.painter().text(comma, Align2::CENTER_CENTER, ",", theme::regular(theme::UI_SM), theme::text_secondary());
        }
    }
}

/// A number field without its box, so a value in a row reads as text until the pointer is over it.
fn flat_field(ui: &mut Ui) {
    let visuals = ui.visuals_mut();
    let widgets = &mut visuals.widgets;
    for state in [&mut widgets.inactive, &mut widgets.hovered, &mut widgets.active] {
        state.weak_bg_fill = Color32::TRANSPARENT;
        state.bg_fill = Color32::TRANSPARENT;
        state.bg_stroke = Stroke::NONE;
    }
    widgets.hovered.bg_stroke = Stroke::new(1.0, theme::border());
    widgets.active.bg_stroke = Stroke::new(1.0, theme::accent());
    visuals.override_text_color = Some(theme::accent_text());
    let style = ui.style_mut();
    style.override_font_id = Some(theme::regular(theme::UI_SM));
}

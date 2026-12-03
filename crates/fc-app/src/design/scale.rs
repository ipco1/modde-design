//! Design's Scale tool uses the placement command for both the canvas handles and the numeric inspector.

use crate::app::FrankApp;
use crate::canvas;
use crate::theme;
use crate::widgets::{self, TooltipExt};
use eframe::egui::{self, Sense, Ui, vec2};
use fc_core::place::{PlaceCommand, PlaceScale};
use fc_core::{Aabb, Command, Id, V2, v2};
use std::collections::HashSet;

const ANCHOR_BUTTON_SIZE: f32 = 20.0;
const ANCHOR_GAP: f32 = 4.0;
const ANCHOR_MARK_RADIUS: f32 = 2.0;
const FACTOR_WIDTH: f32 = 100.0;
const ANCHORS: [(&str, V2); 9] = [
    ("Top left", v2(0.0, 0.0)),
    ("Top center", v2(0.5, 0.0)),
    ("Top right", v2(1.0, 0.0)),
    ("Middle left", v2(0.0, 0.5)),
    ("Center", v2(0.5, 0.5)),
    ("Middle right", v2(1.0, 0.5)),
    ("Bottom left", v2(0.0, 1.0)),
    ("Bottom center", v2(0.5, 1.0)),
    ("Bottom right", v2(1.0, 1.0)),
];

pub struct ScaleState {
    anchor: usize,
    factor: f32,
}

impl Default for ScaleState {
    fn default() -> Self {
        Self { anchor: 4, factor: 1.0 }
    }
}

pub(crate) struct ScaleSelection {
    pub items: Vec<Id>,
    pub bounds: Aabb,
}

pub(crate) fn selection(app: &FrankApp) -> Option<ScaleSelection> {
    if app.sel.items.is_empty() || app.canvas.editing.is_some() || crate::present::is_locked(app) {
        return None;
    }
    let selected: HashSet<_> = app.sel.items.iter().copied().collect();
    // ponytail: match Draft scaling by omitting locked and wall-stacked layers; the pivot describes only editable layers.
    let mut bounds = None::<Aabb>;
    let mut items = Vec::new();
    for item in app.doc.items.iter().filter(|item| selected.contains(&item.id) && canvas::handles::is_resizable(item)) {
        let next = app.doc.transform_at(item, 0.0).aabb();
        bounds = Some(bounds.map_or(next, |all| Aabb { min: all.min.min(next.min), max: all.max.max(next.max) }));
        items.push(item.id);
    }
    Some(ScaleSelection { items, bounds: bounds? })
}

impl ScaleState {
    pub(crate) fn pivot(&self, bounds: Aabb) -> V2 {
        let offset = ANCHORS[self.anchor].1;
        let size = bounds.max - bounds.min;
        bounds.min + v2(size.x * offset.x, size.y * offset.y)
    }
}

pub(crate) fn controls(app: &mut FrankApp, ui: &mut Ui) {
    let Some(selection) = selection(app) else {
        ui.label("Select editable layers to scale.");
        return;
    };
    let state = &mut app.design_ui.scale;
    let mut apply = false;
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = vec2(ANCHOR_GAP, ANCHOR_GAP);
            for (row, anchors) in ANCHORS.as_chunks::<3>().0.iter().enumerate() {
                ui.horizontal(|ui| {
                    for (column, &(name, _)) in anchors.iter().enumerate() {
                        let index = row * 3 + column;
                        if anchor_button(ui, name, state.anchor == index).clicked() {
                            state.anchor = index;
                        }
                    }
                });
            }
        });
        ui.vertical(|ui| {
            let field = egui::DragValue::new(&mut state.factor)
                .update_while_editing(false)
                .speed(0.01)
                .range(0.01..=100.0)
                .min_decimals(2)
                .suffix(" ×");
            let response = widgets::drag_value(ui, field, FACTOR_WIDTH);
            let enter = response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
            let button = ui.add_enabled(state.factor != 1.0, egui::Button::new("Apply").min_size(vec2(FACTOR_WIDTH, 0.0)));
            apply = (enter || button.clicked()) && state.factor != 1.0;
        });
    });
    if apply {
        let request = PlaceScale {
            board: app.current,
            items: selection.items,
            scale: state.factor,
            anchor: state.pivot(selection.bounds),
        };
        if app.dispatch(Command::Place(PlaceCommand::Scale(request))).is_ok() {
            app.design_ui.scale.factor = 1.0;
        }
    }
}

// ponytail: a grid of dots is the Scale state in the kit; tooltips and button labels identify each anchor.
fn anchor_button(ui: &mut Ui, name: &str, is_selected: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ANCHOR_BUTTON_SIZE, ANCHOR_BUTTON_SIZE), Sense::click());
    let fill = if is_selected || response.hovered() { theme::bg_hover() } else { theme::bg_input() };
    let ink = if is_selected { theme::selection_box() } else { theme::text_secondary() };
    ui.painter().rect_filled(rect, theme::RADIUS_SM, fill);
    ui.painter().circle_filled(rect.center(), ANCHOR_MARK_RADIUS, ink);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, is_selected, name));
    response.tooltip(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_pivot_reaches_the_chosen_corner_in_world_space() {
        let bounds = Aabb { min: v2(-11.0, 2.0), max: v2(7.0, 22.0) };
        assert_eq!(ScaleState::default().pivot(bounds), v2(-2.0, 12.0));
        assert_eq!(ScaleState { anchor: 6, factor: 1.0 }.pivot(bounds), v2(-11.0, 22.0));
    }
}

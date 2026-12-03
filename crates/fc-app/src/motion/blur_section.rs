//! The properties panel's *Motion blur* section (MO18.1, MO18.2): the composition's switch and its shutter, under
//! Composition. The layers' own switches are the timeline's wind column and the Layer section's row; the switch
//! here turns the blur on or off for all of them, in the viewer and in renders.
//!
//! Every change is one `composition_update` (`has_motion_blur`, `shutter_angle`, `shutter_phase`, `blur_samples`).
// ponytail: the pen's Composition section has no Motion blur block; this one follows its Duration and FPS rows
// until the pen designs it.

use super::edit;
use crate::app::FrankApp;
use crate::widgets;
use eframe::egui::{self, Ui};
use fc_core::motion::apply::CompositionUpdate;
use fc_core::motion::blur::{MAX_SAMPLES, MAX_SHUTTER_ANGLE, MAX_SHUTTER_PHASE, MIN_SAMPLES, MIN_SHUTTER_PHASE};
use fc_core::motion::composition::Composition;

const FIELD_WIDTH: f32 = 120.0;
/// A drag step of the angle and the phase, in degrees per point.
const DEGREES_PER_POINT: f64 = 1.0;

pub fn show(app: &mut FrankApp, ui: &mut Ui, composition: &Composition) {
    widgets::section_header(ui, "Motion blur", None);
    let settings = composition.motion_blur;
    let mut is_on = settings.is_on;
    let is_changed =
        widgets::property_row(ui, "Blur", |ui| widgets::switch(ui, &mut is_on, "Layers with the switch").changed());
    if is_changed {
        edit::update_composition(app, CompositionUpdate { has_motion_blur: Some(is_on), ..Default::default() });
    }
    let mut angle = settings.shutter_angle;
    let is_changed = widgets::property_row(ui, "Shutter angle", |ui| {
        let drag = egui::DragValue::new(&mut angle)
            .range(0.0..=MAX_SHUTTER_ANGLE)
            .speed(DEGREES_PER_POINT)
            .suffix("°")
            .max_decimals(0);
        let field = widgets::drag_value(ui, drag, FIELD_WIDTH);
        field.on_hover_text("How long the shutter stays open: 360° is a whole frame").changed()
    });
    if is_changed {
        edit::update_composition(app, CompositionUpdate { shutter_angle: Some(angle), ..Default::default() });
    }
    let mut phase = settings.shutter_phase;
    let is_changed = widgets::property_row(ui, "Shutter phase", |ui| {
        let drag = egui::DragValue::new(&mut phase)
            .range(MIN_SHUTTER_PHASE..=MAX_SHUTTER_PHASE)
            .speed(DEGREES_PER_POINT)
            .suffix("°")
            .max_decimals(0);
        let field = widgets::drag_value(ui, drag, FIELD_WIDTH);
        field.on_hover_text("Where it opens: -90° centres a 180° shutter on the frame").changed()
    });
    if is_changed {
        edit::update_composition(app, CompositionUpdate { shutter_phase: Some(phase), ..Default::default() });
    }
    let mut samples = settings.samples;
    let is_changed = widgets::property_row(ui, "Samples", |ui| {
        let drag = egui::DragValue::new(&mut samples).range(MIN_SAMPLES..=MAX_SAMPLES).speed(0.2);
        let field = widgets::drag_value(ui, drag, FIELD_WIDTH);
        field.on_hover_text("Instants drawn per frame in a render; the viewer previews with fewer").changed()
    });
    if is_changed {
        edit::update_composition(app, CompositionUpdate { blur_samples: Some(samples), ..Default::default() });
    }
}

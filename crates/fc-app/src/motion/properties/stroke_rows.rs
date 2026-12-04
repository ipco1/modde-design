//! The properties panel's **Stroke** section of a selected layer: the colour, opacity and weight of the layer's first
//! painted stroke, each a key line like Fill's. Several strokes, their eyes and their order are Design's panel; Motion
//! animates the first one (`Property::StrokeColor`, `StrokeOpacity`, `StrokeWidth`).

use super::{Base, Column, Row, color_line, property_line};
use crate::app::FrankApp;
use crate::widgets;
use eframe::egui::Ui;
use fc_core::Id;
use fc_core::motion::composition::{Composition, Property};
use fc_core::paint::takes_fills;

/// The opacity and the weight of the first stroke; the colour has its own line.
const STROKE_ROWS: [Row; 2] = [
    Row {
        label: "Opacity",
        property: Property::StrokeOpacity,
        shown: |value, _| value * 100.0,
        stored: |shown, _| shown / 100.0,
        suffix: " %",
        speed: 0.5,
    },
    Row {
        label: "Weight",
        property: Property::StrokeWidth,
        shown: |value, base| base.stroke_width + value,
        stored: |shown, base| shown - base.stroke_width,
        suffix: "",
        speed: 0.25,
    },
];

/// The section: shown for a shape that has a stroke or already has stroke keys, so a layer with no stroke stays quiet.
pub(super) fn section(
    app: &mut FrankApp,
    ui: &mut Ui,
    column: &mut Column,
    composition: &Composition,
    node: Id,
    base: &Base,
) {
    let Some(item) = app.doc.item(node) else { return };
    let has_stroke = fc_core::paint::strokes(item).next().is_some();
    let has_keys = [Property::StrokeColor, Property::StrokeOpacity, Property::StrokeWidth]
        .into_iter()
        .any(|property| super::edit::is_animated(composition, node, property));
    if !takes_fills(&item.kind) || !(has_stroke || has_keys) {
        return;
    }
    column.section(ui, "motion-stroke", |ui| {
        widgets::section_header(ui, "Stroke", None);
        ui.add_space(super::TITLE_GAP);
        color_line(app, ui, composition, node, Property::StrokeColor, "Stroke color");
        for row in &STROKE_ROWS {
            property_line(app, ui, composition, node, row.label, &[row], base);
        }
    });
}

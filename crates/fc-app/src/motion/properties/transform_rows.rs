//! The panel's rows for the anchor point, scale by axis and size (MO6.3, MO9.1), and the properties that can't be
//! animated, shown without a diamond (MO6.3.3).
//!
//! - **Anchor X and Y** (one line, as the pen's Anchor) are in pixels from the layer's left and top edges, as After
//!   Effects shows them. Typing in one on a layer whose anchor isn't animated moves the still anchor
//!   (`layer_anchor_set`, the layer holds its place only where it isn't scaled or turned); on an animated one, or
//!   while recording, it writes a key.
//! - **Scale X and Y** are per cent, on top of Scale. **Size** (width and height, one line) is the design size plus
//!   the keys; with no keys a change is Design's resize (`handles::design_resize_by`).
//! - The fixed rows (font, text, layout, blend mode) only say what Design has; they apply to the whole composition.

use super::{Base, Row, property_line};
use crate::app::FrankApp;
use crate::motion::{anchor_tool, edit};
use crate::widgets;
use eframe::egui::{self, Ui};
use fc_core::motion::apply::CompositionUpdate;
use fc_core::motion::composition::{Composition, KeyValue, Property};
use fc_core::{Id, ItemKind, V2, v2};

// ponytail: the kit's properties panel (`smUKp`) has no rows for the per-axis scale, size or the fixed properties;
// these follow its Position and Scale lines (diamond, label, fields). The "Scale X / Y" and "Size" lines, the "Fixed
// in the composition" section and the composition's W / H fields are mine.

pub(super) const ANCHOR_ROWS: [Row; 2] = [
    Row {
        label: "X",
        property: Property::AnchorX,
        shown: |value, base| base.width * 0.5 + base.anchor.x + value,
        stored: |shown, base| shown - base.width * 0.5 - base.anchor.x,
        suffix: "",
        speed: 1.0,
    },
    Row {
        label: "Y",
        property: Property::AnchorY,
        shown: |value, base| base.height * 0.5 + base.anchor.y + value,
        stored: |shown, base| shown - base.height * 0.5 - base.anchor.y,
        suffix: "",
        speed: 1.0,
    },
];

pub(super) const SCALE_ROWS: [Row; 2] = [
    Row {
        label: "Scale X",
        property: Property::ScaleX,
        shown: |value, _| value * 100.0,
        stored: |shown, _| shown / 100.0,
        suffix: " %",
        speed: 0.5,
    },
    Row {
        label: "Scale Y",
        property: Property::ScaleY,
        shown: |value, _| value * 100.0,
        stored: |shown, _| shown / 100.0,
        suffix: " %",
        speed: 0.5,
    },
];

pub(super) const SIZE_ROWS: [Row; 2] = [
    Row {
        label: "W",
        property: Property::Width,
        shown: |value, base| base.width + value,
        stored: |shown, base| shown - base.width,
        suffix: "",
        speed: 1.0,
    },
    Row {
        label: "H",
        property: Property::Height,
        shown: |value, base| base.height + value,
        stored: |shown, base| shown - base.height,
        suffix: "",
        speed: 1.0,
    },
];

/// Scale by axis, below Transform's own lines.
pub(super) fn transform_extras(app: &mut FrankApp, ui: &mut Ui, composition: &Composition, node: Id, base: &Base) {
    for row in &SCALE_ROWS {
        property_line(app, ui, composition, node, row.label, &[row], base);
    }
}

/// The Size line: width and height.
pub(super) fn size_line(app: &mut FrankApp, ui: &mut Ui, composition: &Composition, node: Id, base: &Base) {
    property_line(app, ui, composition, node, "Size", &[&SIZE_ROWS[0], &SIZE_ROWS[1]], base);
}

/// A typed anchor on a layer whose anchor isn't animated moves the still anchor. Returns whether it did (else the
/// caller writes a key). `stored` is the typed value as a key (relative to the still anchor).
pub(super) fn edit_still_anchor(app: &mut FrankApp, node: Id, property: Property, stored: f32, base: &Base) -> bool {
    let is_anchor = matches!(property, Property::AnchorX | Property::AnchorY);
    let Some(composition) = crate::motion::composition(app).cloned() else { return false };
    let is_keyed = edit::is_animated(&composition, node, Property::AnchorX)
        || edit::is_animated(&composition, node, Property::AnchorY);
    if !is_anchor || is_keyed || app.motion_ui.is_recording {
        return false;
    }
    let local = match property {
        Property::AnchorX => v2(base.anchor.x + stored, base.anchor.y),
        _ => v2(base.anchor.x, base.anchor.y + stored),
    };
    let Some(item) = app.doc.item(node) else { return false };
    let at_ms = app.motion_ui.playhead_ms;
    let offset = |property| match edit::current_value(app, &composition, node, property, at_ms) {
        KeyValue::Number(number) => number,
        KeyValue::Color(_) => 0.0,
    };
    let world: V2 = item.transform.local_to_world(local) + v2(offset(Property::X), offset(Property::Y));
    anchor_tool::set_anchor(app, node, world, false)
}

/// Whether `property` has a plain design edit when it isn't animated (position, turn, opacity, and the size).
pub(super) fn has_design_edit(property: Property) -> bool {
    matches!(
        property,
        Property::X | Property::Y | Property::Rotation | Property::Opacity | Property::Width | Property::Height
    )
}

/// The composition's size in pixels (MO1.4): its Design frame's, so a change resizes the frame.
pub(super) fn composition_size_row(app: &mut FrankApp, ui: &mut Ui, composition: &Composition) {
    let Some(frame) = app.doc.item(composition.frame) else { return };
    let (mut width, mut height) = (frame.transform.size.x, frame.transform.size.y);
    let (mut is_width_changed, mut is_height_changed) = (false, false);
    widgets::property_row(ui, "Size", |ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let side = ((ui.available_width() - 4.0) / 2.0).max(MIN_FIELD_WIDTH);
        let sides = MIN_SIDE..=MAX_SIDE;
        let wide = egui::DragValue::new(&mut width).range(sides.clone()).speed(1.0).max_decimals(0).prefix("W ");
        is_width_changed = widgets::drag_value(ui, wide, side).changed();
        let tall = egui::DragValue::new(&mut height).range(sides).speed(1.0).max_decimals(0).prefix("H ");
        is_height_changed = widgets::drag_value(ui, tall, side).changed();
    });
    if is_width_changed || is_height_changed {
        let update = CompositionUpdate {
            width: is_width_changed.then_some(width),
            height: is_height_changed.then_some(height),
            ..Default::default()
        };
        edit::update_composition(app, update);
    }
}

/// The least width of a field of the size row, and the sides a frame takes (pixels).
const MIN_FIELD_WIDTH: f32 = 40.0;
const MIN_SIDE: f32 = 1.0;
const MAX_SIDE: f32 = 16_384.0;

/// What Design fixes for the whole composition, shown without a diamond (MO6.3.3).
pub(super) fn fixed_rows(app: &FrankApp, ui: &mut Ui, node: Id) {
    let Some(item) = app.doc.item(node) else { return };
    let mut rows: Vec<(&str, String)> = Vec::new();
    if let ItemKind::Text { text, .. } = &item.kind {
        let family = item.typeface.as_ref().and_then(|typeface| typeface.family.clone());
        rows.push(("Font", family.unwrap_or_else(|| "App font".to_owned())));
        rows.push(("Text", text.lines().next().unwrap_or_default().chars().take(MAX_TEXT_CHARS).collect()));
    }
    if let ItemKind::Frame(frame) = &item.kind {
        let layout = match &frame.layout {
            Some(layout) => format!("{:?}", layout.direction).to_lowercase(),
            None => "none".to_owned(),
        };
        rows.push(("Layout", layout));
    }
    if let Some(paint) = &item.paint {
        rows.push(("Blend mode", paint.blend.css_name().to_owned()));
    }
    if rows.is_empty() {
        return;
    }
    widgets::section_header(ui, "Fixed in the composition", None);
    for (label, value) in rows {
        widgets::property_row(ui, label, |ui| {
            ui.add(egui::Label::new(egui_text(&value)).truncate());
        });
    }
}

/// Longest text the Text row shows (characters).
const MAX_TEXT_CHARS: usize = 24;

fn egui_text(value: &str) -> eframe::egui::RichText {
    eframe::egui::RichText::new(value).color(crate::theme::text_primary())
}

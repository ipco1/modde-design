//! The panel's rows for scale, the anchor point and size (MO6.3, MO9.1), and the properties that can't be animated,
//! shown without a diamond (MO6.3.3).
//!
//! - **Anchor X and Y** (one line, as the pen's Anchor) are in pixels from the layer's left and top edges, as After
//!   Effects shows them. Typing in one on a layer whose anchor isn't animated moves the still anchor
//!   (`layer_anchor_set`, the layer holds its place only where it isn't scaled or turned); on an animated one, or
//!   while recording, it writes a key.
//! - **Scale** is one line with X and Y in per cent (`scale_x`, `scale_y`; there is no proportional scale row).
//!   **Position** and **Scale** end with a link button, as Figma's W and H do. Linked is the layer's unified state
//!   in the timeline (`TimeLayer::separated` has no entry for the pair): one row there, and in the panel a Scale edit
//!   moves both axes by the same factor. Unlinked is the separated state: two rows there, and each field edits its
//!   own axis. The button runs the same `RowAction::SeparateDimensions` as the timeline's "Separate dimensions", so
//!   the flag has one truth. Anchor Point never separates, so it has no button. **Size** (width and height, one line) is the design size plus
//!   the keys; with no keys a change is Design's resize (`handles::design_resize_by`).
//! - The fixed rows (font, text, layout, blend mode) only say what Design has; they apply to the whole composition.

use super::{Base, Row, property_line};
use crate::app::FrankApp;
use crate::icons::Icon;
use crate::motion::layer_edit::{self, RowAction};
use crate::motion::{anchor_tool, edit};
use crate::{theme, widgets};
use eframe::egui::{self, Ui};
use fc_core::motion::apply::CompositionUpdate;
use fc_core::motion::composition::{Composition, DimensionPair, KeyValue, Property};
use fc_core::{Id, ItemKind, V2, v2};

// ponytail: the kit's properties panel (`smUKp`) has no rows for size or the fixed properties, and its Scale is one
// field; these follow its Position and Scale lines (diamond, label, fields). The link button after Position and
// Scale (Figma's W / H button, Phosphor `link` and `link-break`), the "Size" line, the "Fixed in the composition"
// section and the composition's W / H fields are mine.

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
        label: "X",
        property: Property::ScaleX,
        shown: |value, _| value * 100.0,
        stored: |shown, _| shown / 100.0,
        // No space before the sign: two fields and the link button share 136 points.
        suffix: "%",
        speed: 0.5,
    },
    Row {
        label: "Y",
        property: Property::ScaleY,
        shown: |value, _| value * 100.0,
        stored: |shown, _| shown / 100.0,
        suffix: "%",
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

/// The Scale line: X and Y in per cent, with the link button.
pub(super) fn scale_line(app: &mut FrankApp, ui: &mut Ui, composition: &Composition, node: Id, base: &Base) {
    property_line(app, ui, composition, node, "Scale", &[&SCALE_ROWS[0], &SCALE_ROWS[1]], base);
}

/// Side of the link button (points): the small icon button.
pub(super) const LINK_BUTTON_SIZE: f32 = theme::ICON_BUTTON_SIZE;

/// Least room a number field of a linked line keeps at each side of its text (points). The two fields and the
/// button share 136 points, so a field is 52 wide and the text "X 100.0%" (50) has to fit between its edges.
const LINKED_FIELD_PADDING: f32 = 1.0;

/// A number field in exactly `width` points, whose text is clipped to it instead of widening the line (a Position or
/// Scale line has two fields and the link button in 136 points; a value with many digits would push the panel wider).
pub(super) fn clipped_drag_value(ui: &mut Ui, drag: egui::DragValue<'_>, width: f32) -> egui::Response {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, theme::FIELD_HEIGHT), egui::Sense::hover());
    let mut field_ui = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    field_ui.set_clip_rect(rect.intersect(ui.clip_rect()));
    field_ui.spacing_mut().button_padding.x = LINKED_FIELD_PADDING;
    widgets::drag_value(&mut field_ui, drag, width)
}

/// The link button's state: which pair it is for and whether the layer shows the pair as one row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Link {
    pub pair: DimensionPair,
    pub is_linked: bool,
}

impl Link {
    pub fn of(composition: &Composition, node: Id, pair: DimensionPair) -> Self {
        let is_separated = composition.layer(node).is_some_and(|layer| layer.is_separated(pair));
        Link { pair, is_linked: !is_separated }
    }
}

/// The pair a two-field line is the Position or the Scale of; `None` for every other line. Anchor Point never
/// separates (owner), and Size is no pair.
pub(super) fn linkable_pair(rows: &[&Row]) -> Option<DimensionPair> {
    let [horizontal, vertical] = rows else { return None };
    let pair = DimensionPair::of(horizontal.property)?;
    let is_pair = DimensionPair::of(vertical.property) == Some(pair);
    (is_pair && matches!(pair, DimensionPair::Position | DimensionPair::Scale)).then_some(pair)
}

/// The link button at the end of a line: the closed link when linked, the broken one when not.
pub(super) fn link_button(ui: &mut Ui, label: &str, is_linked: bool) -> egui::Response {
    let (icon, tooltip) = if is_linked {
        (Icon::Link, format!("Unlink {label}: edit X and Y alone, two rows in the timeline"))
    } else {
        (Icon::LinkBreak, format!("Link {label}: X and Y together, one row in the timeline"))
    };
    widgets::icon_button(ui, icon, widgets::IconButtonSize::Small, false, &tooltip)
}

/// A click on the link button: the pair is separated into X and Y rows, or joined again (the same operation as the
/// timeline's "Separate dimensions").
pub(super) fn toggle_link(app: &mut FrankApp, node: Id, link: Link) {
    let action = RowAction::SeparateDimensions { node, pair: link.pair, is_separated: link.is_linked };
    layer_edit::run(app, action);
}

/// Writes a field's change. On a linked pair a Scale edit moves both axes by the same factor (the ratio holds) and a
/// Position edit keeps one key at an instant for both axes, as the timeline's unified row does; an unlinked pair, or
/// any other line, changes its own property.
pub(super) fn write_change(app: &mut FrankApp, node: Id, property: Property, change: edit::Change, link: Option<Link>) {
    match link {
        Some(Link { pair: DimensionPair::Scale, is_linked: true }) => {
            if let KeyValue::Number(scale) = change.key {
                edit::set_proportional_scale(app, node, property, scale);
            }
        }
        Some(Link { is_linked: true, .. }) => edit::set_pair_value(app, node, property, change),
        Some(Link { is_linked: false, .. }) | None => edit::set_value(app, node, property, change),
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

//! The properties panel's rows for what a node's shape, fill and links do in time: **Path** (trim path and the
//! shape key with "Morph to…", MO17.1, MO17.2), **Gradient** (angle, stops, image scale, MO17.4) and **Links**
//! (property links with a pick whip, and the saved styles a layer follows, MO19.1, MO15.3). Trim, angle and image
//! scale are ordinary key lines; the shape and the stops have a key diamond of their own that keys what the node
//! shows at the playhead. Every change is `edit::looks`'s operation.

use super::{Base, Column, DiamondState, Row, diamond, property_line, row_label};
use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::motion::edit::looks as ops;
use crate::motion::timeline::rows::TimeDrag;
use crate::theme;
use crate::widgets::{self, IconButtonSize, SelectOption};
use eframe::egui::{self, Rect, Sense, Ui, Vec2};
use fc_core::Id;
use fc_core::motion::composition::{Composition, Property, SAME_INSTANT_MS, TimeLayer};
use fc_core::motion::looks;
use fc_core::paint::FillKind;

// ponytail: the kit's properties panel (`smUKp`) has no Path, Gradient or Links sections; they are built from its
// property lines (diamond, label, field), colour field, select and icon buttons. Design them in the pen when the
// owner reviews.

const TRIM_ROWS: [Row; 3] = [
    Row { label: "Trim start", property: Property::TrimStart, shown: |value, _| value, stored: |shown, _| shown, suffix: " %", speed: 0.5 },
    Row { label: "Trim end", property: Property::TrimEnd, shown: |value, _| value, stored: |shown, _| shown, suffix: " %", speed: 0.5 },
    Row { label: "Offset", property: Property::TrimOffset, shown: |value, _| value, stored: |shown, _| shown, suffix: " %", speed: 0.5 },
];

const ANGLE_ROW: Row =
    Row { label: "Angle", property: Property::GradientAngle, shown: |value, _| value, stored: |shown, _| shown, suffix: "°", speed: 1.0 };

const IMAGE_SCALE_ROW: Row = Row {
    label: "Image scale",
    property: Property::ImageScale,
    shown: |value, _| value * 100.0,
    stored: |shown, _| shown / 100.0,
    suffix: " %",
    speed: 0.5,
};

const WHIP_SIZE: f32 = 24.0;
const WHIP_ICON_SIZE: f32 = 14.0;
const FIELD_GAP: f32 = 4.0;

/// The Path, Gradient and Links sections of the selected layer, under Fill.
pub(super) fn sections(app: &mut FrankApp, ui: &mut Ui, column: &mut Column, composition: &Composition, node: Id, base: &Base) {
    let Some(item) = app.doc.item(node) else { return };
    let has_outline = looks::shape_of(item).is_some();
    let has_gradient = looks::first_gradient(item).is_some();
    let fills = item.paint.as_ref().map(|paint| paint.fills.as_slice()).unwrap_or_default();
    let visible = || fills.iter().filter(|fill| fill.is_visible);
    let has_angle = visible().any(|fill| matches!(fill.kind, FillKind::Linear { .. } | FillKind::Angular { .. }));
    let has_image = visible().any(|fill| matches!(fill.kind, FillKind::Image { .. }));
    if has_outline {
        column.section(ui, "motion-path", |ui| path_section(app, ui, composition, node, base));
    }
    if has_gradient || has_image {
        column.section(ui, "motion-gradient", |ui| {
            widgets::section_header(ui, "Gradient and image", None);
            ui.add_space(super::TITLE_GAP);
            if has_angle {
                property_line(app, ui, composition, node, "Angle", &[&ANGLE_ROW], base);
            }
            if has_gradient {
                stops_rows(app, ui, composition, node);
            }
            if has_image {
                property_line(app, ui, composition, node, "Image scale", &[&IMAGE_SCALE_ROW], base);
            }
        });
    }
    column.section(ui, "motion-links", |ui| links_section(app, ui, composition, node));
}

fn key_state(layer: Option<&TimeLayer>, times: impl Iterator<Item = f32>, time_ms: f32) -> DiamondState {
    let offset = layer.map_or(0.0, |layer| layer.offset_ms);
    let times: Vec<f32> = times.collect();
    if times.iter().any(|key| (key + offset - time_ms).abs() < SAME_INSTANT_MS) {
        DiamondState::KeyHere
    } else if !times.is_empty() {
        DiamondState::Animated
    } else {
        DiamondState::NotAnimated
    }
}

fn path_section(app: &mut FrankApp, ui: &mut Ui, composition: &Composition, node: Id, base: &Base) {
    widgets::section_header(ui, "Path", None);
    ui.add_space(super::TITLE_GAP);
    for row in &TRIM_ROWS {
        property_line(app, ui, composition, node, row.label, &[row], base);
    }
    let time_ms = app.motion_ui.playhead_ms;
    let layer = composition.layer(node);
    let state = key_state(layer, layer.into_iter().flat_map(|layer| layer.shape_keys.iter().map(|key| key.time_ms)), time_ms);
    let others: Vec<(Id, String)> = app
        .doc
        .items
        .iter()
        .filter(|item| item.id != node && crate::motion::top_frame_of(app, item.id) == Some(composition.frame))
        .filter(|item| looks::shape_of(item).is_some())
        .map(|item| (item.id, item.name.clone()))
        .collect();
    let mut toggled = false;
    let mut morph_to = None;
    ui.horizontal(|ui| {
        ui.set_min_height(widgets::PROPERTY_ROW_HEIGHT);
        ui.spacing_mut().item_spacing.x = super::LINE_GAP;
        toggled = diamond(ui, state, "Shape").clicked();
        row_label(ui, "Shape", super::LINE_LABEL_WIDTH);
        let mut options = vec![SelectOption { value: None, label: "Morph to…" }];
        options.extend(others.iter().map(|(id, name)| SelectOption { value: Some(*id), label: name.as_str() }));
        let mut picked: Option<Id> = None;
        let width = ui.available_width().max(super::MIN_FIELD_WIDTH);
        let response = ui.add_enabled_ui(!others.is_empty(), |ui| widgets::select(ui, ("motion-morph-to", node), &mut picked, &options, width));
        if response.inner.changed() {
            morph_to = picked;
        }
    });
    if toggled {
        if state == DiamondState::KeyHere {
            ops::remove_shape_keys(app, node, Some(time_ms));
        } else {
            ops::set_shape_key(app, node, None);
        }
    } else if let Some(from) = morph_to {
        ops::set_shape_key(app, node, Some(from));
    }
}

fn stops_rows(app: &mut FrankApp, ui: &mut Ui, composition: &Composition, node: Id) {
    let Some(stops) = ops::shown_stops(app, node) else { return };
    let time_ms = app.motion_ui.playhead_ms;
    let layer = composition.layer(node);
    let state = key_state(layer, layer.into_iter().flat_map(|layer| layer.stop_keys.iter().map(|key| key.time_ms)), time_ms);
    let mut toggled = false;
    ui.horizontal(|ui| {
        ui.set_min_height(widgets::PROPERTY_ROW_HEIGHT);
        ui.spacing_mut().item_spacing.x = super::LINE_GAP;
        toggled = diamond(ui, state, "Stops").clicked();
        row_label(ui, "Stops", super::LINE_LABEL_WIDTH);
    });
    let mut changed = None;
    for (index, stop) in stops.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.set_min_height(widgets::PROPERTY_ROW_HEIGHT);
            ui.spacing_mut().item_spacing.x = super::LINE_GAP;
            ui.add_space(super::DIAMOND_CELL);
            row_label(ui, &format!("{:.0} %", stop.at * 100.0), super::LINE_LABEL_WIDTH);
            let [red, green, blue, alpha] = stop.color.0;
            let chip = egui::Color32::from_rgba_unmultiplied(red, green, blue, alpha);
            let hex = super::rgb_hex(stop.color);
            let opacity_percent = u8::try_from(u32::from(alpha) * 100 / 255).ok();
            let value = widgets::ColorFieldValue { color: chip, label: &hex, is_variable: stop.variable.is_some(), opacity_percent };
            let width = ui.available_width();
            let field = widgets::color_field(ui, &value, width).on_hover_cursor(egui::CursorIcon::PointingHand);
            if let Some(color) = super::color_popup(&field, stop.color, egui::color_picker::Alpha::OnlyBlend) {
                changed = Some((index, color));
            }
        });
    }
    if toggled {
        if state == DiamondState::KeyHere {
            ops::remove_stops_keys(app, node, Some(time_ms));
        } else {
            ops::set_stops_key(app, node, Some(&stops));
        }
    } else if let Some((index, color)) = changed {
        let mut edited = stops;
        edited[index].color = color;
        edited[index].variable = None;
        ops::set_stops_key(app, node, Some(&edited));
    }
}

fn property_name(property: Property) -> &'static str {
    crate::motion::timeline::rows::label_of(property)
}

fn node_name(app: &FrankApp, node: Id) -> String {
    app.doc.item(node).map_or_else(|| format!("#{node}"), |item| item.name.clone())
}

fn links_section(app: &mut FrankApp, ui: &mut Ui, composition: &Composition, node: Id) {
    widgets::section_header(ui, "Links", None);
    ui.add_space(super::TITLE_GAP);
    let layer = composition.layer(node);
    let links = layer.map(|layer| layer.links.clone()).unwrap_or_default();
    let style_links = layer.map(|layer| layer.style_links.clone()).unwrap_or_default();
    let mut unlink = None;
    for link in &links {
        let text = format!(
            "{} ← {} · {} × {} + {}",
            property_name(link.property),
            node_name(app, link.source),
            property_name(link.source_property),
            link.multiplier,
            link.offset
        );
        ui.horizontal(|ui| {
            let label = egui::RichText::new(text).font(theme::regular(theme::UI_SM)).color(theme::text_primary());
            let room = (ui.available_width() - WHIP_SIZE - FIELD_GAP).max(0.0);
            ui.add_sized([room, widgets::PROPERTY_ROW_HEIGHT], egui::Label::new(label).truncate());
            if widgets::icon_button(ui, Icon::X, IconButtonSize::Small, false, "Unlink: keep the current value as a key").clicked() {
                unlink = Some(link.property);
            }
        });
    }
    if let Some(property) = unlink {
        ops::remove_link(app, node, property);
    }
    let mut detach = None;
    for link in &style_links {
        ui.horizontal(|ui| {
            let text = format!("Follows style {} at {:.0} ms", link.style, link.start_ms);
            let label = egui::RichText::new(text).font(theme::regular(theme::UI_SM)).color(theme::text_secondary());
            let room = (ui.available_width() - WHIP_SIZE - FIELD_GAP).max(0.0);
            ui.add_sized([room, widgets::PROPERTY_ROW_HEIGHT], egui::Label::new(label).truncate());
            if widgets::icon_button(ui, Icon::X, IconButtonSize::Small, false, "Detach: keep the keys, stop following the style").clicked() {
                detach = Some(link.style.clone());
            }
        });
    }
    if let Some(name) = detach {
        ops::detach_style(app, node, &name);
    }
    link_form(app, ui, node);
}

/// The properties a link takes: the numbers (a colour can't follow a number).
fn numeric() -> Vec<SelectOption<'static, Property>> {
    Property::ALL
        .into_iter()
        .filter(|property| !property.takes_color())
        .map(|property| SelectOption { value: property, label: property_name(property) })
        .collect()
}

fn link_form(app: &mut FrankApp, ui: &mut Ui, node: Id) {
    let whipping = matches!(&app.motion_ui.timeline.drag, Some(TimeDrag::PickWhip { .. }));
    if !whipping {
        app.motion_ui.looks_ui.is_picking_source = false;
    }
    if app.motion_ui.looks_ui.link.as_ref().is_some_and(|draft| draft.node != node) {
        app.motion_ui.looks_ui.link = None;
    }
    let Some(mut draft) = app.motion_ui.looks_ui.link.clone() else {
        if widgets::button(ui, widgets::ButtonKind::Secondary, widgets::ButtonSize::Medium, None, "Link a property…").clicked() {
            let property = Property::Opacity;
            app.motion_ui.looks_ui.link = Some(ops::LinkDraft {
                node,
                property,
                source: None,
                source_property: Property::ScaleX,
                multiplier: 1.0,
                offset: 0.0,
            });
        }
        return;
    };
    let options = numeric();
    widgets::property_row(ui, "Property", |ui| {
        let width = ui.available_width();
        widgets::select(ui, ("motion-link-property", node), &mut draft.property, &options, width)
    });
    let mut starts_whip = None;
    widgets::property_row(ui, "Follows", |ui| {
        ui.spacing_mut().item_spacing.x = FIELD_GAP;
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(WHIP_SIZE), Sense::drag());
        let response = response.on_hover_text("Pick whip: drag onto a layer in the timeline to follow it");
        let is_accented = app.motion_ui.looks_ui.is_picking_source;
        let radius = egui::CornerRadius::same(theme::RADIUS_SM);
        if is_accented {
            ui.painter().rect_filled(rect, radius, theme::accent_subtle());
        } else if response.hovered() {
            ui.painter().rect_filled(rect, radius, theme::bg_hover());
        }
        let color = if is_accented { theme::accent() } else { theme::icon_default() };
        icons::paint(ui.painter(), Rect::from_center_size(rect.center(), Vec2::splat(WHIP_ICON_SIZE)), Icon::Spiral, color);
        if response.drag_started() {
            starts_whip = Some(rect.center());
        }
        if response.clicked() {
            draft.source = Some(node);
        }
        let name = draft.source.map_or_else(|| "a layer".to_owned(), |source| node_name(app, source));
        ui.add(egui::Label::new(egui::RichText::new(name).font(theme::regular(theme::UI_SM)).color(theme::text_primary())).truncate());
    });
    widgets::property_row(ui, "Property", |ui| {
        let width = ui.available_width();
        widgets::select(ui, ("motion-link-source-property", node), &mut draft.source_property, &options, width)
    });
    widgets::property_row(ui, "Multiply", |ui| {
        let drag = egui::DragValue::new(&mut draft.multiplier).speed(0.05).max_decimals(3);
        let width = ui.available_width();
        widgets::drag_value(ui, drag, width)
    });
    widgets::property_row(ui, "Add", |ui| {
        let drag = egui::DragValue::new(&mut draft.offset).speed(0.05).max_decimals(3);
        let width = ui.available_width();
        widgets::drag_value(ui, drag, width)
    });
    let (mut is_linked, mut is_cancelled) = (false, false);
    let is_ready = draft.source.is_some();
    ui.horizontal(|ui| {
        let link = ui.add_enabled_ui(is_ready, |ui| {
            widgets::button(ui, widgets::ButtonKind::Primary, widgets::ButtonSize::Medium, None, "Link")
        });
        is_linked = link.inner.clicked();
        is_cancelled = widgets::button(ui, widgets::ButtonKind::Secondary, widgets::ButtonSize::Medium, None, "Cancel").clicked();
    });
    if let Some(from) = starts_whip {
        // The rows finish the drag, so they must be on screen.
        app.motion_ui.bottom_tab = crate::motion::BottomTab::Timeline;
        app.motion_ui.looks_ui.is_picking_source = true;
        app.motion_ui.timeline.drag = Some(TimeDrag::PickWhip { child: node, from });
    }
    app.motion_ui.looks_ui.link = Some(draft.clone());
    if is_linked {
        if ops::set_link(app, &draft) {
            app.motion_ui.looks_ui.link = None;
        }
    } else if is_cancelled {
        app.motion_ui.looks_ui.link = None;
    }
}

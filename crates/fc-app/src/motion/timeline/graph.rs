//! The graph editor (MO12.1, pen M-04): in place of the time area, the value of one property over time, with its
//! keys as points. It shows the property of the selected key, else the first animated property of the selected
//! layer; the curve's height fits the values in view (MO12.5). Clicking a key selects it and dragging moves the
//! selected keys in time, as in the layer view; right-click gives the same easing menu.
//
// ponytail: keys move in time only; dragging a key's value and its bezier handles (MO12.1.1) comes with the
// keyframe section of the properties panel (MO6.4).

use super::rows::{self, TimeDrag};
use crate::app::FrankApp;
use crate::motion::edit::{self, KeyRef};
use crate::theme;
use eframe::egui::{self, Align2, Rect, Sense, Stroke, Ui, Vec2, pos2};
use fc_core::motion::composition::{Composition, KeyValue, Property};
use fc_core::Id;

/// Points the curve is sampled at across the visible time.
const SAMPLES: usize = 160;
const PADDING: f32 = 16.0;
const GRID_LINES: usize = 4;
const KEY_RADIUS: f32 = 4.0;

/// The property the graph shows.
fn shown(app: &FrankApp, composition: &Composition) -> Option<(Id, Property)> {
    if let Some(key) = app.motion_ui.timeline.selected_keys.first() {
        return Some((key.node, key.property));
    }
    let node = edit::selected_nodes(app).into_iter().next()?;
    let property = rows::animated_properties(composition.layer(node)).into_iter().find(|property| !property.takes_color())?;
    Some((node, property))
}

pub fn show(app: &mut FrankApp, ui: &mut Ui, rect: Rect, composition: &Composition) {
    ui.painter().rect_filled(rect, 0.0, theme::bg_canvas());
    let Some((node, property)) = shown(app, composition).filter(|(_, property)| !property.takes_color()) else {
        let text = "Select a layer with animated numbers, or a key, to see its graph";
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, theme::regular(theme::UI_SM), theme::text_secondary());
        return;
    };
    let timeline = &app.motion_ui.timeline;
    let start_ms = timeline.time_at(rect.left()).max(0.0);
    let end_ms = timeline.time_at(rect.right()).min(composition.duration_ms);
    let value_at = |time_ms: f32| match edit::current_value(app, composition, node, property, time_ms) {
        KeyValue::Number(number) => number,
        KeyValue::Color(_) => 0.0,
    };
    let samples: Vec<(f32, f32)> = (0..=SAMPLES)
        .map(|step| {
            let time_ms = start_ms + (end_ms - start_ms) * step as f32 / SAMPLES as f32;
            (time_ms, value_at(time_ms))
        })
        .collect();
    let low = samples.iter().map(|(_, value)| *value).fold(f32::INFINITY, f32::min);
    let high = samples.iter().map(|(_, value)| *value).fold(f32::NEG_INFINITY, f32::max);
    let span = (high - low).max(1e-3);
    let plot = rect.shrink(PADDING);
    let y_of = |value: f32| plot.bottom() - (value - low) / span * plot.height();
    let painter = ui.painter().with_clip_rect(rect);
    for line in 0..=GRID_LINES {
        let value = low + span * line as f32 / GRID_LINES as f32;
        let y = y_of(value);
        painter.hline(rect.x_range(), y, Stroke::new(1.0, theme::border_subtle()));
        painter.text(pos2(rect.left() + 4.0, y - 2.0), Align2::LEFT_BOTTOM, format!("{value:.1}"), theme::regular(theme::UI_XS), theme::text_secondary());
    }
    let points: Vec<egui::Pos2> = samples.iter().map(|(time_ms, value)| pos2(timeline.x_of(*time_ms), y_of(*value))).collect();
    painter.add(egui::Shape::line(points, Stroke::new(1.5, theme::accent())));
    painter.text(pos2(rect.right() - 8.0, rect.top() + 8.0), Align2::RIGHT_TOP, rows::label_of(property), theme::medium(theme::UI_SM), theme::text_primary());
    let Some(layer) = composition.layer(node) else { return };
    let Some(track) = layer.track(property) else { return };
    let mut picked = None;
    let mut starts_drag = false;
    let mut menu = None;
    for key in &track.keys {
        let key_ref = KeyRef { node, property, time_ms: key.time_ms + layer.offset_ms };
        let center = pos2(timeline.x_of(key_ref.time_ms), y_of(value_at(key_ref.time_ms)));
        let is_selected = timeline.selected_keys.iter().any(|selected| rows::same_key(selected, &key_ref));
        let fill = if is_selected { theme::accent() } else { theme::bg_panel() };
        painter.circle(center, KEY_RADIUS, fill, Stroke::new(1.5, theme::accent()));
        let response = ui.interact(Rect::from_center_size(center, Vec2::splat(KEY_RADIUS * 3.0)), ui.scope_id().with(("graph-key", (key.time_ms * 100.0) as i64)), Sense::click_and_drag());
        if response.clicked() || response.drag_started() {
            picked = Some(key_ref);
        }
        starts_drag |= response.drag_started();
        if response.secondary_clicked() {
            menu = Some((vec![key_ref], center));
        }
    }
    if let Some(key) = picked
        && !app.motion_ui.timeline.selected_keys.iter().any(|selected| rows::same_key(selected, &key))
    {
        app.motion_ui.timeline.selected_keys = vec![key];
    }
    if starts_drag {
        app.motion_ui.timeline.drag = Some(TimeDrag::Keys { delta_ms: 0.0 });
    }
    if let Some(menu) = menu {
        app.motion_ui.timeline.selected_keys = menu.0.clone();
        app.motion_ui.timeline.easing_menu = Some(menu);
        app.motion_ui.timeline.is_easing_menu_new = true;
    }
}

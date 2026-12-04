//! Summary rows in the time area (MO9.3, MO9.2): the row of a closed layer's bar and the row of a property group
//! show the keys of all their properties as one diamond per instant. A click on a diamond selects the keys at that
//! instant, a drag moves them together, a click on a group's blank row selects its keys, and the keys inside a
//! rectangle count as hit. Also the group rows' caret and name in the layer list.

use super::groups::{self, PropertyGroup};
use super::rows::{
    INDENT, KEY_HALF, NAME_X, RowEvent, TimeDrag, blank_gesture, is_adding, same_key,
};
use super::key_glyph::{key_shape, paint_key_shape};
use super::{TimelineState, select};
use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::motion::edit::{self, KeyRef};
use crate::theme;
use eframe::egui::{self, Align2, Rect, Sense, Ui, Vec2, pos2};
use fc_core::Id;
use fc_core::motion::composition::{Composition, Property};

/// The keys at the diamond under `pointer` on a summary row, all `properties` of `node` at that instant.
pub(super) fn summary_key_at(
    timeline: &TimelineState,
    composition: &Composition,
    node: Id,
    properties: &[Property],
    pointer: egui::Pos2,
) -> Option<Vec<KeyRef>> {
    let layer = composition.layer(node)?;
    let reach_ms = KEY_HALF * 1.4 / timeline.px_per_ms.max(f32::EPSILON);
    let pointer_ms = timeline.time_at(pointer.x);
    let nearest = layer
        .tracks
        .iter()
        .filter(|track| properties.contains(&track.property))
        .flat_map(|track| track.keys.iter().map(|key| key.time_ms + layer.offset_ms))
        .filter(|time_ms| (time_ms - pointer_ms).abs() <= reach_ms)
        .min_by(|a, b| (a - pointer_ms).abs().total_cmp(&(b - pointer_ms).abs()))?;
    Some(select::keys_at(composition, node, properties, nearest))
}

/// A drag that starts on a summary diamond: its keys are selected unless they are already, then they move together
/// (Alt: stretch, as on a single key).
pub(super) fn begin_summary_drag(app: &FrankApp, keys: Vec<KeyRef>, wants_scale: bool, events: &mut Vec<RowEvent>) {
    let selected = &app.motion_ui.timeline.selected_keys;
    let is_selected = keys.iter().all(|key| selected.iter().any(|other| same_key(other, key)));
    let Some(&grab) = keys.first() else { return };
    if !is_selected {
        events.push(RowEvent::SelectKeys { keys, is_adding: false });
    }
    events.push(RowEvent::BeginKeyDrag { grab, wants_scale });
}

/// The keys of `properties` of a layer drawn as small diamonds on a summary row (a closed layer's bar or a group's
/// row): selected ones in the accent and moving with a drag, the ones inside the rectangle reported as hits.
pub(super) fn paint_summary(
    app: &FrankApp,
    ui: &Ui,
    time: Rect,
    composition: &Composition,
    node: Id,
    properties: &[Property],
    events: &mut Vec<RowEvent>,
) {
    let timeline = &app.motion_ui.timeline;
    let Some(layer) = composition.layer(node) else { return };
    let painter = ui.painter().with_clip_rect(timeline.composition_clip(time, composition.duration_ms, KEY_HALF + 1.0));
    for track in layer.tracks.iter().filter(|track| properties.contains(&track.property)) {
        for key in &track.keys {
            let key_ref = KeyRef { node, property: track.property, time_ms: key.time_ms + layer.offset_ms };
            let is_selected = is_key_selected(timeline, &key_ref);
            let center = pos2(timeline.x_of(shown_time(timeline, composition, &key_ref, is_selected)), time.center().y);
            let color = if is_selected { theme::accent() } else { theme::text_primary() };
            paint_key_shape(&painter, center, KEY_HALF * 0.7, key_shape(key), color);
            if timeline.marquee_rect.is_some_and(|rect| rect.contains(pos2(timeline.x_of(key_ref.time_ms), center.y))) {
                events.push(RowEvent::MarqueeHit(key_ref));
            }
        }
    }
}

pub(super) fn is_key_selected(timeline: &TimelineState, key: &KeyRef) -> bool {
    !timeline.selected_keys.is_empty() && timeline.selected_keys.iter().any(|selected| same_key(selected, key))
}

/// The time a key is drawn at: where it is, or where the drag in progress takes it when it is selected.
pub(super) fn shown_time(timeline: &TimelineState, composition: &Composition, key: &KeyRef, is_selected: bool) -> f32 {
    if !is_selected {
        return key.time_ms;
    }
    match &timeline.drag {
        Some(TimeDrag::Keys { .. }) => key.time_ms + timeline.shown_delta_ms,
        Some(TimeDrag::ScaleKeys { anchor_ms, grab_ms, .. }) => {
            let factor = edit::scale_factor(composition, *anchor_ms, *grab_ms, timeline.shown_delta_ms);
            anchor_ms + (key.time_ms - anchor_ms) * factor
        }
        _ => key.time_ms,
    }
}

/// A group's caret and name (MO9.2): the caret opens or closes it, the name selects the keys of its properties.
#[expect(clippy::too_many_arguments, reason = "one row's cells; a struct would only rename the same values")]
pub(super) fn group_list(
    app: &FrankApp,
    ui: &mut Ui,
    list: Rect,
    composition: &Composition,
    node: Id,
    depth: usize,
    group: PropertyGroup,
    events: &mut Vec<RowEvent>,
) {
    let center_y = list.center().y;
    let indent = NAME_X + (depth + 1) as f32 * INDENT;
    let is_open = groups::is_open(&app.motion_ui.timeline.groups, node, group, composition.layer(node));
    let caret_rect = Rect::from_center_size(pos2(list.left() + indent - 10.0, center_y), Vec2::splat(14.0));
    let caret = ui.interact(caret_rect, ui.scope_id().with(("group-caret", node, group)), Sense::click());
    icons::paint(
        ui.painter(),
        caret_rect,
        if is_open { Icon::CaretDown } else { Icon::CaretRight },
        theme::icon_secondary(),
    );
    if caret.clicked() {
        events.push(RowEvent::ToggleGroup { node, group, is_open: !is_open });
    }
    let name_right = app.motion_ui.timeline.columns.layout().name_right();
    let name_rect =
        Rect::from_min_max(pos2(list.left() + indent, list.top()), pos2(list.left() + name_right - 8.0, list.bottom()));
    let name = ui.interact(name_rect, ui.scope_id().with(("group-name", node, group)), Sense::click());
    let font = theme::medium(theme::UI_SM);
    ui.painter().with_clip_rect(name_rect).text(
        pos2(name_rect.left() + 4.0, center_y),
        Align2::LEFT_CENTER,
        group.label(),
        font,
        theme::text_primary(),
    );
    if name.clicked() {
        let keys = select::keys_of(composition, node, group.properties());
        events.push(RowEvent::SelectKeys { keys, is_adding: is_adding(ui) });
    }
}

/// A group's summary row in the time area: the keys of its properties, selectable and draggable as one (MO9.3).
pub(super) fn group_time(
    app: &FrankApp,
    ui: &mut Ui,
    time: Rect,
    composition: &Composition,
    node: Id,
    group: PropertyGroup,
    events: &mut Vec<RowEvent>,
) {
    let properties = group.properties();
    paint_summary(app, ui, time, composition, node, properties, events);
    let response = ui.interact(time, ui.scope_id().with(("group-time", node, group)), Sense::click_and_drag());
    let grabbed_at = ui.input(|input| input.pointer.press_origin()).or_else(|| response.interact_pointer_pos());
    let key =
        grabbed_at.and_then(|pointer| summary_key_at(&app.motion_ui.timeline, composition, node, properties, pointer));
    if response.clicked() {
        // A diamond selects its instant; the blank row selects the group's keys (MO10.3's summary row).
        let keys = key.clone().unwrap_or_else(|| select::keys_of(composition, node, properties));
        events.push(RowEvent::SelectKeys { keys, is_adding: is_adding(ui) });
    }
    if response.drag_started() {
        match key {
            Some(keys) => begin_summary_drag(app, keys, ui.input(|input| input.modifiers.alt), events),
            None => blank_gesture(ui, &response, events),
        }
    }
}

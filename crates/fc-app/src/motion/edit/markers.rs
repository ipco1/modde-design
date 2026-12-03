//! The marker, work area and render range edits the Motion screen sends (MO13.1, MO13.2, MO23.2): `*` and the
//! ruler menu add a marker at the playhead, dragging and the popover change it, `B` / `N` and the work area's
//! handles set the work area, a queue row's range menu changes what it renders. Each is a `motion_apply` with the
//! operation of the same name (`marker_add`, `marker_update`, `marker_delete`, `work_area_set`,
//! `render_queue_update`).

use super::{node, run};
use crate::app::FrankApp;
use fc_core::command::Command;
use fc_core::motion::apply::{MarkerAdd, MarkerDelete, MarkerUpdate, WorkAreaSet};
use fc_core::motion::markers::{MarkerRef, RangeInput, TimeSpan};
use fc_core::motion::{MotionApply, MotionCommand, MotionOp};
use fc_core::{Id, motion};

/// `marker_add` at the playhead on the ruler, or on `layer`'s bar (`*`, the ruler menu's Add marker, a layer
/// bar's menu). Works while playing: the playhead is where the beat was heard. Returns the new marker's id.
pub fn add_at_playhead(app: &mut FrankApp, layer: Option<Id>) -> Option<u64> {
    let composition = super::super::composition(app)?;
    let time_ms = composition.grid_snap(app.motion_ui.playhead_ms);
    let add = MarkerAdd {
        composition: app.motion_ui.active.map(node),
        time_ms,
        layer: layer.map(node),
        ..Default::default()
    };
    let command = Command::Motion(MotionCommand::Apply(MotionApply {
        board: app.current,
        ops: vec![MotionOp::MarkerAdd(add)],
    }));
    let outcome = app.dispatch(command).ok()?;
    let id = outcome.parts.first().copied();
    app.motion_ui.timeline.markers.selected = id;
    id
}

/// `marker_update` with the fields of `update` on marker `id` of the open composition.
pub fn update(app: &mut FrankApp, id: u64, mut update: MarkerUpdate) -> bool {
    update.composition = app.motion_ui.active.map(node);
    update.marker = MarkerRef::Id(id);
    run(app, vec![MotionOp::MarkerUpdate(update)])
}

/// A marker update that changes nothing yet, to fill in.
pub fn blank_update(id: u64) -> MarkerUpdate {
    MarkerUpdate {
        composition: None,
        marker: MarkerRef::Id(id),
        name: None,
        time_ms: None,
        duration_ms: None,
        color: None,
        note: None,
    }
}

/// `marker_delete` (Delete marker in the popover or the marker menu).
pub fn delete(app: &mut FrankApp, id: u64) {
    let delete = MarkerDelete { composition: app.motion_ui.active.map(node), markers: vec![MarkerRef::Id(id)] };
    if run(app, vec![MotionOp::MarkerDelete(delete)]) && app.motion_ui.timeline.markers.selected == Some(id) {
        app.motion_ui.timeline.markers.selected = None;
    }
}

/// Which end of the work area a gesture sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AreaEnd {
    Start,
    End,
}

/// `B` and `N`: the work area's start or end at the playhead (MO13.2.1).
pub fn work_area_at_playhead(app: &mut FrankApp, end: AreaEnd) {
    let Some(composition) = super::super::composition(app) else { return };
    let time_ms = composition.grid_snap(app.motion_ui.playhead_ms);
    let set = match end {
        AreaEnd::Start => WorkAreaSet { start_ms: Some(time_ms), ..Default::default() },
        AreaEnd::End => WorkAreaSet { end_ms: Some(time_ms), ..Default::default() },
    };
    set_work_area(app, set);
}

/// `work_area_set` with both ends (dragging the bar or a handle, on release).
pub fn work_area_to(app: &mut FrankApp, span: TimeSpan) {
    let set = WorkAreaSet { start_ms: Some(span.start_ms), end_ms: Some(span.end_ms), ..Default::default() };
    set_work_area(app, set);
}

/// The marker menu's "Work area to this span".
pub fn work_area_to_marker(app: &mut FrankApp, id: u64) {
    set_work_area(app, WorkAreaSet { marker: Some(MarkerRef::Id(id)), ..Default::default() });
}

/// The ruler menu's "Clear work area".
pub fn clear_work_area(app: &mut FrankApp) {
    set_work_area(app, WorkAreaSet { clear: true, ..Default::default() });
}

fn set_work_area(app: &mut FrankApp, mut set: WorkAreaSet) {
    set.composition = app.motion_ui.active.map(node);
    run(app, vec![MotionOp::WorkAreaSet(set)]);
}

/// `render_queue_update` with only a `range` (the queue rows send their changes together, in one update).
#[cfg(test)]
pub fn set_queue_range(app: &mut FrankApp, id: u64, range: RangeInput) {
    let update = fc_core::motion::apply::RenderQueueUpdate { id, range: Some(range), ..Default::default() };
    run(app, vec![MotionOp::RenderQueueUpdate(update)]);
}

/// The range menu's choice for two markers.
pub fn between(from: u64, to: u64) -> RangeInput {
    let range = motion::markers::MarkersRange { from_marker: MarkerRef::Id(from), to_marker: MarkerRef::Id(to) };
    RangeInput::Markers(range)
}

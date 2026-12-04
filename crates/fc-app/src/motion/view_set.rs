//! The Motion fields of a live `view_set` (MO26): open or close a composition's tab, zoom the time axis, and move
//! the keyboard focus between panels. All of it is view state, the same things a click on a tab, the footer's zoom
//! slider or `\` do, so nothing here is a `Command`.

use super::focus::MotionPanel;
use super::{composition, timeline};
use crate::app::FrankApp;
use fc_core::remote::ViewSet;
use fc_core::{BoardId, Id};

/// Whether `view_set` carries any Motion field.
pub fn is_motion_view(view_set: &ViewSet) -> bool {
    view_set.motion_open_composition.is_some()
        || view_set.motion_close_composition.is_some()
        || view_set.motion_time_zoom_px_per_second.is_some()
        || view_set.motion_time_fit
        || view_set.motion_focus.is_some()
        || view_set.motion_viewer.is_some()
}

/// Applies the Motion fields of `view_set`. A refused value changes nothing.
pub fn apply(app: &mut FrankApp, view_set: &ViewSet) -> Result<(), String> {
    check(view_set)?;
    if let Some(wanted) = view_set.motion_open_composition {
        open_composition(app, wanted)?;
    }
    if let Some(wanted) = view_set.motion_close_composition {
        close_composition(app, wanted)?;
    }
    if view_set.motion_time_zoom_px_per_second.is_some() || view_set.motion_time_fit {
        require_motion(app)?;
        zoom_time(app, view_set);
    }
    if let Some(focus) = view_set.motion_focus {
        require_motion(app)?;
        app.motion_ui.focus.set(MotionPanel::from_focus(focus));
    }
    if let Some(viewer) = &view_set.motion_viewer {
        require_motion(app)?;
        app.motion_ui.viewer.aids.apply(viewer)?;
    }
    Ok(())
}

fn check(view_set: &ViewSet) -> Result<(), String> {
    if let Some(zoom) = view_set.motion_time_zoom_px_per_second
        && !(zoom.is_finite() && zoom > 0.0)
    {
        return Err("motion_time_zoom_px_per_second must be a positive number".to_owned());
    }
    if let Some(viewer) = &view_set.motion_viewer {
        viewer.check()?;
    }
    Ok(())
}

fn require_motion(app: &FrankApp) -> Result<(), String> {
    if super::is_active(app) { Ok(()) } else { Err("Motion is not open; open a composition first".to_owned()) }
}

/// Opens composition `wanted` in its tab, going to its board and into Motion first when need be.
fn open_composition(app: &mut FrankApp, wanted: Id) -> Result<(), String> {
    let board = board_of_composition(app, wanted).ok_or_else(|| format!("composition {wanted} does not exist"))?;
    if board != app.current {
        app.open_board(board);
    }
    if !super::is_active(app) {
        super::enter(app);
    }
    if !super::is_active(app) {
        return Err("Motion could not open on this board".to_owned());
    }
    super::open_tab(app, wanted);
    Ok(())
}

/// The board whose timeline holds composition `wanted`.
fn board_of_composition(app: &FrankApp, wanted: Id) -> Option<BoardId> {
    if app.doc.timeline.composition_by_id(wanted).is_some() {
        return Some(app.current);
    }
    app.ws.boards.values().find(|board| board.doc.timeline.composition_by_id(wanted).is_some()).map(|board| board.id)
}

fn close_composition(app: &mut FrankApp, wanted: Id) -> Result<(), String> {
    require_motion(app)?;
    if !app.motion_ui.tabs.contains(&wanted) {
        return Err(format!("composition {wanted} has no open tab"));
    }
    super::close_tab(app, wanted);
    Ok(())
}

/// The time axis fitted to the composition, or zoomed to `px_per_second` (clamped by the same limits as `=`).
fn zoom_time(app: &mut FrankApp, view_set: &ViewSet) {
    let Some(duration_ms) = composition(app).map(|composition| composition.duration_ms) else { return };
    if view_set.motion_time_fit || app.motion_ui.timeline.px_per_ms <= 0.0 {
        timeline::fit(&mut app.motion_ui.timeline, duration_ms);
    }
    if view_set.motion_time_fit {
        return;
    }
    if let Some(px_per_second) = view_set.motion_time_zoom_px_per_second {
        let factor = px_per_second / 1_000.0 / app.motion_ui.timeline.px_per_ms.max(f32::EPSILON);
        timeline::zoom_by(app, factor);
    }
}

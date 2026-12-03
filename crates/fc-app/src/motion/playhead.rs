//! Moving the playhead to a typed time (MO5.3): the time code's field (`bars.rs`) and the `playhead_set` tool both go
//! through here, so a time means the same to a person and to an agent. The playhead is view state, so this is not a
//! `Command`; the tool is live only.

use super::{composition, seek};
use crate::app::FrankApp;
use fc_core::motion::time_entry::{self, EntryContext};
use fc_core::remote::{PlayheadSet, PlayheadState};

/// Goes to the time `text` stands for (see `time_entry::parse_entry`: `1.5s`, `36f`, `0:00:01:12`, `+10`, `-0.5s`),
/// measured in the user's time units. Answers where the playhead landed, clamped to the composition.
pub fn go_to_entry(app: &mut FrankApp, text: &str) -> Result<f32, String> {
    let Some(composition) = composition(app) else { return Err("open a composition first".to_owned()) };
    let context = EntryContext {
        playhead_ms: app.motion_ui.playhead_ms,
        fps: composition.fps,
        units: crate::prefs::time_units(),
    };
    let time_ms = time_entry::parse_entry(text, &context)?;
    seek(app, time_ms);
    Ok(app.motion_ui.playhead_ms)
}

/// `playhead_set`: a time in milliseconds or a typed entry, on the composition shown or the one named. The
/// composition named opens first when it isn't the one shown.
pub fn apply(app: &mut FrankApp, request: &PlayheadSet) -> Result<PlayheadState, String> {
    if !super::is_active(app) {
        return Err("Motion is not open; open a composition with view_set motion_open_composition first".to_owned());
    }
    if let Some(wanted) = request.composition
        && app.motion_ui.active != Some(wanted)
    {
        if app.doc.timeline.composition_by_id(wanted).is_none() {
            return Err(format!("composition {wanted} does not exist on this board"));
        }
        super::open_tab(app, wanted);
    }
    match (request.time_ms, &request.entry) {
        (Some(time_ms), _) if !time_ms.is_finite() => return Err("time_ms must be a finite number".to_owned()),
        (Some(time_ms), _) => seek(app, time_ms),
        (None, Some(entry)) => {
            go_to_entry(app, entry)?;
        }
        (None, None) => {}
    }
    state(app).ok_or_else(|| "open a composition first".to_owned())
}

/// Where the playhead is, in the user's time units.
pub fn state(app: &FrankApp) -> Option<PlayheadState> {
    let composition = composition(app)?;
    let time_ms = app.motion_ui.playhead_ms;
    Some(PlayheadState {
        composition: composition.id(),
        time_ms,
        frame: time_entry::frame_of(time_ms, composition.fps),
        label: time_entry::format_time(time_ms, composition.fps, crate::prefs::time_units()),
        duration_ms: composition.duration_ms,
    })
}

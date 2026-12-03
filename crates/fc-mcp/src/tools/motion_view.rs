//! Motion's view state and the user's shortcut sets over MCP (MO26, live mode only): `playhead_set` moves the
//! playhead the way typing in the time code does, and `shortcut_preset_save` is Settings › Keyboard shortcuts' set
//! menu › Save as…. Opening tabs, zooming the time axis and moving the keyboard focus are `view_set` fields; every
//! other shortcut change is `prefs_set`.

use super::{Desc, Tool, parse};
use fc_core::remote::{PlayheadSet, PrefsSet, Request, ViewCommand};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Saves the keyboard shortcuts in use as a named set and switches to it (Settings › Keyboard shortcuts, the set
/// menu › Save as…). The set it was copied from stays as it was; give keys to the copy with `prefs_set`
/// `custom_shortcuts`, switch sets with `prefs_set` `active_shortcut_set`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ShortcutPresetSave {
    /// The set's name, at most 40 characters. A name another set has, or `After Effects`, is refused.
    pub name: String,
}

pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool {
            name: "playhead_set",
            desc: Desc::Schema("Live mode only: moves Motion's playhead."),
            schema: || schemars::schema_for!(PlayheadSet),
            run: |server, args| {
                let view = ViewCommand::PlayheadSet(parse::<PlayheadSet>(args)?);
                server.live_only(&Request::View { view })
            },
        },
        Tool {
            name: "shortcut_preset_save",
            desc: Desc::Schema("Live mode only: saves the keyboard shortcuts in use as a named set."),
            schema: || schemars::schema_for!(ShortcutPresetSave),
            run: |server, args| {
                let save = parse::<ShortcutPresetSave>(args)?;
                let set = PrefsSet { saves_shortcut_set_as: Some(save.name), ..Default::default() };
                server.live_only(&Request::View { view: ViewCommand::PrefsSet(set) })
            },
        },
    ]
}

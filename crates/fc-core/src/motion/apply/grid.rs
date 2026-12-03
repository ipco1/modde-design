//! `motion_apply`'s time grid operation (MO13.4): which instants the app puts keys, bars and the playhead on.

use super::{Result, Run};
use crate::design_tree::NodeRef;
use crate::motion::snap::TimeGrid;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Chooses the composition's time grid (Motion: the timeline footer's Snap menu, MO13.4): `{"frames": 1}` puts keys
/// dragged or nudged in the app on every frame (the default), `{"frames": 5}` on every fifth, `"off"` anywhere,
/// between frames included. It never moves a key and no command rounds to it: `keys_set` and `keys_move` take the
/// exact time they are given, and `keys_quantize` puts keys on whole frames.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TimeGridSet {
    /// Default: the composition the previous operation used, else the board's only one.
    #[serde(default)]
    pub composition: Option<NodeRef>,
    /// `"off"`, or `{"frames": N}` with N from 1 to 240.
    pub grid: TimeGrid,
}

impl Run<'_> {
    pub(super) fn time_grid_set(&mut self, set: &TimeGridSet) -> Result<()> {
        let index = self.composition(&set.composition)?;
        self.compositions[index].time_grid = set.grid.check()?;
        Ok(())
    }
}

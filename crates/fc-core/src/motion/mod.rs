//! Animation, in two shapes that share a board's [`Timeline`]:
//!
//! - **Draft item keys** (this file): per-item tracks of five transform properties ([`Prop`]) with absolute world
//!   values and one easing per segment ([`Ease`]), the inspector's ◆ toggle (`key_set`, `key_remove`).
//! - **Compositions** (Motion mode, [`composition`]): a Design frame with time. Each animated node of the frame is a
//!   [`composition::TimeLayer`] with its timing and its tracks; values are relative to what Design says, so a key
//!   never repeats a coordinate and a node moved in Design keeps its animation. [`easing`] holds the per-side
//!   interpolation (After Effects' model) and the presets, [`evaluate`] the pure "what does the frame look like at
//!   this instant" ([`evaluate::frame_at`]), [`styles`] the animation presets, [`apply`] the commands
//!   (`motion_apply` and the tools named after its operations) and [`read`] what agents and the timeline read.
//!
//! Time in compositions is milliseconds (`f32`, the spec's choice: changing the fps moves nothing). The fps only
//! sets the frame grid keys can snap to and the render.

pub mod apply;
pub mod blur;
pub mod composition;
pub mod easing;
pub mod evaluate;
pub mod instances;
pub mod legacy_scale;
pub mod links;
pub mod looks;
pub mod markers;
pub mod output;
pub mod pose_cache;
pub mod pose_read;
pub mod read;
pub mod saved_styles;
pub mod snap;
pub mod spatial;
pub mod styles;
pub mod target;
pub mod time_entry;
pub mod timing;
pub mod variables;
pub mod velocity;
pub mod viewer_view;
#[cfg(test)]
mod looks_tests;
#[cfg(test)]
mod blur_tests;
#[cfg(test)]
mod anchor_tests;
#[cfg(test)]
mod spring_path_tests;
#[cfg(test)]
mod dimension_tests;
#[cfg(test)]
mod legacy_scale_tests;
#[cfg(test)]
mod switches_tests;
#[cfg(test)]
mod nest_tests;
#[cfg(test)]
mod compositions_tests;
#[cfg(test)]
mod markers_tests;
#[cfg(test)]
mod queue_tests;
#[cfg(test)]
mod output_settings_tests;
#[cfg(test)]
mod trash_tests;
#[cfg(test)]
mod snap_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod keys_style_tests;
#[cfg(test)]
mod radius_tests;
#[cfg(test)]
mod stroke_tests;
#[cfg(test)]
mod layer_edit_tests;
#[cfg(test)]
mod velocity_tests;
#[cfg(test)]
mod viewer_tests;
#[cfg(test)]
mod timeline_p1_tests;
#[cfg(test)]
mod child_layer_tests;

pub use apply::{MotionApply, MotionCommand, MotionOp};
pub use composition::{Composition, DimensionPair, Property};

use crate::model::Id;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
pub enum Prop {
    X,
    Y,
    Rotation,
    Scale,
    Opacity,
}

impl Prop {
    pub const ALL: [Prop; 5] = [Prop::X, Prop::Y, Prop::Rotation, Prop::Scale, Prop::Opacity];

    pub fn label(self) -> &'static str {
        match self {
            Prop::X => "X",
            Prop::Y => "Y",
            Prop::Rotation => "Rotation",
            Prop::Scale => "Scale",
            Prop::Opacity => "Opacity",
        }
    }
}

/// Easing applied on the segment that *starts* at a keyframe.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum Ease {
    Linear,
    #[default]
    EaseInOut,
    EaseIn,
    EaseOut,
    Hold,
}

impl Ease {
    pub const ALL: [Ease; 5] = [Ease::Linear, Ease::EaseInOut, Ease::EaseIn, Ease::EaseOut, Ease::Hold];

    pub fn label(self) -> &'static str {
        match self {
            Ease::Linear => "Linear",
            Ease::EaseInOut => "Ease in-out",
            Ease::EaseIn => "Ease in",
            Ease::EaseOut => "Ease out",
            Ease::Hold => "Hold",
        }
    }

    pub fn apply(self, t: f32) -> f32 {
        match self {
            Ease::Linear => t,
            Ease::EaseIn => t * t * t,
            Ease::EaseOut => 1.0 - (1.0 - t).powi(3),
            Ease::EaseInOut => {
                if t < 0.5 {
                    4.0 * t * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
                }
            }
            Ease::Hold => 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Keyframe {
    pub time: f32,
    pub value: f32,
    pub ease: Ease,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub item: Id,
    pub prop: Prop,
    /// Always sorted by time.
    pub keys: Vec<Keyframe>,
}

impl Track {
    pub fn sample(&self, t: f32) -> Option<f32> {
        let first = self.keys.first()?;
        if t <= first.time {
            return Some(first.value);
        }
        for w in self.keys.windows(2) {
            let (a, b) = (w[0], w[1]);
            if t < b.time {
                let span = (b.time - a.time).max(1e-6);
                let k = a.ease.apply((t - a.time) / span);
                return Some(a.value + (b.value - a.value) * k);
            }
        }
        self.keys.last().map(|k| k.value)
    }

    pub fn key_at(&self, t: f32) -> Option<usize> {
        self.keys.iter().position(|k| (k.time - t).abs() < KEY_EPSILON)
    }
}

pub const KEY_EPSILON: f32 = 1.0 / 120.0;

/// A board's animation: Draft's item keys (`duration`, `fps`, `looping` and `tracks`, in seconds) and the Motion
/// compositions of its Design frames.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Timeline {
    pub duration: f32,
    pub fps: f32,
    pub looping: bool,
    pub tracks: Vec<Track>,
    /// The Motion compositions of the board's Design frames. A frame's own keep their order, the first being its
    /// default (several per frame, MO1.3).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub compositions: Vec<Composition>,
    /// Compositions waiting to be rendered (Motion's render queue tab), in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub render_queue: Vec<output::RenderItem>,
    /// Named output settings (MO22.7), for "Add to queue" and the queue rows.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub output_templates: Vec<output::OutputTemplate>,
    /// The name of the template "Add to queue" starts a new item from; `None`: the composition's output.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_template: Option<String>,
    /// Animation styles the user saved from keys (MO15.4), in the order they were saved.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub saved_styles: Vec<saved_styles::SavedStyle>,
}

impl Default for Timeline {
    fn default() -> Self {
        Timeline {
            duration: 4.0,
            fps: 30.0,
            looping: true,
            tracks: Vec::new(),
            compositions: Vec::new(),
            render_queue: Vec::new(),
            output_templates: Vec::new(),
            default_template: None,
            saved_styles: Vec::new(),
        }
    }
}

impl Timeline {
    pub fn track(&self, item: Id, prop: Prop) -> Option<&Track> {
        self.tracks.iter().find(|t| t.item == item && t.prop == prop)
    }

    pub fn track_mut(&mut self, item: Id, prop: Prop) -> Option<&mut Track> {
        self.tracks.iter_mut().find(|t| t.item == item && t.prop == prop)
    }

    /// Inserts or updates the key at `time`.
    pub fn set_key(&mut self, item: Id, prop: Prop, time: f32, value: f32) {
        if self.track(item, prop).is_none() {
            self.tracks.push(Track { item, prop, keys: Vec::new() });
        }
        let track = self.track_mut(item, prop).expect("track was just ensured");
        if let Some(i) = track.key_at(time) {
            track.keys[i].value = value;
        } else {
            let i = track.keys.partition_point(|k| k.time < time);
            track.keys.insert(i, Keyframe { time, value, ease: Ease::default() });
        }
    }

    /// Removes the key at `time`; drops the track once it has no keys.
    pub fn remove_key(&mut self, item: Id, prop: Prop, time: f32) {
        if let Some(track) = self.track_mut(item, prop)
            && let Some(i) = track.key_at(time)
        {
            track.keys.remove(i);
        }
        self.tracks.retain(|t| !t.keys.is_empty());
    }

    /// Moves a key to a new time, keeping keys sorted. Returns the key's new index.
    /// The move is ignored if another key already sits at `new_time`.
    pub fn move_key(&mut self, item: Id, prop: Prop, index: usize, new_time: f32) -> usize {
        let new_time = new_time.clamp(0.0, self.duration);
        let Some(track) = self.track_mut(item, prop) else { return index };
        let Some(mut key) = track.keys.get(index).copied() else { return index };
        let taken = track.keys.iter().enumerate().any(|(i, k)| i != index && (k.time - new_time).abs() < KEY_EPSILON);
        if taken {
            return index;
        }
        track.keys.remove(index);
        key.time = new_time;
        let i = track.keys.partition_point(|k| k.time < key.time);
        track.keys.insert(i, key);
        i
    }

    pub fn is_animated(&self, item: Id) -> bool {
        self.tracks.iter().any(|t| t.item == item)
    }

    /// The default composition of a Design frame (its first, MO1.3.2).
    pub fn composition(&self, frame: Id) -> Option<&Composition> {
        self.compositions.iter().find(|composition| composition.frame == frame)
    }

    /// The composition known by `id` (`Composition::id`): the one with that id of its own, else the default
    /// composition of the frame with that id.
    pub fn composition_by_id(&self, id: Id) -> Option<&Composition> {
        let own = self.compositions.iter().find(|composition| composition.id == Some(id));
        own.or_else(|| self.composition(id))
    }

    /// A frame's compositions, the default first.
    pub fn compositions_of(&self, frame: Id) -> impl Iterator<Item = &Composition> {
        self.compositions.iter().filter(move |composition| composition.frame == frame)
    }

    /// The composition an instance of `main` plays when its layer picks `chosen`: that one if it is still one of
    /// `main`'s, else `main`'s default.
    pub fn played_by(&self, main: Id, chosen: Option<Id>) -> Option<&Composition> {
        let picked = chosen.and_then(|id| self.composition_by_id(id)).filter(|composition| composition.frame == main);
        picked.or_else(|| self.composition(main))
    }

    /// Drops what animates removed items: their Draft tracks, their time layers, and the compositions of removed
    /// frames. The trash takes the time layers of deleted nodes first (`trash::take_items`) and gives them back.
    pub fn forget(&mut self, ids: &[Id]) {
        self.tracks.retain(|track| !ids.contains(&track.item));
        self.compositions.retain(|composition| !ids.contains(&composition.frame));
        for composition in &mut self.compositions {
            composition.layers.retain(|layer| !ids.contains(&layer.node));
            composition.markers.retain(|marker| marker.layer.is_none_or(|node| !ids.contains(&node)));
        }
    }
}

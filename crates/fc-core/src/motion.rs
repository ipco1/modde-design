//! Basic keyframe animation (the "Motion" organ).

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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Timeline {
    pub duration: f32,
    pub fps: f32,
    pub looping: bool,
    pub tracks: Vec<Track>,
}

impl Default for Timeline {
    fn default() -> Self {
        Timeline { duration: 4.0, fps: 30.0, looping: true, tracks: Vec::new() }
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
}

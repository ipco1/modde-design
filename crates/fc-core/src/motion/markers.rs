//! Markers, the work area and render ranges (spec MO13.1, MO13.2, MO22.1, MO23.2): named instants of a
//! composition, the stretch playback stays in, and which stretch a render draws.
//!
//! **Markers.** A composition marker sits on the time ruler at a composition time; a layer marker sits on a
//! layer's bar and is stored in that layer's time (composition time minus the layer's `offset_ms`, as keys are), so
//! moving the bar moves it. A marker may have a duration (a span), a name, a colour and a note. Names may repeat
//! (beats tapped with `*` have none); a name that is used once names its marker in every Motion tool.
//!
//! **Work area.** A stretch of the composition (`TimeSpan`) that playback and its loop stay inside (the app's
//! view state) and that a render can use. It is composition data, so every replica plays and renders the same
//! stretch. It is read clamped into the composition ([`Composition::play_span`]), so shortening the composition
//! never leaves it pointing past the end.
//!
//! **Render ranges.** A render queue item renders the whole composition, the work area, the stretch between two
//! markers (by id, so it follows them when they move) or two times. [`RenderRange::span`] resolves it when the
//! render starts; [`frame_times`] gives the instants it draws.

use super::composition::{Composition, Repeat};
use crate::model::Id;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Most markers one composition holds (composition and layer markers together).
pub const MAX_MARKERS: usize = 1_000;
/// Longest marker note (characters).
pub const MAX_NOTE_CHARS: usize = 2_000;
/// Shortest work area or render range: anything shorter can't hold a frame at the highest frame rate.
pub const MIN_SPAN_MS: f32 = 1.0;

/// A named instant (or span) of a composition (MO13.1).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Marker {
    /// Unique among the composition's markers.
    pub id: u64,
    /// Composition time; for a layer marker, the layer's time (it moves with the layer's bar).
    pub time_ms: f32,
    /// How long it lasts; 0: an instant.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub duration_ms: f32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default, skip_serializing_if = "MarkerColor::is_default")]
    pub color: MarkerColor,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// The node whose layer the marker sits on; `None`: a composition marker on the ruler.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<Id>,
}

fn is_zero(value: &f32) -> bool {
    *value == 0.0
}

/// A marker's colour: the timeline's label colours, so it reads in light and dark alike.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MarkerColor {
    #[default]
    Gray,
    Blue,
    Purple,
    Green,
    Yellow,
    Pink,
}

impl MarkerColor {
    pub const ALL: [MarkerColor; 6] = [
        MarkerColor::Gray,
        MarkerColor::Blue,
        MarkerColor::Purple,
        MarkerColor::Green,
        MarkerColor::Yellow,
        MarkerColor::Pink,
    ];

    pub fn is_default(&self) -> bool {
        *self == MarkerColor::default()
    }

    pub fn label(self) -> &'static str {
        match self {
            MarkerColor::Gray => "Gray",
            MarkerColor::Blue => "Blue",
            MarkerColor::Purple => "Purple",
            MarkerColor::Green => "Green",
            MarkerColor::Yellow => "Yellow",
            MarkerColor::Pink => "Pink",
        }
    }
}

/// A marker as a tool names it: its id, or its name when one marker has it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum MarkerRef {
    Id(u64),
    Name(String),
}

/// A stretch of composition time, `start_ms` up to `end_ms`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TimeSpan {
    pub start_ms: f32,
    pub end_ms: f32,
}

impl TimeSpan {
    pub fn length_ms(&self) -> f32 {
        self.end_ms - self.start_ms
    }

    pub fn contains(&self, time_ms: f32) -> bool {
        time_ms >= self.start_ms && time_ms < self.end_ms
    }

    /// The time shown `elapsed_ms` after `start_ms` while playing inside the span, after the repeat mode (MO5.4):
    /// a loop starts again at `start_ms`, a ping-pong turns at the ends, a single play stops at `end_ms`.
    pub fn time_at(&self, repeat: Repeat, elapsed_ms: f32) -> f32 {
        let length = self.length_ms();
        if length <= 0.0 || elapsed_ms <= 0.0 {
            return self.start_ms;
        }
        let inside = match repeat {
            Repeat::Once => elapsed_ms.min(length),
            Repeat::Loop => elapsed_ms % length,
            Repeat::PingPong => {
                let cycle = elapsed_ms % (2.0 * length);
                if cycle <= length { cycle } else { 2.0 * length - cycle }
            }
        };
        self.start_ms + inside
    }
}

impl Composition {
    /// Where `marker` sits in composition time (a layer marker follows its layer's bar).
    pub fn marker_time_ms(&self, marker: &Marker) -> f32 {
        let offset_ms = marker.layer.and_then(|node| self.layer(node)).map_or(0.0, |layer| layer.offset_ms);
        marker.time_ms + offset_ms
    }

    /// The marker `reference` names, or why none does.
    pub fn marker(&self, reference: &MarkerRef) -> Result<&Marker, String> {
        match reference {
            MarkerRef::Id(id) => {
                let found = self.markers.iter().find(|marker| marker.id == *id);
                found.ok_or_else(|| format!("marker {id} does not exist in `{}`", self.name))
            }
            MarkerRef::Name(name) => {
                let mut matches = self.markers.iter().filter(|marker| marker.name == *name);
                match (matches.next(), matches.next()) {
                    (Some(marker), None) => Ok(marker),
                    (None, _) => {
                        Err(format!("no marker is named `{name}` in `{}`; timeline_read lists them", self.name))
                    }
                    (Some(_), Some(_)) => Err(format!("several markers are named `{name}`; give its id")),
                }
            }
        }
    }

    /// The stretch playback stays in: the work area inside the composition, else the whole composition.
    pub fn play_span(&self) -> TimeSpan {
        let whole = TimeSpan { start_ms: 0.0, end_ms: self.duration_ms };
        let Some(area) = self.work_area else { return whole };
        let start_ms = area.start_ms.clamp(0.0, self.duration_ms);
        let end_ms = area.end_ms.clamp(0.0, self.duration_ms);
        if end_ms - start_ms < MIN_SPAN_MS {
            return whole;
        }
        TimeSpan { start_ms, end_ms }
    }

    /// The composition markers and layer markers in composition time order (the order J and K step through).
    pub fn marker_times(&self) -> Vec<f32> {
        let mut times: Vec<f32> = self.markers.iter().map(|marker| self.marker_time_ms(marker)).collect();
        times.sort_by(f32::total_cmp);
        times
    }
}

/// What a render draws (spec MO22.1, MO23.2): the whole composition, its work area, the stretch between two
/// markers or between two times.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RenderRange {
    #[default]
    Whole,
    /// The work area as it is when the render starts.
    WorkArea,
    /// From one marker to another (by id, so the range follows them), in time order.
    Markers { from: u64, to: u64 },
    /// Two composition times.
    Custom { start_ms: f32, end_ms: f32 },
}

impl RenderRange {
    pub fn is_whole(&self) -> bool {
        *self == RenderRange::Whole
    }

    /// The stretch this range renders of `composition`, inside it, or why it can't render (no work area, a
    /// deleted marker, nothing between the two).
    pub fn span(&self, composition: &Composition) -> Result<TimeSpan, String> {
        let span = match self {
            RenderRange::Whole => return Ok(TimeSpan { start_ms: 0.0, end_ms: composition.duration_ms }),
            RenderRange::WorkArea => match composition.work_area {
                Some(_) => composition.play_span(),
                None => return Err(format!("`{}` has no work area; set one with work_area_set", composition.name)),
            },
            RenderRange::Markers { from, to } => {
                let from_ms = composition.marker_time_ms(composition.marker(&MarkerRef::Id(*from))?);
                let to_ms = composition.marker_time_ms(composition.marker(&MarkerRef::Id(*to))?);
                TimeSpan { start_ms: from_ms.min(to_ms), end_ms: from_ms.max(to_ms) }
            }
            RenderRange::Custom { start_ms, end_ms } => TimeSpan { start_ms: *start_ms, end_ms: *end_ms },
        };
        let clamped = TimeSpan {
            start_ms: span.start_ms.clamp(0.0, composition.duration_ms),
            end_ms: span.end_ms.clamp(0.0, composition.duration_ms),
        };
        if clamped.length_ms() < MIN_SPAN_MS {
            return Err(format!(
                "the range {:.0}–{:.0} ms holds no time inside `{}` (0–{:.0} ms)",
                span.start_ms, span.end_ms, composition.name, composition.duration_ms
            ));
        }
        Ok(clamped)
    }

    /// How the render queue row says it ("Between markers Intro end → Loop end").
    pub fn label(&self, composition: Option<&Composition>) -> String {
        let marker_name = |id: u64| {
            let marker = composition.and_then(|composition| composition.marker(&MarkerRef::Id(id)).ok());
            match marker {
                Some(marker) if !marker.name.is_empty() => marker.name.clone(),
                Some(_) => format!("marker {id}"),
                None => format!("deleted marker {id}"),
            }
        };
        match self {
            RenderRange::Whole => "Whole composition".into(),
            RenderRange::WorkArea => "Work area".into(),
            RenderRange::Markers { from, to } => {
                format!("Between markers {} → {}", marker_name(*from), marker_name(*to))
            }
            RenderRange::Custom { start_ms, end_ms } => format!("Custom {start_ms:.0}–{end_ms:.0} ms"),
        }
    }
}

/// A render range as agents give it: `"whole"`, `"work_area"`, two markers by name or id, or two times.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum RangeInput {
    Named(RangeName),
    Markers(MarkersRange),
    Times(TimesRange),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RangeName {
    /// The whole composition (the default).
    Whole,
    /// The composition's work area.
    WorkArea,
}

/// The stretch between two markers, in time order (names or ids).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MarkersRange {
    pub from_marker: MarkerRef,
    pub to_marker: MarkerRef,
}

/// Two composition times.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TimesRange {
    pub start_ms: f32,
    pub end_ms: f32,
}

impl RangeInput {
    /// The stored range this input means in `composition`: markers become their ids, so the range follows them.
    /// Checked against the composition as it is now.
    pub fn resolve(&self, composition: &Composition) -> Result<RenderRange, String> {
        let range = match self {
            RangeInput::Named(RangeName::Whole) => RenderRange::Whole,
            RangeInput::Named(RangeName::WorkArea) => RenderRange::WorkArea,
            RangeInput::Markers(markers) => RenderRange::Markers {
                from: composition.marker(&markers.from_marker)?.id,
                to: composition.marker(&markers.to_marker)?.id,
            },
            RangeInput::Times(times) => {
                if !times.start_ms.is_finite() || !times.end_ms.is_finite() {
                    return Err("a range's start_ms and end_ms must be numbers".into());
                }
                let start_ms = times.start_ms.min(times.end_ms);
                let end_ms = times.start_ms.max(times.end_ms);
                RenderRange::Custom { start_ms, end_ms }
            }
        };
        range.span(composition)?;
        Ok(range)
    }
}

/// The composition times a render of `span` draws at `fps`, in order: one per frame from the span's start (the
/// span's end only for a composition that plays once, so a loop doesn't show its first frame twice), then the way
/// back for a ping-pong. So a 1.2 s span of a looping composition at 30 fps is exactly 36 frames.
pub fn frame_times(composition: &Composition, span: TimeSpan, fps: f32) -> Vec<f32> {
    let frame_ms = 1_000.0 / fps;
    let count = (span.length_ms() / frame_ms).round().max(1.0) as u32;
    let mut times: Vec<f32> = (0..count).map(|index| span.start_ms + index as f32 * frame_ms).collect();
    match composition.repeat {
        Repeat::Once => times.push(span.end_ms),
        Repeat::Loop => {}
        Repeat::PingPong => {
            let back: Vec<f32> = times.iter().rev().skip(1).take(times.len().saturating_sub(2)).copied().collect();
            times.push(span.end_ms);
            times.extend(back);
        }
    }
    times
}

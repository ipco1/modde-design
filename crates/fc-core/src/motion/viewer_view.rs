//! The Motion viewer's view aids (MO4.3.1 preview resolution, MO4.4 view aids, MO4.5 onion skin, MO2.5 quick view
//! options), as one value the app keeps per window and `view_set`'s `motion_viewer` changes. All of it is view state
//! (spec 0.4.6): nothing here is saved in the project or undone.
//!
//! The rules that don't need a screen live here, so the app and the tests agree: which instants the onion skin
//! shows ([`onion_ghosts`]), how faint each one is ([`ghost_opacity`]), and how much of the full resolution a
//! preview decodes at ([`PreviewResolution::scale`]).

use crate::model::Rgba;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Most frames the onion skin shows on each side of the playhead.
pub const MAX_ONION_FRAMES: u8 = 5;
/// Most frames between two onion skin copies.
pub const MAX_ONION_STEP: u32 = 30;
/// Smallest and largest grid cell (world units).
pub const MIN_GRID_SIZE: f32 = 1.0;
pub const MAX_GRID_SIZE: f32 = 1024.0;
/// While playing at `auto`, the frame is drawn at the largest resolution whose longest side fits this many
/// physical pixels.
pub const AUTO_MAX_SIDE_PX: f32 = 1280.0;
/// The title safe area's share of the frame (After Effects: 80 %) and the action safe area's (90 %).
pub const TITLE_SAFE: f32 = 0.8;
pub const ACTION_SAFE: f32 = 0.9;

/// The resolution the viewer previews at (MO4.3.1). It lowers the cost of a heavy scene: images, videos and the
/// pictures of blurred or matted layers are decoded and drawn smaller, and the viewer scales them up. Renders
/// ignore it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PreviewResolution {
    Full,
    Half,
    Third,
    Quarter,
    /// Full while paused; while playing, the first of full, half, third and quarter that fits the screen.
    #[default]
    Auto,
}

impl PreviewResolution {
    pub const ALL: [PreviewResolution; 5] = [
        PreviewResolution::Full,
        PreviewResolution::Half,
        PreviewResolution::Third,
        PreviewResolution::Quarter,
        PreviewResolution::Auto,
    ];

    /// The name the viewer's select shows.
    pub fn label(self) -> &'static str {
        match self {
            PreviewResolution::Full => "Full",
            PreviewResolution::Half => "Half",
            PreviewResolution::Third => "Third",
            PreviewResolution::Quarter => "Quarter",
            PreviewResolution::Auto => "Auto",
        }
    }

    /// How many times smaller than full a fixed resolution is.
    fn divisor(self) -> Option<f32> {
        match self {
            PreviewResolution::Full => Some(1.0),
            PreviewResolution::Half => Some(2.0),
            PreviewResolution::Third => Some(3.0),
            PreviewResolution::Quarter => Some(4.0),
            PreviewResolution::Auto => None,
        }
    }

    /// The share of full resolution to draw at (1.0 = full): a paused viewer redraws full when `full_when_paused`
    /// (and always at `auto`); `frame_side_px` is the frame's longest side on screen in physical pixels.
    pub fn scale(self, is_playing: bool, full_when_paused: bool, frame_side_px: f32) -> f32 {
        if !is_playing && (full_when_paused || self == PreviewResolution::Auto) {
            return 1.0;
        }
        if let Some(divisor) = self.divisor() {
            return 1.0 / divisor;
        }
        for divisor in [1.0, 2.0, 3.0, 4.0] {
            if frame_side_px / divisor <= AUTO_MAX_SIDE_PX {
                return 1.0 / divisor;
            }
        }
        0.25
    }
}

/// The onion skin (MO4.5): faint copies of the selected layers (every layer when none is selected) at instants
/// before and after the playhead, to judge arcs and spacing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct OnionSkin {
    pub is_on: bool,
    /// Copies before the playhead, 0 to 5.
    pub before: u8,
    /// Copies after the playhead, 0 to 5.
    pub after: u8,
    /// Frames between two copies, 1 to 30.
    pub step_frames: u32,
    /// Outline colour of the copies before and after, `#RRGGBB`.
    pub before_color: String,
    pub after_color: String,
}

impl Default for OnionSkin {
    // ponytail: invented colours (red before, blue after, the usual onion skin pair); the kit has no onion skin.
    fn default() -> Self {
        OnionSkin {
            is_on: false,
            before: 2,
            after: 2,
            step_frames: 1,
            before_color: "#FF4D4D".to_owned(),
            after_color: "#2E90FA".to_owned(),
        }
    }
}

/// Every view aid of the viewer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ViewerAids {
    pub preview_resolution: PreviewResolution,
    /// A fixed resolution (not `auto`) still redraws at full while paused. On by default.
    pub full_when_paused: bool,
    /// Title safe (80 %) and action safe (90 %) rectangles over the frame.
    pub safe_areas: bool,
    /// A grid over the frame.
    pub grid: bool,
    /// Its cell, in world units.
    pub grid_size: f32,
    /// Rulers along the viewer's top and left edges, in world units.
    pub rulers: bool,
    /// The board's ruler guides (Design makes them).
    pub guides: bool,
    /// A drag in the viewer lands the layer's centre on the grid, or on a guide.
    pub snap_to_grid: bool,
    pub snap_to_guides: bool,
    /// A checkerboard behind the frame, where its fill is see-through.
    pub transparency_grid: bool,
    /// Draw layers outside the frame (an animation that enters from outside) instead of clipping them.
    pub show_outside_frame: bool,
    /// The viewer's background colour around the frame, `#RRGGBB`; `None`: the theme's.
    pub outside_color: Option<String>,
    /// The selected layers' motion paths with their points and handles (Ctrl+Shift+H).
    pub show_paths: bool,
    pub onion: OnionSkin,
}

impl Default for ViewerAids {
    fn default() -> Self {
        ViewerAids {
            preview_resolution: PreviewResolution::default(),
            full_when_paused: true,
            safe_areas: false,
            grid: false,
            grid_size: 64.0,
            rulers: false,
            guides: true,
            snap_to_grid: false,
            snap_to_guides: false,
            transparency_grid: false,
            show_outside_frame: false,
            outside_color: None,
            show_paths: true,
            onion: OnionSkin::default(),
        }
    }
}

/// `view_set`'s `motion_viewer`: changes some of the viewer's view aids; what is left out stays. Live mode only,
/// and only while Motion is open. A refused value changes nothing.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MotionViewerSet {
    /// Preview resolution (the viewer's bottom bar, Ctrl+J full, Ctrl+Shift+J half): `full`, `half`, `third`,
    /// `quarter` or `auto`.
    #[serde(default)]
    pub preview_resolution: Option<PreviewResolution>,
    /// A fixed resolution still redraws at full while paused.
    #[serde(default)]
    pub full_when_paused: Option<bool>,
    /// Title and action safe areas (`'`).
    #[serde(default)]
    pub safe_areas: Option<bool>,
    /// The grid (Ctrl+`'`).
    #[serde(default)]
    pub grid: Option<bool>,
    /// The grid's cell in world units, 1 to 1024.
    #[serde(default)]
    pub grid_size: Option<f32>,
    /// Rulers (Ctrl+R).
    #[serde(default)]
    pub rulers: Option<bool>,
    /// The board's ruler guides (Ctrl+`;`).
    #[serde(default)]
    pub guides: Option<bool>,
    /// Drags snap to the grid (Ctrl+Shift+`'`).
    #[serde(default)]
    pub snap_to_grid: Option<bool>,
    /// Drags snap to the guides (Ctrl+Shift+`;`).
    #[serde(default)]
    pub snap_to_guides: Option<bool>,
    /// The transparency checkerboard behind the frame.
    #[serde(default)]
    pub transparency_grid: Option<bool>,
    /// Draw outside the frame.
    #[serde(default)]
    pub show_outside_frame: Option<bool>,
    /// The background colour around the frame, `#RRGGBB`; `null` goes back to the theme's.
    #[serde(default, deserialize_with = "crate::patch::clearable", skip_serializing_if = "Option::is_none")]
    pub outside_color: Option<Option<String>>,
    /// Motion paths and their handles (Ctrl+Shift+H).
    #[serde(default)]
    pub show_paths: Option<bool>,
    /// Onion skin on or off.
    #[serde(default)]
    pub onion_skin: Option<bool>,
    /// Onion skin copies before and after the playhead, 0 to 5.
    #[serde(default)]
    pub onion_before: Option<u8>,
    #[serde(default)]
    pub onion_after: Option<u8>,
    /// Frames between two onion skin copies, 1 to 30.
    #[serde(default)]
    pub onion_step_frames: Option<u32>,
    /// The copies' outline colours, `#RRGGBB`.
    #[serde(default)]
    pub onion_before_color: Option<String>,
    #[serde(default)]
    pub onion_after_color: Option<String>,
}

impl MotionViewerSet {
    /// Whether the change names nothing.
    pub fn is_empty(&self) -> bool {
        *self == MotionViewerSet::default()
    }

    /// Why the change can't be made, if it can't.
    pub fn check(&self) -> Result<(), String> {
        if let Some(size) = self.grid_size
            && !(size.is_finite() && (MIN_GRID_SIZE..=MAX_GRID_SIZE).contains(&size))
        {
            return Err(format!("grid_size is {MIN_GRID_SIZE} to {MAX_GRID_SIZE} world units"));
        }
        for (name, count) in [("onion_before", self.onion_before), ("onion_after", self.onion_after)] {
            if let Some(count) = count.filter(|count| *count > MAX_ONION_FRAMES) {
                return Err(format!("{name} is 0 to {MAX_ONION_FRAMES} copies, not {count}"));
            }
        }
        if let Some(step) = self.onion_step_frames
            && !(1..=MAX_ONION_STEP).contains(&step)
        {
            return Err(format!("onion_step_frames is 1 to {MAX_ONION_STEP} frames, not {step}"));
        }
        let colors = [
            ("outside_color", self.outside_color.as_ref().and_then(Option::as_ref)),
            ("onion_before_color", self.onion_before_color.as_ref()),
            ("onion_after_color", self.onion_after_color.as_ref()),
        ];
        for (name, color) in colors {
            if let Some(color) = color
                && parse_color(color).is_none()
            {
                return Err(format!("{name} must be a colour such as #FF4D4D, not {color:?}"));
            }
        }
        Ok(())
    }
}

impl ViewerAids {
    /// Applies `set`; nothing changes when any of it is refused.
    pub fn apply(&mut self, set: &MotionViewerSet) -> Result<(), String> {
        set.check()?;
        crate::patch::set(&mut self.preview_resolution, &set.preview_resolution);
        crate::patch::set(&mut self.full_when_paused, &set.full_when_paused);
        crate::patch::set(&mut self.safe_areas, &set.safe_areas);
        crate::patch::set(&mut self.grid, &set.grid);
        crate::patch::set(&mut self.grid_size, &set.grid_size);
        crate::patch::set(&mut self.rulers, &set.rulers);
        crate::patch::set(&mut self.guides, &set.guides);
        crate::patch::set(&mut self.snap_to_grid, &set.snap_to_grid);
        crate::patch::set(&mut self.snap_to_guides, &set.snap_to_guides);
        crate::patch::set(&mut self.transparency_grid, &set.transparency_grid);
        crate::patch::set(&mut self.show_outside_frame, &set.show_outside_frame);
        if let Some(color) = &set.outside_color {
            self.outside_color.clone_from(color);
        }
        crate::patch::set(&mut self.show_paths, &set.show_paths);
        crate::patch::set(&mut self.onion.is_on, &set.onion_skin);
        crate::patch::set(&mut self.onion.before, &set.onion_before);
        crate::patch::set(&mut self.onion.after, &set.onion_after);
        crate::patch::set(&mut self.onion.step_frames, &set.onion_step_frames);
        crate::patch::set(&mut self.onion.before_color, &set.onion_before_color);
        crate::patch::set(&mut self.onion.after_color, &set.onion_after_color);
        Ok(())
    }
}

/// `#RRGGBB` (or any colour `color::css` reads) as 8-bit channels.
pub fn parse_color(text: &str) -> Option<Rgba> {
    crate::color::css::parse(text)
}

/// One copy of the onion skin: its instant, how many steps from the playhead it is (1 is the nearest) and which
/// side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ghost {
    pub time_ms: f32,
    pub steps: u8,
    pub is_before: bool,
}

/// The instants the onion skin shows around `playhead_ms`, the farthest first (so the nearest is drawn on top).
/// Instants outside the composition (`0` to `duration_ms`) are left out.
pub fn onion_ghosts(skin: &OnionSkin, playhead_ms: f32, fps: f32, duration_ms: f32) -> Vec<Ghost> {
    if !skin.is_on || fps <= 0.0 {
        return Vec::new();
    }
    let step_ms = skin.step_frames.max(1) as f32 * 1_000.0 / fps;
    let mut ghosts = Vec::new();
    for steps in (1..=skin.before.min(MAX_ONION_FRAMES)).rev() {
        let time_ms = playhead_ms - f32::from(steps) * step_ms;
        if time_ms >= 0.0 {
            ghosts.push(Ghost { time_ms, steps, is_before: true });
        }
    }
    for steps in (1..=skin.after.min(MAX_ONION_FRAMES)).rev() {
        let time_ms = playhead_ms + f32::from(steps) * step_ms;
        if time_ms <= duration_ms {
            ghosts.push(Ghost { time_ms, steps, is_before: false });
        }
    }
    ghosts
}

/// How opaque the copy `steps` away is when `count` copies show on its side: the nearest is the most visible.
pub fn ghost_opacity(steps: u8, count: u8) -> f32 {
    const NEAREST: f32 = 0.45;
    if count == 0 || steps == 0 || steps > count {
        return 0.0;
    }
    NEAREST * f32::from(count - steps + 1) / f32::from(count)
}

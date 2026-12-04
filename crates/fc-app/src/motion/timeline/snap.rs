//! Snapping in the timeline: the time grid keys, bars and the playhead land on (MO13.4), and the targets they stick
//! to while dragged (MO13.3, MO5.6, MO10.4): the playhead, other keys, layer ends, markers and the work area's ends.
//!
//! A drag always lands on the composition's grid (`Composition::grid_snap`). On top of that it sticks to a target
//! within `SNAP_RADIUS_PX` when snapping is on: the footer's magnet switches it on for every drag, and Shift flips
//! it for the drag in hand (spec MO13.3: "Shift turns it on or off while dragging"; MO5.6 and MO10.4: with Shift the
//! thing sticks).
//!
//! The targets are collected once when a drag starts (`begin_*`), leaving out what moves with the drag, and asked
//! every frame by binary search, so a drag costs nothing per key. The model never snaps: the app computes the
//! final time and sends it (`keys_move`, `layer_timing_update`), which is what an agent sends too.
//! The grid is a composition setting (`time_grid_set`); the magnet is view state.

use super::TimelineState;
use super::rows::{self, BarPart, TimeDrag};
use crate::app::FrankApp;
use crate::icons::Icon;
use crate::motion::edit;
use crate::theme;
use crate::widgets::{self, IconButtonSize, MenuRowKind};
use eframe::egui::{self, Rect, Ui, Vec2, pos2};
use fc_core::Id;
use fc_core::motion::composition::{Composition, SAME_INSTANT_MS};
use fc_core::motion::snap::{SnapSource, SnapTargets, TimeGrid};

/// How near (points) a dragged thing must come to a target to stick to it.
// ponytail: 8 points is the lead's pick (the spec gives no number); change it with the owner's feel for it.
pub const SNAP_RADIUS_PX: f32 = 8.0;
/// The frame steps the grid menu offers (the model takes 1 to 240).
const GRID_STEPS: [u32; 4] = [1, 2, 5, 10];
const GRID_MENU_WIDTH: f32 = 220.0;
const FOOTER_GAP: f32 = 8.0;

/// The snapping the timeline remembers between frames.
#[derive(Default)]
pub struct SnapState {
    /// What the footer's magnet chose this session: `None` until it is clicked, when the preference
    /// (`Settings › Motion › Snap to targets`) says.
    pub session_choice: Option<bool>,
    /// The targets of the drag in progress.
    targets: SnapTargets,
}

impl SnapState {
    /// Whether snapping to targets is on for every drag (Shift flips it for the drag in hand): the footer's magnet
    /// when it was clicked this session, else the preference.
    pub fn is_on_by_default(&self) -> bool {
        self.session_choice.unwrap_or_else(crate::prefs::snaps_in_time)
    }
}

/// Whether a drag sticks to targets now.
pub fn is_snapping(timeline: &TimelineState, is_shift_down: bool) -> bool {
    timeline.snap.is_on_by_default() != is_shift_down
}

fn tolerance_ms(timeline: &TimelineState) -> f32 {
    SNAP_RADIUS_PX / timeline.px_per_ms.max(f32::EPSILON)
}

/// Collects the targets for dragging the selected keys: every other key, the playhead, layer ends and markers.
pub fn begin_keys(app: &mut FrankApp, composition: &Composition) {
    let selected = &app.motion_ui.timeline.selected_keys;
    let keeps = |source: SnapSource, time_ms: f32| match source {
        SnapSource::Key { node, property } => !selected.iter().any(|key| {
            key.node == node && key.property == property && (key.time_ms - time_ms).abs() < SAME_INSTANT_MS * 0.5
        }),
        _ => true,
    };
    let targets = SnapTargets::collect(composition, app.motion_ui.playhead_ms, keeps);
    app.motion_ui.timeline.snap.targets = targets;
}

/// Collects the targets for dragging the bars of `nodes`: what is not theirs or moving with them.
pub fn begin_bars(app: &mut FrankApp, composition: &Composition, nodes: &[Id]) {
    let keeps = |source: SnapSource, _| match source {
        SnapSource::Key { node, .. } | SnapSource::LayerIn(node) | SnapSource::LayerOut(node) => !nodes.contains(&node),
        SnapSource::LayerMarker(node) => !nodes.contains(&node),
        SnapSource::Playhead
        | SnapSource::Edge
        | SnapSource::Marker
        | SnapSource::WorkAreaStart
        | SnapSource::WorkAreaEnd => true,
    };
    let targets = SnapTargets::collect(composition, app.motion_ui.playhead_ms, keeps);
    app.motion_ui.timeline.snap.targets = targets;
}

/// Collects the targets for scrubbing the playhead: everything but the playhead itself.
pub fn begin_scrub(app: &mut FrankApp, composition: &Composition) {
    let targets = SnapTargets::collect(composition, 0.0, |source, _| source != SnapSource::Playhead);
    app.motion_ui.timeline.snap.targets = targets;
}

/// The playhead time for a scrub at `time_ms`: on a target when snapping, else on the grid.
pub fn scrub_time(app: &FrankApp, composition: &Composition, time_ms: f32, is_shift_down: bool) -> f32 {
    let timeline = &app.motion_ui.timeline;
    if is_snapping(timeline, is_shift_down)
        && let Some(target_ms) = timeline.snap.targets.nearest(time_ms, tolerance_ms(timeline))
    {
        return target_ms;
    }
    composition.grid_snap(time_ms)
}

/// How far `drag` has moved what it holds, after the grid and the targets. A key drag's and a bar drag's result is
/// the shift to send; a stretch's is the shift of the end it moves; a scale's is the shift of the key held, which
/// `edit::scale_factor` puts on the grid itself.
pub fn drag_delta(app: &FrankApp, composition: &Composition, drag: &TimeDrag, is_shift_down: bool) -> f32 {
    let timeline = &app.motion_ui.timeline;
    let is_snapping = is_snapping(timeline, is_shift_down);
    let tolerance = tolerance_ms(timeline);
    let targets = &timeline.snap.targets;
    let duration_ms = composition.duration_ms;
    let on_targets = |moving: &mut dyn Iterator<Item = f32>, delta_ms: f32| {
        if is_snapping { targets.snap_move(moving, delta_ms, tolerance) } else { None }
    };
    match drag {
        TimeDrag::Keys { delta_ms } => {
            let mut moving = timeline.selected_keys.iter().map(|key| key.time_ms);
            on_targets(&mut moving, *delta_ms).unwrap_or_else(|| composition.grid_snap_delta(*delta_ms))
        }
        TimeDrag::ScaleKeys { grab_ms, delta_ms, .. } => {
            on_targets(&mut std::iter::once(*grab_ms), *delta_ms).unwrap_or(*delta_ms)
        }
        TimeDrag::Bar { nodes, part, delta_ms } => {
            let mut moving = nodes.iter().flat_map(|node| bar_points(composition, *node, *part, duration_ms));
            on_targets(&mut moving, *delta_ms).unwrap_or_else(|| composition.grid_snap_delta(*delta_ms))
        }
        TimeDrag::StretchBar { node, part, delta_ms } => {
            let mut moving = bar_points(composition, *node, *part, duration_ms);
            on_targets(&mut moving, *delta_ms).unwrap_or_else(|| composition.grid_snap_delta(*delta_ms))
        }
        TimeDrag::Scrub | TimeDrag::Marquee { .. } | TimeDrag::PickWhip { .. } | TimeDrag::Row { .. } => 0.0,
    }
}

/// The points of a bar a drag of `part` moves: both ends to move it, one to trim or stretch it.
fn bar_points(composition: &Composition, node: Id, part: BarPart, duration_ms: f32) -> impl Iterator<Item = f32> {
    let (start_ms, end_ms) = rows::bar_span(composition.layer(node), duration_ms);
    let points = match part {
        BarPart::Move => [Some(start_ms), Some(end_ms)],
        BarPart::In => [Some(start_ms), None],
        BarPart::Out => [None, Some(end_ms)],
        // Slipping moves no end of the bar.
        BarPart::Slip => [None, None],
    };
    points.into_iter().flatten()
}

/// The footer's snap controls: the magnet and the grid menu (MO13.3, MO13.4). Returns the x where they end.
// ponytail: the pen kit has no snap or grid control in the timeline footer; a magnet icon button and a menu button
// (the kit's components) stand in until the owner draws one.
pub fn footer_controls(app: &mut FrankApp, ui: &mut Ui, left: f32, rect: Rect) -> f32 {
    let side = theme::ICON_BUTTON_SIZE;
    let button_rect = Rect::from_center_size(pos2(left + side * 0.5, rect.center().y), Vec2::splat(side));
    let mut magnet_ui = ui.new_child(egui::UiBuilder::new().max_rect(button_rect));
    let is_on = app.motion_ui.timeline.snap.is_on_by_default();
    let tooltip = "Snap to the playhead, keys, layer ends and markers. Shift flips it while dragging";
    if widgets::icon_button(&mut magnet_ui, Icon::Magnet, IconButtonSize::Small, is_on, tooltip).clicked() {
        app.motion_ui.timeline.snap.session_choice = Some(!is_on);
    }
    let grid_rect =
        Rect::from_min_size(pos2(button_rect.right() + FOOTER_GAP, rect.top()), egui::vec2(96.0, rect.height()));
    let mut grid_ui = ui.new_child(egui::UiBuilder::new().max_rect(grid_rect));
    let grid = super::super::composition(app).map(|composition| composition.time_grid).unwrap_or_default();
    let button = widgets::menu_button(&mut grid_ui, Some(Icon::GridFour), &grid_label(grid))
        .on_hover_text("Time grid: where keys and bars land when dragged");
    egui::Popup::menu(&button).frame(widgets::menu_frame()).width(GRID_MENU_WIDTH).show(|ui| {
        ui.set_min_width(GRID_MENU_WIDTH);
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        grid_rows(app, ui, grid);
    });
    grid_rect.right() + FOOTER_GAP
}

/// "1 f", "5 f" or "Off": the grid button's label.
fn grid_label(grid: TimeGrid) -> String {
    match grid {
        TimeGrid::Frames(step) => format!("{step} f"),
        TimeGrid::Off => "Off".to_owned(),
    }
}

fn grid_rows(app: &mut FrankApp, ui: &mut Ui, grid: TimeGrid) {
    widgets::menu_header(ui, "Time grid");
    for step in GRID_STEPS {
        let label = if step == 1 { "Every frame".to_owned() } else { format!("Every {step} frames") };
        let kind = if grid == TimeGrid::Frames(step) { MenuRowKind::Checked } else { MenuRowKind::Default };
        if widgets::menu_row(ui, kind, None, &label, "").clicked() {
            edit::set_time_grid(app, TimeGrid::Frames(step));
            ui.close();
        }
    }
    let kind = if grid == TimeGrid::Off { MenuRowKind::Checked } else { MenuRowKind::Default };
    if widgets::menu_row(ui, kind, None, "Off (keys between frames)", "").clicked() {
        edit::set_time_grid(app, TimeGrid::Off);
        ui.close();
    }
}

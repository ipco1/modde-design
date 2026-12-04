//! The output controls Motion shows twice: in the Output section of the properties panel (the composition's
//! defaults, MO22) and on each render queue row (the item's own, MO23.2). Each function draws one control and
//! returns what the user picked; the caller turns it into a `composition_update` or a `render_queue_update`.
//!
//! Resolution is a factor (0.5× to 4×) or a fixed size that fits or crops the frame (MO22.3); the frame rate is a
//! preset or any value from 1 to 240 (MO22.2); the range is the whole composition, the work area, between two
//! markers or two times (MO22.1).

use crate::theme;
use crate::widgets::{self, MenuRowKind, SelectOption};
use eframe::egui::{self, Ui};
use fc_core::motion::composition::{MAX_FPS, MIN_FPS};
use fc_core::motion::composition::Composition;
use fc_core::motion::markers::{Marker, RangeInput, RangeName, RenderRange, TimesRange};
use fc_core::motion::output::{self, FitMode, FixedSize, MAX_FIXED_SIDE};

/// The frame rates the field offers before "Custom" (MO22.2).
pub const FPS_PRESETS: [f32; 6] = [24.0, 25.0, 30.0, 50.0, 60.0, 120.0];
/// The resolution factors the field offers (MO22.3).
pub const SCALES: [(f32, &str); 5] = [(0.5, "0.5×"), (1.0, "1×"), (2.0, "2×"), (3.0, "3×"), (4.0, "4×")];
const SIZE_FIELD_WIDTH: f32 = 56.0;

/// What the resolution control picked.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SizeChoice {
    Scale(f32),
    Fixed(FixedSize),
}

#[derive(Clone, Copy, PartialEq)]
enum SizePick {
    Factor(f32),
    Fixed,
}

/// The resolution field: a factor, or "Fixed size" with its width, height and Fit or Crop beside it. `frame` is the
/// frame's size, which a fixed size starts from (the size the current factor gives). The properties panel has no
/// room beside the select, so it calls [`resolution_select`] and [`fixed_size_row`] on two lines.
pub fn resolution(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    width: f32,
    scale: f32,
    fixed: Option<FixedSize>,
    frame: fc_core::V2,
) -> Option<SizeChoice> {
    let id = ui.make_persistent_id(id_salt);
    let mut choice = resolution_select(ui, id, width, scale, fixed, frame);
    if let Some(current) = fixed
        && let Some(edited) = fixed_size_row(ui, id, current)
    {
        choice = Some(SizeChoice::Fixed(edited));
    }
    choice
}

/// Just the select of [`resolution`]: the factors and "Fixed size".
pub fn resolution_select(
    ui: &mut Ui,
    id: egui::Id,
    width: f32,
    scale: f32,
    fixed: Option<FixedSize>,
    frame: fc_core::V2,
) -> Option<SizeChoice> {
    let mut pick = match fixed {
        Some(_) => SizePick::Fixed,
        None => SizePick::Factor(scale),
    };
    let custom_label = format!("{scale}×");
    let mut options: Vec<SelectOption<'_, SizePick>> =
        SCALES.iter().map(|(value, label)| SelectOption { value: SizePick::Factor(*value), label }).collect();
    if fixed.is_none() && !SCALES.iter().any(|(value, _)| *value == scale) {
        options.push(SelectOption { value: SizePick::Factor(scale), label: &custom_label });
    }
    options.push(SelectOption { value: SizePick::Fixed, label: "Fixed size" });
    if !widgets::select(ui, id.with("select"), &mut pick, &options, width).changed() {
        return None;
    }
    match pick {
        SizePick::Factor(factor) => Some(SizeChoice::Scale(factor)),
        SizePick::Fixed => Some(SizeChoice::Fixed(starting_size(frame, scale))),
    }
}

/// The fixed size a switch to "Fixed size" starts from: what the current factor renders, so nothing jumps.
fn starting_size(frame: fc_core::V2, scale: f32) -> FixedSize {
    let side = |length: f32| ((length * scale).round().max(1.0) as u32).min(MAX_FIXED_SIDE);
    FixedSize { width: side(frame.x), height: side(frame.y), mode: FitMode::Fit }
}

/// Width × height and Fit or Crop of a fixed size, on one line (212 points wide); `id` is the resolution field's.
pub fn fixed_size_row(ui: &mut Ui, id: egui::Id, current: FixedSize) -> Option<FixedSize> {
    let mut edited = current;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (label, side) in [("W", &mut edited.width), ("H", &mut edited.height)] {
            ui.label(egui::RichText::new(label).font(theme::regular(theme::UI_XS)).color(theme::text_secondary()));
            let drag = egui::DragValue::new(side).range(1..=MAX_FIXED_SIDE).speed(1.0);
            widgets::drag_value(ui, drag, SIZE_FIELD_WIDTH);
        }
        let modes = [FitMode::Fit, FitMode::Crop];
        let options: Vec<SelectOption<'_, FitMode>> =
            modes.iter().map(|mode| SelectOption { value: *mode, label: mode.label() }).collect();
        widgets::select(ui, id.with("mode"), &mut edited.mode, &options, 64.0);
    });
    (edited != current).then_some(edited)
}

/// What the frame rate control picked.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FpsChoice {
    /// The composition's own (a queue item only).
    Inherit,
    Value(f32),
}

#[derive(Clone, Copy, PartialEq)]
enum FpsPick {
    Inherit,
    Preset(f32),
    Custom,
}

/// The frame rate field: the presets, and "Custom" with any value from 1 to 240 under it. A queue item passes
/// `inherited` (the composition's fps) to offer "Composition (30)"; `current` is then its own, if it has one.
pub fn fps(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    width: f32,
    current: Option<f32>,
    inherited: Option<f32>,
) -> Option<FpsChoice> {
    let id = ui.make_persistent_id(id_salt);
    let is_preset = |value: f32| FPS_PRESETS.contains(&value);
    let forced = ui.data(|data| data.get_temp::<bool>(id.with("custom"))).unwrap_or(false);
    let mut pick = match current {
        None => FpsPick::Inherit,
        Some(value) if is_preset(value) && !forced => FpsPick::Preset(value),
        Some(_) => FpsPick::Custom,
    };
    let inherit_label = inherited.map(|value| format!("Composition ({value})"));
    let labels: Vec<String> = FPS_PRESETS.iter().map(|value| format!("{value}")).collect();
    let mut options: Vec<SelectOption<'_, FpsPick>> = Vec::new();
    if let Some(label) = &inherit_label {
        options.push(SelectOption { value: FpsPick::Inherit, label });
    }
    for (value, label) in FPS_PRESETS.iter().zip(&labels) {
        options.push(SelectOption { value: FpsPick::Preset(*value), label });
    }
    options.push(SelectOption { value: FpsPick::Custom, label: "Custom" });
    let mut choice = None;
    if widgets::select(ui, id.with("select"), &mut pick, &options, width).changed() {
        ui.data_mut(|data| data.insert_temp(id.with("custom"), pick == FpsPick::Custom));
        choice = match pick {
            FpsPick::Inherit => Some(FpsChoice::Inherit),
            FpsPick::Preset(value) => Some(FpsChoice::Value(value)),
            // Starts from what it showed, so picking Custom changes nothing until the value is edited.
            FpsPick::Custom => Some(FpsChoice::Value(current.or(inherited).unwrap_or(30.0))),
        };
    }
    if pick == FpsPick::Custom
        && let Some(mut value) = current
    {
        let drag = egui::DragValue::new(&mut value).range(MIN_FPS..=MAX_FPS).speed(0.5).max_decimals(2).suffix(" fps");
        if widgets::drag_value(ui, drag, width).changed() {
            choice = Some(FpsChoice::Value(value));
        }
    }
    choice
}

/// The range menu (pen `Menu/Render range`): whole composition, work area, the markers to render between (the
/// pen's From / To submenu, shown inline) and a custom start and end.
// ponytail: From and To are two lists in the same menu instead of the pen's submenu; make it a submenu when the
// shared menu widget gets one. The custom start and end are two number fields at the bottom: the pen has none.
pub fn range_menu(ui: &mut Ui, composition: &Composition, current: RenderRange) -> Option<RangeInput> {
    let mut picked = None;
    widgets::menu_header(ui, "Render range");
    let whole_hint = format!("0–{:.1} s", composition.duration_ms / 1_000.0);
    let kind = |is_current: bool| if is_current { MenuRowKind::Checked } else { MenuRowKind::Default };
    if widgets::menu_row(ui, kind(current == RenderRange::Whole), None, "Whole composition", &whole_hint).clicked() {
        picked = Some(RangeInput::Named(RangeName::Whole));
        ui.close();
    }
    let area = composition.work_area.map(|_| composition.play_span());
    let seconds = |time_ms: f32| time_ms / 1_000.0;
    let area_hint = match area {
        Some(span) => format!("{:.1}–{:.1} s", seconds(span.start_ms), seconds(span.end_ms)),
        None => "None set".to_owned(),
    };
    let area_row = ui.add_enabled_ui(area.is_some(), |ui| {
        widgets::menu_row(ui, kind(current == RenderRange::WorkArea), None, "Work area", &area_hint)
    });
    if area_row.inner.clicked() {
        picked = Some(RangeInput::Named(RangeName::WorkArea));
        ui.close();
    }
    if let Some(times) = custom_times(ui, composition, current) {
        picked = Some(RangeInput::Times(times));
    }
    let mut ruler_markers: Vec<&Marker> = composition.markers.iter().collect();
    ruler_markers.sort_by(|a, b| composition.marker_time_ms(a).total_cmp(&composition.marker_time_ms(b)));
    if ruler_markers.len() < 2 {
        ui.add_enabled_ui(false, |ui| widgets::menu_row(ui, MenuRowKind::Default, None, "Between markers", "Needs two"));
        return picked;
    }
    let (from, to) = match current {
        RenderRange::Markers { from, to } => (Some(from), Some(to)),
        RenderRange::Whole | RenderRange::WorkArea | RenderRange::Custom { .. } => (None, None),
    };
    for (title, is_from) in [("Between markers · from", true), ("Between markers · to", false)] {
        widgets::menu_separator(ui);
        widgets::menu_header(ui, title);
        for marker in &ruler_markers {
            let is_current = if is_from { from == Some(marker.id) } else { to == Some(marker.id) };
            let name = if marker.name.is_empty() { format!("Marker {}", marker.id) } else { marker.name.clone() };
            let hint = format!("{:.2} s", composition.marker_time_ms(marker) / 1_000.0);
            if widgets::menu_row(ui, kind(is_current), None, &name, &hint).clicked() {
                // The other end stays; without one, a first pick takes the marker next to this one.
                let neighbour = neighbour_of(&ruler_markers, marker.id);
                let range = if is_from {
                    super::edit::markers::between(marker.id, to.unwrap_or(neighbour))
                } else {
                    super::edit::markers::between(from.unwrap_or(neighbour), marker.id)
                };
                picked = Some(range);
                ui.close();
            }
        }
    }
    picked
}

/// The custom start and end fields (milliseconds); returns the times once either is edited.
fn custom_times(ui: &mut Ui, composition: &Composition, current: RenderRange) -> Option<TimesRange> {
    widgets::menu_separator(ui);
    widgets::menu_header(ui, "Custom range (ms)");
    let (mut start_ms, mut end_ms) = match current {
        RenderRange::Custom { start_ms, end_ms } => (start_ms, end_ms),
        RenderRange::Whole | RenderRange::WorkArea | RenderRange::Markers { .. } => {
            current.span(composition).map_or((0.0, composition.duration_ms), |span| (span.start_ms, span.end_ms))
        }
    };
    let before = (start_ms, end_ms);
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        ui.spacing_mut().item_spacing.x = 8.0;
        for (label, value) in [("Start", &mut start_ms), ("End", &mut end_ms)] {
            ui.label(egui::RichText::new(label).font(theme::regular(theme::UI_XS)).color(theme::text_secondary()));
            let drag = egui::DragValue::new(value).range(0.0..=composition.duration_ms).speed(10.0).max_decimals(0);
            widgets::drag_value(ui, drag, 72.0);
        }
    });
    ((start_ms, end_ms) != before).then_some(TimesRange { start_ms, end_ms })
}

/// The marker after `id` in time, else the one before it, so a first pick is already a range (the range sorts its
/// two ends by time).
fn neighbour_of(markers: &[&Marker], id: u64) -> u64 {
    let Some(index) = markers.iter().position(|marker| marker.id == id) else { return id };
    let after = markers.get(index + 1);
    let before = index.checked_sub(1).and_then(|previous| markers.get(previous));
    after.or(before).map_or(id, |marker| marker.id)
}

/// The range in words and seconds ("Work area · 0.6 to 1.8 s, 36 frames"), or why it can't render.
pub fn range_summary(composition: &Composition, range: RenderRange, fps: f32) -> Result<String, String> {
    let span = range.span(composition)?;
    let frames = output::frame_count(composition, span, fps);
    Ok(format!(
        "{} ({:.1} to {:.1} s, {frames} frames)",
        range.label(Some(composition)),
        span.start_ms / 1_000.0,
        span.end_ms / 1_000.0
    ))
}

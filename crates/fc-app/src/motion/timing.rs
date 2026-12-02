//! Project timing in the Motion screen (spec MO11.6, MO16.3; core `fc_core::motion::timing`; pen frame `EOAAw`,
//! "Timing and easing variables"): keys whose segment follows a saved easing (an easing variable) or lasts a
//! duration variable. The key menu (timeline right-click, the toolbar's easing button) gets *Saved easings*, *Save
//! as easing…*, a *Length* group and the Detach rows; the properties panel gets a *Keyframe* section for the
//! selected keys. Every change is one `motion_apply` (`keys_interpolation_set`, `keys_length_set`) or a
//! `variables_set` followed by one, the operations agents use.
//!
//! The project's variables come from `design::variables::palette`, cached per board revision.

use super::edit::{self, KeyRef};
use crate::app::FrankApp;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, MenuRowKind, SelectOption};
use eframe::egui::{self, Ui};
use fc_core::motion::MotionOp;
use fc_core::motion::apply::{KeysInterpolationSet, KeysLengthSet};
use fc_core::motion::composition::Key;
use fc_core::motion::easing::Easing;
use fc_core::motion::timing::{self as core_timing, EasingValue};
use fc_core::variables::{
    Palette, VariableKind, VariableSpec, VariableValue, VariablesCommand, VariablesSet, number_of,
};
use fc_core::Command;

/// Width of the Keyframe section's fields, as the properties panel's other fields.
const FIELD_WIDTH: f32 = 120.0;
/// The select option that follows no variable.
const NOT_BOUND: &str = "—";

/// The names of the project's variables of `kind` (duration or easing), in name order.
pub fn timing_variables(palette: &Palette, kind: VariableKind) -> Vec<String> {
    let mut names: Vec<String> = palette
        .variables
        .values()
        .filter(|variable| variable.kind == kind)
        .map(|variable| variable.name.clone())
        .collect();
    names.sort();
    names
}

/// A duration variable's value in the board's mode, as the menu shows it ("150 ms").
pub fn duration_label(palette: &Palette, name: &str) -> String {
    let modes: Vec<&str> = palette.board_mode.iter().map(String::as_str).collect();
    let value = palette.value(name, &modes).and_then(number_of);
    value.map(|duration_ms| format!("{duration_ms:.0} ms")).unwrap_or_default()
}

/// Each of `keys` with the key after it on its track, in the active composition (a key without a next one has no
/// segment and is left out).
fn segments<'a>(app: &'a FrankApp, keys: &[KeyRef]) -> Vec<(&'a Key, &'a Key)> {
    let Some(composition) = super::composition(app) else { return Vec::new() };
    keys.iter()
        .filter_map(|key| {
            let layer = composition.layer(key.node)?;
            let track = layer.track(key.property)?;
            let index = track.key_at(key.time_ms - layer.offset_ms)?;
            Some((track.keys.get(index)?, track.keys.get(index + 1)?))
        })
        .collect()
}

/// The variable every segment from `keys` follows, if they all follow the same one (`of` picks the field).
fn shared_binding(app: &FrankApp, keys: &[KeyRef], of: fn(&Key) -> &Option<String>) -> Option<String> {
    let segments = segments(app, keys);
    let first = of(segments.first()?.0).clone()?;
    let is_shared = segments.iter().all(|(key, _)| of(key).as_deref() == Some(first.as_str()));
    if is_shared { Some(first) } else { None }
}

/// The easing variable every one of `keys` follows, if they all follow the same one.
pub fn bound_easing(app: &FrankApp, keys: &[KeyRef]) -> Option<String> {
    shared_binding(app, keys, |key| &key.easing_variable)
}

/// The duration variable every one of `keys` follows as its length, if they all follow the same one.
pub fn bound_length(app: &FrankApp, keys: &[KeyRef]) -> Option<String> {
    shared_binding(app, keys, |key| &key.length_variable)
}

/// How long the first key's segment lasts now, in milliseconds.
pub fn segment_length_ms(app: &FrankApp, keys: &[KeyRef]) -> Option<f32> {
    let (key, next) = segments(app, keys).into_iter().next()?;
    Some(next.time_ms - key.time_ms)
}

/// Binds the segments from `keys` to easing variable `name` (Saved easings, the Keyframe section).
pub fn bind_easing(app: &mut FrankApp, keys: &[KeyRef], name: &str) {
    let Some(composition) = app.motion_ui.active else { return };
    let ops = keys
        .iter()
        .map(|key| {
            let easing = Some(EasingValue::Variable(format!("${name}")));
            let set = KeysInterpolationSet { pick: edit::key_pick(composition, key), easing, ..Default::default() };
            MotionOp::KeysInterpolationSet(set)
        })
        .collect();
    edit::run(app, ops);
}

/// "Detach (keep the curve)": each segment gets its current curve as a plain easing, so it no longer follows a
/// variable.
pub fn detach_easing(app: &mut FrankApp, keys: &[KeyRef]) {
    let Some(composition) = app.motion_ui.active else { return };
    let curves: Vec<(KeyRef, Easing)> = keys
        .iter()
        .filter_map(|key| {
            let (stored, next) = segments(app, std::slice::from_ref(key)).into_iter().next()?;
            Some((*key, Easing::of_sides(stored.ease_out, next.ease_in)))
        })
        .collect();
    let ops = curves
        .iter()
        .map(|(key, easing)| {
            let easing = Some(EasingValue::Easing(*easing));
            let set = KeysInterpolationSet { pick: edit::key_pick(composition, key), easing, ..Default::default() };
            MotionOp::KeysInterpolationSet(set)
        })
        .collect();
    edit::run(app, ops);
}

/// Binds the segments from `keys` to duration variable `name`, or detaches them with `None` (the keys stay where
/// they are).
pub fn bind_length(app: &mut FrankApp, keys: &[KeyRef], name: Option<&str>) {
    let Some(composition) = app.motion_ui.active else { return };
    let length_ms = name.map(|name| format!("${name}"));
    let ops = keys
        .iter()
        .map(|key| {
            let set = KeysLengthSet { pick: edit::key_pick(composition, key), length_ms: length_ms.clone() };
            MotionOp::KeysLengthSet(set)
        })
        .collect();
    edit::run(app, ops);
}

/// The first name of the `base`, `base-2`… series that no variable has.
fn free_name(palette: &Palette, base: &str) -> String {
    if !palette.variables.contains_key(base) {
        return base.to_owned();
    }
    (2..)
        .map(|number| format!("{base}-{number}"))
        .find(|name| !palette.variables.contains_key(name))
        .expect("an unbounded series")
}

/// Makes a variable of `kind` holding `value` with the first free name of `base`'s series; its name if it was made.
fn create_variable(app: &mut FrankApp, base: &str, kind: VariableKind, value: VariableValue) -> Option<String> {
    let palette = crate::design::variables::palette(app);
    // ponytail: the new variable is named after its kind ("easing", "duration-2"…); renaming it is the variables
    // window's.
    let name = free_name(&palette, base);
    let spec = VariableSpec { name: name.clone(), value: Some(value), kind: Some(kind), ..Default::default() };
    let set = VariablesSet { board: app.current, variables: vec![spec], ..Default::default() };
    app.dispatch(Command::Variables(VariablesCommand::Set(set))).ok()?;
    Some(name)
}

/// "Save as easing…": the first key's segment becomes a new easing variable and the keys follow it (a
/// `variables_set`, then a `keys_interpolation_set`: two undo steps).
pub fn save_easing(app: &mut FrankApp, keys: &[KeyRef]) {
    let Some((key, next)) = segments(app, keys).into_iter().next() else {
        app.status = "Pick a key that has a key after it: its segment is the easing to save".into();
        return;
    };
    let text = core_timing::easing_text(Easing::of_sides(key.ease_out, next.ease_in));
    if let Some(name) = create_variable(app, "easing", VariableKind::Easing, VariableValue::Text(text)) {
        bind_easing(app, keys, &name);
    }
}

/// "New duration variable…": a duration variable as long as the first key's segment now, and the keys' length
/// follows it (two undo steps, as Save as easing).
pub fn new_duration_variable(app: &mut FrankApp, keys: &[KeyRef]) {
    let Some(length_ms) = segment_length_ms(app, keys) else {
        app.status = "Pick a key that has a key after it: its segment's length becomes the variable".into();
        return;
    };
    let value = VariableValue::Number(length_ms.round());
    if let Some(name) = create_variable(app, "duration", VariableKind::Duration, value) {
        bind_length(app, keys, Some(&name));
    }
}

/// The key menu's *Saved easings* (pen `Submenu/Easing/Saved`): a row per easing variable (checked when the keys
/// follow it) and *Detach (keep the curve)*. Returns whether a row was picked.
pub fn saved_easing_rows(app: &mut FrankApp, ui: &mut Ui, keys: &[KeyRef]) -> bool {
    let palette = crate::design::variables::palette(app);
    let names = timing_variables(&palette, VariableKind::Easing);
    let bound = bound_easing(app, keys);
    if names.is_empty() && bound.is_none() {
        return false;
    }
    widgets::menu_separator(ui);
    widgets::menu_header(ui, "Saved easings");
    for name in names {
        let kind = if bound.as_deref() == Some(name.as_str()) { MenuRowKind::Checked } else { MenuRowKind::Default };
        if widgets::menu_row(ui, kind, Some(Icon::BezierCurve), &name, "").clicked() {
            bind_easing(app, keys, &name);
            return true;
        }
    }
    let wants_detach = bound.is_some()
        && widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::LinkBreak), "Detach (keep the curve)", "").clicked();
    if wants_detach {
        detach_easing(app, keys);
    }
    wants_detach
}

/// The key menu's *Length* group (pen `Submenu/Length`): the segment's length now, a row per duration variable
/// with its value (checked when the keys follow it), *New duration variable…* and *Detach (keep N ms)*. Returns
/// whether a row was picked.
pub fn length_rows(app: &mut FrankApp, ui: &mut Ui, keys: &[KeyRef]) -> bool {
    let Some(length_ms) = segment_length_ms(app, keys) else { return false };
    let palette = crate::design::variables::palette(app);
    let bound = bound_length(app, keys);
    widgets::menu_separator(ui);
    widgets::menu_header(ui, &format!("Segment length · {length_ms:.0} ms"));
    for name in timing_variables(&palette, VariableKind::Duration) {
        let kind = if bound.as_deref() == Some(name.as_str()) { MenuRowKind::Checked } else { MenuRowKind::Default };
        let value = duration_label(&palette, &name);
        if widgets::menu_row(ui, kind, Some(Icon::Timer), &name, &value).clicked() {
            bind_length(app, keys, Some(&name));
            return true;
        }
    }
    if widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::Plus), "New duration variable…", "").clicked() {
        new_duration_variable(app, keys);
        return true;
    }
    let detach_label = format!("Detach (keep {length_ms:.0} ms)");
    let wants_detach = bound.is_some()
        && widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::LinkBreak), &detach_label, "").clicked();
    if wants_detach {
        bind_length(app, keys, None);
    }
    wants_detach
}

/// The properties panel's *Keyframe* section for the selected keys (pen `Props/Keyframe`): Length and Easing, each
/// a project variable the segments follow or "—". Nothing when no selected key has a key after it.
pub fn keyframe_section(app: &mut FrankApp, ui: &mut Ui) {
    let keys = app.motion_ui.timeline.selected_keys.clone();
    let Some(length_ms) = segment_length_ms(app, &keys) else { return };
    let palette = crate::design::variables::palette(app);
    let durations = timing_variables(&palette, VariableKind::Duration);
    let easings = timing_variables(&palette, VariableKind::Easing);
    let title = match keys.as_slice() {
        [key] => format!("Keyframe · {}", key.property.name()),
        _ => format!("{} keyframes", keys.len()),
    };
    widgets::separator(ui);
    widgets::section_header(ui, &title, None);
    let bound_length = bound_length(app, &keys);
    let picked_length = binding_row(ui, "Length", ("keyframe-length", 0), &durations, bound_length.as_deref());
    let bound_easing = bound_easing(app, &keys);
    let picked_easing = binding_row(ui, "Easing", ("keyframe-easing", 0), &easings, bound_easing.as_deref());
    let text = match &bound_length {
        Some(name) => format!("Length is the time to the next key; changing {name} moves the next keys of this layer."),
        None => format!("The segment lasts {length_ms:.0} ms; pick a duration variable to make it follow one."),
    };
    ui.label(egui::RichText::new(text).font(theme::regular(theme::UI_XS)).color(theme::text_secondary()));
    match picked_length {
        Some(Some(index)) => bind_length(app, &keys, Some(&durations[index])),
        Some(None) => bind_length(app, &keys, None),
        None => {}
    }
    match picked_easing {
        Some(Some(index)) => bind_easing(app, &keys, &easings[index]),
        Some(None) => detach_easing(app, &keys),
        None => {}
    }
}

/// One binding row: a select of `names` plus "—". Returns the pick when it changed (`Some(None)` is "—").
fn binding_row(
    ui: &mut Ui,
    label: &str,
    id_salt: (&str, usize),
    names: &[String],
    bound: Option<&str>,
) -> Option<Option<usize>> {
    let current = bound.and_then(|bound| names.iter().position(|name| name == bound));
    let mut picked = current;
    let mut options = vec![SelectOption { value: None, label: NOT_BOUND }];
    options.extend(names.iter().enumerate().map(|(index, name)| SelectOption { value: Some(index), label: name }));
    widgets::property_row(ui, label, |ui| {
        widgets::select(ui, id_salt, &mut picked, &options, FIELD_WIDTH);
    });
    if picked == current { None } else { Some(picked) }
}

//! Motion's keys: After Effects' set by default (spec Appendix A, MO27.1). While Motion is on, `shortcuts::handle`
//! runs these instead of Draft's and Design's (only save, undo, redo and the top bar's stay), so the letters that
//! are tools in Design (P, R, T) reveal properties here, as in After Effects (MO27.1.3). Every binding can be
//! switched off in Preferences like the others; the full shortcut editor is MO27.1.2.
//!
//! None of these keys fires while a text field has the keyboard.

use super::edit::markers::AreaEnd;
use super::edit::{self, EasingChoice, KeyRef, LayerEnd};
use super::viewer::CreateTool;
use super::{MotionTool, bars, composition, timeline};
use crate::app::FrankApp;
use crate::shortcuts::{Binding, Keys, Scope};
use eframe::egui::{Key, KeyboardShortcut, Modifiers};
use fc_core::motion::composition::Property;

const NONE: Modifiers = Modifiers::NONE;
const SHIFT: Modifiers = Modifiers::SHIFT;
const ALT: Modifiers = Modifiers::ALT;
const COMMAND: Modifiers = Modifiers::COMMAND;
const ALT_SHIFT: Modifiers = Modifiers::ALT.plus(Modifiers::SHIFT);
const COMMAND_SHIFT: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);
const COMMAND_ALT: Modifiers = Modifiers::COMMAND.plus(Modifiers::ALT);

/// Frames a Shift step moves (After Effects' ten).
const BIG_STEP: f32 = 10.0;
/// `;` zooms the time in until one frame is this wide (points).
const FRAME_ZOOM_PX: f32 = 24.0;
/// `.` and `,` zoom the viewer by this.
const VIEWER_ZOOM_STEP: f32 = 1.25;

const fn key(modifiers: Modifiers, key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(modifiers, key)
}

macro_rules! bind {
    ($run:expr, $($shortcut:expr),+ $(,)?) => {
        Binding { keys: Keys::Consume(&[$($shortcut),+]), scope: Scope::App, run: $run }
    };
}

pub const BINDINGS: &[Binding] = &[
    // Playback and time (App).
    bind!(super::toggle_playback, key(NONE, Key::Space)),
    bind!(|app| super::step_frames(app, 1.0), key(NONE, Key::PageDown), key(COMMAND, Key::ArrowRight)),
    bind!(|app| super::step_frames(app, -1.0), key(NONE, Key::PageUp), key(COMMAND, Key::ArrowLeft)),
    bind!(|app| super::step_frames(app, BIG_STEP), key(SHIFT, Key::PageDown), key(COMMAND_SHIFT, Key::ArrowRight)),
    bind!(|app| super::step_frames(app, -BIG_STEP), key(SHIFT, Key::PageUp), key(COMMAND_SHIFT, Key::ArrowLeft)),
    bind!(|app| super::seek(app, 0.0), key(NONE, Key::Home), key(COMMAND_ALT, Key::ArrowLeft)),
    bind!(go_to_end, key(NONE, Key::End), key(COMMAND_ALT, Key::ArrowRight)),
    bind!(|app| go_to_key(app, Direction::Back), key(NONE, Key::J)),
    bind!(|app| go_to_key(app, Direction::Forward), key(NONE, Key::K)),
    bind!(|app| go_to_layer_end(app, LayerEnd::In), key(NONE, Key::I)),
    bind!(|app| go_to_layer_end(app, LayerEnd::Out), key(NONE, Key::O)),
    // Work area and markers (MO13): B and N at the playhead, Shift+Home and Shift+End go to its ends; `*` is read
    // as typed text in `timeline::markers::handle_star_key`.
    bind!(|app| edit::markers::work_area_at_playhead(app, AreaEnd::Start), key(NONE, Key::B)),
    bind!(|app| edit::markers::work_area_at_playhead(app, AreaEnd::End), key(NONE, Key::N)),
    bind!(|app| go_to_work_area(app, AreaEnd::Start), key(SHIFT, Key::Home)),
    bind!(|app| go_to_work_area(app, AreaEnd::End), key(SHIFT, Key::End)),
    // Tools (Viewer).
    bind!(|app| bars::set_tool(app, MotionTool::Select), key(NONE, Key::V)),
    bind!(|app| bars::set_tool(app, MotionTool::Hand), key(NONE, Key::H)),
    bind!(|app| bars::set_tool(app, MotionTool::Zoom), key(NONE, Key::Z)),
    bind!(|app| bars::set_tool(app, MotionTool::Rotate), key(NONE, Key::W)),
    bind!(next_shape_tool, key(NONE, Key::Q)),
    bind!(|app| app.motion_ui.viewer.create_tool = CreateTool::Text, key(COMMAND, Key::T)),
    // Viewer zoom.
    bind!(|app| zoom_viewer(app, VIEWER_ZOOM_STEP), key(NONE, Key::Period)),
    bind!(|app| zoom_viewer(app, 1.0 / VIEWER_ZOOM_STEP), key(NONE, Key::Comma)),
    bind!(|app| super::viewer::zoom_to(app, 1.0), key(NONE, Key::Slash)),
    bind!(|app| app.motion_ui.viewer.fit_requested = true, key(SHIFT, Key::Slash)),
    bind!(fit_within_100, key(ALT, Key::Slash)),
    // Timeline view.
    bind!(|app| timeline::zoom_by(app, 1.5), key(NONE, Key::Equals), key(SHIFT, Key::Equals), key(NONE, Key::Plus)),
    bind!(|app| timeline::zoom_by(app, 1.0 / 1.5), key(NONE, Key::Minus)),
    bind!(zoom_to_frames, key(NONE, Key::Semicolon)),
    bind!(fit_time, key(SHIFT, Key::Semicolon)),
    bind!(timeline::show_playhead, key(NONE, Key::D)),
    bind!(|app| app.motion_ui.timeline.shows_graph = !app.motion_ui.timeline.shows_graph, key(SHIFT, Key::F3)),
    // Properties: reveal (P, S, R, T, U; Shift adds) and set keys (Alt+Shift).
    bind!(|app| reveal(app, &[Property::X, Property::Y], Reveal::Only), key(NONE, Key::P)),
    bind!(|app| reveal(app, &[Property::Scale], Reveal::Only), key(NONE, Key::S)),
    bind!(|app| reveal(app, &[Property::Rotation], Reveal::Only), key(NONE, Key::R)),
    bind!(|app| reveal(app, &[Property::Opacity], Reveal::Only), key(NONE, Key::T)),
    bind!(|app| reveal(app, &[Property::X, Property::Y], Reveal::Add), key(SHIFT, Key::P)),
    bind!(|app| reveal(app, &[Property::Scale], Reveal::Add), key(SHIFT, Key::S)),
    bind!(|app| reveal(app, &[Property::Rotation], Reveal::Add), key(SHIFT, Key::R)),
    bind!(|app| reveal(app, &[Property::Opacity], Reveal::Add), key(SHIFT, Key::T)),
    bind!(reveal_animated, key(NONE, Key::U)),
    bind!(|app| edit::toggle_selected_keys(app, &[Property::X, Property::Y]), key(ALT_SHIFT, Key::P)),
    bind!(|app| edit::toggle_selected_keys(app, &[Property::Scale]), key(ALT_SHIFT, Key::S)),
    bind!(|app| edit::toggle_selected_keys(app, &[Property::Rotation]), key(ALT_SHIFT, Key::R)),
    bind!(|app| edit::toggle_selected_keys(app, &[Property::Opacity]), key(ALT_SHIFT, Key::T)),
    // Keys: easing, move, copy, paste, delete, select.
    bind!(|app| ease_selected(app, EasingChoice::EasyEase), key(NONE, Key::F9)),
    bind!(|app| ease_selected(app, EasingChoice::EaseIn), key(SHIFT, Key::F9)),
    bind!(|app| ease_selected(app, EasingChoice::EaseOut), key(COMMAND_SHIFT, Key::F9)),
    bind!(toggle_hold, key(COMMAND_ALT, Key::H)),
    bind!(open_custom_easing, key(COMMAND_ALT, Key::K)),
    bind!(|app| nudge_keys(app, 1.0), key(ALT, Key::ArrowRight)),
    bind!(|app| nudge_keys(app, -1.0), key(ALT, Key::ArrowLeft)),
    bind!(|app| nudge_keys(app, BIG_STEP), key(ALT_SHIFT, Key::ArrowRight)),
    bind!(|app| nudge_keys(app, -BIG_STEP), key(ALT_SHIFT, Key::ArrowLeft)),
    bind!(edit::copy_keys, key(COMMAND, Key::C)),
    bind!(edit::paste_keys, key(COMMAND, Key::V)),
    bind!(delete_selected_keys, key(NONE, Key::Delete), key(NONE, Key::Backspace)),
    bind!(select_all_keys, key(COMMAND_ALT, Key::A)),
    bind!(|app| app.motion_ui.timeline.selected_keys.clear(), key(SHIFT, Key::F2)),
    bind!(deselect_all, key(NONE, Key::F2), key(NONE, Key::Escape)),
    bind!(select_all_layers, key(COMMAND, Key::A)),
    // Layers: bar ends to the playhead, trim, move, duplicate.
    bind!(|app| edit::layers_to_playhead(app, LayerEnd::In), key(NONE, Key::OpenBracket)),
    bind!(|app| edit::layers_to_playhead(app, LayerEnd::Out), key(NONE, Key::CloseBracket)),
    bind!(|app| trim_at_playhead(app, LayerEnd::In), key(ALT, Key::OpenBracket)),
    bind!(|app| trim_at_playhead(app, LayerEnd::Out), key(ALT, Key::CloseBracket)),
    bind!(|app| nudge_layers(app, -1.0), key(ALT, Key::PageUp)),
    bind!(|app| nudge_layers(app, 1.0), key(ALT, Key::PageDown)),
    bind!(|app| nudge_layers(app, -BIG_STEP), key(ALT_SHIFT, Key::PageUp)),
    bind!(|app| nudge_layers(app, BIG_STEP), key(ALT_SHIFT, Key::PageDown)),
    bind!(duplicate_layers, key(COMMAND, Key::D)),
    bind!(super::precompose::begin, key(COMMAND_SHIFT, Key::C)),
    // Compositions, queue, tabs.
    bind!(new_composition, key(COMMAND, Key::N)),
    bind!(|app| app.sel.clear(), key(COMMAND, Key::K)),
    bind!(|app| {
        super::render::add_to_queue(app);
    }, key(COMMAND, Key::M)),
    bind!(toggle_queue_tab, key(COMMAND_ALT, Key::Num0)),
    bind!(close_active_tab, key(COMMAND, Key::W)),
    bind!(|app| cycle_tab(app, -1), key(SHIFT, Key::Comma)),
    bind!(|app| cycle_tab(app, 1), key(SHIFT, Key::Period)),
];

fn go_to_end(app: &mut FrankApp) {
    let end = composition(app).map_or(0.0, |composition| composition.duration_ms);
    super::seek(app, end);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Direction {
    Back,
    Forward,
}

/// Shift+Home and Shift+End: the work area's start or end (the composition's without one).
fn go_to_work_area(app: &mut FrankApp, end: AreaEnd) {
    let Some(span) = composition(app).map(|composition| composition.play_span()) else { return };
    let time_ms = if end == AreaEnd::Start { span.start_ms } else { span.end_ms };
    super::seek(app, time_ms);
}

/// J and K: the previous or next key of any layer, marker or work area end, or the composition's start and end
/// (MO2.3.3, MO5.2).
fn go_to_key(app: &mut FrankApp, direction: Direction) {
    let Some(composition) = composition(app) else { return };
    let playhead_ms = app.motion_ui.playhead_ms;
    let mut times: Vec<f32> = vec![0.0, composition.duration_ms];
    times.extend(composition.marker_times());
    if composition.work_area.is_some() {
        let span = composition.play_span();
        times.extend([span.start_ms, span.end_ms]);
    }
    for layer in &composition.layers {
        times.extend(layer.tracks.iter().flat_map(|track| track.keys.iter().map(|key| key.time_ms + layer.offset_ms)));
    }
    let slack = composition.frame_ms() * 0.5;
    let target = match direction {
        Direction::Back => times.into_iter().filter(|time| *time < playhead_ms - slack).fold(f32::NEG_INFINITY, f32::max),
        Direction::Forward => times.into_iter().filter(|time| *time > playhead_ms + slack).fold(f32::INFINITY, f32::min),
    };
    if target.is_finite() {
        super::seek(app, target);
    }
}

/// I and O: the selected layer's in or out point.
fn go_to_layer_end(app: &mut FrankApp, end: LayerEnd) {
    let Some(node) = edit::selected_nodes(app).into_iter().next() else { return };
    let Some(composition) = composition(app) else { return };
    let (start, finish) = timeline::rows::bar_span(composition.layer(node), composition.duration_ms);
    let time_ms = if end == LayerEnd::In { start } else { finish };
    super::seek(app, time_ms);
}

/// Q picks the rectangle, and again the ellipse (MO2.2).
fn next_shape_tool(app: &mut FrankApp) {
    let viewer = &mut app.motion_ui.viewer;
    viewer.create_tool = match viewer.create_tool {
        CreateTool::Rectangle => CreateTool::Ellipse,
        CreateTool::Ellipse | CreateTool::Text | CreateTool::None => CreateTool::Rectangle,
    };
}

fn zoom_viewer(app: &mut FrankApp, factor: f32) {
    let zoom = app.motion_ui.viewer.cam.zoom * factor;
    super::viewer::zoom_to(app, zoom);
}

fn fit_within_100(app: &mut FrankApp) {
    let Some(frame) = super::active_frame(app).and_then(|frame| app.doc.item(frame)) else { return };
    let bounds = frame.transform.aabb();
    let rect = app.motion_ui.viewer.rect.0;
    super::viewer::fit(&mut app.motion_ui.viewer.cam, rect, bounds, 1.0);
}

fn zoom_to_frames(app: &mut FrankApp) {
    let Some(frame_ms) = composition(app).map(|composition| composition.frame_ms()) else { return };
    app.motion_ui.timeline.px_per_ms = FRAME_ZOOM_PX / frame_ms;
    timeline::show_playhead(app);
}

fn fit_time(app: &mut FrankApp) {
    let Some(duration_ms) = composition(app).map(|composition| composition.duration_ms) else { return };
    timeline::fit(&mut app.motion_ui.timeline, duration_ms);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Reveal {
    /// Only these properties (P, S, R, T).
    Only,
    /// Add them to what shows, or take them away if they show (Shift+P …).
    Add,
}

/// The layers P, S, R, T and U act on: the selected ones, else every top-level layer (After Effects).
fn reveal_targets(app: &mut FrankApp) -> Vec<fc_core::Id> {
    let selected = edit::selected_nodes(app);
    if !selected.is_empty() {
        return selected;
    }
    let Some(composition) = composition(app).cloned() else { return Vec::new() };
    let rows = timeline::rows::current_rows(app, &composition);
    rows.into_iter()
        .filter_map(|row| match row {
            timeline::rows::Row::Layer { node, depth: 0, .. } => Some(node),
            _ => None,
        })
        .collect()
}

fn reveal(app: &mut FrankApp, properties: &[Property], mode: Reveal) {
    let targets = reveal_targets(app);
    let revealed = &mut app.motion_ui.timeline.revealed;
    for node in targets {
        match mode {
            Reveal::Only => {
                revealed.insert(node, properties.to_vec());
            }
            Reveal::Add => {
                let shown = revealed.entry(node).or_default();
                for property in properties {
                    if let Some(position) = shown.iter().position(|other| other == property) {
                        shown.remove(position);
                    } else {
                        shown.push(*property);
                    }
                }
            }
        }
    }
}

/// U: the animated properties of the layers, or closes them again when they show.
fn reveal_animated(app: &mut FrankApp) {
    let targets = reveal_targets(app);
    let Some(composition) = composition(app).cloned() else { return };
    let is_shown = targets.iter().any(|node| app.motion_ui.timeline.revealed.contains_key(node));
    let revealed = &mut app.motion_ui.timeline.revealed;
    for node in targets {
        if is_shown {
            revealed.remove(&node);
            continue;
        }
        let animated = timeline::rows::animated_properties(composition.layer(node));
        if !animated.is_empty() {
            revealed.insert(node, animated);
        }
    }
}

fn ease_selected(app: &mut FrankApp, choice: EasingChoice) {
    let keys = app.motion_ui.timeline.selected_keys.clone();
    if keys.is_empty() {
        app.status = "Select keys in the timeline to ease them".into();
        return;
    }
    edit::set_easing(app, &keys, choice);
}

fn toggle_hold(app: &mut FrankApp) {
    let keys = app.motion_ui.timeline.selected_keys.clone();
    edit::toggle_hold(app, &keys);
}

fn open_custom_easing(app: &mut FrankApp) {
    let keys = app.motion_ui.timeline.selected_keys.clone();
    bars::open_custom_easing(app, &keys);
}

fn nudge_keys(app: &mut FrankApp, frames: f32) {
    let Some(frame_ms) = composition(app).map(|composition| composition.frame_ms()) else { return };
    let keys = app.motion_ui.timeline.selected_keys.clone();
    let moved = edit::move_keys(app, &keys, frames * frame_ms);
    app.motion_ui.timeline.selected_keys = moved;
}

fn nudge_layers(app: &mut FrankApp, frames: f32) {
    let Some(frame_ms) = composition(app).map(|composition| composition.frame_ms()) else { return };
    let nodes = edit::selected_nodes(app);
    edit::shift_layers(app, &nodes, frames * frame_ms);
}

/// Delete: the selected keys, else the selected marker.
fn delete_selected_keys(app: &mut FrankApp) {
    let keys = std::mem::take(&mut app.motion_ui.timeline.selected_keys);
    if keys.is_empty()
        && let Some(marker) = app.motion_ui.timeline.markers.selected
    {
        edit::markers::delete(app, marker);
        return;
    }
    edit::delete_keys(app, &keys);
}

/// Ctrl+Alt+A: every key of the composition.
fn select_all_keys(app: &mut FrankApp) {
    let Some(composition) = composition(app) else { return };
    let keys = composition
        .layers
        .iter()
        .flat_map(|layer| {
            layer.tracks.iter().flat_map(move |track| {
                track.keys.iter().map(move |key| KeyRef {
                    node: layer.node,
                    property: track.property,
                    time_ms: key.time_ms + layer.offset_ms,
                })
            })
        })
        .collect();
    app.motion_ui.timeline.selected_keys = keys;
}

fn deselect_all(app: &mut FrankApp) {
    // Escape closes an open marker popover first, without a change (as Figma's popovers).
    if timeline::markers::close_popover(app) {
        return;
    }
    app.sel.clear();
    app.motion_ui.timeline.selected_keys.clear();
    app.motion_ui.viewer.create_tool = CreateTool::None;
}

/// Ctrl+A: every top-level layer of the composition.
fn select_all_layers(app: &mut FrankApp) {
    let Some(frame) = super::active_frame(app) else { return };
    let layers: Vec<fc_core::Id> = app
        .doc
        .items
        .iter()
        .filter(|item| fc_core::design_tree::tree_parent(item) == Some(frame))
        .map(|item| item.id)
        .collect();
    app.sel.items = layers;
}

fn trim_at_playhead(app: &mut FrankApp, end: LayerEnd) {
    let nodes = edit::selected_nodes(app);
    let playhead_ms = app.motion_ui.playhead_ms;
    edit::trim_layers(app, &nodes, end, Some(playhead_ms));
}

/// Ctrl+D: duplicates the selected layers with their keys and timing (MO8.11).
fn duplicate_layers(app: &mut FrankApp) {
    let nodes = edit::selected_nodes(app);
    let Some(composition) = composition(app).cloned() else { return };
    let mut copies = Vec::new();
    for node in nodes {
        let duplicate = fc_core::command::ItemsDuplicate { board: app.current, items: vec![node], offset: None };
        let Ok(outcome) = app.dispatch(fc_core::Command::ItemsDuplicate(duplicate)) else { continue };
        let Some(&copy) = outcome.items.first() else { continue };
        copies.push(copy);
        let Some(layer) = composition.layer(node) else { continue };
        let read = fc_core::motion::read::KeysCopy {
            board: app.current,
            composition: Some(fc_core::design_tree::NodeRef::Id(composition.id())),
            node: fc_core::design_tree::NodeRef::Id(node),
            properties: None,
            start_ms: None,
            end_ms: None,
        };
        let Ok(copied) = fc_core::motion::read::copy(&app.doc, &read) else { continue };
        let paste = fc_core::motion::apply::KeysPaste {
            composition: Some(fc_core::design_tree::NodeRef::Id(composition.id())),
            nodes: vec![fc_core::design_tree::NodeRef::Id(copy)],
            at_ms: layer.start_ms(),
            tracks: copied.tracks,
            stagger_ms: None,
        };
        edit::run(app, vec![fc_core::motion::MotionOp::KeysPaste(paste)]);
    }
    if !copies.is_empty() {
        app.sel.items = copies;
    }
}

/// Ctrl+N: a composition of the selected frame, another one when it has one already (MO1.3); without a
/// selection, the first frame that isn't animated yet.
fn new_composition(app: &mut FrankApp) {
    let selected = app.sel.items.iter().find_map(|id| super::top_frame_of(app, *id));
    if let Some(frame) = selected.filter(|frame| app.doc.timeline.composition(*frame).is_some()) {
        edit::add_composition(app, frame);
        return;
    }
    let is_plain = |frame: &fc_core::Id| app.doc.timeline.composition(*frame).is_none();
    let frame = selected.or_else(|| super::top_frames(&app.doc).into_iter().find(is_plain));
    match frame {
        Some(frame) => super::open_composition(app, frame),
        None => app.status = "Every frame here is a composition already; select one to add another".into(),
    }
}

fn toggle_queue_tab(app: &mut FrankApp) {
    let motion = &mut app.motion_ui;
    motion.bottom_tab = match motion.bottom_tab {
        super::BottomTab::RenderQueue => super::BottomTab::Timeline,
        super::BottomTab::Timeline => super::BottomTab::RenderQueue,
    };
}

fn close_active_tab(app: &mut FrankApp) {
    if let Some(frame) = app.motion_ui.active {
        super::close_tab(app, frame);
    }
}

fn cycle_tab(app: &mut FrankApp, step: isize) {
    let tabs = app.motion_ui.tabs.clone();
    let Some(active) = app.motion_ui.active else { return };
    let Some(index) = tabs.iter().position(|tab| *tab == active) else { return };
    let count = tabs.len() as isize;
    let next = (index as isize + step).rem_euclid(count) as usize;
    super::open_tab(app, tabs[next]);
}

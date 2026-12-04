//! Motion's keys: After Effects' set by default (spec Appendix A, MO27.1). While Motion is on, `shortcuts::handle`
//! runs these instead of Draft's and Design's (only save, undo, redo and the top bar's stay), so the letters that
//! are tools in Design (P, R, T) reveal properties here, as in After Effects (MO27.1.3). Every binding can be
//! given other keys or turned off in Settings › Keyboard shortcuts (MO27.1.2).
//!
//! None of these keys fires while a text field has the keyboard.

use super::edit::markers::AreaEnd;
use super::edit::layers::Stack;
use super::edit::{self, EasingChoice, KeyRef, LayerEnd};
use super::viewer::CreateTool;
use super::bars::QuickAnimation;
use super::{MotionTool, bars, composition, layer_columns, timeline};
use crate::app::FrankApp;
use crate::shortcuts::{Binding, Group, Keys, Scope};
use eframe::egui::{Key, KeyboardShortcut, Modifiers};
use fc_core::motion::composition::Property;
use std::time::Instant;

const NONE: Modifiers = Modifiers::NONE;
const SHIFT: Modifiers = Modifiers::SHIFT;
const ALT: Modifiers = Modifiers::ALT;
const COMMAND: Modifiers = Modifiers::COMMAND;
const ALT_SHIFT: Modifiers = Modifiers::ALT.plus(Modifiers::SHIFT);
const COMMAND_SHIFT: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);
const COMMAND_ALT: Modifiers = Modifiers::COMMAND.plus(Modifiers::ALT);
const COMMAND_ALT_SHIFT: Modifiers = Modifiers::COMMAND.plus(Modifiers::ALT).plus(Modifiers::SHIFT);

/// Frames a Shift step moves (After Effects' ten).
const BIG_STEP: f32 = 10.0;
/// `;` zooms the time in until one frame is this wide (points).
const FRAME_ZOOM_PX: f32 = 24.0;
/// `.` and `,` zoom the viewer by this.
const VIEWER_ZOOM_STEP: f32 = 1.25;

const fn key(modifiers: Modifiers, key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(modifiers, key)
}

/// A Motion command with no default key (After Effects has none for it): listed in Settings so the user can give it
/// one (MO27.1.2).
macro_rules! bind_free {
    ($group:ident, $id:literal, $name:literal, $run:expr) => {
        Binding { id: $id, name: $name, group: Group::$group, keys: Keys::Consume(&[]), scope: Scope::App, run: $run }
    };
}

/// One Motion binding: its group (a `Group` variant), stable id, name in Settings, what it runs and its keys.
macro_rules! bind {
    ($group:ident, $id:literal, $name:literal, $run:expr, $($shortcut:expr),+ $(,)?) => {
        Binding {
            id: $id,
            name: $name,
            group: Group::$group,
            keys: Keys::Consume(&[$($shortcut),+]),
            scope: Scope::App,
            run: $run,
        }
    };
}

pub const BINDINGS: &[Binding] = &[
    // Playback and time (App).
    bind!(MotionPlayback, "motion.play_pause", "Play or pause", super::toggle_playback, key(NONE, Key::Space)),
    bind!(MotionPlayback, "motion.next_frame", "Next frame",
        |app| super::step_frames(app, 1.0), key(NONE, Key::PageDown), key(COMMAND, Key::ArrowRight)),
    bind!(MotionPlayback, "motion.previous_frame", "Previous frame",
        |app| super::step_frames(app, -1.0), key(NONE, Key::PageUp), key(COMMAND, Key::ArrowLeft)),
    bind!(MotionPlayback, "motion.forward_ten_frames", "10 frames forward",
        |app| super::step_frames(app, BIG_STEP), key(SHIFT, Key::PageDown), key(COMMAND_SHIFT, Key::ArrowRight)),
    bind!(MotionPlayback, "motion.back_ten_frames", "10 frames back",
        |app| super::step_frames(app, -BIG_STEP), key(SHIFT, Key::PageUp), key(COMMAND_SHIFT, Key::ArrowLeft)),
    bind!(MotionPlayback, "motion.go_to_start", "Go to the start",
        |app| super::seek(app, 0.0), key(NONE, Key::Home), key(COMMAND_ALT, Key::ArrowLeft)),
    bind!(MotionPlayback, "motion.go_to_end", "Go to the end",
        go_to_end, key(NONE, Key::End), key(COMMAND_ALT, Key::ArrowRight)),
    bind!(MotionPlayback, "motion.previous_key", "Previous key or marker",
        |app| go_to_key(app, Direction::Back), key(NONE, Key::J)),
    bind!(MotionPlayback, "motion.next_key", "Next key or marker",
        |app| go_to_key(app, Direction::Forward), key(NONE, Key::K)),
    bind!(MotionPlayback, "motion.go_to_layer_in", "Go to the layer's in point",
        |app| go_to_layer_end(app, LayerEnd::In), key(NONE, Key::I)),
    bind!(MotionPlayback, "motion.go_to_layer_out", "Go to the layer's out point",
        |app| go_to_layer_end(app, LayerEnd::Out), key(NONE, Key::O)),
    // Work area and markers (MO13): B and N at the playhead, Shift+Home and Shift+End go to its ends. `*` is the
    // character typed (the numeric keypad's, Shift+8 on a US keyboard), which is no key, so it is `Keys::Typed`; the
    // user can give the marker any key combination instead.
    Binding {
        id: "motion.add_marker",
        name: "Add a marker at the playhead",
        group: Group::MotionPlayback,
        keys: Keys::Typed("*", key(SHIFT, Key::Num8)),
        scope: Scope::App,
        run: add_marker,
    },
    bind_free!(MotionPlayback, "motion.comment_at_playhead", "Comment at the playhead", comment_at_playhead),
    bind!(MotionPlayback, "motion.go_to_time", "Go to a time…", bars::open_time_entry, key(ALT_SHIFT, Key::J)),
    bind!(MotionPlayback, "motion.work_area_start_here", "Start the work area here",
        |app| edit::markers::work_area_at_playhead(app, AreaEnd::Start), key(NONE, Key::B)),
    bind!(MotionPlayback, "motion.work_area_end_here", "End the work area here",
        |app| edit::markers::work_area_at_playhead(app, AreaEnd::End), key(NONE, Key::N)),
    bind!(MotionPlayback, "motion.go_to_work_area_start", "Go to the work area's start",
        |app| go_to_work_area(app, AreaEnd::Start), key(SHIFT, Key::Home)),
    bind!(MotionPlayback, "motion.go_to_work_area_end", "Go to the work area's end",
        |app| go_to_work_area(app, AreaEnd::End), key(SHIFT, Key::End)),
    // Tools (Viewer). Holding Space is the temporary hand: `viewer.rs` reads it with `shortcuts::is_held`, so the
    // binding has nothing to run.
    Binding {
        id: "motion.hand_hold",
        name: "Hand while held",
        group: Group::MotionTools,
        keys: Keys::Held(&[key(NONE, Key::Space)]),
        scope: Scope::App,
        run: |_| {},
    },
    bind!(MotionTools, "motion.tool_select", "Selection",
        |app| bars::set_tool(app, MotionTool::Select), key(NONE, Key::V)),
    bind!(MotionTools, "motion.tool_hand", "Hand", |app| bars::set_tool(app, MotionTool::Hand), key(NONE, Key::H)),
    bind!(MotionTools, "motion.tool_zoom", "Zoom", |app| bars::set_tool(app, MotionTool::Zoom), key(NONE, Key::Z)),
    bind!(MotionTools, "motion.tool_rotate", "Rotate",
        |app| bars::set_tool(app, MotionTool::Rotate), key(NONE, Key::W)),
    bind!(MotionTools, "motion.tool_anchor", "Anchor point",
        |app| bars::set_tool(app, MotionTool::Anchor), key(NONE, Key::Y)),
    bind!(MotionTools, "motion.tool_pen", "Pen", |app| app.motion_ui.viewer.create_tool = CreateTool::Pen, key(NONE, Key::G)),
    bind!(MotionTools, "motion.tool_shape", "Shapes (again: next shape)", next_shape_tool, key(NONE, Key::Q)),
    bind!(MotionTools, "motion.tool_text", "Text",
        |app| app.motion_ui.viewer.create_tool = CreateTool::Text, key(COMMAND, Key::T)),
    // Viewer zoom.
    bind!(MotionViewer, "motion.viewer_zoom_in", "Zoom in",
        |app| zoom_viewer(app, VIEWER_ZOOM_STEP), key(NONE, Key::Period)),
    bind!(MotionViewer, "motion.viewer_zoom_out", "Zoom out",
        |app| zoom_viewer(app, 1.0 / VIEWER_ZOOM_STEP), key(NONE, Key::Comma)),
    bind!(MotionViewer, "motion.viewer_zoom_100", "Zoom to 100 %",
        |app| super::viewer::zoom_to(app, 1.0), key(NONE, Key::Slash)),
    bind!(MotionViewer, "motion.viewer_fit", "Fit",
        |app| app.motion_ui.viewer.fit_requested = true, key(SHIFT, Key::Slash)),
    bind!(MotionViewer, "motion.viewer_fit_within_100", "Fit, at most 100 %", fit_within_100, key(ALT, Key::Slash)),
    // Layer list columns (MO8.2, MO7.5.2): Mode, rename, the eye of the selection, switches and modes. Shift+`=` is
    // also the time zoom's second key in other layouts, so these come first.
    bind!(MotionLayers, "motion.next_blend_mode", "Next blend mode",
        |app| layer_columns::cycle_blend(app, 1), key(SHIFT, Key::Equals), key(SHIFT, Key::Plus)),
    bind!(MotionLayers, "motion.previous_blend_mode", "Previous blend mode",
        |app| layer_columns::cycle_blend(app, -1), key(SHIFT, Key::Minus)),
    bind!(MotionLayers, "motion.rename_layer", "Rename the layer",
        rename_or_finish_pen, key(NONE, Key::Enter)),
    bind!(MotionLayers, "motion.toggle_selected_eyes", "Show or hide the selected layers",
        layer_columns::toggle_eye_of_selected, key(COMMAND_ALT_SHIFT, Key::V)),
    bind!(MotionTimeline, "motion.switches_and_modes", "Switches and modes columns",
        |app| app.motion_ui.timeline.columns.cycle_view(), key(NONE, Key::F4)),
    // Timeline view.
    bind!(MotionTimeline, "motion.time_zoom_in", "Zoom the time in",
        |app| timeline::zoom_by(app, 1.5), key(NONE, Key::Equals), key(NONE, Key::Plus)),
    bind!(MotionTimeline, "motion.time_zoom_out", "Zoom the time out",
        |app| timeline::zoom_by(app, 1.0 / 1.5), key(NONE, Key::Minus)),
    bind!(MotionTimeline, "motion.time_zoom_frames", "Zoom to frames", zoom_to_frames, key(NONE, Key::Semicolon)),
    bind!(MotionTimeline, "motion.time_fit", "Fit the composition", fit_time, key(SHIFT, Key::Semicolon)),
    bind!(MotionTimeline, "motion.show_playhead", "Bring the playhead into view",
        timeline::show_playhead, key(NONE, Key::D)),
    bind!(MotionTimeline, "motion.expand_all", "Expand or collapse every property of the selected layers",
        expand_all_selected, key(COMMAND, Key::Backtick)),
    bind!(MotionTimeline, "motion.maximize_panel", "Maximize or restore the timeline", toggle_maximized,
        key(NONE, Key::Backtick)),
    bind!(MotionTimeline, "motion.graph_editor", "Graph editor or layers",
        |app| app.motion_ui.timeline.shows_graph = !app.motion_ui.timeline.shows_graph, key(SHIFT, Key::F3)),
    // Properties: reveal (P, S, R, T, U; Shift adds) and set keys (Alt+Shift).
    bind!(MotionProperties, "motion.reveal_position", "Position only",
        |app| reveal(app, &[Property::X, Property::Y], Reveal::Only), key(NONE, Key::P)),
    bind!(MotionProperties, "motion.reveal_scale", "Scale only (twice: selected properties)", press_s, key(NONE, Key::S)),
    bind!(MotionProperties, "motion.reveal_rotation", "Rotation only",
        |app| reveal(app, &[Property::Rotation], Reveal::Only), key(NONE, Key::R)),
    bind!(MotionProperties, "motion.reveal_opacity", "Opacity only",
        |app| reveal(app, &[Property::Opacity], Reveal::Only), key(NONE, Key::T)),
    bind!(MotionProperties, "motion.reveal_add_position", "Show position too",
        |app| reveal(app, &[Property::X, Property::Y], Reveal::Add), key(SHIFT, Key::P)),
    bind!(MotionProperties, "motion.reveal_add_scale", "Show scale too",
        |app| reveal(app, &[Property::ScaleX, Property::ScaleY], Reveal::Add), key(SHIFT, Key::S)),
    bind!(MotionProperties, "motion.reveal_add_rotation", "Show rotation too",
        |app| reveal(app, &[Property::Rotation], Reveal::Add), key(SHIFT, Key::R)),
    bind!(MotionProperties, "motion.reveal_add_opacity", "Show opacity too",
        |app| reveal(app, &[Property::Opacity], Reveal::Add), key(SHIFT, Key::T)),
    bind!(MotionProperties, "motion.reveal_anchor", "Anchor point only",
        |app| reveal(app, &[Property::AnchorX, Property::AnchorY], Reveal::Only), key(NONE, Key::A)),
    bind!(MotionProperties, "motion.reveal_add_anchor", "Show anchor point too",
        |app| reveal(app, &[Property::AnchorX, Property::AnchorY], Reveal::Add), key(SHIFT, Key::A)),
    // ponytail: After Effects has no key for the size; E (effects there) is free in Motion. The owner may pick another.
    bind!(MotionProperties, "motion.reveal_size", "Width and height only",
        |app| reveal(app, &[Property::Width, Property::Height], Reveal::Only), key(NONE, Key::E)),
    bind!(MotionProperties, "motion.reveal_add_size", "Show width and height too",
        |app| reveal(app, &[Property::Width, Property::Height], Reveal::Add), key(SHIFT, Key::E)),
    bind!(MotionProperties, "motion.reveal_animated", "Animated properties only (twice: modified)",
        press_u, key(NONE, Key::U)),
    bind!(MotionProperties, "motion.key_position", "Add or remove a position key",
        |app| edit::toggle_selected_keys(app, &[Property::X, Property::Y]), key(ALT_SHIFT, Key::P)),
    bind!(MotionProperties, "motion.key_scale", "Add or remove a scale key",
        |app| edit::toggle_selected_keys(app, &[Property::ScaleX, Property::ScaleY]), key(ALT_SHIFT, Key::S)),
    bind!(MotionProperties, "motion.key_rotation", "Add or remove a rotation key",
        |app| edit::toggle_selected_keys(app, &[Property::Rotation]), key(ALT_SHIFT, Key::R)),
    bind!(MotionProperties, "motion.key_opacity", "Add or remove an opacity key",
        |app| edit::toggle_selected_keys(app, &[Property::Opacity]), key(ALT_SHIFT, Key::T)),
    bind!(MotionProperties, "motion.key_anchor", "Add or remove an anchor point key",
        |app| edit::toggle_selected_keys(app, &[Property::AnchorX, Property::AnchorY]), key(ALT_SHIFT, Key::A)),
    bind!(MotionProperties, "motion.key_size", "Add or remove a width and height key",
        |app| edit::toggle_selected_keys(app, &[Property::Width, Property::Height]), key(ALT_SHIFT, Key::E)),
    // Keys: easing, move, copy, paste, delete, select.
    bind!(MotionKeyframes, "motion.easy_ease", "Easy ease",
        |app| ease_selected(app, EasingChoice::EasyEase), key(NONE, Key::F9)),
    bind!(MotionKeyframes, "motion.easy_ease_in", "Easy ease in",
        |app| ease_selected(app, EasingChoice::EaseIn), key(SHIFT, Key::F9)),
    bind!(MotionKeyframes, "motion.easy_ease_out", "Easy ease out",
        |app| ease_selected(app, EasingChoice::EaseOut), key(COMMAND_SHIFT, Key::F9)),
    bind!(MotionKeyframes, "motion.hold", "Hold or auto bezier", toggle_hold, key(COMMAND_ALT, Key::H)),
    bind!(MotionKeyframes, "motion.custom_easing", "Custom easing…", open_custom_easing, key(COMMAND_ALT, Key::K)),
    bind!(MotionKeyframes, "motion.key_velocity", "Keyframe velocity…", open_key_velocity, key(COMMAND_SHIFT, Key::K)),
    bind!(MotionKeyframes, "motion.keys_later", "Move keys a frame later",
        |app| nudge_keys(app, 1.0), key(ALT, Key::ArrowRight)),
    bind!(MotionKeyframes, "motion.keys_earlier", "Move keys a frame earlier",
        |app| nudge_keys(app, -1.0), key(ALT, Key::ArrowLeft)),
    bind!(MotionKeyframes, "motion.keys_later_ten", "Move keys 10 frames later",
        |app| nudge_keys(app, BIG_STEP), key(ALT_SHIFT, Key::ArrowRight)),
    bind!(MotionKeyframes, "motion.keys_earlier_ten", "Move keys 10 frames earlier",
        |app| nudge_keys(app, -BIG_STEP), key(ALT_SHIFT, Key::ArrowLeft)),
    bind!(MotionKeyframes, "motion.copy_keys", "Copy keys", edit::copy_keys, key(COMMAND, Key::C)),
    bind!(MotionKeyframes, "motion.paste_keys", "Paste keys", edit::paste_keys, key(COMMAND, Key::V)),
    bind!(MotionKeyframes, "motion.paste_keys_reversed", "Paste keys reversed in time",
        edit::paste_keys_reversed, key(COMMAND_SHIFT, Key::V)),
    // Delete takes the selected keys, else the marker, else the layers, so it works from the viewer too: it is in the
    // layers' group, whose panels are the timeline and the viewer.
    bind!(MotionLayers, "motion.delete_keys", "Delete the selected keys, marker or layers",
        delete_selected_keys, key(NONE, Key::Delete), key(NONE, Key::Backspace)),
    bind!(MotionKeyframes, "motion.select_all_keys", "Select all visible keys",
        select_all_keys, key(COMMAND_ALT, Key::A)),
    bind!(MotionKeyframes, "motion.deselect_keys", "Deselect keys",
        |app| app.motion_ui.timeline.selected_keys.clear(), key(SHIFT, Key::F2)),
    bind!(MotionLayers, "motion.deselect_all", "Deselect all",
        deselect_all, key(NONE, Key::F2), key(NONE, Key::Escape)),
    bind!(MotionLayers, "motion.select_all_layers", "Select all layers", select_all_layers, key(COMMAND, Key::A)),
    bind!(MotionLayers, "motion.deselect_layers", "Deselect all layers",
        |app| app.sel.clear(), key(COMMAND_SHIFT, Key::A)),
    bind!(MotionLayers, "motion.select_next_layer", "Select the layer below",
        |app| select_layer_step(app, 1, LayerStep::Select), key(COMMAND, Key::ArrowDown)),
    bind!(MotionLayers, "motion.select_previous_layer", "Select the layer above",
        |app| select_layer_step(app, -1, LayerStep::Select), key(COMMAND, Key::ArrowUp)),
    bind!(MotionLayers, "motion.extend_to_next_layer", "Add the layer below to the selection",
        |app| select_layer_step(app, 1, LayerStep::Extend), key(COMMAND_SHIFT, Key::ArrowDown)),
    bind!(MotionLayers, "motion.extend_to_previous_layer", "Add the layer above to the selection",
        |app| select_layer_step(app, -1, LayerStep::Extend), key(COMMAND_SHIFT, Key::ArrowUp)),
    bind!(MotionLayers, "motion.stretch_in_to_playhead", "Stretch the layer's in point to the playhead",
        |app| stretch_at_playhead(app, LayerEnd::In), key(COMMAND_SHIFT, Key::Comma)),
    bind!(MotionLayers, "motion.stretch_out_to_playhead", "Stretch the layer's out point to the playhead",
        |app| stretch_at_playhead(app, LayerEnd::Out), key(COMMAND_ALT, Key::Comma)),
    // Layers: bar ends to the playhead, trim, move, duplicate.
    bind!(MotionLayers, "motion.layer_in_to_playhead", "Move the layer's in point to the playhead",
        |app| edit::layers_to_playhead(app, LayerEnd::In), key(NONE, Key::OpenBracket)),
    bind!(MotionLayers, "motion.layer_out_to_playhead", "Move the layer's out point to the playhead",
        |app| edit::layers_to_playhead(app, LayerEnd::Out), key(NONE, Key::CloseBracket)),
    bind!(MotionLayers, "motion.trim_in", "Trim the in point at the playhead",
        |app| trim_at_playhead(app, LayerEnd::In), key(ALT, Key::OpenBracket)),
    bind!(MotionLayers, "motion.trim_out", "Trim the out point at the playhead",
        |app| trim_at_playhead(app, LayerEnd::Out), key(ALT, Key::CloseBracket)),
    bind!(MotionLayers, "motion.layers_earlier", "Move layers a frame earlier",
        |app| nudge_layers(app, -1.0), key(ALT, Key::PageUp)),
    bind!(MotionLayers, "motion.layers_later", "Move layers a frame later",
        |app| nudge_layers(app, 1.0), key(ALT, Key::PageDown)),
    bind!(MotionLayers, "motion.layers_earlier_ten", "Move layers 10 frames earlier",
        |app| nudge_layers(app, -BIG_STEP), key(ALT_SHIFT, Key::PageUp)),
    bind!(MotionLayers, "motion.layers_later_ten", "Move layers 10 frames later",
        |app| nudge_layers(app, BIG_STEP), key(ALT_SHIFT, Key::PageDown)),
    bind!(MotionLayers, "motion.duplicate_layers", "Duplicate layers", duplicate_layers, key(COMMAND, Key::D)),
    bind!(MotionLayers, "motion.split_layers", "Split layers at the playhead",
        edit::layers::split_selected, key(COMMAND_SHIFT, Key::D)),
    bind!(MotionLayers, "motion.lock_layers", "Lock or unlock the layers", edit::layers::toggle_lock_selected,
        key(COMMAND, Key::L)),
    bind!(MotionLayers, "motion.unlock_all_layers", "Unlock every layer", edit::layers::unlock_all,
        key(COMMAND_SHIFT, Key::L)),
    bind!(MotionLayers, "motion.layers_forward", "Bring the layers forward",
        |app| restack_selected(app, Stack::Forward), key(COMMAND_ALT, Key::ArrowUp)),
    bind!(MotionLayers, "motion.layers_backward", "Send the layers backward",
        |app| restack_selected(app, Stack::Backward), key(COMMAND_ALT, Key::ArrowDown)),
    bind!(MotionLayers, "motion.layers_to_front", "Bring the layers to the front",
        |app| restack_selected(app, Stack::Front), key(COMMAND_ALT_SHIFT, Key::ArrowUp)),
    bind!(MotionLayers, "motion.layers_to_back", "Send the layers to the back",
        |app| restack_selected(app, Stack::Back), key(COMMAND_ALT_SHIFT, Key::ArrowDown)),
    bind!(MotionLayers, "motion.paste_layers", "Paste layers at the playhead",
        edit::layers::paste_layers_at_playhead, key(COMMAND_ALT, Key::V)),
    bind!(MotionLayers, "motion.precompose", "Precompose", super::precompose::begin, key(COMMAND_SHIFT, Key::C)),
    // Compositions, queue, tabs.
    bind!(MotionCompositions, "motion.new_composition", "New composition", new_composition, key(COMMAND, Key::N)),
    bind!(MotionCompositions, "motion.composition_settings", "Composition settings",
        |app| app.sel.clear(), key(COMMAND, Key::K)),
    bind!(MotionCompositions, "motion.add_to_render_queue", "Add to the render queue", |app| {
        super::render::add_to_queue(app);
    }, key(COMMAND, Key::M)),
    bind!(MotionCompositions, "motion.render_queue", "Open or close the render queue",
        toggle_queue_tab, key(COMMAND_ALT, Key::Num0)),
    bind!(MotionCompositions, "motion.close_tab", "Close the tab", close_active_tab, key(COMMAND, Key::W)),
    bind!(MotionCompositions, "motion.previous_tab", "Previous tab", |app| cycle_tab(app, -1), key(SHIFT, Key::Comma)),
    bind!(MotionCompositions, "motion.next_tab", "Next tab", |app| cycle_tab(app, 1), key(SHIFT, Key::Period)),
    bind!(MotionCompositions, "motion.focus_other_panel", "Switch focus between the viewer and the timeline",
        |app| app.motion_ui.focus.toggle_viewer_timeline(), key(NONE, Key::Backslash)),
    // Appendix A's last unbound commands that have a feature behind them (MO27.1.1).
    bind!(MotionPlayback, "motion.previous_layer_edge", "Previous layer in or out point",
        |app| go_to_layer_edge(app, Direction::Back), key(COMMAND_ALT_SHIFT, Key::ArrowLeft)),
    bind!(MotionPlayback, "motion.next_layer_edge", "Next layer in or out point",
        |app| go_to_layer_edge(app, Direction::Forward), key(COMMAND_ALT_SHIFT, Key::ArrowRight)),
    bind!(MotionTimeline, "motion.search_layers", "Search the layers",
        |app| app.motion_ui.timeline.focus_search = true, key(COMMAND, Key::F)),
    bind!(MotionTimeline, "motion.parent_column", "Show or hide the Parent & Link column",
        |app| app.motion_ui.timeline.columns.toggle(timeline::columns::Column::Parent), key(SHIFT, Key::F4)),
    bind!(MotionLayers, "motion.layer_in_to_start", "Move the layer's in point to the composition's start",
        |app| edit::layers_to_composition_edge(app, LayerEnd::In), key(ALT, Key::Home)),
    bind!(MotionLayers, "motion.layer_out_to_end", "Move the layer's out point to the composition's end",
        |app| edit::layers_to_composition_edge(app, LayerEnd::Out), key(ALT, Key::End)),
    // Commands After Effects gives no key (spec Appendix A): listed so the user can assign one.
    bind_free!(MotionAnimation, "motion.auto_key", "Auto-keyframe on or off",
        |app| app.motion_ui.is_recording = !app.motion_ui.is_recording),
    bind_free!(MotionAnimation, "motion.add_keys", "Add keys to the selected layers", bars::add_transform_keys),
    bind_free!(MotionAnimation, "motion.style_fade_in", "Quick animation: fade in",
        |app| bars::quick_animation(app, QuickAnimation::FadeIn)),
    bind_free!(MotionAnimation, "motion.style_slide_in_below", "Quick animation: slide in from below",
        |app| bars::quick_animation(app, QuickAnimation::SlideInBelow)),
    bind_free!(MotionAnimation, "motion.style_slide_in_left", "Quick animation: slide in from the left",
        |app| bars::quick_animation(app, QuickAnimation::SlideInLeft)),
    bind_free!(MotionAnimation, "motion.style_scale_in", "Quick animation: scale in",
        |app| bars::quick_animation(app, QuickAnimation::ScaleIn)),
    bind_free!(MotionAnimation, "motion.style_fade_out", "Quick animation: fade out",
        |app| bars::quick_animation(app, QuickAnimation::FadeOut)),
    bind_free!(MotionAnimation, "motion.style_slide_out_down", "Quick animation: slide out down",
        |app| bars::quick_animation(app, QuickAnimation::SlideOutDown)),
    bind_free!(MotionAnimation, "motion.stagger", "Stagger the selected layers",
        |app| {
            edit::styles::stagger_with(app, &edit::styles::StaggerDraft::default());
        }),
    bind_free!(MotionPlayback, "motion.repeat_mode", "Change the repeat mode", bars::cycle_repeat),
    bind_free!(MotionCompositions, "motion.export_now", "Export now", super::render::export_now),
    bind_free!(MotionCompositions, "motion.render_queue_start", "Render the queue", super::render::render_all),
    // The rest of the backend's commands (MO27.1.2): every one can be given a key.
    bind_free!(MotionAnimation, "motion.style_rotate_in", "Quick animation: rotate in",
        |app| bars::quick_animation(app, QuickAnimation::RotateIn)),
    bind_free!(MotionAnimation, "motion.style_bounce_in", "Quick animation: bounce in",
        |app| bars::quick_animation(app, QuickAnimation::BounceIn)),
    bind_free!(MotionAnimation, "motion.style_blur_in", "Quick animation: blur in",
        |app| bars::quick_animation(app, QuickAnimation::BlurIn)),
    bind_free!(MotionAnimation, "motion.sequence_layers", "Chain the selected layers one after the other",
        |app| {
            edit::styles::sequence_selected(app);
        }),
    bind_free!(MotionKeyframes, "motion.reverse_keys", "Reverse the selected keys", reverse_selected_keys),
    bind_free!(MotionPlayback, "motion.playback_speed", "Change the preview speed", cycle_playback_speed),
    bind_free!(MotionCompositions, "motion.duplicate_composition", "Duplicate the composition",
        duplicate_active_composition),
];

/// Starts a comment at the playhead (MO24), its popover opening over the viewer.
fn comment_at_playhead(app: &mut FrankApp) {
    let at = app.motion_ui.viewer.rect.0.center();
    let layer = edit::selected_nodes(app).into_iter().next();
    super::comments::start_at_playhead(app, None, layer, at);
}

/// The previous or next time a layer starts or ends, before or after the playhead (Ctrl+Alt+Shift+arrow).
fn go_to_layer_edge(app: &mut FrankApp, direction: Direction) {
    let Some(composition) = composition(app) else { return };
    let duration_ms = composition.duration_ms;
    let times: Vec<f32> = composition
        .layers
        .iter()
        .flat_map(|layer| {
            let (start, end) = timeline::rows::bar_span(Some(layer), duration_ms);
            [start, end]
        })
        .collect();
    let slack = composition.frame_ms() * 0.5;
    if let Some(target) = nearest_time(times, app.motion_ui.playhead_ms, slack, direction) {
        super::seek(app, target);
    }
}

/// The time in `times` closest to `playhead_ms` on one side of it, a half frame (`slack`) clear of it.
fn nearest_time(times: Vec<f32>, playhead_ms: f32, slack: f32, direction: Direction) -> Option<f32> {
    let target = match direction {
        Direction::Back => times.into_iter().filter(|time| *time < playhead_ms - slack).fold(f32::NEG_INFINITY, f32::max),
        Direction::Forward => times.into_iter().filter(|time| *time > playhead_ms + slack).fold(f32::INFINITY, f32::min),
    };
    target.is_finite().then_some(target)
}

fn reverse_selected_keys(app: &mut FrankApp) {
    let keys = app.motion_ui.timeline.selected_keys.clone();
    if !keys.is_empty() {
        app.motion_ui.timeline.selected_keys = edit::keys::reverse_keys(app, &keys);
    }
}

/// The preview speeds the key steps through, as the properties panel's Speed row lists them.
const PREVIEW_SPEEDS: [f32; 6] = [0.25, 0.5, 1.0, 2.0, 4.0, -1.0];

/// Gives the composition the next preview speed, back to the first after the last.
fn cycle_playback_speed(app: &mut FrankApp) {
    let Some(speed) = composition(app).map(|composition| composition.speed) else { return };
    let next = PREVIEW_SPEEDS.iter().position(|choice| *choice == speed).map_or(1.0, |at| PREVIEW_SPEEDS[(at + 1) % PREVIEW_SPEEDS.len()]);
    edit::update_composition(app, fc_core::motion::apply::CompositionUpdate { speed: Some(next), ..Default::default() });
}

fn duplicate_active_composition(app: &mut FrankApp) {
    if let Some(id) = composition(app).map(|composition| composition.id()) {
        edit::duplicate_composition(app, id);
    }
}

/// Ctrl+`: opens every property group of the selected layers, or closes them when they are all open (MO9.2.3).
fn expand_all_selected(app: &mut FrankApp) {
    let nodes = edit::selected_nodes(app);
    timeline::groups::toggle_expand_all(&mut app.motion_ui.timeline, &nodes);
}

/// Ctrl+C and Ctrl+V reach egui as `Event::Copy` and `Event::Paste`, never as key presses (egui-winit turns a plain
/// Ctrl+C, X or V into them and drops the key), so the bindings for those keys can't fire. This reads the events
/// while Motion is on: a copy with keys selected copies them (and the event is used up, so Draft's clipboard doesn't
/// copy the layers too); a copy without keys remembers the layers for Ctrl+Alt+V and lets the event through, which
/// also drops the copied keys, so what Ctrl+V pastes is always what was copied last. A paste with copied keys and a
/// layer selected pastes the keys and uses the event up.
// ponytail: a Ctrl+V of text or a picture from another app is shadowed while copied keys wait; Ctrl+C on layers
// clears them.
pub fn take_clipboard_events(app: &mut FrankApp, ctx: &eframe::egui::Context) {
    use eframe::egui::Event;
    let has_copy = ctx.input(|input| input.events.iter().any(|event| matches!(event, Event::Copy)));
    if has_copy {
        if app.motion_ui.timeline.selected_keys.is_empty() {
            edit::copy_keys(app);
            app.motion_ui.key_clipboard = None;
        } else {
            edit::copy_keys(app);
            ctx.input_mut(|input| input.events.retain(|event| !matches!(event, Event::Copy)));
        }
    }
    let has_paste = ctx.input(|input| input.events.iter().any(|event| matches!(event, Event::Paste(_))));
    if has_paste && app.motion_ui.key_clipboard.is_some() && !edit::selected_nodes(app).is_empty() {
        edit::paste_keys(app);
        ctx.input_mut(|input| input.events.retain(|event| !matches!(event, Event::Paste(_))));
    }
}

/// `*`: a marker at the playhead, on the selected layer's bar or else on the ruler (MO13.1.3). Works while playing.
fn add_marker(app: &mut FrankApp) {
    let layer = edit::selected_nodes(app).into_iter().next();
    edit::markers::add_at_playhead(app, layer);
}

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
    if let Some(target) = nearest_time(times, playhead_ms, slack, direction) {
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

/// Q picks the rectangle, and again the next shape: ellipse, polygon, star, line (MO2.2).
fn next_shape_tool(app: &mut FrankApp) {
    let viewer = &mut app.motion_ui.viewer;
    viewer.create_tool = super::create_tools::next_shape(viewer.create_tool);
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

/// The backtick: the timeline fills the window under the toolbar, or goes back to its height. It acts on the panel
/// under the pointer (MO7.6), and the timeline is the only panel that maximizes.
fn toggle_maximized(app: &mut FrankApp) {
    let timeline = &mut app.motion_ui.timeline;
    if timeline.is_maximized || timeline.is_hovered {
        timeline.is_maximized = !timeline.is_maximized;
    }
}

/// How far Ctrl+arrow moves the layer selection: to the next layer alone, or adding it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum LayerStep {
    Select,
    Extend,
}

/// Ctrl+Down and Ctrl+Up select the layer below or above the last selected one; with Shift they add it (MO8.6).
fn select_layer_step(app: &mut FrankApp, step: isize, mode: LayerStep) {
    let Some(composition) = composition(app).cloned() else { return };
    let rows = timeline::rows::current_rows(app, &composition);
    let selected = edit::selected_nodes(app);
    let Some(next) = timeline::select::layer_step(&rows, &selected, step) else { return };
    if mode == LayerStep::Extend {
        if !app.sel.items.contains(&next) {
            app.sel.items.push(next);
        }
        return;
    }
    app.sel.set(next);
    app.motion_ui.timeline.layer_anchor = Some(next);
}

/// Ctrl+Shift+`,` and Ctrl+Alt+`,`: stretch each selected layer so its in or out point is at the playhead (MO8.4.3).
fn stretch_at_playhead(app: &mut FrankApp, end: LayerEnd) {
    let playhead_ms = app.motion_ui.playhead_ms;
    for node in edit::selected_nodes(app) {
        edit::stretch_layer_end(app, node, end, playhead_ms);
    }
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

/// Whether this press of `press` follows another of the same key within the double-press time of the preferences
/// (`double_press_ms`, MO27.1.8): UU and SS.
fn is_double_press(app: &mut FrankApp, press: timeline::RevealPress) -> bool {
    let now = Instant::now();
    let window = std::time::Duration::from_millis(u64::from(crate::prefs::with(|prefs| prefs.double_press_ms)));
    let timeline = &mut app.motion_ui.timeline;
    let is_double =
        matches!(timeline.last_reveal, Some((last, at)) if last == press && now.duration_since(at) < window);
    timeline.last_reveal = if is_double { None } else { Some((press, now)) };
    is_double
}

/// U shows the animated properties; UU, two presses in a row, the modified ones (MO9.2.1).
fn press_u(app: &mut FrankApp) {
    if is_double_press(app, timeline::RevealPress::Animated) {
        reveal_where(app, timeline::rows::modified_properties);
    } else {
        reveal_animated(app);
    }
}

/// S shows only the scale; SS, two presses in a row, the properties of the selected keys (MO9.2.1).
fn press_s(app: &mut FrankApp) {
    if is_double_press(app, timeline::RevealPress::Scale) {
        reveal_selected(app);
    } else {
        reveal(app, &[Property::ScaleX, Property::ScaleY], Reveal::Only);
    }
}

/// UU: shows what `pick` takes of each target layer, and nothing for a layer it takes nothing of.
fn reveal_where(app: &mut FrankApp, pick: fn(Option<&fc_core::motion::composition::TimeLayer>) -> Vec<Property>) {
    let targets = reveal_targets(app);
    let Some(composition) = composition(app).cloned() else { return };
    let revealed = &mut app.motion_ui.timeline.revealed;
    for node in targets {
        let properties = pick(composition.layer(node));
        if properties.is_empty() {
            revealed.remove(&node);
        } else {
            revealed.insert(node, properties);
        }
    }
}

/// SS: on each layer that has selected keys, only the properties those keys are on.
fn reveal_selected(app: &mut FrankApp) {
    let keys = app.motion_ui.timeline.selected_keys.clone();
    if keys.is_empty() {
        app.status = "Select keys in the timeline to show only their properties".into();
        return;
    }
    let mut nodes: Vec<fc_core::Id> = keys.iter().map(|key| key.node).collect();
    nodes.sort_unstable();
    nodes.dedup();
    for node in nodes {
        let of_node: Vec<KeyRef> = keys.iter().filter(|key| key.node == node).copied().collect();
        app.motion_ui.timeline.revealed.insert(node, timeline::rows::properties_of_keys(&of_node));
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

fn open_key_velocity(app: &mut FrankApp) {
    let keys = app.motion_ui.timeline.selected_keys.clone();
    super::velocity_dialog::open(app, &keys);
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

/// Delete: the selected keys, else the selected marker, else the selected layers (they go to the trash).
fn delete_selected_keys(app: &mut FrankApp) {
    let keys = std::mem::take(&mut app.motion_ui.timeline.selected_keys);
    if keys.is_empty()
        && let Some(marker) = app.motion_ui.timeline.markers.selected
    {
        edit::markers::delete(app, marker);
        return;
    }
    if keys.is_empty() {
        let nodes = edit::selected_nodes(app);
        edit::layers::delete_layers(app, &nodes);
        return;
    }
    edit::delete_keys(app, &keys);
}

fn restack_selected(app: &mut FrankApp, stack: Stack) {
    let nodes = edit::selected_nodes(app);
    edit::layers::restack(app, &nodes, stack);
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

/// Enter ends the pen path in progress; otherwise it renames the selected layer.
fn rename_or_finish_pen(app: &mut FrankApp) {
    if !super::create_tools::finish_pen_on_enter(app) {
        layer_columns::begin_rename_selected(app);
    }
}

fn deselect_all(app: &mut FrankApp) {
    // Escape first ends the pen path in progress (as Design's); the next one deselects.
    if super::create_tools::finish_pen_on_escape(app) {
        return;
    }
    // Escape closes an open marker popover first, without a change (as Figma's popovers).
    if timeline::markers::close_popover(app) || super::comments::close(app) {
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
    edit::layers::duplicate_layers(app, &nodes, None);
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

// The bindings' functions are private; the tests of `keys_tests.rs` call them through these.
#[cfg(test)]
pub(super) fn cycle_playback_speed_for_tests(app: &mut FrankApp) {
    cycle_playback_speed(app);
}

#[cfg(test)]
pub(super) fn duplicate_composition_for_tests(app: &mut FrankApp) {
    duplicate_active_composition(app);
}

#[cfg(test)]
pub(super) fn reverse_selected_keys_for_tests(app: &mut FrankApp) {
    reverse_selected_keys(app);
}

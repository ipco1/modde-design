//! The Motion toolbar over the viewer (MO2, pen M-02) and the transport strip right below it (MO5).
//!
//! Toolbar: Select (V), Hand (H), Zoom (Z), Rotate (W) · Rectangle / Ellipse (Q) and Text (Ctrl+T) · Add keys (◆,
//! position, scale, rotation and opacity of the selection at the playhead) and Record (auto-key) · the quick
//! animation menu (fade, slide, scale in and out, stagger) and the quick easing menu for the selected keys.
//! Transport: the time code and fps, go to start, previous frame, play/pause, next frame, go to end, the repeat mode,
//! and the viewer's zoom (Fit, 50 %, 100 %, 200 %).

use super::edit::{self, EasingChoice};
use super::viewer::{self, CreateTool};
use super::{MotionTool, composition};
use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets::{self, IconButtonSize, MenuRowKind};
use eframe::egui::{self, Align2, Popup, Rect, Sense, Ui, Vec2, pos2, vec2};
use fc_core::motion::apply::CompositionUpdate;
use fc_core::motion::composition::{Property, Repeat};
use fc_core::motion::easing::EasingPreset;
use fc_core::motion::styles::{AnimationStyle, Side};

/// Gap between the toolbar and the viewer's top edge (points).
const TOOLBAR_TOP: f32 = 12.0;
const MENU_WIDTH: f32 = 220.0;
/// The viewer zooms the zoom menu offers, besides Fit.
const ZOOMS: [(f32, &str); 3] = [(0.5, "50%"), (1.0, "100%"), (2.0, "200%")];
/// Width of the zoom field under the viewer (points).
const ZOOM_FIELD_WIDTH: f32 = 96.0;

/// The floating toolbar, centred at the top of the viewer.
pub fn toolbar(app: &mut FrankApp, ui: &Ui, viewer: Rect) {
    let at = pos2(viewer.center().x, viewer.top() + TOOLBAR_TOP);
    egui::Area::new(egui::Id::unique("motion-toolbar"))
        .order(egui::Order::Middle)
        .fixed_pos(at)
        .pivot(Align2::CENTER_TOP)
        .show(ui.ctx(), |ui| {
            theme::island_frame().show(ui, |ui| {
                ui.horizontal(|ui| tool_buttons(app, ui));
            });
        });
}

fn tool_buttons(app: &mut FrankApp, ui: &mut Ui) {
    let tool = app.motion_ui.tool;
    let create = app.motion_ui.viewer.create_tool;
    let tools = [
        (MotionTool::Select, Icon::Cursor, "Select and move (V)"),
        (MotionTool::Hand, Icon::Hand, "Hand (H, or hold Space)"),
        (MotionTool::Zoom, Icon::MagnifyingGlassPlus, "Zoom (Z, Alt+click zooms out)"),
        (MotionTool::Rotate, Icon::ArrowClockwise, "Rotate (W)"),
    ];
    for (value, icon, tooltip) in tools {
        let is_active = tool == value && create == CreateTool::None;
        if widgets::tool_button(ui, icon, is_active, false).on_hover_text(tooltip).clicked() {
            set_tool(app, value);
        }
    }
    widgets::vertical_separator(ui, theme::TOOL_BUTTON_SIZE * 0.75);
    let creates = [
        (CreateTool::Rectangle, Icon::Square, "Rectangle (Q)"),
        (CreateTool::Ellipse, Icon::Circle, "Ellipse (Q again)"),
        (CreateTool::Text, Icon::TextT, "Text (Ctrl+T)"),
    ];
    for (value, icon, tooltip) in creates {
        if widgets::tool_button(ui, icon, create == value, false).on_hover_text(tooltip).clicked() {
            app.motion_ui.viewer.create_tool = value;
        }
    }
    widgets::vertical_separator(ui, theme::TOOL_BUTTON_SIZE * 0.75);
    let add_keys = widgets::tool_button(ui, Icon::Diamond, false, false)
        .on_hover_text("Add keys: position, scale, rotation and opacity of the selection at the playhead");
    if add_keys.clicked() {
        add_transform_keys(app);
    }
    let is_recording = app.motion_ui.is_recording;
    let record_tooltip = if is_recording { "Stop recording keys" } else { "Record: every change writes a key" };
    if widgets::tool_button(ui, Icon::Record, is_recording, false).on_hover_text(record_tooltip).clicked() {
        app.motion_ui.is_recording = !is_recording;
    }
    widgets::vertical_separator(ui, theme::TOOL_BUTTON_SIZE * 0.75);
    let quick = widgets::tool_button(ui, Icon::MagicWand, false, true).on_hover_text("Quick animation");
    Popup::menu(&quick).frame(widgets::menu_frame()).width(MENU_WIDTH).show(|ui| quick_animation_rows(app, ui));
    let easing = widgets::tool_button(ui, Icon::Path, false, true).on_hover_text("Easing of the selected keys");
    Popup::menu(&easing).frame(widgets::menu_frame()).width(MENU_WIDTH).show(|ui| {
        let keys = app.motion_ui.timeline.selected_keys.clone();
        easing_rows(app, ui, &keys);
    });
}

/// Picks a toolbar tool (the keys V, H, Z and W too), leaving any create tool.
pub fn set_tool(app: &mut FrankApp, tool: MotionTool) {
    app.motion_ui.tool = tool;
    app.motion_ui.viewer.create_tool = CreateTool::None;
}

/// The ◆ button (MO2.3.2): keys on position, scale, rotation and opacity of the selection at the playhead.
pub fn add_transform_keys(app: &mut FrankApp) {
    let Some(composition) = composition(app).cloned() else { return };
    let nodes = edit::selected_nodes(app);
    if nodes.is_empty() {
        app.status = "Select a layer to add keys to it".into();
        return;
    }
    let time_ms = app.motion_ui.playhead_ms;
    for node in nodes {
        for property in [Property::X, Property::Y, Property::Scale, Property::Rotation, Property::Opacity] {
            if !edit::has_key_at(&composition, node, property, time_ms) {
                edit::toggle_key(app, node, property);
            }
        }
    }
}

fn quick_animation_rows(app: &mut FrankApp, ui: &mut Ui) {
    ui.set_min_width(MENU_WIDTH);
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    widgets::menu_header(ui, "In, from the playhead");
    let entries: [(&str, &[AnimationStyle], Option<Side>); 6] = [
        ("Fade in", &[AnimationStyle::FadeIn], None),
        ("Slide in from below", &[AnimationStyle::FadeIn, AnimationStyle::SlideIn], Some(Side::Bottom)),
        ("Slide in from the left", &[AnimationStyle::FadeIn, AnimationStyle::SlideIn], Some(Side::Left)),
        ("Scale in", &[AnimationStyle::FadeIn, AnimationStyle::ScaleIn], None),
        ("Fade out", &[AnimationStyle::FadeOut], None),
        ("Slide out down", &[AnimationStyle::FadeOut, AnimationStyle::SlideOut], Some(Side::Bottom)),
    ];
    for (index, (label, styles, side)) in entries.iter().enumerate() {
        if index == 4 {
            widgets::menu_separator(ui);
            widgets::menu_header(ui, "Out, ending at the playhead");
        }
        if widgets::menu_row(ui, MenuRowKind::Default, None, label, "").clicked() {
            edit::quick_animate(app, styles, *side);
            ui.close();
        }
    }
    widgets::menu_separator(ui);
    if widgets::menu_row(ui, MenuRowKind::Default, None, "Stagger selected layers", "").clicked() {
        edit::stagger(app, edit::DEFAULT_STAGGER_MS);
        ui.close();
    }
}

/// The easing rows of a key's menu (pen X-07), with After Effects' keys. Returns whether a row was picked.
pub fn easing_rows(app: &mut FrankApp, ui: &mut Ui, keys: &[edit::KeyRef]) -> bool {
    ui.set_min_width(MENU_WIDTH);
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    if keys.is_empty() {
        widgets::menu_header(ui, "Select keys in the timeline first");
        return false;
    }
    let rows = [
        ("Linear", EasingChoice::Linear, ""),
        ("Ease in", EasingChoice::EaseIn, "Shift+F9"),
        ("Ease out", EasingChoice::EaseOut, "Ctrl+Shift+F9"),
        ("Easy ease", EasingChoice::EasyEase, "F9"),
        ("Hold", EasingChoice::Hold, "Ctrl+Alt+H"),
        ("Spring", EasingChoice::Spring(EasingPreset::Spring), ""),
        ("Bouncy spring", EasingChoice::Spring(EasingPreset::SpringBouncy), ""),
    ];
    for (label, choice, shortcut) in rows {
        if widgets::menu_row(ui, MenuRowKind::Default, None, label, shortcut).clicked() {
            edit::set_easing(app, keys, choice);
            ui.close();
            return true;
        }
    }
    if saved_easing_rows(app, ui, keys) || length_rows(app, ui, keys) {
        ui.close();
        return true;
    }
    widgets::menu_separator(ui);
    if widgets::menu_row(ui, MenuRowKind::Default, None, "Custom…", "Ctrl+Alt+K").clicked() {
        open_custom_easing(app, keys);
        ui.close();
        return true;
    }
    if widgets::menu_row(ui, MenuRowKind::Default, None, "Save as easing…", "").clicked() {
        edit::save_easing(app, keys);
        ui.close();
        return true;
    }
    false
}

/// The project's easing variables (MO11.6, pen `Submenu/Easing/Saved`): a click binds the keys' segments to one.
fn saved_easing_rows(app: &mut FrankApp, ui: &mut Ui, keys: &[edit::KeyRef]) -> bool {
    let palette = crate::design::variables::palette(app);
    let mut names = edit::timing_variables(&palette, fc_core::variables::VariableKind::Easing);
    if names.is_empty() {
        return false;
    }
    names.sort();
    let bound = edit::bound_easing(app, keys);
    widgets::menu_separator(ui);
    widgets::menu_header(ui, "Saved easings");
    for name in names {
        let kind = if bound.as_deref() == Some(name.as_str()) { MenuRowKind::Checked } else { MenuRowKind::Default };
        if widgets::menu_row(ui, kind, Some(Icon::BezierCurve), &name, "").clicked() {
            edit::bind_easing(app, keys, &name);
            return true;
        }
    }
    false
}

/// The project's duration variables as the keys' segment length (MO16.3, pen `Submenu/Length`), and Detach.
fn length_rows(app: &mut FrankApp, ui: &mut Ui, keys: &[edit::KeyRef]) -> bool {
    let palette = crate::design::variables::palette(app);
    let mut names = edit::timing_variables(&palette, fc_core::variables::VariableKind::Duration);
    if names.is_empty() {
        return false;
    }
    names.sort();
    let bound = edit::bound_length(app, keys);
    widgets::menu_separator(ui);
    widgets::menu_header(ui, "Length");
    for name in names {
        let kind = if bound.as_deref() == Some(name.as_str()) { MenuRowKind::Checked } else { MenuRowKind::Default };
        let shortcut = edit::duration_label(&palette, &name);
        if widgets::menu_row(ui, kind, Some(Icon::Timer), &name, &shortcut).clicked() {
            edit::bind_length(app, keys, Some(&name));
            return true;
        }
    }
    let can_detach = bound.is_some();
    if can_detach && widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::LinkBreak), "Detach length", "").clicked() {
        edit::bind_length(app, keys, None);
        return true;
    }
    false
}

/// Ctrl+Alt+K and "Custom…": the curve window for `keys`, starting from CSS `ease-in-out`.
pub fn open_custom_easing(app: &mut FrankApp, keys: &[edit::KeyRef]) {
    if keys.is_empty() {
        return;
    }
    app.motion_ui.custom_easing = Some(edit::CustomEasing { keys: keys.to_vec(), curve: [0.42, 0.0, 0.58, 1.0] });
}

/// The strip under the viewer.
pub fn transport(app: &mut FrankApp, ui: &mut Ui) {
    let rect = ui.max_rect();
    ui.painter().rect_filled(rect, 0.0, theme::bg_panel());
    ui.painter().hline(rect.x_range(), rect.top(), egui::Stroke::new(1.0, theme::border()));
    let Some(composition) = composition(app).cloned() else { return };
    let inner = rect.shrink2(vec2(12.0, 4.0));
    let mut left = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(egui::Align::Center)));
    let code = timecode(app.motion_ui.playhead_ms, composition.fps);
    left.label(egui::RichText::new(code).font(theme::mono(theme::UI_MD)).color(theme::text_primary()));
    left.label(egui::RichText::new(format!("{} fps", composition.fps)).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
    let center_width = 7.0 * (theme::ICON_BUTTON_SIZE + 8.0);
    let center_rect = Rect::from_center_size(inner.center(), vec2(center_width, inner.height()));
    let mut center = ui.new_child(egui::UiBuilder::new().max_rect(center_rect).layout(egui::Layout::left_to_right(egui::Align::Center)));
    transport_buttons(app, &mut center, composition.repeat);
    let mut right = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::right_to_left(egui::Align::Center)));
    zoom_field(app, &mut right);
}

fn transport_buttons(app: &mut FrankApp, ui: &mut Ui, repeat: Repeat) {
    let size = IconButtonSize::Small;
    if widgets::icon_button(ui, Icon::SkipBack, size, false, "Go to start (Home)").clicked() {
        super::seek(app, 0.0);
    }
    if widgets::icon_button(ui, Icon::CaretLeft, size, false, "Previous frame (Page Up)").clicked() {
        super::step_frames(app, -1.0);
    }
    let is_playing = app.motion_ui.playback.is_some();
    let (icon, tooltip) = if is_playing { (Icon::Pause, "Pause (Space)") } else { (Icon::Play, "Play (Space)") };
    if widgets::icon_button(ui, icon, size, is_playing, tooltip).clicked() {
        super::toggle_playback(app);
    }
    if widgets::icon_button(ui, Icon::CaretRight, size, false, "Next frame (Page Down)").clicked() {
        super::step_frames(app, 1.0);
    }
    if widgets::icon_button(ui, Icon::SkipForward, size, false, "Go to end (End)").clicked() {
        let end = composition(app).map_or(0.0, |composition| composition.duration_ms);
        super::seek(app, end);
    }
    let (repeat_icon, repeat_tooltip, next) = match repeat {
        Repeat::Loop => (Icon::Repeat, "Repeat: loop (click for ping-pong)", Repeat::PingPong),
        Repeat::PingPong => (Icon::ArrowsLeftRight, "Repeat: ping-pong (click to play once)", Repeat::Once),
        Repeat::Once => (Icon::RepeatOnce, "Repeat: once (click to loop)", Repeat::Loop),
    };
    if widgets::icon_button(ui, repeat_icon, size, repeat != Repeat::Once, repeat_tooltip).clicked() {
        edit::update_composition(app, CompositionUpdate { repeat: Some(next), ..Default::default() });
    }
}

/// "Fit" or the zoom, with a menu of zooms (MO4.3).
fn zoom_field(app: &mut FrankApp, ui: &mut Ui) {
    let zoom = app.motion_ui.viewer.cam.zoom;
    let label = format!("{}%", (zoom * 100.0).round());
    let (rect, response) = ui.allocate_exact_size(vec2(ZOOM_FIELD_WIDTH, theme::FIELD_HEIGHT), Sense::click());
    let response = response.on_hover_text("Viewer zoom (. and , zoom, / is 100 %, Shift+/ fits)");
    let painter = ui.painter();
    painter.rect_filled(rect, theme::RADIUS_MD, theme::bg_input());
    painter.text(pos2(rect.left() + 8.0, rect.center().y), Align2::LEFT_CENTER, label, theme::regular(theme::UI_SM), theme::text_primary());
    let caret = Rect::from_center_size(pos2(rect.right() - 12.0, rect.center().y), Vec2::splat(12.0));
    icons::paint(painter, caret, Icon::CaretDown, theme::icon_secondary());
    Popup::menu(&response).frame(widgets::menu_frame()).width(MENU_WIDTH).show(|ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        if widgets::menu_row(ui, MenuRowKind::Default, None, "Fit", "Shift+/").clicked() {
            app.motion_ui.viewer.fit_requested = true;
            ui.close();
        }
        for (value, text) in ZOOMS {
            let shortcut = if value == 1.0 { "/" } else { "" };
            if widgets::menu_row(ui, MenuRowKind::Default, None, text, shortcut).clicked() {
                viewer::zoom_to(app, value);
                ui.close();
            }
        }
    });
}

/// After Effects' time code `H:MM:SS:FF` (pen: `0:00:01:12`).
pub fn timecode(time_ms: f32, fps: f32) -> String {
    let frames_total = (time_ms * fps / 1_000.0).round().max(0.0) as u64;
    let fps_whole = fps.round().max(1.0) as u64;
    let frames = frames_total % fps_whole;
    let seconds_total = frames_total / fps_whole;
    let seconds = seconds_total % 60;
    let minutes = (seconds_total / 60) % 60;
    let hours = seconds_total / 3_600;
    format!("{hours}:{minutes:02}:{seconds:02}:{frames:02}")
}

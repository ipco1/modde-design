//! The Motion toolbar over the viewer (MO2, pen M-02) and the transport strip right below it (MO5).
//!
//! Toolbar (pen `Toolbar/Motion`): Select (V), Hand (H), Zoom (Z), Rotate (W), Anchor point (Y) · the Shapes group
//! (Rectangle, Ellipse, Polygon, Star, Line: Q picks the next), the Pen group (G) and Text (Ctrl+T) · Add keys (◆,
//! position, scale, rotation and opacity of the selection at the playhead) and Record (auto-key) · the quick
//! animation menu (fade, slide, scale in and out, stagger) and the quick easing menu for the selected keys.
//! A group is one wide button with a caret, as Design's (`design/flyouts.rs`): it shows the tool last picked from it
//! and picks it on a click; the caret, or a click on the button while its tool is on, opens the group's menu.
//! Transport (pen `Viewport/Transport`): the time code (click it or press Alt+Shift+J to type a time to go to,
//! MO5.3) and fps on the left; go to start, previous frame, play/pause, next frame, go to end and the repeat mode in
//! the middle; the viewer's zoom (Fit, 50 %, 100 %, 200 %) on the right.
//!
//! Every key a tooltip or a menu row names is read from the shortcut set in use (`shortcuts::hint`, MO27.1.9), so a
//! rebound key is what the screen says.

use super::edit::styles::{self, Direction, QuickStyle, StyleKind};
use super::edit::{self, EasingChoice};
use super::viewer::{self, CreateTool};
use super::{MotionTool, composition};
use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::shortcuts::{hint, with_hint};
use crate::theme;
use crate::widgets::{self, IconButtonSize, MenuRowKind};
use eframe::egui::{self, Align2, Id, Popup, PopupCloseBehavior, Rect, RectAlign, Sense, Stroke, Ui, Vec2, pos2, vec2};
use fc_core::motion::apply::CompositionUpdate;
use fc_core::motion::composition::{Property, Repeat};
use fc_core::motion::easing::EasingPreset;
use fc_core::motion::velocity::HandleMode;
use fc_core::motion::styles::Side;

/// Gap between the toolbar and the viewer's top edge (points).
const TOOLBAR_TOP: f32 = 12.0;
const MENU_WIDTH: f32 = 220.0;
/// The viewer zooms the zoom menu offers, besides Fit.
const ZOOMS: [(f32, &str); 3] = [(0.5, "50%"), (1.0, "100%"), (2.0, "200%")];
/// Width of the zoom field under the viewer (points), as the pen's `Fit` select.
const ZOOM_FIELD_WIDTH: f32 = 84.0;
/// The transport's middle: five buttons (the play button is 32), the repeat button and a hairline, 4 apart.
const TRANSPORT_CENTER_WIDTH: f32 = 177.0;
/// The hairline between the toolbar's groups and the one in the transport (pen `Separator`: 20 and 16 tall).
const BAR_SEPARATOR_HEIGHT: f32 = 20.0;
const TRANSPORT_SEPARATOR_HEIGHT: f32 = 16.0;
/// A toolbar button that opens a flyout: the tool's 32 and the caret's 12 (pen `ToolButton`, flyout).
const GROUP_WIDTH: f32 = 44.0;
/// The caret's side of a group button: a click there opens the menu (points from the right edge).
const CARET_ZONE: f32 = 16.0;
/// Room between a group's button and its menu.
const GROUP_MENU_GAP: f32 = 12.0;
/// Width of the field that takes a typed time (points): room for `0:00:01:12` and a sign.
const TIME_FIELD_WIDTH: f32 = 104.0;

/// The time code's typed-time field (MO5.3): closed until a click on the time code or Alt+Shift+J.
#[derive(Default)]
pub struct TimeEntry {
    text: String,
    is_open: bool,
    /// The field was just opened: give it the keyboard and select what it holds.
    wants_focus: bool,
    /// Why the last text wasn't a time.
    error: Option<String>,
}

#[cfg(test)]
impl TimeEntry {
    /// Whether the field is open.
    pub fn is_open(&self) -> bool {
        self.is_open
    }

    /// Why the last text typed wasn't a time.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
}

/// The quick animations that have a shortcut of their own to assign (Settings › Keyboard shortcuts): the wand menu's
/// styles, each with the direction and side it runs with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuickAnimation {
    FadeIn,
    SlideInBelow,
    SlideInLeft,
    ScaleIn,
    FadeOut,
    SlideOutDown,
    RotateIn,
    BounceIn,
    BlurIn,
}

impl QuickAnimation {
    /// The shortcut id (`keys.rs`) that runs it.
    pub fn shortcut_id(self) -> &'static str {
        match self {
            QuickAnimation::FadeIn => "motion.style_fade_in",
            QuickAnimation::SlideInBelow => "motion.style_slide_in_below",
            QuickAnimation::SlideInLeft => "motion.style_slide_in_left",
            QuickAnimation::ScaleIn => "motion.style_scale_in",
            QuickAnimation::FadeOut => "motion.style_fade_out",
            QuickAnimation::SlideOutDown => "motion.style_slide_out_down",
            QuickAnimation::RotateIn => "motion.style_rotate_in",
            QuickAnimation::BounceIn => "motion.style_bounce_in",
            QuickAnimation::BlurIn => "motion.style_blur_in",
        }
    }

    /// The style the shortcut applies: a fade goes along with a slide and a scale, as the wand menu's default.
    fn style(self) -> QuickStyle {
        let base = QuickStyle::default();
        match self {
            QuickAnimation::FadeIn => base,
            QuickAnimation::SlideInBelow => QuickStyle { kind: StyleKind::Slide, side: Side::Bottom, ..base },
            QuickAnimation::SlideInLeft => QuickStyle { kind: StyleKind::Slide, side: Side::Left, ..base },
            QuickAnimation::ScaleIn => QuickStyle { kind: StyleKind::Scale, ..base },
            QuickAnimation::FadeOut => QuickStyle { direction: Direction::Out, ..base },
            QuickAnimation::SlideOutDown => {
                QuickStyle { kind: StyleKind::Slide, direction: Direction::Out, side: Side::Bottom, ..base }
            }
            QuickAnimation::RotateIn => QuickStyle { kind: StyleKind::Rotate, ..base },
            QuickAnimation::BounceIn => QuickStyle { kind: StyleKind::Bounce, ..base },
            QuickAnimation::BlurIn => QuickStyle { kind: StyleKind::Blur, ..base },
        }
    }

    /// The quick animation that `style` is, when one of the shortcuts runs it: the key the wand menu's row shows.
    pub fn of(style: &QuickStyle) -> Option<QuickAnimation> {
        let all = [
            QuickAnimation::FadeIn,
            QuickAnimation::SlideInBelow,
            QuickAnimation::SlideInLeft,
            QuickAnimation::ScaleIn,
            QuickAnimation::FadeOut,
            QuickAnimation::SlideOutDown,
            QuickAnimation::RotateIn,
            QuickAnimation::BounceIn,
            QuickAnimation::BlurIn,
        ];
        let same = |other: QuickStyle| {
            other.kind == style.kind
                && other.direction == style.direction
                && (other.kind != StyleKind::Slide || other.side == style.side)
        };
        all.into_iter().find(|animation| same(animation.style()))
    }
}

/// Applies a quick animation to the selected layers, from or to the playhead (its shortcut).
pub fn quick_animation(app: &mut FrankApp, animation: QuickAnimation) {
    styles::apply(app, &animation.style());
}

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
    ui.spacing_mut().item_spacing.x = 4.0;
    let tool = app.motion_ui.tool;
    let create = app.motion_ui.viewer.create_tool;
    let hand_hold = hint("motion.hand_hold");
    let hand_tooltip = match (hint("motion.tool_hand"), hand_hold.is_empty()) {
        (keys, true) if keys.is_empty() => "Hand".to_owned(),
        (keys, true) => format!("Hand ({keys})"),
        (keys, false) if keys.is_empty() => format!("Hand (hold {hand_hold})"),
        (keys, false) => format!("Hand ({keys}, or hold {hand_hold})"),
    };
    let tools = [
        (MotionTool::Select, Icon::Cursor, with_hint("Select and move", "motion.tool_select")),
        (MotionTool::Hand, Icon::Hand, hand_tooltip),
        (MotionTool::Zoom, Icon::MagnifyingGlassPlus, with_hint("Zoom, Alt+click zooms out", "motion.tool_zoom")),
        (MotionTool::Rotate, Icon::ArrowClockwise, with_hint("Rotate", "motion.tool_rotate")),
        (
            MotionTool::Anchor,
            Icon::CrosshairSimple,
            with_hint("Anchor point: moves the pivot, not the layer", "motion.tool_anchor"),
        ),
    ];
    for (value, icon, tooltip) in tools {
        let is_active = tool == value && create == CreateTool::None;
        if widgets::tool_button(ui, icon, is_active, false).on_hover_text(tooltip).clicked() {
            set_tool(app, value);
        }
    }
    bar_separator(ui);
    // ponytail: the kit's Motion toolbar (`MbAyr`) has one Rectangle group and a Pen group; the Polygon, Star and
    // Line tools in the Shapes group (the kit's rectangle ▾) and the Anchor tool (Phosphor `crosshair-simple`) are
    // mine, after Design's toolbar.
    group_button(app, ui, &SHAPES);
    group_button(app, ui, &PEN);
    let text = widgets::tool_button(ui, Icon::TextT, create == CreateTool::Text, false)
        .on_hover_text(with_hint("Text", "motion.tool_text"));
    if text.clicked() {
        app.motion_ui.viewer.create_tool = CreateTool::Text;
    }
    bar_separator(ui);
    let add_keys_tooltip = "Add keys: position, scale, rotation and opacity of the selection at the playhead";
    let add_keys = widgets::tool_button(ui, Icon::Diamond, false, false)
        .on_hover_text(with_hint(add_keys_tooltip, "motion.add_keys"));
    if add_keys.clicked() {
        add_transform_keys(app);
    }
    let is_recording = app.motion_ui.is_recording;
    let record_name = if is_recording { "Stop recording keys" } else { "Record: every change writes a key" };
    let record_tooltip = with_hint(record_name, "motion.auto_key");
    if widgets::tool_button(ui, Icon::Record, is_recording, false).on_hover_text(record_tooltip).clicked() {
        app.motion_ui.is_recording = !is_recording;
    }
    // ponytail: the kit's keyframe tools (Add keys, Record) have no pen; the Motion pen (MO2.3.4) is a tool button
    // after them with Phosphor `bezier-curve`.
    let pen_tooltip = "Motion pen: click points to draw the selected layer's position path, drag to bend, double-click to finish";
    let is_pen = create == CreateTool::MotionPath;
    if widgets::tool_button(ui, Icon::BezierCurve, is_pen, false)
        .on_hover_text(with_hint(pen_tooltip, "motion.tool_motion_pen"))
        .clicked()
    {
        super::motion_pen::start(app);
    }
    bar_separator(ui);
    let quick = menu_button(ui, Icon::MagicWand, "Quick animation");
    Popup::menu(&quick).frame(widgets::menu_frame()).width(MENU_WIDTH).show(|ui| quick_animation_rows(app, ui));
    let easing = menu_button(ui, Icon::Path, "Easing of the selected keys");
    Popup::menu(&easing).frame(widgets::menu_frame()).width(MENU_WIDTH).show(|ui| {
        let keys = app.motion_ui.timeline.selected_keys.clone();
        easing_rows(app, ui, &keys);
    });
    // ponytail: the quick view options (MO2.5) are a menu button after the easing menu; the kit has no such menu.
    let view = menu_button(ui, Icon::Eye, "View options: onion skin, motion paths, snapping, safe areas, grid, rulers");
    super::view_aids::view_popup(app, &view);
}

/// The hairline between the toolbar's groups (pen `Separator`: 1 × 20).
fn bar_separator(ui: &mut Ui) {
    bar_separator_of(ui, BAR_SEPARATOR_HEIGHT);
}

/// A 1 point hairline `height` tall in a bar.
fn bar_separator_of(ui: &mut Ui, height: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(1.0, height), Sense::hover());
    ui.painter().vline(rect.center().x, rect.y_range(), Stroke::new(1.0, theme::border()));
}

/// A wide toolbar button for a menu the caller shows with `Popup::menu(&response)`: the icon and a caret.
fn menu_button(ui: &mut Ui, icon: Icon, tooltip: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(GROUP_WIDTH, theme::TOOL_BUTTON_SIZE), Sense::click());
    let is_open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&response));
    widgets::paint_flyout_tool_button(ui, rect, &response, icon, false, is_open);
    response.on_hover_text(tooltip)
}

/// One tool of a toolbar group: the icon its button and row show, the row's name and the shortcut whose key the
/// row names (empty when the tool has none of its own).
struct GroupTool {
    tool: CreateTool,
    icon: Icon,
    name: &'static str,
    shortcut_id: &'static str,
}

/// A toolbar group: its name (the remembered pick's key) and its tools.
struct ToolGroup {
    name: &'static str,
    tools: &'static [GroupTool],
}

const SHAPES: ToolGroup = ToolGroup {
    name: "Shapes",
    tools: &[
        GroupTool { tool: CreateTool::Rectangle, icon: Icon::Square, name: "Rectangle", shortcut_id: "motion.tool_shape" },
        GroupTool { tool: CreateTool::Ellipse, icon: Icon::Circle, name: "Ellipse", shortcut_id: "" },
        GroupTool { tool: CreateTool::Polygon, icon: Icon::Polygon, name: "Polygon", shortcut_id: "" },
        GroupTool { tool: CreateTool::Star, icon: Icon::Star, name: "Star", shortcut_id: "" },
        GroupTool { tool: CreateTool::Line, icon: Icon::LineSegment, name: "Line", shortcut_id: "" },
    ],
};
const PEN: ToolGroup = ToolGroup {
    name: "Pen",
    tools: &[GroupTool { tool: CreateTool::Pen, icon: Icon::PenNib, name: "Pen", shortcut_id: "motion.tool_pen" }],
};

impl ToolGroup {
    fn entry(&self, tool: CreateTool) -> Option<&GroupTool> {
        self.tools.iter().find(|entry| entry.tool == tool)
    }

    fn remembered_id(&self) -> Id {
        Id::unique("fc-motion-group").with(self.name)
    }
}

/// What hovering a tool's button says: its name and key, and how it is used.
fn tool_tooltip(entry: &GroupTool) -> String {
    let next_shape = hint("motion.tool_shape");
    match entry.tool {
        CreateTool::Rectangle => with_hint("Rectangle", "motion.tool_shape"),
        CreateTool::Ellipse | CreateTool::Polygon | CreateTool::Star => format!("{} ({next_shape} again)", entry.name),
        CreateTool::Line => format!("Line ({next_shape} again): drag from one end to the other"),
        CreateTool::Pen => {
            with_hint("Pen: click points, click the first to close, double-click to end", "motion.tool_pen")
        }
        CreateTool::Text | CreateTool::MotionPath | CreateTool::None => entry.name.to_owned(),
    }
}

/// One group's button and its menu: the button shows the group's tool in use, else the one picked last, else the
/// first; a click picks it, and the caret (or a click while it is on) opens the menu of every tool in the group.
fn group_button(app: &mut FrankApp, ui: &mut Ui, group: &'static ToolGroup) {
    let ctx = ui.ctx().clone();
    let create = app.motion_ui.viewer.create_tool;
    let remembered: Option<CreateTool> = ctx.data(|data| data.get_temp(group.remembered_id()));
    let shown = [Some(create), remembered].into_iter().flatten().find_map(|tool| group.entry(tool));
    let Some(shown) = shown.or_else(|| group.tools.first()) else { return };
    let is_active = create == shown.tool;
    let (rect, response) = ui.allocate_exact_size(vec2(GROUP_WIDTH, theme::TOOL_BUTTON_SIZE), Sense::click());
    let popup_id = response.id.with("menu");
    let is_open = Popup::is_id_open(&ctx, popup_id);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, is_active, group.name));
    widgets::paint_flyout_tool_button(ui, rect, &response, shown.icon, is_active, is_open);
    let response = response.on_hover_text(tool_tooltip(shown));
    let opens_flyout = response.interact_pointer_pos().is_none_or(|pos| pos.x > rect.right() - CARET_ZONE);
    let wants_menu = response.clicked() && (opens_flyout || is_active);
    if response.clicked() && !wants_menu {
        pick_group_tool(app, &ctx, group, shown.tool);
    }
    let toggle = wants_menu.then_some(egui::SetOpenCommand::Toggle);
    Popup::from_response(&response)
        .id(popup_id)
        .open_memory(toggle)
        .kind(egui::PopupKind::Menu)
        .layout(egui::Layout::top_down_justified(egui::Align::Min))
        .align(RectAlign::BOTTOM_START)
        .gap(GROUP_MENU_GAP)
        .close_behavior(PopupCloseBehavior::CloseOnClick)
        .style(widgets::overlay::menu_style())
        .frame(widgets::overlay::menu_frame())
        .width(MENU_WIDTH)
        .show(|ui| group_menu(app, ui, group));
}

fn pick_group_tool(app: &mut FrankApp, ctx: &egui::Context, group: &ToolGroup, tool: CreateTool) {
    ctx.data_mut(|data| data.insert_temp(group.remembered_id(), tool));
    app.motion_ui.viewer.create_tool = tool;
}

fn group_menu(app: &mut FrankApp, ui: &mut Ui, group: &ToolGroup) {
    ui.set_min_width(MENU_WIDTH - 16.0);
    for entry in group.tools {
        let kind = if app.motion_ui.viewer.create_tool == entry.tool { MenuRowKind::Checked } else { MenuRowKind::Default };
        let shortcut = if entry.shortcut_id.is_empty() { String::new() } else { hint(entry.shortcut_id) };
        if widgets::menu_row(ui, kind, Some(entry.icon), entry.name, &shortcut).clicked() {
            pick_group_tool(app, &ui.ctx().clone(), group, entry.tool);
        }
    }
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
        for property in [Property::X, Property::Y, Property::ScaleX, Property::ScaleY, Property::Rotation, Property::Opacity] {
            if !edit::has_key_at(&composition, node, property, time_ms) {
                edit::toggle_key(app, node, property);
            }
        }
    }
}

fn quick_animation_rows(app: &mut FrankApp, ui: &mut Ui) {
    ui.set_min_width(MENU_WIDTH);
    super::style_menu::rows(app, ui);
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
        ("Ease in", EasingChoice::EaseIn, "motion.easy_ease_in"),
        ("Ease out", EasingChoice::EaseOut, "motion.easy_ease_out"),
        ("Easy ease", EasingChoice::EasyEase, "motion.easy_ease"),
        ("Hold", EasingChoice::Hold, "motion.hold"),
        ("Spring", EasingChoice::Spring(EasingPreset::Spring), ""),
        ("Bouncy spring", EasingChoice::Spring(EasingPreset::SpringBouncy), ""),
    ];
    for (label, choice, shortcut_id) in rows {
        let shortcut = if shortcut_id.is_empty() { String::new() } else { hint(shortcut_id) };
        if widgets::menu_row(ui, MenuRowKind::Default, None, label, &shortcut).clicked() {
            edit::set_easing(app, keys, choice);
            ui.close();
            return true;
        }
    }
    if super::timing::saved_easing_rows(app, ui, keys) {
        ui.close();
        return true;
    }
    widgets::menu_separator(ui);
    let custom_keys = hint("motion.custom_easing");
    if widgets::menu_row(ui, MenuRowKind::Default, None, "Custom…", &custom_keys).clicked() {
        open_custom_easing(app, keys);
        ui.close();
        return true;
    }
    let velocity_keys = hint("motion.key_velocity");
    if widgets::menu_row(ui, MenuRowKind::Default, None, "Keyframe velocity…", &velocity_keys).clicked() {
        super::velocity_dialog::open(app, keys);
        ui.close();
        return true;
    }
    for (label, mode) in [("Join handles", HandleMode::Joined), ("Break handles", HandleMode::Broken)] {
        if widgets::menu_row(ui, MenuRowKind::Default, None, label, "").clicked() {
            edit::keys::set_handle_mode(app, keys, mode);
            ui.close();
            return true;
        }
    }
    if widgets::menu_row(ui, MenuRowKind::Default, None, "Copy as CSS", "").clicked() {
        edit::keys::copy_css(app, ui.ctx(), keys);
        ui.close();
        return true;
    }
    if widgets::menu_row(ui, MenuRowKind::Default, None, "Reverse keys", "").clicked() {
        let reversed = edit::keys::reverse_keys(app, keys);
        app.motion_ui.timeline.selected_keys = reversed;
        ui.close();
        return true;
    }
    if widgets::menu_row(ui, MenuRowKind::Default, None, "Save as easing…", "").clicked() {
        super::timing::save_easing(app, keys);
        ui.close();
        return true;
    }
    if super::timing::length_rows(app, ui, keys) {
        ui.close();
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
    let mut left =
        ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(egui::Align::Center)));
    time_field(app, &mut left, composition.fps);
    left.label(
        egui::RichText::new(format!("{} fps", composition.fps))
            .font(theme::regular(theme::UI_SM))
            .color(theme::text_secondary()),
    );
    let center_rect = Rect::from_center_size(inner.center(), vec2(TRANSPORT_CENTER_WIDTH, inner.height()));
    let mut center = ui.new_child(
        egui::UiBuilder::new().max_rect(center_rect).layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    transport_buttons(app, &mut center, composition.repeat);
    let mut right =
        ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::right_to_left(egui::Align::Center)));
    zoom_field(app, &mut right);
    super::view_aids::resolution_field(app, &mut right);
}

/// Go to start, previous frame, play or pause, next frame, go to end, then the repeat mode after a hairline (pen
/// `Viewport/Transport`). The repeat button is off for "once" and the accent for loop and ping-pong.
fn transport_buttons(app: &mut FrankApp, ui: &mut Ui, repeat: Repeat) {
    ui.spacing_mut().item_spacing.x = 4.0;
    let size = IconButtonSize::Small;
    if widgets::icon_button(ui, Icon::SkipBack, size, false, &with_hint("Go to start", "motion.go_to_start")).clicked()
    {
        super::seek(app, 0.0);
    }
    let previous = with_hint("Previous frame", "motion.previous_frame");
    if widgets::icon_button(ui, Icon::ArrowLineLeft, size, false, &previous).clicked() {
        super::step_frames(app, -1.0);
    }
    // ponytail: the pen's play button is the filled Phosphor `play-fill`; only the regular weight is vendored.
    let is_playing = app.motion_ui.playback.is_some();
    let (icon, name) = if is_playing { (Icon::Pause, "Pause") } else { (Icon::Play, "Play") };
    if widgets::icon_button(ui, icon, IconButtonSize::Large, false, &with_hint(name, "motion.play_pause")).clicked() {
        super::toggle_playback(app);
    }
    let next = with_hint("Next frame", "motion.next_frame");
    if widgets::icon_button(ui, Icon::ArrowLineRight, size, false, &next).clicked() {
        super::step_frames(app, 1.0);
    }
    if widgets::icon_button(ui, Icon::SkipForward, size, false, &with_hint("Go to end", "motion.go_to_end")).clicked() {
        let end = composition(app).map_or(0.0, |composition| composition.duration_ms);
        super::seek(app, end);
    }
    bar_separator_of(ui, TRANSPORT_SEPARATOR_HEIGHT);
    let (repeat_icon, repeat_tooltip, next) = match repeat {
        Repeat::Loop => (Icon::Repeat, "Repeat: loop (click for ping-pong)", Repeat::PingPong),
        Repeat::PingPong => (Icon::ArrowsLeftRight, "Repeat: ping-pong (click to play once)", Repeat::Once),
        Repeat::Once => (Icon::RepeatOnce, "Repeat: once (click to loop)", Repeat::Loop),
    };
    if widgets::icon_button(
        ui,
        repeat_icon,
        size,
        repeat != Repeat::Once,
        &with_hint(repeat_tooltip, "motion.repeat_mode"),
    )
    .clicked()
    {
        edit::update_composition(app, CompositionUpdate { repeat: Some(next), ..Default::default() });
    }
}

/// The repeat mode's shortcut: loop, then ping-pong, then once (the transport button's order).
pub fn cycle_repeat(app: &mut FrankApp) {
    let Some(repeat) = composition(app).map(|composition| composition.repeat) else { return };
    let next = match repeat {
        Repeat::Loop => Repeat::PingPong,
        Repeat::PingPong => Repeat::Once,
        Repeat::Once => Repeat::Loop,
    };
    edit::update_composition(app, CompositionUpdate { repeat: Some(next), ..Default::default() });
}

/// "Fit" or the zoom, with a menu of zooms (MO4.3).
fn zoom_field(app: &mut FrankApp, ui: &mut Ui) {
    let zoom = app.motion_ui.viewer.cam.zoom;
    let label = format!("{}%", (zoom * 100.0).round());
    let (rect, response) = ui.allocate_exact_size(vec2(ZOOM_FIELD_WIDTH, theme::FIELD_HEIGHT), Sense::click());
    let zoom_hint = format!(
        "Viewer zoom ({} and {} zoom, {} is 100 %, {} fits)",
        hint("motion.viewer_zoom_in"),
        hint("motion.viewer_zoom_out"),
        hint("motion.viewer_zoom_100"),
        hint("motion.viewer_fit"),
    );
    let response = response.on_hover_text(zoom_hint);
    let painter = ui.painter();
    painter.rect_filled(rect, theme::RADIUS_SM, theme::bg_input());
    painter.text(
        pos2(rect.left() + 8.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        theme::regular(theme::UI_SM),
        theme::text_primary(),
    );
    let caret = Rect::from_center_size(pos2(rect.right() - 12.0, rect.center().y), Vec2::splat(16.0));
    icons::paint(painter, caret, Icon::CaretDown, theme::icon_secondary());
    Popup::menu(&response).frame(widgets::menu_frame()).width(MENU_WIDTH).show(|ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        if widgets::menu_row(ui, MenuRowKind::Default, None, "Fit", &hint("motion.viewer_fit")).clicked() {
            app.motion_ui.viewer.fit_requested = true;
            ui.close();
        }
        for (value, text) in ZOOMS {
            let shortcut = if value == 1.0 { hint("motion.viewer_zoom_100") } else { String::new() };
            if widgets::menu_row(ui, MenuRowKind::Default, None, text, &shortcut).clicked() {
                viewer::zoom_to(app, value);
                ui.close();
            }
        }
    });
}

/// `time_ms` as the user's time units show it (Settings › Motion › Time units, MO27.2).
pub fn time_label(time_ms: f32, fps: f32) -> String {
    fc_core::motion::time_entry::format_time(time_ms, fps, crate::prefs::time_units())
}

/// The playhead's time in the transport: a click (or Alt+Shift+J) turns it into a field that takes a time, absolute
/// or relative to the playhead, and goes there on Enter (MO5.3).
// ponytail: the click-to-edit field is a plain text edit in the time code's mono font, with the reason of a refused
// text in red beside it: my layout, not the kit's (the pen file wasn't opened for this).
fn time_field(app: &mut FrankApp, ui: &mut Ui, fps: f32) {
    if app.motion_ui.time_entry.is_open {
        typed_time_field(app, ui);
        return;
    }
    let code = time_label(app.motion_ui.playhead_ms, fps);
    let label =
        egui::Label::new(egui::RichText::new(code).font(theme::mono(theme::UI_MD)).color(theme::text_primary()));
    let response = ui.add(label.sense(Sense::click()));
    let tooltip = with_hint("Click to type a time to go to, or +10 / -0.5s from here", "motion.go_to_time");
    if response.on_hover_text(tooltip).on_hover_cursor(egui::CursorIcon::Text).clicked() {
        open_time_entry(app);
    }
}

/// Alt+Shift+J: opens the time field with the playhead's time selected.
pub fn open_time_entry(app: &mut FrankApp) {
    let Some(fps) = composition(app).map(|composition| composition.fps) else { return };
    let text = time_label(app.motion_ui.playhead_ms, fps);
    app.motion_ui.time_entry = TimeEntry { text, is_open: true, wants_focus: true, error: None };
}

/// The open field: Enter goes to the time (and closes it), Esc or a click elsewhere closes it, a text that isn't a
/// time stays open with the reason.
fn typed_time_field(app: &mut FrankApp, ui: &mut Ui) {
    let entry = &mut app.motion_ui.time_entry;
    let field =
        egui::TextEdit::singleline(&mut entry.text).font(theme::mono(theme::UI_MD)).desired_width(TIME_FIELD_WIDTH);
    let response = ui.add(field);
    if entry.wants_focus {
        entry.wants_focus = false;
        response.request_focus();
        select_all_text(ui.ctx(), response.id, entry.text.chars().count());
    }
    if let Some(error) = &entry.error {
        let color = theme::danger();
        ui.label(egui::RichText::new(error).font(theme::regular(theme::UI_XS)).color(color));
    }
    if !response.lost_focus() {
        return;
    }
    let is_enter = ui.input(|input| input.key_pressed(egui::Key::Enter));
    let text = std::mem::take(&mut app.motion_ui.time_entry.text);
    if !is_enter {
        app.motion_ui.time_entry = TimeEntry::default();
        return;
    }
    match super::playhead::go_to_entry(app, &text) {
        Ok(_) => app.motion_ui.time_entry = TimeEntry::default(),
        Err(error) => {
            app.motion_ui.time_entry = TimeEntry { text, is_open: true, wants_focus: true, error: Some(error) }
        }
    }
}

/// Selects every character of the field `id`, so typing replaces what it shows.
fn select_all_text(ctx: &egui::Context, id: egui::Id, length: usize) {
    let Some(mut state) = egui::TextEdit::load_state(ctx, id) else { return };
    let range = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(length));
    state.cursor.set_char_range(Some(range));
    state.store(ctx, id);
}

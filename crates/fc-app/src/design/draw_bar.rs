//! Design's draw bar (kit `Toolbar/Draw`, C6/C7): the bar draw mode shows on a design space. Move, Pen, Brush and
//! Pencil, the brush picker (Ink, Marker, Points), the weight and the colour of the pen come from the kit; the
//! erasers, the magnet, hide drawings, undo, Discard and Done are what draw mode already had, drawn in the kit's
//! buttons. Draft keeps its own bar (`canvas/draw_mode.rs`).
//!
//! Drawing itself is draw mode's: strokes go into drawing items with the same commands. Design maps its choices onto
//! the two stroke tools the model has:
//! - Brush · Ink: the pencil stroke with the ink effect (it thins as the pointer speeds up);
//! - Brush · Marker: the highlighter stroke (translucent, under the pencil's);
//! - Pencil: the pencil stroke at an even width.
//!
//! Brush · Points (a scatter brush) needs a stroke that repeats a mark, which the model doesn't have: it is listed
//! off, with the reason in its tooltip.

use crate::app::FrankApp;
use crate::canvas::draw_mode::{self, DrawTool, INKS, paint_swatch};
use crate::canvas::ink::{self, InkPoint};
use crate::icons::{self, Icon};
use crate::theme;
use crate::tool::Tool;
use crate::widgets::{self, ButtonKind, ButtonSize, IconButtonSize, NumberSpec, TooltipExt};
use eframe::egui::{
    self, Align2, Color32, Id, Order, Painter, PopupCloseBehavior, Rect, RectAlign, Sense, Ui, Vec2, pos2, vec2,
};
use fc_core::kinds::StrokeTool;
use fc_core::kinds::drawing::{MAX_STROKE_WIDTH, MIN_STROKE_WIDTH};

/// The bar's distance from the canvas bottom, where the floating toolbar sits.
const BAR_EDGE: f32 = 16.0;
/// The bar's width in one row, padding included (screen points; a test measures the real bar against it). A canvas
/// narrower than this plus the edges gets the bar in two rows.
const BAR_ONE_ROW_WIDTH: f32 = 880.0;
/// Height of the dividers between button groups (kit: 24).
const DIVIDER_HEIGHT: f32 = 24.0;
/// The brush select: height, padding at both ends, the stroke preview's size, the gap between its parts (kit).
const SELECT_HEIGHT: f32 = 32.0;
const SELECT_PADDING: f32 = 8.0;
const SELECT_PREVIEW: Vec2 = vec2(48.0, 12.0);
const SELECT_GAP: f32 = 8.0;
const SELECT_PREVIEW_WEIGHT: f32 = 3.0;
/// The weight field's width and the colour chip's side (kit: 64 and 20).
const WEIGHT_WIDTH: f32 = 64.0;
const WEIGHT_STEP_PER_POINT: f64 = 0.25;
const CHIP_SIDE: f32 = 20.0;
/// The brush menu (kit `Brush menu`): width, row height and the stroke preview in a row.
const MENU_WIDTH: f32 = 240.0;
const MENU_PADDING: i8 = 8;
const MENU_ROW_HEIGHT: f32 = 36.0;
const MENU_PREVIEW: Vec2 = vec2(96.0, 20.0);
const MENU_PREVIEW_WEIGHT: f32 = 4.0;
/// Segments of a preview wave and its height as a share of the preview's.
const PREVIEW_STEPS: usize = 16;
const PREVIEW_WAVE: f32 = 0.35;
/// Dots of the Points brush preview.
const PREVIEW_DOTS: usize = 7;
/// Pressure at the ends of an Ink preview stroke; the middle is 1.
const PREVIEW_END_PRESSURE: f32 = 0.3;

/// Which of the kit's two pen buttons drew last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DesignPick {
    Brush,
    Pencil,
}

/// A brush the model can draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Brush {
    Ink,
    Marker,
}

/// What Design's draw bar has picked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DesignDraw {
    pub pick: DesignPick,
    pub brush: Brush,
}

impl Default for DesignDraw {
    fn default() -> Self {
        DesignDraw { pick: DesignPick::Pencil, brush: Brush::Ink }
    }
}

/// The draw tool and ink effect a pick draws with.
fn pen_for(pick: DesignPick, brush: Brush) -> (DrawTool, bool) {
    match (pick, brush) {
        (DesignPick::Brush, Brush::Ink) => (DrawTool::Pencil, true),
        (DesignPick::Brush, Brush::Marker) => (DrawTool::Highlighter, false),
        (DesignPick::Pencil, _) => (DrawTool::Pencil, false),
    }
}

/// Enters draw mode on a design space with `pick`'s pen.
pub fn begin(app: &mut FrankApp, pick: DesignPick) {
    app.canvas.draw.design.pick = pick;
    use_pick(app);
    app.set_tool(Tool::Draw);
}

/// Points the draw tool and the ink effect at what the bar picked, while a pen is the tool. Draw mode calls it
/// before it reads the pointer, so the effect a new session reads from the preferences doesn't win.
pub fn sync_pen(app: &mut FrankApp) {
    if matches!(app.canvas.draw.tool(), DrawTool::Pencil | DrawTool::Highlighter) {
        use_pick(app);
    }
}

fn use_pick(app: &mut FrankApp) {
    let DesignDraw { pick, brush } = app.canvas.draw.design;
    let (tool, has_ink_effect) = pen_for(pick, brush);
    app.canvas.draw.set_tool(tool);
    app.canvas.draw.set_ink_effect(has_ink_effect);
}

/// A button of the kit's tool group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Move,
    Pen,
    Brush,
    Pencil,
}

struct ToolInfo {
    kind: Kind,
    icon: Icon,
    name: &'static str,
    hint: &'static str,
}

const TOOLS: [ToolInfo; 4] = [
    ToolInfo {
        kind: Kind::Move,
        icon: Icon::Cursor,
        name: "Move",
        hint: "Select and move layers without leaving draw mode.",
    },
    ToolInfo { kind: Kind::Pen, icon: Icon::PenNib, name: "Pen", hint: "Leave draw mode and draw with the pen tool." },
    ToolInfo {
        kind: Kind::Brush,
        icon: Icon::PaintBrush,
        name: "Brush",
        hint: "Draw freehand with the brush picked next to it.",
    },
    ToolInfo {
        kind: Kind::Pencil,
        icon: Icon::PencilSimple,
        name: "Pencil",
        hint: "Draw freehand at an even width; Shift draws a straight line.",
    },
];

/// A row of the brush menu.
struct BrushInfo {
    /// `None` for a brush the model can't draw.
    brush: Option<Brush>,
    family: &'static str,
    name: &'static str,
    icon: Icon,
    off_reason: &'static str,
}

const BRUSHES: [BrushInfo; 3] = [
    BrushInfo { brush: Some(Brush::Ink), family: "Stretch", name: "Ink", icon: Icon::Scribble, off_reason: "" },
    BrushInfo { brush: Some(Brush::Marker), family: "Stretch", name: "Marker", icon: Icon::Scribble, off_reason: "" },
    BrushInfo {
        brush: None,
        family: "Scatter",
        name: "Points",
        icon: Icon::DotsNine,
        off_reason: "A stroke that repeats a mark along the path isn't in Modde yet.",
    },
];

fn info_of(brush: Brush) -> &'static BrushInfo {
    BRUSHES.iter().find(|info| info.brush == Some(brush)).unwrap_or(&BRUSHES[0])
}

/// How the bar's buttons are laid out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BarRows {
    /// The kit's group, then the draw mode actions, in one row.
    One,
    /// The kit's group over the actions, for a canvas too narrow for one row.
    Two,
}

fn bar_rows(canvas_width: f32) -> BarRows {
    if canvas_width < BAR_ONE_ROW_WIDTH + 2.0 * BAR_EDGE { BarRows::Two } else { BarRows::One }
}

/// The draw bar at the bottom of the canvas.
pub fn show(app: &mut FrankApp, ui: &Ui) {
    let rect = app.canvas.rect;
    let rows = bar_rows(rect.width());
    egui::Area::new(Id::unique("fc-design-draw-bar"))
        .order(Order::Foreground)
        .fixed_pos(pos2(rect.center().x, rect.bottom() - BAR_EDGE).round())
        .pivot(Align2::CENTER_BOTTOM)
        .constrain(false)
        .show(ui.ctx(), |ui| {
            super::vector_bar::bar_frame().show(ui, |ui| contents(app, ui, rows));
        });
}

fn contents(app: &mut FrankApp, ui: &mut Ui, rows: BarRows) {
    ui.spacing_mut().item_spacing = vec2(super::vector_bar::BAR_GAP, super::vector_bar::BAR_GAP);
    match rows {
        BarRows::One => {
            ui.horizontal(|ui| {
                pen_group(app, ui);
                widgets::vertical_separator(ui, DIVIDER_HEIGHT);
                action_group(app, ui);
            });
        }
        BarRows::Two => {
            ui.vertical(|ui| {
                ui.horizontal(|ui| pen_group(app, ui));
                ui.horizontal(|ui| action_group(app, ui));
            });
        }
    }
}

/// The kit's bar: tools | brush, weight, colour.
fn pen_group(app: &mut FrankApp, ui: &mut Ui) {
    for info in &TOOLS {
        let is_current = is_current(app, info.kind);
        let button = widgets::tool_button(ui, info.icon, is_current, false);
        if button.tooltip_with_hint(info.name, "", info.hint).clicked() {
            pick(app, info.kind);
        }
    }
    widgets::vertical_separator(ui, DIVIDER_HEIGHT);
    let has_brush = is_current(app, Kind::Brush);
    ui.add_enabled_ui(has_brush, |ui| brush_select(app, ui));
    // The weight and colour stay in place, off, while an eraser or Move is on, so the bar keeps its width.
    let has_pen = app.canvas.draw.pen_look().is_some();
    ui.add_enabled_ui(has_pen, |ui| {
        weight_field(app, ui);
        color_chip(app, ui);
    });
}

fn is_current(app: &FrankApp, kind: Kind) -> bool {
    let draw = &app.canvas.draw;
    let tool = draw.tool();
    let is_drawing = matches!(tool, DrawTool::Pencil | DrawTool::Highlighter);
    match kind {
        Kind::Move => tool == DrawTool::Select,
        Kind::Pen => false,
        Kind::Brush => is_drawing && draw.design.pick == DesignPick::Brush,
        Kind::Pencil => is_drawing && draw.design.pick == DesignPick::Pencil,
    }
}

fn pick(app: &mut FrankApp, kind: Kind) {
    match kind {
        Kind::Move => draw_mode::pick_tool(app, DrawTool::Select),
        Kind::Pen => app.set_tool(Tool::Pen),
        Kind::Brush => pick_pen(app, DesignPick::Brush),
        Kind::Pencil => pick_pen(app, DesignPick::Pencil),
    }
}

fn pick_pen(app: &mut FrankApp, pick: DesignPick) {
    app.canvas.draw.design.pick = pick;
    let (tool, _) = pen_for(pick, app.canvas.draw.design.brush);
    draw_mode::pick_tool(app, tool);
    use_pick(app);
}

/// The select that shows the brush and opens the brush menu (kit `Brush select`).
fn brush_select(app: &mut FrankApp, ui: &mut Ui) {
    let info = info_of(app.canvas.draw.design.brush);
    let is_enabled = ui.is_enabled();
    let text_color = if is_enabled { theme::text_primary() } else { theme::text_tertiary() };
    let label = format!("{} · {}", info.family, info.name);
    let galley = ui.painter().layout_no_wrap(label, theme::medium(theme::UI_SM), text_color);
    let chevron = theme::ICON_SIZE;
    let width =
        SELECT_PADDING * 2.0 + SELECT_PREVIEW.x + SELECT_GAP * 2.0 + galley.size().x + chevron;
    let (rect, response) = ui.allocate_exact_size(vec2(width, SELECT_HEIGHT), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, is_enabled, info.name));
    let popup_id = Id::unique("fc-design-brush-menu");
    let is_open = egui::Popup::is_id_open(ui.ctx(), popup_id);
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        painter.rect_filled(rect, theme::RADIUS_MD, theme::bg_pressed());
        if is_open || (response.hovered() && is_enabled) {
            let outline = egui::Stroke::new(1.0, theme::border_strong());
            painter.rect_stroke(rect, theme::RADIUS_MD, outline, egui::StrokeKind::Inside);
        }
        let preview = Rect::from_center_size(
            pos2(rect.left() + SELECT_PADDING + SELECT_PREVIEW.x * 0.5, rect.center().y),
            SELECT_PREVIEW,
        );
        let preview_color = if is_enabled { theme::icon_default() } else { theme::icon_disabled() };
        paint_preview(painter, preview, info.brush, preview_color, SELECT_PREVIEW_WEIGHT);
        let text_left = preview.right() + SELECT_GAP;
        painter.galley(pos2(text_left, rect.center().y - galley.size().y * 0.5), galley, text_color);
        let caret = Rect::from_center_size(
            pos2(rect.right() - SELECT_PADDING - chevron * 0.5, rect.center().y),
            Vec2::splat(chevron),
        );
        let caret_icon = if is_open { Icon::CaretDown } else { Icon::CaretUp };
        icons::paint(painter, caret, caret_icon, theme::icon_secondary());
    }
    let toggle = response.clicked().then_some(egui::SetOpenCommand::Toggle);
    egui::Popup::from_response(&response)
        .id(popup_id)
        .open_memory(toggle)
        .kind(egui::PopupKind::Popup)
        .align(RectAlign::TOP_START)
        .gap(super::vector_bar::BAR_GAP * 2.0)
        .close_behavior(PopupCloseBehavior::CloseOnClick)
        .frame(widgets::popover_frame().inner_margin(egui::Margin::same(MENU_PADDING)))
        .width(MENU_WIDTH)
        .show(|ui| brush_menu(app, ui));
}

/// The menu of brushes: a header and one row each (kit `Brush menu`).
fn brush_menu(app: &mut FrankApp, ui: &mut Ui) {
    ui.set_min_width(MENU_WIDTH - f32::from(MENU_PADDING) * 2.0);
    ui.spacing_mut().item_spacing.y = super::vector_bar::BAR_GAP;
    ui.label(egui::RichText::new("Brushes").font(theme::medium(theme::UI_XS)).color(theme::text_secondary()));
    for info in &BRUSHES {
        let is_current = info.brush == Some(app.canvas.draw.design.brush);
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), MENU_ROW_HEIGHT), Sense::click());
        let is_available = info.brush.is_some();
        paint_menu_row(ui, rect, &response, info, is_current, is_available);
        if !is_available {
            response.tooltip(info.off_reason);
        } else if response.clicked()
            && let Some(brush) = info.brush
        {
            app.canvas.draw.design.brush = brush;
            pick_pen(app, DesignPick::Brush);
        }
    }
}

fn paint_menu_row(ui: &Ui, rect: Rect, response: &egui::Response, info: &BrushInfo, is_current: bool, is_on: bool) {
    let painter = ui.painter();
    if is_current {
        painter.rect_filled(rect, theme::RADIUS_MD, theme::accent_subtle());
    } else if response.hovered() && is_on {
        painter.rect_filled(rect, theme::RADIUS_MD, theme::bg_hover());
    }
    let (icon_color, text_color) = if is_on {
        (theme::icon_secondary(), theme::text_primary())
    } else {
        (theme::icon_disabled(), theme::text_tertiary())
    };
    let icon_rect = Rect::from_center_size(pos2(rect.left() + SELECT_PADDING + 8.0, rect.center().y), Vec2::splat(16.0));
    icons::paint(painter, icon_rect, info.icon, icon_color);
    let preview = Rect::from_center_size(pos2(icon_rect.right() + SELECT_GAP + MENU_PREVIEW.x * 0.5, rect.center().y), MENU_PREVIEW);
    let preview_color = if is_on { theme::icon_default() } else { theme::icon_disabled() };
    paint_preview(painter, preview, info.brush, preview_color, MENU_PREVIEW_WEIGHT);
    let name_pos = pos2(preview.right() + SELECT_GAP, rect.center().y);
    painter.text(name_pos, Align2::LEFT_CENTER, info.name, theme::regular(theme::UI_SM), text_color);
}

/// A wave in `rect` drawn the way `brush` draws it: Ink thins at its ends, Marker is see-through, Points is dots.
fn paint_preview(painter: &Painter, rect: Rect, brush: Option<Brush>, color: Color32, weight: f32) {
    let wave = |t: f32| pos2(rect.left() + t * rect.width(), rect.center().y - (t * std::f32::consts::TAU).sin() * rect.height() * PREVIEW_WAVE);
    match brush {
        Some(Brush::Ink) => {
            let points: Vec<InkPoint> = (0..=PREVIEW_STEPS)
                .map(|step| {
                    let t = step as f32 / PREVIEW_STEPS as f32;
                    let pressure = PREVIEW_END_PRESSURE + (1.0 - PREVIEW_END_PRESSURE) * (t * std::f32::consts::PI).sin();
                    InkPoint { pos: wave(t), pressure }
                })
                .collect();
            ink::paint_stroke(painter, &points, weight, color, StrokeTool::Pencil);
        }
        Some(Brush::Marker) => {
            let points: Vec<InkPoint> = (0..=PREVIEW_STEPS)
                .map(|step| InkPoint { pos: wave(step as f32 / PREVIEW_STEPS as f32), pressure: 1.0 })
                .collect();
            ink::paint_stroke(painter, &points, weight * 1.5, color, StrokeTool::Highlighter);
        }
        None => {
            for dot in 0..PREVIEW_DOTS {
                let t = dot as f32 / (PREVIEW_DOTS - 1) as f32;
                let radius = weight * (0.3 + 0.5 * (t * std::f32::consts::PI).sin());
                painter.circle_filled(wave(t), radius, color);
            }
        }
    }
}

/// The pen's weight in pixels (kit `Input/unit`).
fn weight_field(app: &mut FrankApp, ui: &mut Ui) {
    let current = app.canvas.draw.pen_look().map_or(0.0, |(_, width)| width);
    let mut value = f64::from(current);
    let spec = NumberSpec {
        range: f64::from(MIN_STROKE_WIDTH.max(1.0))..=f64::from(MAX_STROKE_WIDTH),
        speed: WEIGHT_STEP_PER_POINT,
        decimals: 0,
        unit: "px",
        zero_text: "",
    };
    let field = widgets::number_input(ui, "fc-design-draw-weight", &mut value, &spec, WEIGHT_WIDTH);
    if field.changed() {
        app.canvas.draw.set_pen_width(value as f32);
    }
}

/// The pen's colour chip (kit `ColorChip`); a click opens the inks.
fn color_chip(app: &mut FrankApp, ui: &mut Ui) {
    let color = app.canvas.draw.pen_look().map_or(INKS[0], |(color, _)| color);
    let (slot, response) = ui.allocate_exact_size(vec2(CHIP_SIDE + 4.0, theme::TOOL_BUTTON_SIZE), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), "Colour"));
    let chip = Rect::from_center_size(slot.center(), Vec2::splat(CHIP_SIDE));
    let shown = if ui.is_enabled() { theme::color(color, 1.0) } else { theme::icon_disabled() };
    widgets::paint_color_chip(ui.painter(), chip, shown, theme::bg_elevated());
    let toggle = response.clicked().then_some(egui::SetOpenCommand::Toggle);
    let response = response.tooltip("Colour");
    egui::Popup::from_response(&response)
        .id(Id::unique("fc-design-draw-colors"))
        .open_memory(toggle)
        .kind(egui::PopupKind::Popup)
        .align(RectAlign::TOP_START)
        .gap(super::vector_bar::BAR_GAP * 2.0)
        .close_behavior(PopupCloseBehavior::CloseOnClick)
        .frame(widgets::popover_frame().inner_margin(egui::Margin::same(MENU_PADDING)))
        .show(|ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                for ink in INKS {
                    if paint_swatch(ui, ink, ink == color).clicked() {
                        app.canvas.draw.set_pen_color(ink);
                    }
                }
            });
        });
}

/// What draw mode had before the kit's bar, in the kit's buttons: erasers | magnet, hide, undo | Discard, Done.
fn action_group(app: &mut FrankApp, ui: &mut Ui) {
    let erasers = [
        (DrawTool::StrokeEraser, Icon::Eraser, "Eraser: whole strokes", "Takes every stroke it touches."),
        (DrawTool::PartEraser, Icon::Scissors, "Eraser: only what it touches", "Cuts the touched part out of a stroke."),
    ];
    for (tool, icon, name, hint) in erasers {
        let button = widgets::tool_button(ui, icon, app.canvas.draw.tool() == tool, false);
        if button.tooltip_with_hint(name, "", hint).clicked() {
            draw_mode::pick_tool(app, tool);
        }
    }
    widgets::vertical_separator(ui, DIVIDER_HEIGHT);
    let has_magnet = app.canvas.draw.has_magnet();
    let magnet_tip = if has_magnet {
        "Magnet on: a new drawing sticks to the card under it"
    } else {
        "Magnet off: new drawings stay free"
    };
    if widgets::icon_button(ui, Icon::Magnet, IconButtonSize::Large, has_magnet, magnet_tip).clicked() {
        app.canvas.draw.toggle_magnet();
    }
    let are_hidden = draw_mode::are_drawings_hidden(app);
    let (hide_icon, hide_name) =
        if are_hidden { (Icon::Eye, "Show drawings") } else { (Icon::EyeSlash, "Hide drawings") };
    if widgets::icon_button(ui, hide_icon, IconButtonSize::Large, false, hide_name).clicked() {
        draw_mode::toggle_drawings_hidden(app);
    }
    ui.add_enabled_ui(draw_mode::can_undo_stroke(app), |ui| {
        let undo = widgets::icon_button(ui, Icon::ArrowUUpLeft, IconButtonSize::Large, false, "Undo the last stroke");
        if undo.clicked() {
            draw_mode::undo_stroke(app);
        }
    });
    widgets::vertical_separator(ui, DIVIDER_HEIGHT);
    let discard = widgets::button(ui, ButtonKind::Secondary, ButtonSize::Medium, None, "Discard");
    if discard.tooltip("Leave draw mode and drop everything drawn since you entered it").clicked() {
        draw_mode::discard(app);
        return;
    }
    let done = widgets::button(ui, ButtonKind::Primary, ButtonSize::Medium, None, "Done");
    if done.tooltip_with_shortcut("Keep the drawing and leave draw mode", "Esc").clicked() {
        app.set_tool(Tool::Select);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::canvas_tests::Harness;

    #[test]
    fn the_kits_tools_come_in_its_order() {
        let names: Vec<_> = TOOLS.iter().map(|info| info.name).collect();
        assert_eq!(names, ["Move", "Pen", "Brush", "Pencil"]);
        let brushes: Vec<_> = BRUSHES.iter().map(|info| (info.family, info.name)).collect();
        assert_eq!(brushes, [("Stretch", "Ink"), ("Stretch", "Marker"), ("Scatter", "Points")]);
    }

    #[test]
    fn each_pick_draws_with_the_stroke_tool_and_effect_it_names() {
        assert_eq!(pen_for(DesignPick::Brush, Brush::Ink), (DrawTool::Pencil, true));
        assert_eq!(pen_for(DesignPick::Brush, Brush::Marker), (DrawTool::Highlighter, false));
        assert_eq!(pen_for(DesignPick::Pencil, Brush::Marker), (DrawTool::Pencil, false), "the pencil ignores brushes");
    }

    #[test]
    fn the_brush_the_model_cant_draw_is_off_and_says_why() {
        let off: Vec<_> = BRUSHES.iter().filter(|info| info.brush.is_none()).collect();
        assert_eq!(off.len(), 1);
        assert_eq!(off[0].name, "Points");
        assert!(!off[0].off_reason.is_empty());
        assert!(BRUSHES.iter().filter(|info| info.brush.is_some()).all(|info| info.off_reason.is_empty()));
    }

    #[test]
    fn a_narrow_canvas_gets_two_rows() {
        assert_eq!(bar_rows(1440.0 - 480.0), BarRows::One);
        assert_eq!(bar_rows(1100.0 - 480.0), BarRows::Two);
        assert_eq!(bar_rows(BAR_ONE_ROW_WIDTH + 2.0 * BAR_EDGE), BarRows::One);
        assert_eq!(bar_rows(BAR_ONE_ROW_WIDTH + 2.0 * BAR_EDGE - 1.0), BarRows::Two);
    }

    #[test]
    fn the_pencil_key_enters_draw_mode_with_the_plain_pencil_and_design_gets_its_own_bar() {
        let mut harness = Harness::new("design-draw-bar-pencil");
        crate::canvas::begin_design_pencil(&mut harness.app);
        harness.frame(vec![]);
        assert_eq!(harness.app.tool, Tool::Draw);
        assert_eq!(harness.app.canvas.draw.tool(), DrawTool::Pencil);
        assert!(is_current(&harness.app, Kind::Pencil));
        assert!(!is_current(&harness.app, Kind::Brush));
    }

    #[test]
    fn the_brush_draws_ink_with_the_effect_on_and_marker_as_the_highlighter() {
        let mut harness = Harness::new("design-draw-bar-brush");
        crate::canvas::begin_design_brush(&mut harness.app);
        harness.frame(vec![]);
        assert!(is_current(&harness.app, Kind::Brush));
        assert_eq!(harness.app.canvas.draw.tool(), DrawTool::Pencil);
        harness.app.canvas.draw.design.brush = Brush::Marker;
        pick_pen(&mut harness.app, DesignPick::Brush);
        harness.frame(vec![]);
        assert_eq!(harness.app.canvas.draw.tool(), DrawTool::Highlighter);
        pick(&mut harness.app, Kind::Pencil);
        assert_eq!(harness.app.canvas.draw.tool(), DrawTool::Pencil);
        pick(&mut harness.app, Kind::Move);
        harness.frame(vec![]);
        assert_eq!(harness.app.canvas.draw.tool(), DrawTool::Select, "sync leaves a non-pen tool alone");
    }

    #[test]
    fn the_weight_and_colour_the_bar_sets_are_the_pens_and_stay_inside_what_a_drawing_takes() {
        let mut harness = Harness::new("design-draw-bar-weight");
        crate::canvas::begin_design_brush(&mut harness.app);
        harness.app.canvas.draw.set_pen_width(9.0);
        harness.app.canvas.draw.set_pen_color(INKS[2]);
        assert_eq!(harness.app.canvas.draw.pen_look(), Some((INKS[2], 9.0)));
        harness.app.canvas.draw.set_pen_width(10_000.0);
        assert_eq!(harness.app.canvas.draw.pen_look().map(|(_, width)| width), Some(MAX_STROKE_WIDTH));
        harness.app.canvas.draw.set_pen_width(f32::MIN);
        assert_eq!(harness.app.canvas.draw.pen_look().map(|(_, width)| width), Some(MIN_STROKE_WIDTH));
    }

    #[test]
    fn a_brush_stroke_on_a_design_space_makes_a_drawing_with_the_inks_pressure() {
        use fc_core::ItemKind;
        use fc_core::v2;
        let mut harness = Harness::new("design-draw-bar-stroke");
        crate::canvas::begin_design_brush(&mut harness.app);
        harness.frame(vec![]);
        harness.drag(v2(-120.0, 40.0), v2(20.0, 80.0));
        let drawing = harness.app.doc.items.iter().find_map(|item| match &item.kind {
            ItemKind::Drawing(drawing) => Some(drawing.clone()),
            _ => None,
        });
        let drawing = drawing.expect("the stroke made a drawing");
        assert_eq!(drawing.strokes[0].tool, StrokeTool::Pencil);
    }

    /// The width of the bar's widest row as the app draws it, padding included.
    fn drawn_bar_width(rows: BarRows) -> f32 {
        let dir = std::env::temp_dir().join(format!("fc-design-draw-bar-{}-{rows:?}", std::process::id()));
        let mut app = FrankApp::new(Some(dir.clone()));
        app.tool = Tool::Draw;
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let frame = |ctx: &egui::Context, add: &mut dyn FnMut(&mut Ui)| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1600.0, 900.0))),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| add(ui));
            output.textures_delta.clear();
        };
        frame(&ctx, &mut |_| {});
        let mut width = 0.0;
        frame(&ctx, &mut |ui| {
            width = ui.scope(|ui| contents(&mut app, ui, rows)).response.rect.width();
        });
        let _ = std::fs::remove_dir_all(&dir);
        width + super::super::vector_bar::BAR_PADDING * 2.0
    }

    #[test]
    fn the_bar_in_one_row_is_no_wider_than_the_width_that_chooses_it_and_two_rows_fit_a_narrow_canvas() {
        let one_row = drawn_bar_width(BarRows::One);
        assert!(one_row <= BAR_ONE_ROW_WIDTH, "the one-row bar is {one_row} points wide");
        let two_rows = drawn_bar_width(BarRows::Two);
        assert!(two_rows + 2.0 * BAR_EDGE <= 620.0, "the wider of the two rows is {two_rows} points");
    }
}

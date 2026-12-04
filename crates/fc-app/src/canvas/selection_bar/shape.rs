//! The shape bar (pen `eGS4e` section 3, "Shape (empty)"; popovers `Pop/Shape`, `Pop/Fill`, `Pop/Stroke`): Shape |
//! Fill, Stroke. Shape turns the rectangle, ellipse, polygon or star into another one (`item_update` `shape`); Fill
//! and Stroke set its colours (`item_style`) and a dashed stroke (`paint_update`).
//!
//! The pen's "Shape with text" bar adds the note's text groups; the app's shapes hold no text yet, so that bar has
//! nothing to show.

use super::BarTarget;
use super::parts::{self, ButtonState};
use crate::app::FrankApp;
use crate::icons::Icon;
use crate::richtext::look::color32;
use eframe::egui::Ui;
use fc_core::color::palette::{self, PaletteColor, Theme};
use fc_core::command::{ItemStyle, ItemUpdate, ShapeKind};
use fc_core::paint::{PaintCommand, PaintUpdate, StrokeStyle};
use fc_core::{BoardId, Command, Id, Rgba};

/// The Shape list's tiles: 36 px, a 20 px icon, 4 px apart (`Pop/Shape`).
// ponytail: the pen's list also has a search field, a line and an arrow; a line or an arrow is a connector, not a
// box, so the list holds the four shapes a box can turn into, and four need no search.
const TILE_SIDE: f32 = 36.0;
const TILE_ICON_SIDE: f32 = 20.0;
const SHAPES: [(ShapeKind, Icon, &str); 4] = [
    (ShapeKind::Rectangle, Icon::Square, "Rectangle"),
    (ShapeKind::Ellipse, Icon::Circle, "Ellipse"),
    (ShapeKind::Triangle, Icon::Triangle, "Triangle"),
    (ShapeKind::Star, Icon::Star, "Star"),
];

/// The fill colours in the pen's order (`Pop/Fill`); the app's palette stands in for the pen's hues by name.
const FILLS: [PaletteColor; 12] = [
    PaletteColor::White,
    PaletteColor::Grey,
    PaletteColor::Charcoal,
    PaletteColor::Teal,
    PaletteColor::Green,
    PaletteColor::Brown,
    PaletteColor::Yellow,
    PaletteColor::Orange,
    PaletteColor::Red,
    PaletteColor::Pink,
    PaletteColor::Purple,
    PaletteColor::Blue,
];
/// The stroke colours after the ink (`Pop/Stroke`).
const STROKES: [PaletteColor; 11] = [
    PaletteColor::Grey,
    PaletteColor::Teal,
    PaletteColor::Green,
    PaletteColor::Brown,
    PaletteColor::Yellow,
    PaletteColor::Orange,
    PaletteColor::Red,
    PaletteColor::Pink,
    PaletteColor::Purple,
    PaletteColor::Blue,
    PaletteColor::Cobalt,
];

// ponytail: how see-through "Transparent" is, the width a stroke gets when it is turned on, and the dash pattern
// are my picks (FigJam's look); review with the design pass.
const TRANSPARENT_ALPHA: u8 = 0x80;
const DEFAULT_STROKE_WIDTH: f32 = 2.0;
const DASHES: [f32; 2] = [8.0, 4.0];

const SHAPE_POPOVER: &str = "shape_kind";
const FILL_POPOVER: &str = "shape_fill";
const STROKE_POPOVER: &str = "shape_stroke";

/// How the fill or the stroke is drawn: the tabs of their popovers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    /// Fill: opaque. Stroke: a solid line.
    Solid,
    /// Fill: see-through. Stroke: dashed.
    Partial,
    None,
}

/// The selected shape, read once per frame.
struct Shape {
    board: BoardId,
    id: Id,
    kind: Option<ShapeKind>,
    fill: Rgba,
    stroke: Rgba,
    stroke_width: f32,
    stroke_style: StrokeStyle,
}

pub(super) fn contents(app: &mut FrankApp, ui: &mut Ui, target: &BarTarget) {
    let Some(shape) = shape(app, target) else { return };
    shape_button(app, ui, target, &shape);
    parts::divider(ui);
    fill_button(app, ui, target, &shape);
    stroke_button(app, ui, target, &shape);
}

fn shape(app: &FrankApp, target: &BarTarget) -> Option<Shape> {
    let id = *target.items.first()?;
    let item = app.doc.item(id)?;
    Some(Shape {
        board: target.board,
        id,
        kind: ShapeKind::of(&item.kind),
        fill: item.style.fill,
        stroke: item.style.stroke,
        stroke_width: item.style.stroke_width,
        stroke_style: item.paint.as_ref().map(|paint| paint.stroke.clone()).unwrap_or_default(),
    })
}

fn shape_button(app: &mut FrankApp, ui: &mut Ui, target: &BarTarget, shape: &Shape) {
    let icon = SHAPES.iter().find(|(kind, ..)| Some(*kind) == shape.kind).map_or(Icon::Square, |(_, icon, _)| *icon);
    let state = parts::state_for(ui.ctx(), SHAPE_POPOVER, ButtonState::Rest);
    let anchor = parts::menu_button(ui, icon, "Shape", state);
    if anchor.clicked() {
        parts::toggle_popover(ui.ctx(), SHAPE_POPOVER);
    }
    let mut picked = None;
    parts::popover(ui, SHAPE_POPOVER, &anchor, target.is_below, |ui| {
        ui.horizontal(|ui| {
            for (kind, icon, label) in SHAPES {
                let is_current = shape.kind == Some(kind);
                if parts::tile(ui, icon, TILE_SIDE, TILE_ICON_SIDE, is_current, label).clicked() {
                    picked = Some(kind);
                }
            }
        });
    });
    let Some(kind) = picked else { return };
    parts::close_popover(ui.ctx());
    if shape.kind != Some(kind) {
        let update = ItemUpdate { board: shape.board, item: shape.id, shape: Some(kind), ..Default::default() };
        crate::canvas::emit(app, Command::ItemUpdate(update));
    }
}

fn fill_button(app: &mut FrankApp, ui: &mut Ui, target: &BarTarget, shape: &Shape) {
    let state = parts::state_for(ui.ctx(), FILL_POPOVER, ButtonState::Rest);
    let anchor = parts::color(ui, Some(color32(shape.fill)), "Fill", state);
    if anchor.clicked() {
        parts::toggle_popover(ui.ctx(), FILL_POPOVER);
    }
    let mode = fill_mode(shape.fill);
    let mut fill = None;
    parts::popover(ui, FILL_POPOVER, &anchor, target.is_below, |ui| {
        let tabs = [(Mode::Solid, None, "Fill"), (Mode::Partial, Some(Icon::SquareHalf), "Transparent"), (Mode::None, Some(Icon::EyeSlash), "No fill")];
        if let Some(picked) = tabs_row(ui, &tabs, mode) {
            fill = Some(with_alpha(shape.fill, alpha_for(picked)));
        }
        parts::popover_line(ui);
        let colors: Vec<(String, Rgba)> =
            FILLS.iter().map(|color| (parts::color_name(color.name()), color.fill(Theme::Light))).collect();
        if let Some(color) = colors_row(ui, FILL_POPOVER, &colors, shape.fill) {
            // A colour picked while there is no fill turns the fill on.
            let alpha = if mode == Mode::None { 255 } else { shape.fill.0[3] };
            fill = Some(with_alpha(color, alpha));
        }
    });
    if let Some(fill) = fill.filter(|fill| *fill != shape.fill) {
        let style = ItemStyle { board: shape.board, item: shape.id, fill: Some(fill), ..Default::default() };
        crate::canvas::emit(app, Command::ItemStyle(style));
    }
}

fn stroke_button(app: &mut FrankApp, ui: &mut Ui, target: &BarTarget, shape: &Shape) {
    let state = parts::state_for(ui.ctx(), STROKE_POPOVER, ButtonState::Rest);
    let anchor = parts::menu_button(ui, Icon::LineSegment, "Stroke", state);
    if anchor.clicked() {
        parts::toggle_popover(ui.ctx(), STROKE_POPOVER);
    }
    let mode = stroke_mode(shape);
    let mut picked_mode = None;
    let mut picked_color = None;
    parts::popover(ui, STROKE_POPOVER, &anchor, target.is_below, |ui| {
        let tabs = [(Mode::Solid, Some(Icon::LineSegment), "Solid"), (Mode::Partial, Some(Icon::LineSegments), "Dashed"), (Mode::None, Some(Icon::EyeSlash), "None")];
        picked_mode = tabs_row(ui, &tabs, mode);
        parts::popover_line(ui);
        let ink = ("Ink".to_owned(), palette::LIGHT_TEXT);
        let colors: Vec<(String, Rgba)> = std::iter::once(ink)
            .chain(STROKES.iter().map(|color| (parts::color_name(color.name()), color.fill(Theme::Light))))
            .collect();
        let current = if mode == Mode::None { Rgba::TRANSPARENT } else { shape.stroke };
        picked_color = colors_row(ui, STROKE_POPOVER, &colors, current);
    });
    if picked_mode.is_none() && picked_color.is_none() {
        return;
    }
    // A colour picked while there is no stroke turns a solid one on.
    let mode = picked_mode.unwrap_or(if mode == Mode::None { Mode::Solid } else { mode });
    for command in stroke_commands(shape, mode, picked_color) {
        crate::canvas::emit(app, command);
    }
}

/// The commands that give `shape` a stroke in `mode`, in `color` when one was picked.
fn stroke_commands(shape: &Shape, mode: Mode, color: Option<Rgba>) -> Vec<Command> {
    let mut style = ItemStyle { board: shape.board, item: shape.id, ..Default::default() };
    if mode == Mode::None {
        style.stroke_width = Some(0.0);
        return vec![Command::ItemStyle(style)];
    }
    let is_visible = shape.stroke_width > 0.0 && shape.stroke.0[3] > 0;
    if !is_visible {
        style.stroke_width = Some(shape.stroke_width.max(DEFAULT_STROKE_WIDTH));
        style.stroke = Some(palette::LIGHT_TEXT);
    }
    if let Some(color) = color {
        style.stroke = Some(color);
    }
    let mut commands = Vec::new();
    if style.stroke.is_some() || style.stroke_width.is_some() {
        commands.push(Command::ItemStyle(style));
    }
    let dashes = if mode == Mode::Partial { DASHES.to_vec() } else { Vec::new() };
    if dashes != shape.stroke_style.dashes {
        let stroke = StrokeStyle { dashes, ..shape.stroke_style.clone() };
        let update = PaintUpdate { board: shape.board, item: shape.id, stroke: Some(stroke), ..Default::default() };
        commands.push(Command::Paint(PaintCommand::Update(update)));
    }
    commands
}

/// The tabs of a fill or stroke popover. Returns the tab clicked.
fn tabs_row(ui: &mut Ui, tabs: &[(Mode, Option<Icon>, &str)], current: Mode) -> Option<Mode> {
    let mut picked = None;
    ui.horizontal(|ui| {
        for (mode, icon, label) in tabs {
            if parts::tab(ui, *icon, label, *mode == current).clicked() {
                picked = Some(*mode);
            }
        }
    });
    picked
}

/// A row of colour dots and the custom dot, with the HEX field under it while the custom dot has it open. The
/// current colour is matched without its alpha. Returns the colour picked.
fn colors_row(ui: &mut Ui, popover: &str, colors: &[(String, Rgba)], current: Rgba) -> Option<Rgba> {
    let mut picked = None;
    let opaque = with_alpha(current, 255);
    let is_listed = current.0[3] == 0 || colors.iter().any(|(_, color)| *color == opaque);
    let open_id = eframe::egui::Id::unique(("bar_custom_open", popover));
    ui.horizontal(|ui| {
        for (name, color) in colors {
            let is_current = current.0[3] > 0 && *color == opaque;
            if parts::color_dot(ui, color32(*color), is_current, name).clicked() {
                picked = Some(*color);
            }
        }
        if parts::custom_dot(ui, !is_listed).clicked() {
            let is_open = ui.data(|data| data.get_temp::<bool>(open_id)).unwrap_or(false);
            ui.data_mut(|data| data.insert_temp(open_id, !is_open));
        }
    });
    if ui.data(|data| data.get_temp::<bool>(open_id)).unwrap_or(false) {
        picked = picked.or(parts::custom_color_field(ui, popover, opaque));
    }
    picked
}

fn fill_mode(fill: Rgba) -> Mode {
    match fill.0[3] {
        0 => Mode::None,
        255 => Mode::Solid,
        _ => Mode::Partial,
    }
}

fn alpha_for(mode: Mode) -> u8 {
    match mode {
        Mode::Solid => 255,
        Mode::Partial => TRANSPARENT_ALPHA,
        Mode::None => 0,
    }
}

fn stroke_mode(shape: &Shape) -> Mode {
    if shape.stroke_width <= 0.0 || shape.stroke.0[3] == 0 {
        Mode::None
    } else if shape.stroke_style.dashes.is_empty() {
        Mode::Solid
    } else {
        Mode::Partial
    }
}

fn with_alpha(color: Rgba, alpha: u8) -> Rgba {
    let [r, g, b, _] = color.0;
    Rgba([r, g, b, alpha])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(stroke_width: f32, dashes: Vec<f32>) -> Shape {
        Shape {
            board: 1,
            id: 2,
            kind: Some(ShapeKind::Rectangle),
            fill: Rgba::rgb(255, 128, 32),
            stroke: Rgba::TRANSPARENT,
            stroke_width,
            stroke_style: StrokeStyle { dashes, ..Default::default() },
        }
    }

    #[test]
    fn a_dashed_stroke_on_a_shape_without_one_turns_on_an_ink_line_and_its_dashes() {
        let commands = stroke_commands(&shape(0.0, Vec::new()), Mode::Partial, None);
        let [Command::ItemStyle(style), Command::Paint(PaintCommand::Update(paint))] = commands.as_slice() else {
            panic!("{commands:?}");
        };
        assert_eq!((style.stroke, style.stroke_width), (Some(palette::LIGHT_TEXT), Some(DEFAULT_STROKE_WIDTH)));
        assert_eq!(paint.stroke.as_ref().unwrap().dashes, DASHES.to_vec());
    }

    #[test]
    fn no_stroke_only_sets_the_width_to_zero() {
        let commands = stroke_commands(&shape(2.0, DASHES.to_vec()), Mode::None, None);
        let [Command::ItemStyle(style)] = commands.as_slice() else { panic!("{commands:?}") };
        assert_eq!(style.stroke_width, Some(0.0));
    }

    #[test]
    fn the_fill_mode_reads_from_the_alpha() {
        assert_eq!(fill_mode(Rgba::rgb(1, 2, 3)), Mode::Solid);
        assert_eq!(fill_mode(with_alpha(Rgba::rgb(1, 2, 3), TRANSPARENT_ALPHA)), Mode::Partial);
        assert_eq!(fill_mode(Rgba::TRANSPARENT), Mode::None);
    }
}

//! The right panel of a design space (kit G-03, `RightPanel/Design`). What it shows follows the tool and the
//! selection:
//!
//! - the Frame tool, or nothing selected: the frame sizes (Desktop, Tablet, Phone) that add a frame;
//! - one item: Position (align to its frame, X and Y from its frame's corner, rotation), Layout (W, H), Frame (clip
//!   content, sizes), Appearance (opacity, corner radius), Fill, Stroke (colour, width), Text (font, size, weight,
//!   colour) for a text label, and Export;
//! - several items: align and Export.
//!
//! As in the rest of the inspector, widgets edit copies of the values and push a Command per change: `item_transform`
//! for position, size, rotation and opacity, `item_update` for the corner radius and font size, `item_style` for
//! the paint and the font family and weight, `frame_update` for clipping, `arrange_align` to align a selection.

use super::{header, hint, section, wide_button};
use crate::app::FrankApp;
use crate::canvas::{self, arrange_menu::{ALIGN_CHOICES, Targets}};
use crate::design;
use crate::theme;
use crate::tool::Tool;
use crate::widgets::{self, IconButtonSize};
use eframe::egui;
use fc_core::arrange::AlignEdge;
use fc_core::command::{ItemStyle, ItemTransform, ItemUpdate};
use fc_core::kinds::FrameCommand;
use fc_core::kinds::frame::{FRAME_PRESETS, FrameUpdate};
use fc_core::typeface::{DEFAULT_WEIGHT, Typeface};
use fc_core::{BoardId, Command, Id, Item, ItemKind, V2, v2};

/// Width of a number field when two share a row (X and Y, W and H).
// Two fields and their one-letter labels fit the panel's 208 px inside its 16 px insets.
const HALF_FIELD_WIDTH: f32 = 76.0;
/// Smallest and largest width or height typed in (world units).
const MIN_SIZE: f32 = 1.0;
const MAX_SIZE: f32 = 100_000.0;
const MAX_STROKE_WIDTH: f32 = 200.0;
const MAX_RADIUS: f32 = 10_000.0;
/// Font sizes a text label accepts (as `item_update` clamps them).
const FONT_SIZES: std::ops::RangeInclusive<f32> = 4.0..=1000.0;
/// The families the canvas can draw: the two bundled with the app.
// ponytail: Design offers the bundled fonts only; project and system fonts (font cards, DR5.12) come with E3.
const FAMILIES: [&str; 2] = ["Inter", "Geist Mono"];
/// Weights offered, as CSS names them. The canvas draws Inter in Regular, Medium and SemiBold; Bold shows as
/// SemiBold on the canvas and exports as 700.
const WEIGHTS: [(u16, &str); 4] = [(400, "Regular"), (500, "Medium"), (600, "Semibold"), (700, "Bold")];

pub(super) fn panel(app: &mut FrankApp, ui: &mut egui::Ui) {
    if app.tool == Tool::Frame || app.sel.items.is_empty() {
        frame_sizes_panel(app, ui);
        return;
    }
    if let Some(id) = app.sel.single() {
        item_panel(app, ui, id);
        return;
    }
    selection_panel(app, ui);
}

/// The frame sizes, each a button that adds a frame of that size.
fn frame_sizes_panel(app: &mut FrankApp, ui: &mut egui::Ui) {
    header(ui, "Design", "Frames, shapes and text", |_| {});
    let mut picked = None;
    section(ui, "Frame", |ui| {
        for preset in FRAME_PRESETS {
            let label = format!("{}  {} × {}", preset.name, preset.size.x, preset.size.y);
            if wide_button(ui, &label, true) {
                picked = Some(preset);
            }
        }
        hint(ui, "Or press F and drag on the canvas.");
    });
    if let Some(preset) = picked {
        design::add_preset_frame(app, preset);
    }
}

fn selection_panel(app: &mut FrankApp, ui: &mut egui::Ui) {
    let count = app.sel.items.len();
    header(ui, &format!("{count} layers"), "", |_| {});
    let targets = Targets::of(app);
    let mut aligned = None;
    section(ui, "Position", |ui| {
        ui.horizontal(|ui| {
            for align in &ALIGN_CHOICES {
                let can_align = targets.can_line_up();
                let button = ui.add_enabled_ui(can_align, |ui| {
                    widgets::icon_button(ui, align.icon, IconButtonSize::Small, false, align.label)
                });
                if button.inner.clicked() {
                    aligned = Some(align.value);
                }
            }
        });
    });
    super::design_paint::selection_sections(app, ui);
    export_section(app, ui);
    if let Some(edge) = aligned {
        let command = targets.align(app.current, edge);
        canvas::emit(app, Command::Arrange(command));
    }
}

fn item_panel(app: &mut FrankApp, ui: &mut egui::Ui, id: Id) {
    let Some(item) = app.doc.item(id).cloned() else { return };
    let board = app.current;
    let frame = frame_box(app, id);
    let mut commands = Vec::new();
    header(ui, item.kind.label(), item.name.trim(), |_| {});
    section(ui, "Position", |ui| position_rows(ui, &item, board, frame, &mut commands));
    section(ui, "Layout", |ui| size_rows(ui, &item, board, &mut commands));
    if let ItemKind::Frame(data) = &item.kind {
        section(ui, "Frame", |ui| frame_rows(ui, &item, data.clips_content, board, &mut commands));
    }
    section(ui, "Appearance", |ui| appearance_rows(ui, &item, board, &mut commands));
    if has_fill(&item.kind) {
        section(ui, "Fill", |ui| {
            if let Some(fill) = super::item::color_row(ui, "Fill", item.style.fill) {
                commands.push(Command::ItemStyle(ItemStyle { fill: Some(fill), ..style(board, id) }));
            }
        });
    }
    if !matches!(item.kind, ItemKind::Text { .. } | ItemKind::Group(_)) {
        section(ui, "Stroke", |ui| stroke_rows(ui, &item, board, &mut commands));
    }
    if let ItemKind::Text { font_size, .. } = item.kind {
        section(ui, "Text", |ui| text_rows(ui, &item, font_size, board, &mut commands));
    }
    for command in commands {
        canvas::emit(app, command);
    }
    super::design_paint::item_sections(app, ui, &item);
    export_section(app, ui);
}

/// The box an item's X and Y count from: the frame it is inside, if any (its top-left corner and size).
fn frame_box(app: &mut FrankApp, id: Id) -> Option<fc_core::Aabb> {
    let frames = app.design_ui.frames.refresh(&app.doc, app.current, app.doc_revision);
    let frame = frames.parent(id)?;
    app.doc.item(frame).map(|found| found.transform.aabb())
}

fn style(board: BoardId, item: Id) -> ItemStyle {
    ItemStyle { board, item, ..Default::default() }
}

fn transform(board: BoardId, item: Id) -> ItemTransform {
    ItemTransform { board, item, ..Default::default() }
}

/// Align to the frame, then X and Y of the item's top-left corner from the frame's (or the board's origin), then
/// rotation.
fn position_rows(
    ui: &mut egui::Ui,
    item: &Item,
    board: BoardId,
    frame: Option<fc_core::Aabb>,
    commands: &mut Vec<Command>,
) {
    let bounds = item.transform.aabb();
    let size = bounds.max - bounds.min;
    if let Some(frame) = frame {
        ui.horizontal(|ui| {
            for align in &ALIGN_CHOICES {
                if widgets::icon_button(ui, align.icon, IconButtonSize::Small, false, align.label).clicked() {
                    let pos = aligned_center(item.transform.pos, size, frame, align.value);
                    let aligned = ItemTransform { pos: Some(pos), ..transform(board, item.id) };
                    commands.push(Command::ItemTransform(aligned));
                }
            }
        });
    }
    let origin = frame.map_or(V2::ZERO, |frame| frame.min);
    let mut corner = bounds.min - origin;
    let mut is_moved = false;
    ui.horizontal(|ui| {
        is_moved |= number(ui, "X", &mut corner.x, 1.0, None).changed();
        is_moved |= number(ui, "Y", &mut corner.y, 1.0, None).changed();
    });
    if is_moved {
        let pos = origin + corner + size * 0.5;
        commands.push(Command::ItemTransform(ItemTransform { pos: Some(pos), ..transform(board, item.id) }));
    }
    let mut degrees = item.transform.rotation.to_degrees();
    ui.horizontal(|ui| {
        let field = egui::DragValue::new(&mut degrees).speed(1.0).suffix("°").fixed_decimals(0);
        if labelled(ui, "∠", field).changed() {
            let rotation = Some(degrees.to_radians());
            commands.push(Command::ItemTransform(ItemTransform { rotation, ..transform(board, item.id) }));
        }
    });
}

/// The centre that puts an item's box of `size` against `edge` of `frame`.
fn aligned_center(pos: V2, size: V2, frame: fc_core::Aabb, edge: AlignEdge) -> V2 {
    let half = size * 0.5;
    let middle = (frame.min + frame.max) * 0.5;
    match edge {
        AlignEdge::Left => v2(frame.min.x + half.x, pos.y),
        AlignEdge::Center => v2(middle.x, pos.y),
        AlignEdge::Right => v2(frame.max.x - half.x, pos.y),
        AlignEdge::Top => v2(pos.x, frame.min.y + half.y),
        AlignEdge::Middle => v2(pos.x, middle.y),
        AlignEdge::Bottom => v2(pos.x, frame.max.y - half.y),
    }
}

fn size_rows(ui: &mut egui::Ui, item: &Item, board: BoardId, commands: &mut Vec<Command>) {
    if matches!(item.kind, ItemKind::Text { .. }) {
        hint(ui, "A text label's size follows its text and font size.");
        return;
    }
    let mut size = item.transform.size;
    let mut is_resized = false;
    ui.horizontal(|ui| {
        let range = Some(MIN_SIZE..=MAX_SIZE);
        is_resized |= number(ui, "W", &mut size.x, 1.0, range.clone()).changed();
        is_resized |= number(ui, "H", &mut size.y, 1.0, range).changed();
    });
    if is_resized {
        // Paths scale their points with the box, as when a handle is dragged.
        let scale_content = matches!(item.kind, ItemKind::Path { .. });
        let resize = ItemTransform { size: Some(size), scale_content, ..transform(board, item.id) };
        commands.push(Command::ItemTransform(resize));
    }
}

fn frame_rows(ui: &mut egui::Ui, item: &Item, clips_content: bool, board: BoardId, commands: &mut Vec<Command>) {
    let mut clips = clips_content;
    if widgets::switch(ui, &mut clips, "Clip content").changed() {
        let update = FrameUpdate { board, item: item.id, clips_content: Some(clips) };
        commands.push(Command::Frame(FrameCommand::Update(update)));
    }
    ui.horizontal_wrapped(|ui| {
        for preset in FRAME_PRESETS {
            let tooltip = format!("{} × {}", preset.size.x, preset.size.y);
            if ui.button(preset.name).on_hover_text(tooltip).clicked() {
                let resize = ItemTransform { size: Some(preset.size), ..transform(board, item.id) };
                commands.push(Command::ItemTransform(resize));
            }
        }
    });
}

/// Opacity, and the corner radius of a rectangle.
fn appearance_rows(ui: &mut egui::Ui, item: &Item, board: BoardId, commands: &mut Vec<Command>) {
    let mut percent = item.transform.opacity * 100.0;
    ui.horizontal(|ui| {
        let field = egui::DragValue::new(&mut percent).speed(1.0).range(0.0..=100.0).suffix("%").fixed_decimals(0);
        if labelled(ui, "Opacity", field).changed() {
            let opacity = Some(percent / 100.0);
            commands.push(Command::ItemTransform(ItemTransform { opacity, ..transform(board, item.id) }));
        }
    });
    let ItemKind::Rect { radius } = item.kind else { return };
    let mut radius = radius;
    ui.horizontal(|ui| {
        let field = egui::DragValue::new(&mut radius).speed(0.5).range(0.0..=MAX_RADIUS).fixed_decimals(0);
        if labelled(ui, "Radius", field).changed() {
            let update = ItemUpdate { board, item: item.id, radius: Some(radius), ..Default::default() };
            commands.push(Command::ItemUpdate(update));
        }
    });
}

fn stroke_rows(ui: &mut egui::Ui, item: &Item, board: BoardId, commands: &mut Vec<Command>) {
    if let Some(stroke) = super::item::color_row(ui, "Colour", item.style.stroke) {
        commands.push(Command::ItemStyle(ItemStyle { stroke: Some(stroke), ..style(board, item.id) }));
    }
    let mut width = item.style.stroke_width;
    ui.horizontal(|ui| {
        let field = egui::DragValue::new(&mut width).speed(0.2).range(0.0..=MAX_STROKE_WIDTH).fixed_decimals(1);
        if labelled(ui, "Width", field).changed() {
            commands.push(Command::ItemStyle(ItemStyle { stroke_width: Some(width), ..style(board, item.id) }));
        }
    });
}

/// Font family, size, weight and colour of a text label.
fn text_rows(ui: &mut egui::Ui, item: &Item, font_size: f32, board: BoardId, commands: &mut Vec<Command>) {
    let typeface = item.typeface.clone().unwrap_or_default();
    let family = typeface.family.clone().unwrap_or_else(|| FAMILIES[0].to_owned());
    widgets::property_row(ui, "Font", |ui| {
        egui::ComboBox::from_id_salt(("fc-design-family", item.id)).selected_text(&family).show_ui(ui, |ui| {
            for choice in FAMILIES {
                if ui.selectable_label(family == choice, choice).clicked() && family != choice {
                    let font_family = Some(choice.to_owned());
                    commands.push(Command::ItemStyle(ItemStyle { font_family, ..style(board, item.id) }));
                }
            }
        });
    });
    let mut size = font_size;
    ui.horizontal(|ui| {
        let field = egui::DragValue::new(&mut size).speed(0.5).range(FONT_SIZES).fixed_decimals(0);
        if labelled(ui, "Size", field).changed() {
            let update = ItemUpdate { board, item: item.id, font_size: Some(size), ..Default::default() };
            commands.push(Command::ItemUpdate(update));
        }
    });
    let weight_name = weight_label(&typeface);
    widgets::property_row(ui, "Weight", |ui| {
        egui::ComboBox::from_id_salt(("fc-design-weight", item.id)).selected_text(weight_name).show_ui(ui, |ui| {
            for (weight, label) in WEIGHTS {
                if ui.selectable_label(typeface.weight == weight, label).clicked() && typeface.weight != weight {
                    let font_weight = Some(weight);
                    commands.push(Command::ItemStyle(ItemStyle { font_weight, ..style(board, item.id) }));
                }
            }
        });
    });
    if let Some(color) = super::item::color_row(ui, "Colour", item.style.text_color) {
        commands.push(Command::ItemStyle(ItemStyle { text_color: Some(color), ..style(board, item.id) }));
    }
}

fn weight_label(typeface: &Typeface) -> &'static str {
    let weight = if typeface.weight == 0 { DEFAULT_WEIGHT } else { typeface.weight };
    WEIGHTS.iter().find(|(value, _)| *value == weight).map_or("Custom", |(_, label)| label)
}

/// Kinds whose fill shows: everything but lines and text.
fn has_fill(kind: &ItemKind) -> bool {
    !matches!(kind, ItemKind::Text { .. } | ItemKind::Path { closed: false, .. } | ItemKind::Group(_))
}

/// "Export as SVG…" and "Copy as SVG" for the selection (a frame brings what is inside it).
fn export_section(app: &mut FrankApp, ui: &mut egui::Ui) {
    let mut wants_file = false;
    let mut wants_copy = false;
    section(ui, "Export", |ui| {
        wants_file = wide_button(ui, "Export as SVG…", true);
        wants_copy = wide_button(ui, "Copy as SVG", true);
    });
    if wants_file {
        design::export::export_selection_to_file(app);
    }
    if wants_copy {
        design::export::copy_selection(app, ui.ctx());
    }
}

/// A small label and a number field, half a row wide.
fn number(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f32,
    speed: f64,
    range: Option<std::ops::RangeInclusive<f32>>,
) -> egui::Response {
    let mut field = egui::DragValue::new(value).speed(speed).fixed_decimals(0);
    if let Some(range) = range {
        field = field.range(range);
    }
    labelled(ui, label, field)
}

fn labelled(ui: &mut egui::Ui, label: &str, field: egui::DragValue<'_>) -> egui::Response {
    let text = egui::RichText::new(label).font(theme::regular(theme::UI_SM));
    ui.label(text.color(theme::text_secondary()));
    widgets::drag_value(ui, field, HALF_FIELD_WIDTH)
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::Aabb;

    #[test]
    fn aligning_to_a_frame_puts_the_box_against_its_edge() {
        let frame = Aabb { min: v2(0.0, 0.0), max: v2(100.0, 200.0) };
        let size = v2(20.0, 10.0);
        assert_eq!(aligned_center(v2(50.0, 50.0), size, frame, AlignEdge::Left), v2(10.0, 50.0));
        assert_eq!(aligned_center(v2(50.0, 50.0), size, frame, AlignEdge::Bottom), v2(50.0, 195.0));
        assert_eq!(aligned_center(v2(5.0, 5.0), size, frame, AlignEdge::Middle), v2(5.0, 100.0));
    }
}

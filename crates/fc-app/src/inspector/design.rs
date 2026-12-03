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

mod bindings;
mod bulk;
mod component;
mod grid;
mod layout;
mod smart;
mod text;
mod tokens;

use super::{header, hint, section, section_with_action, wide_button};
use crate::app::FrankApp;
use crate::canvas::{self, arrange_menu::{ALIGN_CHOICES, Targets}};
use crate::design;
use crate::icons::Icon;
use tokens::{ColorToken, TokenContext};
use crate::theme;
use crate::tool::Tool;
use crate::widgets::{self, IconButtonSize};
use eframe::egui;
use fc_core::arrange::AlignEdge;
use fc_core::command::{ItemStyle, ItemTransform, ItemUpdate};
use fc_core::kinds::FrameCommand;
use fc_core::kinds::frame::{FRAME_PRESETS, FrameUpdate};
use fc_core::typography::{TextResize, TextTypography};
use fc_core::variables::{VariableModeSet, VariablesCommand};
use fc_core::{BoardId, Command, Id, Item, ItemKind, V2, v2};

/// Width of a number field when two share a row (X and Y, W and H).
// Two fields and their one-letter labels fit the panel's 208 px inside its 16 px insets.
const HALF_FIELD_WIDTH: f32 = 76.0;
/// Smallest and largest width or height typed in (world units).
const MIN_SIZE: f32 = 1.0;
const MAX_SIZE: f32 = 100_000.0;
const MAX_STROKE_WIDTH: f32 = 200.0;
const MAX_RADIUS: f32 = 10_000.0;
/// A new stroke's colour: near-black, Figma's default for an added stroke.
const NEW_STROKE_COLOR: fc_core::Rgba = fc_core::Rgba::rgb(0, 0, 0);

pub(super) fn panel(app: &mut FrankApp, ui: &mut egui::Ui) {
    if app.tool == Tool::Scale {
        section(ui, "Scale", |ui| design::scale::controls(app, ui));
        return;
    }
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
    let count = app.ws.project_info(app.current).variables.len();
    let mut wants_variables = false;
    section(ui, "Local variables", |ui| {
        let label = if count == 0 { "Open variables".to_owned() } else { format!("Open variables ({count})") };
        wants_variables = wide_button(ui, &label, true);
    });
    if wants_variables {
        design::variables::open(app);
    }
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
    bulk::sections(app, ui);
    smart::section_for(app, ui);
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
    let parent = parent_frame(app, id);
    let project_fonts = app.ws.project_info(board).fonts.clone();
    let mut commands = Vec::new();
    let palette = design::variables::palette(app);
    let mode = design::variables::mode_of(app, id);
    let tokens = TokenContext { board, palette: &palette, mode };
    header(ui, item.kind.label(), item.name.trim(), |_| {});
    if matches!(&item.kind, ItemKind::Frame(data) if !data.role.is_artboard()) {
        section(ui, "Position", |ui| position_rows(ui, &item, board, frame, &mut commands));
        section(ui, "Size", |ui| size_rows(ui, &item, board, &mut commands));
        for command in commands {
            canvas::emit(app, command);
        }
        export_section(app, ui);
        return;
    }
    component::section_for(app, ui, &item);
    // Order as Figma's UI3 (and the kit's G-03): Frame, Position, Layout, Appearance, Fill, Stroke, Effects.
    if let ItemKind::Frame(data) = &item.kind {
        section(ui, "Frame", |ui| {
            frame_rows(ui, &item, data.clips_content, board, &mut commands);
            mode_row(ui, &item, data.variable_mode.as_deref(), &tokens, &mut commands);
        });
    }
    section(ui, "Position", |ui| position_rows(ui, &item, board, frame, &mut commands));
    section(ui, "Layout", |ui| {
        size_rows(ui, &item, board, &mut commands);
        layout::frame_sizing_rows(ui, &item, board, &mut commands);
        if let Some(parent) = &parent {
            layout::child_rows(ui, &item, parent, board, &mut commands);
        }
    });
    if let ItemKind::Frame(data) = &item.kind {
        section_with_action(ui, "Auto layout", layout::header_action(data), |ui, response| {
            layout::auto_layout_rows(ui, &item, board, response.clicked(), &mut commands);
        });
    }
    section(ui, "Appearance", |ui| {
        appearance_rows(ui, &item, board, &mut commands);
        super::design_paint::blend(ui, &item, board, &mut commands);
    });
    if has_fill(&item.kind) {
        let add_fill = (Icon::Plus, "Add a fill: solid, gradient or image");
        section_with_action(ui, "Fill", add_fill, |ui, add| {
            // An icon's colour is its fill, bound as `color` (`fc_core::variables::TokenBindings`).
            let token = if matches!(item.kind, ItemKind::Icon(_)) { ColorToken::Text } else { ColorToken::Fill };
            let fill = tokens::color_row(ui, "Fill", &item, token, item.style.fill, &tokens, &mut commands);
            if let Some(fill) = fill {
                commands.push(Command::ItemStyle(ItemStyle { fill: Some(fill), ..style(board, id) }));
            }
            if fc_core::paint::takes_fills(&item.kind) {
                super::design_paint::extra_fills(app, ui, &item, add, &mut commands);
            }
        });
    }
    if !matches!(item.kind, ItemKind::Text { .. } | ItemKind::Group(_) | ItemKind::Icon(_)) {
        stroke_section(ui, &item, &tokens, &mut commands);
    }
    if let ItemKind::Icon(icon) = &item.kind {
        let mut wants_picker = false;
        section(ui, "Icon", |ui| {
            hint(ui, &icon.name);
            wants_picker = wide_button(ui, "Change icon…", true);
        });
        if wants_picker {
            design::icon_picker::open(app);
        }
    }
    if let ItemKind::Text { font_size, .. } = item.kind {
        section(ui, "Text", |ui| text::text_rows(ui, &item, font_size, &tokens, &project_fonts, &mut commands));
    }

    for command in commands {
        canvas::emit(app, command);
    }
    bindings::section_for(app, ui, &item, &palette);
    super::design_paint::item_sections(app, ui, &item);
    if let ItemKind::Frame(data) = &item.kind {
        let mut guide_commands = Vec::new();
        section_with_action(ui, "Layout guide", grid::guides_action(), |ui, response| {
            grid::guide_rows(ui, &item, data, board, response.clicked(), &mut guide_commands);
        });
        for command in guide_commands {
            canvas::emit(app, command);
        }
    }
    export_section(app, ui);
}

/// The frame `id` is directly inside, with its settings (for the child's sizing or constraints).
fn parent_frame(app: &mut FrankApp, id: Id) -> Option<fc_core::kinds::Frame> {
    let frames = app.design_ui.frames.refresh(&app.doc, app.current, app.doc_revision);
    let parent = frames.parent(id)?;
    match &app.doc.item(parent)?.kind {
        ItemKind::Frame(data) => Some(data.clone()),
        _ => None,
    }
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

/// W and H. On an auto-width text label, typing a width fixes it (auto height) and typing a height fixes both,
/// as a handle drag does (`design::text_box_for_resize`).
fn size_rows(ui: &mut egui::Ui, item: &Item, board: BoardId, commands: &mut Vec<Command>) {
    let mut size = item.transform.size;
    let mut changed = V2::ZERO;
    ui.horizontal(|ui| {
        let range = Some(MIN_SIZE..=MAX_SIZE);
        if number(ui, "W", &mut size.x, 1.0, range.clone()).changed() {
            changed.x = 1.0;
        }
        if number(ui, "H", &mut size.y, 1.0, range).changed() {
            changed.y = 1.0;
        }
    });
    if changed == V2::ZERO {
        return;
    }
    let is_auto_width_text = matches!(item.kind, ItemKind::Text { .. }) && !design::text_resizes_its_box(item);
    if is_auto_width_text {
        let resize = if changed.y == 0.0 { TextResize::AutoHeight } else { TextResize::Fixed };
        let typography = TextTypography { board, item: item.id, resize: Some(resize), ..Default::default() };
        commands.push(Command::TextTypography(typography));
    }
    // Paths scale their points with the box, as when a handle is dragged.
    let scale_content = matches!(item.kind, ItemKind::Path { .. });
    let resize = ItemTransform { size: Some(size), scale_content, ..transform(board, item.id) };
    commands.push(Command::ItemTransform(resize));
}

fn frame_rows(ui: &mut egui::Ui, item: &Item, clips_content: bool, board: BoardId, commands: &mut Vec<Command>) {
    let mut clips = clips_content;
    if widgets::switch(ui, &mut clips, "Clip content").changed() {
        let update = FrameUpdate { board, item: item.id, clips_content: Some(clips), is_cover: None };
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

/// The variable mode the frame and what it holds use (light, dark), or its parent's. Shown once the project has
/// variables (`variables_mode_set`).
fn mode_row(
    ui: &mut egui::Ui,
    item: &Item,
    current: Option<&str>,
    tokens: &TokenContext<'_>,
    commands: &mut Vec<Command>,
) {
    let palette = tokens.palette;
    if palette.is_empty() {
        return;
    }
    let labels: Vec<String> = palette.modes.iter().map(|mode| design::variables::mode_label(mode)).collect();
    // 0 is "inherit", then one option per mode.
    let mut options = vec![widgets::SelectOption { value: 0_usize, label: "Inherit mode" }];
    options.extend(labels.iter().enumerate().map(|(index, label)| widgets::SelectOption { value: index + 1, label }));
    let position = current.and_then(|mode| palette.modes.iter().position(|known| known == mode));
    let mut picked = position.map_or(0, |index| index + 1);
    let mut is_changed = false;
    widgets::property_row(ui, "Mode", |ui| {
        let width = ui.available_width();
        is_changed = widgets::select(ui, ("fc-frame-mode", item.id), &mut picked, &options, width).changed();
    });
    if !is_changed {
        return;
    }
    let mode = picked.checked_sub(1).and_then(|index| palette.modes.get(index)).cloned();
    let set = VariableModeSet { board: tokens.board, item: Some(item.id), mode };
    commands.push(Command::Variables(VariablesCommand::ModeSet(set)));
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
    if let ItemKind::Frame(frame) = &item.kind {
        frame_radius_row(ui, item, frame.radius, board, commands);
        return;
    }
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

/// A frame's corner radius, a `design_apply` update (no other command sets it).
fn frame_radius_row(ui: &mut egui::Ui, item: &Item, radius: f32, board: BoardId, commands: &mut Vec<Command>) {
    use fc_core::design_tree::apply::UpdateOp;
    use fc_core::design_tree::spec::NumberValue;
    use fc_core::design_tree::{DesignApply, DesignCommand, DesignOp, NodeProps, NodeRef};
    let mut radius = radius;
    ui.horizontal(|ui| {
        let field = egui::DragValue::new(&mut radius).speed(0.5).range(0.0..=MAX_RADIUS).fixed_decimals(0);
        if labelled(ui, "Radius", field).changed() {
            let props = NodeProps { radius: Some(NumberValue::Number(radius)), ..Default::default() };
            let ops = vec![DesignOp::Update(UpdateOp { node: NodeRef::Id(item.id), props })];
            commands.push(Command::Design(DesignCommand::Apply(DesignApply { board, ops })));
        }
    });
}

/// The Stroke section. Without a stroke it is only its title and a "+" (as Figma's), which adds a 1 px stroke in
/// the text colour; with one, its colour, width, position, dashes, caps and joins, and a "−" that removes it.
fn stroke_section(ui: &mut egui::Ui, item: &Item, tokens: &TokenContext<'_>, commands: &mut Vec<Command>) {
    let board = tokens.board;
    let has_stroke = item.style.stroke_width > 0.0 && item.style.stroke.0[3] > 0;
    if !has_stroke {
        section_with_action(ui, "Stroke", (Icon::Plus, "Add a stroke"), |_, add| {
            if add.clicked() {
                let stroke = Some(NEW_STROKE_COLOR);
                let update = ItemStyle { stroke, stroke_width: Some(1.0), ..style(board, item.id) };
                commands.push(Command::ItemStyle(update));
            }
        });
        return;
    }
    section_with_action(ui, "Stroke", (Icon::Minus, "Remove the stroke"), |ui, remove| {
        if remove.clicked() {
            commands.push(Command::ItemStyle(ItemStyle { stroke_width: Some(0.0), ..style(board, item.id) }));
            return;
        }
        stroke_rows(ui, item, tokens, commands);
        super::design_paint::stroke_style(ui, item, board, commands);
    });
}

fn stroke_rows(ui: &mut egui::Ui, item: &Item, tokens: &TokenContext<'_>, commands: &mut Vec<Command>) {
    let board = tokens.board;
    let picked = tokens::color_row(ui, "Colour", item, ColorToken::Stroke, item.style.stroke, tokens, commands);
    if let Some(stroke) = picked {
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

/// Kinds whose fill shows: everything but lines and text.
fn has_fill(kind: &ItemKind) -> bool {
    !matches!(kind, ItemKind::Text { .. } | ItemKind::Path { closed: false, .. } | ItemKind::Group(_))
}

/// The export presets of a selected frame (with "+" in the header), then "Export as SVG…", "Copy as SVG" and
/// "Code…" (HTML, CSS, Tailwind) for the selection (a frame brings what is inside it).
fn export_section(app: &mut FrankApp, ui: &mut egui::Ui) {
    let mut wants_file = false;
    let mut wants_copy = false;
    let mut wants_code = false;
    let mut presets = design::export_presets::Edit::default();
    let frame = design::export_presets::selected_frame(app);
    let app_ref: &FrankApp = app;
    let mut buttons = |ui: &mut egui::Ui| {
        wants_file = wide_button(ui, "Export as SVG…", true);
        wants_copy = wide_button(ui, "Copy as SVG", true);
        if !app_ref.sel.single().and_then(|id| app_ref.doc.item(id)).is_some_and(|item| {
            matches!(&item.kind, ItemKind::Frame(frame) if frame.role == fc_core::kinds::frame::FrameRole::Slice)
        }) {
            wants_code = wide_button(ui, "Code…", app_ref.sel.single().is_some());
        }
    };
    match frame {
        Some(frame) => section_with_action(ui, "Export", (Icon::Plus, "Add export"), |ui, add| {
            presets = design::export_presets::rows(app_ref, ui, frame, add.clicked());
            buttons(ui);
        }),
        None => section(ui, "Export", buttons),
    }
    for command in presets.commands {
        canvas::emit(app, command);
    }
    if let (true, Some(frame)) = (presets.wants_export, frame) {
        design::export_presets::export_now(app, frame);
    }
    if wants_code {
        design::code_export::open(app);
    }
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
    let original = f64::from(*value);
    let parse_result = std::cell::Cell::new(None);
    let mut field = egui::DragValue::new(value)
        .speed(speed)
        .fixed_decimals(0)
        .update_while_editing(false)
        .custom_parser(|input| {
            let result = widgets::number_entry::evaluate(input, original, false);
            parse_result.set(Some(result));
            result.ok()
        });
    if let Some(range) = range {
        field = field.range(range);
    }
    let response = labelled(ui, label, field);
    let error = response.id.with("number_error");
    ui.data_mut(|data| {
        if let Some(Err(message)) = parse_result.get() {
            data.insert_temp(error, message);
        } else if response.gained_focus() || response.changed() || parse_result.get().is_some() {
            data.remove::<&'static str>(error);
        }
    });
    if let Some(message) = ui.data(|data| data.get_temp::<&'static str>(error)) {
        let stroke = egui::Stroke::new(1.0, theme::danger());
        ui.painter().rect_stroke(response.rect, theme::RADIUS_SM, stroke, egui::StrokeKind::Inside);
        return response.on_hover_text(message);
    }
    response.on_hover_text("Enter a value or an expression, for example 10*2 or 50%.")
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

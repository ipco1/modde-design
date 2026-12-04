//! The right panel of a design space (kit G-03, `RightPanel/Design`): a header with the "Design" tab and the button
//! that hides the panel, and under it the sections of what is selected, each a 216 point column (`panel.rs`), with
//! number fields that carry their label inside (`rows.rs`). What it shows follows the tool and the selection:
//!
//! - the Frame tool, or nothing selected: the frame sizes (Desktop, Tablet, Phone) that add a frame, and the
//!   variables;
//! - one layer, in the kit's order: its component (G-06), Position (align to its frame, X and Y from its frame's
//!   corner, rotation with the turn and flip buttons), Layout (W, H, sizing, limits; Add auto layout on a frame's
//!   title), Auto layout (G-04), Text (G-05), Appearance (opacity, radius, the visibility and blend buttons), Fill,
//!   Stroke, Effects (G-08), then what the kit has no place for: Icon, Variables, Layout guide, Export, and the
//!   folded Constraints, Frame and Vector sections;
//! - several layers: align, group, mask and the booleans, and the shared fields (`bulk`).
//!
//! As in the rest of the inspector, widgets edit copies of the values and push a Command per change: `item_transform`
//! for position, size, rotation and opacity, `item_update` for the font size, `item_style` for the paint and the
//! font family and weight, `frame_update` for clipping, `layout_*` for auto layout, `layer_hide` for the eye,
//! `arrange_align` to align a selection.

mod bindings;
mod bulk;
mod component;
pub(super) mod corners;
pub(super) mod glyphs;
mod grid;
mod layout;
mod panel;
pub(super) mod rows;
mod selection_colors;
mod smart;
#[cfg(test)]
mod tests;
mod text;
pub(super) mod tokens;

use crate::app::FrankApp;
use crate::canvas::{self, arrange_menu::{ALIGN_CHOICES, Targets}};
use crate::design;
use crate::icons::Icon;
use crate::tool::Tool;
use crate::widgets::panel::HeaderAction;
use crate::widgets::{self, ButtonKind, ButtonSize, TooltipExt};
use eframe::egui;
use fc_core::arrange::AlignEdge;
use fc_core::command::{ItemStyle, ItemTransform};
use fc_core::design_tree::flip::FlipAxis;
use fc_core::kinds::frame::FRAME_PRESETS;
use fc_core::layers::{LayerCommand, LayerHide};
use fc_core::paint::{takes_effects, takes_fills};
use fc_core::variables::{VariableModeSet, VariablesCommand};
use fc_core::{BoardId, Command, Id, Item, ItemKind, V2, v2};
use panel::section_with_actions;
use tokens::{ColorToken, TokenContext};

pub(super) use panel::{folded_section, hint, section, section_with_action, wide_button};

/// Smallest and largest width or height typed in (world units).
const MIN_SIZE: f32 = 1.0;
const MAX_SIZE: f32 = 100_000.0;
const MAX_STROKE_WIDTH: f32 = 200.0;
const MAX_RADIUS: f32 = 10_000.0;
/// The hint of the fields that take an expression.
const EXPRESSION_TIP: &str = "Enter a value or an expression, for example 10*2 or 50%";

/// The Design panel: its header, then the sections under it in a scroll area.
pub(super) fn show(app: &mut FrankApp, ui: &mut egui::Ui) {
    ui.spacing_mut().item_spacing.y = 0.0;
    panel::header(app, ui);
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        sections(app, ui);
    });
}

fn sections(app: &mut FrankApp, ui: &mut egui::Ui) {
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
    let targets = Targets::of(app);
    let mut aligned = None;
    section(ui, &format!("{count} layers"), |ui| {
        rows::button_group(ui, |ui| {
            for align in &ALIGN_CHOICES {
                let can_align = targets.can_line_up();
                let button = ui.add_enabled_ui(can_align, |ui| rows::icon_button(ui, align.icon, align.label, false));
                if button.inner {
                    aligned = Some(align.value);
                }
            }
        });
    });
    bulk::sections(app, ui);
    component::combine_section(app, ui);
    smart::section_for(app, ui);
    super::design_paint::selection_sections(app, ui);
    selection_colors::section_for(app, ui);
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
    let page_colors = design::color::refresh_page_colors(ui.ctx(), &app.doc, board, app.doc_revision);
    let text_contrast = match item.kind {
        ItemKind::Text { .. } => fc_core::design_tree::check::text_contrast(&app.doc, id),
        _ => None,
    };
    let tokens = TokenContext { board, palette: &palette, mode, page_colors, text_contrast };
    let mut wants_flip = None;
    if matches!(&item.kind, ItemKind::Frame(data) if !data.role.is_artboard()) {
        section(ui, "Position", |ui| position_rows(ui, &item, board, frame, &mut commands, &mut wants_flip));
        section(ui, "Size", |ui| layout::size_rows(ui, &item, board, &mut commands));
        for command in commands {
            canvas::emit(app, command);
        }
        flip_if_asked(app, wants_flip);
        export_section(app, ui);
        return;
    }
    component::section_for(app, ui, &item);
    section(ui, "Position", |ui| position_rows(ui, &item, board, frame, &mut commands, &mut wants_flip));
    layout::layout_section(ui, &item, parent.as_ref(), board, &mut commands);
    if let ItemKind::Frame(data) = &item.kind
        && data.layout.is_some()
    {
        section_with_action(ui, "Auto layout", layout::header_action(), |ui, remove| {
            layout::auto_layout_rows(ui, &item, board, remove.clicked(), &mut commands);
        });
    }
    if let Some(parent) = parent.as_ref()
        && layout::has_constraints(&item, Some(parent))
    {
        section(ui, "Constraints", |ui| layout::constraint_rows(ui, &item, parent, board, &mut commands));
    }
    super::design_paint::shape_sections(app, ui, &item);
    if let ItemKind::Text { font_size, .. } = item.kind {
        text::text_section(ui, &item, font_size, (&tokens, &project_fonts), &mut commands);
    }
    appearance_section(ui, &item, board, &mut commands);
    fill_section(app, ui, &item, &tokens, &mut commands);
    if !matches!(item.kind, ItemKind::Text { .. } | ItemKind::Group(_) | ItemKind::Icon(_)) {
        super::design_paint::strokes::stroke_section(ui, &item, &tokens, &mut commands);
    }
    for command in std::mem::take(&mut commands) {
        canvas::emit(app, command);
    }
    super::design_paint::effects_sections(app, ui, &item);
    selection_colors::section_for(app, ui);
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
    bindings::section_for(app, ui, &item, &palette);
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
    super::design_paint::projection_export(app, ui, &item);
    folded_sections(app, ui, &item, &tokens, &mut commands);
    for command in commands {
        canvas::emit(app, command);
    }
    flip_if_asked(app, wants_flip);
}

/// What the kit has no place for, folded at the end: a frame's size presets and variable mode, a vector's actions.
fn folded_sections(
    app: &mut FrankApp,
    ui: &mut egui::Ui,
    item: &Item,
    tokens: &TokenContext<'_>,
    commands: &mut Vec<Command>,
) {
    let board = tokens.board;
    if let ItemKind::Frame(data) = &item.kind {
        folded_section(ui, "Frame", |ui| {
            preset_rows(ui, item, board, commands);
            mode_row(ui, item, data.variable_mode.as_deref(), tokens, commands);
        });
    }
    super::design_paint::vector_section(app, ui, item);
}

/// Mirrors the layer, when its flip button was clicked.
fn flip_if_asked(app: &mut FrankApp, wants_flip: Option<FlipAxis>) {
    if let Some(axis) = wants_flip {
        design::keys::flip_selection(app, axis);
    }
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

pub(super) fn style(board: BoardId, item: Id) -> ItemStyle {
    ItemStyle { board, item, ..Default::default() }
}

fn transform(board: BoardId, item: Id) -> ItemTransform {
    ItemTransform { board, item, ..Default::default() }
}

/// Align to the frame, then X and Y of the item's top-left corner from the frame's (or the board's origin), then
/// rotation with the turn and flip buttons.
fn position_rows(
    ui: &mut egui::Ui,
    item: &Item,
    board: BoardId,
    frame: Option<fc_core::Aabb>,
    commands: &mut Vec<Command>,
    wants_flip: &mut Option<FlipAxis>,
) {
    let bounds = item.transform.aabb();
    let size = bounds.max - bounds.min;
    if let Some(frame) = frame {
        rows::button_group(ui, |ui| {
            for align in &ALIGN_CHOICES {
                if rows::icon_button(ui, align.icon, align.label, false) {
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
    rows::row(ui, |ui| {
        let width = rows::half(ui);
        let field = |label| rows::Num::text(label).tip(EXPRESSION_TIP);
        is_moved |= rows::number(ui, ("fc-design-x", item.id), &mut corner.x, &field("X"), width);
        is_moved |= rows::number(ui, ("fc-design-y", item.id), &mut corner.y, &field("Y"), width);
    });
    if is_moved {
        let pos = origin + corner + size * 0.5;
        commands.push(Command::ItemTransform(ItemTransform { pos: Some(pos), ..transform(board, item.id) }));
    }
    let mut degrees = item.transform.rotation.to_degrees();
    rows::row(ui, |ui| {
        let width = rows::half(ui);
        let field = rows::Num::glyph(glyphs::angle).suffix("°").tip("Rotation in degrees");
        if rows::number(ui, ("fc-design-rotation", item.id), &mut degrees, &field, width) {
            commands.push(design::keys::set_rotation_command(board, item, degrees.to_radians()));
        }
        rows::button_group(ui, |ui| {
            for (turn, icon, tooltip) in QUARTER_TURNS {
                if rows::icon_button(ui, icon, tooltip, false) {
                    let rotation = turned_a_quarter(item.transform.rotation, turn);
                    commands.push(design::keys::set_rotation_command(board, item, rotation));
                }
            }
            if rows::icon_button(ui, Icon::FlipHorizontal, "Flip horizontal (Shift+H)", false) {
                *wants_flip = Some(FlipAxis::Horizontal);
            }
            if rows::icon_button(ui, Icon::FlipVertical, "Flip vertical (Shift+V)", false) {
                *wants_flip = Some(FlipAxis::Vertical);
            }
        });
    });
}

/// Which way a quarter turn goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Turn {
    Clockwise,
    CounterClockwise,
}

/// The two turn buttons of the Position section, in the kit's order (`Position actions`).
const QUARTER_TURNS: [(Turn, Icon, &str); 2] = [
    (Turn::Clockwise, Icon::ArrowArcRight, "Rotate 90° clockwise"),
    (Turn::CounterClockwise, Icon::ArrowArcLeft, "Rotate 90° counterclockwise"),
];

/// A rotation turned a quarter, kept between nothing and a full turn (radians). It is the `rotation` the layer's
/// `item_transform` takes, so an agent turns a layer the same way.
fn turned_a_quarter(rotation: f32, turn: Turn) -> f32 {
    let quarter = match turn {
        Turn::Clockwise => std::f32::consts::FRAC_PI_2,
        Turn::CounterClockwise => -std::f32::consts::FRAC_PI_2,
    };
    (rotation + quarter).rem_euclid(std::f32::consts::TAU)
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

/// The size presets of a frame, as small buttons that resize it.
fn preset_rows(ui: &mut egui::Ui, item: &Item, board: BoardId, commands: &mut Vec<Command>) {
    ui.horizontal_wrapped(|ui| {
        for preset in FRAME_PRESETS {
            let tooltip = format!("{} × {}", preset.size.x, preset.size.y);
            let button = widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, preset.name);
            if button.tooltip(&tooltip).clicked() {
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

/// Appearance: opacity and radius (`corners.rs`), the eye that hides the layer and the blend mode menu.
fn appearance_section(ui: &mut egui::Ui, item: &Item, board: BoardId, commands: &mut Vec<Command>) {
    let has_blend_menu = takes_effects(&item.kind);
    let (eye, eye_tooltip) =
        if item.is_hidden { (Icon::EyeSlash, "Show the layer") } else { (Icon::Eye, "Hide the layer") };
    // The first action is the rightmost: the blend button, then the eye.
    let mut actions = Vec::new();
    if has_blend_menu {
        actions.push(HeaderAction::new(Icon::DropHalf, "Blend mode").on(super::design_paint::has_blend(item)));
    }
    actions.push(HeaderAction::new(eye, eye_tooltip).on(item.is_hidden));
    section_with_actions(ui, "Appearance", &actions, |ui, responses| {
        let eye_response = &responses[usize::from(has_blend_menu)];
        if eye_response.clicked() {
            let hide = LayerHide { board, items: vec![item.id], is_hidden: !item.is_hidden };
            commands.push(Command::Layer(LayerCommand::Hide(hide)));
        }
        if has_blend_menu {
            super::design_paint::blend_menu(&responses[0], item, board, commands);
        }
        corners::appearance_rows(ui, item, board, commands);
    });
}

/// Fill: the layer's own colour (a text's colour is its fill, as the kit has it), then the fills painted over it.
/// The palette button lists the project's colour variables for the first row, the "+" adds a fill.
fn fill_section(
    app: &mut FrankApp,
    ui: &mut egui::Ui,
    item: &Item,
    tokens: &TokenContext<'_>,
    commands: &mut Vec<Command>,
) {
    let is_text = matches!(item.kind, ItemKind::Text { .. });
    if !has_fill(&item.kind) && !is_text {
        return;
    }
    let board = tokens.board;
    // An icon's colour is its fill, bound as `color` (`fc_core::variables::TokenBindings`).
    let token = if is_text || matches!(item.kind, ItemKind::Icon(_)) { ColorToken::Text } else { ColorToken::Fill };
    let color = if is_text { item.style.text_color } else { item.style.fill };
    // The first action is the rightmost: the "+", then the palette.
    let actions = [
        HeaderAction::new(Icon::Plus, "Add a fill: solid, gradient or image"),
        HeaderAction::new(Icon::Palette, "Apply a variable"),
    ];
    section_with_actions(ui, "Fill", &actions, |ui, responses| {
        let bound = tokens::bound_name(item, token);
        tokens::variable_list(&responses[1], item, token, color, bound.as_deref(), tokens, commands);
        // A shape's own fill is a row of its own, with its eye and minus; a removed one leaves only the fills over
        // it. A text's colour is its fill and has neither.
        let own_fill = if is_text { Some((color, true)) } else { fc_core::paint::first_fill(item) };
        if let Some((own_color, is_visible)) = own_fill {
            let buttons = if is_text {
                rows::PaintButtons::default()
            } else {
                rows::PaintButtons { eye: Some(is_visible), can_remove: true }
            };
            let row = tokens::color_row(ui, item, token, own_color, tokens, (&mut *commands, buttons));
            if row.is_eye_clicked {
                let update = fc_core::paint::PaintUpdate {
                    board,
                    item: item.id,
                    is_fill_visible: Some(!is_visible),
                    ..Default::default()
                };
                commands.push(Command::Paint(fc_core::paint::PaintCommand::Update(update)));
            }
            if row.is_remove_clicked {
                commands.push(Command::ItemStyle(ItemStyle { fill: Some(fc_core::Rgba::TRANSPARENT), ..style(board, item.id) }));
            }
            if let Some(picked) = row.picked {
                let update = if is_text {
                    ItemStyle { text_color: Some(picked), ..style(board, item.id) }
                } else {
                    ItemStyle { fill: Some(picked), ..style(board, item.id) }
                };
                commands.push(Command::ItemStyle(update));
            }
        }
        if takes_fills(&item.kind) || is_text {
            super::design_paint::extra_fills(app, ui, item, &responses[0], commands);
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
        wants_file = rows::small_wide_button(ui, "Export as SVG…", true);
        wants_copy = rows::small_wide_button(ui, "Copy as SVG", true);
        if !app_ref.sel.single().and_then(|id| app_ref.doc.item(id)).is_some_and(|item| {
            matches!(&item.kind, ItemKind::Frame(frame) if frame.role == fc_core::kinds::frame::FrameRole::Slice)
        }) {
            wants_code = rows::small_wide_button(ui, "Code…", app_ref.sel.single().is_some());
        }
    };
    match frame {
        Some(frame) => section_with_action(ui, "Export", (Icon::Plus, "Add export"), |ui, add| {
            presets = design::export_presets::rows(app_ref, ui, frame, add.clicked());
            buttons(ui);
        }),
        None => section(ui, "Export", buttons),
    }
    // K1.4: the frame's images and logos as files, with the presets chosen here (not kept on the frame).
    let mut assets_export = None;
    if let Some(frame) = frame
        && design::export_assets::has_assets(app_ref, ui.ctx(), frame)
    {
        assets_export = section(ui, "Export assets", |ui| design::export_assets::rows(app_ref, ui, frame));
    }
    for command in presets.commands {
        canvas::emit(app, command);
    }
    if let (Some(asset_presets), Some(frame)) = (assets_export, frame) {
        design::export_assets::export_now(app, frame, &asset_presets);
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

#[cfg(test)]
mod unit_tests {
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

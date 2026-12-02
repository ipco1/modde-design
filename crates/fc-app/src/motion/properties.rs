//! Motion's properties panel on the right (MO6, pen M-02, M-06): the **Output** section at the top (Add to queue,
//! Export, the summary line, format and resolution, and what the format can't carry, MO22.4.1), the composition
//! settings (duration, fps, repeat), and for a
//! selected layer Design's properties at the playhead with a key diamond each (MO6.3): Transform (position, scale,
//! rotation, opacity), Appearance (corner radius), Fill, and Layer (orient along path, track matte, parent; pen
//! `Props/Layer` in `Motion · MOA10 + MOA11`, the same menus as the layer row's cells).
//!
//! A field shows the design value with the animation at the playhead (design + key); typing in it sends the
//! difference as a key (`edit::set_value`). A diamond is empty when the property isn't animated, an outline when it
//! is but has no key at the playhead, filled when it has one; clicking it adds or removes that key.

use super::edit;
use crate::app::FrankApp;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize, SelectOption};
use eframe::egui::{self, Rect, Sense, Ui, Vec2, vec2};
use fc_core::motion::apply::CompositionUpdate;
use fc_core::motion::composition::{Composition, KeyValue, Property, Repeat};
use fc_core::motion::output::{self, CompatibilityNote, ExportFormat};
use fc_core::{Id, ItemKind};

const FIELD_WIDTH: f32 = 120.0;
const DIAMOND_SIZE: f32 = 12.0;
/// The frame rates the FPS field offers (MO22.2).
const FPS_CHOICES: [f32; 6] = [24.0, 25.0, 30.0, 50.0, 60.0, 120.0];
/// The resolutions the output offers (MO22.3).
const SCALES: [(f32, &str); 4] = [(0.5, "0.5×"), (1.0, "1×"), (2.0, "2×"), (3.0, "3×")];
const NOTE_ICON_SIZE: f32 = 12.0;

/// The output section's compatibility notes, worked out again only when the board, the composition or its format
/// change (they walk every layer of the frame).
#[derive(Default)]
pub struct NotesCache {
    /// The board revision, composition frame and format the notes are for.
    key: Option<(u64, Id, ExportFormat)>,
    pub(super) notes: Vec<CompatibilityNote>,
}

pub fn show(app: &mut FrankApp, ui: &mut Ui) {
    ui.add_space(8.0);
    let Some(composition) = super::composition(app).cloned() else {
        ui.add_space(8.0);
        ui.label(egui::RichText::new("Open a composition to see its output and layers").color(theme::text_secondary()));
        return;
    };
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        output(app, ui, &composition);
        widgets::separator(ui);
        composition_section(app, ui, &composition);
        super::component::main_line(ui, &app.doc, &composition);
        let selected = edit::selected_nodes(app);
        if let [node] = selected.as_slice() {
            widgets::separator(ui);
            layer_sections(app, ui, &composition, *node);
        } else if selected.len() > 1 {
            widgets::separator(ui);
            ui.label(egui::RichText::new(format!("{} layers selected", selected.len())).color(theme::text_secondary()));
        }
    });
}

/// MO6.1: the actions first, then the summary of what a render makes, then format and resolution.
fn output(app: &mut FrankApp, ui: &mut Ui, composition: &Composition) {
    widgets::section_header(ui, "Output", None);
    ui.horizontal(|ui| {
        let queue = widgets::button(ui, ButtonKind::Primary, ButtonSize::Medium, Some(Icon::ListPlus), "Add to queue")
            .on_hover_text("Add to the render queue (Ctrl+M)");
        if queue.clicked() {
            super::render::add_to_queue(app);
        }
        let export = widgets::button(ui, ButtonKind::Secondary, ButtonSize::Medium, Some(Icon::Export), "Export")
            .on_hover_text("Render now with these settings");
        if export.clicked() {
            super::render::export_now(app);
        }
    });
    let frame_size = app.doc.item(composition.frame).map(|item| item.transform.size).unwrap_or_default();
    let (width, height) = fc_core::motion::output::pixel_size(frame_size.x, frame_size.y, composition.output.scale, composition.output.format);
    let summary = format!(
        "{} · {width} × {height} · {} fps · {:.1} s",
        composition.output.format.short_label(),
        composition.fps,
        composition.duration_ms / 1_000.0
    );
    ui.label(egui::RichText::new(summary).font(theme::regular(theme::UI_XS)).color(theme::text_secondary()));
    let mut format = composition.output.format;
    let formats: Vec<SelectOption<'_, ExportFormat>> =
        ExportFormat::ALL.iter().map(|format| SelectOption { value: *format, label: format.label() }).collect();
    let changed = widgets::property_row(ui, "Format", |ui| widgets::select(ui, "motion-format", &mut format, &formats, FIELD_WIDTH).changed());
    if changed {
        edit::update_composition(app, CompositionUpdate { format: Some(format), ..Default::default() });
    }
    let mut scale = composition.output.scale;
    let scales: Vec<SelectOption<'_, f32>> = SCALES.iter().map(|(value, label)| SelectOption { value: *value, label }).collect();
    let changed = widgets::property_row(ui, "Resolution", |ui| widgets::select(ui, "motion-scale", &mut scale, &scales, FIELD_WIDTH).changed());
    if changed {
        edit::update_composition(app, CompositionUpdate { scale: Some(scale), ..Default::default() });
    }
    compatibility_notes(app, ui, composition);
}

/// MO22.4.1: what the chosen format won't carry, under the format, before the user exports.
fn compatibility_notes(app: &mut FrankApp, ui: &mut Ui, composition: &Composition) {
    let key = (app.doc_revision, composition.frame, composition.output.format);
    let cache = &mut app.motion_ui.output_notes;
    if cache.key != Some(key) {
        cache.notes = output::compatibility(&app.doc, composition, composition.output.format);
        cache.key = Some(key);
    }
    for note in &app.motion_ui.output_notes.notes {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            crate::icons::icon(ui, Icon::Info, NOTE_ICON_SIZE, theme::text_secondary());
            let text = egui::RichText::new(&note.note)
                .font(theme::regular(theme::UI_XS))
                .color(theme::text_secondary());
            ui.add(egui::Label::new(text).wrap());
        });
    }
}

/// MO6.2: duration, fps and repeat (Ctrl+K opens nothing else: the settings live here).
fn composition_section(app: &mut FrankApp, ui: &mut Ui, composition: &Composition) {
    widgets::section_header(ui, "Composition", None);
    let mut duration_ms = composition.duration_ms;
    let changed = widgets::property_row(ui, "Duration", |ui| {
        let drag = egui::DragValue::new(&mut duration_ms).range(1.0..=60_000.0).speed(10.0).suffix(" ms");
        widgets::drag_value(ui, drag, FIELD_WIDTH).changed()
    });
    if changed {
        edit::update_composition(app, CompositionUpdate { duration_ms: Some(duration_ms), ..Default::default() });
    }
    let mut fps = composition.fps;
    let labels: Vec<String> = FPS_CHOICES.iter().map(|fps| format!("{fps}")).collect();
    let options: Vec<SelectOption<'_, f32>> =
        FPS_CHOICES.iter().zip(&labels).map(|(value, label)| SelectOption { value: *value, label }).collect();
    let changed = widgets::property_row(ui, "FPS", |ui| widgets::select(ui, "motion-fps", &mut fps, &options, FIELD_WIDTH).changed());
    if changed {
        edit::update_composition(app, CompositionUpdate { fps: Some(fps), ..Default::default() });
    }
    let mut repeat = composition.repeat;
    let segments = [
        widgets::Segment::new(Repeat::Once, widgets::SegmentContent::Text("Once")),
        widgets::Segment::new(Repeat::Loop, widgets::SegmentContent::Text("Loop")),
        widgets::Segment::new(Repeat::PingPong, widgets::SegmentContent::Text("Ping-pong")),
    ];
    ui.label(egui::RichText::new("Repeat").font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
    if widgets::segmented(ui, &mut repeat, &segments).changed() {
        edit::update_composition(app, CompositionUpdate { repeat: Some(repeat), ..Default::default() });
    }
}

/// One animatable property row: label, diamond, value field(s).
struct Row {
    label: &'static str,
    property: Property,
    /// The number the field shows for a relative key value, and back.
    shown: fn(f32, &Base) -> f32,
    stored: fn(f32, &Base) -> f32,
    suffix: &'static str,
    speed: f64,
}

/// The design values a row adds the animation to.
struct Base {
    /// The node's top-left corner relative to the composition's frame.
    left: f32,
    top: f32,
    rotation_degrees: f32,
    opacity: f32,
    radius: f32,
}

const ROWS: [Row; 6] = [
    Row { label: "X", property: Property::X, shown: |value, base| base.left + value, stored: |shown, base| shown - base.left, suffix: "", speed: 1.0 },
    Row { label: "Y", property: Property::Y, shown: |value, base| base.top + value, stored: |shown, base| shown - base.top, suffix: "", speed: 1.0 },
    Row { label: "Scale", property: Property::Scale, shown: |value, _| value * 100.0, stored: |shown, _| shown / 100.0, suffix: " %", speed: 0.5 },
    Row {
        label: "Rotation",
        property: Property::Rotation,
        shown: |value, base| base.rotation_degrees + value,
        stored: |shown, base| shown - base.rotation_degrees,
        suffix: "°",
        speed: 0.5,
    },
    Row {
        label: "Opacity",
        property: Property::Opacity,
        shown: |value, base| base.opacity * value * 100.0,
        stored: |shown, base| if base.opacity > 0.0 { shown / 100.0 / base.opacity } else { 1.0 },
        suffix: " %",
        speed: 0.5,
    },
    Row { label: "Radius", property: Property::Radius, shown: |value, base| base.radius + value, stored: |shown, base| shown - base.radius, suffix: "", speed: 0.5 },
];

fn layer_sections(app: &mut FrankApp, ui: &mut Ui, composition: &Composition, node: Id) {
    let Some(item) = app.doc.item(node) else { return };
    let frame_corner = app.doc.item(composition.frame).map(|frame| frame.transform.aabb().min).unwrap_or_default();
    let corner = item.transform.aabb().min;
    let radius = match &item.kind {
        ItemKind::Rect { radius } => Some(*radius),
        ItemKind::Frame(frame) => Some(frame.radius),
        _ => None,
    };
    let base = Base {
        left: corner.x - frame_corner.x,
        top: corner.y - frame_corner.y,
        rotation_degrees: item.transform.rotation.to_degrees(),
        opacity: item.transform.opacity,
        radius: radius.unwrap_or(0.0),
    };
    let name = item.name.clone();
    ui.label(egui::RichText::new(name).font(theme::semibold(theme::UI_MD)).color(theme::text_primary()));
    super::component::instance_section(app, ui, composition, node);
    widgets::section_header(ui, "Transform", None);
    for row in &ROWS[..5] {
        property_row(app, ui, composition, node, row, &base);
    }
    if radius.is_some() {
        widgets::section_header(ui, "Appearance", None);
        property_row(app, ui, composition, node, &ROWS[5], &base);
    }
    widgets::section_header(ui, "Fill", None);
    fill_row(app, ui, composition, node);
    widgets::section_header(ui, "Layer", None);
    layer_switches(app, ui, composition, node);
}

/// The Layer section: Orient along path, the matte (source, mode, show the source) and the parent. Each change is
/// one `layer_update` on the selected layers (the parent on this layer only, as the row's pick whip does).
fn layer_switches(app: &mut FrankApp, ui: &mut Ui, composition: &Composition, node: Id) {
    use super::edit::LayerSwitch;
    use super::timeline::switches;
    use fc_core::motion::composition::{Matte, MatteMode};
    let layer = composition.layer(node);
    let matte = layer.and_then(|layer| layer.matte);
    let parent = layer.and_then(|layer| layer.parent);
    let mut picked: Option<LayerSwitch> = None;
    let mut is_parent_pick = false;
    let name_of = |id: Id| app.doc.item(id).map_or_else(|| format!("Layer {id}"), |item| item.name.clone());
    ui.horizontal(|ui| {
        ui.add_sized(vec2(64.0, theme::FIELD_HEIGHT), egui::Label::new(egui::RichText::new("Orient").color(theme::text_secondary())));
        let mut is_on = layer.is_some_and(|layer| layer.orient_along_path);
        if widgets::switch(ui, &mut is_on, "Along path").changed() {
            picked = Some(LayerSwitch::Orient(is_on));
        }
    });
    ui.horizontal(|ui| {
        ui.add_sized(vec2(64.0, theme::FIELD_HEIGHT), egui::Label::new(egui::RichText::new("Matte").color(theme::text_secondary())));
        let source = matte.map_or_else(|| "None".to_owned(), |matte| name_of(matte.source));
        widgets::select_menu(ui, ("props-matte", node), &source, FIELD_WIDTH * 0.5 + 16.0, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            if let Some(switch) = switches::matte_menu(app, ui, composition, node) {
                picked = Some(switch);
                ui.close();
            }
        });
        let Some(matte) = matte else { return };
        let mut mode = matte.mode;
        let options: Vec<SelectOption<'_, MatteMode>> =
            MatteMode::ALL.iter().map(|mode| SelectOption { value: *mode, label: mode.label() }).collect();
        if widgets::select(ui, ("props-matte-mode", node), &mut mode, &options, FIELD_WIDTH * 0.5 + 16.0).changed() {
            picked = Some(matte_switch(Matte { mode, ..matte }));
        }
    });
    if let Some(matte) = matte {
        ui.horizontal(|ui| {
            ui.add_space(68.0);
            let mut is_shown = matte.is_source_shown;
            if widgets::checkbox(ui, &mut is_shown, "Show the source").changed() {
                picked = Some(matte_switch(Matte { is_source_shown: is_shown, ..matte }));
            }
        });
    }
    ui.horizontal(|ui| {
        ui.add_sized(vec2(64.0, theme::FIELD_HEIGHT), egui::Label::new(egui::RichText::new("Parent").color(theme::text_secondary())));
        let label = parent.map_or_else(|| "None".to_owned(), name_of);
        widgets::select_menu(ui, ("props-parent", node), &label, FIELD_WIDTH + 32.0, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            if let Some(switch) = switches::parent_menu(app, ui, composition, node) {
                picked = Some(switch);
                is_parent_pick = true;
                ui.close();
            }
        });
    });
    let Some(switch) = picked else { return };
    let selected = edit::selected_nodes(app);
    let nodes = if is_parent_pick || !selected.contains(&node) { vec![node] } else { selected };
    edit::update_layers(app, &nodes, switch);
}

fn matte_switch(matte: fc_core::motion::composition::Matte) -> edit::LayerSwitch {
    edit::LayerSwitch::Matte(Some(fc_core::motion::apply::MatteInput {
        source: fc_core::design_tree::NodeRef::Id(matte.source),
        mode: matte.mode,
        is_source_shown: matte.is_source_shown,
    }))
}

fn property_row(app: &mut FrankApp, ui: &mut Ui, composition: &Composition, node: Id, row: &Row, base: &Base) {
    let time_ms = app.motion_ui.playhead_ms;
    let KeyValue::Number(value) = edit::current_value(app, composition, node, row.property, time_ms) else { return };
    let mut shown = (row.shown)(value, base);
    let state = diamond_state(composition, node, row.property, time_ms);
    let mut toggled = false;
    let mut changed = false;
    ui.horizontal(|ui| {
        toggled = diamond(ui, state, row.label).clicked();
        ui.add_sized(vec2(64.0, theme::FIELD_HEIGHT), egui::Label::new(egui::RichText::new(row.label).color(theme::text_secondary())));
        let drag = egui::DragValue::new(&mut shown).speed(row.speed).suffix(row.suffix).max_decimals(1);
        changed = widgets::drag_value(ui, drag, FIELD_WIDTH).changed();
    });
    if toggled {
        edit::toggle_key(app, node, row.property);
    } else if changed {
        let stored = (row.stored)(shown, base);
        let has_design_edit = matches!(row.property, Property::X | Property::Y | Property::Rotation | Property::Opacity);
        let design_step = if has_design_edit { Some(design_change(row.property, value, stored)) } else { None };
        edit::set_value(app, node, row.property, edit::Change { key: KeyValue::Number(stored), design_step });
    }
}

/// What a design edit of `property` receives: the step for a move or a turn, the factor for opacity.
fn design_change(property: Property, before: f32, after: f32) -> f32 {
    match property {
        Property::Opacity if before > 0.0 => after / before,
        Property::Opacity => after,
        _ => after - before,
    }
}

fn fill_row(app: &mut FrankApp, ui: &mut Ui, composition: &Composition, node: Id) {
    let time_ms = app.motion_ui.playhead_ms;
    let KeyValue::Color(color) = edit::current_value(app, composition, node, Property::Fill, time_ms) else { return };
    let state = diamond_state(composition, node, Property::Fill, time_ms);
    let mut toggled = false;
    let mut picked = None;
    ui.horizontal(|ui| {
        toggled = diamond(ui, state, "Fill").clicked();
        let mut rgba = egui::Color32::from_rgba_unmultiplied(color.0[0], color.0[1], color.0[2], color.0[3]);
        if ui.color_edit_button_srgba(&mut rgba).changed() {
            let [red, green, blue, alpha] = rgba.to_srgba_unmultiplied();
            picked = Some(fc_core::Rgba([red, green, blue, alpha]));
        }
        ui.label(egui::RichText::new(fc_core::design_tree::hex(color)).font(theme::mono(theme::UI_SM)));
    });
    if toggled {
        edit::toggle_key(app, node, Property::Fill);
    } else if let Some(color) = picked {
        edit::set_value(app, node, Property::Fill, edit::Change { key: KeyValue::Color(color), design_step: None });
    }
}

/// A property's key state at the playhead (MO6.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiamondState {
    NotAnimated,
    Animated,
    KeyHere,
}

pub fn diamond_state(composition: &Composition, node: Id, property: Property, time_ms: f32) -> DiamondState {
    if edit::has_key_at(composition, node, property, time_ms) {
        DiamondState::KeyHere
    } else if edit::is_animated(composition, node, property) {
        DiamondState::Animated
    } else {
        DiamondState::NotAnimated
    }
}

/// The key diamond button: empty, accent outline, or accent filled.
pub fn diamond(ui: &mut Ui, state: DiamondState, label: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(theme::ICON_BUTTON_SIZE), Sense::click());
    let tooltip = match state {
        DiamondState::NotAnimated => format!("Animate {label}: add a key at the playhead"),
        DiamondState::Animated => format!("Add a {label} key at the playhead"),
        DiamondState::KeyHere => format!("Remove the {label} key at the playhead"),
    };
    let response = response.on_hover_text(tooltip);
    paint_diamond(ui.painter(), Rect::from_center_size(rect.center(), Vec2::splat(DIAMOND_SIZE)), state, response.hovered());
    response
}

pub fn paint_diamond(painter: &egui::Painter, rect: Rect, state: DiamondState, is_hovered: bool) {
    let center = rect.center();
    let half = rect.width() * 0.5;
    let points = vec![center + vec2(0.0, -half), center + vec2(half, 0.0), center + vec2(0.0, half), center + vec2(-half, 0.0)];
    let accent = theme::accent();
    let (fill, stroke) = match state {
        DiamondState::NotAnimated => {
            let color = if is_hovered { theme::icon_default() } else { theme::icon_secondary() };
            (egui::Color32::TRANSPARENT, egui::Stroke::new(1.0, color))
        }
        DiamondState::Animated => (egui::Color32::TRANSPARENT, egui::Stroke::new(1.5, accent)),
        DiamondState::KeyHere => (accent, egui::Stroke::new(1.5, accent)),
    };
    painter.add(egui::Shape::convex_polygon(points, fill, stroke));
}

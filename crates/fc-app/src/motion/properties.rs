//! Motion's properties panel on the right (MO6, pen M-02, M-06): the **Output** section at the top (Add to queue,
//! Export, the summary line, format and resolution, and what the format can't carry, MO22.4.1), the composition
//! settings (duration, fps, repeat), and for a
//! selected layer Design's properties at the playhead with a key diamond each (MO6.3): Transform (position, scale,
//! rotation, opacity), Appearance (corner radius), Fill, and Layer (orient along path, track matte, parent:
//! `layer_section.rs`).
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
use fc_core::design_tree::spec::ColorValue;
use fc_core::motion::apply::CompositionUpdate;
use fc_core::motion::composition::{Composition, KeyValue, Property, Repeat};
use fc_core::motion::output::{self, CompatibilityNote, ExportFormat};
use fc_core::{Id, ItemKind};

mod transform_rows;

const FIELD_WIDTH: f32 = 120.0;
const DIAMOND_SIZE: f32 = 12.0;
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
        widgets::separator(ui);
        super::blur_section::show(app, ui, &composition);
        super::component::main_line(ui, &app.doc, &composition);
        if app.doc.item(composition.frame).is_some_and(fc_core::components::is_main) {
            super::transition::section(app, ui, &composition);
        }
        let selected = edit::selected_nodes(app);
        if let [node] = selected.as_slice() {
            widgets::separator(ui);
            layer_sections(app, ui, &composition, *node);
        } else if selected.len() > 1 {
            widgets::separator(ui);
            ui.label(egui::RichText::new(format!("{} layers selected", selected.len())).color(theme::text_secondary()));
        }
        super::timeline::key_time::section(app, ui);
        super::timing::keyframe_section(app, ui);
    });
}

/// MO6.1: the actions first, then the summary of what a render makes, then format and resolution.
fn output(app: &mut FrankApp, ui: &mut Ui, composition: &Composition) {
    widgets::section_header(ui, "Output", None);
    ui.horizontal(|ui| {
        let queue = widgets::button(ui, ButtonKind::Primary, ButtonSize::Medium, Some(Icon::ListPlus), "Add to queue")
            .on_hover_text(crate::shortcuts::with_hint("Add to the render queue", "motion.add_to_render_queue"));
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
    let output_settings = composition.output;
    let (width, height) = output::render_size(
        frame_size.x,
        frame_size.y,
        output_settings.scale,
        output_settings.fixed_size,
        output_settings.format,
    );
    let length = match super::output_ui::range_summary(composition, output_settings.range, composition.fps) {
        Ok(text) => text,
        Err(error) => error,
    };
    let summary = format!(
        "{} · {width} × {height} · {} fps · {length}",
        output_settings.format.short_label(),
        composition.fps,
    );
    ui.label(egui::RichText::new(summary).font(theme::regular(theme::UI_XS)).color(theme::text_secondary()));
    let mut format = composition.output.format;
    let formats: Vec<SelectOption<'_, ExportFormat>> =
        ExportFormat::ALL.iter().map(|format| SelectOption { value: *format, label: format.label() }).collect();
    let changed = widgets::property_row(ui, "Format", |ui| widgets::select(ui, "motion-format", &mut format, &formats, FIELD_WIDTH).changed());
    if changed {
        edit::update_composition(app, CompositionUpdate { format: Some(format), ..Default::default() });
    }
    let picked = widgets::property_row(ui, "Resolution", |ui| {
        let (scale, fixed) = (composition.output.scale, composition.output.fixed_size);
        super::output_ui::resolution(ui, "motion-scale", FIELD_WIDTH, scale, fixed, frame_size)
    });
    match picked {
        Some(super::output_ui::SizeChoice::Scale(scale)) => {
            let clear = Some(None);
            edit::update_composition(app, CompositionUpdate { scale: Some(scale), fixed_size: clear, ..Default::default() });
        }
        Some(super::output_ui::SizeChoice::Fixed(size)) => {
            edit::update_composition(app, CompositionUpdate { fixed_size: Some(Some(size)), ..Default::default() });
        }
        None => {}
    }
    range_row(app, ui, composition);
    compatibility_notes(app, ui, composition);
}

/// MO22.1: what a render of this composition draws by default (queue items and Export start from it).
fn range_row(app: &mut FrankApp, ui: &mut Ui, composition: &Composition) {
    let mut picked = None;
    widgets::property_row(ui, "Range", |ui| {
        let label = composition.output.range.label(Some(composition));
        widgets::select_menu(ui, "motion-range", &label, FIELD_WIDTH, |ui| {
            picked = super::output_ui::range_menu(ui, composition, composition.output.range);
        });
    });
    if let Some(range) = picked {
        edit::update_composition(app, CompositionUpdate { range: Some(range), ..Default::default() });
    }
}

/// MO22.4.1: what the chosen format won't carry, under the format, before the user exports.
fn compatibility_notes(app: &mut FrankApp, ui: &mut Ui, composition: &Composition) {
    let key = (app.doc_revision, composition.id(), composition.output.format);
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
    let picked = widgets::property_row(ui, "FPS", |ui| {
        super::output_ui::fps(ui, "motion-fps", FIELD_WIDTH, Some(composition.fps), None)
    });
    if let Some(super::output_ui::FpsChoice::Value(fps)) = picked {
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
    transform_rows::composition_size_row(app, ui, composition);
    background_row(app, ui, composition);
    speed_row(app, ui, composition);
    poster_row(app, ui, composition);
}

/// MO1.4's background (pen `Props/Composition` › Background, a `ColorField`): the colour renders paint under the
/// frame, or "None" (transparent where the frame has no fill). A click opens the picker; the minus clears it.
fn background_row(app: &mut FrankApp, ui: &mut Ui, composition: &Composition) {
    let shown = composition.background;
    let hex = shown.map(fc_core::design_tree::hex);
    let mut picked: Option<fc_core::Rgba> = None;
    let mut is_cleared = false;
    widgets::property_row(ui, "Background", |ui| {
        let chip = match shown {
            Some(fc_core::Rgba([red, green, blue, alpha])) => {
                egui::Color32::from_rgba_unmultiplied(red, green, blue, alpha)
            }
            None => egui::Color32::TRANSPARENT,
        };
        let label = hex.as_deref().unwrap_or("None");
        let opacity_percent = shown.map(|_| 100);
        let value = widgets::ColorFieldValue { color: chip, label, is_variable: false, opacity_percent };
        let width = if shown.is_some() { FIELD_WIDTH - theme::ICON_BUTTON_SIZE - 4.0 } else { FIELD_WIDTH };
        let field = widgets::color_field(ui, &value, width).on_hover_cursor(egui::CursorIcon::PointingHand);
        let start = shown.unwrap_or(fc_core::Rgba([0xFF, 0xFF, 0xFF, 0xFF]));
        let popup = egui::Popup::from_toggle_button_response(&field)
            .frame(widgets::menu_frame().inner_margin(egui::Margin::same(8)))
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                let mut edited = egui::ecolor::Hsva::from_srgba_unmultiplied(start.0);
                let alpha = egui::color_picker::Alpha::Opaque;
                egui::color_picker::color_picker_hsva_2d(ui, &mut edited, alpha).then_some(edited)
            });
        if let Some(Some(edited)) = popup.map(|inner| inner.inner) {
            picked = Some(fc_core::Rgba(edited.to_srgba_unmultiplied()));
        }
        if shown.is_some() {
            let remove = widgets::icon_button(ui, Icon::Minus, widgets::IconButtonSize::Small, false, "No background");
            is_cleared = remove.clicked();
        }
        false
    });
    let background = match (picked, is_cleared) {
        (_, true) => Some(None),
        (Some(color), false) => Some(Some(ColorValue::Text(fc_core::design_tree::hex(color)))),
        (None, false) => return,
    };
    edit::update_composition(app, CompositionUpdate { background, ..Default::default() });
}

/// Preview speed choices (MO5.5: 0.1–4× either way; agents may set any value in that range).
// ponytail: the pen's Composition section has no speed row; these choices and the row are the lead's, after the
// spec's MO1.4 list, until the pen designs it.
const SPEED_CHOICES: [(f32, &str); 6] =
    [(0.25, "0.25×"), (0.5, "0.5×"), (1.0, "1× (real time)"), (2.0, "2×"), (4.0, "4×"), (-1.0, "−1× (backwards)")];

/// MO1.4 / MO5.5: how fast the viewer previews the composition; renders stay real time.
fn speed_row(app: &mut FrankApp, ui: &mut Ui, composition: &Composition) {
    let mut speed = composition.speed;
    let custom_label = format!("{speed}×");
    let mut options: Vec<SelectOption<'_, f32>> =
        SPEED_CHOICES.iter().map(|(value, label)| SelectOption { value: *value, label }).collect();
    if !SPEED_CHOICES.iter().any(|(value, _)| *value == speed) {
        options.push(SelectOption { value: speed, label: &custom_label });
    }
    let changed = widgets::property_row(ui, "Speed", |ui| {
        widgets::select(ui, "motion-speed", &mut speed, &options, FIELD_WIDTH).changed()
    });
    if changed {
        edit::update_composition(app, CompositionUpdate { speed: Some(speed), ..Default::default() });
    }
}

/// MO1.4's poster frame: the instant the Draft card and the browser show when the composition isn't playing.
// ponytail: like Speed, the pen has no poster row yet; a field in ms and "Use playhead" are the lead's.
fn poster_row(app: &mut FrankApp, ui: &mut Ui, composition: &Composition) {
    let mut poster_ms = composition.poster_time();
    let mut wants_playhead = false;
    let changed = widgets::property_row(ui, "Poster frame", |ui| {
        let drag = egui::DragValue::new(&mut poster_ms)
            .range(0.0..=composition.duration_ms)
            .speed(f64::from(composition.frame_ms()))
            .suffix(" ms")
            .max_decimals(0);
        let field_width = FIELD_WIDTH - theme::ICON_BUTTON_SIZE - 4.0;
        let is_changed = widgets::drag_value(ui, drag, field_width).changed();
        let tooltip = "Use the playhead as the poster frame";
        wants_playhead = widgets::icon_button(ui, Icon::MapPin, widgets::IconButtonSize::Small, false, tooltip)
            .clicked();
        is_changed
    });
    let poster_ms = match (wants_playhead, changed) {
        (true, _) => composition.grid_snap(app.motion_ui.playhead_ms).clamp(0.0, composition.duration_ms),
        (false, true) => composition.grid_snap(poster_ms),
        (false, false) => return,
    };
    edit::update_composition(app, CompositionUpdate { poster_ms: Some(poster_ms), ..Default::default() });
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
    /// The design size and the layer's still anchor (pixels from its centre).
    width: f32,
    height: f32,
    anchor: fc_core::V2,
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
        width: item.transform.size.x,
        height: item.transform.size.y,
        anchor: super::composition(app)
            .and_then(|composition| composition.layer(node))
            .map_or(fc_core::V2::ZERO, |layer| fc_core::v2(layer.anchor_x, layer.anchor_y)),
    };
    let name = item.name.clone();
    ui.label(egui::RichText::new(name).font(theme::semibold(theme::UI_MD)).color(theme::text_primary()));
    super::component::instance_section(app, ui, composition, node);
    widgets::section_header(ui, "Transform", None);
    for row in &ROWS[..5] {
        property_row(app, ui, composition, node, row, &base);
    }
    transform_rows::transform_extras(app, ui, composition, node, &base);
    transform_rows::size_section(app, ui, composition, node, &base);
    if radius.is_some() {
        widgets::section_header(ui, "Appearance", None);
        property_row(app, ui, composition, node, &ROWS[5], &base);
    }
    widgets::section_header(ui, "Fill", None);
    fill_row(app, ui, composition, node);
    transform_rows::fixed_rows(app, ui, node);
    widgets::section_header(ui, "Layer", None);
    super::layer_section::show(app, ui, composition, node);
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
        if transform_rows::edit_still_anchor(app, node, row.property, stored, base) {
            return;
        }
        let has_design_edit = transform_rows::has_design_edit(row.property);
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

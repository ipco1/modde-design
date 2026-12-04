//! Motion's properties panel on the right (MO6, pen M-02, M-06; `RightPanel/Motion` and its three variants).
//!
//! The header is the "Properties" tab and the button that hides the panel. Under it come the sections, each a column
//! inset 16 points from the left and 8 from the right of the 240 point panel (`widgets::panel`, which also keeps
//! a control that is too wide from widening the panel):
//!
//! - **Output** first (MO6.1): "Add to queue", "Export" and a one line summary ("MP4 · 1080 × 1350 · 60 fps · 2 s").
//!   Its caret opens the settings under it (format, resolution, range, what the format can't carry, MO22.4.1) and,
//!   with them, **Composition** (duration, fps, repeat, size, background, speed, poster frame), **Motion blur** and
//!   a main component's sections. They are open when nothing is selected, as the pen's composition variant, and
//!   closed when a layer is.
//! - For a selected layer, Design's properties at the playhead with a key diamond each (MO6.3): **Transform**
//!   (position, scale, rotation, opacity, anchor), **Appearance** (corner radius), **Fill**, and **Layer** (orient
//!   along path, track matte, parent: `layer_section.rs`).
//!
//! A field shows the design value with the animation at the playhead (design + key); typing in it sends the
//! difference as a key (`edit::set_value`). A diamond is empty when the property isn't animated, an outline when it
//! is but has no key at the playhead, filled when it has one; clicking it adds or removes that key. A line with two
//! fields (Position, Anchor, Size) has one diamond for both properties.

use super::edit;
use crate::app::FrankApp;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::panel::{Column, inset_column};
use crate::widgets::{self, ButtonKind, ButtonSize, SelectOption};
use eframe::egui::{self, Align, Align2, Layout, Rect, Sense, Ui, Vec2, vec2};
use fc_core::design_tree::spec::ColorValue;
use fc_core::motion::apply::CompositionUpdate;
use fc_core::motion::composition::{Composition, KeyValue, Property, Repeat};
use fc_core::motion::output::{self, CompatibilityNote, ExportFormat};
use fc_core::{Id, ItemKind};

mod looks_rows;
mod stroke_rows;
mod transform_rows;
#[cfg(test)]
mod tests;

const DIAMOND_SIZE: f32 = 10.0;
const NOTE_ICON_SIZE: f32 = 12.0;
/// Room under a section's last row, above the hairline.
const SECTION_PADDING_BOTTOM: f32 = 10.0;
/// A property line: the key diamond's cell, the label and the 4 point gaps put the fields 80 points in.
const DIAMOND_CELL: f32 = 16.0;
const LINE_LABEL_WIDTH: f32 = 56.0;
const LINE_GAP: f32 = 4.0;
/// The least width a number field is given (points).
const MIN_FIELD_WIDTH: f32 = 40.0;
/// Room under a section's title before its first row (the title row and the row spacing give the rest: the pen
/// puts the rows 8 points under it), and between the Output actions and the summary.
const TITLE_GAP: f32 = 2.0;
const SUMMARY_GAP: f32 = 4.0;
/// The empty panel's text: 16 under the header and 208 wide (pen M-01).
const EMPTY_TEXT_TOP: f32 = 12.0;
const EMPTY_TEXT_WIDTH: f32 = 208.0;

/// The output section's compatibility notes, worked out again only when the board, the composition or its format
/// change (they walk every layer of the frame).
#[derive(Default)]
pub struct NotesCache {
    /// The board revision, composition frame and format the notes are for.
    key: Option<(u64, Id, ExportFormat)>,
    pub(super) notes: Vec<CompatibilityNote>,
}

/// The panel: its header, then the sections in a scroll area. With nothing selected it is the composition's
/// (Output with its settings, Composition, Motion blur); with a layer selected, Output is a summary and the
/// layer's sections follow (pen `RightPanel/Motion`, its `composition` and `layer` variants).
pub fn show(app: &mut FrankApp, ui: &mut Ui) {
    let composition = super::composition(app).cloned();
    header(app, ui, composition.is_some());
    widgets::separator(ui);
    let Some(composition) = composition else {
        inset_column(ui, "motion-props-empty", |ui| {
            ui.add_space(EMPTY_TEXT_TOP);
            ui.set_max_width(EMPTY_TEXT_WIDTH);
            let text = "No composition open. Output and properties show up when you open a frame.";
            let text = egui::RichText::new(text).font(theme::regular(theme::UI_SM)).color(theme::text_secondary());
            ui.add(egui::Label::new(text).wrap());
        });
        return;
    };
    #[cfg(test)]
    let panel_bottom = ui.available_rect_before_wrap().bottom();
    let _scrolled = egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let selected = edit::selected_nodes(app);
        let has_selection = !selected.is_empty();
        let is_open = is_output_open(ui, has_selection);
        let mut column = Column::new(SECTION_PADDING_BOTTOM);
        let mut is_toggled = false;
        column.bare(ui, "motion-output", |ui| is_toggled = output(app, ui, &composition, is_open));
        if is_toggled {
            ui.data_mut(|data| data.insert_temp(output_open_id(), (has_selection, !is_open)));
        }
        if is_open {
            composition_sections(app, ui, &mut column, &composition);
        }
        match selected.as_slice() {
            [] => {}
            [node] => layer_sections(app, ui, &mut column, &composition, *node),
            many => column.section(ui, "motion-many", |ui| {
                let text = format!("{} layers selected", many.len());
                ui.label(egui::RichText::new(text).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
            }),
        }
        column.section(ui, "motion-key-time", |ui| super::timeline::key_time::section(app, ui));
        column.section(ui, "motion-keyframe", |ui| super::timing::keyframe_section(app, ui));
    });
    #[cfg(test)]
    tests::note_scroll(ui.ctx(), panel_bottom, &_scrolled);
}

// ---------------------------------------------------------------------------------------------------------------
// Frame of the panel: header, sections
// ---------------------------------------------------------------------------------------------------------------

/// The header: the "Properties" tab and, with a composition open, the button that hides the panel (the top bar's
/// panel toggle shows it again).
fn header(app: &mut FrankApp, ui: &mut Ui, can_collapse: bool) {
    if widgets::panel::header(ui, "Properties", "motion-props", can_collapse) {
        app.show_inspector = false;
    }
}

/// A label in a property row's first column, left-aligned and cut off at `width`.
pub(super) fn row_label(ui: &mut Ui, label: &str, width: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, theme::FIELD_HEIGHT), Sense::hover());
    let painter = ui.painter().with_clip_rect(rect);
    painter.text(rect.left_center(), Align2::LEFT_CENTER, label, theme::regular(theme::UI_SM), theme::text_secondary());
}

fn output_open_id() -> egui::Id {
    egui::Id::unique("motion-output-open")
}

/// Whether the output and composition settings are shown: the user's pick for this kind of selection, else open
/// only when nothing is selected (the pen's `composition` variant; with a layer selected Output is a summary).
// ponytail: the pen has no control to open the settings with a layer selected; the Output header's caret is mine, so
// every setting stays reachable without deselecting.
fn is_output_open(ui: &Ui, has_selection: bool) -> bool {
    let picked: Option<(bool, bool)> = ui.data(|data| data.get_temp(output_open_id()));
    match picked {
        Some((for_selection, is_open)) if for_selection == has_selection => is_open,
        _ => !has_selection,
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Output and composition
// ---------------------------------------------------------------------------------------------------------------

/// MO6.1: the actions first, then the summary of what a render makes; open, the format, resolution and range. Returns
/// whether the header's caret was clicked.
fn output(app: &mut FrankApp, ui: &mut Ui, composition: &Composition, is_open: bool) -> bool {
    let (icon, tooltip) = if is_open {
        (Icon::CaretUp, "Hide the output and composition settings")
    } else {
        (Icon::CaretDown, "Show the output and composition settings")
    };
    let is_toggled = widgets::section_header(ui, "Output", Some((icon, tooltip))).is_some_and(|toggle| toggle.clicked());
    ui.add_space(TITLE_GAP);
    actions(app, ui);
    ui.add_space(SUMMARY_GAP);
    let frame_size = app.doc.item(composition.frame).map(|item| item.transform.size).unwrap_or_default();
    summary(ui, composition, frame_size);
    if is_open {
        output_settings(app, ui, composition, frame_size);
    }
    // Under the summary when closed: Export is right above, and what the format drops is worth knowing before it.
    compatibility_notes(app, ui, composition);
    is_toggled
}

/// "Add to queue" fills the row and "Export" hugs its label, as the pen's.
fn actions(app: &mut FrankApp, ui: &mut Ui) {
    let size = vec2(ui.available_width(), theme::FIELD_HEIGHT);
    let (mut wants_queue, mut wants_export) = (false, false);
    ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let export = widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, Some(Icon::Export), "Export")
            .on_hover_text("Render now with these settings");
        wants_export = export.clicked();
        let width = ui.available_width();
        let queue = widgets::sized_button(
            ui,
            ButtonKind::Primary,
            ButtonSize::Small,
            Some(Icon::ListPlus),
            "Add to queue",
            width,
        )
        .on_hover_text(crate::shortcuts::with_hint("Add to the render queue", "motion.add_to_render_queue"));
        wants_queue = queue.clicked();
    });
    if wants_queue {
        super::render::add_to_queue(app);
    }
    if wants_export {
        super::render::export_now(app);
    }
}

/// "MP4 · 1080 × 1350 · 60 fps · 2 s": what a render makes. The range in words, with its frames, is the tooltip.
fn summary(ui: &mut Ui, composition: &Composition, frame_size: fc_core::V2) {
    let settings = composition.output;
    let (width, height) =
        output::render_size(frame_size.x, frame_size.y, settings.scale, settings.fixed_size, settings.format);
    let length = match settings.range.span(composition) {
        Ok(span) => seconds_label(span.end_ms - span.start_ms),
        Err(error) => error,
    };
    let text = format!("{} · {width} × {height} · {} fps · {length}", settings.format.short_label(), composition.fps);
    let text = egui::RichText::new(text).font(theme::regular(theme::UI_XS)).color(theme::text_secondary());
    let response = ui.add(egui::Label::new(text).truncate());
    if let Ok(long) = super::output_ui::range_summary(composition, settings.range, composition.fps) {
        response.on_hover_text(long);
    }
}

/// A length in seconds as the summary says it: "2 s", "3.4 s".
fn seconds_label(length_ms: f32) -> String {
    let seconds = length_ms / 1_000.0;
    if (seconds - seconds.round()).abs() < 0.05 { format!("{} s", seconds.round()) } else { format!("{seconds:.1} s") }
}

/// Format, resolution and range.
fn output_settings(app: &mut FrankApp, ui: &mut Ui, composition: &Composition, frame_size: fc_core::V2) {
    let mut format = composition.output.format;
    let formats: Vec<SelectOption<'_, ExportFormat>> =
        ExportFormat::ALL.iter().map(|format| SelectOption { value: *format, label: format.label() }).collect();
    let changed = widgets::property_row(ui, "Format", |ui| {
        let width = ui.available_width();
        widgets::select(ui, "motion-format", &mut format, &formats, width).changed()
    });
    if changed {
        edit::update_composition(app, CompositionUpdate { format: Some(format), ..Default::default() });
    }
    let (scale, fixed) = (composition.output.scale, composition.output.fixed_size);
    let id = ui.scope_id().with("motion-scale");
    let mut picked = widgets::property_row(ui, "Resolution", |ui| {
        let width = ui.available_width();
        super::output_ui::resolution_select(ui, id, width, scale, fixed, frame_size)
    });
    if let Some(current) = fixed
        && let Some(edited) = super::output_ui::fixed_size_row(ui, id, current)
    {
        picked = Some(super::output_ui::SizeChoice::Fixed(edited));
    }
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
}

/// MO22.1: what a render of this composition draws by default (queue items and Export start from it).
fn range_row(app: &mut FrankApp, ui: &mut Ui, composition: &Composition) {
    let mut picked = None;
    widgets::property_row(ui, "Range", |ui| {
        let label = composition.output.range.label(Some(composition));
        let width = ui.available_width();
        widgets::select_menu(ui, "motion-range", &label, width, |ui| {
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

/// The settings of the composition: Composition (duration, fps, repeat, size, background, speed, poster frame),
/// Motion blur, and for a main component what its animation is and the variant transition.
fn composition_sections(app: &mut FrankApp, ui: &mut Ui, column: &mut Column, composition: &Composition) {
    column.section(ui, "motion-composition", |ui| composition_section(app, ui, composition));
    column.section(ui, "motion-blur", |ui| super::blur_section::show(app, ui, composition));
    column.section(ui, "motion-component", |ui| super::component::main_line(ui, &app.doc, composition));
    if app.doc.item(composition.frame).is_some_and(fc_core::components::is_main) {
        // The transition draws its own hairline.
        column.section(ui, "motion-transition", |ui| super::transition::section(app, ui, composition));
    }
}

/// MO6.2: duration, fps and repeat (Ctrl+K opens nothing else: the settings live here).
fn composition_section(app: &mut FrankApp, ui: &mut Ui, composition: &Composition) {
    widgets::section_header(ui, "Composition", None);
    ui.add_space(TITLE_GAP);
    let mut duration_ms = composition.duration_ms;
    let changed = widgets::property_row(ui, "Duration", |ui| {
        let drag = egui::DragValue::new(&mut duration_ms).range(1.0..=60_000.0).speed(10.0).suffix(" ms");
        let width = ui.available_width();
        widgets::drag_value(ui, drag, width).changed()
    });
    if changed {
        edit::update_composition(app, CompositionUpdate { duration_ms: Some(duration_ms), ..Default::default() });
    }
    // The custom fps field goes under the select, in the field column.
    let picked = widgets::property_row(ui, "FPS", |ui| {
        let width = ui.available_width();
        ui.vertical(|ui| super::output_ui::fps(ui, "motion-fps", width, Some(composition.fps), None)).inner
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

/// "0E7C7B": a colour's red, green and blue as the kit's colour fields show them.
fn rgb_hex(color: fc_core::Rgba) -> String {
    let [red, green, blue, _] = color.0;
    format!("{red:02X}{green:02X}{blue:02X}")
}

/// The picker under a colour field (a click on the field toggles it): the colour once the user changes it.
fn color_popup(field: &egui::Response, start: fc_core::Rgba, alpha: egui::color_picker::Alpha) -> Option<fc_core::Rgba> {
    let popup = egui::Popup::from_toggle_button_response(field)
        .frame(widgets::menu_frame().inner_margin(egui::Margin::same(8)))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            let mut edited = egui::ecolor::Hsva::from_srgba_unmultiplied(start.0);
            egui::color_picker::color_picker_hsva_2d(ui, &mut edited, alpha).then_some(edited)
        });
    let edited = popup.and_then(|inner| inner.inner)?;
    Some(fc_core::Rgba(edited.to_srgba_unmultiplied()))
}

/// MO1.4's background (pen `Props/Composition` › Background, a `ColorField`): the colour renders paint under the
/// frame, or "None" (transparent where the frame has no fill). A click opens the picker; the minus clears it.
fn background_row(app: &mut FrankApp, ui: &mut Ui, composition: &Composition) {
    let shown = composition.background;
    let hex = shown.map(rgb_hex);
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
        let remove_width = if shown.is_some() { theme::ICON_BUTTON_SIZE + ui.spacing().item_spacing.x } else { 0.0 };
        let width = ui.available_width() - remove_width;
        let field = widgets::color_field(ui, &value, width).on_hover_cursor(egui::CursorIcon::PointingHand);
        let start = shown.unwrap_or(fc_core::Rgba([0xFF, 0xFF, 0xFF, 0xFF]));
        picked = color_popup(&field, start, egui::color_picker::Alpha::Opaque);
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
        let width = ui.available_width();
        widgets::select(ui, "motion-speed", &mut speed, &options, width).changed()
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
        let field_width = ui.available_width() - theme::ICON_BUTTON_SIZE - ui.spacing().item_spacing.x;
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
    /// The weight of the layer's first painted stroke (0 without one).
    stroke_width: f32,
}

const ROWS: [Row; 5] = [
    Row { label: "X", property: Property::X, shown: |value, base| base.left + value, stored: |shown, base| shown - base.left, suffix: "", speed: 1.0 },
    Row { label: "Y", property: Property::Y, shown: |value, base| base.top + value, stored: |shown, base| shown - base.top, suffix: "", speed: 1.0 },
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

/// The selected layer's sections (pen `RightPanel/Motion/layer`): Transform, Appearance and Fill, then what the
/// app has besides (the component's animation, what Design fixes, the Layer section).
fn layer_sections(app: &mut FrankApp, ui: &mut Ui, column: &mut Column, composition: &Composition, node: Id) {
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
        stroke_width: fc_core::paint::strokes(item).next().map_or(0.0, |stroke| stroke.width),
    };
    column.section(ui, "motion-transform", |ui| {
        super::component::instance_section(app, ui, composition, node);
        widgets::section_header(ui, "Transform", None);
        ui.add_space(TITLE_GAP);
        property_line(app, ui, composition, node, "Position", &[&ROWS[0], &ROWS[1]], &base);
        transform_rows::scale_line(app, ui, composition, node, &base);
        for row in &ROWS[2..4] {
            property_line(app, ui, composition, node, row.label, &[row], &base);
        }
        property_line(app, ui, composition, node, "Anchor", &[&transform_rows::ANCHOR_ROWS[0], &transform_rows::ANCHOR_ROWS[1]], &base);
        transform_rows::size_line(app, ui, composition, node, &base);
    });
    if radius.is_some() {
        column.section(ui, "motion-appearance", |ui| {
            widgets::section_header(ui, "Appearance", None);
            ui.add_space(TITLE_GAP);
            property_line(app, ui, composition, node, ROWS[4].label, &[&ROWS[4]], &base);
        });
    }
    column.section(ui, "motion-fill", |ui| {
        widgets::section_header(ui, "Fill", None);
        ui.add_space(TITLE_GAP);
        color_line(app, ui, composition, node, Property::Fill, "Fill");
    });
    stroke_rows::section(app, ui, column, composition, node, &base);
    looks_rows::sections(app, ui, column, composition, node, &base);
    column.section(ui, "motion-fixed", |ui| transform_rows::fixed_rows(app, ui, node));
    column.section(ui, "motion-layer", |ui| {
        widgets::section_header(ui, "Layer", None);
        ui.add_space(TITLE_GAP);
        super::layer_section::show(app, ui, composition, node);
    });
}

/// One line of the Transform section (pen `Props/Transform`): the key diamond, the label and one field, or two for a
/// pair (Position, Scale, Anchor, Size), each with its own property. The diamond is filled when every property of the
/// line has a key at the playhead, an outline when one is animated; a click adds the missing keys, or removes them
/// all. Position and Scale also end with the link button (`transform_rows::linkable_pair`).
fn property_line(
    app: &mut FrankApp,
    ui: &mut Ui,
    composition: &Composition,
    node: Id,
    label: &str,
    rows: &[&Row],
    base: &Base,
) {
    let time_ms = app.motion_ui.playhead_ms;
    let mut values = Vec::with_capacity(rows.len());
    for row in rows {
        let KeyValue::Number(value) = edit::current_value(app, composition, node, row.property, time_ms) else {
            return;
        };
        values.push(value);
    }
    let mut shown: Vec<f32> = rows.iter().zip(&values).map(|(row, value)| (row.shown)(*value, base)).collect();
    let state = line_state(composition, node, rows, time_ms);
    let link = transform_rows::linkable_pair(rows).map(|pair| transform_rows::Link::of(composition, node, pair));
    let mut toggled = false;
    let mut changed = None;
    let mut wants_link_toggle = false;
    ui.horizontal(|ui| {
        ui.set_min_height(widgets::PROPERTY_ROW_HEIGHT);
        ui.spacing_mut().item_spacing.x = LINE_GAP;
        toggled = diamond(ui, state, label).clicked();
        row_label(ui, label, LINE_LABEL_WIDTH);
        let count = rows.len() as f32;
        let link_room = if link.is_some() { transform_rows::LINK_BUTTON_SIZE + LINE_GAP } else { 0.0 };
        let width = ((ui.available_width() - link_room - LINE_GAP * (count - 1.0)) / count).max(MIN_FIELD_WIDTH);
        for (index, row) in rows.iter().enumerate() {
            let mut drag = egui::DragValue::new(&mut shown[index]).speed(row.speed).suffix(row.suffix).max_decimals(1);
            if let Some(range) = shown_range(row, base) {
                drag = drag.range(range);
            }
            if rows.len() > 1 {
                drag = drag.prefix(format!("{} ", row.label));
            }
            let response = if link.is_some() {
                transform_rows::clipped_drag_value(ui, drag, width)
            } else {
                widgets::drag_value(ui, drag, width)
            };
            if response.changed() {
                changed = Some(index);
            }
        }
        if let Some(link) = link {
            wants_link_toggle = transform_rows::link_button(ui, label, link.is_linked).clicked();
        }
    });
    if wants_link_toggle {
        if let Some(link) = link {
            transform_rows::toggle_link(app, node, link);
        }
    } else if toggled {
        for row in rows {
            let has_key = edit::has_key_at(composition, node, row.property, time_ms);
            if state == DiamondState::KeyHere || !has_key {
                edit::toggle_key(app, node, row.property);
            }
        }
    } else if let Some(index) = changed {
        let (row, value) = (rows[index], values[index]);
        // The field's range already holds it; the clamp catches float drift in the shown/stored round trip, so a
        // drag past the end stops there instead of sending a key the core refuses.
        let stored = edit::keys::clamped(row.property, (row.stored)(shown[index], base));
        if transform_rows::edit_still_anchor(app, node, row.property, stored, base) {
            return;
        }
        let has_design_edit = transform_rows::has_design_edit(row.property);
        let design_step = if has_design_edit { Some(design_change(row.property, value, stored)) } else { None };
        let change = edit::Change { key: KeyValue::Number(stored), design_step };
        transform_rows::write_change(app, node, row.property, change, link);
    }
}

/// The values the row's field may show: the property's key limits, seen through the row's `shown`. `None` for a
/// property without limits (fill).
fn shown_range(row: &Row, base: &Base) -> Option<std::ops::RangeInclusive<f32>> {
    let (min, max) = row.property.limits()?;
    let ends = [(row.shown)(min, base), (row.shown)(max, base)];
    if !ends.iter().all(|end| end.is_finite()) {
        return None;
    }
    Some(ends[0].min(ends[1])..=ends[0].max(ends[1]))
}

/// The diamond of a line: filled when all its properties have a key at `time_ms`, an outline when any is animated.
fn line_state(composition: &Composition, node: Id, rows: &[&Row], time_ms: f32) -> DiamondState {
    let states: Vec<DiamondState> =
        rows.iter().map(|row| diamond_state(composition, node, row.property, time_ms)).collect();
    if states.iter().all(|state| *state == DiamondState::KeyHere) {
        DiamondState::KeyHere
    } else if states.iter().any(|state| *state != DiamondState::NotAnimated) {
        DiamondState::Animated
    } else {
        DiamondState::NotAnimated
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

/// A colour line (pen `Props/Fill`): the key diamond and a colour field; a click opens the picker. Fill's and the
/// first stroke's colour use it.
fn color_line(app: &mut FrankApp, ui: &mut Ui, composition: &Composition, node: Id, property: Property, label: &str) {
    let time_ms = app.motion_ui.playhead_ms;
    let KeyValue::Color(color) = edit::current_value(app, composition, node, property, time_ms) else { return };
    let state = diamond_state(composition, node, property, time_ms);
    let mut toggled = false;
    let mut picked = None;
    ui.horizontal(|ui| {
        ui.set_min_height(widgets::PROPERTY_ROW_HEIGHT);
        ui.spacing_mut().item_spacing.x = LINE_GAP;
        toggled = diamond(ui, state, label).clicked();
        let [red, green, blue, alpha] = color.0;
        let chip = egui::Color32::from_rgba_unmultiplied(red, green, blue, alpha);
        let hex = rgb_hex(color);
        let opacity_percent = u8::try_from(u32::from(alpha) * 100 / 255).ok();
        let value = widgets::ColorFieldValue { color: chip, label: &hex, is_variable: false, opacity_percent };
        let width = ui.available_width();
        let field = widgets::color_field(ui, &value, width).on_hover_cursor(egui::CursorIcon::PointingHand);
        picked = color_popup(&field, color, egui::color_picker::Alpha::OnlyBlend);
    });
    if toggled {
        edit::toggle_key(app, node, property);
    } else if let Some(color) = picked {
        edit::set_value(app, node, property, edit::Change { key: KeyValue::Color(color), design_step: None });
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

/// The key diamond button: empty, accent outline, or accent filled, in a 16 wide cell as the pen's `KeyButton`.
pub fn diamond(ui: &mut Ui, state: DiamondState, label: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(DIAMOND_CELL, theme::FIELD_HEIGHT), Sense::click());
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

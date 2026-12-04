//! The render queue's list and its rows (pen `RenderQueue/Item`, `RenderQueue/Header`): a column header, then one
//! row per item with its checkbox, name, state, start and render time, and under them three lines of controls:
//! Render settings (quality, range, fps), Output module (format, resolution, more modules) and Output to (folder,
//! name, what to do when the file exists). Each control returns what it picked and the row hands it back as a
//! [`RowAction`]; the queue sends it as the `render_queue_*` operation it is.
//!
//! Only the rows in view are laid out (`ScrollArea::show_rows`).

use super::ItemStatus;
use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::motion::output_ui::{self, FpsChoice, SizeChoice};
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize, IconButtonSize, Input, MenuRowKind, SelectOption};
use eframe::egui::{self, Align, Align2, Color32, Layout, Rect, Sense, Ui, UiBuilder, Vec2, pos2, vec2};
use fc_core::motion::apply::RenderQueueUpdate;
use fc_core::motion::composition::Composition;
use fc_core::motion::output::{
    self, AfterRender, ColourRange, ColourSpace, EncodeUpdate, ExportFormat, GifDither, NameFacts, Overwrite, Quality,
    RenderItem,
};

// ponytail: the pen's `RenderQueue/Item` (M-06) has the Render settings and Output lines but no controls on them.
// The motion blur select, the "Codec & colour" popover (bitrate, key frames, GIF palette, dither, loops, colour
// space, range, transparency), the "After it renders" select, the template rows and "View log" of the row menu are
// invented the same way, after Select, Input, Checkbox and Menu/Item.
// Everything on the three lines is invented after the nearest kit components (Select, Input, Button): the quality,
// range and fps selects, the format and resolution selects with the fixed-size fields, the module chips and "Add
// module", the "Output to" popover (folder, name, overwrite rule), the "File exists" buttons, the drag handle and
// the row menu. The column header's Started and Render time follow the pen; the footer (Message, Memory in use) is
// not built.
/// Height of a row: its first line and the three lines of controls.
const ROW_HEIGHT: f32 = 140.0;
const COLUMNS_HEIGHT: f32 = 24.0;
const LINE_HEIGHT: f32 = 28.0;
const PAD: f32 = 16.0;
/// Width of the label that starts a line of controls ("Render settings").
const LABEL_WIDTH: f32 = 112.0;
const QUALITY_WIDTH: f32 = 128.0;
const RANGE_WIDTH: f32 = 208.0;
const FPS_WIDTH: f32 = 128.0;
const FORMAT_WIDTH: f32 = 168.0;
const SCALE_WIDTH: f32 = 96.0;
const MODULE_WIDTH: f32 = 132.0;
const PATH_MENU_WIDTH: f32 = 280.0;
const BLUR_WIDTH: f32 = 152.0;
/// Width of a number field in the codec popover.
const CODEC_FIELD_WIDTH: f32 = 88.0;
/// Where the state, start and time columns begin, from the row's right edge.
const STATUS_FROM_RIGHT: f32 = 460.0;
const STARTED_FROM_RIGHT: f32 = 250.0;
const TIME_FROM_RIGHT: f32 = 184.0;

/// What a row asked for this frame.
pub(super) enum RowAction {
    /// A change to the item: `id` is filled in by the row.
    Update(RenderQueueUpdate),
    Remove,
    Duplicate,
    /// A finished item renders again (a copy, MO23.6).
    RenderAgain,
    /// Move to just before this item, or to the end.
    MoveBefore(Option<u64>),
    /// What to do with the files that exist, for this render.
    Decide(Overwrite),
    /// Open the item's render log.
    ViewLog,
    /// Save the item's settings as an output template with this name.
    SaveTemplate(String),
}

/// The column header and the list; returns what the rows asked for, with the item's id.
pub(super) fn list(app: &FrankApp, ui: &mut Ui, count: usize) -> Vec<(u64, RowAction)> {
    let rect = ui.max_rect();
    let columns = Rect::from_min_size(rect.min, vec2(rect.width(), COLUMNS_HEIGHT));
    paint_columns(ui, columns);
    let body = Rect::from_min_max(pos2(rect.left(), columns.bottom()), rect.max);
    let mut body_ui = ui.new_child(UiBuilder::new().max_rect(body));
    let mut actions = Vec::new();
    egui::ScrollArea::vertical().id_salt("motion-queue").auto_shrink([false, false]).show_rows(
        &mut body_ui,
        ROW_HEIGHT,
        count,
        |ui, range| {
            let first = range.start;
            let visible: Vec<RenderItem> = app.doc.timeline.render_queue[range].to_vec();
            for (offset, item) in visible.iter().enumerate() {
                if let Some(action) = show(app, ui, first + offset, item) {
                    actions.push((item.id, action));
                }
            }
        },
    );
    actions
}

fn paint_columns(ui: &Ui, rect: Rect) {
    let painter = ui.painter();
    let font = theme::medium(theme::UI_XS);
    let color = theme::text_secondary();
    let y = rect.center().y;
    painter.text(pos2(rect.left() + PAD + 100.0, y), Align2::LEFT_CENTER, "Composition name", font.clone(), color);
    painter.text(pos2(rect.right() - STATUS_FROM_RIGHT, y), Align2::LEFT_CENTER, "Status", font.clone(), color);
    painter.text(pos2(rect.right() - STARTED_FROM_RIGHT, y), Align2::LEFT_CENTER, "Started", font.clone(), color);
    painter.text(pos2(rect.right() - TIME_FROM_RIGHT, y), Align2::LEFT_CENTER, "Render time", font, color);
    painter.hline(rect.x_range(), rect.bottom(), egui::Stroke::new(1.0, theme::border_subtle()));
}

/// One item.
fn show(app: &FrankApp, ui: &mut Ui, index: usize, item: &RenderItem) -> Option<RowAction> {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::hover());
    ui.painter().hline(rect.x_range(), rect.bottom(), egui::Stroke::new(1.0, theme::border_subtle()));
    let composition = app.doc.timeline.composition_by_id(item.composition);
    let queued = ItemStatus::Queued;
    let status = app.motion_ui.queue.statuses.get(&item.id).unwrap_or(&queued);
    let line = |number: usize| {
        let top = rect.top() + 6.0 + LINE_HEIGHT * number as f32;
        Rect::from_min_size(pos2(rect.left() + PAD, top), vec2(rect.width() - 2.0 * PAD, LINE_HEIGHT))
    };
    let mut action = first_line(app, ui, rect, line(0), index, item, composition, status);
    let Some(composition) = composition else { return action };
    let frame = app.doc.item(composition.frame).map(|frame| frame.transform.size).unwrap_or_default();
    let frame_name = app.doc.item(composition.frame).map(|frame| frame.name.clone()).unwrap_or_default();
    let settings = settings_line(ui, line(1), item, composition);
    let module = module_line(ui, line(2), item, frame);
    let target = match status {
        ItemStatus::NeedsDecision { files } => decision_line(ui, line(3), files),
        _ => path_line(ui, line(3), item, composition, frame, &frame_name),
    };
    action = action.or(settings).or(module).or(target);
    action.or_else(|| reorder_drop(app, ui, rect, index, item.id))
}

/// A child UI laying out left to right inside `rect`.
fn line_ui(ui: &mut Ui, rect: Rect, label: &str) -> Ui {
    let mut child = ui.new_child(UiBuilder::new().max_rect(rect).layout(Layout::left_to_right(Align::Center)));
    child.spacing_mut().item_spacing.x = 8.0;
    if !label.is_empty() {
        let (label_rect, _) = child.allocate_exact_size(vec2(LABEL_WIDTH, LINE_HEIGHT), Sense::hover());
        let font = theme::regular(theme::UI_XS);
        child.painter().text(pos2(label_rect.left() + 24.0, label_rect.center().y), Align2::LEFT_CENTER, label, font, theme::text_secondary());
    }
    child
}

/// Handle, checkbox, number, name; the state, start and time; the item's menu.
#[allow(clippy::too_many_arguments)]
fn first_line(
    app: &FrankApp,
    ui: &mut Ui,
    row: Rect,
    rect: Rect,
    index: usize,
    item: &RenderItem,
    composition: Option<&Composition>,
    status: &ItemStatus,
) -> Option<RowAction> {
    let mut action = None;
    let mut line = line_ui(ui, rect, "");
    line.spacing_mut().item_spacing.x = 4.0;
    let (handle, handle_response) = line.allocate_exact_size(Vec2::splat(theme::ICON_BUTTON_SIZE), Sense::drag());
    icons::paint(line.painter(), handle.shrink(4.0), Icon::DotsSixVertical, theme::icon_secondary());
    handle_response.dnd_set_drag_payload(super::RowDrag(item.id));
    handle_response.on_hover_cursor(egui::CursorIcon::Grab).on_hover_text("Drag to reorder");
    let mut is_checked = item.enabled;
    if widgets::checkbox(&mut line, &mut is_checked, "").on_hover_text("Render this item").changed() {
        action = Some(RowAction::Update(RenderQueueUpdate { enabled: Some(is_checked), ..Default::default() }));
    }
    let name = composition.map_or("Composition missing".to_owned(), |composition| composition.name.clone());
    let label_area = Rect::from_min_max(line.cursor().min, pos2(row.right() - STATUS_FROM_RIGHT - 8.0, rect.bottom()));
    let painter = line.painter().with_clip_rect(label_area);
    painter.text(pos2(label_area.left() + 4.0, rect.center().y), Align2::LEFT_CENTER, format!("{}", index + 1), theme::regular(theme::UI_SM), theme::text_secondary());
    let icon = Rect::from_center_size(pos2(label_area.left() + 44.0, rect.center().y), Vec2::splat(theme::ICON_SIZE));
    icons::paint(&painter, icon, Icon::FilmSlate, theme::icon_default());
    painter.text(pos2(icon.right() + 8.0, rect.center().y), Align2::LEFT_CENTER, &name, theme::medium(theme::UI_SM), theme::text_primary());

    let painter = ui.painter();
    let y = rect.center().y;
    let (text, color) = status_label(status);
    let status_area = Rect::from_min_max(pos2(row.right() - STATUS_FROM_RIGHT, rect.top()), pos2(row.right() - STARTED_FROM_RIGHT - 8.0, rect.bottom()));
    painter.with_clip_rect(status_area).text(pos2(status_area.left(), y), Align2::LEFT_CENTER, text, theme::regular(theme::UI_SM), color);
    if let Some(started) = app.motion_ui.queue.started_at.get(&item.id) {
        painter.text(pos2(row.right() - STARTED_FROM_RIGHT, y), Align2::LEFT_CENTER, started, theme::regular(theme::UI_SM), theme::text_secondary());
    }
    painter.text(pos2(row.right() - TIME_FROM_RIGHT, y), Align2::LEFT_CENTER, time_label(status), theme::regular(theme::UI_SM), theme::text_secondary());
    if let ItemStatus::Rendering { done, total, .. } = status
        && *total > 0
    {
        let bar = Rect::from_min_size(pos2(row.left() + PAD, rect.bottom() - 2.0), vec2((row.width() - 2.0 * PAD) * 0.6, 3.0));
        painter.rect_filled(bar, 1.0, theme::border());
        let filled = Rect::from_min_size(bar.min, vec2(bar.width() * *done as f32 / *total as f32, bar.height()));
        painter.rect_filled(filled, 1.0, theme::accent());
    }
    let menu_rect = Rect::from_center_size(pos2(row.right() - PAD - 12.0, y), Vec2::splat(theme::ICON_BUTTON_SIZE));
    let mut menu_ui = ui.new_child(UiBuilder::new().max_rect(menu_rect));
    let more = widgets::icon_button(&mut menu_ui, Icon::DotsThree, IconButtonSize::Small, false, "More");
    egui::Popup::menu(&more).id(ui.scope_id().with(("queue-menu", item.id))).frame(widgets::menu_frame()).width(280.0).show(|ui| {
        let queue = &app.doc.timeline.render_queue;
        let neighbours = Neighbours {
            above: index.checked_sub(1).and_then(|above| queue.get(above)).map(|above| above.id),
            after_next: queue.get(index + 2).map(|next| next.id),
            is_last: index + 1 >= queue.len(),
        };
        let templates: Vec<&str> = app.doc.timeline.output_templates.iter().map(|template| template.name.as_str()).collect();
        if let Some(picked) = row_menu(ui, item.id, status, &neighbours, &templates) {
            action = Some(picked);
            ui.close();
        }
    });
    if let ItemStatus::Done { notes, .. } = status
        && !notes.is_empty()
    {
        let text: Vec<&str> = notes.iter().map(|note| note.note.as_str()).collect();
        let area = Rect::from_min_max(pos2(row.right() - STATUS_FROM_RIGHT, rect.top()), pos2(row.right() - STARTED_FROM_RIGHT, rect.bottom()));
        ui.interact(area, ui.scope_id().with(("queue-notes", item.id)), Sense::hover()).on_hover_text(text.join("\n"));
    }
    action
}

/// The items around a row, for Move up and Move down.
struct Neighbours {
    /// The item above this one: Move up puts this one before it.
    above: Option<u64>,
    /// The item two below: Move down puts this one before it (`None`: at the end).
    after_next: Option<u64>,
    is_last: bool,
}

/// The item's menu: duplicate, render again, move, remove.
fn row_menu(ui: &mut Ui, id: u64, status: &ItemStatus, neighbours: &Neighbours, templates: &[&str]) -> Option<RowAction> {
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    let mut action = None;
    if widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::Copy), "Duplicate", "").clicked() {
        action = Some(RowAction::Duplicate);
    }
    let can_render_again = !matches!(status, ItemStatus::Queued | ItemStatus::Rendering { .. });
    let again = ui.add_enabled_ui(can_render_again, |ui| {
        widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::ArrowClockwise), "Render again", "")
    });
    if again.inner.clicked() {
        action = Some(RowAction::RenderAgain);
    }
    widgets::menu_separator(ui);
    let up = ui.add_enabled_ui(neighbours.above.is_some(), |ui| {
        widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::ArrowUp), "Move up", "")
    });
    if up.inner.clicked() {
        action = Some(RowAction::MoveBefore(neighbours.above));
    }
    let down = ui.add_enabled_ui(!neighbours.is_last, |ui| {
        widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::ArrowDown), "Move down", "")
    });
    if down.inner.clicked() {
        action = Some(RowAction::MoveBefore(neighbours.after_next));
    }
    widgets::menu_separator(ui);
    if widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::FileText), "View log", "").clicked() {
        action = Some(RowAction::ViewLog);
    }
    widgets::menu_separator(ui);
    widgets::menu_header(ui, "Output template");
    for name in templates {
        if widgets::menu_row(ui, MenuRowKind::Default, None, name, "Apply").clicked() {
            let update = RenderQueueUpdate { template: Some((*name).to_owned()), ..Default::default() };
            action = Some(RowAction::Update(update));
        }
    }
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        if let Some(name) = text_field(ui, ("queue-template-name", id), "", "Save as template…")
            && !name.trim().is_empty()
        {
            action = Some(RowAction::SaveTemplate(name));
        }
    });
    widgets::menu_separator(ui);
    if widgets::menu_row(ui, MenuRowKind::Danger, Some(Icon::Trash), "Remove from the queue", "").clicked() {
        action = Some(RowAction::Remove);
    }
    action
}

/// Render settings: quality, range, fps.
fn settings_line(ui: &mut Ui, rect: Rect, item: &RenderItem, composition: &Composition) -> Option<RowAction> {
    let mut line = line_ui(ui, rect, "Render settings");
    let mut update = RenderQueueUpdate::default();
    let mut quality = item.quality;
    let qualities: Vec<SelectOption<'_, Quality>> =
        Quality::ALL.iter().map(|quality| SelectOption { value: *quality, label: quality.label() }).collect();
    if widgets::select(&mut line, ("queue-quality", item.id), &mut quality, &qualities, QUALITY_WIDTH).changed() {
        update.quality = Some(quality);
    }
    let mut range = None;
    let label = item.range.label(Some(composition));
    widgets::select_menu(&mut line, ("queue-range", item.id), &label, RANGE_WIDTH, |ui| {
        range = output_ui::range_menu(ui, composition, item.range);
    })
    .on_hover_text("Change what this item renders");
    update.range = range;
    match output_ui::fps(&mut line, ("queue-fps", item.id), FPS_WIDTH, item.fps, Some(composition.fps)) {
        Some(FpsChoice::Inherit) => update.fps = Some(None),
        Some(FpsChoice::Value(fps)) => update.fps = Some(Some(fps)),
        None => {}
    }
    let mut blur = BlurPick::of(item.has_motion_blur);
    let blur_options = [
        SelectOption { value: BlurPick::Inherit, label: "Blur: as composition" },
        SelectOption { value: BlurPick::On, label: "Blur: on" },
        SelectOption { value: BlurPick::Off, label: "Blur: off" },
    ];
    if widgets::select(&mut line, ("queue-blur", item.id), &mut blur, &blur_options, BLUR_WIDTH).on_hover_text("Motion blur for this item only; layers still need their own switch").changed() {
        update.has_motion_blur = Some(blur.choice());
    }
    let fps = item.fps.unwrap_or(composition.fps);
    let (text, color) = match output_ui::range_summary(composition, item.range, fps) {
        Ok(text) => (text, theme::text_secondary()),
        Err(error) => (error, theme::danger()),
    };
    line.label(egui::RichText::new(text).font(theme::regular(theme::UI_XS)).color(color));
    (update != RenderQueueUpdate::default()).then_some(RowAction::Update(update))
}

/// Output module: the first format, the resolution, and the modules after it.
fn module_line(ui: &mut Ui, rect: Rect, item: &RenderItem, frame: fc_core::V2) -> Option<RowAction> {
    let mut line = line_ui(ui, rect, "Output module");
    let mut update = RenderQueueUpdate::default();
    let mut format = item.format;
    let formats: Vec<SelectOption<'_, ExportFormat>> =
        ExportFormat::ALL.iter().map(|format| SelectOption { value: *format, label: format.label() }).collect();
    if widgets::select(&mut line, ("queue-format", item.id), &mut format, &formats, FORMAT_WIDTH).changed() {
        update.format = Some(format);
    }
    match output_ui::resolution(&mut line, ("queue-scale", item.id), SCALE_WIDTH, item.scale, item.fixed_size, frame) {
        Some(SizeChoice::Scale(scale)) => {
            update.scale = Some(scale);
            update.fixed_size = Some(None);
        }
        Some(SizeChoice::Fixed(size)) => update.fixed_size = Some(Some(size)),
        None => {}
    }
    let (width, height) = output::render_size(frame.x, frame.y, item.scale, item.fixed_size, item.format);
    let size_text = format!("{width} × {height}");
    line.label(egui::RichText::new(size_text).font(theme::regular(theme::UI_XS)).color(theme::text_secondary()));
    if let Some(modules) = extra_modules(&mut line, item) {
        update.extra_formats = Some(modules);
    }
    let codec = widgets::button(&mut line, ButtonKind::Secondary, ButtonSize::Small, None, "Codec & colour")
        .on_hover_text("Bitrate, key frames, GIF palette, loops, colour space, range and transparency");
    egui::Popup::menu(&codec).id(line.scope_id().with(("queue-codec", item.id))).frame(widgets::menu_frame().inner_margin(egui::Margin::same(8))).width(PATH_MENU_WIDTH).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        update.settings = codec_menu(ui, item);
    });
    (update != RenderQueueUpdate::default()).then_some(RowAction::Update(update))
}

/// What the motion blur select picked.
#[derive(Clone, Copy, PartialEq)]
enum BlurPick {
    Inherit,
    On,
    Off,
}

impl BlurPick {
    fn of(choice: Option<bool>) -> Self {
        match choice {
            None => BlurPick::Inherit,
            Some(true) => BlurPick::On,
            Some(false) => BlurPick::Off,
        }
    }

    fn choice(self) -> Option<bool> {
        match self {
            BlurPick::Inherit => None,
            BlurPick::On => Some(true),
            BlurPick::Off => Some(false),
        }
    }
}

/// The codec popover (MO22.4.2, MO22.5, MO22.6): returns what changed this frame. Each setting says which formats
/// read it; the others ignore it.
fn codec_menu(ui: &mut Ui, item: &RenderItem) -> Option<EncodeUpdate> {
    let settings = &item.settings;
    let mut update = EncodeUpdate::default();
    let label = |ui: &mut Ui, text: &str| {
        ui.label(egui::RichText::new(text).font(theme::regular(theme::UI_XS)).color(theme::text_secondary()));
    };
    label(ui, "Video (MP4, WebM)");
    if let Some(choice) = optional_number(ui, "Target bitrate", settings.bitrate_kbps, 4_000, 50..=200_000, " kbit/s") {
        update.bitrate_kbps = Some(choice);
    }
    if let Some(choice) = optional_number(ui, "Key frame every", settings.keyframe_every, 30, 1..=600, " frames") {
        update.keyframe_every = Some(choice);
    }
    label(ui, "GIF");
    let colours = settings.gif_colors.map(u32::from);
    if let Some(choice) = optional_number(ui, "Palette size", colours, 256, 2..=256, " colours") {
        update.gif_colors = Some(choice.and_then(|colours| u16::try_from(colours).ok()));
    }
    let mut dither = settings.gif_dither;
    let dithers: Vec<SelectOption<'_, GifDither>> =
        GifDither::ALL.iter().map(|dither| SelectOption { value: *dither, label: dither.label() }).collect();
    if widgets::select(ui, ("queue-dither", item.id), &mut dither, &dithers, PATH_MENU_WIDTH - 16.0).changed() {
        update.gif_dither = Some(dither);
    }
    label(ui, "GIF, APNG, WebP");
    if let Some(choice) = optional_number(ui, "Plays", settings.loops, 3, 0..=1_000, " times (0 forever)") {
        update.loops = Some(choice);
    }
    label(ui, "Colour (MP4, WebM, MOV)");
    let mut colour = settings.colour;
    let colours: Vec<SelectOption<'_, ColourSpace>> =
        ColourSpace::ALL.iter().map(|space| SelectOption { value: *space, label: space.label() }).collect();
    if widgets::select(ui, ("queue-colour", item.id), &mut colour, &colours, PATH_MENU_WIDTH - 16.0).changed() {
        update.colour = Some(colour);
    }
    let mut range = settings.range;
    let ranges: Vec<SelectOption<'_, ColourRange>> =
        ColourRange::ALL.iter().map(|range| SelectOption { value: *range, label: range.label() }).collect();
    if widgets::select(ui, ("queue-range-colour", item.id), &mut range, &ranges, PATH_MENU_WIDTH - 16.0).changed() {
        update.range = Some(range);
    }
    let mut keeps_alpha = settings.alpha;
    if widgets::checkbox(ui, &mut keeps_alpha, "Keep transparency (WebM, MOV, APNG, WebP)").changed() {
        update.alpha = Some(keeps_alpha);
    }
    (update != EncodeUpdate::default()).then_some(update)
}

/// A checkbox that turns a value on and a number field once it is on. Returns the new value (`None` inside the
/// outer `Some` = off) when either changed.
fn optional_number(
    ui: &mut Ui,
    label: &str,
    current: Option<u32>,
    start: u32,
    range: std::ops::RangeInclusive<u32>,
    suffix: &str,
) -> Option<Option<u32>> {
    let mut changed = None;
    ui.horizontal(|ui| {
        let mut is_on = current.is_some();
        if widgets::checkbox(ui, &mut is_on, label).changed() {
            changed = Some(is_on.then_some(start));
        }
        if let Some(mut value) = current {
            let drag = egui::DragValue::new(&mut value).range(range).speed(1.0).suffix(suffix);
            if widgets::drag_value(ui, drag, CODEC_FIELD_WIDTH + 56.0).changed() {
                changed = Some(Some(value));
            }
        }
    });
    changed
}

/// The other output modules as removable chips, and "Add module"; returns the new list when it changed.
fn extra_modules(ui: &mut Ui, item: &RenderItem) -> Option<Vec<ExportFormat>> {
    let mut modules = item.extra_formats.clone();
    let mut changed = false;
    for format in item.extra_formats.iter() {
        let label = format!("{} ×", format.short_label());
        let chip = widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, &label).on_hover_text("Remove this output module");
        if chip.clicked() {
            modules.retain(|each| each != format);
            changed = true;
        }
    }
    if item.extra_formats.len() + 1 < output::MAX_MODULES {
        let label = "Add module";
        widgets::select_menu(ui, ("queue-module", item.id), label, MODULE_WIDTH, |ui| {
            for format in ExportFormat::ALL.iter().filter(|format| !item.formats().contains(format)) {
                if widgets::menu_row(ui, MenuRowKind::Default, None, format.label(), "").clicked() {
                    modules.push(*format);
                    changed = true;
                    ui.close();
                }
            }
        })
        .on_hover_text("Also write another file from the same frames");
    }
    changed.then_some(modules)
}

/// Output to: where the files go and what they are called; a click opens the folder, name and overwrite rule.
fn path_line(ui: &mut Ui, rect: Rect, item: &RenderItem, composition: &Composition, frame: fc_core::V2, frame_name: &str) -> Option<RowAction> {
    let mut line = line_ui(ui, rect, "Output to");
    let summary = path_summary(item, composition, frame, frame_name);
    let text = egui::RichText::new(summary).font(theme::regular(theme::UI_XS)).color(theme::accent_text());
    let link = line.add(egui::Label::new(text).sense(Sense::click()));
    let link = link.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Change the folder, the name and what happens when a file exists");
    let mut action = None;
    egui::Popup::menu(&link).id(ui.scope_id().with(("queue-path", item.id))).frame(widgets::menu_frame().inner_margin(egui::Margin::same(8))).width(PATH_MENU_WIDTH).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        action = path_menu(ui, item);
    });
    action
}

/// "renders/ads/Card-1440x1024.mp4 (and 1 more)": the first module's file, from the template.
fn path_summary(item: &RenderItem, composition: &Composition, frame: fc_core::V2, frame_name: &str) -> String {
    let fps = item.fps.unwrap_or(composition.fps);
    let (width, height) = output::render_size(frame.x, frame.y, item.scale, item.fixed_size, item.format);
    let facts = NameFacts {
        composition: &composition.name,
        frame: frame_name,
        format: item.format,
        width,
        height,
        fps,
        scale: item.scale,
        date: "{date}",
    };
    let file = output::module_file_name(item.name.as_deref(), &facts);
    let more = match item.extra_formats.len() {
        0 => String::new(),
        1 => " and 1 more".to_owned(),
        count => format!(" and {count} more"),
    };
    format!("{}/{file}{more} · {}", item.folder_or_default(), overwrite_words(item.overwrite))
}

fn overwrite_words(rule: Overwrite) -> &'static str {
    match rule {
        Overwrite::Ask => "asks if a file exists",
        Overwrite::Replace => "replaces a file that exists",
        Overwrite::Rename => "keeps both if a file exists",
        Overwrite::Skip => "skips a file that exists",
    }
}

/// The popover: folder and name (committed when the field loses focus), and the overwrite rule.
fn path_menu(ui: &mut Ui, item: &RenderItem) -> Option<RowAction> {
    let mut update = RenderQueueUpdate::default();
    let label = |ui: &mut Ui, text: &str| {
        ui.label(egui::RichText::new(text).font(theme::regular(theme::UI_XS)).color(theme::text_secondary()));
    };
    label(ui, "Folder, inside the project");
    if let Some(folder) = text_field(ui, ("queue-folder", item.id), item.folder_or_default(), "renders") {
        update.folder = Some(Some(folder));
    }
    label(ui, "File name (without the extension)");
    let current = item.name.clone().unwrap_or_default();
    if let Some(name) = text_field(ui, ("queue-name", item.id), &current, "{composition}") {
        update.name = Some(if name.is_empty() { None } else { Some(name) });
    }
    label(ui, "Variables: {composition} {frame} {format} {size} {width} {height} {fps} {scale} {date}");
    label(ui, "If a file exists");
    let mut overwrite = item.overwrite;
    let rules: Vec<SelectOption<'_, Overwrite>> =
        Overwrite::ALL.iter().map(|rule| SelectOption { value: *rule, label: rule.label() }).collect();
    if widgets::select(ui, ("queue-overwrite", item.id), &mut overwrite, &rules, PATH_MENU_WIDTH - 16.0).changed() {
        update.overwrite = Some(overwrite);
    }
    label(ui, "After it renders");
    let mut after = item.after;
    let afters: Vec<SelectOption<'_, AfterRender>> =
        AfterRender::ALL.iter().map(|after| SelectOption { value: *after, label: after.label() }).collect();
    if widgets::select(ui, ("queue-after", item.id), &mut after, &afters, PATH_MENU_WIDTH - 16.0).changed() {
        update.after = Some(after);
    }
    (update != RenderQueueUpdate::default()).then_some(RowAction::Update(update))
}

/// A text field that edits a copy and returns the text once editing ends with a different one. The copy follows
/// the item while the field has no focus.
fn text_field(ui: &mut Ui, id_salt: (&str, u64), current: &str, hint: &str) -> Option<String> {
    let id = ui.make_persistent_id(id_salt);
    let mut text: String = ui.data(|data| data.get_temp(id)).unwrap_or_else(|| current.to_owned());
    let response = Input::new(&mut text).hint(hint).width(PATH_MENU_WIDTH - 16.0).id_salt(id_salt).show(ui);
    let committed = response.lost_focus() && text != current;
    let shown = if response.has_focus() { text.clone() } else { current.to_owned() };
    ui.data_mut(|data| data.insert_temp(id, shown));
    committed.then_some(text)
}

/// The files exist and the item asks: what to do, for this render.
fn decision_line(ui: &mut Ui, rect: Rect, files: &[String]) -> Option<RowAction> {
    let mut line = line_ui(ui, rect, "File exists");
    let name = files.first().map(|path| path.rsplit(['/', '\\']).next().unwrap_or(path).to_owned()).unwrap_or_default();
    let more = if files.len() > 1 { format!(" and {} more", files.len() - 1) } else { String::new() };
    let text = egui::RichText::new(format!("{name}{more}")).font(theme::regular(theme::UI_XS)).color(theme::warning());
    line.label(text);
    let mut action = None;
    for (label, rule) in [("Replace it", Overwrite::Replace), ("Keep both", Overwrite::Rename), ("Skip", Overwrite::Skip)] {
        if widgets::button(&mut line, ButtonKind::Secondary, ButtonSize::Small, None, label).clicked() {
            action = Some(RowAction::Decide(rule));
        }
    }
    action
}

/// A row dragged by its handle, dropped on this one: before it (upper half) or after it (lower half).
fn reorder_drop(app: &FrankApp, ui: &Ui, rect: Rect, index: usize, id: u64) -> Option<RowAction> {
    let ctx = ui.ctx();
    if !egui::DragAndDrop::has_payload_of_type::<super::RowDrag>(ctx) {
        return None;
    }
    let pointer = ctx.pointer_hover_pos().filter(|pointer| rect.contains(*pointer))?;
    let is_upper = pointer.y < rect.center().y;
    let y = if is_upper { rect.top() } else { rect.bottom() };
    ui.painter().hline(rect.x_range(), y, egui::Stroke::new(2.0, theme::accent()));
    if !ctx.input(|input| input.pointer.any_released()) {
        return None;
    }
    let dragged = egui::DragAndDrop::take_payload::<super::RowDrag>(ctx)?;
    if dragged.0 == id {
        return None;
    }
    let before = if is_upper { Some(id) } else { app.doc.timeline.render_queue.get(index + 1).map(|next| next.id) };
    Some(RowAction::MoveBefore(before))
}

/// A state's words and colour: the colour is only on the state (pen M-09).
fn status_label(status: &ItemStatus) -> (String, Color32) {
    match status {
        ItemStatus::Queued => ("Queued".into(), theme::text_secondary()),
        ItemStatus::Rendering { done, total, .. } if *total > 0 => {
            (format!("Rendering · {} %", done * 100 / total), theme::accent_text())
        }
        ItemStatus::Rendering { .. } => ("Rendering".into(), theme::accent_text()),
        ItemStatus::Done { notes, .. } if notes.is_empty() => ("Done".into(), theme::text_color_green()),
        ItemStatus::Done { notes, .. } => (format!("Done · {} notes", notes.len()), theme::text_color_green()),
        ItemStatus::Skipped { .. } => ("Skipped: the file exists".into(), theme::text_secondary()),
        ItemStatus::NeedsDecision { .. } => ("Waiting: the file exists".into(), theme::warning()),
        ItemStatus::Failed(reason) => (format!("Failed: {reason}"), theme::danger()),
        ItemStatus::Stopped => ("Stopped".into(), theme::text_secondary()),
    }
}

/// The time column: the render time of a finished item, or the time so far and the time left of a running one.
fn time_label(status: &ItemStatus) -> String {
    match status {
        ItemStatus::Done { render_ms, .. } => clock_text(*render_ms),
        ItemStatus::Rendering { done, total, elapsed_ms } => {
            match output::estimate_remaining_ms(*elapsed_ms, *done, *total) {
                Some(left) => format!("{} · {} left", clock_text(*elapsed_ms), clock_text(left)),
                None => clock_text(*elapsed_ms),
            }
        }
        ItemStatus::Queued
        | ItemStatus::Skipped { .. }
        | ItemStatus::NeedsDecision { .. }
        | ItemStatus::Failed(_)
        | ItemStatus::Stopped => String::new(),
    }
}

/// `0:07`, or `1.2 s` under ten seconds so a short render still says something.
fn clock_text(ms: u128) -> String {
    if ms < 10_000 {
        return format!("{:.1} s", ms as f32 / 1_000.0);
    }
    let seconds = ms / 1_000;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_read_as_seconds_then_as_minutes_and_seconds() {
        assert_eq!(clock_text(1_240), "1.2 s");
        assert_eq!(clock_text(9_999), "10.0 s");
        assert_eq!(clock_text(10_000), "0:10");
        assert_eq!(clock_text(125_000), "2:05");
    }

    #[test]
    fn a_running_item_shows_what_it_took_and_what_is_left() {
        let running = ItemStatus::Rendering { done: 10, total: 40, elapsed_ms: 20_000 };
        assert_eq!(time_label(&running), "0:20 · 1:00 left");
        let started = ItemStatus::Rendering { done: 0, total: 40, elapsed_ms: 800 };
        assert_eq!(time_label(&started), "0.8 s", "no frame yet, no estimate");
        assert_eq!(time_label(&ItemStatus::Queued), "");
    }
}

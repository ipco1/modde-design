//! Design's colour picker (kit G-07, `Popover/ColorPicker`): a header with its tabs and a close button, for a fill the
//! row of fill types and the gradient bar, a saturation and brightness square, a hue track, an opacity track, the
//! eyedropper, a format select (Hex, RGB or HSL, and any CSS colour pasted in the field), the colours the page
//! already uses, the colours chosen recently, the contrast of a text colour against what is under the text, and a
//! Variables tab with "Create variable from this colour".
//!
//! The widget only edits what it is given and says what the user chose ([`Picked`]); the caller turns that into
//! its Command (`item_style`, a `design_apply` bind, `variables_from_color`). [`show_fill`] is the same picker for a
//! whole fill: it also changes the fill's type and moves its gradient stops, and returns the fill it ends with.
//! [`sample`] is the `I` key: the same eyedropper, applied to the selection.
//!
// ponytail: differs from the kit: the second tab is "Variables", not "Libraries". The kit's Libraries lists shared
// style libraries; the project has none, and what the tab holds is the project's colour variables, so the name says
// what is in it. The tab shows only where the field can follow a variable (the kit shows both tabs always).
// ponytail: differs from the kit: the format list opens inline under its field, not as a menu. egui keeps one popup
// open at a time, so a menu opened from this popover closes the popover (the first version of the picker lost its
// window that way); an inline list keeps the same field and the same three choices and cannot close anything.
// ponytail: differs from the kit: the fill-type row has four types (solid, linear, radial, angular). Diamond, video and
// pattern fills are not in the model, and an image fill needs a picture of the board, so it is added from the Fill
// section's "+" and has no colour to pick.

mod fill_types;
mod hsv;
mod page_colors;
mod recent;
pub mod sample;
mod surface;
mod variables_tab;

pub use page_colors::{current as current_page_colors, refresh as refresh_page_colors};
pub use variables_tab::{Choice, list as variable_list};

use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets::{self, IconButtonSize, Tab};
use eframe::egui::{self, Id, Sense, Ui, vec2};
use fc_core::color::css::ColorFormat;
use fc_core::design_tree::check::TextContrast;
use fc_core::variables::Palette;
use fc_core::Rgba;
use fc_core::paint::FillKind;
use hsv::Hsv;

/// Vertical gap between the picker's parts, and the gap in a row (screen points).
const GAP: f32 = 8.0;
/// Width of the opacity field (the kit's `Alpha`).
const OPACITY_FIELD_WIDTH: f32 = 56.0;
/// Width of the format select (the kit's `Format select`) and the gap between the three fields of its row.
const FORMAT_SELECT_WIDTH: f32 = 72.0;
const FORMAT_GAP: f32 = 4.0;
/// A page colour's side and the gap between them.
const SWATCH_SIDE: f32 = 20.0;
const SWATCH_GAP: f32 = 6.0;
/// Opacity as a percentage maps to 0–255 with this factor.
const ALPHA_PER_PERCENT: f32 = 2.55;
/// Width of the chip that shows the contrast background.
const CONTRAST_CHIP_SIDE: f32 = 16.0;

/// What a picker needs besides the colour.
pub struct PickerContext<'a> {
    /// Tells pickers apart and keeps this one's state (tab, hue, format) between frames: one per colour field.
    pub id: Id,
    /// "On this page": colours already used on the board.
    pub page_colors: &'a [Rgba],
    /// A field that can follow a variable: its project's variables and the mode the layer resolves them in.
    pub variables: Option<VariablesContext<'a>>,
    /// A text colour's target: the colour under the text and the ratio WCAG asks for.
    pub text_contrast: Option<TextContrast>,
}

/// The variables a field can follow.
pub struct VariablesContext<'a> {
    pub palette: &'a Palette,
    pub mode: &'a str,
}

/// What the user chose in this frame.
#[derive(Clone, Debug, PartialEq)]
pub enum Picked {
    /// A plain colour (it changes every frame while a handle is dragged).
    Color(Rgba),
    /// Follow this variable.
    Variable(String),
    /// "Create variable from this colour".
    CreateVariable,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PickerTab {
    Custom,
    Variables,
}

/// The picker's own state between frames. The colour itself lives in the caller; `hsv` keeps the hue and the
/// saturation that an 8-bit colour can't (a grey has no hue).
#[derive(Clone)]
struct Memory {
    hsv: Hsv,
    tab: PickerTab,
    format: ColorFormat,
    /// Whether the format list is open under the select.
    is_format_open: bool,
    /// The stop of a gradient the square and tracks edit.
    stop: usize,
    /// The last colour chosen, kept until the pointer is up and no field is being typed in, then put in "Recent".
    pending: Option<Rgba>,
}

impl Memory {
    fn new(color: Rgba) -> Memory {
        Memory {
            hsv: Hsv::from_rgba(color),
            tab: PickerTab::Custom,
            format: ColorFormat::Hex,
            is_format_open: false,
            stop: 0,
            pending: None,
        }
    }

    /// Follows a colour changed from outside (the eyedropper, a paste, undo), keeping the hue when the new colour
    /// has none to give.
    fn follow(&mut self, color: Rgba) {
        if self.hsv.to_rgba() == color {
            return;
        }
        let hue = self.hsv.hue;
        self.hsv = Hsv::from_rgba(color);
        if self.hsv.saturation == 0.0 || self.hsv.value == 0.0 {
            self.hsv.hue = hue;
        }
    }

    /// Takes the colour just chosen by a field or a swatch, so the handles move at once.
    fn choose(&mut self, color: Rgba) {
        self.follow(color);
    }
}

/// Draws the picker for `color` and returns what the user chose this frame.
pub fn show(ui: &mut Ui, context: &PickerContext<'_>, color: Rgba) -> Option<Picked> {
    show_inner(ui, context, color, None).picked
}

/// Draws the picker for a whole fill (a solid colour or a gradient): its type row, its gradient bar and the colour
/// of the solid or the selected stop. Returns the fill the user's change leaves, or `None` while nothing changed.
/// An image fill has no colour to pick: the caller doesn't open the picker for it.
pub fn show_fill(ui: &mut Ui, context: &PickerContext<'_>, fill: &FillKind) -> Option<FillKind> {
    show_inner(ui, context, Rgba::TRANSPARENT, Some(fill)).fill
}

/// What one frame of the picker chose.
struct Shown {
    picked: Option<Picked>,
    /// The fill after a change, when the picker was given one.
    fill: Option<FillKind>,
}

fn show_inner(ui: &mut Ui, context: &PickerContext<'_>, color: Rgba, fill: Option<&FillKind>) -> Shown {
    let first_color = fill.map_or(color, |kind| fill_types::edited_color(kind, 0));
    let mut memory = ui.data(|data| data.get_temp::<Memory>(context.id)).unwrap_or_else(|| Memory::new(first_color));
    if context.variables.is_none() {
        memory.tab = PickerTab::Custom;
    }
    ui.spacing_mut().item_spacing = vec2(GAP, GAP);
    header(ui, context, &mut memory);
    let mut edited = fill.cloned();
    let mut is_fill_changed = false;
    if let Some(kind) = &mut edited {
        if let Some(converted) = fill_types::type_row(ui, kind) {
            *kind = converted;
            is_fill_changed = true;
        }
        let stop_count = kind.stops().map_or(1, <[_]>::len);
        memory.stop = memory.stop.min(stop_count - 1);
        is_fill_changed |= fill_types::bar(ui, context.id, kind, &mut memory.stop);
    }
    let color = edited.as_ref().map_or(color, |kind| fill_types::edited_color(kind, memory.stop));
    memory.follow(color);
    let picked = match memory.tab {
        PickerTab::Custom => custom_tab(ui, context, &mut memory, color),
        PickerTab::Variables => variables_tab(ui, context),
    };
    if let Some(Picked::Color(chosen)) = &picked {
        memory.pending = Some(*chosen);
    }
    remember_when_settled(ui, context, &mut memory);
    let stop = memory.stop;
    ui.data_mut(|data| data.insert_temp(context.id, memory));
    let fill = edited.and_then(|mut kind| {
        if let Some(Picked::Color(chosen)) = &picked {
            fill_types::set_edited_color(&mut kind, stop, *chosen);
            is_fill_changed = true;
        }
        is_fill_changed.then_some(kind)
    });
    Shown { picked, fill }
}

/// The header (kit `Header`): the tabs on the left, the close button on the right, a hairline under.
fn header(ui: &mut Ui, context: &PickerContext<'_>, memory: &mut Memory) {
    ui.horizontal(|ui| {
        let mut tabs = vec![Tab { value: PickerTab::Custom, label: "Custom", count: None, tooltip: "" }];
        if context.variables.is_some() {
            tabs.push(Tab { value: PickerTab::Variables, label: "Variables", count: None, tooltip: "Colour variables" });
        }
        widgets::tabs(ui, &mut memory.tab, &tabs);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let close = widgets::icon_button(ui, Icon::X, IconButtonSize::Small, false, "Close");
            surface::note_rect(ui, "close", close.rect);
            if close.clicked() {
                ui.close();
            }
        });
    });
    widgets::separator(ui);
}

/// Puts the colour chosen last in "Recent" once the choice is settled: the pointer is up (a drag chooses on every
/// frame) and no text field is being typed in (a key chooses on every key).
fn remember_when_settled(ui: &Ui, context: &PickerContext<'_>, memory: &mut Memory) {
    let Some(color) = memory.pending else { return };
    let is_pointer_down = ui.input(|input| input.pointer.any_down());
    let is_typing = ui.data(|data| data.get_temp::<String>(context.id.with("value")).is_some());
    if is_pointer_down || is_typing {
        return;
    }
    recent::remember(ui.ctx(), color);
    memory.pending = None;
}

fn variables_tab(ui: &mut Ui, context: &PickerContext<'_>) -> Option<Picked> {
    let variables = context.variables.as_ref()?;
    let choice = variable_list(ui, variables.palette, variables.mode, None)?;
    match choice {
        Choice::Variable(name) => Some(Picked::Variable(name)),
        // The list offers it only for a bound field, and this one isn't.
        Choice::Detach => None,
    }
}

fn custom_tab(ui: &mut Ui, context: &PickerContext<'_>, memory: &mut Memory, color: Rgba) -> Option<Picked> {
    let mut chosen: Option<Rgba> = None;
    if surface::saturation_value(ui, &mut memory.hsv) {
        chosen = Some(memory.hsv.to_rgba());
    }
    ui.horizontal(|ui| {
        if let Some(sampled) = eyedropper(ui, context.id, color) {
            chosen = Some(sampled);
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = GAP;
            if surface::hue(ui, &mut memory.hsv) || surface::opacity(ui, &mut memory.hsv) {
                chosen = Some(memory.hsv.to_rgba());
            }
        });
    });
    if let Some(typed) = format_row(ui, context.id, memory, color) {
        chosen = Some(typed);
    }
    if let Some(target) = &context.text_contrast {
        contrast_row(ui, target, chosen.unwrap_or(color));
    }
    if let Some(swatch) = swatch_groups(ui, context.page_colors, &recent::current(ui.ctx()), color) {
        chosen = Some(swatch);
    }
    let mut wants_variable = false;
    if context.variables.is_some() {
        widgets::separator(ui);
        let create = widgets::menu_row(ui, widgets::MenuRowKind::Default, Some(Icon::Plus), "Create variable", "");
        wants_variable = create.clicked();
    }
    if let Some(color) = chosen {
        memory.choose(color);
        return Some(Picked::Color(color));
    }
    wants_variable.then_some(Picked::CreateVariable)
}

/// The eyedropper (`I` does the same on the canvas): the sampled pixel, with the opacity the field has.
fn eyedropper(ui: &mut Ui, id: Id, current: Rgba) -> Option<Rgba> {
    let sampled = crate::swatch_font::eyedropper::button(ui, id.with("eyedropper"))?;
    Some(Rgba([sampled.0[0], sampled.0[1], sampled.0[2], current.0[3]]))
}

/// The format select, its text field and the opacity percentage. Returns the colour the user typed or dragged.
fn format_row(ui: &mut Ui, id: Id, memory: &mut Memory, color: Rgba) -> Option<Rgba> {
    let mut typed = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = FORMAT_GAP;
        let select = widgets::select_field(ui, memory.format.label(), FORMAT_SELECT_WIDTH, memory.is_format_open);
        surface::note_rect(ui, "format", select.rect);
        if select.clicked() {
            memory.is_format_open = !memory.is_format_open;
        }
        let value_width = (ui.available_width() - OPACITY_FIELD_WIDTH - 2.0 * FORMAT_GAP).max(0.0);
        if let Some(parsed) = value_field(ui, id, memory.format, color, value_width) {
            typed = Some(parsed);
        }
        let mut percent = (f32::from(color.0[3]) / ALPHA_PER_PERCENT).round();
        let field = egui::DragValue::new(&mut percent).range(0.0..=100.0).fixed_decimals(0).suffix("%");
        if widgets::drag_value(ui, field, OPACITY_FIELD_WIDTH).changed() {
            let alpha = (percent * ALPHA_PER_PERCENT).round().clamp(0.0, 255.0) as u8;
            typed = Some(Rgba([color.0[0], color.0[1], color.0[2], alpha]));
        }
    });
    if memory.is_format_open {
        format_list(ui, memory);
    }
    typed
}

/// The three formats under the select, the current one checked. A click picks it and closes the list.
fn format_list(ui: &mut Ui, memory: &mut Memory) {
    widgets::menu_frame().show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for format in ColorFormat::ALL {
            let kind = if format == memory.format { widgets::MenuRowKind::Checked } else { widgets::MenuRowKind::Default };
            let row = widgets::menu_row(ui, kind, None, format.label(), "");
            surface::note_rect(ui, format.label(), row.rect);
            if row.clicked() {
                memory.format = format;
                memory.is_format_open = false;
            }
        }
    });
}

/// The colour as text in the chosen format. While it has focus the typed text stays; a text that reads as a colour
/// (its own format's shorthand, or any CSS colour) is chosen on every key.
fn value_field(ui: &mut Ui, id: Id, format: ColorFormat, color: Rgba, width: f32) -> Option<Rgba> {
    let text_id = id.with("value");
    let mut text = ui.data(|data| data.get_temp::<String>(text_id)).unwrap_or_else(|| format.show(color));
    let hint = format.label();
    let response = widgets::Input::new(&mut text).hint(hint).width(width).id_salt(text_id).show(ui);
    let parsed = if response.changed() { format.read(&text, color) } else { None };
    if response.has_focus() {
        ui.data_mut(|data| data.insert_temp(text_id, text));
    } else {
        // Not typing: the field shows the colour as it is now.
        ui.data_mut(|data| data.remove::<String>(text_id));
    }
    parsed.filter(|parsed| *parsed != color)
}

/// "On this page" and "Recent": swatches of the colours the board uses and the ones chosen lately, under one
/// hairline. Returns the one clicked, with the opacity the field has.
fn swatch_groups(ui: &mut Ui, page: &[Rgba], recent: &[Rgba], current: Rgba) -> Option<Rgba> {
    if page.is_empty() && recent.is_empty() {
        return None;
    }
    widgets::separator(ui);
    let mut clicked = None;
    for (caption, colors) in [("On this page", page), ("Recent", recent)] {
        if colors.is_empty() {
            continue;
        }
        if let Some(swatch) = swatch_row(ui, caption, colors, current) {
            clicked = Some(swatch);
        }
    }
    clicked
}

/// One captioned row of swatches (kit `Page colors`, `Recent colors`). Returns the one clicked.
fn swatch_row(ui: &mut Ui, caption: &str, colors: &[Rgba], current: Rgba) -> Option<Rgba> {
    let caption = egui::RichText::new(caption).font(theme::medium(theme::UI_XS));
    ui.label(caption.color(theme::text_secondary()));
    let mut clicked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(SWATCH_GAP, SWATCH_GAP);
        for &swatch in colors {
            let (rect, response) = ui.allocate_exact_size(egui::Vec2::splat(SWATCH_SIDE), Sense::click());
            let [red, green, blue, alpha] = swatch.0;
            let chip = egui::Color32::from_rgba_unmultiplied(red, green, blue, alpha);
            widgets::paint_color_chip(ui.painter(), rect, chip, theme::bg_elevated());
            if swatch.0[..3] == current.0[..3] {
                let ring = egui::Stroke::new(2.0, theme::accent());
                ui.painter().rect_stroke(rect.expand(2.0), theme::RADIUS_SM + 2, ring, egui::StrokeKind::Inside);
            }
            let hex = ColorFormat::Hex.show(swatch);
            if response.on_hover_text(hex).clicked() {
                clicked = Some(Rgba([red, green, blue, current.0[3]]));
            }
        }
    });
    clicked
}

/// The contrast line of a text colour: the colour under the text, the ratio and whether it reaches what WCAG AA asks.
fn contrast_row(ui: &mut Ui, target: &TextContrast, color: Rgba) {
    widgets::separator(ui);
    ui.horizontal(|ui| {
        let (chip_rect, _) = ui.allocate_exact_size(egui::Vec2::splat(CONTRAST_CHIP_SIDE), Sense::hover());
        let [red, green, blue, alpha] = target.background.0;
        let chip = egui::Color32::from_rgba_unmultiplied(red, green, blue, alpha);
        widgets::paint_color_chip(ui.painter(), chip_rect, chip, theme::bg_elevated());
        let verdict = ContrastVerdict::of(target, color);
        ui.label(egui::RichText::new(verdict.ratio_text()).font(theme::medium(theme::UI_SM)).color(theme::text_primary()));
        let (icon_rect, _) = ui.allocate_exact_size(egui::Vec2::splat(theme::ICON_SIZE), Sense::hover());
        icons::paint(ui.painter(), icon_rect, verdict.icon(), verdict.color());
        ui.label(egui::RichText::new(verdict.note()).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
    });
}

/// How a text colour does against its background.
struct ContrastVerdict {
    ratio: f32,
    needed: f32,
    passes: bool,
}

impl ContrastVerdict {
    fn of(target: &TextContrast, color: Rgba) -> ContrastVerdict {
        ContrastVerdict { ratio: target.ratio(color), needed: target.needed, passes: target.is_met_by(color) }
    }

    /// `4.8:1`.
    fn ratio_text(&self) -> String {
        format!("{:.1}:1", self.ratio)
    }

    fn note(&self) -> String {
        if self.passes { "Passes AA".to_owned() } else { format!("Needs {}:1 for AA", self.needed) }
    }

    fn icon(&self) -> Icon {
        if self.passes { Icon::CheckCircle } else { Icon::WarningCircle }
    }

    fn color(&self) -> egui::Color32 {
        if self.passes { theme::success() } else { theme::danger() }
    }
}

#[cfg(test)]
mod tests;

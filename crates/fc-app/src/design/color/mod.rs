//! Design's colour picker (kit G-07, `Popover/ColorPicker`): a saturation and brightness square, a hue track, an
//! opacity track, the eyedropper, a format field that reads Hex, RGB or HSL (and any CSS colour pasted in it), the
//! colours the page already uses, the contrast of a text colour against what is under the text, and a Variables tab
//! with "Create variable from this colour".
//!
//! The widget only edits what it is given and says what the user chose ([`Picked`]); the caller turns that into
//! its Command (`item_style`, a `design_apply` bind, `variables_from_color`). [`sample`] is the `I` key: the same
//! eyedropper, applied to the selection.
//!
// ponytail: the format is a three-way switch above the field, not the kit's select: a select's menu is a second
// popup, and a click in it would close this one. The kit's fill-type row and gradient bar belong to the Fill
// section (each gradient stop has its own colour field, which opens this picker), so the popover has no fill types.

mod hsv;
mod page_colors;
pub mod sample;
mod surface;
mod variables_tab;

pub use page_colors::{current as current_page_colors, refresh as refresh_page_colors};
pub use variables_tab::{Choice, list as variable_list};

use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets::{self, Segment, SegmentContent, Tab};
use eframe::egui::{self, Id, Sense, Ui, vec2};
use fc_core::color::css::ColorFormat;
use fc_core::design_tree::check::TextContrast;
use fc_core::variables::Palette;
use fc_core::Rgba;
use hsv::Hsv;

/// Vertical gap between the picker's parts, and the gap in a row (screen points).
const GAP: f32 = 8.0;
/// Width of the opacity field (the kit's `Alpha`).
const OPACITY_FIELD_WIDTH: f32 = 56.0;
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
}

impl Memory {
    fn new(color: Rgba) -> Memory {
        Memory { hsv: Hsv::from_rgba(color), tab: PickerTab::Custom, format: ColorFormat::Hex }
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
    let mut memory = ui.data(|data| data.get_temp::<Memory>(context.id)).unwrap_or_else(|| Memory::new(color));
    memory.follow(color);
    if context.variables.is_none() {
        memory.tab = PickerTab::Custom;
    }
    ui.spacing_mut().item_spacing = vec2(GAP, GAP);
    if context.variables.is_some() {
        let tabs = [
            Tab { value: PickerTab::Custom, label: "Custom", count: None, tooltip: "" },
            Tab { value: PickerTab::Variables, label: "Variables", count: None, tooltip: "Colour variables" },
        ];
        widgets::tabs(ui, &mut memory.tab, &tabs);
    }
    let picked = match memory.tab {
        PickerTab::Custom => custom_tab(ui, context, &mut memory, color),
        PickerTab::Variables => variables_tab(ui, context),
    };
    ui.data_mut(|data| data.insert_temp(context.id, memory));
    picked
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
    if let Some(swatch) = page_colors(ui, context.page_colors, color) {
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

/// The format switch, its text field and the opacity percentage. Returns the colour the user typed or dragged.
fn format_row(ui: &mut Ui, id: Id, memory: &mut Memory, color: Rgba) -> Option<Rgba> {
    let mut typed = None;
    let segments = ColorFormat::ALL.map(|format| Segment::new(format, SegmentContent::Text(format.label())));
    widgets::segmented(ui, &mut memory.format, &segments);
    ui.horizontal(|ui| {
        let value_width = (ui.available_width() - OPACITY_FIELD_WIDTH - GAP).max(0.0);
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
    typed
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

/// "On this page": swatches of the colours the board uses. Returns the one clicked.
fn page_colors(ui: &mut Ui, colors: &[Rgba], current: Rgba) -> Option<Rgba> {
    if colors.is_empty() {
        return None;
    }
    widgets::separator(ui);
    let caption = egui::RichText::new("On this page").font(theme::regular(theme::UI_SM));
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

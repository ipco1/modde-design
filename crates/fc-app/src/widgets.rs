//! Shared chrome components from the interface kit (`modde ui.pen`, frame `03 · Componentes base`).
//!
//! This file has buttons, icon and tool buttons, switch, badges, avatars, panel sections, property rows, menu rows,
//! separators and the frames. The rest is split by topic and re-exported here, so every component is
//! `widgets::<name>`:
//! - `fields`: `Input` (text, search), `select`, `paint_color_chip`, `color_field`.
//! - `number_input`: the draggable number field with its unit (`NumberInput`), and with a label inside (panels).
//! - `panel`: the frame of the docked right panels (header, collapse button, the sections' column).
//! - `choices`: `checkbox`, `radio`, `segmented`, `tabs`.
//! - `hints`: kit tooltips (`TooltipExt::tooltip`, `tooltip_with_shortcut`) and `shortcut_keys`.
//! - `surfaces`: `empty_state`, `popover_frame`, `modal_title_bar`, `modal_footer`, `collapsible_section`,
//!   `skeleton_block`.
//!
//! Toasts live in `toast.rs` and the banner under the top bar in `banner.rs`.
//!
//! Every UI module builds its chrome from these, so equal things look equal. Colours and sizes come from `theme.rs`.
//! The words these functions are given (labels, titles, tooltips) are interface text: they are shown through
//! `i18n::tr`, so they read in the user's language. A row or label that shows something people wrote must not be
//! drawn by a function that translates (`menu_row_verbatim`, `nav_row`).
//! Each function allocates its own space and returns the `Response`; the caller adds a tooltip with
//! `.tooltip(..)` (dark, as the kit) unless the function takes one. Nothing here changes the model.


mod choices;
mod fields;
mod hints;
mod number_input;
pub mod overlay;
pub mod panel;
pub(crate) mod number_entry;
pub mod reorder;
mod surfaces;

pub use choices::*;
pub use fields::*;
pub use hints::*;
pub use number_input::{FieldLabel, FieldPrefix, NumberSpec, number_input, number_input_labelled};
pub use surfaces::*;

use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::theme;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use fc_core::color::palette::{PALETTE, PaletteGroup};
use fc_core::ids::PersonId;
use fc_core::project_info::Person;

/// Height of a medium button (`Button/*/md`).
pub const BUTTON_HEIGHT_MD: f32 = 32.0;
/// Height of a small button (`Button/*/sm`).
pub const BUTTON_HEIGHT_SM: f32 = 24.0;
/// Inner padding left and right of a button label, medium and small.
const BUTTON_PADDING_X_MD: f32 = 12.0;
const BUTTON_PADDING_X_SM: f32 = 8.0;
/// Gap between a button's leading icon and its label.
const BUTTON_ICON_GAP: f32 = 6.0;
/// Switch track size (`switch/*`).
const SWITCH_SIZE: Vec2 = vec2(28.0, 16.0);
/// Height of a badge pill (`Badge/*`).
const BADGE_HEIGHT: f32 = 16.0;
/// Height of a menu row (`MenuItem/*`).
pub const MENU_ROW_HEIGHT: f32 = 28.0;
/// Height of a panel property row (`PropertyRow/*`).
pub const PROPERTY_ROW_HEIGHT: f32 = 28.0;
/// Height of a panel section header (`PanelSection/*`).
pub const SECTION_HEADER_HEIGHT: f32 = 32.0;
/// Panel content inset left and right (`PanelSection`).
pub const PANEL_INSET: f32 = 16.0;

// ---------------------------------------------------------------------------------------------------------------
// Buttons
// ---------------------------------------------------------------------------------------------------------------

/// Which button of the kit (`Button/<kind>`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    /// The one accent action of a view: Compartir, Crear, Nuevo proyecto.
    Primary,
    /// Neutral filled action: Cancelar.
    Secondary,
    /// Text-only action in bars and panels.
    Ghost,
    /// Destructive confirmation: Borrar, Mover a la papelera.
    Danger,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonSize {
    Small,
    Medium,
}

impl ButtonSize {
    fn height(self) -> f32 {
        match self {
            ButtonSize::Small => BUTTON_HEIGHT_SM,
            ButtonSize::Medium => BUTTON_HEIGHT_MD,
        }
    }

    fn padding_x(self) -> f32 {
        match self {
            ButtonSize::Small => BUTTON_PADDING_X_SM,
            ButtonSize::Medium => BUTTON_PADDING_X_MD,
        }
    }

    fn font_size(self) -> f32 {
        match self {
            ButtonSize::Small => theme::UI_SM,
            ButtonSize::Medium => theme::UI_MD,
        }
    }
}

/// Fill, hairline and label colour of a button in its current state (`Button/<kind>`, default · hover · pressed ·
/// disabled). Only `Secondary` has a hairline.
fn button_look(kind: ButtonKind, response: &Response, is_enabled: bool) -> (Color32, Option<Color32>, Color32) {
    let palette = theme::palette();
    let is_pressed = response.is_pointer_button_down_on();
    let is_hovered = response.hovered();
    if !is_enabled {
        return match kind {
            ButtonKind::Primary | ButtonKind::Danger => (palette.bg_pressed, None, palette.text_tertiary),
            ButtonKind::Secondary => (Color32::TRANSPARENT, Some(palette.border_default), palette.text_tertiary),
            ButtonKind::Ghost => (Color32::TRANSPARENT, None, palette.text_tertiary),
        };
    }
    match kind {
        ButtonKind::Primary => {
            let fill = pick(is_pressed, is_hovered, palette.accent_fill_pressed, palette.accent_fill_hover, palette.accent_fill);
            (fill, None, palette.text_on_accent)
        }
        ButtonKind::Danger => {
            let pressed = darken(palette.danger, DANGER_PRESSED_DARKEN);
            let hovered = darken(palette.danger, DANGER_HOVER_DARKEN);
            (pick(is_pressed, is_hovered, pressed, hovered, palette.danger), None, palette.text_on_accent)
        }
        ButtonKind::Secondary => {
            let overlay = pick(is_pressed, is_hovered, palette.bg_pressed, palette.bg_hover, Color32::TRANSPARENT);
            (over(overlay, palette.bg_button_secondary), Some(palette.border_default), palette.text_primary)
        }
        ButtonKind::Ghost => {
            let fill = pick(is_pressed, is_hovered, palette.bg_pressed, palette.bg_hover, Color32::TRANSPARENT);
            (fill, None, palette.text_primary)
        }
    }
}

/// How much darker the danger fill gets on hover and while pressed (the pen has no `danger/hover` variable).
const DANGER_HOVER_DARKEN: f32 = 0.1;
const DANGER_PRESSED_DARKEN: f32 = 0.2;

/// `color` moved `amount` (0..=1) of the way to black, for hover and pressed tones of a solid fill.
fn darken(color: Color32, amount: f32) -> Color32 {
    color.lerp_to_gamma(Color32::BLACK, amount)
}

/// `top` painted over `bottom`, as one colour (both may be translucent; `Color32` is premultiplied).
pub(crate) fn over(top: Color32, bottom: Color32) -> Color32 {
    let keep = 1.0 - f32::from(top.a()) / 255.0;
    let channel = |upper: u8, lower: u8| (f32::from(upper) + f32::from(lower) * keep).round().min(255.0) as u8;
    Color32::from_rgba_premultiplied(
        channel(top.r(), bottom.r()),
        channel(top.g(), bottom.g()),
        channel(top.b(), bottom.b()),
        channel(top.a(), bottom.a()),
    )
}

fn pick(is_pressed: bool, is_hovered: bool, pressed: Color32, hovered: Color32, idle: Color32) -> Color32 {
    if is_pressed {
        return pressed;
    }
    if is_hovered {
        return hovered;
    }
    idle
}

/// A text button with an optional leading icon (`Button/<kind>/<size>`). Disabled when the `Ui` is disabled.
pub fn button(ui: &mut Ui, kind: ButtonKind, size: ButtonSize, icon: Option<Icon>, label: &str) -> Response {
    show_button(ui, &ButtonSpec { kind, size, icon, label, has_caret: false, width: None })
}

/// A medium button as wide as the row, its label centred (the right panel's group actions: "Wrap in a wall").
pub fn wide_button(ui: &mut Ui, kind: ButtonKind, label: &str) -> Response {
    let width = ui.available_width();
    let spec = ButtonSpec { kind, size: ButtonSize::Medium, icon: None, label, has_caret: false, width: Some(width) };
    show_button(ui, &spec)
}

/// A button `width` wide with its icon and label centred: the one that takes what a hugging button leaves in a row
/// of actions (Motion's "Add to queue" next to "Export").
pub fn sized_button(
    ui: &mut Ui,
    kind: ButtonKind,
    size: ButtonSize,
    icon: Option<Icon>,
    label: &str,
    width: f32,
) -> Response {
    show_button(ui, &ButtonSpec { kind, size, icon, label, has_caret: false, width: Some(width) })
}

/// A secondary button with an optional leading icon and a caret that opens a menu (Home's `Status: all ▾`). It
/// stays pressed while the menu it opens (`Popup::menu(&response)`) is open; the caller shows the menu.
pub fn menu_button(ui: &mut Ui, icon: Option<Icon>, label: &str) -> Response {
    let kind = ButtonKind::Secondary;
    let spec = ButtonSpec { kind, size: ButtonSize::Medium, icon, label, has_caret: true, width: None };
    show_button(ui, &spec)
}

/// Everything a text button shows.
struct ButtonSpec<'a> {
    kind: ButtonKind,
    size: ButtonSize,
    icon: Option<Icon>,
    label: &'a str,
    /// A caret after the label: the button opens a menu.
    has_caret: bool,
    /// A fixed width (the content is centred in it); `None` hugs the content.
    width: Option<f32>,
}

/// Size of the caret of a menu button.
const BUTTON_CARET_SIZE: f32 = 12.0;

fn show_button(ui: &mut Ui, spec: &ButtonSpec<'_>) -> Response {
    let size = spec.size;
    let label = tr(spec.label);
    let font = theme::medium(size.font_size());
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, Color32::PLACEHOLDER);
    let icon_width = if spec.icon.is_some() { theme::ICON_SIZE + BUTTON_ICON_GAP } else { 0.0 };
    let caret_width = if spec.has_caret { BUTTON_ICON_GAP + BUTTON_CARET_SIZE } else { 0.0 };
    let content_width = icon_width + galley.size().x + caret_width;
    let width = spec.width.unwrap_or(size.padding_x() * 2.0 + content_width);
    let role = if spec.has_caret { egui::Role::ComboBox } else { egui::Role::Button };
    let (rect, response) = ui.allocate_exact_size(vec2(width, size.height()), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(role, ui.is_enabled(), label));
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let is_open = spec.has_caret && egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&response));
    let (fill, hairline, text_color) = button_look(spec.kind, &response, ui.is_enabled());
    let fill = if is_open { over(theme::bg_pressed(), theme::palette().bg_button_secondary) } else { fill };
    let painter = ui.painter();
    painter.rect_filled(rect, theme::RADIUS_MD, fill);
    if let Some(hairline) = hairline {
        painter.rect_stroke(rect, theme::RADIUS_MD, Stroke::new(1.0, hairline), StrokeKind::Inside);
    }
    focus_ring(ui, &response, rect, theme::RADIUS_MD);
    let mut x = rect.center().x - content_width / 2.0;
    if let Some(icon) = spec.icon {
        let icon_top = rect.center().y - theme::ICON_SIZE / 2.0;
        let icon_rect = Rect::from_min_size(pos2(x, icon_top), Vec2::splat(theme::ICON_SIZE));
        icons::paint(painter, icon_rect, icon, text_color);
        x += icon_width;
    }
    let label_width = galley.size().x;
    painter.galley(pos2(x, rect.center().y - galley.size().y / 2.0), galley, text_color);
    if spec.has_caret {
        let caret_left = x + label_width + BUTTON_ICON_GAP;
        let caret_rect = Rect::from_min_size(
            pos2(caret_left, rect.center().y - BUTTON_CARET_SIZE / 2.0),
            Vec2::splat(BUTTON_CARET_SIZE),
        );
        let caret = if is_open { Icon::CaretUp } else { Icon::CaretDown };
        let caret_color = if ui.is_enabled() { theme::icon_secondary() } else { theme::icon_disabled() };
        icons::paint(painter, caret_rect, caret, caret_color);
    }
    response
}

/// Size of an icon-only button: 24 in panels and bars (`IconButton/24`), 32 for the top bar (`IconButton/32`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconButtonSize {
    Small,
    Large,
}

impl IconButtonSize {
    fn side(self) -> f32 {
        match self {
            IconButtonSize::Small => theme::ICON_BUTTON_SIZE,
            IconButtonSize::Large => theme::TOOL_BUTTON_SIZE,
        }
    }
}

/// Icon-only button (`IconButton`): a 16 px icon in a 24 or 32 px square, `radius/sm`. `is_active` marks a
/// toggled-on state (filters shown, the grid view picked): the accent with a white icon (`IconButton/active`), as
/// `icons::icon_button`'s `selected`. A panel toggle isn't active (D-02): the open panel says it. Always pass a
/// tooltip: icon-only controls need a name. Disabled when the `Ui` is; the tooltip still shows then.
pub fn icon_button(ui: &mut Ui, icon: Icon, size: IconButtonSize, is_active: bool, tooltip: &str) -> Response {
    let tooltip = tr(tooltip);
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size.side()), Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), is_active, tooltip));
    if ui.is_rect_visible(rect) {
        paint_icon_button(ui, rect, &response, icon, is_active);
    }
    response.tooltip(tooltip)
}

/// Paints an icon button's fill, focus ring and icon; returns the icon colour.
fn paint_icon_button(ui: &Ui, rect: Rect, response: &Response, icon: Icon, is_active: bool) -> Color32 {
    let palette = theme::palette();
    let is_enabled = ui.is_enabled();
    let is_pressed = response.is_pointer_button_down_on();
    let fill = match (is_enabled, is_active) {
        (false, _) => Color32::TRANSPARENT,
        (true, true) => palette.accent,
        (true, false) => {
            let is_hovered = response.hovered();
            pick(is_pressed, is_hovered, palette.bg_pressed, palette.bg_hover, Color32::TRANSPARENT)
        }
    };
    let painter = ui.painter();
    painter.rect_filled(rect, theme::RADIUS_SM, fill);
    focus_ring(ui, response, rect, theme::RADIUS_SM);
    let color = match (is_enabled, is_active) {
        (false, _) => palette.icon_disabled,
        (true, true) => palette.icon_on_accent,
        (true, false) => palette.icon_default,
    };
    icons::paint(painter, Rect::from_center_size(rect.center(), Vec2::splat(theme::ICON_SIZE)), icon, color);
    color
}

/// The 4 px triangle in the bottom-right corner of a button that opens a menu or a flyout.
fn paint_flyout_marker(painter: &egui::Painter, rect: Rect, color: Color32) {
    let corner = rect.right_bottom() + vec2(-FLYOUT_MARKER_INSET, -FLYOUT_MARKER_INSET);
    let points = vec![
        corner,
        corner + vec2(-FLYOUT_MARKER_SIZE, 0.0),
        corner + vec2(0.0, -FLYOUT_MARKER_SIZE),
    ];
    painter.add(egui::Shape::convex_polygon(points, color, Stroke::NONE));
}

/// Size of the flyout triangle and its distance from the button's corner.
const FLYOUT_MARKER_SIZE: f32 = 4.0;
const FLYOUT_MARKER_INSET: f32 = 4.0;

/// Canvas tool button (`ToolButton`, 32×32). The active tool is an accent fill with a white icon.
/// `has_flyout` draws the small caret of a tool group that opens a flyout.
pub fn tool_button(ui: &mut Ui, icon: Icon, is_active: bool, has_flyout: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(theme::TOOL_BUTTON_SIZE), Sense::click_and_drag());
    if ui.is_rect_visible(rect) {
        paint_tool_button(ui, rect, &response, icon, is_active, has_flyout);
    }
    response
}

/// Paints a tool button into an already allocated `rect` (for bars that lay out their own hit areas).
pub fn paint_tool_button(ui: &Ui, rect: Rect, response: &Response, icon: Icon, is_active: bool, has_flyout: bool) {
    let palette = theme::palette();
    let is_pressed = response.is_pointer_button_down_on();
    let (fill, color) = if is_active {
        (palette.accent, palette.icon_on_accent)
    } else if is_pressed {
        (palette.bg_pressed, palette.icon_default)
    } else if response.hovered() {
        (palette.bg_hover, palette.icon_default)
    } else {
        (Color32::TRANSPARENT, palette.icon_default)
    };
    let painter = ui.painter();
    painter.rect_filled(rect, theme::RADIUS_MD, fill);
    focus_ring(ui, response, rect, theme::RADIUS_MD);
    let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(theme::ICON_SIZE_LG));
    icons::paint(painter, icon_rect, icon, color);
    if has_flyout {
        paint_flyout_marker(painter, rect, color);
    }
}

/// Paints a wide tool button that opens a flyout (`ToolButton`, flyout: yes; the toolbar's "More ▾") into `rect`:
/// the icon centred in the left 32 px and a small down caret on the right. Accent fill when `is_active` (the tool in
/// use lives in the flyout); pressed while `is_open`.
pub fn paint_flyout_tool_button(ui: &Ui, rect: Rect, response: &Response, icon: Icon, is_active: bool, is_open: bool) {
    let palette = theme::palette();
    let (fill, color) = if is_active {
        (palette.accent, palette.icon_on_accent)
    } else if is_open || response.is_pointer_button_down_on() {
        (palette.bg_pressed, palette.icon_default)
    } else if response.hovered() {
        (palette.bg_hover, palette.icon_default)
    } else {
        (Color32::TRANSPARENT, palette.icon_default)
    };
    let painter = ui.painter();
    painter.rect_filled(rect, theme::RADIUS_MD, fill);
    focus_ring(ui, response, rect, theme::RADIUS_MD);
    let icon_center = pos2(rect.left() + theme::TOOL_BUTTON_SIZE / 2.0, rect.center().y);
    icons::paint(painter, Rect::from_center_size(icon_center, Vec2::splat(theme::ICON_SIZE_LG)), icon, color);
    // The kit's caret: a filled 6 × 3 triangle pointing down.
    let caret = pos2(rect.right() - FLYOUT_CARET_INSET, rect.center().y);
    let half = FLYOUT_CARET_SIZE / 2.0;
    let points = vec![caret + vec2(-half.x, -half.y), caret + vec2(half.x, -half.y), caret + vec2(0.0, half.y)];
    painter.add(egui::Shape::convex_polygon(points, color, Stroke::NONE));
}

/// The caret of a wide flyout tool button, and its centre's distance from the button's right edge.
const FLYOUT_CARET_SIZE: Vec2 = vec2(6.0, 3.0);
const FLYOUT_CARET_INSET: f32 = 10.0;

/// Draws the 2 px accent focus ring outside `rect` while the widget has keyboard focus.
pub fn focus_ring(ui: &Ui, response: &Response, rect: Rect, radius: u8) {
    if !response.has_focus() {
        return;
    }
    let ring = rect.expand(theme::FOCUS_RING_OFFSET);
    let stroke = Stroke::new(theme::FOCUS_RING_WIDTH, theme::accent());
    ui.painter().rect_stroke(ring, radius, stroke, StrokeKind::Outside);
}

// ---------------------------------------------------------------------------------------------------------------
// Toggles and badges
// ---------------------------------------------------------------------------------------------------------------

/// Switch with a label on its right (`switch/*`). Returns the response of the whole row; `changed()` is set when
/// the value flips. The caller turns the change into a Command when it edits the model.
pub fn switch(ui: &mut Ui, is_on: &mut bool, label: &str) -> Response {
    let label = tr(label);
    let font = theme::regular(theme::UI_MD);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, theme::text_primary());
    let gap = if label.is_empty() { 0.0 } else { 8.0 };
    let width = SWITCH_SIZE.x + gap + galley.size().x;
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, theme::FIELD_HEIGHT), Sense::click());
    if response.clicked() {
        *is_on = !*is_on;
        response.mark_changed();
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Switch, ui.is_enabled(), *is_on, label));
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let palette = theme::palette();
    let is_enabled = ui.is_enabled();
    let track = Rect::from_min_size(pos2(rect.left(), rect.center().y - SWITCH_SIZE.y / 2.0), SWITCH_SIZE);
    let track_fill = match (is_enabled, *is_on) {
        (false, _) => palette.bg_pressed,
        (true, true) => palette.accent,
        (true, false) => palette.border_control,
    };
    let text_color = if is_enabled { palette.text_primary } else { palette.text_tertiary };
    let painter = ui.painter();
    painter.rect_filled(track, CornerRadius::same(8), track_fill);
    let knob_x = if *is_on { track.right() - 8.0 } else { track.left() + 8.0 };
    // The knob is white in both themes, like the text on the accent.
    painter.circle_filled(pos2(knob_x, track.center().y), 6.0, palette.text_on_accent);
    focus_ring(ui, &response, track, 8);
    let text_pos = pos2(track.right() + gap, rect.center().y - galley.size().y / 2.0);
    painter.galley(text_pos, galley, text_color);
    response
}

/// Which badge of the kit (`Badge/*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadgeKind {
    /// "Pronto": a feature that isn't available yet. Primary text on the pressed overlay: it is the only thing that
    /// tells the user why the control does nothing, so it keeps 4.5:1 on every surface (the pen's grey on grey
    /// doesn't).
    Soon,
    /// A count, accent filled.
    Count,
}

/// A small pill label. Returns its response for tooltips.
pub fn badge(ui: &mut Ui, kind: BadgeKind, text: &str) -> Response {
    let text = tr(text);
    let size = vec2(badge_width(ui.painter(), text), BADGE_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    paint_badge(ui.painter(), rect.left_center(), kind, text);
    response
}

/// Width of a badge showing `text`: a one-digit count is a circle, longer text grows the pill.
pub fn badge_width(painter: &egui::Painter, text: &str) -> f32 {
    let galley = painter.layout_no_wrap(text.to_owned(), theme::medium(theme::UI_XS), Color32::PLACEHOLDER);
    (galley.size().x + BADGE_PADDING_X * 2.0).max(BADGE_HEIGHT)
}

/// Paints a badge with its left edge at `left_center`, for a control that owns the space and the hover (a segment
/// with a "Soon" badge). Returns the badge's rect.
pub fn paint_badge(painter: &egui::Painter, left_center: egui::Pos2, kind: BadgeKind, text: &str) -> Rect {
    let palette = theme::palette();
    let (fill, color) = match kind {
        BadgeKind::Soon => (palette.bg_pressed, palette.text_primary),
        BadgeKind::Count => (palette.accent_fill, palette.text_on_accent),
    };
    let size = vec2(badge_width(painter, text), BADGE_HEIGHT);
    let rect = Rect::from_min_size(pos2(left_center.x, left_center.y - BADGE_HEIGHT / 2.0), size);
    painter.rect_filled(rect, CornerRadius::same(8), fill);
    painter.text(rect.center(), Align2::CENTER_CENTER, text, theme::medium(theme::UI_XS), color);
    rect
}

/// Text inset left and right inside a badge.
const BADGE_PADDING_X: f32 = 6.0;

// ---------------------------------------------------------------------------------------------------------------
// People
// ---------------------------------------------------------------------------------------------------------------

/// One person for an avatar: their initials and their colour (people colour is content, not chrome).
#[derive(Clone, Debug)]
pub struct AvatarPerson {
    pub initials: String,
    pub color: Color32,
}

/// Paints a round avatar with initials (`Avatar/initials/<size>`) centred on `center`. `diameter` is 20, 24 or 32.
pub fn paint_avatar(painter: &egui::Painter, center: egui::Pos2, diameter: f32, person: &AvatarPerson) {
    let radius = diameter / 2.0;
    painter.circle(center, radius, person.color, Stroke::new(1.5, theme::bg_panel()));
    let font_size = if diameter <= 20.0 { 9.0 } else { theme::UI_XS };
    // Initials are white on the person's colour in both themes (the people palette is picked for it).
    let font = theme::semibold(font_size);
    painter.text(center, Align2::CENTER_CENTER, &person.initials, font, theme::text_on_accent());
}

/// Overlapping avatars (`AvatarStack`): up to `max_shown`, then a grey "+N".
pub fn avatar_stack(ui: &mut Ui, people: &[AvatarPerson], diameter: f32, max_shown: usize) -> Response {
    let shown = people.len().min(max_shown);
    let extra = people.len() - shown;
    let step = diameter * 0.7;
    let slots = shown + usize::from(extra > 0);
    let width = if slots == 0 { 0.0 } else { diameter + step * (slots - 1) as f32 };
    let (rect, response) = ui.allocate_exact_size(vec2(width, diameter), Sense::hover());
    let painter = ui.painter();
    for (index, person) in people.iter().take(shown).enumerate() {
        let center = pos2(rect.left() + diameter / 2.0 + step * index as f32, rect.center().y);
        paint_avatar(painter, center, diameter, person);
    }
    if extra > 0 {
        let more = AvatarPerson { initials: format!("+{extra}"), color: theme::border_strong() };
        let center = pos2(rect.left() + diameter / 2.0 + step * shown as f32, rect.center().y);
        paint_avatar(painter, center, diameter, &more);
    }
    response
}

/// "Sebastian Castro" → "SC", "ana" → "A", "" → "?": the initials an avatar shows.
pub fn initials(name: &str) -> String {
    let letters: String = name.split_whitespace().take(2).filter_map(|word| word.chars().next()).collect();
    if letters.is_empty() { "?".to_owned() } else { letters.to_uppercase() }
}

/// How many person colours there are: the palette's solid colours. [`person_color`] wraps around after them.
pub const PERSON_COLOR_COUNT: usize = 12;

/// The colour of the person at `position` in the workspace's people list: the palette's solid colours in turn, in
/// their dark variant so white initials keep their contrast. The board's top bar and Home both use it, so a person
/// has one colour everywhere.
// ponytail: by list position until people get a colour of their own (DR10); the to-do chips' `person_fill` still
// picks the light variant.
pub fn person_color(position: usize) -> Color32 {
    let mut solids = PALETTE.iter().filter(|entry| entry.group == PaletteGroup::Solid);
    let count = solids.clone().count().max(1);
    match solids.nth(position % count) {
        Some(entry) => theme::color(entry.dark, 1.0),
        None => theme::border_strong(),
    }
}

/// The avatar of `person` (shown as `name`): their initials on their [`person_color`]. The top bar, Share and Home
/// all draw people through it, so a person looks the same everywhere.
pub fn person_avatar(people: &[Person], person: PersonId, name: &str) -> AvatarPerson {
    let position = people.iter().position(|known| known.id == person).unwrap_or(0);
    AvatarPerson { initials: initials(name), color: person_color(position) }
}

// ---------------------------------------------------------------------------------------------------------------
// Brand
// ---------------------------------------------------------------------------------------------------------------

// The Modde isotipo (pen `brand/logo`, SeZoN) and logotipo (pen `brand/lockup`, oMDtG), exported from the pen as
// PNGs: their mesh gradient has no SVG equivalent. The lockup has two exports, black letters for the light theme
// and white for the dark one.
const LOGO_PNG: &[u8] = include_bytes!("../assets/brand/logo.png");
const LOCKUP_LIGHT_PNG: &[u8] = include_bytes!("../assets/brand/lockup-light.png");
const LOCKUP_DARK_PNG: &[u8] = include_bytes!("../assets/brand/lockup-dark.png");
/// The logotipo's width over its height (pen 89.45 × 18).
pub const LOCKUP_ASPECT: f32 = 89.45 / 18.0;

/// The Modde isotipo, the gradient D (pen `brand/logo`), in `rect`. Small places: bars, menus, About.
pub fn paint_logo(painter: &egui::Painter, rect: Rect) {
    paint_brand(painter, rect, "brand-logo", LOGO_PNG);
}

/// The Modde logotipo (pen `brand/lockup`) in `rect`, sized `LOCKUP_ASPECT`; its letters follow the theme.
pub fn paint_lockup(painter: &egui::Painter, rect: Rect) {
    match theme::mode() {
        theme::ThemeMode::Light => paint_brand(painter, rect, "brand-lockup-light", LOCKUP_LIGHT_PNG),
        theme::ThemeMode::Dark => paint_brand(painter, rect, "brand-lockup-dark", LOCKUP_DARK_PNG),
    }
}

/// The isotipo as the window's icon (taskbar, title bar, Alt+Tab).
pub fn logo_icon() -> Option<egui::IconData> {
    let image = decode_png(LOGO_PNG)?;
    Some(egui::IconData { width: image.width(), height: image.height(), rgba: image.into_raw() })
}

fn decode_png(png: &[u8]) -> Option<image::RgbaImage> {
    Some(image::load_from_memory_with_format(png, image::ImageFormat::Png).ok()?.to_rgba8())
}

/// Decodes `png` once into a mipmapped texture (the exports are large and drawn small) and paints it in `rect`.
fn paint_brand(painter: &egui::Painter, rect: Rect, key: &'static str, png: &'static [u8]) {
    let ctx = painter.ctx();
    let id = egui::Id::unique(key);
    let texture = ctx.data(|data| data.get_temp::<egui::TextureHandle>(id)).or_else(|| {
        let image = decode_png(png)?;
        let size = [image.width() as usize, image.height() as usize];
        let pixels = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
        let options = egui::TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear));
        let texture = ctx.load_texture(key, pixels, options);
        ctx.data_mut(|data| data.insert_temp(id, texture.clone()));
        Some(texture)
    });
    if let Some(texture) = texture {
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        painter.image(texture.id(), rect, uv, Color32::WHITE);
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Panels and menus
// ---------------------------------------------------------------------------------------------------------------

/// Panel section header (`PanelSection`): semibold title on the left, an optional trailing icon action on the
/// right (for example a "+"). Returns the trailing action's response when there is one.
pub fn section_header(ui: &mut Ui, title: &str, action: Option<(Icon, &str)>) -> Option<Response> {
    let title = tr(title);
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, SECTION_HEADER_HEIGHT), Sense::hover());
    let painter = ui.painter();
    let text_pos = pos2(rect.left(), rect.center().y);
    painter.text(text_pos, Align2::LEFT_CENTER, title, theme::semibold(theme::UI_SM), theme::text_primary());
    let (icon, tooltip) = action?;
    let button_rect =
        Rect::from_center_size(pos2(rect.right() - theme::ICON_BUTTON_SIZE / 2.0, rect.center().y), Vec2::splat(24.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(button_rect));
    Some(icon_button(&mut child, icon, IconButtonSize::Small, false, tooltip))
}

/// Property row (`PropertyRow`): a secondary label in the first third, then `add` fills the rest.
pub fn property_row<R>(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let label = tr(label);
    ui.horizontal(|ui| {
        ui.set_min_height(PROPERTY_ROW_HEIGHT);
        let label_width = (ui.available_width() / 3.0).max(56.0);
        let (rect, _) = ui.allocate_exact_size(vec2(label_width, PROPERTY_ROW_HEIGHT), Sense::hover());
        let font = theme::regular(theme::UI_SM);
        let text_pos = pos2(rect.left(), rect.center().y);
        ui.painter().text(text_pos, Align2::LEFT_CENTER, label, font, theme::text_secondary());
        add(ui)
    })
    .inner
}

/// What sits at the right end of a navigation row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavTrailing {
    None,
    /// A count in secondary text ("12").
    Count(usize),
    /// The "Soon" badge of a place that doesn't exist yet.
    Soon,
}

/// One navigation row (pen `HomeSidebar/item`).
#[derive(Clone, Copy, Debug)]
pub struct NavRow<'a> {
    /// The leading icon; `None` leaves the slot empty for the caller to paint (a board's own icon) into
    /// [`nav_row_icon_rect`].
    pub icon: Option<Icon>,
    pub label: &'a str,
    pub trailing: NavTrailing,
    pub is_selected: bool,
    pub is_enabled: bool,
}

/// Height of a navigation row.
pub const NAV_ROW_HEIGHT: f32 = 32.0;
/// Inset of a navigation row's content, and the gap between its icon, label and trailing part.
const NAV_ROW_PADDING_X: f32 = 8.0;
const NAV_ROW_GAP: f32 = 8.0;

/// A full-width navigation row: icon, label (cut with "…"), count or "Soon"; hover fill, and `accent/subtle` with
/// accent text when selected. A disabled row shows the not-allowed cursor.
pub fn nav_row(ui: &mut Ui, row: &NavRow<'_>) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), NAV_ROW_HEIGHT), Sense::click());
    let response = if row.is_enabled { response } else { response.on_hover_cursor(egui::CursorIcon::NotAllowed) };
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, row.is_enabled, row.is_selected, row.label));
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let palette = theme::palette();
    let painter = ui.painter();
    if row.is_selected {
        painter.rect_filled(rect, theme::RADIUS_MD, palette.accent_subtle);
    } else if row.is_enabled && response.hovered() {
        painter.rect_filled(rect, theme::RADIUS_MD, palette.bg_hover);
    }
    focus_ring(ui, &response, rect, theme::RADIUS_MD);
    let (text_color, icon_color) = match (row.is_enabled, row.is_selected) {
        (false, _) => (palette.text_tertiary, palette.icon_disabled),
        (true, true) => (palette.accent_text, palette.accent_text),
        (true, false) => (palette.text_primary, palette.icon_default),
    };
    let icon_rect = nav_row_icon_rect(rect);
    if let Some(icon) = row.icon {
        icons::paint(painter, icon_rect, icon, icon_color);
    }
    let trailing_width = paint_nav_trailing(painter, rect, row.trailing, row.is_selected);
    let label_left = icon_rect.right() + NAV_ROW_GAP;
    let label_width = (rect.right() - NAV_ROW_PADDING_X - trailing_width - label_left).max(0.0);
    let font = if row.is_selected { theme::medium(theme::UI_MD) } else { theme::regular(theme::UI_MD) };
    let label = crate::projects::truncated(ui, row.label, font, text_color, label_width);
    painter.galley(pos2(label_left, rect.center().y - label.size().y / 2.0), label, text_color);
    response
}

/// Where a navigation row in `row_rect` paints its 16 px icon.
pub fn nav_row_icon_rect(row_rect: Rect) -> Rect {
    Rect::from_min_size(
        pos2(row_rect.left() + NAV_ROW_PADDING_X, row_rect.center().y - theme::ICON_SIZE / 2.0),
        Vec2::splat(theme::ICON_SIZE),
    )
}

/// Paints a row's count or "Soon" badge at its right end. Returns the width it took, gap included.
fn paint_nav_trailing(painter: &egui::Painter, rect: Rect, trailing: NavTrailing, is_selected: bool) -> f32 {
    let right = rect.right() - NAV_ROW_PADDING_X;
    match trailing {
        NavTrailing::None => 0.0,
        NavTrailing::Count(count) => {
            let color = if is_selected { theme::accent_text() } else { theme::text_secondary() };
            let font = theme::regular(theme::UI_SM);
            let pos = pos2(right, rect.center().y);
            let drawn = painter.text(pos, Align2::RIGHT_CENTER, count.to_string(), font, color);
            drawn.width() + NAV_ROW_GAP
        }
        NavTrailing::Soon => {
            let width = badge_width(painter, SOON);
            paint_badge(painter, pos2(right - width, rect.center().y), BadgeKind::Soon, SOON);
            width + NAV_ROW_GAP
        }
    }
}

/// The label of the "Soon" badge.
pub const SOON: &str = "Soon";

/// An egui `DragValue` dressed as the kit's number field (`Input`): `bg/input` with `radius/sm`, no hairline (except
/// where a field needs one to show, see `fields::field_outline`), a `border/default` edge on hover, `width` wide and
/// 24 tall. Drag and typing work as egui's.
pub fn drag_value(ui: &mut Ui, drag: egui::DragValue<'_>, width: f32) -> Response {
    ui.scope(|ui| {
        let palette = theme::palette();
        let outline = fields::field_outline(ui).unwrap_or(Stroke::NONE);
        // Inside a dark menu the field is the overlay's own grey, so its light text reads.
        let is_dark_menu = overlay::is_dark_menu(ui);
        let fill = if is_dark_menu { theme::overlay_field() } else { palette.bg_input };
        let hovered_edge = if is_dark_menu { outline } else { fields::field_edge(ui, true).unwrap_or(outline) };
        let radius = CornerRadius::same(fields::FIELD_RADIUS);
        let widgets = &mut ui.visuals_mut().widgets;
        widgets.inactive.weak_bg_fill = fill;
        widgets.inactive.bg_stroke = outline;
        widgets.inactive.corner_radius = radius;
        widgets.hovered.weak_bg_fill = fill;
        widgets.hovered.bg_stroke = hovered_edge;
        widgets.hovered.corner_radius = radius;
        widgets.active.weak_bg_fill = fill;
        widgets.active.bg_stroke = Stroke::new(1.0, palette.accent);
        widgets.active.corner_radius = radius;
        ui.add_sized([width, theme::FIELD_HEIGHT], drag)
    })
    .inner
}

/// Full-width hairline between panel sections.
pub fn separator(ui: &mut Ui) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 1.0), Sense::hover());
    ui.painter().hline(rect.x_range(), rect.center().y, Stroke::new(1.0, theme::border()));
}

/// Vertical hairline between groups in a bar, `height` tall.
pub fn vertical_separator(ui: &mut Ui, height: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(9.0, height), Sense::hover());
    ui.painter().vline(rect.center().x, rect.y_range(), Stroke::new(1.0, theme::border()));
}

/// What a menu row looks like (`MenuItem/<kind>`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuRowKind {
    Default,
    /// Shows a check mark in the icon slot.
    Checked,
    /// A checkable row that is off: no mark, but a dark menu keeps the check column for it.
    Unchecked,
    /// Shows a caret on the right; the caller opens the submenu.
    Submenu,
    /// Red label: destructive actions.
    Danger,
}

/// One menu row: optional icon, label, and a shortcut hint on the right (`MenuItem`). 28 tall, full width.
/// Inside a dark menu (`overlay::menu_style`) the row is the pen's dark `MenuItem` instead, without the icon.
///
/// `label` is interface text and is translated; a row that shows something people wrote (a board's name in a list)
/// uses [`menu_row_verbatim`].
pub fn menu_row(ui: &mut Ui, kind: MenuRowKind, icon: Option<Icon>, label: &str, shortcut: &str) -> Response {
    menu_row_verbatim(ui, kind, icon, tr(label), shortcut)
}

/// [`menu_row`] with `label` shown exactly as given: for names and text people wrote.
pub fn menu_row_verbatim(
    ui: &mut Ui,
    kind: MenuRowKind,
    icon: Option<Icon>,
    label: &str,
    shortcut: &str,
) -> Response {
    if overlay::is_dark_menu(ui) {
        return overlay::menu_row(ui, &overlay::Row { kind, label, shortcut, icon: None, badge: None });
    }
    let width = ui.available_width().max(160.0);
    let (rect, response) = ui.allocate_exact_size(vec2(width, MENU_ROW_HEIGHT), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let palette = theme::palette();
    let painter = ui.painter();
    if response.hovered() && ui.is_enabled() {
        painter.rect_filled(rect, theme::RADIUS_SM, palette.bg_hover);
    }
    let text_color = match (ui.is_enabled(), kind) {
        (false, _) => palette.text_tertiary,
        (true, MenuRowKind::Danger) => palette.danger,
        (true, MenuRowKind::Default | MenuRowKind::Checked | MenuRowKind::Unchecked | MenuRowKind::Submenu) => {
            palette.text_primary
        }
    };
    let icon_color = match (ui.is_enabled(), kind) {
        (false, _) => palette.icon_disabled,
        (true, MenuRowKind::Danger) => palette.danger,
        (true, MenuRowKind::Default | MenuRowKind::Checked | MenuRowKind::Unchecked | MenuRowKind::Submenu) => {
            palette.icon_default
        }
    };
    // On the hover overlay of a dark menu the secondary grey drops under 4.5:1, so a hovered row's shortcut is primary.
    let shortcut_color = match (ui.is_enabled(), response.hovered()) {
        (false, _) => palette.text_tertiary,
        (true, true) => palette.text_primary,
        (true, false) => palette.text_secondary,
    };
    let icon_rect = Rect::from_center_size(pos2(rect.left() + 16.0, rect.center().y), Vec2::splat(theme::ICON_SIZE));
    match (kind, icon) {
        (MenuRowKind::Checked, _) => icons::paint(painter, icon_rect, Icon::Check, icon_color),
        (_, Some(icon)) => icons::paint(painter, icon_rect, icon, icon_color),
        (_, None) => {}
    }
    let label_pos = pos2(rect.left() + 32.0, rect.center().y);
    painter.text(label_pos, Align2::LEFT_CENTER, label, theme::regular(theme::UI_MD), text_color);
    let right = pos2(rect.right() - 8.0, rect.center().y);
    if kind == MenuRowKind::Submenu {
        let caret_rect = Rect::from_center_size(right - vec2(6.0, 0.0), Vec2::splat(12.0));
        icons::paint(painter, caret_rect, Icon::CaretRight, palette.icon_secondary);
    } else if !shortcut.is_empty() {
        painter.text(right, Align2::RIGHT_CENTER, shortcut, theme::regular(theme::UI_SM), shortcut_color);
    }
    response
}

/// Small caps-less group title inside a menu (`MenuHeader`).
pub fn menu_header(ui: &mut Ui, title: &str) {
    let title = tr(title);
    if overlay::is_dark_menu(ui) {
        overlay::menu_header(ui, title);
        return;
    }
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 24.0), Sense::hover());
    let pos = pos2(rect.left() + 8.0, rect.center().y);
    ui.painter().text(pos, Align2::LEFT_CENTER, title, theme::medium(theme::UI_XS), theme::text_secondary());
}

/// Hairline between groups of menu rows (`MenuSeparator`), with 4 px above and below.
pub fn menu_separator(ui: &mut Ui) {
    if overlay::is_dark_menu(ui) {
        overlay::menu_separator(ui);
        return;
    }
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, MENU_SEPARATOR_HEIGHT), Sense::hover());
    let x_range = egui::Rangef::new(rect.left() - 4.0, rect.right() + 4.0);
    ui.painter().hline(x_range, rect.center().y, Stroke::new(1.0, theme::border()));
}

/// Height of a menu separator: the hairline and 4 px on each side.
const MENU_SEPARATOR_HEIGHT: f32 = 9.0;

/// The frame for menus (`Menu`): elevated fill, hairline, `radius/md`, `shadow/sm`, 4 px padding. Popovers use
/// [`popover_frame`].
pub fn menu_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::bg_elevated())
        .stroke(Stroke::new(1.0, theme::border()))
        .corner_radius(theme::RADIUS_MD)
        .shadow(theme::shadow_sm())
        .inner_margin(egui::Margin::same(4))
}

/// The frame for modals: elevated fill, `radius/xl`, `shadow/lg`, 24 px padding.
pub fn modal_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::bg_elevated())
        .stroke(Stroke::new(1.0, theme::border()))
        .corner_radius(theme::RADIUS_XL)
        .shadow(theme::shadow_lg())
        .inner_margin(egui::Margin::same(24))
}

/// A docked side panel or bar: panel fill, no radius, no shadow (the pen docks panels against the window edges and
/// separates them from the canvas with one hairline, which the caller's `egui::Panel` draws).
pub fn docked_frame() -> egui::Frame {
    egui::Frame::new().fill(theme::bg_panel()).inner_margin(egui::Margin::ZERO)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_primary_button_is_the_accent_fill_until_disabled() {
        let ctx = egui::Context::default();
        let mut colors = None;
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let response = ui.allocate_response(vec2(10.0, 10.0), Sense::click());
            colors = Some((
                button_look(ButtonKind::Primary, &response, true),
                button_look(ButtonKind::Primary, &response, false),
            ));
        });
        output.textures_delta.clear(); // no renderer in tests
        let ((enabled_fill, _, enabled_text), (disabled_fill, _, _)) = colors.expect("the frame ran");
        // The fill under white text is the darker step of the accent (4.5:1, owner's option B).
        assert_eq!(enabled_fill, theme::accent_fill());
        assert_eq!(enabled_text, theme::palette().text_on_accent);
        assert_ne!(disabled_fill, theme::accent_fill());
    }

    #[test]
    fn an_avatar_stack_shows_a_plus_count_past_its_limit() {
        let ctx = egui::Context::default();
        let people: Vec<AvatarPerson> =
            (0..5).map(|_| AvatarPerson { initials: "SC".into(), color: Color32::RED }).collect();
        let mut width = 0.0;
        let mut output = ctx.run_ui(Default::default(), |ui| {
            width = avatar_stack(ui, &people, 24.0, 3).rect.width();
        });
        output.textures_delta.clear(); // no renderer in tests
        // Three avatars and the "+2" pill, each 70% of the previous one's width further right.
        assert!((width - (24.0 + 24.0 * 0.7 * 3.0)).abs() < 0.5, "width was {width}");
    }

    #[test]
    fn initials_are_the_first_letters_of_two_words() {
        assert_eq!(initials("Sebastian Castro Vega"), "SC");
        assert_eq!(initials("ana"), "A");
        assert_eq!(initials("  "), "?");
    }

    #[test]
    fn the_person_colour_count_is_the_palettes_solid_colours() {
        let solids = PALETTE.iter().filter(|entry| entry.group == PaletteGroup::Solid).count();
        assert_eq!(PERSON_COLOR_COUNT, solids);
        assert_eq!(person_color(PERSON_COLOR_COUNT), person_color(0), "the colours wrap around after the last");
    }

    #[test]
    fn a_person_keeps_one_colour_and_neighbours_differ() {
        assert_eq!(person_color(0), person_color(0));
        assert_ne!(person_color(0), person_color(1));
    }

    #[test]
    fn over_keeps_the_bottom_under_a_clear_top_and_the_top_when_it_is_opaque() {
        let bottom = Color32::from_rgba_premultiplied(10, 10, 10, 10);
        assert_eq!(over(Color32::TRANSPARENT, bottom), bottom);
        assert_eq!(over(Color32::RED, bottom), Color32::RED);
    }

    #[test]
    fn a_dark_secondary_button_shows_on_a_modal() {
        let ctx = egui::Context::default();
        theme::set_mode(&ctx, theme::ThemeMode::Dark);
        let mut fill = None;
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let response = ui.allocate_response(vec2(10.0, 10.0), Sense::click());
            fill = Some(button_look(ButtonKind::Secondary, &response, true).0);
        });
        output.textures_delta.clear(); // no renderer in tests
        theme::set_mode(&ctx, theme::ThemeMode::Light);
        let fill = fill.expect("the frame ran");
        let modal = theme::DARK.bg_elevated;
        assert_ne!(over(fill, modal), modal, "the button's fill must differ from the modal behind it");
    }
}

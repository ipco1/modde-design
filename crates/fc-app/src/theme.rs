//! Design tokens for light and dark, the egui style built from them, fonts, and small conversions between core and
//! egui types.
//!
//! Token names and values come from the variables of `modde ui.pen` (frame `01 · Fundamentos`, light `XG72E`,
//! dark `J0MIuW`). A pen variable `bg/canvas` is the function `bg_canvas()` here. Chrome is grey; colour only means
//! something (content, people, state) plus the one accent.
//!
//! Tokens are functions, not constants, because their value depends on the active [`ThemeMode`]. Reading one is an
//! atomic load and a field read, so they are cheap enough to call per widget per frame. Switch the mode with
//! [`set_mode`], which also restyles egui.
//!
//! Contrast: `text_tertiary` (#A3A3A3 light) is below 4.5:1 on white and is for disabled text only. Meta text,
//! counts and hints use `text_secondary` (#6B6B6B, 5.3:1 on white, 4.9:1 on `bg_canvas`).


use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Pos2, Stroke, TextStyle,
    Vec2, epaint::Shadow,
};
use fc_core::{Rgba, V2, v2};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

// ---------------------------------------------------------------------------------------------------------------
// Mode and palette
// ---------------------------------------------------------------------------------------------------------------

/// Light or dark chrome (the pen's `mode` theme axis). The same type is the `theme` of the live `view_set`, so the
/// app and an agent name the modes the same way.
pub use fc_core::remote::ThemeMode;

/// Every colour token of one theme. Field names follow the pen variables (`border/default` is `border_default`).
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub bg_canvas: Color32,
    pub bg_canvas_dot: Color32,
    pub bg_panel: Color32,
    pub bg_elevated: Color32,
    pub bg_hover: Color32,
    pub bg_pressed: Color32,
    pub bg_input: Color32,
    pub bg_tooltip: Color32,
    /// Board sections (zones on the mood board). Not a pen variable.
    pub bg_section: Color32,
    /// Wall (column) body on the mood board. Not a pen variable.
    pub bg_wall: Color32,
    pub overlay_scrim: Color32,
    /// Menus, floating bars, popovers and tooltips are dark in both themes (pen `overlay/*`, Figma's way).
    pub overlay_bg: Color32,
    pub overlay_line: Color32,
    pub overlay_field: Color32,
    pub overlay_text: Color32,
    pub overlay_text_secondary: Color32,
    pub overlay_text_disabled: Color32,
    pub overlay_border: Color32,
    pub overlay_shadow: Color32,
    pub border_default: Color32,
    pub border_subtle: Color32,
    pub border_strong: Color32,
    /// The edge of a control that is off or empty (a checkbox, a radio, a switch's track): 3:1 against every
    /// surface it sits on (WCAG 1.4.11), which `border_strong` is not. Not a pen variable.
    pub border_control: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_tertiary: Color32,
    /// Text on the accent fill (primary buttons, selected segment).
    pub text_on_accent: Color32,
    pub icon_default: Color32,
    pub icon_secondary: Color32,
    pub icon_disabled: Color32,
    /// Icons on the accent fill (active tool, primary button).
    pub icon_on_accent: Color32,
    /// Text and icons on `bg_tooltip` (tooltips and toasts, dark in both themes). Not a pen variable.
    pub text_on_tooltip: Color32,
    /// Shortcut keys, close icons and meta on `bg_tooltip` (≥ 4.5:1 on it). Not a pen variable.
    pub text_on_tooltip_secondary: Color32,
    /// A toast's action button on `bg_tooltip`. Not a pen variable.
    pub bg_tooltip_action: Color32,
    /// The offline banner under the top bar (pen `highlight/yellow`).
    pub bg_banner_warning: Color32,
    /// Idle fill of a secondary button (`Button/secondary`): white in light; in dark a faint lift, so the button
    /// keeps its shape on `bg/elevated` (a modal) as well as on `bg/panel`. Not a pen variable.
    pub bg_button_secondary: Color32,
    /// Content tints and their text (pen `highlight/*`, `text-color/*`): state chips on cards (done, overdue).
    pub highlight_green: Color32,
    pub highlight_pink: Color32,
    pub text_color_green: Color32,
    pub text_color_red: Color32,
    /// Orange text and marks (pen `text-color/orange`): the offline banner's warning icon, Storage's Fonts.
    pub text_color_orange: Color32,
    /// Purple text and marks (pen `text-color/purple`): Storage's Cache and thumbnails.
    pub text_color_purple: Color32,
    /// The purple card fill (pen `card/purple`), dark enough for white text: the agent's cursor.
    pub card_purple: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_pressed: Color32,
    pub accent_subtle: Color32,
    pub accent_text: Color32,
    pub danger: Color32,
    pub warning: Color32,
    pub success: Color32,
    pub selection_box: Color32,
    /// Selection outlines, handles and frame labels of main components and instances (Figma's purple).
    pub selection_component: Color32,
    /// Names of components and instances in the layers panel and the properties panel (≥ 4.5:1 on the panels).
    pub text_component: Color32,
    pub shadow_sm: Color32,
    pub shadow_md: Color32,
    pub shadow_lg: Color32,
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// `#RRGGBBAA` as the pen writes it, unmultiplied.
const fn rgba(hex: u32) -> Color32 {
    Color32::from_rgba_unmultiplied_const((hex >> 24) as u8, (hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

pub const LIGHT: Palette = Palette {
    bg_canvas: rgb(0xF5F5F5),
    bg_canvas_dot: rgba(0x00000014),
    bg_panel: rgb(0xFFFFFF),
    bg_elevated: rgb(0xFFFFFF),
    bg_hover: rgba(0x0000000D),
    bg_pressed: rgba(0x0000001A),
    bg_input: rgb(0xF5F5F5),
    bg_tooltip: rgb(0x1E1E1E),
    // ponytail: section and wall greys are not pen variables; one step off the canvas until the cards pass picks
    // them from `04 · Componentes Draft`.
    bg_section: rgb(0xEBEBEB),
    bg_wall: rgb(0xF5F5F5),
    overlay_scrim: rgba(0x00000066),
    overlay_bg: rgb(0x1E1E1E),
    overlay_line: rgb(0x383838),
    overlay_field: rgb(0x383838),
    overlay_text: rgb(0xFFFFFF),
    overlay_text_secondary: rgb(0xB3B3B3),
    overlay_text_disabled: rgb(0x7A7A7A),
    overlay_border: rgba(0x00000000),
    overlay_shadow: rgba(0x00000033),
    border_default: rgb(0xE6E6E6),
    border_subtle: rgb(0xF0F0F0),
    border_strong: rgb(0xB3B3B3),
    // ponytail: 3.25:1 on the panel, the canvas and the input grey; the pen draws these edges with `border/strong`
    // (2.1:1). Not a pen variable: ask the owner to add `border/control`.
    border_control: rgb(0x888888),
    text_primary: rgb(0x1E1E1E),
    text_secondary: rgb(0x6B6B6B),
    text_tertiary: rgb(0xA3A3A3),
    text_on_accent: rgb(0xFFFFFF),
    icon_default: rgb(0x2C2C2C),
    icon_secondary: rgb(0x757575),
    icon_disabled: rgb(0xC7C7C7),
    icon_on_accent: rgb(0xFFFFFF),
    // ponytail: tooltip text greys read off `03 · Componentes base` (Tooltip, Toast); not pen variables yet.
    text_on_tooltip: rgb(0xFFFFFF),
    text_on_tooltip_secondary: rgb(0xA3A3A3),
    bg_tooltip_action: rgba(0xFFFFFF1F),
    bg_banner_warning: rgb(0xFFE98A),
    bg_button_secondary: rgb(0xFFFFFF),
    highlight_green: rgb(0xC8F0C8),
    highlight_pink: rgb(0xFFD3E6),
    text_color_green: rgb(0x187A35),
    text_color_red: rgb(0xC62828),
    text_color_orange: rgb(0xB35600),
    text_color_purple: rgb(0x7440D0),
    card_purple: rgb(0x7C4DDB),
    accent: rgb(0x0070D6),
    accent_hover: rgb(0x005FB8),
    accent_pressed: rgb(0x00519E),
    accent_subtle: rgba(0x0070D61A),
    accent_text: rgb(0x0068C7),
    danger: rgb(0xF24822),
    warning: rgb(0xF2A60C),
    success: rgb(0x14AE5C),
    selection_box: rgb(0x0D99FF),
    // ponytail: Figma's component purple, read off the kit's `Canvas/Selection` component state; not a pen variable.
    selection_component: rgb(0x9747FF),
    // ponytail: a darker violet so component names pass 4.5:1 as text; not a pen variable.
    text_component: rgb(0x7C3AED),
    // ponytail: shadow colours guessed (the pen names sm/md/lg offsets and blurs; alpha read off the exports).
    shadow_sm: rgba(0x00000014),
    shadow_md: rgba(0x0000001F),
    shadow_lg: rgba(0x00000029),
};

pub const DARK: Palette = Palette {
    bg_canvas: rgb(0x1E1E1E),
    bg_canvas_dot: rgba(0xFFFFFF14),
    bg_panel: rgb(0x2C2C2C),
    bg_elevated: rgb(0x383838),
    bg_hover: rgba(0xFFFFFF14),
    bg_pressed: rgba(0xFFFFFF24),
    bg_input: rgb(0x383838),
    bg_tooltip: rgb(0x4A4A4A),
    bg_section: rgb(0x262626),
    bg_wall: rgb(0x252525),
    overlay_scrim: rgba(0x00000099),
    overlay_bg: rgb(0x1E1E1E),
    overlay_line: rgb(0x383838),
    overlay_field: rgb(0x383838),
    overlay_text: rgb(0xFFFFFF),
    overlay_text_secondary: rgb(0xB3B3B3),
    overlay_text_disabled: rgb(0x7A7A7A),
    overlay_border: rgba(0xFFFFFF1A),
    overlay_shadow: rgba(0x00000099),
    border_default: rgb(0x444444),
    border_subtle: rgb(0x3A3A3A),
    border_strong: rgb(0x6B6B6B),
    // ponytail: 3.4:1 on the panel, the canvas and the input grey, as in the light theme.
    border_control: rgb(0x8A8A8A),
    text_primary: rgb(0xF5F5F5),
    text_secondary: rgb(0xB3B3B3),
    text_tertiary: rgb(0x7A7A7A),
    text_on_accent: rgb(0xFFFFFF),
    icon_default: rgb(0xE6E6E6),
    icon_secondary: rgb(0xA6A6A6),
    icon_disabled: rgb(0x5C5C5C),
    icon_on_accent: rgb(0xFFFFFF),
    text_on_tooltip: rgb(0xFFFFFF),
    text_on_tooltip_secondary: rgb(0xC7C7C7),
    bg_tooltip_action: rgba(0xFFFFFF1F),
    bg_banner_warning: rgb(0x6B5A12),
    // ponytail: the pen has no dark secondary fill; a 4 % white lift reads on both dark surfaces.
    bg_button_secondary: rgba(0xFFFFFF0A),
    highlight_green: rgb(0x1F5230),
    highlight_pink: rgb(0x6B2445),
    text_color_green: rgb(0x5CD68A),
    text_color_red: rgb(0xFF7A7A),
    text_color_orange: rgb(0xFFA552),
    text_color_purple: rgb(0xB794FF),
    card_purple: rgb(0x6A42BA),
    accent: rgb(0x0070D6),
    accent_hover: rgb(0x0075D9),
    accent_pressed: rgb(0x0062B8),
    accent_subtle: rgba(0x3D9BFF33),
    accent_text: rgb(0x4DB5FF),
    danger: rgb(0xFF6A4D),
    warning: rgb(0xFFC233),
    success: rgb(0x3CCB7F),
    selection_box: rgb(0x0D99FF),
    selection_component: rgb(0x9747FF),
    text_component: rgb(0xB794FF),
    shadow_sm: rgba(0x00000052),
    shadow_md: rgba(0x00000066),
    shadow_lg: rgba(0x0000007A),
};

/// Whether the dark palette is active. One flag for the app's one window; the tests keep one per thread, so a test
/// that switches the mode never changes the palette another test is reading.
#[cfg(not(test))]
static IS_DARK: AtomicBool = AtomicBool::new(false);
#[cfg(test)]
thread_local! {
    static IS_DARK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn is_dark() -> bool {
    #[cfg(not(test))]
    return IS_DARK.load(Ordering::Relaxed);
    #[cfg(test)]
    return IS_DARK.with(std::cell::Cell::get);
}

fn store_is_dark(is_dark: bool) {
    #[cfg(not(test))]
    IS_DARK.store(is_dark, Ordering::Relaxed);
    #[cfg(test)]
    IS_DARK.with(|flag| flag.set(is_dark));
}

/// The active mode.
pub fn mode() -> ThemeMode {
    if is_dark() { ThemeMode::Dark } else { ThemeMode::Light }
}

/// The palette of the active mode.
pub fn palette() -> &'static Palette {
    match mode() {
        ThemeMode::Light => &LIGHT,
        ThemeMode::Dark => &DARK,
    }
}

/// Switches every token and egui's style to `mode`. Cheap; the next frame paints in the new colours.
pub fn set_mode(ctx: &egui::Context, mode: ThemeMode) {
    store_is_dark(mode == ThemeMode::Dark);
    install_style(ctx);
}

macro_rules! tokens {
    ($($(#[$doc:meta])* $name:ident),* $(,)?) => {
        $(
            $(#[$doc])*
            pub fn $name() -> Color32 {
                palette().$name
            }
        )*
    };
}

tokens!(
    /// The board background (`bg/canvas`).
    bg_canvas,
    /// Dot grid on the board.
    bg_canvas_dot,
    /// Panels, bars, cards' chrome (`bg/panel`).
    bg_panel,
    /// Menus, popovers, modals (`bg/elevated`).
    bg_elevated,
    /// Hover overlay, translucent, painted over a surface.
    bg_hover,
    /// Pressed or selected overlay, translucent.
    bg_pressed,
    /// Text fields and inputs.
    bg_input,
    /// Tooltip body.
    bg_tooltip,
    bg_section,
    bg_wall,
    /// Behind modals.
    overlay_scrim,
    /// The dark surface of menus (`overlay/bg`), the same in both themes.
    overlay_bg,
    /// Dividers in dark menus (`overlay/line`).
    overlay_line,
    /// A number or text field inside a dark menu (`overlay/field`).
    overlay_field,
    /// Text and icons on the dark surface (`overlay/text`).
    overlay_text,
    /// Shortcuts and headers in dark menus (`overlay/text-secondary`, 8.9:1 on `overlay/bg`).
    overlay_text_secondary,
    /// Disabled rows in dark menus (`overlay/text-disabled`; disabled text may fail 4.5:1).
    overlay_text_disabled,
    /// The dark surface's edge: none in the light theme, a faint white line in the dark one.
    overlay_border,
    overlay_shadow,
    border_subtle,
    /// Strong borders: inputs, focus-less outlines, minimap box.
    border_strong,
    /// The edge of a checkbox, a radio or a switch's track while off (3:1 on every surface).
    border_control,
    /// Titles and body text.
    text_primary,
    /// Labels, meta, hints, counts.
    text_secondary,
    /// Disabled text only (fails 4.5:1).
    text_tertiary,
    text_on_accent,
    icon_default,
    icon_secondary,
    icon_disabled,
    icon_on_accent,
    highlight_green,
    highlight_pink,
    text_color_green,
    text_color_red,
    text_color_orange,
    text_color_purple,
    card_purple,
    /// The one accent: selection, primary action, focus.
    accent,
    /// Selected rows, text selection, accent tints.
    accent_subtle,
    /// Accent-coloured text and links (meets 4.5:1).
    accent_text,
    /// Errors, delete, overdue.
    danger,
    warning,
    success,
    /// Marquee and selection outlines on the canvas.
    selection_box,
    /// Selection outlines of components and instances.
    selection_component,
    /// Component and instance names.
    text_component,
);

/// Default hairline (`border/default`).
pub fn border() -> Color32 {
    palette().border_default
}

// ---------------------------------------------------------------------------------------------------------------
// Sizes (pen `size/*`, `radius/*`, `space/*`)
// ---------------------------------------------------------------------------------------------------------------

pub const ICON_SIZE: f32 = 16.0;
pub const ICON_SIZE_LG: f32 = 20.0;
pub const ICON_BUTTON_SIZE: f32 = 24.0;
pub const TOOL_BUTTON_SIZE: f32 = 32.0;
pub const FIELD_HEIGHT: f32 = 24.0;
/// Fields in modals (`Input/lg`, H-05).
pub const FIELD_HEIGHT_LG: f32 = 32.0;
pub const LAYER_ROW_HEIGHT: f32 = 28.0;
pub const TOPBAR_HEIGHT: f32 = 44.0;
pub const PANEL_LEFT_WIDTH: f32 = 240.0;
pub const PANEL_RIGHT_WIDTH: f32 = 240.0;

pub const RADIUS_XS: u8 = 2;
pub const RADIUS_SM: u8 = 4;
pub const RADIUS_MD: u8 = 6;
pub const RADIUS_LG: u8 = 8;
pub const RADIUS_XL: u8 = 12;

/// Focus ring width and its offset outside the focused control.
pub const FOCUS_RING_WIDTH: f32 = 2.0;
pub const FOCUS_RING_OFFSET: f32 = 1.0;

/// UI type scale (pen `font/ui-*`).
pub const UI_XS: f32 = 11.0;
pub const UI_SM: f32 = 12.0;
pub const UI_MD: f32 = 13.0;
pub const UI_LG: f32 = 14.0;
/// Canvas heading size (pen `font/canvas-h2`), world units.
pub const CANVAS_H2: f32 = 18.0;

// ---------------------------------------------------------------------------------------------------------------
// Fonts
// ---------------------------------------------------------------------------------------------------------------

pub const INTER_REGULAR: &[u8] = include_bytes!("../assets/fonts/Inter-Regular.ttf");
const INTER_MEDIUM: &[u8] = include_bytes!("../assets/fonts/Inter-Medium.ttf");
const INTER_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/Inter-SemiBold.ttf");
const GEIST_MONO: &[u8] = include_bytes!("../assets/fonts/GeistMono-Regular.ttf");
const GEIST_MONO_MEDIUM: &[u8] = include_bytes!("../assets/fonts/GeistMono-Medium.ttf");
const GEIST_MONO_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/GeistMono-SemiBold.ttf");
const GEIST_REGULAR: &[u8] = include_bytes!("../assets/fonts/Geist-Regular.ttf");
const GEIST_MEDIUM: &[u8] = include_bytes!("../assets/fonts/Geist-Medium.ttf");
const GEIST_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/Geist-SemiBold.ttf");

/// Named font family for Inter Medium (500).
pub const FAMILY_MEDIUM: &str = "Inter-Medium";
/// Named font family for Inter SemiBold (600).
pub const FAMILY_SEMIBOLD: &str = "Inter-SemiBold";

/// Named egui families of the bundled Geist and Geist Mono faces (Design text labels), by weight: 400, 500, 600.
pub const GEIST_FAMILIES: [&str; 3] = ["Geist-Regular", "Geist-Medium", "Geist-SemiBold"];
pub const GEIST_MONO_FAMILIES: [&str; 3] = ["GeistMono-Regular", "GeistMono-Medium", "GeistMono-SemiBold"];

/// Inter Regular (400) at `size`.
pub fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}

/// Inter Medium (500) at `size`.
pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FAMILY_MEDIUM.into()))
}

/// Inter SemiBold (600) at `size`.
pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FAMILY_SEMIBOLD.into()))
}

/// Geist Mono at `size` (numbers, code).
pub fn mono(size: f32) -> FontId {
    FontId::monospace(size)
}

/// Inter as Proportional, Geist Mono as Monospace, egui's default fonts kept after them as fallback for symbols.
/// Every Inter, Geist and Geist Mono weight is also a named family, with Inter after it for missing characters.
fn fonts() -> FontDefinitions {
    let mut defs = FontDefinitions::default();
    for (name, bytes) in [
        ("Inter-Regular", INTER_REGULAR),
        (FAMILY_MEDIUM, INTER_MEDIUM),
        (FAMILY_SEMIBOLD, INTER_SEMIBOLD),
        ("GeistMono-Regular", GEIST_MONO),
        ("GeistMono-Medium", GEIST_MONO_MEDIUM),
        ("GeistMono-SemiBold", GEIST_MONO_SEMIBOLD),
        ("Geist-Regular", GEIST_REGULAR),
        ("Geist-Medium", GEIST_MEDIUM),
        ("Geist-SemiBold", GEIST_SEMIBOLD),
    ] {
        defs.font_data.insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    }

    let proportional = defs.families.entry(FontFamily::Proportional).or_default();
    proportional.insert(0, "Inter-Regular".to_owned());
    let fallback = proportional.clone();

    defs.families.entry(FontFamily::Monospace).or_default().insert(0, "GeistMono-Regular".to_owned());

    let named = [FAMILY_MEDIUM, FAMILY_SEMIBOLD].into_iter().chain(GEIST_FAMILIES).chain(GEIST_MONO_FAMILIES);
    for name in named {
        let mut list = vec![name.to_owned()];
        list.extend(fallback.iter().cloned());
        defs.families.insert(FontFamily::Name(name.into()), list);
    }
    defs
}

// ---------------------------------------------------------------------------------------------------------------
// Style
// ---------------------------------------------------------------------------------------------------------------

/// One state of egui's default widgets. `fill` paints checkbox boxes, radio circles and slider rails; `weak` paints
/// buttons, combo boxes and drag values; `border` outlines both.
fn widget(fill: Color32, weak: Color32, border: Stroke, fg: Color32) -> egui::style::WidgetVisuals {
    egui::style::WidgetVisuals {
        bg_fill: fill,
        weak_bg_fill: weak,
        bg_stroke: border,
        corner_radius: CornerRadius::same(RADIUS_MD),
        fg_stroke: Stroke::new(1.0, fg),
        expansion: 0.0,
    }
}

/// egui's default widgets dressed as the kit (`03 · Componentes base`), so a plain `ui.button`, `TextEdit`,
/// `ComboBox`, `checkbox`, `Slider` or menu already looks like the pen:
///
/// - `ui.button` is `Button/secondary`: `bg_button_secondary` with a `border/default` hairline, `bg/hover` on hover
///   and `bg/pressed` while pressed. `DragValue`s are buttons too; `widgets::drag_value` gives them the input fill.
///   Inside menus egui drops the hairline, which makes it a `MenuItem`.
/// - Text fields are `Input`: `bg/input`, no border, a 1 px accent outline while focused.
/// - Selected `selectable_label`s are `accent/subtle` with `accent/text`, as a selected `TreeRow`.
/// - Windows are `Modal` (`radius/xl`, `shadow/lg`); menus and popups `radius/md` with `shadow/sm`.
///
/// Checked checkboxes and radios can't take the accent fill through visuals (egui paints them with the state's
/// colours, checked or not); `widgets::checkbox` and `widgets::radio` draw the kit's version.
fn visuals(palette: &Palette, mode: ThemeMode) -> egui::Visuals {
    let mut visuals = match mode {
        ThemeMode::Light => egui::Visuals::light(),
        ThemeMode::Dark => egui::Visuals::dark(),
    };
    let hairline = Stroke::new(1.0, palette.border_default);
    let text = palette.text_primary;

    // Labels and separators.
    visuals.widgets.noninteractive = widget(palette.bg_panel, palette.bg_panel, hairline, text);
    visuals.widgets.inactive = widget(palette.bg_input, palette.bg_button_secondary, hairline, text);
    visuals.widgets.hovered = widget(palette.bg_pressed, palette.bg_hover, hairline, text);
    visuals.widgets.active = widget(palette.bg_pressed, palette.bg_pressed, hairline, text);
    // An open combo box (`Select/open`): the input fill with an accent outline.
    visuals.widgets.open = widget(palette.bg_input, palette.bg_input, Stroke::new(1.0, palette.accent), text);

    visuals.selection.bg_fill = palette.accent_subtle;
    // `accent/text`, not `accent`: selected labels sit on `accent/subtle`, where only the text tone keeps 4.5:1.
    visuals.selection.stroke = Stroke::new(1.0, palette.accent_text);
    visuals.hyperlink_color = palette.accent_text;
    visuals.weak_text_color = Some(palette.text_secondary);

    visuals.faint_bg_color = palette.bg_input;
    visuals.extreme_bg_color = palette.bg_input;
    visuals.text_edit_bg_color = Some(palette.bg_input);
    visuals.code_bg_color = palette.bg_input;
    visuals.warn_fg_color = palette.warning;
    visuals.error_fg_color = palette.danger;

    visuals.window_fill = palette.bg_elevated;
    visuals.panel_fill = palette.bg_panel;
    // In dark mode the pen adds a 1 px `border/default` edge to every shadow; light mode keeps it too, it is the
    // hairline the kit draws around menus and modals.
    visuals.window_stroke = hairline;
    visuals.window_corner_radius = CornerRadius::same(RADIUS_XL);
    visuals.menu_corner_radius = CornerRadius::same(RADIUS_MD);
    visuals.window_shadow = shadow_lg();
    visuals.popup_shadow = shadow_sm();
    visuals.window_highlight_topmost = false;

    visuals.text_cursor.stroke = Stroke::new(2.0, palette.accent);
    visuals.slider_trailing_fill = true;
    visuals.collapsing_header_frame = false;
    visuals.striped = false;
    visuals
}

/// egui's animation time when motion is allowed (its own default).
const ANIMATION_SECS: f32 = 1.0 / 12.0;
/// How long the pointer rests on a control before its tooltip shows. One delay for every tooltip, kit or egui's.
// ponytail: 0.15 s is the toolbar's old delay, now for the whole app (egui's own is 0.5 s); raise it if tooltips
// pop up in the way while the pointer crosses the panels.
const TOOLTIP_DELAY_SECS: f32 = 0.15;

fn style(palette: &Palette, mode: ThemeMode, prefers_reduced_motion: bool) -> egui::Style {
    let mut style = egui::Style { visuals: visuals(palette, mode), ..Default::default() };
    style.text_styles = [
        (TextStyle::Small, regular(UI_XS)),
        (TextStyle::Body, regular(UI_MD)),
        (TextStyle::Button, regular(UI_MD)),
        (TextStyle::Heading, semibold(UI_LG)),
        (TextStyle::Monospace, mono(UI_SM)),
    ]
    .into();
    // Zero animation time is the app's reduced-motion switch: egui stops animating, and our own animations check
    // it through `prefers_reduced_motion`.
    style.animation_time = if prefers_reduced_motion { 0.0 } else { ANIMATION_SECS };
    style.interaction.tooltip_delay = TOOLTIP_DELAY_SECS;

    let spacing = &mut style.spacing;
    spacing.item_spacing = egui::vec2(8.0, 4.0);
    spacing.button_padding = egui::vec2(8.0, 4.0);
    spacing.interact_size.y = FIELD_HEIGHT; // targets ≥ 24×24 (isaac-dsgn §6.5)
    // Checkbox and radio: a 16 px box (`Checkbox`), 8 px before the label.
    spacing.icon_width = ICON_SIZE;
    spacing.icon_width_inner = 8.0;
    spacing.icon_spacing = 8.0;
    spacing.window_margin = Margin::same(16);
    spacing.menu_margin = Margin::same(4);
    spacing.indent = 16.0;
    style
}

static PREFERS_REDUCED_MOTION: AtomicBool = AtomicBool::new(false);

fn install_style(ctx: &egui::Context) {
    let mode = mode();
    let prefers_reduced_motion = PREFERS_REDUCED_MOTION.load(Ordering::Relaxed);
    let style = Arc::new(style(palette(), mode, prefers_reduced_motion));
    // Same style for both egui themes so the OS theme can't swap in egui's own visuals; our mode decides.
    ctx.set_style_of(egui::Theme::Light, style.clone());
    ctx.set_style_of(egui::Theme::Dark, style);
    ctx.set_theme(match mode {
        ThemeMode::Light => egui::Theme::Light,
        ThemeMode::Dark => egui::Theme::Dark,
    });
}

/// Installs fonts and the style of the active mode. Call once at startup. Ctrl+= and Ctrl+- zoom the canvas
/// (`canvas::BINDINGS`), as in Figma, so egui's own zoom of the whole interface on those keys is off.
pub fn apply(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    install_style(ctx);
    ctx.options_mut(|options| options.zoom_with_keyboard = false);
}

/// Turns decorative motion off (or back on) for the whole app: egui's own animations, skeleton pulses, toast
/// fades. Set at startup from the user's preference (`prefs.rs`).
pub fn set_reduced_motion(ctx: &egui::Context, prefers_reduced_motion: bool) {
    PREFERS_REDUCED_MOTION.store(prefers_reduced_motion, Ordering::Relaxed);
    install_style(ctx);
}

/// Whether the user asked for reduced motion. Anything that animates for looks (a pulse, a fade, a slide) checks
/// this and shows its end state instead.
pub fn prefers_reduced_motion(ctx: &egui::Context) -> bool {
    ctx.global_style().animation_time <= 0.0
}

/// Widest window that uses the compact layout (E-05, drawn at 1024 × 720): the mode switcher shows icons only, the
/// breadcrumb keeps the last board, and the side panels open as sheets over the canvas.
pub const COMPACT_MAX_WIDTH: f32 = 1024.0;

/// Whether the window is narrow enough for the compact layout (E-05).
pub fn is_compact(ctx: &egui::Context) -> bool {
    ctx.content_rect().width() <= COMPACT_MAX_WIDTH
}

/// `shadow/sm`: cards at rest. 0 2 6.
pub fn shadow_sm() -> Shadow {
    Shadow { offset: [0, 2], blur: 6, spread: 0, color: palette().shadow_sm }
}

/// `shadow/md`: floating bars, popovers. 0 4 16.
pub fn shadow_md() -> Shadow {
    Shadow { offset: [0, 4], blur: 16, spread: 0, color: palette().shadow_md }
}

/// `shadow/lg`: modals. 0 12 32.
pub fn shadow_lg() -> Shadow {
    Shadow { offset: [0, 12], blur: 32, spread: 0, color: palette().shadow_lg }
}

/// Floating island (panels and bars): panel fill, `radius/xl`, hairline, `shadow/md`, 8 px outer margin.
pub fn island_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(bg_panel())
        .corner_radius(RADIUS_XL)
        .stroke(Stroke::new(1.0, border()))
        .shadow(shadow_md())
        .inner_margin(Margin::same(8))
        .outer_margin(Margin::same(8))
}

// ---------------------------------------------------------------------------------------------------------------
// Content colours
// ---------------------------------------------------------------------------------------------------------------

/// What a stored content colour (a note's, a wall's, a swatch's; stored as its light value) paints as in the active
/// mode: a palette colour's dark variant in dark mode (white notes become `bg/panel`), anything else as stored.
/// Alpha is kept, so a transparent note stays transparent. Cards and the colour picker both paint through it.
pub fn content_surface(fill: Rgba) -> Rgba {
    if mode() == ThemeMode::Light || fill.0[3] == 0 {
        return fill;
    }
    let [red, green, blue, alpha] = fill.0;
    let opaque = Rgba::rgb(red, green, blue);
    match fc_core::color::palette::PALETTE.iter().find(|entry| entry.light == opaque) {
        Some(entry) => Rgba([entry.dark.0[0], entry.dark.0[1], entry.dark.0[2], alpha]),
        None => fill,
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Conversions
// ---------------------------------------------------------------------------------------------------------------

pub fn to_v2(p: Pos2) -> V2 {
    v2(p.x, p.y)
}

pub fn vec(p: V2) -> Vec2 {
    egui::vec2(p.x, p.y)
}

pub fn color(c: Rgba, opacity: f32) -> Color32 {
    let [r, g, b, a] = c.0;
    Color32::from_rgba_unmultiplied(r, g, b, a).gamma_multiply(opacity)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fonts_register_named_families() {
        let defs = fonts();
        assert_eq!(defs.families[&FontFamily::Proportional][0], "Inter-Regular");
        assert_eq!(defs.families[&FontFamily::Monospace][0], "GeistMono-Regular");
        assert!(defs.families.contains_key(&FontFamily::Name(FAMILY_MEDIUM.into())));
        assert!(defs.families.contains_key(&FontFamily::Name(FAMILY_SEMIBOLD.into())));
    }

    #[test]
    fn pen_hex_with_alpha_is_read_as_rrggbbaa() {
        let hover = rgba(0x0000000D);
        assert_eq!(hover.a(), 0x0D);
        assert_eq!(rgb(0x0070D6), Color32::from_rgb(0x00, 0x70, 0xD6));
    }

    #[test]
    fn reduced_motion_zeroes_the_animation_time() {
        let ctx = egui::Context::default();
        set_reduced_motion(&ctx, true);
        assert!(prefers_reduced_motion(&ctx));
        set_reduced_motion(&ctx, false);
        assert!(!prefers_reduced_motion(&ctx));
    }

    #[test]
    fn text_tokens_keep_4_5_to_1_on_their_surfaces() {
        for palette in [&LIGHT, &DARK] {
            for surface in [palette.bg_panel, palette.bg_elevated, palette.bg_canvas, palette.bg_input] {
                assert!(contrast(palette.text_primary, surface) >= 4.5);
                assert!(contrast(palette.text_secondary, surface) >= 4.5);
            }
            assert!(contrast(palette.text_on_tooltip_secondary, palette.bg_tooltip) >= 4.5);
            assert!(contrast(palette.text_primary, palette.bg_banner_warning) >= 4.5);
            assert!(contrast(palette.text_on_accent, palette.accent) >= 4.5);
        }
    }

    #[test]
    fn the_edge_of_a_control_keeps_3_to_1_on_every_surface_it_sits_on() {
        for palette in [&LIGHT, &DARK] {
            for surface in [palette.bg_panel, palette.bg_elevated, palette.bg_canvas, palette.bg_input] {
                let ratio = contrast(palette.border_control, surface);
                assert!(ratio >= 3.0, "{:?} on {surface:?} is {ratio:.2}:1", palette.border_control);
            }
        }
    }

    #[test]
    fn the_purple_tokens_are_the_pen_variables_and_white_reads_on_the_card_purple() {
        // Pen `text-color/purple`, `card/purple` and `text-color/orange`, light then dark.
        assert_eq!((LIGHT.text_color_purple, DARK.text_color_purple), (rgb(0x7440D0), rgb(0xB794FF)));
        assert_eq!((LIGHT.card_purple, DARK.card_purple), (rgb(0x7C4DDB), rgb(0x6A42BA)));
        assert_eq!((LIGHT.text_color_orange, DARK.text_color_orange), (rgb(0xB35600), rgb(0xFFA552)));
        for palette in [&LIGHT, &DARK] {
            // The agent's cursor label: white text on `card/purple`.
            assert!(contrast(palette.text_on_accent, palette.card_purple) >= 4.5);
        }
    }

    /// `top` (translucent, premultiplied) painted over the opaque `bottom`, as the screen shows it.
    fn composite(top: Color32, bottom: Color32) -> Color32 {
        let keep = 1.0 - f32::from(top.a()) / 255.0;
        let channel = |upper: u8, lower: u8| (f32::from(upper) + f32::from(lower) * keep).round() as u8;
        Color32::from_rgb(channel(top.r(), bottom.r()), channel(top.g(), bottom.g()), channel(top.b(), bottom.b()))
    }

    #[test]
    fn text_on_the_translucent_fills_keeps_4_5_to_1_on_every_surface_it_is_painted_over() {
        for palette in [&LIGHT, &DARK] {
            let all_surfaces = [palette.bg_panel, palette.bg_elevated, palette.bg_canvas, palette.bg_input];
            for surface in all_surfaces {
                // The "Soon" badge (`widgets::paint_badge`), in panels, menus, segments and on Home.
                let soon = composite(palette.bg_pressed, surface);
                assert!(contrast(palette.text_primary, soon) >= 4.5, "Soon on {surface:?}");
                // A hovered row or button's label.
                let hovered = composite(palette.bg_hover, surface);
                assert!(contrast(palette.text_primary, hovered) >= 4.5, "hovered label on {surface:?}");
            }
            // A selected tree or navigation row (`accent/subtle`, `accent/text`) and a hovered row's count, on panels.
            let selected = composite(palette.accent_subtle, palette.bg_panel);
            assert!(contrast(palette.accent_text, selected) >= 4.5, "selected row");
            let hovered = composite(palette.bg_hover, palette.bg_panel);
            assert!(contrast(palette.text_secondary, hovered) >= 4.5, "hovered row's count");
        }
    }

    /// WCAG contrast ratio of two opaque colours.
    fn contrast(a: Color32, b: Color32) -> f32 {
        fn luminance(color: Color32) -> f32 {
            let channel = |value: u8| {
                let value = f32::from(value) / 255.0;
                if value <= 0.03928 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * channel(color.r()) + 0.7152 * channel(color.g()) + 0.0722 * channel(color.b())
        }
        let (light, dark) = (luminance(a).max(luminance(b)), luminance(a).min(luminance(b)));
        (light + 0.05) / (dark + 0.05)
    }

    #[test]
    fn set_mode_switches_the_tokens() {
        let ctx = egui::Context::default();
        set_mode(&ctx, ThemeMode::Dark);
        assert_eq!(bg_canvas(), DARK.bg_canvas);
        set_mode(&ctx, ThemeMode::Light);
        assert_eq!(bg_canvas(), LIGHT.bg_canvas);
    }
}

//! The colour tokens of both themes: the [`Palette`] struct, and `LIGHT` and `DARK` with the values of the pen's
//! variables. Which one is active, and the token functions that read it, are in `theme.rs`.

use eframe::egui::Color32;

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
    pub overlay_hover: Color32,
    pub overlay_pressed: Color32,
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
    /// An orange fill that carries white text (primary buttons, count badges, today in the calendar): a darker step
    /// of `brand/orange` so the text keeps 4.5:1 (owner's option B, 2026-12-03). Marks and icons stay `accent`.
    pub accent_fill: Color32,
    pub accent_fill_hover: Color32,
    pub accent_fill_pressed: Color32,
    pub danger: Color32,
    pub warning: Color32,
    pub success: Color32,
    /// Each mode's brand colour (pen `mode/*`): Draft amber, Design orange, Motion wine. The mode switcher paints
    /// the active mode in it.
    pub mode_draft: Color32,
    pub mode_design: Color32,
    pub mode_motion: Color32,
    pub selection_box: Color32,
    /// Selection outlines, handles and frame labels of main components and instances (Figma's purple).
    pub selection_component: Color32,
    /// Names of components and instances in the layers panel and the properties panel (≥ 4.5:1 on the panels).
    pub text_component: Color32,
    /// Measurements, smart guides, and the padding and gap bands of auto layout (pen `measure/red`, kit
    /// `Canvas/Measure`, `Canvas/SmartGuide`, `Canvas/AutoLayoutOverlay`).
    pub measure_red: Color32,
    /// The fill of a selected component or instance row in the layers panel (pen `selection/component-subtle`).
    pub selection_component_subtle: Color32,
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
    overlay_hover: rgb(0x2C2C2C),
    overlay_pressed: rgb(0x383838),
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
    accent: rgb(0xF25B02),
    accent_hover: rgb(0xD94F00),
    accent_pressed: rgb(0xBF4500),
    accent_subtle: rgba(0xF25B021A),
    accent_text: rgb(0xBF4500),
    // ponytail: the three fill steps are not pen variables; they darken `#F25B02` until white text passes 4.5:1.
    accent_fill: rgb(0xC94A00),
    accent_fill_hover: rgb(0xB84300),
    accent_fill_pressed: rgb(0xA63C00),
    danger: rgb(0xDC2626),
    warning: rgb(0xD4B106),
    success: rgb(0x14AE5C),
    mode_draft: rgb(0xFFA300),
    mode_design: rgb(0xF25B02),
    mode_motion: rgb(0xB71A43),
    selection_box: rgb(0x0D99FF),
    // ponytail: Figma's component purple, read off the kit's `Canvas/Selection` component state; not a pen variable.
    selection_component: rgb(0x9747FF),
    // ponytail: a darker violet so component names pass 4.5:1 as text; not a pen variable.
    text_component: rgb(0x7C3AED),
    measure_red: rgb(0xF24822),
    selection_component_subtle: rgba(0x9747FF1F),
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
    overlay_hover: rgb(0x2C2C2C),
    overlay_pressed: rgb(0x383838),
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
    accent: rgb(0xF25B02),
    accent_hover: rgb(0xFF6E1F),
    accent_pressed: rgb(0xE05200),
    accent_subtle: rgba(0xFF6E1F33),
    accent_text: rgb(0xFF9A60),
    accent_fill: rgb(0xC94A00),
    accent_fill_hover: rgb(0xB84300),
    accent_fill_pressed: rgb(0xA63C00),
    danger: rgb(0xF87171),
    warning: rgb(0xFFE14D),
    success: rgb(0x3CCB7F),
    mode_draft: rgb(0xFFB733),
    mode_design: rgb(0xFF7A2E),
    mode_motion: rgb(0xE0456E),
    selection_box: rgb(0x0D99FF),
    // The kit's dark `selection/component` is lighter than the light one.
    selection_component: rgb(0xA866FF),
    // ponytail: not a pen variable; #BFA0FF (was #B794FF) so a selected component row (`selection/component-subtle`) keeps 4.5:1.
    text_component: rgb(0xBFA0FF),
    measure_red: rgb(0xFF6A4D),
    selection_component_subtle: rgba(0xA866FF33),
    shadow_sm: rgba(0x00000052),
    shadow_md: rgba(0x00000066),
    shadow_lg: rgba(0x0000007A),
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pen_hex_with_alpha_is_read_as_rrggbbaa() {
        let hover = rgba(0x0000000D);
        assert_eq!(hover.a(), 0x0D);
        assert_eq!(rgb(0x0070D6), Color32::from_rgb(0x00, 0x70, 0xD6));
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
            assert!(contrast(palette.text_on_accent, palette.accent_fill) >= 4.5);
            assert!(contrast(palette.text_on_accent, palette.accent_fill_hover) >= 4.5);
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

    #[test]
    fn a_selected_component_row_is_the_pens_violet_tint_and_its_name_keeps_4_5_to_1() {
        assert_eq!((LIGHT.selection_component_subtle, DARK.selection_component_subtle), (rgba(0x9747FF1F), rgba(0xA866FF33)));
        for palette in [&LIGHT, &DARK] {
            // The layers panel and the Assets tab sit on `bg/panel`.
            let selected = composite(palette.selection_component_subtle, palette.bg_panel);
            let ratio = contrast(palette.text_component, selected);
            assert!(ratio >= 4.5, "{:?} on {selected:?} is {ratio:.2}:1", palette.text_component);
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
}

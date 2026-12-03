//! The egui style built from the tokens (`visuals`, spacing, text styles), reduced motion, the compact-window
//! rule, shadows and the island frame.

use super::{
    FIELD_HEIGHT, ICON_SIZE, Palette, RADIUS_MD, RADIUS_XL, ThemeMode, UI_LG, UI_MD, UI_SM, UI_XS, bg_panel, border,
    fonts, mode, mono, palette, regular, semibold,
};
use eframe::egui::{self, Color32, CornerRadius, Margin, Stroke, TextStyle, epaint::Shadow};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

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

pub(super) fn install_style(ctx: &egui::Context) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reduced_motion_zeroes_the_animation_time() {
        let ctx = egui::Context::default();
        set_reduced_motion(&ctx, true);
        assert!(prefers_reduced_motion(&ctx));
        set_reduced_motion(&ctx, false);
        assert!(!prefers_reduced_motion(&ctx));
    }
}

//! The footer of the bottom panel (kit `Timeline/Footer`): the frame render time, the "Switches / modes" button
//! (MO7.5.2, F4: which group of columns the list shows) and, at the right, the time zoom: minus, a slider with the
//! orange fill and plus (MO7.5.3). The snap controls that used to sit here are in the header (`header.rs`).

use super::{MAX_ZOOM_IN, columns, navigate};
use crate::app::FrankApp;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize, IconButtonSize};
use eframe::egui::{self, Align2, CornerRadius, Rect, Sense, Ui, Vec2, pos2, vec2};

/// The kit's offsets: the render time starts 8 in, the switches button 152 in; the zoom group is 256 wide, 8 from
/// the right edge, with the slider 208 wide between the two 16-point icons.
const TEXT_X: f32 = 8.0;
const SWITCHES_X: f32 = 152.0;
const SWITCHES_WIDTH: f32 = 119.0;
const ZOOM_WIDTH: f32 = 256.0;
const SLIDER_WIDTH: f32 = 208.0;
const SLIDER_HEIGHT: f32 = 24.0;
const KNOB: f32 = 12.0;
const RAIL: f32 = 4.0;
/// How much each press of the minus and plus buttons zooms (the `=` and `-` keys zoom by 1.5).
const BUTTON_ZOOM: f32 = 1.5;

pub fn show(app: &mut FrankApp, ui: &mut Ui, rect: Rect, duration_ms: f32) {
    let milliseconds = app.motion_ui.frame_render_ms;
    let precision = if milliseconds >= 10.0 { 0 } else { 1 };
    let text = format!("Frame render time: {milliseconds:.precision$} ms");
    ui.painter().text(pos2(rect.left() + TEXT_X, rect.center().y), Align2::LEFT_CENTER, text, theme::regular(theme::UI_XS), theme::text_secondary());
    switches_button(app, ui, rect);
    zoom(app, ui, rect, duration_ms);
}

/// "Switches / modes": cycles the list between the switches, the modes and both (F4).
fn switches_button(app: &mut FrankApp, ui: &mut Ui, footer: Rect) {
    let rect = Rect::from_min_size(pos2(footer.left() + SWITCHES_X, footer.center().y - 12.0), vec2(SWITCHES_WIDTH, 24.0));
    let mut button_ui = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    let view = app.motion_ui.timeline.columns.view;
    let button = widgets::button(&mut button_ui, ButtonKind::Ghost, ButtonSize::Small, None, "Switches / modes");
    let tooltip = crate::shortcuts::with_hint(&format!("Columns: {}", view.label()), "motion.switches_and_modes");
    if button.on_hover_text(tooltip).clicked() {
        app.motion_ui.timeline.columns.cycle_view();
    }
    // The button says nothing about which group is on; an accent underline marks any group but both.
    if view != columns::ColumnView::All {
        ui.painter().hline(rect.shrink2(vec2(8.0, 0.0)).x_range(), rect.bottom() - 1.0, egui::Stroke::new(2.0, theme::accent()));
    }
}

/// Minus, the slider and plus at the footer's right edge.
fn zoom(app: &mut FrankApp, ui: &mut Ui, footer: Rect, duration_ms: f32) {
    let group = Rect::from_min_size(pos2(footer.right() - 8.0 - ZOOM_WIDTH, footer.top()), vec2(ZOOM_WIDTH, footer.height()));
    let center_y = footer.center().y;
    let button_at = |x: f32| Rect::from_center_size(pos2(group.left() + x, center_y), Vec2::splat(theme::ICON_BUTTON_SIZE));
    let small = IconButtonSize::Small;
    let mut out_ui = ui.new_child(egui::UiBuilder::new().max_rect(button_at(8.0)));
    if widgets::icon_button(&mut out_ui, Icon::MagnifyingGlassMinus, small, false, "Zoom out the time (-)").clicked() {
        super::zoom_by(app, 1.0 / BUTTON_ZOOM);
    }
    let mut in_ui = ui.new_child(egui::UiBuilder::new().max_rect(button_at(ZOOM_WIDTH - 8.0)));
    if widgets::icon_button(&mut in_ui, Icon::MagnifyingGlassPlus, small, false, "Zoom in the time (=)").clicked() {
        super::zoom_by(app, BUTTON_ZOOM);
    }
    let slider = Rect::from_min_size(pos2(group.left() + 24.0, center_y - SLIDER_HEIGHT * 0.5), vec2(SLIDER_WIDTH, SLIDER_HEIGHT));
    let timeline = &mut app.motion_ui.timeline;
    let fitted = navigate::fitted_px_per_ms(timeline, duration_ms);
    let zoom = (timeline.px_per_ms / fitted).max(1.0);
    let mut fraction = zoom.ln() / MAX_ZOOM_IN.ln();
    if zoom_slider(ui, slider, &mut fraction) {
        // The slider zooms around the middle of what is shown, so the view stays put.
        let wanted = MAX_ZOOM_IN.powf(fraction.clamp(0.0, 1.0));
        let factor = wanted * fitted / timeline.px_per_ms.max(f32::EPSILON);
        let center_x = timeline.area.0.center().x;
        navigate::zoom_around(timeline, duration_ms, factor, center_x);
    }
}

/// The kit's `Slider`: a 4-point rail, an orange fill up to the knob, a white 12-point knob with a hairline.
/// `fraction` (0 to 1) is the knob's place; returns whether a press or drag moved it.
fn zoom_slider(ui: &mut Ui, rect: Rect, fraction: &mut f32) -> bool {
    let response = ui.interact(rect, ui.scope_id().with("motion-time-zoom"), Sense::click_and_drag());
    let travel = rect.shrink2(vec2(KNOB * 0.5, 0.0));
    let mut is_changed = false;
    if let Some(pointer) = response.interact_pointer_pos() {
        *fraction = ((pointer.x - travel.left()) / travel.width()).clamp(0.0, 1.0);
        is_changed = true;
    }
    let knob_x = travel.left() + fraction.clamp(0.0, 1.0) * travel.width();
    let painter = ui.painter();
    let radius = CornerRadius::same((RAIL * 0.5) as u8);
    let rail = Rect::from_center_size(rect.center(), vec2(rect.width(), RAIL));
    painter.rect_filled(rail, radius, theme::bg_pressed());
    painter.rect_filled(Rect::from_min_max(rail.min, pos2(knob_x, rail.max.y)), radius, theme::accent());
    painter.circle(pos2(knob_x, rect.center().y), KNOB * 0.5, theme::text_on_accent(), egui::Stroke::new(1.0, theme::border_strong()));
    response.on_hover_text("Time zoom (= and -, Shift+; fits)");
    is_changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_slider_fraction_is_the_zoom_on_a_log_scale() {
        for zoom in [1.0_f32, 2.0, 10.0, MAX_ZOOM_IN] {
            let fraction = zoom.ln() / MAX_ZOOM_IN.ln();
            assert!((MAX_ZOOM_IN.powf(fraction) - zoom).abs() < 1e-3, "{zoom}");
        }
        assert_eq!(1.0_f32.ln() / MAX_ZOOM_IN.ln(), 0.0, "fitted is the knob at the left");
    }
}

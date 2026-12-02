//! The viewer's chips for one selected layer's switches (MO8.9, MO8.10, MO14.3; pen `Motion · MOA10 + MOA11`,
//! Viewer): what the layer row's Matte, Parent & Link and Orient cells say, where the person is looking.
//!
//! - a matted layer: "Matte · Wipe · Alpha";
//! - a matte source: "Wipe · matte source (hidden)" (or "(shown)"), since a source isn't drawn;
//! - a linked layer: "Parent: Moon";
//! - an oriented layer: "Orient along path · -20°", its heading at the playhead.
//!
//! The chips stack up from the composition frame's bottom-left corner on screen, so they stay still while the layer
//! moves under them. Dark like every tooltip (`bg_tooltip`), in both themes.

use crate::app::FrankApp;
use crate::theme;
use eframe::egui::{CornerRadius, Painter, Rect, pos2, vec2};
use fc_core::Id;
use fc_core::motion::composition::Composition;

/// From the frame's bottom-left corner on screen to the first chip, and between chips (points).
const INSET: f32 = 12.0;
const CHIP_GAP: f32 = 4.0;
/// A chip's padding around its text (points, pen `Chip`: 6 by 2).
const PADDING_X: f32 = 6.0;
const PADDING_Y: f32 = 2.0;

/// Paints the chips of the one selected layer over the composition frame; nothing with no or several selected.
pub fn paint(app: &FrankApp, painter: &Painter, viewer: Rect) {
    let Some(composition) = super::composition(app) else { return };
    let [node] = super::edit::selected_nodes(app)[..] else { return };
    let lines = chip_lines(app, composition, node);
    if lines.is_empty() {
        return;
    }
    let Some(frame) = app.motion_ui.posed.doc.item(composition.frame) else { return };
    let cam = app.motion_ui.viewer.cam;
    let area = frame.transform.aabb();
    let frame_screen = Rect::from_min_max(cam.to_screen(viewer, area.min), cam.to_screen(viewer, area.max));
    let visible = frame_screen.intersect(viewer);
    if !visible.is_positive() {
        return;
    }
    let mut bottom_left = pos2(visible.left() + INSET, visible.bottom() - INSET);
    let palette = theme::palette();
    for line in lines {
        let galley = painter.layout_no_wrap(line, theme::medium(theme::UI_XS), palette.text_on_tooltip);
        let size = galley.size() + vec2(PADDING_X, PADDING_Y) * 2.0;
        let chip = Rect::from_min_size(bottom_left - vec2(0.0, size.y), size);
        painter.rect_filled(chip, CornerRadius::same(theme::RADIUS_SM), palette.bg_tooltip);
        painter.galley(chip.min + vec2(PADDING_X, PADDING_Y), galley, palette.text_on_tooltip);
        bottom_left.y = chip.top() - CHIP_GAP;
    }
}

/// What the chips say for `node`, bottom chip first.
pub fn chip_lines(app: &FrankApp, composition: &Composition, node: Id) -> Vec<String> {
    let mut lines = Vec::new();
    let Some(layer) = composition.layer(node) else { return source_lines(app, composition, node) };
    if layer.orient_along_path
        && let Some(heading) = heading_at_playhead(app, composition, node)
    {
        lines.push(format!("Orient along path · {heading:.0}°"));
    }
    if let Some(parent) = layer.parent {
        lines.push(format!("Parent: {}", layer_name(app, parent)));
    }
    if let Some(matte) = layer.matte {
        lines.push(format!("Matte · {} · {}", layer_name(app, matte.source), matte.mode.label()));
    }
    lines.extend(source_lines(app, composition, node));
    lines
}

/// "Wipe · matte source (hidden)" when `node` is the matte of another layer.
fn source_lines(app: &FrankApp, composition: &Composition, node: Id) -> Vec<String> {
    let Some(matte) = composition.mattes().into_values().find(|matte| matte.source == node) else { return Vec::new() };
    let state = if matte.is_source_shown { "shown" } else { "hidden" };
    vec![format!("{} · matte source ({state})", layer_name(app, node))]
}

/// The direction `node`'s path heads at the playhead (degrees clockwise from the right), as the viewer turns it.
fn heading_at_playhead(app: &FrankApp, composition: &Composition, node: Id) -> Option<f32> {
    let layer = composition.layer(node)?;
    let layer_time_ms = app.motion_ui.playhead_ms - layer.offset_ms;
    let heading = fc_core::motion::spatial::heading_degrees(layer, layer_time_ms)?;
    // `-0` reads as a sign with nothing to say.
    Some(if heading.round() == 0.0 { 0.0 } else { heading })
}

fn layer_name(app: &FrankApp, layer: Id) -> String {
    app.doc.item(layer).map_or_else(|| format!("Layer {layer}"), |item| item.name.clone())
}

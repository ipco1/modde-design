//! Eyedropper (DR5.11.2): takes a colour from anything the window shows, such as an image card on the board.
//!
//! Clicking [`button`] asks egui for a screenshot of the next frame. When it arrives, [`show_layer`] (called once
//! per frame from `swatch_font::poll`, before any panel) covers the window with a transparent layer: it shows a
//! magnifier with the pixel under the pointer, a click picks that pixel, and Escape or a right-click cancels. The
//! layer takes the clicks, so the canvas under it doesn't select or move anything. The picked colour waits for the
//! button that started it, which returns it the same frame (a picker in a popup still shows that frame).
// ponytail: only the app's own window, sampled from the screen (a zoomed-out image gives the blended pixel you
// see). Picking outside the window needs a platform screen-capture API (a portal on Wayland), which egui lacks.

use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, IconButtonSize};
use eframe::egui::mutex::Mutex;
use eframe::egui::{self, Color32, ColorImage, CursorIcon, Id, Key, Order, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use fc_core::Rgba;
use std::sync::Arc;

/// Pixels shown across the magnifier (odd, so one sits in the middle).
const LOUPE_CELLS: i32 = 11;
/// Side of one magnified pixel (points).
const LOUPE_CELL_SIDE: f32 = 8.0;
/// Gap between the pointer and the magnifier (points).
const LOUPE_OFFSET: f32 = 24.0;
const LOUPE_RADIUS: f32 = 8.0;
/// Gap between the magnifier and its HEX label (points).
const LABEL_GAP: f32 = 6.0;
const LABEL_FONT: f32 = 12.0;

#[derive(Default)]
enum Phase {
    #[default]
    Idle,
    /// The screenshot was requested for the picker `owner`.
    Waiting { owner: Id },
    Picking { owner: Id, image: Arc<ColorImage> },
    /// A colour was picked and waits for `owner`'s button to take it.
    Picked { owner: Id, color: Rgba },
}

type Shared = Arc<Mutex<Phase>>;

fn shared(ctx: &egui::Context) -> Shared {
    ctx.data_mut(|data| data.get_temp_mut_or_default::<Shared>(Id::unique("fc-eyedropper")).clone())
}

/// The eyedropper button. `owner` tells pickers apart (one per field) and must stay the same between frames.
/// Returns the colour picked for this owner, once.
pub fn button(ui: &mut egui::Ui, owner: Id) -> Option<Rgba> {
    let ctx = ui.ctx().clone();
    let phase = shared(&ctx);
    let picked = take_picked(&phase, owner);
    let is_active = is_active_for(&phase.lock(), owner);
    let tooltip = "Pick a colour from the window (Esc cancels)";
    let response = widgets::icon_button(ui, Icon::Eyedropper, IconButtonSize::Small, is_active, tooltip);
    if response.clicked() && !is_active {
        start(&ctx, &phase, owner);
    }
    picked
}

/// Starts a pick for `owner` without a button (Design's `I` key). Its colour comes back through [`take`].
pub fn start_for(ctx: &egui::Context, owner: Id) {
    start(ctx, &shared(ctx), owner);
}

/// The colour picked for `owner`, once. Call it every frame while a pick may be running.
pub fn take(ctx: &egui::Context, owner: Id) -> Option<Rgba> {
    take_picked(&shared(ctx), owner)
}

/// Whether a pick is running (its layer covers the window and Escape cancels it).
pub fn is_picking(ctx: &egui::Context) -> bool {
    matches!(*shared(ctx).lock(), Phase::Waiting { .. } | Phase::Picking { .. })
}

fn is_active_for(phase: &Phase, owner: Id) -> bool {
    match phase {
        Phase::Waiting { owner: waiting } => *waiting == owner,
        Phase::Picking { owner: picking, .. } => *picking == owner,
        Phase::Idle | Phase::Picked { .. } => false,
    }
}

fn take_picked(phase: &Shared, owner: Id) -> Option<Rgba> {
    let mut phase = phase.lock();
    let Phase::Picked { owner: picked_for, color } = &*phase else { return None };
    if *picked_for != owner {
        return None;
    }
    let color = *color;
    *phase = Phase::Idle;
    Some(color)
}

fn start(ctx: &egui::Context, phase: &Shared, owner: Id) {
    *phase.lock() = Phase::Waiting { owner };
    let filled = Arc::clone(phase);
    let repaint = ctx.clone();
    ctx.request_screenshot(move |image| {
        let mut phase = filled.lock();
        if matches!(&*phase, Phase::Waiting { owner: waiting } if *waiting == owner) {
            *phase = Phase::Picking { owner, image };
        }
        repaint.request_repaint();
    });
}

/// Draws the picking layer over the window while a pick is running. A colour picked but not taken by the next
/// frame (its picker closed) is dropped.
pub fn show_layer(ctx: &egui::Context) {
    let phase = shared(ctx);
    let (owner, image) = {
        let mut current = phase.lock();
        match &*current {
            Phase::Picking { owner, image } => (*owner, Arc::clone(image)),
            Phase::Picked { .. } => {
                *current = Phase::Idle;
                return;
            }
            Phase::Idle | Phase::Waiting { .. } => return,
        }
    };
    let screen = ctx.content_rect();
    let mut outcome = None;
    let is_cancelled = ctx.input(|input| input.key_pressed(Key::Escape));
    egui::Area::new(Id::unique("fc-eyedropper-layer")).order(Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
        let response = ui.allocate_rect(screen, Sense::click());
        ctx.set_cursor_icon(CursorIcon::Crosshair);
        if response.secondary_clicked() {
            outcome = Some(Phase::Idle);
        }
        let Some(pointer) = response.hover_pos() else { return };
        let pixels_per_point = ctx.pixels_per_point();
        let Some(color) = pixel_at(&image, pointer, pixels_per_point) else { return };
        paint_loupe(ui, &image, pointer, pixels_per_point, color);
        if response.clicked() {
            outcome = Some(Phase::Picked { owner, color: Rgba(color.to_srgba_unmultiplied()) });
        }
    });
    if is_cancelled {
        outcome = Some(Phase::Idle);
    }
    if let Some(next) = outcome {
        *phase.lock() = next;
    }
}

/// The screenshot pixel under `point` (screen points).
fn pixel_at(image: &ColorImage, point: Pos2, pixels_per_point: f32) -> Option<Color32> {
    pixel(image, (point.x * pixels_per_point) as i32, (point.y * pixels_per_point) as i32)
}

fn pixel(image: &ColorImage, x: i32, y: i32) -> Option<Color32> {
    let [width, height] = image.size;
    let x = usize::try_from(x).ok().filter(|x| *x < width)?;
    let y = usize::try_from(y).ok().filter(|y| *y < height)?;
    image.pixels.get(y * width + x).copied()
}

/// A magnifier of the pixels around `pointer`, with the middle one ringed and its HEX value under it.
fn paint_loupe(ui: &egui::Ui, image: &ColorImage, pointer: Pos2, pixels_per_point: f32, color: Color32) {
    let painter = ui.painter();
    let side = LOUPE_CELLS as f32 * LOUPE_CELL_SIDE;
    let origin = pointer + Vec2::splat(LOUPE_OFFSET);
    let loupe = Rect::from_min_size(origin, Vec2::splat(side));
    painter.add(theme::shadow_md().as_shape(loupe.expand(2.0), egui::CornerRadius::same(LOUPE_RADIUS as u8)));
    painter.rect_filled(loupe.expand(2.0), LOUPE_RADIUS, theme::bg_elevated());
    let center_x = (pointer.x * pixels_per_point) as i32;
    let center_y = (pointer.y * pixels_per_point) as i32;
    let half = LOUPE_CELLS / 2;
    for row in 0..LOUPE_CELLS {
        for column in 0..LOUPE_CELLS {
            // Off the window there is no pixel: the loupe's own fill shows there.
            let fill = pixel(image, center_x + column - half, center_y + row - half).unwrap_or(Color32::TRANSPARENT);
            let min = origin + Vec2::new(column as f32, row as f32) * LOUPE_CELL_SIDE;
            painter.rect_filled(Rect::from_min_size(min, Vec2::splat(LOUPE_CELL_SIDE)), 0.0, fill);
        }
    }
    let middle_min = origin + Vec2::splat(half as f32 * LOUPE_CELL_SIDE);
    let middle = Rect::from_min_size(middle_min, Vec2::splat(LOUPE_CELL_SIDE));
    // The picked pixel's ring is white in both themes, like the canvas's selection knobs.
    painter.rect_stroke(middle, 0.0, Stroke::new(2.0, theme::LIGHT.bg_panel), StrokeKind::Outside);
    painter.rect_stroke(loupe.expand(2.0), LOUPE_RADIUS, Stroke::new(1.0, theme::border_strong()), StrokeKind::Inside);
    let hex = fc_core::color::Color16::from(Rgba(color.to_srgba_unmultiplied())).to_hex();
    let label = Pos2::new(loupe.center().x, loupe.max.y + LABEL_GAP);
    painter.text(label, egui::Align2::CENTER_TOP, hex, theme::mono(LABEL_FONT), theme::text_primary());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixels_outside_the_screenshot_are_none() {
        let image = ColorImage::new([2, 2], vec![Color32::RED, Color32::GREEN, Color32::BLUE, Color32::WHITE]);
        assert_eq!(pixel(&image, 1, 1), Some(Color32::WHITE));
        assert_eq!(pixel_at(&image, Pos2::new(0.5, 0.0), 2.0), Some(Color32::GREEN));
        assert_eq!(pixel(&image, -1, 0), None);
        assert_eq!(pixel(&image, 2, 0), None);
    }

    #[test]
    fn a_picked_colour_goes_only_to_the_picker_that_asked_for_it() {
        let phase: Shared = Arc::new(Mutex::new(Phase::Picked { owner: Id::unique("a"), color: Rgba::rgb(1, 2, 3) }));
        assert_eq!(take_picked(&phase, Id::unique("b")), None);
        assert_eq!(take_picked(&phase, Id::unique("a")), Some(Rgba::rgb(1, 2, 3)));
        assert_eq!(take_picked(&phase, Id::unique("a")), None, "taken once");
    }
}

//! Frame (Design, B3): an artboard. Its fill fills the box; its title (the item's name) sits above its top-left
//! corner at a fixed screen size, as in Figma, and is left out when the frame is too small on screen to carry it
//! or sits inside another frame. The title follows the kit's `Canvas/FrameLabel`: grey, blue while selected, and
//! violet with a diamond for a main component or an instance.
//! What is inside a frame is clipped to it by the paint loop (`canvas/items.rs`, `design::frames`), not here.

use super::{Card, CardPaint, CardView};
use crate::icons::{self, Icon};
use crate::theme;
use eframe::egui::{self, Align2, Color32, StrokeKind, epaint, pos2};
use fc_core::kinds::frame::FrameRole;
use fc_core::V2;

/// Gap between a frame's top edge and its title (screen points).
const TITLE_GAP: f32 = 4.0;
/// A frame narrower than this on screen shows no title (screen points).
const MIN_TITLED_WIDTH: f32 = 48.0;
/// The component diamond before a component's title, and the gap after it (screen points; the kit's 12 and 4).
const TITLE_ICON_SIZE: f32 = 12.0;
const TITLE_ICON_GAP: f32 = 4.0;

pub struct FrameCard;

impl Card for FrameCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        if matches!(&view.item.kind, fc_core::ItemKind::Frame(frame) if frame.role == FrameRole::Slice) {
            // ponytail: mark the actual axis-aligned SVG export bounds, including after a generic rotation.
            let size = view.geo.size;
            let corners = [egui::Vec2::ZERO, egui::vec2(size.x, 0.0), size, egui::vec2(0.0, size.y)];
            let rect = egui::Rect::from_points(&corners.map(|corner| view.geo.at(corner)));
            paint.painter.rect_stroke(rect, 0.0, egui::Stroke::new(1.0, theme::selection_box()), StrokeKind::Inside);
        } else if matches!(&view.item.kind, fc_core::ItemKind::Frame(frame) if frame.role == FrameRole::Section) {
            // ponytail: Section bounds are editor chrome, with the kit's neutral hover fill and subtle outline.
            let shape = epaint::RectShape::new(
                view.geo.full(), theme::RADIUS_SM, theme::palette().bg_hover,
                egui::Stroke::new(1.0, theme::border_subtle()), StrokeKind::Inside,
            );
            paint.painter.add(shape.with_angle(view.geo.rotation));
        } else if view.item.paint.is_some() {
            if let Some((outline, _)) = fc_core::vector::local_outline(view.item) {
                crate::canvas::vector_paint::paint_shape(paint, view, &outline, true);
            }
        } else {
            let geo = view.geo;
            // Corner radii (world units) at the zoom; the content is still clipped to the square box.
            let radii = fc_core::corners::radii_of(view.item);
            let corner = crate::canvas::paint::corner_radius(radii, view.transform.size, geo.scale);
            let shape = epaint::RectShape::new(geo.full(), corner, view.fill(), view.stroke(), StrokeKind::Inside);
            paint.painter.add(shape.with_angle(geo.rotation));
        }
        paint_title(paint, view);
        None
    }
}

/// The share of the title's font size one character takes, on average, to size the title's click box without
/// laying the text out (Inter's average advance is a little over half the size).
const AVERAGE_CHARACTER_WIDTH: f32 = 0.6;

/// Where a frame's title sits on screen, for a click on it (`design::frames::title_at`); `None` when the frame
/// shows no title.
pub fn title_rect(
    cam: &crate::canvas::camera::Camera,
    canvas: egui::Rect,
    item: &fc_core::Item,
    transform: &fc_core::Transform,
) -> Option<egui::Rect> {
    let bounds = transform.aabb();
    let min = cam.to_screen(canvas, bounds.min);
    let max = cam.to_screen(canvas, bounds.max);
    let box_width = max.x - min.x;
    let name = item.name.trim();
    if box_width < MIN_TITLED_WIDTH || name.is_empty() || item.frame.is_some() {
        return None;
    }
    let height = theme::UI_XS * 1.4;
    let icon_width = if title_style(item, false).icon.is_some() { TITLE_ICON_SIZE + TITLE_ICON_GAP } else { 0.0 };
    let width = (icon_width + name.chars().count() as f32 * theme::UI_XS * AVERAGE_CHARACTER_WIDTH).min(box_width);
    let corner = pos2(min.x, min.y - TITLE_GAP);
    Some(Align2::LEFT_BOTTOM.anchor_size(corner, egui::vec2(width, height)))
}

/// How a frame's title is drawn: the `Canvas/FrameLabel` variant (`default`, `selected`, `component`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TitleStyle {
    pub color: Color32,
    /// The diamond before the name; only a main component, a set or an instance has one.
    pub icon: Option<Icon>,
}

/// The kit's three states. A component keeps its violet while selected, as its outline and handles do.
// ponytail: differs from the kit because blue #0D99FF text on the light canvas is under 3:1 and violet #9747FF
// 4.2:1, and the app keeps text at 4.5:1; `legible_on` darkens them only as far as that needs and leaves them as
// they are in the dark theme, where they already pass.
pub(crate) fn title_style(item: &fc_core::Item, is_selected: bool) -> TitleStyle {
    let surface = theme::bg_canvas();
    if let Some(icon) = crate::design::components::layer_icon(item) {
        return TitleStyle { color: theme::legible_on(theme::selection_component(), surface), icon: Some(icon) };
    }
    let color = if is_selected {
        theme::legible_on(theme::selection_box(), surface)
    } else {
        theme::text_secondary()
    };
    TitleStyle { color, icon: None }
}

/// The title above the frame's top-left corner, in the kit's `Canvas/FrameLabel` style.
fn paint_title(paint: &CardPaint<'_>, view: &CardView<'_>) {
    let geo = view.geo;
    let box_on_screen = geo.full();
    // Only top-level frames carry a title, as in Figma: a nested frame is a layer of its screen.
    if box_on_screen.width() < MIN_TITLED_WIDTH || view.item.name.trim().is_empty() || view.item.frame.is_some() {
        return;
    }
    let style = title_style(view.item, paint.selection.contains(&view.item.id));
    let corner = pos2(box_on_screen.left(), box_on_screen.top() - TITLE_GAP);
    // The title stays on screen-aligned axes; for a rotated frame it sits by the unrotated corner.
    let font = theme::medium(theme::UI_XS);
    let galley = paint.painter.layout_no_wrap(view.item.name.clone(), font, style.color);
    let icon_width = if style.icon.is_some() { TITLE_ICON_SIZE + TITLE_ICON_GAP } else { 0.0 };
    let clipped_width = (icon_width + galley.size().x).min(box_on_screen.width());
    let title_rect = Align2::LEFT_BOTTOM.anchor_size(corner, egui::vec2(clipped_width, galley.size().y));
    let painter = paint.painter.with_clip_rect(title_rect.intersect(paint.painter.clip_rect()));
    if let Some(icon) = style.icon {
        let icon_rect = egui::Rect::from_center_size(
            pos2(title_rect.left() + TITLE_ICON_SIZE * 0.5, title_rect.center().y),
            egui::Vec2::splat(TITLE_ICON_SIZE),
        );
        icons::paint(&painter, icon_rect, icon, style.color);
    }
    painter.galley(pos2(title_rect.min.x + icon_width, title_rect.min.y), galley, style.color);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::ThemeMode;
    use fc_core::components::{ComponentRole, MainComponent};
    use fc_core::kinds::frame::Frame;
    use fc_core::{Document, Item, ItemKind, v2};

    fn frame(component: Option<ComponentRole>) -> Item {
        let mut doc = Document::default();
        let id = doc.add_item(ItemKind::Frame(Frame::default()), v2(0.0, 0.0), v2(100.0, 100.0));
        let mut item = doc.item(id).unwrap().clone();
        item.component = component;
        item
    }

    #[test]
    fn the_kit_has_three_title_states() {
        let ctx = egui::Context::default();
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            theme::set_mode(&ctx, mode);
            let plain = title_style(&frame(None), false);
            assert_eq!((plain.color, plain.icon), (theme::text_secondary(), None));
            let selected = title_style(&frame(None), true);
            assert_ne!(selected.color, plain.color, "selected is not grey");
            assert_eq!(selected.icon, None);
            let main = frame(Some(ComponentRole::Main(MainComponent::default())));
            assert_eq!(title_style(&main, false).icon, Some(Icon::DiamondsFour));
            assert_eq!(title_style(&main, true).color, title_style(&main, false).color, "violet stays violet");
        }
    }

    #[test]
    fn every_title_is_readable_on_the_canvas_in_both_themes() {
        let ctx = egui::Context::default();
        let main = frame(Some(ComponentRole::Main(MainComponent::default())));
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            theme::set_mode(&ctx, mode);
            for (item, is_selected) in [(frame(None), false), (frame(None), true), (main.clone(), false)] {
                let color = title_style(&item, is_selected).color;
                let ratio = theme::contrast_ratio(color, theme::bg_canvas());
                assert!(ratio >= theme::MIN_TEXT_CONTRAST, "{color:?} is {ratio:.2}:1 in {mode:?}");
            }
        }
    }

    #[test]
    fn a_selected_title_is_blue_not_the_orange_accent() {
        let ctx = egui::Context::default();
        theme::set_mode(&ctx, ThemeMode::Dark);
        // In dark the kit's blue already passes, so it is used as it is.
        assert_eq!(title_style(&frame(None), true).color, theme::selection_box());
        assert_ne!(title_style(&frame(None), true).color, theme::accent());
    }
}

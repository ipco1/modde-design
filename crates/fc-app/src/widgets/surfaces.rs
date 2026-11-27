//! Surfaces from the kit: `Popover` (a floating card with a title and a hint), `EmptyState` (icon, title, text and
//! one action), the `Modal` title bar and footer, collapsible `PanelSection`s, and skeleton blocks for the first
//! paint (E-02).
//!
//! Skeletons are flat grey blocks with no shimmer: E-02 asks for "grey bars, no sideways animation", and a still
//! block also costs no repaints, so it is the same under reduced motion.

use super::{IconButtonSize, SECTION_HEADER_HEIGHT, icon_button, separator};
use crate::icons::{self, Icon};
use crate::theme;
use eframe::egui::{self, Align2, Color32, Rect, Response, Sense, Stroke, Ui, Vec2, pos2, vec2};

/// Popover padding (`Popover`): 12 on every side.
const POPOVER_PADDING: i8 = 12;
/// Size of the empty state's icon, and the gaps between its parts.
const EMPTY_ICON_SIZE: f32 = 24.0;
const EMPTY_ICON_GAP: f32 = 12.0;
const EMPTY_TEXT_GAP: f32 = 4.0;
const EMPTY_ACTION_GAP: f32 = 12.0;
/// Widest line of an empty state's text before it wraps.
const EMPTY_TEXT_WIDTH: f32 = 240.0;
/// Height of a modal's title row.
const MODAL_TITLE_HEIGHT: f32 = 32.0;
/// Gap between the buttons of a modal footer.
const MODAL_FOOTER_GAP: f32 = 8.0;
/// Size of the caret before a collapsible section's title.
const SECTION_CARET_SIZE: f32 = 12.0;

/// The frame for popovers (`Popover`): elevated fill, hairline, `radius/lg`, `shadow/md`, 12 px padding. For
/// floating content that isn't a list of commands (a date picker, a colour picker, a link editor).
pub fn popover_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::bg_elevated())
        .stroke(Stroke::new(1.0, theme::border()))
        .corner_radius(theme::RADIUS_LG)
        .shadow(theme::shadow_md())
        .inner_margin(egui::Margin::same(POPOVER_PADDING))
}

/// A popover's heading (`Popover`): semibold title, then a secondary line under it when `hint` isn't empty.
pub fn popover_heading(ui: &mut Ui, title: &str, hint: &str) {
    ui.label(egui::RichText::new(title).font(theme::semibold(theme::UI_SM)).color(theme::text_primary()));
    if !hint.is_empty() {
        ui.label(egui::RichText::new(hint).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
    }
}

/// An empty state (`EmptyState`), centred in the space it gets: a 24 px icon, a semibold title, a secondary line
/// and, when `action` isn't empty, one primary button. Returns the button's response when there is one.
pub fn empty_state(ui: &mut Ui, icon: Icon, title: &str, text: &str, action: &str) -> Option<Response> {
    let mut clicked = None;
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(EMPTY_ICON_SIZE), Sense::hover());
        icons::paint(ui.painter(), icon_rect, icon, theme::icon_secondary());
        ui.add_space(EMPTY_ICON_GAP);
        ui.label(egui::RichText::new(title).font(theme::semibold(theme::UI_LG)).color(theme::text_primary()));
        if !text.is_empty() {
            ui.add_space(EMPTY_TEXT_GAP);
            paint_centered_text(ui, text, EMPTY_TEXT_WIDTH.min(ui.available_width()));
        }
        if !action.is_empty() {
            ui.add_space(EMPTY_ACTION_GAP);
            clicked = Some(super::button(ui, super::ButtonKind::Primary, super::ButtonSize::Medium, None, action));
        }
    });
    clicked
}

/// Lays `text` out as secondary lines at most `wrap_width` wide, each centred, and allocates them at the centre of
/// the row. A `Label` in `vertical_centered` wraps to the whole row, not to the empty state's width.
fn paint_centered_text(ui: &mut Ui, text: &str, wrap_width: f32) -> Rect {
    let color = theme::text_secondary();
    let mut job = egui::text::LayoutJob::simple(text.to_owned(), theme::regular(theme::UI_SM), color, wrap_width);
    job.halign = egui::Align::Center;
    let galley = ui.painter().layout_job(job);
    let (rect, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
    // A centred job is laid out around x = 0, so it is placed at the rect's centre.
    ui.painter().galley(pos2(rect.center().x, rect.top()), galley, color);
    rect
}

/// A modal's title row (`Modal`): semibold title on the left, the close button on the right, a hairline under
/// both. Returns the close button's response; the caller closes on `clicked()` (and on Esc).
pub fn modal_title_bar(ui: &mut Ui, title: &str) -> Response {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, MODAL_TITLE_HEIGHT), Sense::hover());
    let title_pos = pos2(rect.left(), rect.center().y);
    let font = theme::semibold(theme::UI_LG);
    ui.painter().text(title_pos, Align2::LEFT_CENTER, title, font, theme::text_primary());
    let close_rect = Rect::from_center_size(
        pos2(rect.right() - theme::ICON_BUTTON_SIZE / 2.0, rect.center().y),
        Vec2::splat(theme::ICON_BUTTON_SIZE),
    );
    let mut close_ui = ui.new_child(egui::UiBuilder::new().max_rect(close_rect));
    let close = icon_button(&mut close_ui, Icon::X, IconButtonSize::Small, false, "Close");
    ui.add_space(8.0);
    separator(ui);
    ui.add_space(16.0);
    close
}

/// A modal's footer (`Modal`): a hairline, then `add` lays the buttons out right to left (add the primary one
/// first, it ends up on the right).
pub fn modal_footer<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.add_space(16.0);
    separator(ui);
    ui.add_space(16.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = MODAL_FOOTER_GAP;
        add(ui)
    })
    .inner
}

/// A panel section that folds (`PanelSection`, expanded · collapsed): a caret and the semibold title; a click
/// on the header folds or unfolds `add`'s content. Remembers its state per `id_salt` for the session (view
/// state, UI-only). Returns whether it is open.
pub fn collapsible_section(
    ui: &mut Ui,
    id_salt: impl egui::AsIdSalt,
    title: &str,
    is_open_by_default: bool,
    add: impl FnOnce(&mut Ui),
) -> bool {
    let memory = ui.make_persistent_id(id_salt).with("fc-section-open");
    let mut is_open = ui.data(|data| data.get_temp(memory)).unwrap_or(is_open_by_default);
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, SECTION_HEADER_HEIGHT), Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), is_open, title));
    if response.clicked() {
        is_open = !is_open;
        ui.data_mut(|data| data.insert_temp(memory, is_open));
    }
    let painter = ui.painter();
    let caret = if is_open { Icon::CaretDown } else { Icon::CaretRight };
    let caret_rect = Rect::from_center_size(
        pos2(rect.left() + SECTION_CARET_SIZE / 2.0, rect.center().y),
        Vec2::splat(SECTION_CARET_SIZE),
    );
    icons::paint(painter, caret_rect, caret, theme::icon_secondary());
    let title_pos = pos2(caret_rect.right() + 4.0, rect.center().y);
    painter.text(title_pos, Align2::LEFT_CENTER, title, theme::semibold(theme::UI_SM), theme::text_primary());
    super::focus_ring(ui, &response, rect, theme::RADIUS_SM);
    if is_open {
        add(ui);
    }
    is_open
}

/// The grey of skeleton blocks: the pressed overlay, so it reads on panels, cards and the canvas in both themes.
pub fn skeleton_color() -> Color32 {
    theme::bg_pressed()
}

/// Paints one skeleton block (E-02: the shape of what is loading, grey, still).
pub fn paint_skeleton(painter: &egui::Painter, rect: Rect, radius: u8) {
    painter.rect_filled(rect, radius, skeleton_color());
}

/// Allocates `size` and paints a skeleton block in it (a line of text, a thumbnail while a list loads).
pub fn skeleton_block(ui: &mut Ui, size: Vec2) -> Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    if ui.is_rect_visible(rect) {
        paint_skeleton(ui.painter(), rect, theme::RADIUS_SM);
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_states_text_wraps_at_its_own_width_in_a_wide_row() {
        let ctx = egui::Context::default();
        let mut text_rect = Rect::NOTHING;
        let mut row = Rect::NOTHING;
        let mut output = ctx.run_ui(Default::default(), |ui| {
            ui.set_width(1_000.0);
            let text = "Start from scratch or from a template. A board holds images, notes and links.";
            ui.vertical_centered(|ui| {
                row = ui.max_rect();
                text_rect = paint_centered_text(ui, text, EMPTY_TEXT_WIDTH);
            });
        });
        output.textures_delta.clear(); // no renderer in tests
        assert!(text_rect.width() <= EMPTY_TEXT_WIDTH + 0.5, "the text took {}", text_rect.width());
        assert!((text_rect.center().x - row.center().x).abs() < 1.0, "the text is centred");
    }
}

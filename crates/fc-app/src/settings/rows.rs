//! The Settings window's parts (pen `50 · Settings` › 1 · Components): `Settings/NavItem`, `Settings/SectionHeader`
//! (group and title) and `Settings/Row` (a label, an optional one-line description, the control on the right, a
//! divider under it), `Settings/StatusPill` and `Settings/Confirm`. Every section builds its page from these, so
//! equal rows look equal.

use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets::{ButtonKind, ButtonSize};
use eframe::egui::{self, Align, Id, Layout, Rect, Response, RichText, Sense, Ui, vec2};

/// `Settings/NavItem`: 184 × 28, radius 6, 8 px padding, a 16 px icon.
const NAV_ITEM_WIDTH: f32 = 184.0;
const NAV_ITEM_HEIGHT: f32 = 28.0;
const NAV_ICON_SIZE: f32 = 16.0;
const NAV_PADDING: f32 = 8.0;
/// Left inset of the list inside its 216 px column.
const NAV_INSET: f32 = 16.0;
/// `Settings/SectionHeader/group`: 12 px above, an 11 px label (14 px line), 4 px below.
const GROUP_HEADER_HEIGHT: f32 = 30.0;
const GROUP_HEADER_PADDING_BOTTOM: f32 = 4.0;
/// `Settings/Row` body: 12 px above and below, 24 px between the text and the control.
const ROW_PADDING_Y: f32 = 12.0;
/// Between a row's label and its description.
const DESCRIPTION_GAP: f32 = 2.0;
/// The pen's line boxes: 12 px × 1.35 for a row's label, 11 px × 1.3 for its description.
const TITLE_LINE_HEIGHT: f32 = 16.0;
const DESCRIPTION_LINE_HEIGHT: f32 = 14.0;
const ROW_GAP: f32 = 24.0;
/// Room the control column gets on the right of a row.
const CONTROL_WIDTH: f32 = 240.0;
/// A row's switch as the pen draws it (`switch/*` track: 28 × 16).
const SWITCH_WIDTH: f32 = 28.0;
const SWITCH_HEIGHT: f32 = 16.0;

/// A group title in the list ("App", "Connections"): `Settings/SectionHeader/group`, 30 tall with 12 px above and
/// 4 px below its 11 px label.
pub fn group_header(ui: &mut Ui, title: &str) {
    let title = tr(title);
    let (rect, _) = ui.allocate_exact_size(vec2(NAV_INSET + NAV_ITEM_WIDTH, GROUP_HEADER_HEIGHT), Sense::hover());
    let text_pos = egui::pos2(rect.left() + NAV_INSET + NAV_PADDING, rect.bottom() - GROUP_HEADER_PADDING_BOTTOM);
    let font = theme::medium(theme::UI_XS);
    ui.painter().text(text_pos, egui::Align2::LEFT_BOTTOM, title, font, theme::text_secondary());
}

/// One section in the list: default, hover, selected (12 px Medium, SemiBold when selected).
pub fn nav_item(ui: &mut Ui, icon: Icon, label: &str, is_selected: bool) -> Response {
    let (row, _) = ui.allocate_exact_size(vec2(NAV_INSET + NAV_ITEM_WIDTH, NAV_ITEM_HEIGHT), Sense::hover());
    let rect = Rect::from_min_size(row.min + vec2(NAV_INSET, 0.0), vec2(NAV_ITEM_WIDTH, NAV_ITEM_HEIGHT));
    let response = ui.interact(rect, Id::unique(("fc-settings-nav", label)), Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if is_selected {
            painter.rect_filled(rect, theme::RADIUS_MD, theme::bg_pressed());
        } else if response.hovered() {
            painter.rect_filled(rect, theme::RADIUS_MD, theme::bg_hover());
        }
        let icon_rect = Rect::from_min_size(
            egui::pos2(rect.left() + NAV_PADDING, rect.center().y - NAV_ICON_SIZE / 2.0),
            egui::Vec2::splat(NAV_ICON_SIZE),
        );
        icons::paint(painter, icon_rect, icon, theme::palette().icon_default);
        let font = if is_selected { theme::semibold(theme::UI_SM) } else { theme::medium(theme::UI_SM) };
        let text_pos = egui::pos2(icon_rect.right() + 8.0, rect.center().y);
        painter.text(text_pos, egui::Align2::LEFT_CENTER, tr(label), font, theme::text_primary());
    }
    response
}

/// `Settings/SectionHeader/title`: a block of rows inside a page ("Editing").
pub fn section_title(ui: &mut Ui, title: &str) {
    let title = tr(title);
    ui.add_space(20.0);
    ui.label(RichText::new(title).font(theme::semibold(13.0)).color(theme::text_primary()));
    ui.add_space(4.0);
}

/// `Settings/Row`: `label` (12 px Medium), an optional `description` under it (11 px, 2 px below), and `control`
/// on the right, centred on the text; 12 px above and below, then the divider. Returns what the control returns.
///
/// The row is as tall as the taller of its text and its control. The control's height is only known once it is
/// drawn, so the row keeps the last one it measured and asks egui to draw the frame again when it changes.
pub fn row<R>(ui: &mut Ui, label: &str, description: &str, control: impl FnOnce(&mut Ui) -> R) -> R {
    let (label, description) = (tr(label), tr(description));
    let width = ui.available_width();
    let text_width = (width - CONTROL_WIDTH - ROW_GAP).max(0.0);
    let title = ui.painter().layout(label.to_owned(), theme::medium(theme::UI_SM), theme::text_primary(), text_width);
    let description = if description.is_empty() {
        None
    } else {
        let font = theme::regular(theme::UI_XS);
        Some(ui.painter().layout(description.to_owned(), font, theme::text_secondary(), text_width))
    };
    let title_height = title.size().y.max(TITLE_LINE_HEIGHT);
    let description_height =
        description.as_ref().map_or(0.0, |galley| DESCRIPTION_GAP + galley.size().y.max(DESCRIPTION_LINE_HEIGHT));
    let text_height = title_height + description_height;
    let memory_id = Id::unique(("fc-settings-row-control", label));
    let last_control_height = ui.data(|data| data.get_temp::<f32>(memory_id)).unwrap_or(0.0);
    let body_height = text_height.max(last_control_height);
    let (rect, _) = ui.allocate_exact_size(vec2(width, 2.0 * ROW_PADDING_Y + body_height), Sense::hover());
    let body = Rect::from_min_size(rect.min + vec2(0.0, ROW_PADDING_Y), vec2(width, body_height));
    // Each text sits in the middle of its line box (the pen's line heights), as the pen centres glyphs.
    let text_top = body.center().y - text_height / 2.0;
    let title_top = text_top + (title_height - title.size().y) / 2.0;
    ui.painter().galley(egui::pos2(body.left(), title_top), title, theme::text_primary());
    if let Some(galley) = description {
        let line_height = galley.size().y.max(DESCRIPTION_LINE_HEIGHT);
        let description_top = text_top + title_height + DESCRIPTION_GAP + (line_height - galley.size().y) / 2.0;
        ui.painter().galley(egui::pos2(body.left(), description_top), galley, theme::text_secondary());
    }
    let control_rect = Rect::from_min_max(egui::pos2(body.right() - CONTROL_WIDTH, body.top()), body.max);
    let builder = egui::UiBuilder::new().max_rect(control_rect).layout(Layout::right_to_left(Align::Center));
    let mut control_ui = ui.new_child(builder);
    let result = control(&mut control_ui);
    let control_height = control_ui.min_rect().height();
    if (control_height - last_control_height).abs() > 0.5 {
        ui.data_mut(|data| data.insert_temp(memory_id, control_height));
        ui.ctx().request_discard("a Settings row measured its control");
    }
    divider(ui);
    result
}

/// A row's switch: it takes the pen's 16 px of the row's height, and its 24 px hit target reaches into the row's
/// padding, so a row with a switch is as tall as the pen draws it (41 px without a description).
pub fn switch(ui: &mut Ui, is_on: &mut bool) -> Response {
    let (rect, _) = ui.allocate_exact_size(vec2(SWITCH_WIDTH, SWITCH_HEIGHT), Sense::hover());
    let target = rect.expand2(vec2(0.0, (theme::FIELD_HEIGHT - SWITCH_HEIGHT) / 2.0));
    let builder = egui::UiBuilder::new().max_rect(target).layout(Layout::left_to_right(Align::Center));
    let mut switch_ui = ui.new_child(builder);
    crate::widgets::switch(&mut switch_ui, is_on, "")
}

/// The hairline under a row (`border/subtle`).
pub fn divider(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, theme::border_subtle());
}

/// What a `Settings/StatusPill` says: the colour of its dot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PillStatus {
    Ok,
    Warning,
    Error,
    Off,
}

/// `Settings/StatusPill`: 20 px high, a 6 px dot in the status colour and an 11 px label ("Running", "Not found").
pub fn status_pill(ui: &mut Ui, status: PillStatus, label: &str) -> Response {
    const HEIGHT: f32 = 20.0;
    const DOT: f32 = 6.0;
    const PADDING_X: f32 = 8.0;
    const GAP: f32 = 6.0;
    let font = theme::medium(11.0);
    let galley = ui.painter().layout_no_wrap(tr(label).to_owned(), font, theme::text_primary());
    let width = PADDING_X + DOT + GAP + galley.size().x + PADDING_X;
    let (rect, response) = ui.allocate_exact_size(vec2(width, HEIGHT), Sense::hover());
    if ui.is_rect_visible(rect) {
        let dot_color = match status {
            PillStatus::Ok => theme::success(),
            PillStatus::Warning => theme::warning(),
            PillStatus::Error => theme::danger(),
            PillStatus::Off => theme::text_tertiary(),
        };
        let painter = ui.painter();
        painter.rect_filled(rect, HEIGHT / 2.0, theme::bg_input());
        let dot_center = egui::pos2(rect.left() + PADDING_X + DOT / 2.0, rect.center().y);
        painter.circle_filled(dot_center, DOT / 2.0, dot_color);
        let text_pos = egui::pos2(dot_center.x + DOT / 2.0 + GAP, rect.center().y - galley.size().y / 2.0);
        painter.galley(text_pos, galley, theme::text_primary());
    }
    response
}

/// What a `Settings/Confirm` asks for.
pub struct Confirm<'a> {
    pub title: &'a str,
    pub body: &'a str,
    pub confirm_label: &'a str,
    /// A destructive action (red button), such as emptying the trash.
    pub is_danger: bool,
}

/// The user's answer to a [`Confirm`] this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfirmAnswer {
    Confirmed,
    Cancelled,
}

/// `Settings/Confirm`: a 400 px dialog over the Settings window with Cancel and the action. Call it every frame
/// while the question is open; it answers once, on the frame the user picks.
pub fn confirm(ctx: &egui::Context, id_salt: &str, question: &Confirm<'_>) -> Option<ConfirmAnswer> {
    /// Pen `Settings/Confirm`: 400 wide, padding 20 (16 at the bottom), 8 between its parts, 12 more above the
    /// buttons; a 13 px SemiBold title over a 12 px body.
    const WIDTH: f32 = 400.0;
    const PADDING: egui::Margin = egui::Margin { left: 20, right: 20, top: 20, bottom: 16 };
    const GAP: f32 = 8.0;
    const ACTIONS_PADDING_TOP: f32 = 12.0;
    let mut answer = None;
    let modal = egui::Modal::new(Id::unique(("fc-settings-confirm", id_salt)))
        .frame(crate::widgets::modal_frame().inner_margin(PADDING))
        .backdrop_color(theme::overlay_scrim())
        .show(ctx, |ui| {
            ui.set_width(WIDTH - f32::from(PADDING.left) - f32::from(PADDING.right));
            ui.spacing_mut().item_spacing.y = GAP;
            let title = RichText::new(tr(question.title)).font(theme::semibold(theme::UI_MD));
            ui.label(title.color(theme::text_primary()));
            let body = RichText::new(tr(question.body)).font(theme::regular(theme::UI_SM));
            ui.label(body.color(theme::text_secondary()));
            ui.add_space(ACTIONS_PADDING_TOP);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let kind = if question.is_danger { ButtonKind::Danger } else { ButtonKind::Primary };
                if crate::widgets::button(ui, kind, ButtonSize::Medium, None, question.confirm_label).clicked() {
                    answer = Some(ConfirmAnswer::Confirmed);
                }
                if crate::widgets::button(ui, ButtonKind::Secondary, ButtonSize::Medium, None, "Cancel").clicked() {
                    answer = Some(ConfirmAnswer::Cancelled);
                }
            });
        });
    if modal.should_close() && answer.is_none() {
        answer = Some(ConfirmAnswer::Cancelled);
    }
    answer
}


#[cfg(test)]
mod tests {
    use eframe::egui;

    /// The height of each row `draw` adds, after a frame to measure the controls.
    fn measured_heights(draw: impl Fn(&mut egui::Ui) -> Vec<f32>) -> Vec<f32> {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let mut heights = Vec::new();
        for _ in 0..2 {
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 800.0));
            let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
            let mut output = ctx.run_ui(input, |ui| {
                ui.set_width(599.0);
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 0.0);
                heights = draw(ui);
            });
            output.textures_delta.clear(); // no renderer in tests
        }
        heights
    }

    /// The heights of a row with a description and of one without.
    fn measured_rows() -> (f32, f32) {
        let heights = measured_heights(|ui| {
            let top = ui.cursor().top();
            super::row(ui, "Open on start", "What you see when the app opens.", |ui| ui.label("x"));
            let middle = ui.cursor().top();
            super::row(ui, "Check for updates automatically", "", |ui| ui.label("x"));
            vec![middle - top, ui.cursor().top() - middle]
        });
        (heights[0], heights[1])
    }

    #[test]
    fn a_switch_row_is_as_tall_as_the_pen_draws_it() {
        let heights = measured_heights(|ui| {
            let mut is_on = true;
            let top = ui.cursor().top();
            super::row(ui, "Snap to grid", "Items line up on the dot grid when you move them.", |ui| {
                super::switch(ui, &mut is_on)
            });
            let middle = ui.cursor().top();
            super::row(ui, "Show the minimap", "", |ui| super::switch(ui, &mut is_on));
            vec![middle - top, ui.cursor().top() - middle]
        });
        // 12 + 16 + 2 + 14 + 12 + 1 with a description; 12 + 16 (the switch's track) + 12 + 1 without.
        assert_eq!(heights, vec![57.0, 41.0]);
    }

    #[test]
    fn a_row_is_as_tall_as_the_pen_draws_it() {
        let (with_description, without) = measured_rows();
        // 12 + 16 (label) + 2 + 14 (description) + 12 + 1 (divider).
        assert_eq!(with_description, 57.0);
        // 12 + 16 + 12 + 1.
        assert_eq!(without, 41.0);
    }
}

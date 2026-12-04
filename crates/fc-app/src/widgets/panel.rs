//! The frame the docked right panels share (kit `RightPanel/*`: Motion's properties panel, Design's): a 44 high
//! header with its one tab and the button that hides the panel, then sections, each a column inset 16 points from the
//! left and 8 from the right of the 240 point panel, so every row is 216 wide, with a hairline above
//! every section but the first.
//!
//! A section's column is clipped to the panel and its size is never reported to the panel's `Ui`: a control that is
//! too wide is cut off, where it would otherwise widen the panel (a right `egui::Panel` keeps its fixed edge and grows
//! into the canvas, which then paints over the panel's left side).

use super::{Tab, TooltipExt, focus_ring, tabs};
use crate::icons::{self, Icon};
use crate::theme;
use eframe::egui::{self, Align, Align2, AsIdSalt, Layout, Rect, Response, Sense, Stroke, Ui, UiBuilder, Vec2, pos2, vec2};

/// The header: its height, how far its tab and collapse button sit from the edges and from the top (pen
/// `RightPanel/*` › Header).
const HEADER_HEIGHT: f32 = 44.0;
const HEADER_INSET: f32 = 8.0;
const HEADER_TOP: f32 = 10.0;
/// The separator line `egui::Panel` draws on the panel's left edge takes its first point of the 240.
const PANEL_EDGE: f32 = 1.0;
/// A section's column starts 16 points from the panel's left edge and ends 8 from its right, as the pen's sections
/// (their rows are 216 wide in the 240 panel), so no row may be wider than that.
const INSET_LEFT: f32 = 16.0 - PANEL_EDGE;
const INSET_RIGHT: f32 = 8.0;
/// The width of a section's rows in a panel of `theme::PANEL_RIGHT_WIDTH` (the insets give it; the Design panel's
/// tests check that the kit's 216 comes out).
#[cfg(test)]
pub const COLUMN_WIDTH: f32 = theme::PANEL_RIGHT_WIDTH - PANEL_EDGE - INSET_LEFT - INSET_RIGHT;
/// Title of the collapse button, shown on hover.
const COLLAPSE_TOOLTIP: &str = "Hide the properties panel";

/// The header: the panel's tab (`tab_label`) and, when `can_collapse`, the button that hides the panel (the top bar's
/// panel toggle shows it again). Returns whether the button was clicked. `id_salt` keeps the header's widgets apart
/// from another panel's.
pub fn header(ui: &mut Ui, tab_label: &str, id_salt: &str, can_collapse: bool) -> bool {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEADER_HEIGHT), Sense::hover());
    let tab_area = Rect::from_min_size(
        rect.min + vec2(HEADER_INSET - PANEL_EDGE, HEADER_TOP),
        vec2(rect.width() - 2.0 * HEADER_INSET, theme::FIELD_HEIGHT),
    );
    let layout = Layout::left_to_right(Align::Center);
    let mut tab_ui = ui.new_child(UiBuilder::new().id_salt((id_salt, "tab")).max_rect(tab_area).layout(layout));
    let tab = Tab { value: (), label: tab_label, count: None, tooltip: "" };
    tabs(&mut tab_ui, &mut (), &[tab]);
    if !can_collapse {
        return false;
    }
    let button = Rect::from_min_size(
        pos2(rect.right() - HEADER_INSET - theme::ICON_BUTTON_SIZE, rect.top() + HEADER_TOP),
        Vec2::splat(theme::ICON_BUTTON_SIZE),
    );
    collapse_button(ui, button, id_salt).clicked()
}

/// The collapse button: the top bar's mirrored sidebar icon on an `IconButton/24`.
// ponytail: `icon_button` takes an `Icon`, and Phosphor has no right-hand sidebar, so this paints the top bar's SVG
// itself; it goes when the kit's icon button takes an SVG.
fn collapse_button(ui: &mut Ui, rect: Rect, id_salt: &str) -> Response {
    let response = ui.interact(rect, ui.scope_id().with((id_salt, "collapse")), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), COLLAPSE_TOOLTIP));
    if ui.is_rect_visible(rect) {
        let palette = theme::palette();
        let fill = if response.is_pointer_button_down_on() {
            palette.bg_pressed
        } else if response.hovered() {
            palette.bg_hover
        } else {
            egui::Color32::TRANSPARENT
        };
        let painter = ui.painter();
        painter.rect_filled(rect, theme::RADIUS_SM, fill);
        focus_ring(ui, &response, rect, theme::RADIUS_SM);
        let icon = Rect::from_center_size(rect.center(), Vec2::splat(theme::ICON_SIZE));
        icons::paint_svg(painter, icon, "panel-collapse", crate::topbar::SIDEBAR_RIGHT_SVG, palette.icon_default);
    }
    response.tooltip(COLLAPSE_TOOLTIP)
}

/// What separates a section from the one above it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Rule {
    /// A full-width hairline (not above the first section).
    Above,
    /// Nothing: the section is the first, or draws its own hairline.
    None,
}

/// The panel's sections, one under the other, each with a hairline above it. A section that draws nothing takes no
/// room and no hairline. `Clone` so a panel whose sections are drawn by code that can't pass it along can keep it in
/// the context's memory for the frame.
#[derive(Clone, Copy, Debug)]
pub struct Column {
    has_content: bool,
    /// Sections drawn so far: with their name, the identity of each section's `Ui`.
    count: u32,
    /// Room under a section's last row, above the next hairline.
    padding_bottom: f32,
}

impl Column {
    pub fn new(padding_bottom: f32) -> Self {
        Self { has_content: false, count: 0, padding_bottom }
    }

    /// A section under a full-width hairline. `name` identifies it (and says which one overflowed in tests).
    pub fn section<R>(&mut self, ui: &mut Ui, name: &str, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
        self.place(ui, name, Rule::Above, add_contents)
    }

    /// A section that is the first, or that draws its own hairline.
    pub fn bare<R>(&mut self, ui: &mut Ui, name: &str, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
        self.place(ui, name, Rule::None, add_contents)
    }

    fn place<R>(&mut self, ui: &mut Ui, name: &str, rule: Rule, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
        let rule_height = if rule == Rule::Above && self.has_content { 1.0 } else { 0.0 };
        let outer = ui.available_rect_before_wrap();
        let id_salt = (name, self.count);
        self.count += 1;
        let (used, inner) = inset_column_at(ui, outer, rule_height, id_salt, name, add_contents);
        if used <= 0.0 {
            return inner;
        }
        if rule_height > 0.0 {
            let stroke = Stroke::new(1.0, theme::border());
            ui.painter().hline(outer.x_range(), outer.top() + 0.5, stroke);
        }
        ui.allocate_space(vec2(outer.width(), rule_height + used + self.padding_bottom));
        self.has_content = true;
        inner
    }
}

/// Runs `add_contents` in the panel's column and takes the room it used (an empty panel's text).
pub fn inset_column<R>(ui: &mut Ui, name: &str, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    let outer = ui.available_rect_before_wrap();
    let (used, inner) = inset_column_at(ui, outer, 0.0, name, name, add_contents);
    ui.allocate_space(vec2(outer.width(), used.max(0.0)));
    inner
}

/// Lays `add_contents` out in a child `Ui` of `outer`'s width less the insets, `skip` points down, and returns the
/// height it used and what it returned. The child is clipped to `outer` and its size is never reported to `ui`.
fn inset_column_at<R>(
    ui: &mut Ui,
    outer: Rect,
    skip: f32,
    id_salt: impl AsIdSalt,
    name: &str,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> (f32, R) {
    let left = outer.left() + INSET_LEFT;
    let right = (outer.right() - INSET_RIGHT).max(left);
    let column = Rect::from_min_max(pos2(left, outer.top() + skip), pos2(right, outer.bottom()));
    let layout = Layout::top_down(Align::Min);
    let mut child = ui.new_child(UiBuilder::new().id_salt(id_salt).max_rect(column).layout(layout));
    // Only the sides are clipped to `outer`: inside a scroll area `outer`'s bottom is the viewport's height less the
    // scroll offset, so clipping to it cut the sections off more the further the panel was scrolled (fix from
    // `t3/fix-motion-properties-scroll`, ported here where Motion's and Design's panels share the column).
    child.shrink_clip_rect(egui::Rect::from_x_y_ranges(outer.x_range(), child.clip_rect().y_range()));
    child.spacing_mut().item_spacing = vec2(8.0, 4.0);
    let inner = add_contents(&mut child);
    #[cfg(test)]
    overflow::note(ui.ctx(), name, child.min_rect().right() - right);
    #[cfg(test)]
    overflow::note_clip(ui.ctx(), name, child.min_rect(), child.clip_rect());
    #[cfg(not(test))]
    let _ = name;
    let height = child.min_rect().height();
    (if height.is_finite() { height.max(0.0) } else { 0.0 }, inner)
}

/// A section header with any number of icon buttons on the right (kit `PanelSection`: the title, then buttons 24
/// wide, 4 apart, the last one flush with the column's right edge). The first action ends up rightmost. Returns the
/// buttons' responses in the order given. `is_on` paints a button as switched on (a blend mode that isn't normal).
pub fn section_header_with(ui: &mut Ui, title: &str, actions: &[HeaderAction<'_>]) -> Vec<Response> {
    section_header_titled(ui, title, theme::text_primary(), actions)
}

/// [`section_header_with`] with the title in `color` (the component section's name is violet, kit `Props/Component`).
pub fn section_header_titled(
    ui: &mut Ui,
    title: &str,
    color: egui::Color32,
    actions: &[HeaderAction<'_>],
) -> Vec<Response> {
    let title = crate::i18n::tr(title);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), super::SECTION_HEADER_HEIGHT), Sense::hover());
    let painter = ui.painter();
    let text_pos = pos2(rect.left(), rect.center().y);
    painter.text(text_pos, Align2::LEFT_CENTER, title, theme::semibold(theme::UI_SM), color);
    let mut responses = Vec::with_capacity(actions.len());
    let mut right = rect.right();
    for action in actions {
        let center = pos2(right - theme::ICON_BUTTON_SIZE / 2.0, rect.center().y);
        let button_rect = Rect::from_center_size(center, Vec2::splat(theme::ICON_BUTTON_SIZE));
        let mut child = ui.new_child(UiBuilder::new().max_rect(button_rect));
        child.add_enabled_ui(action.is_enabled, |ui| {
            let response = match action.content {
                HeaderContent::Icon(icon) => {
                    super::icon_button(ui, icon, super::IconButtonSize::Small, action.is_on, action.tooltip)
                }
                HeaderContent::Word(word) => word_button(ui, word, action.is_on, action.tooltip),
            };
            responses.push(response);
        });
        right -= theme::ICON_BUTTON_SIZE + HEADER_ACTION_GAP;
    }
    responses
}

/// Gap between a section header's buttons.
const HEADER_ACTION_GAP: f32 = 4.0;
/// Size of the letters of a header button that shows a word (the kit's "fi").
const WORD_BUTTON_TEXT: f32 = theme::UI_XS;

/// What a header button shows.
#[derive(Clone, Copy, Debug)]
enum HeaderContent<'a> {
    Icon(Icon),
    /// Letters in the icon's place, for what Phosphor has no icon for (`fi`, OpenType features).
    Word(&'a str),
}

/// One button of a section header.
#[derive(Clone, Copy, Debug)]
pub struct HeaderAction<'a> {
    content: HeaderContent<'a>,
    pub tooltip: &'a str,
    pub is_on: bool,
    /// A disabled button still shows its tooltip, which says why.
    pub is_enabled: bool,
}

impl<'a> HeaderAction<'a> {
    pub const fn new(icon: Icon, tooltip: &'a str) -> Self {
        Self { content: HeaderContent::Icon(icon), tooltip, is_on: false, is_enabled: true }
    }

    /// A button that shows `word` instead of an icon.
    pub const fn word(word: &'a str, tooltip: &'a str) -> Self {
        Self { content: HeaderContent::Word(word), tooltip, is_on: false, is_enabled: true }
    }

    /// The button painted as switched on.
    pub const fn on(mut self, is_on: bool) -> Self {
        self.is_on = is_on;
        self
    }

    /// The button greyed out and not clickable when `is_enabled` is false.
    pub const fn enabled(mut self, is_enabled: bool) -> Self {
        self.is_enabled = is_enabled;
        self
    }
}

/// A 24 point button with `word` in `icon/default` where an icon button has its icon: the same fill on hover, press
/// and `is_on`, the same focus ring.
fn word_button(ui: &mut Ui, word: &str, is_on: bool, tooltip: &str) -> Response {
    let tooltip = crate::i18n::tr(tooltip);
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(theme::ICON_BUTTON_SIZE), Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), is_on, tooltip));
    if ui.is_rect_visible(rect) {
        let palette = theme::palette();
        let is_enabled = ui.is_enabled();
        let fill = match (is_enabled, is_on) {
            (false, _) => egui::Color32::TRANSPARENT,
            (true, true) => palette.accent,
            (true, false) if response.is_pointer_button_down_on() => palette.bg_pressed,
            (true, false) if response.hovered() => palette.bg_hover,
            (true, false) => egui::Color32::TRANSPARENT,
        };
        ui.painter().rect_filled(rect, theme::RADIUS_SM, fill);
        focus_ring(ui, &response, rect, theme::RADIUS_SM);
        let color = match (is_enabled, is_on) {
            (false, _) => palette.icon_disabled,
            (true, true) => palette.icon_on_accent,
            (true, false) => palette.icon_default,
        };
        let font = theme::medium(WORD_BUTTON_TEXT);
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, word, font, color);
    }
    response.tooltip(tooltip)
}

/// How far the sections of a panel went past their columns while a test ran (points), to fail a test on a row that
/// is too wide.
#[cfg(test)]
pub(crate) mod overflow {
    use eframe::egui;

    fn id() -> egui::Id {
        egui::Id::unique("fc-panel-overflow")
    }

    /// Called by `inset_column_at` while testing: how far a section's content goes past its column.
    pub fn note(ctx: &egui::Context, section: &str, over: f32) {
        ctx.data_mut(|data| data.get_temp_mut_or_default::<Vec<(String, f32)>>(id()).push((section.to_owned(), over)));
    }

    fn clip_id() -> egui::Id {
        egui::Id::unique("fc-panel-section-clips")
    }

    /// Called by `inset_column_at` while testing: where a section's content ended and what it is clipped to.
    pub fn note_clip(ctx: &egui::Context, section: &str, content: egui::Rect, clip: egui::Rect) {
        ctx.data_mut(|data| {
            data.get_temp_mut_or_default::<Vec<(String, egui::Rect, egui::Rect)>>(clip_id()).push((section.to_owned(), content, clip))
        });
    }

    /// The sections drawn since `clear`, in order: name, content rect and clip rect.
    pub fn clips(ctx: &egui::Context) -> Vec<(String, egui::Rect, egui::Rect)> {
        ctx.data(|data| data.get_temp(clip_id())).unwrap_or_default()
    }

    /// Forgets what was noted, before a frame whose sections are checked.
    pub fn clear(ctx: &egui::Context) {
        ctx.data_mut(|data| {
            data.remove::<Vec<(String, f32)>>(id());
            data.remove::<Vec<(String, egui::Rect, egui::Rect)>>(clip_id());
        });
    }

    /// The sections that went past their column in the frames since `clear`.
    pub fn found(ctx: &egui::Context) -> Vec<(String, f32)> {
        let notes: Vec<(String, f32)> = ctx.data(|data| data.get_temp(id())).unwrap_or_default();
        notes.into_iter().filter(|(_, over)| *over > 0.5).collect()
    }
}

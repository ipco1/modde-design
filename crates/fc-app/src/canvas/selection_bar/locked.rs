//! The bar on a locked item: Unlock only (pen `eGS4e` section 6, "Locked note": a lock-simple-open icon and the
//! word "Unlock"). Also the small popover helpers the image, media, line, board card and several-items bars share.

use super::BarTarget;
use super::parts::{self, ButtonState};
use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets::{self, MenuRowKind, TooltipExt};
use eframe::egui::{self, CornerRadius, Rect, Response, Sense, Ui, Vec2, pos2, vec2};
use fc_core::command::Command;
use fc_core::items::{ItemsCommand, ItemsLock};

/// The Unlock button: 8 px inset, a 16 px icon, 6 px, the label, 8 px (pen `BarButton` with a label).
const UNLOCK_INSET: f32 = 8.0;
const UNLOCK_ICON_GAP: f32 = 6.0;
const ICON_SIDE: f32 = 16.0;
/// Width of a popover that lists menu rows (the kit's More menu).
pub(super) const ROWS_WIDTH: f32 = 200.0;

pub(super) fn contents(app: &mut FrankApp, ui: &mut Ui, target: &BarTarget) {
    if unlock_button(ui).clicked() {
        let lock = ItemsLock { board: target.board, items: target.items.clone(), is_locked: false };
        let _ = app.dispatch(Command::Items(ItemsCommand::Lock(lock)));
    }
}

fn unlock_button(ui: &mut Ui) -> Response {
    let font = theme::regular(theme::UI_SM);
    let label = ui.painter().layout_no_wrap("Unlock".to_owned(), font, theme::overlay_text());
    let width = UNLOCK_INSET + ICON_SIDE + UNLOCK_ICON_GAP + label.size().x + UNLOCK_INSET;
    let (rect, response) = ui.allocate_exact_size(vec2(width, parts::BUTTON_SIDE), Sense::click());
    let response = response.tooltip_with_shortcut("Unlock", "Ctrl+Shift+L");
    let fill = if response.is_pointer_button_down_on() {
        Some(theme::overlay_pressed())
    } else if response.hovered() {
        Some(theme::overlay_hover())
    } else {
        None
    };
    if let Some(fill) = fill {
        ui.painter().rect_filled(rect, CornerRadius::same(4), fill);
    }
    let icon = Rect::from_min_size(pos2(rect.left() + UNLOCK_INSET, rect.center().y - ICON_SIDE / 2.0), Vec2::splat(ICON_SIDE));
    icons::paint(ui.painter(), icon, Icon::LockSimpleOpen, theme::overlay_text());
    let text_at = pos2(icon.right() + UNLOCK_ICON_GAP, rect.center().y - label.size().y / 2.0);
    ui.painter().galley(text_at, label, theme::overlay_text());
    response
}

// ---------------------------------------------------------------------------------------------
// Popover helpers shared by this track's bars.
// ponytail: they live here because `parts.rs` belongs to another track; they can move there.

/// A menu button that opens popover `name`; draws the popover with `add` while it is open. Returns the button.
pub(super) fn menu(
    ui: &mut Ui,
    target: &BarTarget,
    name: &'static str,
    icon: Icon,
    tooltip: &str,
    state: ButtonState,
    add: impl FnOnce(&mut Ui),
) -> Response {
    let ctx = ui.ctx().clone();
    let response = parts::menu_button(ui, icon, tooltip, parts::state_for(&ctx, name, state));
    open_on_click(&ctx, name, &response);
    parts::popover(ui, name, &response, target.is_below, add);
    response
}

/// Opens (or closes) popover `name` when its button is clicked.
pub(super) fn open_on_click(ctx: &egui::Context, name: &'static str, response: &Response) {
    if response.clicked() {
        parts::toggle_popover(ctx, name);
    }
}

/// The More button (dots-three) and its menu of rows.
pub(super) fn more(ui: &mut Ui, target: &BarTarget, name: &'static str, add: impl FnOnce(&mut Ui)) {
    let ctx = ui.ctx().clone();
    let response = parts::button(ui, Icon::DotsThree, "More", parts::state_for(&ctx, name, ButtonState::Rest));
    open_on_click(&ctx, name, &response);
    parts::popover(ui, name, &response, target.is_below, |ui| rows(ui, ROWS_WIDTH, add));
}

/// Lays `add`'s rows out as a dark menu, `width` wide.
pub(super) fn rows(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui)) {
    ui.vertical(|ui| {
        ui.set_width(width);
        // `widgets::menu_row` draws the dark menu's row when the surface is `overlay/bg`.
        ui.style_mut().visuals.window_fill = theme::overlay_bg();
        ui.spacing_mut().item_spacing.y = 0.0;
        add(ui);
    });
}

/// One row; true when clicked. Closes the popover on a click.
pub(super) fn row(ui: &mut Ui, label: &str, shortcut: &str) -> bool {
    let response = widgets::menu_row(ui, MenuRowKind::Default, None, label, shortcut);
    picked(ui, response)
}

/// A row that can be disabled; its tooltip says why.
pub(super) fn row_if(ui: &mut Ui, is_enabled: bool, label: &str, why_not: &str) -> bool {
    let response = ui.add_enabled_ui(is_enabled, |ui| widgets::menu_row(ui, MenuRowKind::Default, None, label, "")).inner;
    let response = if is_enabled { response } else { response.tooltip(why_not) };
    picked(ui, response)
}

/// A choice row with a check mark when it is the current one.
pub(super) fn choice_row(ui: &mut Ui, is_current: bool, label: &str) -> bool {
    let kind = if is_current { MenuRowKind::Checked } else { MenuRowKind::Unchecked };
    let response = widgets::menu_row(ui, kind, None, label, "");
    picked(ui, response)
}

/// The red Delete row.
pub(super) fn danger_row(ui: &mut Ui, label: &str, shortcut: &str) -> bool {
    let response = widgets::menu_row(ui, MenuRowKind::Danger, None, label, shortcut);
    picked(ui, response)
}

/// An icon choice inside a popover (line ends, route, align): on when it is the current one. Closes on a click.
pub(super) fn icon_choice(ui: &mut Ui, icon: Icon, tooltip: &str, is_current: bool) -> bool {
    let state = if is_current { ButtonState::On } else { ButtonState::Rest };
    let response = parts::button(ui, icon, tooltip, state);
    picked(ui, response)
}

fn picked(ui: &Ui, response: Response) -> bool {
    let is_clicked = response.clicked();
    if is_clicked {
        parts::close_popover(ui.ctx());
    }
    is_clicked
}

/// The rows every More menu ends with: Lock and Delete (the selection's own, like Ctrl+Shift+L and Del).
pub(super) fn lock_and_delete_rows(app: &mut FrankApp, ui: &mut Ui) {
    widgets::menu_separator(ui);
    if row(ui, "Lock", "Ctrl+Shift+L") {
        crate::clipboard::toggle_lock(app);
    }
    if danger_row(ui, "Delete", "Del") {
        crate::clipboard::delete_selection(app);
    }
}

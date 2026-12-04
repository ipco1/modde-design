//! One row of Settings › Keyboard shortcuts (`Settings/ShortcutRow`, pen `E5iD0L`) in its states: default, hover
//! (with the remove cross, the plus that adds a combination and the reset arrow when its keys were changed),
//! recording, conflict, keys the system keeps, a warning that a panel shortcut covers an app one, and off. The row
//! only answers what was clicked; the page turns it into a preference change.

use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::shortcuts::catalog::Entry;
use crate::shortcuts::chord::{self, Press};
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize, TooltipExt};
use eframe::egui::{
    self, Align, Align2, Id, KeyboardShortcut, Layout, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};

/// The row (pen `Main`): 36 tall, 8 px in from both sides, 12 px between its parts, radius 6 when filled.
const ROW_HEIGHT: f32 = 36.0;
const ROW_PADDING_X: f32 = 8.0;
const ROW_GAP: f32 = 12.0;
/// A key cap (pen `Key`): 20 tall, 6 px padding, 4 px apart, radius 4, an 11 px Medium label.
const KEY_HEIGHT: f32 = 20.0;
const KEY_PADDING_X: f32 = 6.0;
const KEY_GAP: f32 = 4.0;
/// Between two combinations of the same shortcut, around the "or".
// ponytail: the pen shows one combination per row; a second one (After Effects gives some two) reads "A or B".
const CHORD_GAP: f32 = 6.0;
/// The recording box (pen `Keys` in the recording state): 24 tall, 8 px padding, a 6 px red dot 6 px from the hint.
const RECORDING_HEIGHT: f32 = 24.0;
const RECORDING_PADDING_X: f32 = 8.0;
const RECORDING_GAP: f32 = 6.0;
const RECORDING_DOT: f32 = 6.0;
/// The small buttons on a hovered row (pen `Reset`): 24 × 24 with a 16 px icon, 4 px apart.
const RESET_SIZE: f32 = 24.0;
const ROW_BUTTON_GAP: f32 = 4.0;
/// The switch's track width (`widgets::switch`).
const SWITCH_WIDTH: f32 = 28.0;
/// The conflict line under the row (pen `Conflict`): 8 px in from the sides and below, a 14 px warning icon 8 px
/// from the text, small buttons (24 tall).
const CONFLICT_HEIGHT: f32 = 24.0 + 8.0;
const CONFLICT_PADDING: f32 = 8.0;
const CONFLICT_ICON_SIZE: f32 = 14.0;
const CONFLICT_GAP: f32 = 8.0;
/// The warning under a row whose panel shortcut covers an app one: a 14 px icon and one line of text.
const WARNING_HEIGHT: f32 = 24.0;

/// What a row shows.
pub struct RowView<'a> {
    pub entry: &'a Entry,
    /// The keys in use.
    pub keys: &'a [KeyboardShortcut],
    /// The keys it answers when pressed twice in a row ("U U", MO27.1.8).
    pub doubles: &'a [KeyboardShortcut],
    /// How the keys are named on this computer and keyboard (MO27.1.10, MO27.1.11).
    pub look: chord::Look,
    pub is_on: bool,
    /// The user gave it other keys than its defaults.
    pub has_custom_keys: bool,
    pub state: RowState,
    /// A panel shortcut whose keys cover an app or mode one (MO27.1.4): said under the row, the keys still work.
    pub warning: Option<String>,
    /// The row may take one more key combination.
    pub can_add: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum RowState {
    Idle,
    /// Waiting for new keys; `adds` says they join the row's keys instead of replacing them.
    Recording {
        adds: bool,
    },
    /// The keys pressed (`chord`) are another shortcut's.
    Conflict {
        chord: KeyboardShortcut,
        other_name: &'static str,
        can_take: bool,
    },
    /// The keys pressed (`chord`) are kept by the operating system, for `reason`.
    Reserved {
        chord: KeyboardShortcut,
        reason: &'static str,
    },
}

/// What was clicked in a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowAction {
    /// The keys: record new ones (or stop recording).
    Record,
    /// The plus: record one more combination for the shortcut.
    AddKeys,
    /// The cross: leave the shortcut with no keys.
    Remove,
    /// The switch.
    SetOn(bool),
    /// The reset arrow: back to the default keys.
    Reset,
    /// Cancel on a conflict or on keys the system keeps.
    CancelConflict,
    /// "Use for …": take the keys from the other shortcut.
    TakeKeys,
}

/// How a key cap is drawn.
#[derive(Clone, Copy, PartialEq, Eq)]
enum KeyLook {
    Normal,
    /// Red: the keys are taken.
    Conflict,
}

/// Draws the row and answers what was clicked in it this frame.
pub fn show(ui: &mut Ui, view: &RowView<'_>) -> Option<RowAction> {
    let width = ui.available_width();
    let has_refusal = matches!(view.state, RowState::Conflict { .. } | RowState::Reserved { .. });
    let extra_height = match (has_refusal, view.warning.is_some()) {
        (true, _) => CONFLICT_HEIGHT,
        (false, true) => WARNING_HEIGHT,
        (false, false) => 0.0,
    };
    let height = ROW_HEIGHT + extra_height;
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    // Rows scrolled out of the page cost nothing more than their space.
    if !ui.is_rect_visible(rect) {
        return None;
    }
    let main = Rect::from_min_size(rect.min, vec2(width, ROW_HEIGHT));
    let is_recording = matches!(view.state, RowState::Recording { .. });
    let is_hovered = ui.rect_contains_pointer(rect);
    if is_hovered || is_recording {
        ui.painter().rect_filled(rect, theme::RADIUS_MD, theme::bg_hover());
    }
    let mut action = None;
    let switch_rect = Rect::from_min_max(
        pos2(main.right() - ROW_PADDING_X - SWITCH_WIDTH, main.top()),
        pos2(main.right() - ROW_PADDING_X, main.bottom()),
    );
    if view.entry.can_change() && switch(ui, switch_rect, view) {
        action = Some(RowAction::SetOn(!view.is_on));
    }
    let keys_right = switch_rect.left() - ROW_GAP;
    let keys_rect = match view.state {
        RowState::Recording { adds } => paint_recording(ui, keys_right, main.center().y, adds),
        RowState::Conflict { chord, .. } | RowState::Reserved { chord, .. } => {
            let press = Press { chord, is_double: false };
            paint_chords(ui, &[press], None, view.look, keys_right, main.center().y, KeyLook::Conflict)
        }
        RowState::Idle => {
            let typed = view.entry.typed.filter(|_| !view.has_custom_keys && !view.keys.is_empty());
            let singles = view.keys.iter().map(|chord| Press { chord: *chord, is_double: false });
            let doubles = view.doubles.iter().map(|chord| Press { chord: *chord, is_double: true });
            let presses: Vec<Press> = singles.chain(doubles).collect();
            paint_chords(ui, &presses, typed, view.look, keys_right, main.center().y, KeyLook::Normal)
        }
    };
    if view.entry.can_change() && keys_button(ui, keys_rect, view) {
        action = Some(RowAction::Record);
    }
    let mut label_right = keys_rect.left() - ROW_GAP;
    let is_idle = matches!(view.state, RowState::Idle);
    if view.entry.can_change() && is_hovered && is_idle {
        // From the keys outwards: the reset arrow keeps the place it always had.
        let buttons = [
            (RowAction::Reset, Icon::ArrowCounterClockwise, "Back to the default keys", view.has_custom_keys),
            (RowAction::AddKeys, Icon::Plus, "Add another key combination", view.can_add),
            (RowAction::Remove, Icon::X, "Remove the keys", !view.keys.is_empty() || !view.doubles.is_empty()),
        ];
        for (button_action, icon, tooltip, is_shown) in buttons {
            if !is_shown {
                continue;
            }
            let center = pos2(label_right - RESET_SIZE / 2.0, main.center().y);
            let button_rect = Rect::from_center_size(center, egui::Vec2::splat(RESET_SIZE));
            if row_button(ui, button_rect, (view.entry.id, tooltip), icon, tooltip) {
                action = Some(button_action);
            }
            label_right = button_rect.left() - ROW_BUTTON_GAP;
        }
        label_right -= ROW_GAP - ROW_BUTTON_GAP;
    }
    paint_label(ui, main, label_right, view);
    let line = Rect::from_min_max(pos2(rect.left(), main.bottom()), rect.max);
    match view.state {
        RowState::Conflict { chord, other_name, can_take } => {
            let message = conflict_message(&chord, other_name, can_take);
            if let Some(answer) = conflict_line(ui, line, &message, tr(view.entry.name), can_take) {
                action = Some(answer);
            }
        }
        RowState::Reserved { chord, reason } => {
            let message = format!("{} is kept by the operating system, which {reason}.", chord::label(&chord));
            if let Some(answer) = conflict_line(ui, line, &message, tr(view.entry.name), false) {
                action = Some(answer);
            }
        }
        RowState::Recording { .. } | RowState::Idle => {
            if let Some(warning) = &view.warning {
                warning_line(ui, line, warning);
            }
        }
    }
    action
}

/// The row's switch. Returns whether it was flipped.
fn switch(ui: &mut Ui, rect: Rect, view: &RowView<'_>) -> bool {
    let builder = egui::UiBuilder::new()
        .max_rect(rect)
        .id_salt(("fc-shortcut-switch", view.entry.id))
        .layout(Layout::left_to_right(Align::Center));
    let mut switch_ui = ui.new_child(builder);
    let mut is_on = view.is_on;
    widgets::switch(&mut switch_ui, &mut is_on, "").changed()
}

/// The keys as a button: a click records new ones. Returns whether it was clicked.
fn keys_button(ui: &mut Ui, rect: Rect, view: &RowView<'_>) -> bool {
    let response = ui.interact(rect, Id::unique(("fc-shortcut-keys", view.entry.id)), Sense::click());
    // ponytail: the pen gives the keys no tooltip; this says that a click changes them.
    let hint = match view.state {
        RowState::Recording { .. } => "Press the new keys, or Esc to cancel",
        RowState::Idle | RowState::Conflict { .. } | RowState::Reserved { .. } => "Click to change the keys",
    };
    response.on_hover_cursor(egui::CursorIcon::PointingHand).tooltip(hint).clicked()
}

/// One of the small buttons on a hovered row (remove, add, reset). Returns whether it was clicked.
fn row_button(ui: &mut Ui, rect: Rect, id: (&str, &str), icon: Icon, tooltip: &str) -> bool {
    let response = ui.interact(rect, Id::unique(("fc-shortcut-row-button", id)), Sense::click());
    let painter = ui.painter();
    if response.hovered() {
        painter.rect_filled(rect, theme::RADIUS_SM, theme::bg_hover());
    }
    let icon_rect = Rect::from_center_size(rect.center(), egui::Vec2::splat(theme::ICON_SIZE));
    icons::paint(painter, icon_rect, icon, theme::icon_secondary());
    // ponytail: the pen's reset has no tooltip; an icon alone needs a name, and so do the remove and add buttons.
    response.tooltip(tooltip).clicked()
}

/// The action's name, 8 px in, clipped before the keys; grey while the shortcut is off.
fn paint_label(ui: &Ui, main: Rect, right: f32, view: &RowView<'_>) {
    let color = if view.is_on { theme::text_primary() } else { theme::text_tertiary() };
    let font = theme::medium(theme::UI_SM);
    let left = main.left() + ROW_PADDING_X;
    let clip = Rect::from_min_max(pos2(left, main.top()), pos2(right.max(left), main.bottom()));
    let position = pos2(left, main.center().y);
    ui.painter().with_clip_rect(clip).text(position, Align2::LEFT_CENTER, tr(view.entry.name), font, color);
}

/// Draws `chords` as key caps ending at `right`, centred on `center_y`; "No keys" when there are none. `typed`
/// replaces the first combination's caps. Returns the rect they cover.
fn paint_chords(
    ui: &Ui,
    chords: &[Press],
    typed: Option<&str>,
    names: chord::Look,
    right: f32,
    center_y: f32,
    look: KeyLook,
) -> Rect {
    let painter = ui.painter();
    let cap_font = theme::medium(theme::UI_XS);
    let between_font = theme::regular(theme::UI_XS);
    if chords.is_empty() {
        // ponytail: a shortcut left with no keys reads "No keys" (not in the pen).
        let galley = painter.layout_no_wrap("No keys".to_owned(), between_font, theme::text_secondary());
        let rect = Rect::from_min_size(
            pos2(right - galley.size().x, center_y - KEY_HEIGHT / 2.0),
            vec2(galley.size().x, KEY_HEIGHT),
        );
        let text_top = center_y - galley.size().y / 2.0;
        painter.galley(pos2(rect.left(), text_top), galley, theme::text_secondary());
        return rect;
    }
    let (text_color, stroke_color) = match look {
        KeyLook::Normal => (theme::text_primary(), theme::border()),
        KeyLook::Conflict => (theme::danger(), theme::danger()),
    };
    // Lay everything out first, then paint from the left edge the total width gives.
    let mut parts = Vec::new();
    for (index, press) in chords.iter().enumerate() {
        if index > 0 {
            let galley = painter.layout_no_wrap("or".to_owned(), between_font.clone(), theme::text_secondary());
            parts.push((galley, false));
        }
        // A typed character (`*`) is one cap that reads as the character, not as the keys that make it.
        let caps = match (typed, index) {
            (Some(text), 0) => vec![text],
            _ => chord::display_caps(&press.chord, names),
        };
        for cap in caps {
            parts.push((painter.layout_no_wrap(cap.to_owned(), cap_font.clone(), text_color), true));
        }
        if press.is_double {
            // ponytail: the pen draws one combination; a double press (UU) reads as the keys and "twice".
            let galley = painter.layout_no_wrap("twice".to_owned(), between_font.clone(), theme::text_secondary());
            parts.push((galley, false));
        }
    }
    let part_width = |(galley, is_cap): &(std::sync::Arc<egui::Galley>, bool)| {
        if *is_cap { galley.size().x + 2.0 * KEY_PADDING_X } else { galley.size().x }
    };
    let gap_after = |index: usize| {
        let is_cap = parts[index].1;
        let next_is_cap = parts.get(index + 1).is_some_and(|(_, is_cap)| *is_cap);
        if is_cap && next_is_cap { KEY_GAP } else { CHORD_GAP }
    };
    let total = parts.iter().map(part_width).sum::<f32>() + (0..parts.len() - 1).map(gap_after).sum::<f32>();
    let rect = Rect::from_min_size(pos2(right - total, center_y - KEY_HEIGHT / 2.0), vec2(total, KEY_HEIGHT));
    let mut x = rect.left();
    for (index, part) in parts.iter().enumerate() {
        let (galley, is_cap) = part;
        let width = part_width(part);
        let part_rect = Rect::from_min_size(pos2(x, rect.top()), vec2(width, KEY_HEIGHT));
        if *is_cap {
            painter.rect_filled(part_rect, theme::RADIUS_SM, theme::bg_input());
            let stroke = Stroke::new(1.0, stroke_color);
            painter.rect_stroke(part_rect, theme::RADIUS_SM, stroke, StrokeKind::Inside);
        }
        let color = if *is_cap { text_color } else { theme::text_secondary() };
        let text_pos = Align2::CENTER_CENTER.align_size_within_rect(galley.size(), part_rect).min;
        painter.galley(text_pos, galley.clone(), color);
        if index + 1 < parts.len() {
            x += width + gap_after(index);
        }
    }
    rect
}

/// The recording box: a red dot and "Press the new keys…", in an accent outline. Returns its rect.
fn paint_recording(ui: &Ui, right: f32, center_y: f32, adds: bool) -> Rect {
    let painter = ui.painter();
    let hint = if adds { "Press the extra keys…" } else { "Press the new keys…" }.to_owned();
    let galley = painter.layout_no_wrap(hint, theme::regular(theme::UI_XS), theme::text_secondary());
    let width = RECORDING_PADDING_X + RECORDING_DOT + RECORDING_GAP + galley.size().x + RECORDING_PADDING_X;
    let top_left = pos2(right - width, center_y - RECORDING_HEIGHT / 2.0);
    let rect = Rect::from_min_size(top_left, vec2(width, RECORDING_HEIGHT));
    painter.rect_filled(rect, theme::RADIUS_SM, theme::bg_input());
    painter.rect_stroke(rect, theme::RADIUS_SM, Stroke::new(1.0, theme::accent()), StrokeKind::Inside);
    let dot_center = pos2(rect.left() + RECORDING_PADDING_X + RECORDING_DOT / 2.0, center_y);
    painter.circle_filled(dot_center, RECORDING_DOT / 2.0, theme::danger());
    let text_pos = pos2(dot_center.x + RECORDING_DOT / 2.0 + RECORDING_GAP, center_y - galley.size().y / 2.0);
    painter.galley(text_pos, galley, theme::text_secondary());
    rect
}

/// "Ctrl+C is already used by Copy." (and, for keys that can't move, that they can't).
fn conflict_message(chord: &KeyboardShortcut, other_name: &str, can_take: bool) -> String {
    let keys = chord::label(chord);
    if can_take {
        format!("{keys} is already used by {other_name}.")
    } else {
        // ponytail: the pen only shows keys that can move; Copy, Cut and Paste can't.
        format!("{keys} is already used by {other_name}, which can't change.")
    }
}

/// The line under a row in conflict: the warning, Cancel and "Use for <name>". Returns the answer.
fn conflict_line(ui: &mut Ui, line: Rect, message: &str, name: &str, can_take: bool) -> Option<RowAction> {
    let inner = Rect::from_min_max(
        pos2(line.left() + CONFLICT_PADDING, line.top()),
        pos2(line.right() - CONFLICT_PADDING, line.bottom() - CONFLICT_PADDING),
    );
    let center_y = inner.center().y;
    let icon_rect = Rect::from_min_size(
        pos2(inner.left(), center_y - CONFLICT_ICON_SIZE / 2.0),
        egui::Vec2::splat(CONFLICT_ICON_SIZE),
    );
    icons::paint(ui.painter(), icon_rect, Icon::Warning, theme::danger());
    let builder = egui::UiBuilder::new().max_rect(inner).layout(Layout::right_to_left(Align::Center));
    let mut buttons = ui.new_child(builder);
    buttons.spacing_mut().item_spacing.x = CONFLICT_GAP;
    let mut answer = None;
    if can_take {
        let take_label = format!("Use for {name}");
        if widgets::button(&mut buttons, ButtonKind::Primary, ButtonSize::Small, None, &take_label).clicked() {
            answer = Some(RowAction::TakeKeys);
        }
    }
    if widgets::button(&mut buttons, ButtonKind::Secondary, ButtonSize::Small, None, "Cancel").clicked() {
        answer = Some(RowAction::CancelConflict);
    }
    let text_left = icon_rect.right() + CONFLICT_GAP;
    let text_right = buttons.min_rect().left() - CONFLICT_GAP;
    let clip = Rect::from_min_max(pos2(text_left, inner.top()), pos2(text_right.max(text_left), inner.bottom()));
    let font = theme::regular(theme::UI_XS);
    let position = pos2(text_left, center_y);
    ui.painter().with_clip_rect(clip).text(position, Align2::LEFT_CENTER, message, font, theme::danger());
    answer
}

/// The warning under a row: a panel shortcut covers an app or mode one. The icon is the warning colour; the text
/// stays grey, which the warning colour couldn't be at 4.5:1.
fn warning_line(ui: &mut Ui, line: Rect, message: &str) {
    let inner = Rect::from_min_max(
        pos2(line.left() + CONFLICT_PADDING, line.top()),
        pos2(line.right() - CONFLICT_PADDING, line.bottom()),
    );
    let center_y = inner.center().y;
    let icon_rect = Rect::from_min_size(
        pos2(inner.left(), center_y - CONFLICT_ICON_SIZE / 2.0),
        egui::Vec2::splat(CONFLICT_ICON_SIZE),
    );
    icons::paint(ui.painter(), icon_rect, Icon::Warning, theme::warning());
    let text_left = icon_rect.right() + CONFLICT_GAP;
    let clip = Rect::from_min_max(pos2(text_left, inner.top()), inner.max);
    let font = theme::regular(theme::UI_XS);
    ui.painter().with_clip_rect(clip).text(
        pos2(text_left, center_y),
        Align2::LEFT_CENTER,
        message,
        font,
        theme::text_secondary(),
    );
}

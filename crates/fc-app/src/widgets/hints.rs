//! Kit tooltips (`Tooltip`: `bg/tooltip`, white text, an optional shortcut in grey) and shortcut keys
//! (`ShortcutKey`: one bordered key per part, `Ctrl` `Shift` `K`).
//!
//! egui's own `on_hover_text` draws a light popup; [`TooltipExt::tooltip`] draws the kit's dark one. It shows for a
//! disabled widget too, so a "Soon" control can say why it is off.

use crate::i18n::tr;
use crate::theme;
use eframe::egui::{self, Align2, Response, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

/// Height of a shortcut key (`ShortcutKey`).
const KEY_HEIGHT: f32 = 18.0;
/// Text inset left and right inside a key.
const KEY_PADDING_X: f32 = 4.0;
/// Gap between keys of one shortcut.
const KEY_GAP: f32 = 4.0;
/// Tooltip padding: 8 left and right, 4 above and below (24 tall with 12 px text).
const TOOLTIP_PADDING_X: i8 = 8;
const TOOLTIP_PADDING_Y: i8 = 4;
/// Widest line of a tooltip's hint before it wraps.
const TOOLTIP_HINT_WIDTH: f32 = 240.0;
/// Gap between a tooltip's label and its shortcut.
const TOOLTIP_SHORTCUT_GAP: f32 = 8.0;

/// Kit tooltips on any widget's response. Use these instead of `on_hover_text` in chrome.
pub trait TooltipExt: Sized {
    /// Shows `text` in the kit's dark tooltip while the widget is hovered, enabled or not.
    fn tooltip(self, text: &str) -> Self;
    /// Shows `text` and, after it in grey, the `shortcut` (`"Ctrl+K"`, `"V"`): `Select  V`.
    fn tooltip_with_shortcut(self, text: &str, shortcut: &str) -> Self;
    /// Shows `text`, the `shortcut` after it (empty for none) and a grey `hint` under both, wrapped at 240 px (the
    /// toolbar's tools: "Note  N" over what the tool does).
    fn tooltip_with_hint(self, text: &str, shortcut: &str, hint: &str) -> Self;
    /// Shows what `add_contents` draws in the kit's dark tooltip, for content that isn't one line (a list of
    /// names). Labels take the tooltip's text colour.
    fn tooltip_ui(self, add_contents: impl FnOnce(&mut Ui)) -> Self;
    /// Shows `text` in the kit's tooltip only while the widget is disabled: why it is off ("This board is open").
    fn tooltip_when_disabled(self, text: &str) -> Self;
}

impl TooltipExt for Response {
    fn tooltip(self, text: &str) -> Self {
        show_tooltip(&self, text, "", "");
        self
    }

    fn tooltip_with_shortcut(self, text: &str, shortcut: &str) -> Self {
        show_tooltip(&self, text, shortcut, "");
        self
    }

    fn tooltip_with_hint(self, text: &str, shortcut: &str, hint: &str) -> Self {
        show_tooltip(&self, text, shortcut, hint);
        self
    }

    fn tooltip_when_disabled(self, text: &str) -> Self {
        if !self.enabled() {
            show_tooltip(&self, text, "", "");
        }
        self
    }

    fn tooltip_ui(self, add_contents: impl FnOnce(&mut Ui)) -> Self {
        kit_tooltip(&self).show(|ui| {
            ui.visuals_mut().override_text_color = Some(theme::palette().text_on_tooltip);
            ui.style_mut().override_font_id = Some(theme::regular(theme::UI_SM));
            add_contents(ui);
        });
        self
    }
}

/// egui's tooltip for `response`, enabled or not, in the kit's frame.
fn kit_tooltip(response: &Response) -> egui::Tooltip<'_> {
    let mut tooltip = if response.enabled() {
        egui::Tooltip::for_enabled(response)
    } else {
        egui::Tooltip::for_disabled(response)
    };
    tooltip.popup = tooltip.popup.frame(tooltip_frame());
    tooltip
}

/// The tooltip frame: `bg/tooltip` (dark in both themes), `radius/sm`, `shadow/sm`.
pub fn tooltip_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::palette().bg_tooltip)
        .corner_radius(theme::RADIUS_SM)
        .shadow(theme::shadow_sm())
        .inner_margin(egui::Margin::symmetric(TOOLTIP_PADDING_X, TOOLTIP_PADDING_Y))
}

fn show_tooltip(response: &Response, text: &str, shortcut: &str, hint: &str) {
    if text.is_empty() {
        return;
    }
    let (text, hint) = (tr(text), tr(hint));
    describe_for_accessibility(response, text);
    kit_tooltip(response).show(|ui| {
        let palette = theme::palette();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = TOOLTIP_SHORTCUT_GAP;
            let label = egui::RichText::new(text).font(theme::medium(theme::UI_SM)).color(palette.text_on_tooltip);
            ui.add(egui::Label::new(label).wrap_mode(egui::TextWrapMode::Extend));
            if !shortcut.is_empty() {
                let keys = egui::RichText::new(shortcut)
                    .font(theme::regular(theme::UI_SM))
                    .color(palette.text_on_tooltip_secondary);
                ui.add(egui::Label::new(keys).wrap_mode(egui::TextWrapMode::Extend));
            }
        });
        if !hint.is_empty() {
            ui.set_max_width(TOOLTIP_HINT_WIDTH);
            let font = theme::regular(theme::UI_SM);
            let hint = egui::RichText::new(hint).font(font).color(palette.text_on_tooltip_secondary);
            ui.add(egui::Label::new(hint).wrap());
        }
    });
}

/// Shows `text` in the kit's tooltip at the pointer, for something painted without a widget of its own (the reason
/// a card can't show its picture). `layer` is the layer it is painted in and `id` names the tooltip. Call it only
/// while that thing is hovered: the tooltip stays open for as long as it is called.
pub fn tooltip_at_pointer(ctx: &egui::Context, layer: egui::LayerId, id: egui::Id, text: &str) {
    if text.is_empty() {
        return;
    }
    let mut tooltip = egui::Tooltip::always_open(ctx.clone(), layer, id, egui::PopupAnchor::Pointer);
    tooltip.popup = tooltip.popup.frame(tooltip_frame());
    tooltip.show(|ui| {
        ui.set_max_width(TOOLTIP_HINT_WIDTH);
        let label = egui::RichText::new(text)
            .font(theme::regular(theme::UI_SM))
            .color(theme::palette().text_on_tooltip);
        ui.add(egui::Label::new(label).wrap());
    });
}

/// Gives the widget the tooltip as its accessible description, and as its name when it has none (an icon-only
/// button), as egui's `on_hover_text` does.
fn describe_for_accessibility(response: &Response, text: &str) {
    if !response.ctx.has_accesskit_node(response.id) {
        return;
    }
    response.ctx.accesskit_node_builder(response.id, |node| {
        if node.description().is_none() {
            node.set_description(text);
        }
        if node.role() != egui::Role::Label && node.labelled_by().is_empty() && node.label().is_none_or(str::is_empty)
        {
            node.set_label(text);
        }
    });
}

/// The keys of a shortcut, one bordered key each (`ShortcutKey`): `"Ctrl+Shift+K"` is `Ctrl` `Shift` `K`.
pub fn shortcut_keys(ui: &mut Ui, shortcut: &str) -> Response {
    let palette = theme::palette();
    let font = theme::regular(theme::UI_XS);
    let galleys: Vec<_> = split_shortcut(shortcut)
        .into_iter()
        .map(|key| ui.painter().layout_no_wrap(key.to_owned(), font.clone(), palette.text_secondary))
        .collect();
    let key_widths: Vec<f32> =
        galleys.iter().map(|galley| (galley.size().x + KEY_PADDING_X * 2.0).max(KEY_HEIGHT)).collect();
    let gaps = KEY_GAP * galleys.len().saturating_sub(1) as f32;
    let width = key_widths.iter().sum::<f32>() + gaps;
    let (rect, response) = ui.allocate_exact_size(vec2(width, KEY_HEIGHT), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let painter = ui.painter();
    let mut x = rect.left();
    for (galley, key_width) in galleys.into_iter().zip(key_widths) {
        let key = egui::Rect::from_min_size(pos2(x, rect.top()), vec2(key_width, KEY_HEIGHT));
        painter.rect_filled(key, theme::RADIUS_SM, palette.bg_panel);
        painter.rect_stroke(key, theme::RADIUS_SM, Stroke::new(1.0, palette.border_default), StrokeKind::Inside);
        let text_pos = Align2::CENTER_CENTER.align_size_within_rect(galley.size(), key).min;
        painter.galley(text_pos, galley, palette.text_secondary);
        x += key_width + KEY_GAP;
    }
    response
}

/// The keys of `"Ctrl+Shift+K"`. A `+` key itself survives: `"Ctrl++"` is `Ctrl` `+`.
fn split_shortcut(shortcut: &str) -> Vec<&str> {
    let mut keys = Vec::new();
    let mut rest = shortcut.trim();
    while !rest.is_empty() {
        // The first character is always part of the key, so a key named `+` isn't taken for a separator.
        let first_len = rest.chars().next().map_or(0, char::len_utf8);
        let end = rest[first_len..].find('+').map_or(rest.len(), |index| index + first_len);
        keys.push(&rest[..end]);
        rest = rest[end..].strip_prefix('+').unwrap_or("");
    }
    keys
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shortcut_splits_into_its_keys_and_a_plus_key_survives() {
        assert_eq!(split_shortcut("Ctrl+Shift+K"), vec!["Ctrl", "Shift", "K"]);
        assert_eq!(split_shortcut("V"), vec!["V"]);
        assert_eq!(split_shortcut("Ctrl++"), vec!["Ctrl", "+"]);
        assert_eq!(split_shortcut("Alt+←"), vec!["Alt", "←"]);
        assert_eq!(split_shortcut("↑+Shift"), vec!["↑", "Shift"]);
        assert!(split_shortcut("").is_empty());
    }
}

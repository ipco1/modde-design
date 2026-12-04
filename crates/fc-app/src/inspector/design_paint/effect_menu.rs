//! The effect menu (kit D7 `Popover/EffectMenu`): the menu the Effects title's "+" opens. Dark in both themes like
//! every menu, 248 px wide, 4 px padding, one 24 px row per effect with its icon, then the layer's 3D settings with
//! the Beta badge (`projection.rs`), a check on the ones the layer already has.
//!
//! The kit lists nine entries. Drop shadow, Inner shadow, Layer blur and Background blur have a model and a
//! renderer; Noise, Texture and Glass have neither (`EffectKind` has no such kinds and nothing draws them), so they
//! are not offered rather than offered and ignored.

use super::projection;
use crate::icons::Icon;
use crate::widgets::{self, MenuRowKind};
use eframe::egui::{self, RectAlign};
use fc_core::paint::{Effect, EffectKind, Shadow};
use fc_core::{BoardId, Command, Item};

/// The menu's width (`Popover/EffectMenu`), padding included.
pub(super) const MENU_WIDTH: f32 = 248.0;

/// What the user can add from the menu besides the 3D settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum EffectChoice {
    DropShadow,
    InnerShadow,
    LayerBlur,
    BackgroundBlur,
}

impl EffectChoice {
    /// In the order the kit lists them.
    pub(super) const ALL: [EffectChoice; 4] =
        [EffectChoice::DropShadow, EffectChoice::InnerShadow, EffectChoice::LayerBlur, EffectChoice::BackgroundBlur];

    pub(super) fn label(self) -> &'static str {
        match self {
            EffectChoice::DropShadow => "Drop shadow",
            EffectChoice::InnerShadow => "Inner shadow",
            EffectChoice::LayerBlur => "Layer blur",
            EffectChoice::BackgroundBlur => "Background blur",
        }
    }

    pub(super) fn icon(self) -> Icon {
        match self {
            EffectChoice::DropShadow => Icon::Copy,
            EffectChoice::InnerShadow => Icon::Square,
            EffectChoice::LayerBlur => Icon::CircleDashed,
            EffectChoice::BackgroundBlur => Icon::Selection,
        }
    }

    /// The effect a click adds, with the values Figma starts with.
    pub(super) fn new_effect(self) -> Effect {
        let kind = match self {
            EffectChoice::DropShadow => EffectKind::DropShadow(Shadow::new_drop()),
            EffectChoice::InnerShadow => EffectKind::InnerShadow(Shadow::new_drop()),
            EffectChoice::LayerBlur => EffectKind::LayerBlur { radius: super::NEW_BLUR },
            EffectChoice::BackgroundBlur => EffectKind::BackgroundBlur { radius: super::NEW_BLUR },
        };
        Effect { kind, is_visible: true }
    }

    pub(super) fn of(kind: &EffectKind) -> EffectChoice {
        match kind {
            EffectKind::DropShadow(_) => EffectChoice::DropShadow,
            EffectKind::InnerShadow(_) => EffectChoice::InnerShadow,
            EffectKind::LayerBlur { .. } => EffectChoice::LayerBlur,
            EffectKind::BackgroundBlur { .. } => EffectChoice::BackgroundBlur,
        }
    }
}

/// Opens the menu under `button` and returns the effect the user clicked. A click on a 3D row sends its command
/// through `commands`. `can_add_effects` is false for a layer that only takes 3D.
pub(super) fn show(
    button: &egui::Response,
    item: &Item,
    (board, owns_depth, can_add_effects): (BoardId, bool, bool),
    commands: &mut Vec<Command>,
) -> Option<EffectChoice> {
    let mut chosen = None;
    egui::Popup::menu(button)
        .frame(widgets::overlay::compact_menu_frame())
        .style(widgets::overlay::menu_style())
        .width(MENU_WIDTH)
        .align(RectAlign::BOTTOM_END)
        .show(|ui| {
            ui.set_width(MENU_WIDTH - 2.0 * f32::from(widgets::overlay::COMPACT_MENU_PADDING));
            ui.spacing_mut().item_spacing.y = 0.0;
            if can_add_effects {
                for choice in EffectChoice::ALL {
                    let row = widgets::overlay::icon_row(ui, MenuRowKind::Unchecked, choice.icon(), choice.label(), None);
                    if row.clicked() {
                        chosen = Some(choice);
                        ui.close();
                    }
                }
            }
            projection::add_choices(ui, item, board, owns_depth, commands);
        });
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::overlay;

    #[test]
    fn the_menu_lists_the_effects_the_model_draws_in_the_kits_order() {
        let labels: Vec<_> = EffectChoice::ALL.iter().map(|choice| choice.label()).collect();
        assert_eq!(labels, ["Drop shadow", "Inner shadow", "Layer blur", "Background blur"]);
    }

    #[test]
    fn every_choice_adds_the_effect_it_names_and_each_effect_reads_back_as_its_choice() {
        for choice in EffectChoice::ALL {
            let effect = choice.new_effect();
            assert!(effect.is_visible);
            assert_eq!(EffectChoice::of(&effect.kind), choice);
        }
    }

    #[test]
    fn the_effects_have_four_different_icons() {
        let mut icons: Vec<_> = EffectChoice::ALL.iter().map(|choice| choice.icon().slug()).collect();
        icons.sort_unstable();
        icons.dedup();
        assert_eq!(icons.len(), EffectChoice::ALL.len());
    }

    #[test]
    fn the_menu_is_dark_in_both_themes_with_the_kits_frame() {
        let frame = overlay::compact_menu_frame();
        assert_eq!(frame.fill, crate::theme::overlay_bg());
        assert_eq!(frame.corner_radius, egui::CornerRadius::same(crate::theme::RADIUS_LG));
        assert_eq!(frame.inner_margin, egui::Margin::same(overlay::COMPACT_MENU_PADDING));
        let ctx = egui::Context::default();
        let mut is_dark = false;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            overlay::menu_style().apply(ui.style_mut());
            is_dark = overlay::is_dark_menu(ui);
        });
        output.textures_delta.clear(); // no renderer in tests
        assert!(is_dark);
    }

    #[test]
    fn a_row_is_24_tall_and_a_beta_badge_does_not_widen_it() {
        let ctx = egui::Context::default();
        let mut heights = Vec::new();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            // The check column makes egui run the pass twice; only the last pass counts.
            heights.clear();
            overlay::menu_style().apply(ui.style_mut());
            ui.set_width(MENU_WIDTH - 8.0);
            let plain = overlay::icon_row(ui, MenuRowKind::Unchecked, Icon::Copy, "Drop shadow", None);
            let beta = overlay::icon_row(ui, MenuRowKind::Checked, Icon::Cube, "3D transform", Some("Beta"));
            heights.extend([plain.rect.height(), beta.rect.height()]);
            assert_eq!(plain.rect.width(), beta.rect.width());
        });
        output.textures_delta.clear(); // no renderer in tests
        assert_eq!(heights, [24.0, 24.0]);
    }
}

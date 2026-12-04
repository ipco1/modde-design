//! The bar on several items (X-05, pen `Bar/Several`): Colour (mixed) | Align, Distribute, Layout | Wrap in wall |
//! More. Arranging emits the context menu's `Command::Arrange` (`arrange_menu.rs`, MCP `arrange_*`); the colour is
//! one `ItemStyle` fill per coloured item (MCP `item_style`).

use super::BarTarget;
use super::locked::{self, icon_choice, lock_and_delete_rows, row, row_if};
use super::parts::{self, ButtonState};
use crate::app::FrankApp;
use crate::canvas::arrange_menu::{self, ALIGN_CHOICES, DISTRIBUTE_CHOICES, LAYOUT_CHOICES, Targets};
use crate::canvas::image_menu;
use crate::color_picker;
use crate::icons::Icon;
use crate::theme;
use eframe::egui::Ui;
use fc_core::color::ColorRef;
use fc_core::color::palette::{PALETTE, PaletteColor, Theme};
use fc_core::command::{self, Command};
use fc_core::{Id, ItemKind, Rgba};

/// The Layout list (pen `Pop/Layout`: 140 px; the app's longer labels need more).
const LAYOUT_LIST_WIDTH: f32 = 240.0;

pub(super) fn contents(app: &mut FrankApp, ui: &mut Ui, target: &BarTarget) {
    let board = target.board;
    let targets = Targets::of(app);
    let mut commands: Vec<Command> = Vec::new();

    color_menu(app, ui, target, &mut commands);
    parts::divider(ui);
    let state = |is_enabled: bool| if is_enabled { ButtonState::Rest } else { ButtonState::Disabled };
    let align_tip = if targets.can_line_up() { "Align" } else { "Select two unlocked items to align them" };
    locked::menu(ui, target, "several_align", Icon::AlignLeft, align_tip, state(targets.can_line_up()), |ui| {
        ui.horizontal(|ui| {
            for align in &ALIGN_CHOICES {
                if icon_choice(ui, align.icon, align.label, false) {
                    commands.push(Command::Arrange(targets.align(board, align.value)));
                }
            }
        });
    });
    let distribute_tip =
        if targets.can_distribute() { "Distribute" } else { "Select three unlocked items to distribute them" };
    let distribute_state = state(targets.can_distribute());
    locked::menu(ui, target, "several_distribute", Icon::ArrowsOutLineHorizontal, distribute_tip, distribute_state, |ui| {
        ui.horizontal(|ui| {
            for distribute in &DISTRIBUTE_CHOICES {
                if icon_choice(ui, distribute.icon, distribute.label, false) {
                    commands.push(Command::Arrange(targets.distribute(board, distribute.value)));
                }
            }
        });
    });
    let settings = arrange_menu::layout_settings(ui.ctx());
    let layout_tip = if targets.can_line_up() { "Layout" } else { "Select two unlocked items to lay them out" };
    locked::menu(ui, target, "several_layout", Icon::GridFour, layout_tip, state(targets.can_line_up()), |ui| {
        locked::rows(ui, LAYOUT_LIST_WIDTH, |ui| {
            for layout in &LAYOUT_CHOICES {
                if row(ui, layout.label, "") {
                    commands.push(Command::Arrange(targets.layout(board, layout.value, settings)));
                }
            }
        });
    });
    parts::divider(ui);
    let wrap_tip = if targets.can_wrap() { "Wrap in wall" } else { "Walls and locked items don't go into a wall" };
    if parts::button(ui, Icon::SelectionPlus, wrap_tip, state(targets.can_wrap())).clicked() {
        arrange_menu::wrap(app, &targets);
    }
    parts::divider(ui);
    locked::more(ui, target, "several_more", |ui| {
        if row_if(ui, targets.can_swap(), "Swap", "Select two unlocked items to swap them") {
            commands.push(Command::Arrange(targets.swap(board)));
        }
        if image_menu::can_stack(app) && row(ui, "Stack images", "") {
            image_menu::stack_selection(app);
        }
        lock_and_delete_rows(app, ui);
    });
    for command in commands {
        crate::canvas::emit(app, command);
    }
}

/// Colour: the fill of the selected notes and shapes. A selection whose fills differ shows the mixed swatch;
/// one with nothing to colour shows the button disabled.
fn color_menu(app: &FrankApp, ui: &mut Ui, target: &BarTarget, commands: &mut Vec<Command>) {
    let name = "several_color";
    let ctx = ui.ctx().clone();
    let colored = colored_items(app, &target.items);
    let fills: Vec<Rgba> = colored.iter().map(|(_, fill)| *fill).collect();
    let shared = shared_fill(&fills);
    let state = match (fills.is_empty(), shared) {
        (true, _) => ButtonState::Disabled,
        (false, None) => ButtonState::Mixed,
        (false, Some(_)) => ButtonState::Rest,
    };
    let tooltip = if fills.is_empty() { "Only notes and shapes take a colour" } else { "Colour" };
    let swatch = shared.map(|fill| theme::color(fill, 1.0));
    let response = parts::color(ui, swatch, tooltip, parts::state_for(&ctx, name, state));
    locked::open_on_click(&ctx, name, &response);
    let project = app.ws.project_info(target.board);
    parts::popover(ui, name, &response, target.is_below, |ui| {
        let mut color = shared.map_or(ColorRef::Palette { name: PaletteColor::Grey }, color_ref_of);
        if color_picker::pick(ui, &mut color, project) {
            let fill = color.fill(Theme::Light, &project.colors);
            for (item, _) in &colored {
                let style = command::ItemStyle { board: target.board, item: *item, fill: Some(fill), ..Default::default() };
                commands.push(Command::ItemStyle(style));
            }
        }
    });
}

/// The unlocked notes and shapes of the selection, with their fills.
fn colored_items(app: &FrankApp, items: &[Id]) -> Vec<(Id, Rgba)> {
    items
        .iter()
        .filter_map(|id| app.doc.item(*id))
        .filter(|item| !item.is_locked && takes_fill(&item.kind))
        .map(|item| (item.id, item.style.fill))
        .collect()
}

fn takes_fill(kind: &ItemKind) -> bool {
    matches!(kind, ItemKind::Note { .. } | ItemKind::Rect { .. } | ItemKind::Ellipse | ItemKind::Polygon(_))
}

/// The one fill every item has, or `None` when they differ (or there are none).
fn shared_fill(fills: &[Rgba]) -> Option<Rgba> {
    let first = *fills.first()?;
    fills.iter().all(|fill| *fill == first).then_some(first)
}

/// The palette colour whose light fill is `fill`, else `fill` as a custom colour (as the note card reads it).
fn color_ref_of(fill: Rgba) -> ColorRef {
    let entry = PALETTE.iter().find(|entry| entry.light == fill);
    entry.map_or(ColorRef::Custom { rgba: fill }, |entry| ColorRef::Palette { name: entry.color })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_that_agree_are_shared_and_any_difference_is_mixed() {
        let red = Rgba::rgb(200, 0, 0);
        assert_eq!(shared_fill(&[red, red]), Some(red));
        assert_eq!(shared_fill(&[red, Rgba::rgb(0, 0, 200)]), None);
        assert_eq!(shared_fill(&[]), None);
    }
}

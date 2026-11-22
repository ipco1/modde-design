//! The board icon picker (DR2.2.4): icons suggested by the board's name, the icons for each word of the name,
//! initials and numbers from the name, an uploaded image, and a free search. A click sets the icon
//! (`BoardUpdate { icon }`, MCP `board_update`); "Automatic" goes back to the icon picked from the name. The same
//! lists are what MCP `board_icon_suggest` returns.

use super::{ImageUse, paint_library, start_import, update_board};
use crate::app::FrankApp;
use crate::theme;
use eframe::egui::{self, Align2, RichText, Sense, Stroke, StrokeKind, Vec2};
use fc_core::board_icon;
use fc_core::board_settings::{BoardUpdate, CardIcon};
use fc_core::BoardId;

const WINDOW_WIDTH: f32 = 320.0;
/// One icon choice (points), on the 4 px grid.
const CHOICE_SIDE: f32 = 36.0;
const CHOICE_ICON_SIDE: f32 = 20.0;
const CHOICE_RADIUS: f32 = 6.0;
const SEARCH_RESULTS_MAX_HEIGHT: f32 = 240.0;

#[derive(Debug)]
pub struct PickerState {
    board: BoardId,
    search: String,
}

impl PickerState {
    pub fn new(board: BoardId) -> PickerState {
        PickerState { board, search: String::new() }
    }
}

/// The lists the picker shows for a board name and a search.
struct Choices {
    suggested: Vec<&'static str>,
    per_word: Vec<(String, Vec<&'static str>)>,
    initials: Vec<String>,
    found: Vec<&'static str>,
}

impl Choices {
    fn of(name: &str, search: &str) -> Choices {
        Choices {
            suggested: board_icon::suggest(name),
            per_word: board_icon::per_word(name),
            initials: board_icon::initials(name),
            found: board_icon::search(search),
        }
    }
}

pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(picker) = &mut app.boards_ui.picker else { return };
    let board = picker.board;
    let Some(found) = app.ws.board(board) else {
        app.boards_ui.picker = None;
        return;
    };
    let name = found.name.clone();
    let current = found.settings.icon.clone();
    let mut picked: Option<CardIcon> = None;
    let mut wants_upload = false;
    let mut is_open = true;
    egui::Window::new(format!("Icon for {name}"))
        .id(egui::Id::unique("fc-board-icon-picker"))
        .open(&mut is_open)
        .collapsible(false)
        .resizable(false)
        .default_width(WINDOW_WIDTH)
        .show(ctx, |ui| {
            ui.set_width(WINDOW_WIDTH);
            let search = ui.add(
                egui::TextEdit::singleline(&mut picker.search).hint_text("Search icons").desired_width(f32::INFINITY),
            );
            if search.changed() {
                ui.scroll_to_cursor(None);
            }
            let choices = Choices::of(&name, &picker.search);
            let view = ChoiceView { current: &current, picked: &mut picked };
            contents(ui, &choices, &picker.search, view, &mut wants_upload);
        });
    if !is_open {
        app.boards_ui.picker = None;
    }
    if wants_upload {
        start_import(app, board, ImageUse::Icon);
    }
    if let Some(icon) = picked {
        update_board(app, BoardUpdate { board, icon: Some(icon), ..Default::default() });
    }
}

/// What every choice needs to draw itself and report a click.
struct ChoiceView<'a> {
    current: &'a CardIcon,
    picked: &'a mut Option<CardIcon>,
}

fn contents(ui: &mut egui::Ui, choices: &Choices, search: &str, mut view: ChoiceView<'_>, wants_upload: &mut bool) {
    if !search.trim().is_empty() {
        heading(ui, "Results");
        if choices.found.is_empty() {
            ui.label(RichText::new("No icons match").color(theme::TEXT_3));
        }
        egui::ScrollArea::vertical().max_height(SEARCH_RESULTS_MAX_HEIGHT).show(ui, |ui| {
            library_row(ui, &choices.found, &mut view);
        });
    }
    ui.horizontal(|ui| {
        let is_auto = *view.current == CardIcon::Auto;
        if ui.selectable_label(is_auto, "Automatic").on_hover_text("Follows the board's name").clicked() {
            *view.picked = Some(CardIcon::Auto);
        }
        if ui.button("Upload image…").clicked() {
            *wants_upload = true;
        }
    });
    if !choices.suggested.is_empty() {
        heading(ui, "Suggested");
        library_row(ui, &choices.suggested, &mut view);
    }
    for (word, icons) in &choices.per_word {
        heading(ui, &format!("“{word}”"));
        library_row(ui, icons, &mut view);
    }
    if !choices.initials.is_empty() {
        heading(ui, "Letters and numbers");
        ui.horizontal_wrapped(|ui| {
            for text in &choices.initials {
                let icon = CardIcon::Initials { text: text.clone() };
                if initials_choice(ui, text, *view.current == icon).clicked() {
                    *view.picked = Some(icon);
                }
            }
        });
    }
}

fn heading(ui: &mut egui::Ui, title: &str) {
    ui.add_space(8.0);
    ui.label(RichText::new(title).font(theme::medium(12.0)).color(theme::TEXT_2));
}

fn library_row(ui: &mut egui::Ui, names: &[&'static str], view: &mut ChoiceView<'_>) {
    ui.horizontal_wrapped(|ui| {
        for name in names {
            let icon = CardIcon::Library { name: (*name).to_owned() };
            let is_chosen = *view.current == icon;
            let (rect, response) = choice_frame(ui, is_chosen);
            let glyph = egui::Rect::from_center_size(rect.center(), Vec2::splat(CHOICE_ICON_SIDE));
            paint_library(ui.painter(), glyph, name, theme::TEXT_2);
            if response.on_hover_text(*name).clicked() {
                *view.picked = Some(icon);
            }
        }
    });
}

fn initials_choice(ui: &mut egui::Ui, text: &str, is_chosen: bool) -> egui::Response {
    let (rect, response) = choice_frame(ui, is_chosen);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, theme::semibold(14.0), theme::TEXT);
    response
}

/// A square button with a hover fill; the chosen one has an accent ring.
fn choice_frame(ui: &mut egui::Ui, is_chosen: bool) -> (egui::Rect, egui::Response) {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(CHOICE_SIDE), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, CHOICE_RADIUS, theme::HOVER);
    }
    if is_chosen {
        ui.painter().rect_stroke(rect, CHOICE_RADIUS, Stroke::new(2.0, theme::ACCENT), StrokeKind::Inside);
    }
    (rect, response)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_choices_follow_the_name_and_the_search() {
        let choices = Choices::of("Haunted cellar 2", "cat");
        assert_eq!(choices.suggested.first(), Some(&"ghost"));
        assert!(choices.per_word.iter().any(|(word, _)| word == "cellar"));
        assert!(choices.initials.contains(&"HC".to_owned()));
        assert!(choices.found.contains(&"cat"));
    }
}

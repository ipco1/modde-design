//! The board icon picker (DR2.2.4): icons suggested by the board's name, the icons for each word of the name,
//! initials and numbers from the name, an uploaded image, and a free search. A click sets the icon
//! (`BoardUpdate { icon }`, MCP `board_update`); "Automatic" goes back to the icon picked from the name. The same
//! lists are what MCP `board_icon_suggest` returns.

use super::{ImageUse, paint_library, start_import, update_board};
use crate::app::FrankApp;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize, TooltipExt};
use eframe::egui::{self, Align2, RichText, Sense, Stroke, StrokeKind, Vec2};
use fc_core::board_icon::IconChoices;
use fc_core::board_settings::{BoardUpdate, CardIcon};
use fc_core::BoardId;
use crate::i18n::{tr, trf};

const WINDOW_WIDTH: f32 = 320.0;
/// One icon choice (points), on the 4 px grid.
const CHOICE_SIDE: f32 = 36.0;
const CHOICE_ICON_SIDE: f32 = 20.0;
const CHOICE_RADIUS: u8 = theme::RADIUS_MD;
const SEARCH_RESULTS_MAX_HEIGHT: f32 = 240.0;
/// Space above a group's heading and between the heading and its icons.
const GROUP_GAP: f32 = 12.0;
const HEADING_GAP: f32 = 4.0;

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
    let modal = egui::Modal::new(egui::Id::unique("fc-board-icon-picker"))
        .frame(widgets::modal_frame())
        .backdrop_color(theme::overlay_scrim());
    let shown = modal.show(ctx, |ui| {
            ui.set_width(WINDOW_WIDTH);
            // A long board name is cut by the title bar's width.
            if widgets::modal_title_bar(ui, &trf("Icon for {}", &[&name])).clicked() {
                is_open = false;
            }
            let search = widgets::Input::search(&mut picker.search).hint("Search icons").width(WINDOW_WIDTH);
            let search = search.id_salt("fc-board-icon-search").show(ui);
            if search.changed() {
                ui.scroll_to_cursor(None);
            }
            let choices = IconChoices::of(&name, &picker.search);
            let view = ChoiceView { current: &current, picked: &mut picked };
            contents(ui, &choices, &picker.search, view, &mut wants_upload);
        });
    if !is_open || shown.should_close() {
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

fn contents(ui: &mut egui::Ui, choices: &IconChoices, search: &str, mut view: ChoiceView<'_>, wants_upload: &mut bool) {
    if !search.trim().is_empty() {
        heading(ui, "Results");
        if choices.search_results.is_empty() {
            let text = RichText::new(tr("No icons match"));
            ui.label(text.font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
        }
        egui::ScrollArea::vertical().max_height(SEARCH_RESULTS_MAX_HEIGHT).show(ui, |ui| {
            library_row(ui, &choices.search_results, &mut view);
        });
    }
    ui.add_space(GROUP_GAP);
    ui.horizontal(|ui| {
        let is_auto = *view.current == CardIcon::Auto;
        let check = if is_auto { Some(Icon::Check) } else { None };
        let auto = widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, check, "Automatic");
        if auto.tooltip("Follows the board's name").clicked() {
            *view.picked = Some(CardIcon::Auto);
        }
        let upload_icon = Some(Icon::UploadSimple);
        let upload = widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, upload_icon, "Upload image\u{2026}");
        if upload.clicked() {
            *wants_upload = true;
        }
    });
    if !choices.suggested.is_empty() {
        heading(ui, "Suggested");
        library_row(ui, &choices.suggested, &mut view);
    }
    for row in &choices.per_word {
        heading(ui, &format!("“{}”", row.word));
        library_row(ui, &row.icons, &mut view);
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
    ui.add_space(GROUP_GAP);
    ui.label(RichText::new(title).font(theme::semibold(theme::UI_SM)).color(theme::text_secondary()));
    ui.add_space(HEADING_GAP);
}

fn library_row(ui: &mut egui::Ui, names: &[String], view: &mut ChoiceView<'_>) {
    ui.horizontal_wrapped(|ui| {
        for name in names {
            let icon = CardIcon::Library { name: name.clone() };
            let is_chosen = *view.current == icon;
            let (rect, response) = choice_frame(ui, is_chosen);
            let glyph = egui::Rect::from_center_size(rect.center(), Vec2::splat(CHOICE_ICON_SIDE));
            paint_library(ui.painter(), glyph, name, theme::icon_default());
            if response.tooltip(name).clicked() {
                *view.picked = Some(icon);
            }
        }
    });
}

fn initials_choice(ui: &mut egui::Ui, text: &str, is_chosen: bool) -> egui::Response {
    let (rect, response) = choice_frame(ui, is_chosen);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, theme::semibold(theme::UI_LG), theme::text_primary());
    response
}

/// A square button with a hover fill; the chosen one has an accent ring.
fn choice_frame(ui: &mut egui::Ui, is_chosen: bool) -> (egui::Rect, egui::Response) {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(CHOICE_SIDE), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, CHOICE_RADIUS, theme::bg_hover());
    }
    if is_chosen {
        ui.painter().rect_stroke(rect, CHOICE_RADIUS, Stroke::new(2.0, theme::accent()), StrokeKind::Inside);
    }
    (rect, response)
}

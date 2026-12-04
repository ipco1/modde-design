//! The notice a file leaves when it opens (kit `Notice/FileNotes`, C3.6, C9): what the opening changed that the
//! user should know, such as overrides that could not be kept after the components rebuild and component loops that
//! were repaired. The lines are `Workspace::open_notes`, which is never saved; the notice shows them once, until
//! "Got it" (or the close button) clears them. "Show in Layers" opens the board a line names and the Layers tab.
//!
//! UI-only: reading the notes is the file's open report; nothing here changes the document.

use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets::{self, ButtonKind, IconButtonSize};
use eframe::egui::{self, Align2, vec2};
use fc_core::BoardId;

/// Width of the notice (screen points), and its distance from the window's bottom right corner.
const WIDTH: f32 = 360.0;
const MARGIN: f32 = 16.0;
/// The notes shown before the rest are counted ("and 3 more").
const MAX_LINES: usize = 6;
/// Prefix the migration gives a note that belongs to one board: `Board 12: …`.
const BOARD_PREFIX: &str = "Board ";

/// One line of the notice: how it reads and whether it is a loss (warning) or a repair (done).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub text: String,
    pub is_warning: bool,
    /// The board the line is about, for "Show in Layers".
    pub board: Option<BoardId>,
}

/// The lines for the notes. A note that says something was dropped, lost or kept out is a warning; the rest report
/// a repair.
pub fn lines(notes: &[String]) -> Vec<Line> {
    notes
        .iter()
        .map(|note| {
            let (board, text) = split_board(note);
            let lowered = text.to_lowercase();
            let is_warning = ["dropped", "could not", "no longer", "lost", "not kept"]
                .iter()
                .any(|word| lowered.contains(word));
            Line {
                text: text.to_owned(),
                is_warning,
                board,
            }
        })
        .collect()
}

/// `Board 12: text` → (Some(12), "text"); other notes have no board.
fn split_board(note: &str) -> (Option<BoardId>, &str) {
    let Some(rest) = note.strip_prefix(BOARD_PREFIX) else {
        return (None, note);
    };
    let Some((number, text)) = rest.split_once(": ") else {
        return (None, note);
    };
    (number.parse().ok(), text)
}

/// Draws the notice while the file's open notes are waiting.
pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    if app.ws.open_notes.is_empty() {
        return;
    }
    let lines = lines(&app.ws.open_notes);
    let mut wants_layers = None;
    let mut is_dismissed = false;
    egui::Area::new(egui::Id::unique("fc-file-notes"))
        .order(egui::Order::Foreground)
        .anchor(Align2::RIGHT_BOTTOM, vec2(-MARGIN, -MARGIN))
        .show(ctx, |ui| {
            widgets::popover_frame().show(ui, |ui| {
                ui.set_width(WIDTH);
                ui.spacing_mut().item_spacing.y = 8.0;
                ui.horizontal(|ui| {
                    let (icon_rect, _) =
                        ui.allocate_exact_size(egui::Vec2::splat(theme::ICON_SIZE), egui::Sense::hover());
                    icons::paint(ui.painter(), icon_rect, Icon::Info, theme::icon_secondary());
                    let title = "This file was updated when it opened";
                    ui.label(
                        egui::RichText::new(title)
                            .font(theme::semibold(theme::UI_MD))
                            .color(theme::text_primary()),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        is_dismissed |=
                            widgets::icon_button(ui, Icon::X, IconButtonSize::Small, false, "Close").clicked();
                    });
                });
                for line in lines.iter().take(MAX_LINES) {
                    paint_line(ui, line);
                }
                if lines.len() > MAX_LINES {
                    let more = format!("and {} more", lines.len() - MAX_LINES);
                    ui.label(
                        egui::RichText::new(more)
                            .font(theme::regular(theme::UI_SM))
                            .color(theme::text_secondary()),
                    );
                }
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::button(ui, ButtonKind::Primary, widgets::ButtonSize::Medium, None, "Got it")
                            .clicked()
                        {
                            is_dismissed = true;
                        }
                        let board = lines.iter().find_map(|line| line.board);
                        let show = ui.add_enabled_ui(board.is_some(), |ui| {
                            widgets::button(
                                ui,
                                ButtonKind::Secondary,
                                widgets::ButtonSize::Medium,
                                None,
                                "Show in Layers",
                            )
                        });
                        if show.inner.clicked() {
                            wants_layers = board;
                        }
                    });
                });
            });
        });
    if let Some(board) = wants_layers {
        crate::design::open_design_space(app, board);
        app.design_ui.left_tab = crate::design::LeftTab::Layers;
    }
    if is_dismissed || wants_layers.is_some() {
        app.ws.open_notes.clear();
    }
}

/// An icon and the line's text, wrapped to the notice's width.
fn paint_line(ui: &mut egui::Ui, line: &Line) {
    ui.horizontal_top(|ui| {
        let (icon, color) = if line.is_warning {
            (Icon::Warning, theme::warning())
        } else {
            (Icon::CheckCircle, theme::success())
        };
        let (icon_rect, _) = ui.allocate_exact_size(egui::Vec2::splat(theme::ICON_SIZE), egui::Sense::hover());
        icons::paint(ui.painter(), icon_rect, icon, color);
        ui.add(
            egui::Label::new(
                egui::RichText::new(&line.text)
                    .font(theme::regular(theme::UI_SM))
                    .color(theme::text_primary()),
            )
            .wrap(),
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_about_a_board_names_it_and_a_loss_is_a_warning() {
        let notes = vec![
            "Board 7: 2 component overrides could not be kept".to_owned(),
            "Board 7: component loop repaired: Card → Button → Card".to_owned(),
            "no board here".to_owned(),
        ];
        let found = lines(&notes);
        assert_eq!(found[0].board, Some(7));
        assert!(found[0].is_warning);
        assert!(!found[1].is_warning, "a repair is not a loss");
        assert_eq!(
            found[2],
            Line {
                text: "no board here".into(),
                is_warning: false,
                board: None
            }
        );
    }

    #[test]
    fn a_hostile_note_never_panics_the_split() {
        for note in ["Board ", "Board : x", "Board 99999999999999999999: x", "Board é: ü", ""] {
            let _ = lines(&[note.to_owned()]);
        }
    }
}

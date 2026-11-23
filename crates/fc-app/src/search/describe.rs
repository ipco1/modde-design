//! "Describe for search…" (DR12.3): a small dialog where the user writes what an image, GIF or video shows and a
//! few tags, so search finds it by its content. It dispatches `ItemDescribe` (MCP `item_describe`), the same
//! command an agent uses after looking at the image.
//!
//! ponytail: my layout (no design for it): a centred window like the "Add link" prompt.

use crate::app::FrankApp;
use crate::theme;
use eframe::egui::{self, Align2, RichText, vec2};
use fc_core::search::ItemDescribe;
use fc_core::{BoardId, Command, Id, ItemKind};
use std::ops::ControlFlow;

const DIALOG_TOP: f32 = 120.0;
const DIALOG_WIDTH: f32 = 420.0;
const TEXT_ROWS: usize = 4;

/// The dialog's fields while it is open.
pub struct Draft {
    board: BoardId,
    item: Id,
    text: String,
    /// Tags as typed, separated by commas.
    tags: String,
    wants_focus: bool,
}

/// The item menu entry, for one selected image, GIF, video or image stack.
pub fn menu_section(app: &mut FrankApp, ui: &mut egui::Ui) -> ControlFlow<()> {
    let Some(id) = app.sel.single() else { return ControlFlow::Continue(()) };
    let Some(item) = app.doc.item(id) else { return ControlFlow::Continue(()) };
    if !matches!(item.kind, ItemKind::Media { .. } | ItemKind::ImageStack(_)) {
        return ControlFlow::Continue(());
    }
    if ui.button("Describe for search…").clicked() {
        let description = item.description.clone().unwrap_or_default();
        app.search_ui.describe = Some(Draft {
            board: app.current,
            item: id,
            text: description.text,
            tags: description.tags.join(", "),
            wants_focus: true,
        });
        ui.close();
    }
    ControlFlow::Continue(())
}

/// The dialog, while it is open.
pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(mut draft) = app.search_ui.describe.take() else { return };
    let mut is_open = true;
    let mut is_saved = false;
    let mut is_cancelled = false;
    egui::Window::new("Describe for search")
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_TOP, vec2(0.0, DIALOG_TOP))
        .fixed_size(vec2(DIALOG_WIDTH, 0.0))
        .open(&mut is_open)
        .show(ctx, |ui| {
            let hint = "What it shows, such as \"two children on a beach at sunset\"";
            ui.label(RichText::new("Search finds it by these words").color(theme::text_secondary()));
            ui.add_space(4.0);
            let text = egui::TextEdit::multiline(&mut draft.text).hint_text(hint).desired_rows(TEXT_ROWS);
            let response = ui.add(text.desired_width(f32::INFINITY));
            if draft.wants_focus {
                response.request_focus();
                draft.wants_focus = false;
            }
            ui.add_space(8.0);
            ui.label(RichText::new("Tags, separated by commas").color(theme::text_secondary()));
            let tags = egui::TextEdit::singleline(&mut draft.tags).hint_text("beach, sunset, film grain");
            ui.add(tags.desired_width(f32::INFINITY));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                is_saved = ui.button("Save").clicked();
                is_cancelled = ui.button("Cancel").clicked();
            });
        });
    let pressed_escape = ctx.input(|input| input.key_pressed(egui::Key::Escape));
    if is_saved {
        save(app, &draft);
    } else if is_open && !is_cancelled && !pressed_escape {
        app.search_ui.describe = Some(draft);
    }
}

fn save(app: &mut FrankApp, draft: &Draft) {
    let tags = draft.tags.split(',').map(|tag| tag.trim().to_owned()).filter(|tag| !tag.is_empty()).collect();
    let describe = ItemDescribe { board: draft.board, item: draft.item, text: draft.text.clone(), tags };
    // A refusal (too long) goes to the status line through `dispatch`.
    if app.dispatch(Command::ItemDescribe(describe)).is_ok() {
        app.status = "Description saved; search finds this card by it".into();
    }
}

//! "Describe for search…" (DR12.3): a small dialog where the user writes what an image, GIF or video shows and a
//! few tags, so search finds it by its content. It dispatches `ItemDescribe` (MCP `item_describe`), the same
//! command an agent uses after looking at the image.
//!
//! ponytail: my layout (no design for it): a kit modal like the "Add link" prompt.

use crate::app::FrankApp;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize, MenuRowKind};
use eframe::egui::{self, RichText};
use fc_core::search::ItemDescribe;
use fc_core::{BoardId, Command, Id, ItemKind};
use std::ops::ControlFlow;

const DIALOG_WIDTH: f32 = 420.0;
/// Gap between a label and its field, and between the two fields.
const LABEL_GAP: f32 = 4.0;
const FIELD_GAP: f32 = 12.0;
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
    let icon = Some(Icon::MagnifyingGlass);
    let row = widgets::menu_row(ui, MenuRowKind::Default, icon, "Describe for search\u{2026}", "");
    if row.clicked() {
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

/// The dialog (kit `Modal`), while it is open. Escape, the close button or a click on the scrim closes it.
pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(mut draft) = app.search_ui.describe.take() else { return };
    let mut is_saved = false;
    let mut is_cancelled = false;
    let modal = egui::Modal::new(egui::Id::unique("fc-describe-for-search"))
        .frame(widgets::modal_frame())
        .backdrop_color(theme::overlay_scrim());
    let shown = modal.show(ctx, |ui| {
        ui.set_width(DIALOG_WIDTH);
        if widgets::modal_title_bar(ui, "Describe for search").clicked() {
            is_cancelled = true;
        }
        let hint = "What it shows, such as \"two children on a beach at sunset\"";
        field_label(ui, "Search finds it by these words");
        let text = egui::TextEdit::multiline(&mut draft.text)
            .hint_text(RichText::new(hint).color(theme::text_secondary()))
            .font(theme::regular(theme::UI_MD))
            .desired_rows(TEXT_ROWS);
        let response = ui.add(text.desired_width(f32::INFINITY));
        if draft.wants_focus {
            response.request_focus();
            draft.wants_focus = false;
        }
        ui.add_space(FIELD_GAP);
        field_label(ui, "Tags, separated by commas");
        let tags = widgets::Input::new(&mut draft.tags).hint("beach, sunset, film grain").width(DIALOG_WIDTH);
        tags.id_salt("fc-describe-tags").show(ui);
        widgets::modal_footer(ui, |ui| {
            is_saved = widgets::button(ui, ButtonKind::Primary, ButtonSize::Medium, None, "Save").clicked();
            is_cancelled |= widgets::button(ui, ButtonKind::Secondary, ButtonSize::Medium, None, "Cancel").clicked();
        });
    });
    if is_saved {
        save(app, &draft);
    } else if !is_cancelled && !shown.should_close() {
        app.search_ui.describe = Some(draft);
    }
}

/// A field's label, with the gap under it.
fn field_label(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).font(theme::medium(theme::UI_SM)).color(theme::text_secondary()));
    ui.add_space(LABEL_GAP);
}

fn save(app: &mut FrankApp, draft: &Draft) {
    let tags = draft.tags.split(',').map(|tag| tag.trim().to_owned()).filter(|tag| !tag.is_empty()).collect();
    let describe = ItemDescribe { board: draft.board, item: draft.item, text: draft.text.clone(), tags };
    // A refusal (too long) goes to the status line through `dispatch`.
    if app.dispatch(Command::ItemDescribe(describe)).is_ok() {
        app.status = "Description saved; search finds this card by it".into();
    }
}

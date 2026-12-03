//! The Assets tab's text styles (Figma's local text styles): the project's styles, each shown in its own font. A
//! click gives the selected texts that style (`design_apply` `text_style`); a style is made and edited with
//! `variables_set` (`text_styles`).

use crate::app::FrankApp;
use crate::canvas;
use crate::theme;
use crate::widgets::{self, TooltipExt};
use eframe::egui::{self, RichText, Sense, Ui};
use fc_core::design_tree::apply::UpdateOp;
use fc_core::design_tree::{DesignApply, DesignCommand, DesignOp, NodeProps, NodeRef};
use fc_core::typeface::Typeface;
use fc_core::{Command, ItemKind};

/// Height of a style's row, and the largest preview size (screen points).
const ROW_HEIGHT: f32 = 32.0;
const MAX_PREVIEW_SIZE: f32 = 20.0;

pub fn assets_section(app: &mut FrankApp, ui: &mut Ui, query: &str) {
    let mut styles = app.ws.project_info(app.current).text_styles.clone();
    styles.retain(|style| query.is_empty() || style.name.to_lowercase().contains(query));
    if styles.is_empty() {
        return;
    }
    widgets::section_header(ui, "Text styles", None);
    let project_fonts = app.ws.project_info(app.current).fonts.clone();
    let mut picked = None;
    for style in &styles {
        let typeface = Typeface { family: style.font_family.clone(), weight: style.font_weight, ..Default::default() };
        let size = style.font_size.min(MAX_PREVIEW_SIZE);
        let font = match super::typefaces::resolve(ui.ctx(), &project_fonts, Some(&typeface)) {
            Some(faces) => egui::FontId::new(size, faces.regular),
            None => theme::regular(size),
        };
        let detail = format!("{} · {}/{}", style.name, style.font_size, style.font_weight);
        let label = RichText::new(detail).font(font).color(theme::text_primary());
        let row = egui::Button::new(label).frame(false).sense(Sense::click());
        let response = ui.add_sized([ui.available_width(), ROW_HEIGHT], row);
        if response.tooltip("Click gives the selected texts this style").clicked() {
            picked = Some(style.name.clone());
        }
    }
    let Some(name) = picked else { return };
    let texts: Vec<_> = app
        .sel
        .items
        .iter()
        .copied()
        .filter(|id| app.doc.item(*id).is_some_and(|item| matches!(item.kind, ItemKind::Text { .. })))
        .collect();
    if texts.is_empty() {
        return;
    }
    let ops = texts
        .into_iter()
        .map(|id| {
            let props = NodeProps { text_style: Some(name.clone()), ..NodeProps::default() };
            DesignOp::Update(UpdateOp { node: NodeRef::Id(id), props })
        })
        .collect();
    canvas::emit(app, Command::Design(DesignCommand::Apply(DesignApply { board: app.current, ops })));
}

//! The text fields of a Design multi-selection (B5.2, E1.3): font family, size, weight and colour of the text
//! layers in it, and their words when every layer is a one-line plain text. In a mixed selection the fields change
//! only the texts, and say so. Each commit is one `design_apply` batch.

use super::super::super::{hint, section};
use super::super::text::weight_name;
use super::{Action, FIELD_WIDTH, field, number_edit, uniform, updates, variant_option};
use crate::widgets;
use eframe::egui;
use fc_core::design_tree::spec::ColorValue;
use fc_core::design_tree::{NodeProps, hex};
use fc_core::typeface::{DEFAULT_WEIGHT, MAX_WEIGHT, MIN_WEIGHT};
use fc_core::{Item, ItemKind};

/// The distance between two CSS weights.
const WEIGHT_STEP: usize = 100;

#[derive(Clone, Copy)]
struct ContentEligibility {
    revision: u64,
    can_replace: bool,
}

pub(super) fn section_for(ui: &mut egui::Ui, items: &[&Item], revision: u64, actions: &mut Vec<Action>) {
    let texts = text_items(items);
    if texts.is_empty() {
        return;
    }
    section(ui, "Text", |ui| {
        if texts.len() < items.len() {
            hint(ui, &format!("Changes the {} text layers only.", texts.len()));
        }
        let is_only_text = texts.len() == items.len();
        if is_only_text
            && can_replace_content(ui, items, revision)
            && let Some(value) = field(ui, "Content", uniform(items, text_content).map(str::to_owned), "")
        {
            actions.push(Ok(updates(items, |_| NodeProps { text: Some(value.clone()), ..NodeProps::default() })));
        }
        if let Some(value) = field(ui, "Font family", uniform(&texts, family_of), "Inter") {
            actions.push(Ok(family_updates(&texts, &value)));
        }
        let size = |item: &Item| match item.kind {
            ItemKind::Text { font_size, .. } => font_size,
            _ => 0.0,
        };
        if let Some(action) = number_edit(ui, &texts, "Font size", 4.0..=1_000.0, size, |_, value| NodeProps {
            font_size: Some(fc_core::design_tree::spec::NumberValue::Number(value)),
            ..NodeProps::default()
        }) {
            actions.push(action);
        }
        if let Some(weight) = weight_select(ui, &texts) {
            actions.push(Ok(weight_updates(&texts, weight)));
        }
        let color = uniform(&texts, |item| item.style.text_color).map(hex);
        if let Some(value) = field(ui, "Colour", color, "#RRGGBB") {
            actions.push(Ok(color_updates(&texts, &value)));
        }
    });
}

/// The text layers of a selection.
pub(super) fn text_items<'a>(items: &[&'a Item]) -> Vec<&'a Item> {
    items.iter().copied().filter(|item| matches!(item.kind, ItemKind::Text { .. })).collect()
}

/// A text's family, the app font's name when it has none of its own.
fn family_of(item: &Item) -> String {
    let own = item.typeface.as_ref().and_then(|typeface| typeface.family.clone());
    own.unwrap_or_else(|| fc_core::text_metrics::DEFAULT_FAMILY.to_owned())
}

/// A text's weight, the default semibold when it has none of its own.
fn weight_of(item: &Item) -> u16 {
    item.typeface.as_ref().map_or(DEFAULT_WEIGHT, |typeface| typeface.weight)
}

pub(super) fn family_updates(texts: &[&Item], family: &str) -> Vec<fc_core::design_tree::DesignOp> {
    updates(texts, |_| NodeProps { font_family: Some(family.trim().to_owned()), ..NodeProps::default() })
}

pub(super) fn weight_updates(texts: &[&Item], weight: u16) -> Vec<fc_core::design_tree::DesignOp> {
    updates(texts, |_| NodeProps { font_weight: Some(weight), ..NodeProps::default() })
}

pub(super) fn color_updates(texts: &[&Item], color: &str) -> Vec<fc_core::design_tree::DesignOp> {
    updates(texts, |_| NodeProps { color: Some(ColorValue::Text(color.trim().to_owned())), ..NodeProps::default() })
}

/// The weight menu: the nine CSS weights, with the one the texts share checked. Returns a pick.
fn weight_select(ui: &mut egui::Ui, texts: &[&Item]) -> Option<u16> {
    let shared = uniform(texts, weight_of);
    let label = shared.map_or("Mixed", weight_name);
    let mut picked = None;
    widgets::property_row(ui, "Weight", |ui| {
        widgets::select_menu(ui, "bulk-weight", label, FIELD_WIDTH, |ui| {
            for weight in (usize::from(MIN_WEIGHT)..=usize::from(MAX_WEIGHT)).step_by(WEIGHT_STEP) {
                let weight = weight as u16;
                if variant_option(ui, weight_name(weight), shared == Some(weight), true) {
                    picked = Some(weight);
                }
            }
        });
    });
    picked
}

fn can_replace_content(ui: &egui::Ui, items: &[&Item], revision: u64) -> bool {
    let id = ui.make_persistent_id("bulk-text-eligibility");
    if let Some(cached) = ui.data(|data| data.get_temp::<ContentEligibility>(id))
        && cached.revision == revision
    {
        return cached.can_replace;
    }
    // ponytail: One-line plain replacement only. Leave formatted and multiline content to the canvas editor.
    let can_replace = items.iter().all(|item| {
        let content = text_content(item);
        !content.contains('\n') && fc_core::richtext::plain_text(content) == content
    });
    ui.data_mut(|data| data.insert_temp(id, ContentEligibility { revision, can_replace }));
    can_replace
}

fn text_content(item: &Item) -> &str {
    match &item.kind {
        ItemKind::Text { text, .. } => text.as_str(),
        _ => "",
    }
}

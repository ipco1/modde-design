//! Shared properties of a Design multi-selection. Every committed field is a single `design_apply` batch.

use super::super::{hint, section};
use super::{MAX_SIZE, MIN_SIZE};
use crate::app::FrankApp;
use crate::canvas;
use crate::widgets::{self, Input};
use eframe::egui;
use fc_core::arrange::selection::{fill_color, has_stroke};
use fc_core::components::{self, ComponentRole};
use fc_core::design_tree::apply::{InstanceSetOp, MAX_OPS, UpdateOp, variant_name};
use fc_core::design_tree::spec::{ColorValue, Dimension, NumberValue, TextGrowth};
use fc_core::design_tree::{DesignApply, DesignCommand, DesignOp, NodeProps, NodeRef, hex};
use fc_core::{Command, Document, Item, ItemKind};
use std::collections::{BTreeMap, HashMap, HashSet};

const FIELD_WIDTH: f32 = 128.0;

pub(super) fn sections(app: &mut FrankApp, ui: &mut egui::Ui) {
    let selected: HashSet<_> = app.sel.items.iter().copied().collect();
    let items: Vec<_> = app.doc.items.iter().filter(|item| selected.contains(&item.id)).collect();
    if items.len() < 2 || items.len() != selected.len() {
        return;
    }
    let can_edit = items.len() <= MAX_OPS && items.iter().all(|item| !item.is_locked);
    if !can_edit {
        hint(ui, "Bulk editing needs unlocked layers and at most 1,000 layers.");
    }
    let actions = ui.push_id(("design-bulk", app.current, &app.sel.items), |ui| {
        ui.add_enabled_ui(can_edit, |ui| {
            let mut actions = Vec::new();
            layout(ui, &items, &mut actions);
            paint(ui, &items, &mut actions);
            text(ui, &items, app.doc_revision, &mut actions);
            if let Some(variant) = variant_fields(ui, &app.doc, &items) {
                actions.push(Ok(variant));
            }
            actions
        }).inner
    }).inner;
    for action in actions {
        match action {
            Ok(ops) => {
                let apply = DesignApply { board: app.current, ops };
                canvas::emit(app, Command::Design(DesignCommand::Apply(apply)));
            }
            Err(message) => app.status = message,
        }
    }
}

fn layout(ui: &mut egui::Ui, items: &[&Item], actions: &mut Vec<Action>) {
    if !items.iter().all(|item| {
        fill_color(item).is_some() || matches!(item.kind, ItemKind::Media { .. } | ItemKind::Text { .. })
    }) {
        return;
    }
    section(ui, "Layout", |ui| {
        if let Some(value) = number(ui, "Width", uniform(items, |item| item.transform.size.x), MIN_SIZE..=MAX_SIZE) {
            actions.push(value.map(|value| updates(items, |_| NodeProps {
                width: Some(Dimension::Fixed(value)),
                ..NodeProps::default()
            })));
        }
        if let Some(value) = number(ui, "Height", uniform(items, |item| item.transform.size.y), MIN_SIZE..=MAX_SIZE) {
            actions.push(value.map(|value| updates(items, |item| NodeProps {
                height: Some(Dimension::Fixed(value)),
                // A fixed height must not be fitted back to the text's content.
                text_growth: matches!(item.kind, ItemKind::Text { .. }).then_some(TextGrowth::FixedSize),
                ..NodeProps::default()
            })));
        }
    });
}

fn paint(ui: &mut egui::Ui, items: &[&Item], actions: &mut Vec<Action>) {
    if !items.iter().all(|item| fill_color(item).is_some()) {
        return;
    }
    section(ui, "Paint", |ui| {
        // ponytail: Edit the base solid paint only; stacked fills, stroke styles and effects stay intact.
        let fill = uniform(items, |item| item.style.fill).map(hex);
        if let Some(value) = field(ui, "Base fill", fill, "#RRGGBB") {
            actions.push(Ok(updates(items, |item| {
                let value = ColorValue::Text(value.clone());
                if matches!(item.kind, ItemKind::Icon(_)) {
                    NodeProps { color: Some(value), ..NodeProps::default() }
                } else {
                    NodeProps { fill: Some(value), ..NodeProps::default() }
                }
            })));
        }
        if !items.iter().any(|item| matches!(item.kind, ItemKind::Icon(_))) {
            let stroke = uniform(items, |item| has_stroke(item).then_some(item.style.stroke))
                .map(|color| color.map_or_else(|| "none".into(), hex));
            if let Some(value) = field(ui, "Stroke", stroke, "#RRGGBB") {
                actions.push(Ok(updates(items, |_| NodeProps {
                    stroke: Some(ColorValue::Text(value.clone())),
                    ..NodeProps::default()
                })));
            }
        }
    });
}

fn text(ui: &mut egui::Ui, items: &[&Item], revision: u64, actions: &mut Vec<Action>) {
    if !items.iter().all(|item| matches!(item.kind, ItemKind::Text { .. })) {
        return;
    }
    section(ui, "Text", |ui| {
        if can_replace_content(ui, items, revision)
            && let Some(value) = field(ui, "Content", uniform(items, text_content).map(str::to_owned), "")
        {
            actions.push(Ok(updates(items, |_| NodeProps { text: Some(value.clone()), ..NodeProps::default() })));
        }
        let size = uniform(items, |item| match item.kind {
            ItemKind::Text { font_size, .. } => font_size,
            _ => 0.0,
        });
        if let Some(value) = number(ui, "Font size", size, 4.0..=1_000.0) {
            actions.push(value.map(|value| updates(items, |_| NodeProps {
                font_size: Some(NumberValue::Number(value)),
                ..NodeProps::default()
            })));
        }
    });
}

#[derive(Clone, Copy)]
struct ContentEligibility {
    revision: u64,
    can_replace: bool,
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

/// Show fully specified variants only for standalone instances of one component set.
fn variant_fields(ui: &mut egui::Ui, doc: &Document, items: &[&Item]) -> Option<Vec<DesignOp>> {
    let first = components::instance(items[0])?;
    let index: HashMap<_, _> = doc.items.iter().map(|item| (item.id, item)).collect();
    let set = index.get(&first.main)?.frame?;
    if !matches!(index.get(&set)?.component, Some(ComponentRole::Set(_))) {
        return None;
    }
    let mains = items.iter().map(|item| {
        let instance = components::instance(item)?;
        let main = index.get(&instance.main)?;
        (instance.source.is_none() && main.frame == Some(set)).then_some(instance.main)
    }).collect::<Option<Vec<_>>>()?;
    let options: Vec<_> = doc.items.iter().filter_map(|item| match &item.component {
        Some(ComponentRole::Main(main)) if item.frame == Some(set) => Some((item.id, &main.variant)),
        _ => None,
    }).collect();
    if options.len() < 2 {
        return None;
    }
    let mut picked = options.iter().position(|(id, _)| mains.iter().all(|main| main == id));
    let mut changed = false;
    section(ui, "Variant", |ui| {
        // ponytail: Switch complete variants on same-set instances, not variant declarations or individual axes.
        egui::ComboBox::from_id_salt("bulk-variant")
            .width(FIELD_WIDTH)
            .selected_text(picked.map_or_else(|| "Mixed".into(), |at| variant_name(options[at].1)))
            .show_ui(ui, |ui| {
                for (index, (_, variant)) in options.iter().enumerate() {
                    changed |= ui.selectable_value(&mut picked, Some(index), variant_name(variant)).changed();
                }
            });
    });
    let (main, _) = options[if changed { picked? } else { return None }];
    Some(items.iter().filter_map(|item| {
        let instance = components::instance(item)?;
        (instance.main != main).then(|| DesignOp::InstanceSet(InstanceSetOp {
            node: NodeRef::Id(item.id),
            component: Some(NodeRef::Id(main)),
            variant: BTreeMap::new(),
            properties: BTreeMap::new(),
            overrides: BTreeMap::new(),
        }))
    }).collect())
}

type Action = Result<Vec<DesignOp>, String>;

fn updates(items: &[&Item], props: impl Fn(&Item) -> NodeProps) -> Vec<DesignOp> {
    items.iter().map(|item| DesignOp::Update(UpdateOp { node: NodeRef::Id(item.id), props: props(item) })).collect()
}

fn uniform<'a, T: PartialEq>(items: &[&'a Item], get: impl Fn(&'a Item) -> T) -> Option<T> {
    let (first, rest) = items.split_first()?;
    let first = get(first);
    rest.iter().all(|item| get(item) == first).then_some(first)
}

pub(super) fn number(
    ui: &mut egui::Ui,
    label: &str,
    value: Option<f32>,
    range: std::ops::RangeInclusive<f32>,
) -> Option<Result<f32, String>> {
    // ponytail: Absolute values until the shared numeric input can accept a genuinely mixed value.
    field(ui, label, value.map(|value| value.to_string()), "0").map(|text| {
        text.trim().parse::<f32>().ok().filter(|value| range.contains(value))
            .ok_or_else(|| format!("{label} must be a number from {} to {}.", range.start(), range.end()))
    })
}

/// Keep an edit while it has focus. Enter commits the field; Escape or clicking away discards it.
fn field(ui: &mut egui::Ui, label: &str, value: Option<String>, placeholder: &str) -> Option<String> {
    let edit = ui.make_persistent_id(("bulk-field", label));
    let draft = ui.data_mut(|data| data.get_temp::<String>(edit));
    let has_draft = draft.is_some();
    let hint = if value.is_some() { placeholder } else { "Mixed" };
    let mut draft = draft.or(value).unwrap_or_default();
    let enter = ui.input(|input| input.key_pressed(egui::Key::Enter));
    let response = widgets::property_row(ui, label, |ui| {
        Input::new(&mut draft).id_salt(edit).hint(hint).width(ui.available_width().min(FIELD_WIDTH)).show(ui)
    }).on_hover_text("Enter to apply to every selected layer");
    if response.lost_focus() {
        ui.data_mut(|data| data.remove::<String>(edit));
        if enter && (has_draft || response.changed()) {
            return Some(draft);
        }
    } else if response.changed() {
        ui.data_mut(|data| data.insert_temp(edit, draft));
    }
    None
}

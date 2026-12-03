//! Shared properties of a Design multi-selection. Every committed field is a single `design_apply` batch.

use super::super::{hint, section};
use super::{MAX_SIZE, MIN_SIZE};
use crate::app::FrankApp;
use crate::canvas;
use crate::widgets::{self, Input, TooltipExt};
use eframe::egui;
use fc_core::arrange::selection::{fill_color, has_stroke};
use fc_core::components::{self, ComponentRole};
use fc_core::design_tree::apply::{InstanceSetOp, MAX_OPS, UpdateOp, variant_name};
use fc_core::design_tree::spec::{ColorValue, Dimension, NumberValue, TextGrowth};
use fc_core::design_tree::{DesignApply, DesignCommand, DesignOp, NodeProps, NodeRef, hex};
use fc_core::{Command, Document, Item, ItemKind};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::RangeInclusive;

const FIELD_WIDTH: f32 = 128.0;

pub(super) fn sections(app: &mut FrankApp, ui: &mut egui::Ui) {
    let selected: HashSet<_> = app.sel.items.iter().copied().collect();
    let items: Vec<_> = app
        .doc
        .items
        .iter()
        .filter(|item| selected.contains(&item.id))
        .collect();
    if items.len() < 2 || items.len() != selected.len() {
        return;
    }
    let can_edit = items.len() <= MAX_OPS && items.iter().all(|item| !item.is_locked);
    if !can_edit {
        hint(
            ui,
            "Bulk editing needs unlocked layers and at most 1,000 layers.",
        );
    }
    let actions = ui
        .push_id(("design-bulk", app.current, &app.sel.items), |ui| {
            ui.add_enabled_ui(can_edit, |ui| {
                let mut actions = Vec::new();
                layout(ui, &items, &mut actions);
                paint(ui, &items, &mut actions);
                text(ui, &items, app.doc_revision, &mut actions);
                if let Some(variant) = variant_fields(ui, &app.doc, &items) {
                    actions.push(Ok(variant));
                }
                actions
            })
            .inner
        })
        .inner;
    for action in actions {
        match action {
            Ok(ops) => {
                let apply = DesignApply {
                    board: app.current,
                    ops,
                };
                canvas::emit(app, Command::Design(DesignCommand::Apply(apply)));
            }
            Err(message) => app.status = message,
        }
    }
}

fn layout(ui: &mut egui::Ui, items: &[&Item], actions: &mut Vec<Action>) {
    if !items.iter().all(|item| {
        fill_color(item).is_some()
            || matches!(item.kind, ItemKind::Media { .. } | ItemKind::Text { .. })
    }) {
        return;
    }
    section(ui, "Layout", |ui| {
        if let Some(action) = number_edit(
            ui,
            items,
            "Width",
            MIN_SIZE..=MAX_SIZE,
            |item| item.transform.size.x,
            |_, value| NodeProps {
                width: Some(Dimension::Fixed(value)),
                ..NodeProps::default()
            },
        ) {
            actions.push(action);
        }
        if let Some(action) = number_edit(
            ui,
            items,
            "Height",
            MIN_SIZE..=MAX_SIZE,
            |item| item.transform.size.y,
            |item, value| NodeProps {
                height: Some(Dimension::Fixed(value)),
                // A fixed height must not be fitted back to the text's content.
                text_growth: matches!(item.kind, ItemKind::Text { .. })
                    .then_some(TextGrowth::FixedSize),
                ..NodeProps::default()
            },
        ) {
            actions.push(action);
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
                    NodeProps {
                        color: Some(value),
                        ..NodeProps::default()
                    }
                } else {
                    NodeProps {
                        fill: Some(value),
                        ..NodeProps::default()
                    }
                }
            })));
        }
        if !items
            .iter()
            .any(|item| matches!(item.kind, ItemKind::Icon(_)))
        {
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
    if !items
        .iter()
        .all(|item| matches!(item.kind, ItemKind::Text { .. }))
    {
        return;
    }
    section(ui, "Text", |ui| {
        if can_replace_content(ui, items, revision)
            && let Some(value) = field(
                ui,
                "Content",
                uniform(items, text_content).map(str::to_owned),
                "",
            )
        {
            actions.push(Ok(updates(items, |_| NodeProps {
                text: Some(value.clone()),
                ..NodeProps::default()
            })));
        }
        let size = |item: &Item| match item.kind {
            ItemKind::Text { font_size, .. } => font_size,
            _ => 0.0,
        };
        if let Some(action) =
            number_edit(ui, items, "Font size", 4.0..=1_000.0, size, |_, value| {
                NodeProps {
                    font_size: Some(NumberValue::Number(value)),
                    ..NodeProps::default()
                }
            })
        {
            actions.push(action);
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
    ui.data_mut(|data| {
        data.insert_temp(
            id,
            ContentEligibility {
                revision,
                can_replace,
            },
        )
    });
    can_replace
}

fn text_content(item: &Item) -> &str {
    match &item.kind {
        ItemKind::Text { text, .. } => text.as_str(),
        _ => "",
    }
}

/// Switch a complete variant or one axis across standalone instances of one component set.
fn variant_fields(ui: &mut egui::Ui, doc: &Document, items: &[&Item]) -> Option<Vec<DesignOp>> {
    let first = components::instance(items[0])?;
    let index: HashMap<_, _> = doc.items.iter().map(|item| (item.id, item)).collect();
    let set = index.get(&first.main)?.frame?;
    if !matches!(index.get(&set)?.component, Some(ComponentRole::Set(_))) {
        return None;
    }
    let mains = items
        .iter()
        .map(|item| {
            let instance = components::instance(item)?;
            let main = index.get(&instance.main)?;
            (instance.source.is_none() && main.frame == Some(set)).then_some(instance.main)
        })
        .collect::<Option<Vec<_>>>()?;
    let options: Vec<_> = doc
        .items
        .iter()
        .filter_map(|item| match &item.component {
            Some(ComponentRole::Main(main)) if item.frame == Some(set) => {
                Some((item.id, &main.variant))
            }
            _ => None,
        })
        .collect();
    if options.len() < 2 {
        return None;
    }
    let mut picked = options
        .iter()
        .position(|(id, _)| mains.iter().all(|main| main == id));
    let active: Vec<_> = options.iter().filter(|(main, _)| mains.contains(main)).map(|(_, values)| *values).collect();
    let mut axes: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (_, values) in &options {
        for (axis, value) in *values {
            axes.entry(axis).or_default().insert(value);
        }
    }
    let mut changes = None;
    section(ui, "Variant", |ui| {
        let label = picked.map_or_else(|| "Mixed".into(), |at| variant_name(options[at].1));
        widgets::property_row(ui, "All axes", |ui| {
            widgets::select_menu(ui, "bulk-variant", &label, FIELD_WIDTH, |ui| {
                for (index, (_, variant)) in options.iter().enumerate() {
                    if variant_option(ui, &variant_name(variant), picked == Some(index), true) {
                        picked = Some(index);
                        changes = Some((Some(options[index].0), BTreeMap::new()));
                    }
                }
            });
        });
        for (axis, values) in axes {
            let Some(first) = active.first().and_then(|current| current.get(axis)) else { continue };
            if active.iter().any(|current| !current.contains_key(axis)) || values.len() < 2 {
                continue;
            }
            let current = active.iter().all(|variant| variant.get(axis) == Some(first)).then_some(first.as_str());
            widgets::property_row(ui, axis, |ui| {
                widgets::select_menu(ui, ("bulk-variant-axis", axis), current.unwrap_or("Mixed"), FIELD_WIDTH, |ui| {
                    let variants: HashSet<_> = options.iter().map(|(_, values)| *values).collect();
                    for value in values {
                        let available = active.iter().all(|variant| {
                            let mut target = (*variant).clone();
                            target.insert(axis.to_owned(), value.to_owned());
                            variants.contains(&target)
                        });
                        if variant_option(ui, value, current == Some(value), available) {
                            changes = Some((None, BTreeMap::from([(axis.to_owned(), value.to_owned())])));
                        }
                    }
                });
            });
        }
    });
    let (main, variant) = changes?;
    Some(
        items
            .iter()
            .filter_map(|item| {
                let instance = components::instance(item)?;
                (Some(instance.main) != main).then(|| {
                    DesignOp::InstanceSet(InstanceSetOp {
                        node: NodeRef::Id(item.id),
                        component: main.map(NodeRef::Id),
                        variant: variant.clone(),
                        properties: BTreeMap::new(),
                        overrides: BTreeMap::new(),
                    })
                })
            })
            .collect(),
    )
}

fn variant_option(ui: &mut egui::Ui, value: &str, is_current: bool, is_available: bool) -> bool {
    let kind = if is_current { widgets::MenuRowKind::Checked } else { widgets::MenuRowKind::Unchecked };
    let response = ui.add_enabled_ui(is_available, |ui| widgets::menu_row(ui, kind, None, value, "")).inner;
    if !is_available {
        response.tooltip_when_disabled("This combination is not available for every selected instance.");
        false
    } else if response.clicked() {
        ui.close();
        !is_current
    } else {
        false
    }
}

type Action = Result<Vec<DesignOp>, String>;

fn updates(items: &[&Item], props: impl Fn(&Item) -> NodeProps) -> Vec<DesignOp> {
    items
        .iter()
        .map(|item| {
            DesignOp::Update(UpdateOp {
                node: NodeRef::Id(item.id),
                props: props(item),
            })
        })
        .collect()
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
    range: RangeInclusive<f32>,
) -> Option<Result<f32, String>> {
    field(ui, label, value.map(|value| value.to_string()), "0")
        .map(|text| evaluate_number(&text, label, value, &range))
}

fn number_edit(
    ui: &mut egui::Ui,
    items: &[&Item],
    label: &str,
    range: RangeInclusive<f32>,
    get: impl Fn(&Item) -> f32,
    props: impl Fn(&Item, f32) -> NodeProps,
) -> Option<Action> {
    let value = uniform(items, &get).map(|value| value.to_string());
    let expression = field(ui, label, value, "0")?;
    Some(number_updates(
        items,
        &expression,
        label,
        &range,
        get,
        props,
    ))
}

fn number_updates(
    items: &[&Item],
    expression: &str,
    label: &str,
    range: &RangeInclusive<f32>,
    get: impl Fn(&Item) -> f32,
    props: impl Fn(&Item, f32) -> NodeProps,
) -> Action {
    items
        .iter()
        .map(|item| {
            let value = evaluate_number(expression, label, Some(get(item)), range)?;
            Ok(DesignOp::Update(UpdateOp {
                node: NodeRef::Id(item.id),
                props: props(item, value),
            }))
        })
        .collect()
}

fn evaluate_number(
    expression: &str,
    label: &str,
    old: Option<f32>,
    range: &RangeInclusive<f32>,
) -> Result<f32, String> {
    let text = expression.trim();
    let is_relative = text
        .get(..5)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("mixed"))
        || text
            .strip_suffix('%')
            .is_some_and(|value| value.trim_end().parse::<f64>().is_ok());
    if old.is_none() && is_relative {
        // A smart selection with uneven gaps has no single current gap to use as an operand.
        return Err(format!(
            "{label}: set an absolute value when the gaps differ."
        ));
    }
    let value = widgets::number_entry::evaluate(text, f64::from(old.unwrap_or_default()), false)
        .map_err(|error| format!("{label}: {error}"))?;
    let value = value as f32;
    if !range.contains(&value) {
        return Err(format!(
            "{label} must be from {} to {}.",
            range.start(),
            range.end()
        ));
    }
    Ok(value)
}

/// Keep an edit while it has focus. Enter commits the field; Escape or clicking away discards it.
fn field(
    ui: &mut egui::Ui,
    label: &str,
    value: Option<String>,
    placeholder: &str,
) -> Option<String> {
    let edit = ui.make_persistent_id(("bulk-field", label));
    let draft = ui.data_mut(|data| data.get_temp::<String>(edit));
    let has_draft = draft.is_some();
    let hint = if value.is_some() {
        placeholder
    } else {
        "Mixed"
    };
    let mut draft = draft.or(value).unwrap_or_default();
    let enter = ui.input(|input| input.key_pressed(egui::Key::Enter));
    let response = widgets::property_row(ui, label, |ui| {
        Input::new(&mut draft)
            .id_salt(edit)
            .hint(hint)
            .width(ui.available_width().min(FIELD_WIDTH))
            .show(ui)
    })
    .tooltip("Enter to apply to every selected layer");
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

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::{Transform, v2};

    #[test]
    fn bulk_width_expression_keeps_fractional_differences_and_rejects_an_invalid_batch() {
        let make = |id, width| {
            Item::new(
                id,
                String::new(),
                ItemKind::Rect { radius: 0.0 },
                Transform::new(v2(0.0, 0.0), v2(width, 10.0)),
            )
        };
        let layers = [&make(1, 41.5), &make(2, 70.0)];
        let width = |item: &Item| item.transform.size.x;
        let set = |_: &Item, value| NodeProps {
            width: Some(Dimension::Fixed(value)),
            ..NodeProps::default()
        };
        let edit = |expression| number_updates(&layers, expression, "Width", &(1.0..=180.0), width, set);
        let changes = edit("Mixed+100.25").unwrap();
        let result: Vec<_> = changes
            .iter()
            .filter_map(|op| match op {
                DesignOp::Update(update) => update.props.width,
                _ => None,
            })
            .collect();
        assert_eq!(result, [Dimension::Fixed(141.75), Dimension::Fixed(170.25)]);
        assert!(edit("Mixed+120").is_err());
    }
}

//! The Variables section of the design properties panel (Figma's "Apply variable" on number fields): for the
//! selected node, a select per property that can follow a variable — corner radius, auto layout gap and padding,
//! font size, visibility — and the text style of a text. Picking a variable binds it; "None" keeps the value it has
//! now as a plain one. Colours bind on their own rows (`tokens.rs`).
//!
//! Every pick is one `design_apply` update (`"$name"`, or the plain value), as agents send it.

use super::super::section;
use crate::app::FrankApp;
use crate::canvas;
use crate::widgets::{self, SelectOption};
use eframe::egui;
use fc_core::design_tree::apply::UpdateOp;
use fc_core::design_tree::spec::{BoolValue, NumberValue, PaddingValue};
use fc_core::design_tree::{DesignApply, DesignCommand, DesignOp, NodeProps, NodeRef};
use fc_core::variables::{Palette, TokenBindings, VariableKind};
use fc_core::{Command, Item, ItemKind};

/// Width of a binding's select (screen points).
const SELECT_WIDTH: f32 = 136.0;
/// The first option of every select: no variable.
const NONE_LABEL: &str = "None";

/// A property a variable can drive, and how to write it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Bindable {
    Radius,
    Gap,
    Padding,
    FontSize,
    Visible,
}

impl Bindable {
    fn label(self) -> &'static str {
        match self {
            Bindable::Radius => "Radius",
            Bindable::Gap => "Gap",
            Bindable::Padding => "Padding",
            Bindable::FontSize => "Font size",
            Bindable::Visible => "Visible",
        }
    }

    fn kind(self) -> VariableKind {
        match self {
            Bindable::Visible => VariableKind::Boolean,
            Bindable::Radius | Bindable::Gap | Bindable::Padding | Bindable::FontSize => VariableKind::Number,
        }
    }

    fn bound(self, tokens: &TokenBindings) -> Option<&str> {
        let binding = match self {
            Bindable::Radius => &tokens.radius,
            Bindable::Gap => &tokens.gap,
            Bindable::Padding => &tokens.padding,
            Bindable::FontSize => &tokens.font_size,
            Bindable::Visible => &tokens.visible,
        };
        binding.as_deref()
    }
}

/// The properties of `item` a variable can drive.
fn bindables(item: &Item) -> Vec<Bindable> {
    let mut found = vec![Bindable::Visible];
    match &item.kind {
        ItemKind::Rect { .. } => found.push(Bindable::Radius),
        ItemKind::Frame(data) => {
            found.push(Bindable::Radius);
            if data.layout.is_some() {
                found.extend([Bindable::Gap, Bindable::Padding]);
            }
        }
        ItemKind::Text { .. } => found.push(Bindable::FontSize),
        _ => {}
    }
    found
}

/// The section, when the project has variables or text styles.
pub(super) fn section_for(app: &mut FrankApp, ui: &mut egui::Ui, item: &Item, palette: &Palette) {
    if palette.is_empty() {
        return;
    }
    let tokens = item.tokens.clone().unwrap_or_default();
    let mut update: Option<NodeProps> = None;
    section(ui, "Variables", |ui| {
        if matches!(item.kind, ItemKind::Text { .. }) && !palette.text_styles.is_empty() {
            update = update.take().or_else(|| text_style_row(ui, item, &tokens, palette));
        }
        for bindable in bindables(item) {
            let mut names: Vec<&str> = palette
                .variables
                .values()
                .filter(|variable| variable.kind == bindable.kind())
                .map(|variable| variable.name.as_str())
                .collect();
            if names.is_empty() {
                continue;
            }
            names.sort_unstable();
            if let Some(props) = binding_row(ui, item, bindable, bindable.bound(&tokens), &names) {
                update = Some(props);
            }
        }
    });
    if let Some(props) = update {
        let op = DesignOp::Update(UpdateOp { node: NodeRef::Id(item.id), props });
        let apply = DesignApply { board: app.current, ops: vec![op] };
        canvas::emit(app, Command::Design(DesignCommand::Apply(apply)));
    }
}

/// A select of the project's text styles; returns the update when another was picked.
fn text_style_row(ui: &mut egui::Ui, item: &Item, tokens: &TokenBindings, palette: &Palette) -> Option<NodeProps> {
    let mut names: Vec<&str> = palette.text_styles.keys().map(String::as_str).collect();
    names.sort_unstable();
    let current = tokens.text_style.as_deref().and_then(|name| names.iter().position(|known| *known == name));
    let mut picked = current.map_or(0, |index| index + 1);
    let options = options(&names);
    let changed = widgets::property_row(ui, "Text style", |ui| {
        widgets::select(ui, ("fc-text-style", item.id), &mut picked, &options, SELECT_WIDTH).changed()
    });
    if !changed {
        return None;
    }
    let name = picked.checked_sub(1).map_or(String::new(), |index| names[index].to_owned());
    Some(NodeProps { text_style: Some(name), ..NodeProps::default() })
}

/// "None" then each name, valued by position (0 = none).
fn options<'a>(names: &[&'a str]) -> Vec<SelectOption<'a, usize>> {
    let mut options = vec![SelectOption { value: 0, label: NONE_LABEL }];
    options.extend(names.iter().enumerate().map(|(index, name)| SelectOption { value: index + 1, label: *name }));
    options
}

/// A select of the variables that can drive `bindable`; returns the update when another was picked.
fn binding_row(
    ui: &mut egui::Ui,
    item: &Item,
    bindable: Bindable,
    bound: Option<&str>,
    names: &[&str],
) -> Option<NodeProps> {
    let current = bound.and_then(|name| names.iter().position(|known| *known == name));
    let mut picked = current.map_or(0, |index| index + 1);
    let options = options(names);
    let changed = widgets::property_row(ui, bindable.label(), |ui| {
        widgets::select(ui, ("fc-binding", item.id, bindable.label()), &mut picked, &options, SELECT_WIDTH).changed()
    });
    if !changed {
        return None;
    }
    let variable = picked.checked_sub(1).map(|index| format!("${}", names[index]));
    Some(props_for(item, bindable, variable))
}

/// The update that binds `variable`, or (for `None`) keeps the current value as a plain one.
fn props_for(item: &Item, bindable: Bindable, variable: Option<String>) -> NodeProps {
    let number = |value: f32| match &variable {
        Some(name) => NumberValue::Variable(name.clone()),
        None => NumberValue::Number(value),
    };
    let mut props = NodeProps::default();
    match (bindable, &item.kind) {
        (Bindable::Radius, ItemKind::Rect { radius }) => props.radius = Some(number(*radius)),
        (Bindable::Radius, ItemKind::Frame(data)) => props.radius = Some(number(data.radius)),
        (Bindable::Gap, ItemKind::Frame(data)) => {
            props.gap = Some(number(data.layout.as_ref().map_or(0.0, |layout| layout.gap)));
        }
        (Bindable::Padding, ItemKind::Frame(data)) => {
            let top = data.layout.as_ref().map_or(0.0, |layout| layout.padding.top);
            props.padding = Some(PaddingValue::All(number(top)));
        }
        (Bindable::FontSize, ItemKind::Text { font_size, .. }) => props.font_size = Some(number(*font_size)),
        (Bindable::Visible, _) => {
            props.visible = Some(match &variable {
                Some(name) => BoolValue::Variable(name.clone()),
                None => BoolValue::Bool(!item.is_hidden),
            });
        }
        _ => {}
    }
    props
}

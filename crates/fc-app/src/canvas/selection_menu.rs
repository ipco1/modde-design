//! Context-menu sections for creating next to, selecting from and sizing the selection (DR4.1.5, DR4.2.4,
//! DR4.2.5, DR4.4.2). Select › sits at the item menu's top level; Same size › and Add next live in Arrange ›
//! (`arrange_menu::section`).

use super::create::{self, NextLink};
use super::menu::{entry, submenu};
use super::select;
use crate::app::FrankApp;
use eframe::egui;
use fc_core::arrange::selection::SelectionRule;
use fc_core::ids::LabelId;
use fc_core::place::{Dimension, PlaceCommand, PlaceMatchSize, SizeSource};
use fc_core::select::find_items;
use fc_core::{Command, Id};
use std::collections::HashSet;
use std::ops::ControlFlow;
use crate::i18n::trf;

/// Most kinds and labels the Select submenu lists, so a mixed selection of a big board keeps the menu short.
const MAX_SELECT_ENTRIES: usize = 8;

/// "Add next" and "Add next with arrow" for a single selected item (Shift+Enter, Ctrl+Enter).
pub fn create_next(app: &mut FrankApp, ui: &mut egui::Ui) -> ControlFlow<()> {
    if app.sel.single().is_none() {
        return ControlFlow::Continue(());
    }
    if entry(ui, "Add next", "Shift+Enter") {
        ui.close();
        create::create_next(app, NextLink::None);
    }
    if entry(ui, "Add next with arrow", "Ctrl+Enter") {
        ui.close();
        create::create_next(app, NextLink::Arrow);
    }
    ControlFlow::Continue(())
}

/// "Select ▸": a selected wall's cards, every item of a selected kind, every item with a selected item's label.
pub fn select(app: &mut FrankApp, ui: &mut egui::Ui) -> ControlFlow<()> {
    let kinds = selected_kinds(app);
    let labels = selected_labels(app);
    let wall_cards = select::selected_wall_cards(app);
    let picked = submenu(ui, "Select", true, |ui| {
        let mut picked: Option<Vec<Id>> = None;
        if crate::design::is_design_board(app) && let Some(rule) = design_rule(app, ui) {
            ui.close();
            if let Err(error) = crate::design::pick::select_by(app, rule) {
                app.status = error.0;
            }
            return None;
        }
        if !wall_cards.is_empty() && entry(ui, "Cards in the wall", "Ctrl+A") {
            picked = Some(wall_cards.clone());
        }
        for kind in &kinds {
            if entry(ui, &trf("Every {}", &[&kind]), "") {
                picked = Some(find_items(&app.doc, Some(kind), None));
            }
        }
        for (label, name) in &labels {
            if entry(ui, &trf("Label: {}", &[&name]), "") {
                picked = Some(find_items(&app.doc, None, Some(*label)));
            }
        }
        if entry(ui, "Everything", "Ctrl+A") {
            picked = Some(app.doc.items.iter().map(|item| item.id).collect());
        }
        picked
    })
    .flatten();
    if let Some(items) = picked {
        ui.close();
        app.sel.items = items;
        app.sel.link = None;
    }
    ControlFlow::Continue(())
}

/// Short Design menu: property matches only apply when there is one reference layer.
fn design_rule(app: &FrankApp, ui: &mut egui::Ui) -> Option<SelectionRule> {
    // ponytail: Property matches stay in the selected layer's sibling context; visual matches can cross variants.
    if !app.sel.items.is_empty() && entry(ui, "Invert selection", "") {
        return Some(SelectionRule::Invert);
    }
    let item = app.sel.single().and_then(|id| app.doc.item(id))?;
    [
        ("Same fill", SelectionRule::SameFill),
        ("Same stroke", SelectionRule::SameStroke),
        ("Same font", SelectionRule::SameFont),
        ("Matching objects", SelectionRule::MatchingObjects),
        ("Matching objects on page", SelectionRule::MatchingPageObjects),
    ]
    .into_iter()
    .find_map(|(label, rule)| (rule.applies_to(item) && entry(ui, label, "")).then_some(rule))
}

/// The kind names of the selected items (as `items_find` takes them), each once, in selection order.
fn selected_kinds(app: &FrankApp) -> Vec<&'static str> {
    let selected: HashSet<Id> = app.sel.items.iter().copied().collect();
    let mut kinds: Vec<&'static str> = Vec::new();
    for item in app.doc.items.iter().filter(|item| selected.contains(&item.id)) {
        let kind = item.kind.label();
        if !kinds.contains(&kind) && kinds.len() < MAX_SELECT_ENTRIES {
            kinds.push(kind);
        }
    }
    kinds
}

/// The project labels on the selected items, with their names, each once.
fn selected_labels(app: &FrankApp) -> Vec<(LabelId, String)> {
    let selected: HashSet<Id> = app.sel.items.iter().copied().collect();
    let mut seen: HashSet<LabelId> = HashSet::new();
    let project_labels = &app.ws.project_info(app.current).labels;
    let mut labels = Vec::new();
    for item in app.doc.items.iter().filter(|item| selected.contains(&item.id)) {
        for label in &item.labels {
            if labels.len() >= MAX_SELECT_ENTRIES || !seen.insert(*label) {
                continue;
            }
            let name = project_labels.iter().find(|known| known.id == *label).map(|known| known.name.clone());
            labels.push((*label, name.unwrap_or_else(|| format!("#{}", label.0))));
        }
    }
    labels
}

/// "Same size ▸" (DR4.4.2): the selected items take the largest width, height or both. Shown for two or more
/// items outside walls.
pub fn same_size(app: &mut FrankApp, ui: &mut egui::Ui) -> ControlFlow<()> {
    let free = free_items(app);
    if free.len() < 2 {
        return ControlFlow::Continue(());
    }
    let entries = [
        ("Same width", Dimension::Width),
        ("Same height", Dimension::Height),
        ("Same width and height", Dimension::Both),
    ];
    let picked = submenu(ui, "Same size", true, |ui| {
        entries.into_iter().find_map(|(label, dimension)| entry(ui, label, "").then_some(dimension))
    })
    .flatten();
    if let Some(dimension) = picked {
        ui.close();
        let matching = PlaceMatchSize { board: app.current, items: free, dimension, to: SizeSource::Largest };
        // A refusal (a locked item) shows on the status line.
        super::emit(app, Command::Place(PlaceCommand::MatchSize(matching)));
    }
    ControlFlow::Continue(())
}

/// The selected items that aren't stacked in a wall and aren't locked, in selection order.
fn free_items(app: &FrankApp) -> Vec<Id> {
    let selected: HashSet<Id> = app.sel.items.iter().copied().collect();
    let is_free: HashSet<Id> = app
        .doc
        .items
        .iter()
        .filter(|item| selected.contains(&item.id) && item.parent.is_none() && !item.is_locked)
        .map(|item| item.id)
        .collect();
    app.sel.items.iter().copied().filter(|id| is_free.contains(id)).collect()
}

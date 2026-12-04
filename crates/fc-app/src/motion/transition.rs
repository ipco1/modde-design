//! The properties panel's *Variant transition* section (spec MO16.2, pen `Props/VariantTransition` in frame
//! `EOAAw`): on the composition of a main that is a variant of a set, the user lists the variants it goes to, each
//! with a length and an easing, and *Write keys* sends one `variant_transition` (the same operation agents use),
//! whose keys come from the variants themselves. What can't animate comes back as notes under the button.
//!
//! The step list is UI state (`TransitionDraft`): the model only keeps the keys it writes, like After Effects
//! keeps keyframes and not the command that made them.

use crate::app::FrankApp;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize, SelectOption};
use eframe::egui::{self, Ui};
use fc_core::components::{self, ComponentRole, Tree};
use fc_core::design_tree::NodeRef;
use fc_core::motion::{Composition, MotionOp};
use fc_core::motion::apply::{TransitionStep, VariantTransition};
use fc_core::motion::easing::{Easing, EasingPreset};
use fc_core::motion::{MotionApply, MotionCommand};
use fc_core::{Command, Document, Id};
use std::collections::BTreeMap;

/// The step's select: what the 136 point field column leaves beside the remove button.
const STEP_SELECT_WIDTH: f32 = 88.0;
const LENGTH_WIDTH: f32 = 64.0;
/// A new step's length: MOA4's hover, the length the kit's frame shows.
pub const NEW_STEP_MS: f32 = 150.0;
const MAX_STEP_MS: f32 = 10_000.0;
/// The easings a step offers, by label.
const EASINGS: [(&str, EasingPreset); 6] = [
    ("Ease out", EasingPreset::EaseOut),
    ("Ease in", EasingPreset::EaseIn),
    ("Ease in out", EasingPreset::EaseInOut),
    ("Linear", EasingPreset::Linear),
    ("Spring", EasingPreset::Spring),
    ("Hold", EasingPreset::Hold),
];

/// The steps being written for one main's composition.
#[derive(Clone, Debug, Default)]
pub struct TransitionDraft {
    /// The main the steps are for; another main starts an empty list.
    pub main: Option<Id>,
    pub steps: Vec<DraftStep>,
    /// What the last *Write keys* could not animate.
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DraftStep {
    /// The variant main it goes to.
    pub target: Id,
    pub duration_ms: f32,
    pub easing: EasingPreset,
}

/// The variants of the set `main` is in (`main` included), in layer order; empty when it isn't a variant.
pub fn variants(doc: &Document, main: Id) -> Vec<Id> {
    let tree = Tree::of(doc);
    let Some(set) = tree.parent.get(&main).copied() else { return Vec::new() };
    if !matches!(doc.item(set).and_then(components::role), Some(ComponentRole::Set(_))) {
        return Vec::new();
    }
    let is_main = |id: &&Id| doc.item(**id).is_some_and(components::is_main);
    tree.children_of(set).iter().filter(is_main).copied().collect()
}

/// The variants `main` can go to, each named by the values that differ from `main`'s ("state = hover"), for the
/// browser's "Transition to variant ›".
pub fn targets(doc: &Document, main: Id) -> Vec<(Id, String)> {
    let from = variant_values(doc, main);
    variants(doc, main)
        .into_iter()
        .filter(|target| *target != main)
        .map(|target| {
            let values = variant_values(doc, target);
            let differing: Vec<String> = values
                .iter()
                .filter(|(property, value)| from.get(*property) != Some(*value))
                .map(|(property, value)| format!("{property} = {value}"))
                .collect();
            (target, differing.join(", "))
        })
        .collect()
}

/// Writes a one-step transition from `main` to `target` (the browser's pick: `NEW_STEP_MS`, ease out) and keeps
/// the step in the section's draft, so the properties panel shows what was written; `false` if it was refused.
pub fn write_one_step(app: &mut FrankApp, main: Id, target: Id) -> bool {
    let step = DraftStep { target, duration_ms: NEW_STEP_MS, easing: EasingPreset::EaseOut };
    app.motion_ui.transition = TransitionDraft { main: Some(main), steps: vec![step], notes: Vec::new() };
    write_keys(app, main)
}

fn variant_values(doc: &Document, main: Id) -> BTreeMap<String, String> {
    match doc.item(main).and_then(components::role) {
        Some(ComponentRole::Main(component)) => component.variant.clone(),
        _ => BTreeMap::new(),
    }
}

/// `variant_transition` through the draft's steps, into `composition` (`Composition::id` of one of a main's
/// compositions; a main's own id names its default, and a main without one gets one): each step's `to` is the
/// target variant's values, so the core lays them over the variant before and lands on the target.
pub fn operation(doc: &Document, composition: Id, steps: &[DraftStep]) -> MotionOp {
    let steps = steps
        .iter()
        .map(|step| TransitionStep {
            to: variant_values(doc, step.target),
            duration_ms: Some(step.duration_ms.into()),
            easing: Some(Easing::Preset(step.easing).into()),
            delay_ms: None,
        })
        .collect();
    MotionOp::VariantTransition(VariantTransition {
        composition: Some(NodeRef::Id(composition)),
        steps,
        ..Default::default()
    })
}

/// Sends the draft as one command into `composition` (see [`operation`]) and keeps its notes; `false` if it was
/// refused.
pub fn write_keys(app: &mut FrankApp, composition: Id) -> bool {
    let steps = app.motion_ui.transition.steps.clone();
    let op = operation(&app.doc, composition, &steps);
    let command = Command::Motion(MotionCommand::Apply(MotionApply { board: app.current, ops: vec![op] }));
    match app.dispatch(command) {
        Ok(outcome) => {
            app.motion_ui.transition.notes = outcome.notes;
            true
        }
        Err(_) => false,
    }
}

/// The section, on the composition of a variant main; nothing for other compositions.
pub fn section(app: &mut FrankApp, ui: &mut Ui, composition: &Composition) {
    let main = composition.frame;
    let variants = variants(&app.doc, main);
    if variants.len() < 2 {
        return;
    }
    if app.motion_ui.transition.main != Some(main) {
        app.motion_ui.transition = TransitionDraft { main: Some(main), ..Default::default() };
    }
    let wants_step = widgets::section_header(ui, "Variant transition", Some((Icon::Plus, "Add a step")))
        .is_some_and(|response| response.clicked());
    let from = app.doc.item(main).map(|item| item.name.clone()).unwrap_or_default();
    widgets::property_row(ui, "From", |ui| {
        ui.label(egui::RichText::new(from).font(theme::medium(theme::UI_XS)).color(theme::text_primary()));
    });
    let labels: Vec<(Id, String)> = variants
        .iter()
        .map(|id| (*id, app.doc.item(*id).map(|item| item.name.clone()).unwrap_or_default()))
        .collect();
    let mut draft = app.motion_ui.transition.clone();
    let mut removed = None;
    for (index, step) in draft.steps.iter_mut().enumerate() {
        step_rows(ui, index, step, &labels, &mut removed);
    }
    if let Some(index) = removed {
        draft.steps.remove(index);
    }
    let mut wants_write = false;
    let mut wants_add = wants_step;
    ui.horizontal(|ui| {
        wants_add |= widgets::button(ui, ButtonKind::Ghost, ButtonSize::Small, Some(Icon::Plus), "Add step").clicked();
        let can_write = !draft.steps.is_empty();
        let write = ui.add_enabled_ui(can_write, |ui| {
            widgets::button(ui, ButtonKind::Primary, ButtonSize::Small, None, "Write keys")
                .on_hover_text("Write the keys from the variants (every instance plays them)")
        });
        wants_write = write.inner.clicked();
    });
    if wants_add {
        let previous = draft.steps.last().map_or(main, |step| step.target);
        let next = variants.iter().copied().find(|id| *id != previous && *id != main).unwrap_or(previous);
        draft.steps.push(DraftStep { target: next, duration_ms: NEW_STEP_MS, easing: EasingPreset::EaseOut });
    }
    if draft.steps.is_empty() {
        hint(ui, "Add a step and pick the variant it goes to. The keys come from the variants.");
    }
    for note in &draft.notes {
        hint(ui, note);
    }
    app.motion_ui.transition = draft;
    if wants_write {
        write_keys(app, composition.id());
    }
}

fn step_rows(ui: &mut Ui, index: usize, step: &mut DraftStep, labels: &[(Id, String)], removed: &mut Option<usize>) {
    let options: Vec<SelectOption<'_, Id>> =
        labels.iter().map(|(id, label)| SelectOption { value: *id, label: label.as_str() }).collect();
    widgets::property_row(ui, &format!("Step {}", index + 1), |ui| {
        widgets::select(ui, ("transition-to", index), &mut step.target, &options, STEP_SELECT_WIDTH);
        let remove = widgets::button(ui, ButtonKind::Ghost, ButtonSize::Small, Some(Icon::X), "");
        if remove.on_hover_text("Remove step").clicked() {
            *removed = Some(index);
        }
    });
    let easings: Vec<SelectOption<'_, EasingPreset>> =
        EASINGS.iter().map(|(label, preset)| SelectOption { value: *preset, label }).collect();
    widgets::property_row(ui, "", |ui| {
        let drag = egui::DragValue::new(&mut step.duration_ms).range(1.0..=MAX_STEP_MS).speed(10.0).suffix(" ms");
        widgets::drag_value(ui, drag, LENGTH_WIDTH);
        widgets::select(ui, ("transition-easing", index), &mut step.easing, &easings, LENGTH_WIDTH);
    });
}

fn hint(ui: &mut Ui, text: &str) {
    let text = egui::RichText::new(text).font(theme::regular(theme::UI_XS)).color(theme::text_secondary());
    ui.add(egui::Label::new(text).wrap());
}

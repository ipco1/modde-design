use super::{FIELD_WIDTH, Find};
use crate::{app::FrankApp, theme, widgets};
use eframe::egui::{self, Key};
use fc_core::design_tree::{DesignApply, DesignCommand, DesignOp, NodeRef, ReplaceTextOp, replaceable_text};
use fc_core::{Command, Id};
use crate::i18n::tr;

#[derive(Default)]
pub(super) struct State {
    pub is_open: bool,
    replacement: String,
    feedback: Option<String>,
}

pub(super) enum Action {
    Current,
    All,
}

pub(super) fn controls(ui: &mut egui::Ui, find: &mut Find, is_closed: &mut bool) -> Option<Action> {
    // ponytail: the first match in the current layer is replaced; the counter counts matching layers.
    let mut action = None;
    ui.horizontal(|ui| {
        let field = widgets::Input::new(&mut find.replace.replacement)
            .hint("Replace with")
            .width(FIELD_WIDTH)
            .id_salt("fc-replacement")
            .show(ui);
        if ui.input(|input| input.key_pressed(Key::Escape)) && (field.has_focus() || field.lost_focus()) {
            *is_closed = true;
        }
        if field.changed() {
            find.replace.feedback = None;
        }
        let can_replace = find.found_for.as_ref().is_some_and(|(query, _, _)| *query == find.query)
            && !find.matches().is_empty()
            && find.query != find.replace.replacement;
        if ui.add_enabled(can_replace, egui::Button::new(tr("Replace"))).clicked() {
            action = Some(Action::Current);
        }
        if ui.add_enabled(can_replace, egui::Button::new(tr("Replace all"))).clicked() {
            action = Some(Action::All);
        }
    });
    let help = find.replace.feedback.as_deref().unwrap_or("Case-sensitive · Plain-text layers only");
    ui.colored_label(theme::overlay_text_secondary(), help);
    action
}

pub(super) fn matches(app: &FrankApp, query: &str) -> Vec<(Id, usize)> {
    if query.is_empty() {
        return Vec::new();
    }
    let mut matches: Vec<_> = app
        .doc
        .items
        .iter()
        .enumerate()
        .filter_map(|(index, item)| {
            let text = replaceable_text(item)?;
            text.contains(query).then_some((item.id, index))
        })
        .collect();
    matches.sort_by(|(_, first), (_, second)| {
        let position = |index| app.doc.transform_at(&app.doc.items[index], app.time).aabb().min;
        let first = position(*first);
        let second = position(*second);
        first.y.total_cmp(&second.y).then_with(|| first.x.total_cmp(&second.x))
    });
    matches
}

pub(super) fn apply(app: &mut FrankApp, find: &mut Find, action: Action) {
    let node = match action {
        Action::Current => {
            let Some(id) = find.current_item() else { return };
            Some(NodeRef::Id(id))
        }
        Action::All => None,
    };
    let op = ReplaceTextOp { find: find.query.clone(), replacement: find.replace.replacement.clone(), node };
    let apply = DesignApply { board: app.current, ops: vec![DesignOp::ReplaceText(op)] };
    match app.dispatch(Command::Design(DesignCommand::Apply(apply))) {
        Ok(_) => find.replace.feedback = Some("Text replaced".into()),
        Err(error) => find.replace.feedback = Some(error.0),
    }
}

//! Component sets on the canvas (kit `Canvas/ComponentSet` and `Canvas/AddVariant`, C5.3): a dashed violet outline
//! around each set, a violet label with the values (`Type=primary`) above each of its variants, and a round "+" under
//! the selected variant (or set) that adds a variant beside it and puts its value field in edit mode.
//!
//! The list of sets and their labels is rebuilt when the board changes, not per frame. The "+" is one
//! `component_actions::add_variant` (`variant_add`).

use super::component_actions as actions;
use crate::app::FrankApp;
use crate::canvas::paint::Geo;
use crate::icons::{self, Icon};
use crate::theme;
use eframe::egui::{self, Align2, Painter, Pos2, Rect, Sense, Shape, Stroke};
use fc_core::components::{self, ComponentRole};
use fc_core::{BoardId, Id};

/// Dash and gap of a set's outline (screen points).
const DASH: f32 = 4.0;
const DASH_GAP: f32 = 3.0;
/// Space between a set and its outline (screen points), and between a variant and its label.
const OUTLINE_MARGIN: f32 = 12.0;
const LABEL_GAP: f32 = 4.0;
/// Variants narrower than this on screen get no label: it would not fit (screen points).
const MIN_LABELLED_WIDTH: f32 = 48.0;
/// Diameter of the "+" button and its distance below the variant (screen points, 4 px grid).
const ADD_BUTTON_SIZE: f32 = 24.0;
const ADD_BUTTON_GAP: f32 = 8.0;

/// A set on the board and its variants with their labels.
#[derive(Clone, Debug, PartialEq)]
struct SetView {
    id: Id,
    variants: Vec<(Id, String)>,
}

/// The canvas state of component sets (`DesignState::component_sets`).
#[derive(Debug, Default)]
pub struct SetOverlayState {
    key: Option<(BoardId, u64)>,
    sets: Vec<SetView>,
    /// The variant just added: its value field takes the keyboard focus the next time its panel is drawn.
    pub focus_value_of: Option<Id>,
}

impl SetOverlayState {
    /// Whether `variant`'s value field should take the focus now; asking clears the wish.
    pub fn take_focus(&mut self, variant: Id) -> bool {
        let is_wanted = self.focus_value_of == Some(variant);
        if is_wanted {
            self.focus_value_of = None;
        }
        is_wanted
    }

    /// The sets as the canvas draws them: the set and its variants' labels.
    #[cfg(test)]
    pub fn labels_for_test(&self) -> Vec<(Id, Vec<String>)> {
        self.sets
            .iter()
            .map(|set| (set.id, set.variants.iter().map(|(_, label)| label.clone()).collect()))
            .collect()
    }

    fn refresh(&mut self, app_board: BoardId, revision: u64, doc: &fc_core::Document) {
        if self.key == Some((app_board, revision)) {
            return;
        }
        self.key = Some((app_board, revision));
        self.sets = doc
            .items
            .iter()
            .filter(|item| matches!(item.component, Some(ComponentRole::Set(_))) && components::linked(item).is_none())
            .map(|set| SetView {
                id: set.id,
                variants: variants_with_labels(doc, set.id),
            })
            .collect();
    }
}

/// "Type=primary, State=default": a variant's values as its label on the canvas.
fn variants_with_labels(doc: &fc_core::Document, set: Id) -> Vec<(Id, String)> {
    doc.items
        .iter()
        .filter(|item| item.frame == Some(set) && item.group.is_none())
        .filter_map(|item| match &item.component {
            Some(ComponentRole::Main(main)) => {
                let values: Vec<String> = main
                    .variant
                    .iter()
                    .map(|(name, value)| format!("{name}={value}"))
                    .collect();
                Some((item.id, values.join(", ")))
            }
            _ => None,
        })
        .collect()
}

/// Draws the sets' outlines and labels and the "+" button. Called with the canvas's painter.
pub fn show(app: &mut FrankApp, ui: &mut egui::Ui, painter: &Painter, rect: Rect) {
    let (board, revision) = (app.current, app.doc_revision);
    app.design_ui.component_sets.refresh(board, revision, &app.doc);
    paint_sets(app, painter, rect);
    let Some(target) = add_target(app) else { return };
    let Some(item) = app.doc.item(target) else { return };
    let transform = app.doc.transform_at(item, app.time);
    let screen = Geo::new(&app.canvas.cam, rect, &transform).full();
    let center = Pos2::new(
        screen.center().x,
        screen.bottom() + ADD_BUTTON_GAP + ADD_BUTTON_SIZE / 2.0,
    );
    if !rect.contains(center) {
        return;
    }
    let button = Rect::from_center_size(center, egui::Vec2::splat(ADD_BUTTON_SIZE));
    let ctx = ui.ctx().clone();
    let area = egui::Area::new(egui::Id::unique("fc-add-variant"))
        .order(egui::Order::Foreground)
        .fixed_pos(button.min)
        .show(&ctx, |ui| {
            let (rect, response) = ui.allocate_exact_size(button.size(), Sense::click());
            let fill = if response.hovered() {
                theme::text_component()
            } else {
                theme::selection_component()
            };
            ui.painter().circle_filled(rect.center(), ADD_BUTTON_SIZE / 2.0, fill);
            let plus = Rect::from_center_size(rect.center(), egui::Vec2::splat(theme::ICON_SIZE));
            icons::paint(ui.painter(), plus, Icon::Plus, theme::palette().icon_on_accent);
            response.on_hover_text("Add variant")
        });
    if area.inner.clicked() {
        actions::add_variant(app, target);
    }
}

/// The variant (or set) the "+" goes under: the single selected main (in a set or not: a lone main becomes a set of
/// two), or a set. `None` otherwise.
fn add_target(app: &FrankApp) -> Option<Id> {
    let id = app.sel.single()?;
    match actions::selection_kind(app)? {
        actions::SelectionKind::Main { .. } | actions::SelectionKind::Set { .. } => Some(id),
        _ => None,
    }
}

fn paint_sets(app: &FrankApp, painter: &Painter, rect: Rect) {
    let cam = app.canvas.cam;
    let violet = theme::selection_component();
    let painter = painter.with_clip_rect(rect);
    for set in &app.design_ui.component_sets.sets {
        let Some(item) = app.doc.item(set.id) else { continue };
        let transform = app.doc.transform_at(item, app.time);
        if transform.rotation != 0.0 {
            continue;
        }
        let frame = Geo::new(&cam, rect, &transform).full();
        if !frame.expand(OUTLINE_MARGIN).intersects(rect) {
            continue;
        }
        let outline = frame.expand(OUTLINE_MARGIN);
        let corners = [
            outline.left_top(),
            outline.right_top(),
            outline.right_bottom(),
            outline.left_bottom(),
            outline.left_top(),
        ];
        painter.extend(Shape::dashed_line(&corners, Stroke::new(1.0, violet), DASH, DASH_GAP));
        for (variant, label) in &set.variants {
            let Some(variant) = app.doc.item(*variant) else {
                continue;
            };
            let transform = app.doc.transform_at(variant, app.time);
            let bounds = Geo::new(&cam, rect, &transform).full();
            if bounds.width() < MIN_LABELLED_WIDTH || label.is_empty() {
                continue;
            }
            let at = Pos2::new(bounds.left(), bounds.top() - LABEL_GAP);
            painter.with_clip_rect(rect).text(
                at,
                Align2::LEFT_BOTTOM,
                label,
                theme::regular(theme::UI_XS),
                theme::text_component(),
            );
        }
    }
}

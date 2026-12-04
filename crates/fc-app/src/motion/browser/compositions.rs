//! The browser's rows for a frame with several compositions (MO1.3; pen `Motion · MOA8`, section 1): under the
//! frame's thumbnail, one row per composition (the default first, with a *Default* tag), each with its length and
//! fps, then "New composition". A click opens the composition in its tab; double-click or F2 renames it in place;
//! the row's menu (right-click or its … button) opens, renames, duplicates, makes it the default, queues it or
//! deletes it. Every change is a `motion_apply` operation sent by `edit.rs`.

use super::FrameAction;
use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::shortcuts::{hint, with_hint};
use crate::theme;
use crate::widgets::{self, IconButtonSize, MenuRowKind};
use eframe::egui::{self, Align2, Rect, Sense, Ui, Vec2, pos2, vec2};
use fc_core::Id;

/// Row height and the indent of a composition under its frame (points), as in the pen.
const ROW_HEIGHT: f32 = 40.0;
const ADD_ROW_HEIGHT: f32 = 32.0;
const INDENT: f32 = 24.0;
const ICON_GAP: f32 = 6.0;
const TAG_PADDING: f32 = 4.0;
const MENU_WIDTH: f32 = 200.0;

/// The browser's composition row being renamed, with the text typed so far.
#[derive(Clone, Debug, PartialEq)]
pub struct Renaming {
    pub composition: Id,
    pub name: String,
}

/// One composition of the frame, as its row shows it.
struct RowView {
    id: Id,
    name: String,
    meta: String,
    is_default: bool,
}

/// The rows of `frame`'s compositions, when it has more than one, and "New composition".
pub(super) fn rows(app: &mut FrankApp, ui: &mut Ui, frame: Id) -> Option<FrameAction> {
    let views: Vec<RowView> = app
        .doc
        .timeline
        .compositions_of(frame)
        .enumerate()
        .map(|(index, composition)| RowView {
            id: composition.id(),
            name: composition.name.clone(),
            meta: format!("{:.1} s · {:.0} fps", composition.duration_ms / 1_000.0, composition.fps),
            is_default: index == 0,
        })
        .collect();
    if views.len() < 2 {
        return None;
    }
    let mut action = None;
    for view in &views {
        let picked = if app.motion_ui.renaming.as_ref().is_some_and(|renaming| renaming.composition == view.id) {
            rename_row(app, ui)
        } else {
            row(app, ui, view)
        };
        action = action.or(picked);
    }
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ADD_ROW_HEIGHT), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, theme::RADIUS_MD, theme::palette().bg_hover);
    }
    let icon = Rect::from_center_size(pos2(rect.left() + INDENT + 2.0, rect.center().y), Vec2::splat(theme::ICON_SIZE));
    icons::paint(ui.painter(), icon, Icon::Plus, theme::icon_secondary());
    let label_pos = pos2(icon.right() + ICON_GAP, rect.center().y);
    let font = theme::regular(theme::UI_SM);
    ui.painter().text(label_pos, Align2::LEFT_CENTER, "New composition", font, theme::text_secondary());
    if response.on_hover_text(with_hint("Another named animation of this frame", "motion.new_composition")).clicked() {
        action = Some(FrameAction::AddComposition(frame));
    }
    action
}

fn row(app: &FrankApp, ui: &mut Ui, view: &RowView) -> Option<FrameAction> {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    let is_open = app.motion_ui.active == Some(view.id);
    let painter = ui.painter();
    if is_open {
        painter.rect_filled(rect, theme::RADIUS_MD, theme::accent_subtle());
    } else if response.hovered() {
        painter.rect_filled(rect, theme::RADIUS_MD, theme::palette().bg_hover);
    }
    let icon_color = if is_open { theme::accent() } else { theme::icon_secondary() };
    let icon = Rect::from_center_size(pos2(rect.left() + INDENT + 2.0, rect.center().y), Vec2::splat(theme::ICON_SIZE));
    icons::paint(painter, icon, Icon::FilmSlate, icon_color);
    let text_left = icon.right() + ICON_GAP;
    let name_galley = painter.layout_no_wrap(view.name.clone(), theme::regular(theme::UI_SM), theme::text_primary());
    let name_pos = pos2(text_left, rect.center().y - name_galley.size().y);
    let name_width = name_galley.size().x;
    painter.with_clip_rect(rect).galley(name_pos, name_galley, theme::text_primary());
    if view.is_default {
        default_tag(painter, pos2(text_left + name_width + TAG_PADDING, rect.center().y - 1.0));
    }
    let meta_pos = pos2(text_left, rect.center().y + 1.0);
    painter.text(meta_pos, Align2::LEFT_TOP, &view.meta, theme::regular(theme::UI_XS), theme::text_secondary());
    let mut action = None;
    let more_rect = Rect::from_center_size(pos2(rect.right() - 14.0, rect.center().y), Vec2::splat(24.0));
    let popup_id = response.id.with("more-menu");
    let is_menu_open = egui::Popup::is_id_open(ui.ctx(), popup_id);
    if response.hovered() || is_open || is_menu_open {
        let mut more_ui = ui.new_child(egui::UiBuilder::new().max_rect(more_rect));
        let more = widgets::icon_button(&mut more_ui, Icon::DotsThree, IconButtonSize::Small, false, "More");
        egui::Popup::menu(&more).id(popup_id).frame(widgets::menu_frame()).width(MENU_WIDTH).show(|ui| {
            if let Some(picked) = menu(ui, view) {
                action = Some(picked);
                ui.close();
            }
        });
    }
    if response.double_clicked() {
        action = Some(FrameAction::BeginRename(view.id, view.name.clone()));
    } else if response.clicked() {
        action = Some(FrameAction::PreviewComposition(view.id));
    }
    response.context_menu(|ui| {
        ui.set_min_width(MENU_WIDTH);
        if let Some(picked) = menu(ui, view) {
            action = Some(picked);
            ui.close();
        }
    });
    action
}

/// The row's menu (pen `Motion · MOA8`, section 3; always dark like every menu).
fn menu(ui: &mut Ui, view: &RowView) -> Option<FrameAction> {
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    let mut action = None;
    if widgets::menu_row(ui, MenuRowKind::Default, None, "Open", "").clicked() {
        action = Some(FrameAction::OpenComposition(view.id));
    }
    if widgets::menu_row(ui, MenuRowKind::Default, None, "Rename", "").clicked() {
        action = Some(FrameAction::BeginRename(view.id, view.name.clone()));
    }
    if widgets::menu_row(ui, MenuRowKind::Default, None, "Duplicate", &hint("motion.duplicate_composition")).clicked() {
        action = Some(FrameAction::DuplicateComposition(view.id));
    }
    if view.is_default {
        // The default can't be unset: making another one the default takes its place.
        ui.add_enabled_ui(false, |ui| widgets::menu_row(ui, MenuRowKind::Checked, None, "Default composition", ""));
    } else if widgets::menu_row(ui, MenuRowKind::Default, None, "Set as default", "").clicked() {
        action = Some(FrameAction::MakeDefault(view.id));
    }
    widgets::menu_separator(ui);
    let queue_keys = hint("motion.add_to_render_queue");
    if widgets::menu_row(ui, MenuRowKind::Default, None, "Add to render queue", &queue_keys).clicked() {
        action = Some(FrameAction::QueueComposition(view.id));
    }
    widgets::menu_separator(ui);
    if widgets::menu_row(ui, MenuRowKind::Danger, None, "Delete", "").clicked() {
        action = Some(FrameAction::DeleteComposition(view.id));
    }
    action
}

/// The small outlined *Default* tag after the default composition's name; `left_bottom` is its baseline corner.
fn default_tag(painter: &egui::Painter, left_bottom: egui::Pos2) {
    let galley = painter.layout_no_wrap("Default".to_owned(), theme::medium(theme::UI_XS), theme::text_secondary());
    let size = galley.size() + vec2(2.0 * TAG_PADDING, 0.0);
    let tag = Rect::from_min_size(pos2(left_bottom.x, left_bottom.y - size.y), size);
    let stroke = egui::Stroke::new(1.0, theme::border());
    painter.rect_stroke(tag, theme::RADIUS_SM, stroke, egui::StrokeKind::Inside);
    painter.galley(pos2(tag.left() + TAG_PADDING, tag.top()), galley, theme::text_secondary());
}

/// The row of the composition being renamed: a focused field; Enter keeps the name, Esc or a click elsewhere
/// cancels.
fn rename_row(app: &mut FrankApp, ui: &mut Ui) -> Option<FrameAction> {
    let renaming = app.motion_ui.renaming.as_mut()?;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::hover());
    ui.painter().rect_filled(rect, theme::RADIUS_MD, theme::accent_subtle());
    let icon = Rect::from_center_size(pos2(rect.left() + INDENT + 2.0, rect.center().y), Vec2::splat(theme::ICON_SIZE));
    icons::paint(ui.painter(), icon, Icon::FilmSlate, theme::accent());
    let field_rect = Rect::from_min_max(
        pos2(icon.right() + ICON_GAP, rect.top() + 6.0),
        pos2(rect.right() - 4.0, rect.bottom() - 6.0),
    );
    let mut field_ui = ui.new_child(egui::UiBuilder::new().max_rect(field_rect));
    let field = field_ui.add(egui::TextEdit::singleline(&mut renaming.name).desired_width(field_rect.width()));
    if !field.has_focus() && !field.lost_focus() {
        field.request_focus();
    }
    if !field.lost_focus() {
        return None;
    }
    let wants_keep = field_ui.input(|input| input.key_pressed(egui::Key::Enter));
    let finished = app.motion_ui.renaming.take()?;
    if wants_keep && !finished.name.trim().is_empty() {
        return Some(FrameAction::RenameComposition(finished.composition, finished.name.trim().to_owned()));
    }
    None
}

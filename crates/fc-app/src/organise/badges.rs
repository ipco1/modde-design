//! What organisation adds on top of the cards: label pills along a card's bottom-left edge (DR7.4, the v3 tag
//! pills), reaction chips along its bottom-right edge (DR7.5, a click adds or takes off your reaction), the label
//! filter's highlight (DR7.4.6: matching items outlined, the rest dimmed), and the "React ▸" menu.
//!
//! Only the items near the view are visited (the canvas's board index), and only those with labels or reactions
//! draw anything, so an idle board of 1 000 cards costs a few boolean checks per visible card.

use crate::app::FrankApp;
use crate::richtext::emoji;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, MenuRowKind, TooltipExt};
use eframe::egui::{self, Color32, Painter, Rect, RichText, Sense, Stroke, StrokeKind, pos2, vec2};
use fc_core::color::ColorRef;
use fc_core::color::palette::{self, Theme};
use fc_core::command::Command;
use fc_core::ids::{LabelId, PersonId};
use fc_core::model::{Id, Item};
use fc_core::project_info::ProjectInfo;
use fc_core::reactions::{self, ReactionCommand, ReactionSet};
use std::collections::HashMap;

/// Height of a label pill or reaction chip (screen points), on the 4 px grid.
const PILL_HEIGHT: f32 = 20.0;
/// Text inset inside a pill (screen points).
const PILL_PADDING: f32 = 8.0;
/// Gap between pills, and between a card's corner and its first pill (screen points).
const PILL_GAP: f32 = 4.0;
/// Inset of the first pill from the card's side (screen points).
const PILL_INSET: f32 = 8.0;
/// Pill text size (points).
const PILL_TEXT_SIZE: f32 = 11.0;
/// Most label pills on one card; the rest are counted in a "+N" pill.
const MAX_PILLS: usize = 3;
/// Cards narrower than this on screen get no pills or chips (they would cover the card).
const MIN_CARD_WIDTH: f32 = 72.0;
/// How much of the canvas colour covers an item the label filter leaves out.
const FILTER_DIM_OPACITY: f32 = 0.75;
/// Width of the filter's outline around a matching item (screen points).
const FILTER_OUTLINE_WIDTH: f32 = 2.0;
/// Gap between a matching item and the filter's outline (screen points).
const FILTER_OUTLINE_GAP: f32 = 4.0;
/// The first reactions the "React ▸" menu offers, before its full picker.
// ponytail: the set is mine (common reactions plus two for the Halloween content).
const QUICK_REACTIONS: [&str; 6] = ["👍", "❤️", "😂", "😮", "👻", "🎃"];

/// A label's pill fill and the readable text colour on it.
pub fn label_colors(color: ColorRef, project: &ProjectInfo) -> (Color32, Color32) {
    let fill = color.fill(Theme::Light, &project.colors);
    (theme::color(fill, 1.0), theme::color(palette::text_on(fill), 1.0))
}

/// Paints pills, chips and the filter highlight over the items near the view, and handles chip clicks.
pub fn show(app: &mut FrankApp, ui: &egui::Ui, painter: &Painter, rect: Rect) {
    let Some(near) = crate::canvas::items_near_view(app) else { return };
    let cam = app.canvas.cam;
    let screen_rect_of = |item: &Item| {
        let bounds = app.doc.transform_at(item, app.time).aabb();
        Rect::from_min_max(cam.to_screen(rect, bounds.min), cam.to_screen(rect, bounds.max))
    };
    let info = app.ws.project_info(app.current);
    let label_names: HashMap<LabelId, (&str, ColorRef)> =
        info.labels.iter().map(|label| (label.id, (label.name.as_str(), label.color))).collect();
    let mut clicked: Option<(Id, String, bool)> = None;
    for &index in &near {
        let Some(item) = app.doc.items.get(index) else { continue };
        if item.is_hidden || (item.labels.is_empty() && item.reactions.is_empty()) {
            continue;
        }
        let card = screen_rect_of(item);
        if card.width() < MIN_CARD_WIDTH || !card.intersects(rect) {
            continue;
        }
        paint_pills(painter, card, item, &label_names, info);
        if let Some(click) = reaction_chips(ui, painter, card, item, &app.ws.people) {
            clicked = Some(click);
        }
    }
    let visible: Vec<(Id, Rect)> = near
        .iter()
        .filter_map(|index| app.doc.items.get(*index))
        .filter(|item| !item.is_hidden)
        .map(|item| (item.id, screen_rect_of(item)))
        .collect();
    if let Some(matches) = super::labels::filter_matches(app) {
        paint_filter(painter, &visible, matches);
    }
    if let Some((item, emoji, is_mine)) = clicked {
        set_reaction(app, item, if is_mine { None } else { Some(emoji) });
    }
}

/// The item's label pills along its bottom-left edge, half over the card.
fn paint_pills(
    painter: &Painter,
    card: Rect,
    item: &Item,
    label_names: &HashMap<LabelId, (&str, ColorRef)>,
    project: &ProjectInfo,
) {
    let known: Vec<(&str, ColorRef)> = item.labels.iter().filter_map(|label| label_names.get(label).copied()).collect();
    if known.is_empty() {
        return;
    }
    let max_right = card.center().x;
    let mut left = card.left() + PILL_INSET;
    let font = theme::medium(PILL_TEXT_SIZE);
    for (shown, (name, color)) in known.iter().enumerate() {
        let (fill, text_color) = label_colors(*color, project);
        let is_last_room = shown == MAX_PILLS;
        let text = if is_last_room { format!("+{}", known.len() - shown) } else { (*name).to_owned() };
        let (fill, text_color) = if is_last_room { (theme::bg_panel(), theme::text_secondary()) } else { (fill, text_color) };
        let galley = painter.layout_no_wrap(text, font.clone(), text_color);
        let pill_size = vec2(galley.size().x + PILL_PADDING * 2.0, PILL_HEIGHT);
        let pill = Rect::from_min_size(pos2(left, card.bottom() - PILL_HEIGHT * 0.5), pill_size);
        if pill.right() > max_right && shown > 0 {
            break;
        }
        painter.rect(pill, PILL_HEIGHT * 0.5, fill, Stroke::new(1.0, theme::bg_panel()), StrokeKind::Outside);
        painter.galley(pill.min + vec2(PILL_PADDING, (PILL_HEIGHT - galley.size().y) * 0.5), galley, text_color);
        left = pill.right() + PILL_GAP;
        if is_last_room {
            break;
        }
    }
}

/// The item's reaction chips along its bottom-right edge. Returns the chip clicked this frame: the item, the emoji
/// and whether it is the local user's own reaction.
fn reaction_chips(
    ui: &egui::Ui,
    painter: &Painter,
    card: Rect,
    item: &Item,
    people: &[fc_core::project_info::Person],
) -> Option<(Id, String, bool)> {
    let mine = reactions::reaction_of(item, PersonId::LOCAL);
    let font = theme::medium(PILL_TEXT_SIZE);
    let mut right = card.right() - PILL_INSET;
    let mut clicked = None;
    for (index, reaction) in item.reactions.iter().enumerate().rev() {
        let is_mine = mine == Some(reaction.emoji.as_str());
        let label = format!("{} {}", reaction.emoji, reaction.people.len());
        let galley = painter.layout_no_wrap(label, font.clone(), theme::text_primary());
        let width = galley.size().x + PILL_PADDING * 2.0;
        let chip_min = pos2(right - width, card.bottom() - PILL_HEIGHT * 0.5);
        let chip = Rect::from_min_size(chip_min, vec2(width, PILL_HEIGHT));
        if chip.left() < card.center().x && index + 1 < item.reactions.len() {
            break;
        }
        let response = ui.interact(chip, egui::Id::unique(("fc-reaction-chip", item.id, index)), Sense::click());
        let (fill, stroke) = chip_look(is_mine, response.hovered());
        painter.rect(chip, PILL_HEIGHT * 0.5, fill, Stroke::new(1.0, stroke), StrokeKind::Inside);
        painter.galley(chip.min + vec2(PILL_PADDING, (PILL_HEIGHT - galley.size().y) * 0.5), galley, theme::text_primary());
        let names: Vec<&str> = reaction
            .people
            .iter()
            .filter_map(|person| people.iter().find(|known| known.id == *person))
            .map(|known| known.name.as_str())
            .collect();
        if response.tooltip(&names.join(", ")).clicked() {
            clicked = Some((item.id, reaction.emoji.clone(), is_mine));
        }
        right = chip.left() - PILL_GAP;
    }
    clicked
}

/// A chip's fill and outline: the accent for your own reaction, grey otherwise.
fn chip_look(is_mine: bool, is_hovered: bool) -> (Color32, Color32) {
    match (is_mine, is_hovered) {
        (true, _) => (theme::accent_subtle(), theme::accent()),
        (false, true) => (theme::bg_hover(), theme::border_strong()),
        (false, false) => (theme::bg_panel(), theme::border_strong()),
    }
}

/// Dims the visible items without the filtered label and outlines those with it.
fn paint_filter(painter: &Painter, visible: &[(Id, Rect)], matches: &std::collections::HashSet<Id>) {
    let dim = theme::bg_canvas().gamma_multiply(FILTER_DIM_OPACITY);
    for (id, screen) in visible {
        if matches.contains(id) {
            let outline = screen.expand(FILTER_OUTLINE_GAP);
            painter.rect_stroke(outline, 10.0, Stroke::new(FILTER_OUTLINE_WIDTH, theme::accent()), StrokeKind::Outside);
        } else {
            painter.rect_filled(*screen, 0.0, dim);
        }
    }
}

/// Sets the local user's reaction on an item of the open board (`None` takes it off).
pub fn set_reaction(app: &mut FrankApp, item: Id, emoji: Option<String>) {
    let set = ReactionSet { board: app.current, item, emoji, person: None };
    crate::canvas::emit(app, Command::Reaction(ReactionCommand::Set(set)));
}

/// "React ▸" for one selected item: the quick reactions, then the full emoji picker. Picking your own reaction again
/// takes it off.
pub fn react_menu(app: &mut FrankApp, ui: &mut egui::Ui) {
    let Some(id) = app.sel.single() else { return };
    let Some(item) = app.doc.item(id) else { return };
    let mine = reactions::reaction_of(item, PersonId::LOCAL).map(str::to_owned);
    let mut picked: Option<String> = None;
    crate::canvas::menu::submenu(ui, "React", true, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for emoji in QUICK_REACTIONS {
                let is_mine = mine.as_deref() == Some(emoji);
                if quick_reaction(ui, emoji, is_mine).clicked() {
                    picked = Some(emoji.to_owned());
                }
            }
        });
        let width = ui.available_width();
        let search = widgets::Input::search(&mut app.organise_ui.emoji_query).hint("Search emoji").width(width);
        search.id_salt("fc-react-search").show(ui);
        let query = app.organise_ui.emoji_query.clone();
        if let Some(emoji) = emoji::picker(ui, &mut app.organise_ui.emoji_picker, &query) {
            picked = Some(emoji.to_owned());
        }
        let remove = |ui: &mut egui::Ui| {
            widgets::menu_row(ui, MenuRowKind::Danger, Some(Icon::X), "Remove my reaction", "")
        };
        if mine.is_some() && remove(ui).clicked() {
            picked = mine.clone();
        }
    });
    let Some(emoji) = picked else { return };
    ui.close();
    app.organise_ui.emoji_query.clear();
    let is_mine = mine.as_deref() == Some(emoji.as_str());
    set_reaction(app, id, if is_mine { None } else { Some(emoji) });
}

/// Side of a quick reaction button in the React menu, and the emoji's size in it.
const QUICK_REACTION_SIDE: f32 = 32.0;
const QUICK_REACTION_EMOJI_SIZE: f32 = 18.0;

/// One quick reaction: the emoji on a square, `accent_subtle` when it is yours, grey on hover.
fn quick_reaction(ui: &mut egui::Ui, emoji: &str, is_mine: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::Vec2::splat(QUICK_REACTION_SIDE), Sense::click());
    let fill = match (is_mine, response.hovered()) {
        (true, _) => Some(theme::accent_subtle()),
        (false, true) => Some(theme::bg_hover()),
        (false, false) => None,
    };
    if let Some(fill) = fill {
        ui.painter().rect_filled(rect, theme::RADIUS_MD, fill);
    }
    let emoji_text = RichText::new(emoji).size(QUICK_REACTION_EMOJI_SIZE);
    let galley = egui::WidgetText::from(emoji_text).into_galley(ui, None, f32::INFINITY, egui::TextStyle::Body);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, theme::text_primary());
    response
}

//! What organisation adds on top of the cards: the card footer (`Card/Note` footer in the kit, DR7.4, DR7.5) with
//! label chips from its bottom-left corner and reaction chips from its bottom-right corner (a click adds or takes
//! off your reaction), the label filter's highlight (DR7.4.6: matching items outlined, the rest dimmed), and the
//! "React ▸" menu.
//!
//! The footer is laid out in world units and scaled by the zoom like the card under it, inside the card's bottom
//! edge. Notes reserve its height ([`footer_height`]) so their text never runs under the chips; on other cards
//! (pictures, links) the chips sit over the bottom of the card.
//!
//! Only the items near the view are visited (the canvas's board index), and only those with labels or reactions
//! draw anything, so an idle board of 1 000 cards costs a few boolean checks per visible card.

use crate::app::FrankApp;
use crate::icons::Icon;
use crate::richtext::emoji;
use crate::theme;
use crate::widgets::{self, MenuRowKind, TooltipExt};
use eframe::egui::{self, Color32, Painter, Rect, RichText, Sense, Stroke, StrokeKind, pos2, vec2};
use eframe::epaint::text::{LayoutJob, TextFormat, TextWrapping};
use fc_core::color::ColorRef;
use fc_core::color::palette::{self, Theme};
use fc_core::command::Command;
use fc_core::ids::{LabelId, PersonId};
use fc_core::model::{Id, Item};
use fc_core::project_info::ProjectInfo;
use fc_core::reactions::{self, ReactionCommand, ReactionSet};
use std::collections::HashMap;
use std::sync::Arc;

/// Height of a label or reaction chip (`Chip/Label`, `Chip/Reaction` in the kit: 20 tall), in world units.
pub const CHIP_HEIGHT: f32 = 20.0;
/// Text inset inside a chip (world units).
const CHIP_PADDING: f32 = 6.0;
/// Gap between chips (world units).
const CHIP_GAP: f32 = 4.0;
/// Inset of the footer from the card's sides and bottom (world units), the note's padding.
const FOOTER_INSET: f32 = 12.0;
/// Space between a note's text and its footer row (world units).
const FOOTER_GAP: f32 = 8.0;
/// Chip text size (world units).
const CHIP_TEXT_SIZE: f32 = 11.0;
/// Corner radius of a label chip (`radius/sm`, world units). Reaction chips are fully round.
const LABEL_RADIUS: f32 = theme::RADIUS_SM as f32;
/// How much of the label's colour tints its chip; the rest is the card surface (the kit's pastel chips).
const LABEL_TINT: f32 = 0.25;
/// Most label chips on one card; the rest are counted in a "+N" chip.
const MAX_LABEL_CHIPS: usize = 3;
/// Below this chip text size on screen the footer isn't drawn: the card is a block at that zoom (screen points).
const MIN_CHIP_TEXT_PX: f32 = 5.0;
/// How much of the canvas colour covers an item the label filter leaves out.
const FILTER_DIM_OPACITY: f32 = 0.75;
/// Width of the filter's outline around a matching item (screen points).
const FILTER_OUTLINE_WIDTH: f32 = 2.0;
/// Gap between a matching item and the filter's outline (screen points).
const FILTER_OUTLINE_GAP: f32 = 4.0;
/// Corner radius of the filter's outline (screen points).
const FILTER_OUTLINE_RADIUS: f32 = 10.0;
/// The first reactions the "React ▸" menu offers, before its full picker.
// ponytail: the set is mine (common reactions plus two for the Halloween content).
const QUICK_REACTIONS: [&str; 6] = ["👍", "❤️", "😂", "😮", "👻", "🎃"];

/// A label's own colour and the readable text colour on it (the label manager's dots, the filter).
pub fn label_colors(color: ColorRef, project: &ProjectInfo) -> (Color32, Color32) {
    let fill = color.fill(Theme::Light, &project.colors);
    (theme::color(fill, 1.0), theme::color(palette::text_on(fill), 1.0))
}

/// A label chip's fill and text (`Chip/Label`): the label's colour tinted onto the panel surface, and the label's
/// colour moved until it reads at 4.5:1 on that tint. Both follow the theme.
pub fn label_chip_colors(color: ColorRef, project: &ProjectInfo) -> (Color32, Color32) {
    let ink = color.fill(Theme::Light, &project.colors);
    let panel = theme::bg_panel();
    let surface = fc_core::Rgba::rgb(panel.r(), panel.g(), panel.b());
    let fill = palette::mix(surface, ink, LABEL_TINT);
    (theme::color(fill, 1.0), theme::color(palette::readable(ink, fill), 1.0))
}

/// Height a card adds under its content for the footer row (world units): none without labels or reactions.
pub fn footer_height(item: &Item) -> f32 {
    if item.labels.is_empty() && item.reactions.is_empty() {
        return 0.0;
    }
    FOOTER_GAP + CHIP_HEIGHT
}

/// Paints the footers and the filter highlight over the items near the view, and handles chip clicks.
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
    let is_readable = CHIP_TEXT_SIZE * cam.zoom >= MIN_CHIP_TEXT_PX;
    let mut clicked: Option<(Id, String, bool)> = None;
    for &index in &near {
        if !is_readable {
            break;
        }
        let Some(item) = app.doc.items.get(index) else { continue };
        if item.is_hidden || (item.labels.is_empty() && item.reactions.is_empty()) {
            continue;
        }
        let card = screen_rect_of(item);
        if !card.intersects(rect) {
            continue;
        }
        let footer = Footer::new(painter, card, cam.zoom);
        let reactions_left = match reaction_chips(ui, &footer, item, &app.ws.people) {
            ReactionChips { left, clicked: Some(click) } => {
                clicked = Some(click);
                left
            }
            ReactionChips { left, clicked: None } => left,
        };
        label_chips(&footer, item, &label_names, info, reactions_left);
    }
    // The visible rects are only collected while a label filter is on.
    let visible: Vec<(Id, Rect)> = if app.organise_ui.filter.is_some() {
        near.iter()
            .filter_map(|index| app.doc.items.get(*index))
            .filter(|item| !item.is_hidden)
            .map(|item| (item.id, screen_rect_of(item)))
            .collect()
    } else {
        Vec::new()
    };
    if let Some(matches) = super::labels::filter_matches(app) {
        paint_filter(painter, &visible, matches);
    }
    if let Some((item, emoji, is_mine)) = clicked {
        set_reaction(app, item, if is_mine { None } else { Some(emoji) });
    }
}

/// One card's footer row on screen: where it is and how big a world unit is.
struct Footer {
    /// Clipped to the card, so a long label never paints outside it.
    painter: Painter,
    /// The row's left and right ends and its top (screen points).
    left: f32,
    right: f32,
    top: f32,
    /// Screen points per world unit (the zoom).
    scale: f32,
    font: egui::FontId,
}

impl Footer {
    fn new(painter: &Painter, card: Rect, scale: f32) -> Self {
        let inset = FOOTER_INSET * scale;
        Footer {
            painter: painter.with_clip_rect(card.intersect(painter.clip_rect())),
            left: card.left() + inset,
            right: card.right() - inset,
            top: card.bottom() - inset - CHIP_HEIGHT * scale,
            scale,
            font: theme::medium(CHIP_TEXT_SIZE * scale),
        }
    }

    fn height(&self) -> f32 {
        CHIP_HEIGHT * self.scale
    }

    fn padding(&self) -> f32 {
        CHIP_PADDING * self.scale
    }

    fn gap(&self) -> f32 {
        CHIP_GAP * self.scale
    }

    /// The chip text, cut with "…" when it is wider than `max_width` (screen points).
    fn text(&self, text: String, color: Color32, max_width: f32) -> Arc<egui::Galley> {
        let format = TextFormat::simple(self.font.clone(), color);
        let mut job = LayoutJob::single_section(text, format);
        job.wrap = TextWrapping::truncate_at_width(max_width.max(0.0));
        self.painter.layout_job(job)
    }

    /// The chip for `galley` with its left edge at `left`.
    fn chip_at(&self, left: f32, galley: &egui::Galley) -> Rect {
        let width = galley.size().x + self.padding() * 2.0;
        Rect::from_min_size(pos2(left, self.top), vec2(width, self.height()))
    }

    fn paint_text(&self, chip: Rect, galley: Arc<egui::Galley>, color: Color32) {
        let text_pos = pos2(chip.left() + self.padding(), chip.center().y - galley.size().y * 0.5);
        self.painter.galley(text_pos, galley, color);
    }
}

/// The item's label chips from the footer's left end, stopping short of `max_right` (the reaction chips). Labels
/// that don't fit, or past [`MAX_LABEL_CHIPS`], are counted in a "+N" chip.
fn label_chips(
    footer: &Footer,
    item: &Item,
    label_names: &HashMap<LabelId, (&str, ColorRef)>,
    project: &ProjectInfo,
    max_right: f32,
) {
    let known: Vec<(&str, ColorRef)> = item.labels.iter().filter_map(|label| label_names.get(label).copied()).collect();
    let mut left = footer.left;
    let radius = LABEL_RADIUS * footer.scale;
    for (shown, (name, color)) in known.iter().enumerate() {
        let is_last_room = shown == MAX_LABEL_CHIPS;
        let (fill, text_color) = if is_last_room { more_chip_colors() } else { label_chip_colors(*color, project) };
        let text = if is_last_room { format!("+{}", known.len() - shown) } else { (*name).to_owned() };
        // Only the first chip is cut with "…" to fit; the others are shown whole or counted in "+N".
        let room = if shown == 0 { max_right - left - footer.padding() * 2.0 } else { f32::INFINITY };
        let galley = footer.text(text, text_color, room);
        let chip = footer.chip_at(left, &galley);
        if chip.right() > max_right && shown > 0 {
            paint_more(footer, left, known.len() - shown, max_right);
            return;
        }
        footer.painter.rect_filled(chip, radius, fill);
        footer.paint_text(chip, galley, text_color);
        left = chip.right() + footer.gap();
        if is_last_room {
            return;
        }
    }
}

/// The "+N" chip for labels left out, when it fits before `max_right`.
fn paint_more(footer: &Footer, left: f32, hidden: usize, max_right: f32) {
    let (fill, text_color) = more_chip_colors();
    let galley = footer.text(format!("+{hidden}"), text_color, f32::INFINITY);
    let chip = footer.chip_at(left, &galley);
    if chip.right() > max_right {
        return;
    }
    footer.painter.rect_filled(chip, LABEL_RADIUS * footer.scale, fill);
    footer.paint_text(chip, galley, text_color);
}

/// The "+N" chip: neutral, like a date chip (`bg/hover`, as `canvas::paint::chip_fill`).
fn more_chip_colors() -> (Color32, Color32) {
    (theme::bg_hover(), theme::text_secondary())
}

/// Where the reaction chips ended and the one clicked this frame.
struct ReactionChips {
    /// The left edge of the leftmost chip, minus the gap: where label chips must stop (screen points).
    left: f32,
    /// The item, the emoji and whether it is the local user's own reaction.
    clicked: Option<(Id, String, bool)>,
}

/// The item's reaction chips from the footer's right end, never past the card's middle (the first one always).
fn reaction_chips(
    ui: &egui::Ui,
    footer: &Footer,
    item: &Item,
    people: &[fc_core::project_info::Person],
) -> ReactionChips {
    let mine = reactions::reaction_of(item, PersonId::LOCAL);
    let middle = (footer.left + footer.right) * 0.5;
    let mut right = footer.right;
    let mut clicked = None;
    for (index, reaction) in item.reactions.iter().enumerate().rev() {
        let is_mine = mine == Some(reaction.emoji.as_str());
        let text_color = if is_mine { theme::accent_text() } else { theme::text_primary() };
        let label = format!("{} {}", reaction.emoji, reaction.people.len());
        let galley = footer.text(label, text_color, f32::INFINITY);
        let width = galley.size().x + footer.padding() * 2.0;
        let chip = footer.chip_at(right - width, &galley);
        if chip.left() < middle && index + 1 < item.reactions.len() {
            break;
        }
        let response = ui.interact(chip, egui::Id::unique(("fc-reaction-chip", item.id, index)), Sense::click());
        let (fill, stroke) = chip_look(is_mine, response.hovered());
        let radius = footer.height() * 0.5;
        footer.painter.rect(chip, radius, fill, Stroke::new(1.0, stroke), StrokeKind::Inside);
        footer.paint_text(chip, galley, text_color);
        let response = if response.hovered() {
            let names = who_reacted(reaction, people);
            response.tooltip(&names)
        } else {
            response
        };
        if response.clicked() {
            clicked = Some((item.id, reaction.emoji.clone(), is_mine));
        }
        right = chip.left() - footer.gap();
    }
    ReactionChips { left: right, clicked }
}

/// "Ana, Me": the names of the people behind one reaction, for its tooltip.
fn who_reacted(reaction: &fc_core::model::Reaction, people: &[fc_core::project_info::Person]) -> String {
    let names: Vec<&str> = reaction
        .people
        .iter()
        .filter_map(|person| people.iter().find(|known| known.id == *person))
        .map(|known| known.name.as_str())
        .collect();
    names.join(", ")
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
            let stroke = Stroke::new(FILTER_OUTLINE_WIDTH, theme::accent());
            painter.rect_stroke(outline, FILTER_OUTLINE_RADIUS, stroke, StrokeKind::Outside);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::ThemeMode;
    use fc_core::color::palette::{PALETTE, contrast};
    use fc_core::model::Reaction;
    use fc_core::{Command, ItemKind, command, v2};

    fn note() -> Item {
        let dir = std::env::temp_dir().join(format!("fc-badges-test-{}", std::process::id()));
        let mut app = FrankApp::new(Some(dir));
        let outcome = app.dispatch(Command::ProjectCreate(command::ProjectCreate { name: "Test".into() })).unwrap();
        app.open_board(outcome.boards[0]);
        let create = command::ItemCreate {
            board: app.current,
            kind: ItemKind::Note { text: "Cover ideas".into() },
            pos: Some(v2(0.0, 0.0)),
            size: Some(v2(240.0, 120.0)),
            name: None,
            wall: None,
            index: None,
        };
        let id = app.dispatch(Command::ItemCreate(create)).unwrap().items[0];
        app.doc.item(id).unwrap().clone()
    }

    #[test]
    fn a_card_reserves_a_footer_row_only_when_it_has_labels_or_reactions() {
        let mut item = note();
        assert_eq!(footer_height(&item), 0.0);
        item.reactions.push(Reaction { emoji: "👍".into(), people: vec![PersonId::LOCAL] });
        assert_eq!(footer_height(&item), FOOTER_GAP + CHIP_HEIGHT);
        assert_eq!(footer_height(&item) % 4.0, 0.0, "the row keeps notes on the 4 px grid");
    }

    #[test]
    fn label_chip_text_reads_on_its_tint_for_every_palette_colour_in_both_themes() {
        let _lock = theme::lock_mode_for_test();
        let ctx = egui::Context::default();
        let project = ProjectInfo::default();
        let rgba = |color: Color32| fc_core::Rgba::rgb(color.r(), color.g(), color.b());
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            theme::set_mode(&ctx, mode);
            for entry in PALETTE.iter() {
                let (fill, text) = label_chip_colors(ColorRef::Palette { name: entry.color }, &project);
                let ratio = contrast(rgba(text), rgba(fill));
                assert!(ratio >= 4.5, "{} in {mode:?}: {ratio:.2}:1", entry.name);
            }
        }
        theme::set_mode(&ctx, ThemeMode::Light);
    }
}

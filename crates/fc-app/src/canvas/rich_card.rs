//! Rich text on cards (DR5.1 notes, DR5.2 headings, DR6): the look a card's text gets, painting it through the
//! shared layout cache, what a click on a checkbox, a toggle arrow or a link does, internal links whose target is
//! gone (DR6.8), and typing on a selected card (DR5.1.1).
//!
//! A card that shows rich text implements `Card::rich_text`, which says where its text sits and how a new source is
//! stored ([`CardText`]). Everything here goes through that one method, so clicks, typing and the inline editor work
//! the same for every such card.
//!
//! Sizes are measured at [`MEASURE_SCALE`], not at the zoom, so a card's size doesn't change while zooming (which
//! would send a resize command every zoom step). That measuring layout is also the reference whose rows every zoom
//! keeps (`richtext::rows`), and the text is drawn smooth while the zoom moves and sharp once it stops
//! (`richtext::zoom`).

use super::cards::{self, CardPaint, CardView};
use super::paint::{self, Geo};
use super::{Field, emit, hit};
use crate::app::FrankApp;
use crate::richtext::cache;
use crate::richtext::layout::{HitTarget, LayoutParams, RichLayout};
use crate::richtext::zoom::Shown;
use crate::richtext::look::{RichLook, TagLabel, Weight, color32};
use crate::theme;
use eframe::egui::{self, Event, Pos2, Stroke, Vec2, epaint, vec2};
use fc_core::project_info::{ProjectColor, ProjectInfo};
use fc_core::richtext::{LinkTarget, RichTextCheckToggle, RichTextCommand, RichTextFoldToggle};
use fc_core::{BoardId, Command, Document, Id, Rgba, V2, Workspace};
use std::sync::Arc;
use crate::i18n::trf;

/// The scale every card measures its text at (one layout point per world unit). It is the reference scale whose
/// rows every zoom keeps.
pub const MEASURE_SCALE: f32 = crate::richtext::rows::REFERENCE_SCALE;
/// URL schemes a click on a link opens in the browser. Anything else (`file:`, `javascript:`) is ignored.
const OPENABLE_SCHEMES: [&str; 3] = ["https://", "http://", "mailto:"];
/// Width of the line drawn through a broken internal link, in world units.
const BROKEN_LINK_STROKE: f32 = 1.5;

/// Where a card's rich text is and how it looks. Built by `Card::rich_text` every time it is needed (cheap: it
/// borrows the source).
pub struct CardText<'a> {
    pub source: &'a str,
    /// Top-left corner of the text from the card's top-left corner (world units).
    pub min: Vec2,
    /// Width of the text area (world units).
    pub width: f32,
    pub look: RichLook,
    /// Room the inline editor adds to the right of the text, so a card whose box hugs its text (a heading) doesn't
    /// wrap while typing (world units).
    pub editor_slack: f32,
    /// Placeholder while empty (DR5.1: "Start typing…").
    pub hint: &'static str,
    /// Offers the blocks only documents have (toggle, table) in the `/` menu.
    pub is_document: bool,
    /// The command that stores a new source for this text.
    pub update: fn(BoardId, Id, String) -> Command,
}

/// The project parts a card's look depends on, shared by every card of the frame.
#[derive(Clone)]
pub struct RichContext {
    pub project_colors: Arc<[ProjectColor]>,
    pub shows_hashtags: bool,
    /// The project's labels, for the colour of a `#tag` of the same name (DR6.10). Empty while tags aren't shown.
    pub tag_labels: Arc<[TagLabel]>,
    /// Text colours as stored, in either theme (a design space, see `CardView::has_literal_colors`).
    pub has_literal_colors: bool,
}

impl RichContext {
    /// The context for cards of `project`. The colour list is shared through egui's memory, so building this per
    /// card costs a comparison, not an allocation.
    pub fn new(ctx: &egui::Context, project: &ProjectInfo) -> Self {
        let tag_labels = if project.uses_hashtags { shared_tag_labels(ctx, project) } else { Arc::default() };
        RichContext {
            project_colors: shared_project_colors(ctx, &project.colors),
            shows_hashtags: project.uses_hashtags,
            tag_labels,
            has_literal_colors: false,
        }
    }

    pub fn for_board(ctx: &egui::Context, ws: &Workspace, board: BoardId) -> Self {
        let has_literal_colors = crate::design::is_design_space(ws, board);
        RichContext { has_literal_colors, ..RichContext::new(ctx, ws.project_info(board)) }
    }
}

/// How the text of one card looks, from its style.
pub struct TextStyle {
    /// Body size in world units.
    pub font_size: f32,
    pub weight: Weight,
    pub text_color: Rgba,
    /// What the text sits on. Text colours are made readable on it (≥ 4.5:1).
    pub background: Rgba,
}

/// The look for a card's text in the active theme. The default ink becomes the theme's text colour for the
/// background, and any other colour is moved toward black or white when it would be unreadable on it, so a dark
/// note colour never hides its text (`paint::ink`).
pub fn look(context: &RichContext, style: &TextStyle) -> RichLook {
    let readable_text =
        if context.has_literal_colors { style.text_color } else { paint::ink(style.text_color, style.background) };
    // With literal colours (Design) the text sits on whatever the designer put under it, often a white frame on a
    // dark board. Every run is still made readable on `background` (`richtext::look::run_format`), so it is the
    // black or white the stored colour reads on, which leaves the colour as it is.
    let background = if context.has_literal_colors { literal_backdrop(style.text_color) } else { style.background };
    RichLook {
        font_size: style.font_size,
        body_weight: style.weight,
        text_color: color32(readable_text),
        background: color32(opaque(background)),
        theme: paint::content_theme(),
        shows_hashtags: context.shows_hashtags,
        tag_labels: context.tag_labels.clone(),
        project_colors: context.project_colors.clone(),
        typesetting: None,
        is_document: false,
    }
}

/// What a card's text sits on: its fill as painted in the active theme, or the board when the card is
/// transparent. ponytail: the default board colour, not a board's own background colour or image (DR2.6); read the
/// board settings here once cards get them.
pub fn background_of(fill: Rgba) -> Rgba {
    if fill.0[3] == 0 { Rgba(theme::bg_canvas().to_array()) } else { paint::surface(fill) }
}

/// White for a dark text colour, black for a light one: the backdrop a literal colour reads on as it is.
fn literal_backdrop(text: Rgba) -> Rgba {
    let white = Rgba::rgb(255, 255, 255);
    let black = Rgba::rgb(0, 0, 0);
    let text = opaque(text);
    let contrast = fc_core::color::palette::contrast;
    if contrast(text, white) >= contrast(text, black) { white } else { black }
}

fn opaque(color: Rgba) -> Rgba {
    let [r, g, b, _] = color.0;
    Rgba::rgb(r, g, b)
}

/// The text laid out at [`MEASURE_SCALE`] and `width` (world units), for sizing a card. Cached.
pub fn measure(ctx: &egui::Context, text: &CardText<'_>, width: f32) -> Arc<RichLayout> {
    let params = LayoutParams { width, scale: MEASURE_SCALE, look: text.look.clone() };
    cache::shared_layout(ctx, text.source, &params)
}

/// [`measure`] for the cards that come in bulk (notes and headings an agent creates by the hundred): `None` while
/// this frame's layout time is spent. The card is drawn without its text and not sized yet, and measures on a later
/// frame (`richtext::cache`).
pub fn try_measure(ctx: &egui::Context, text: &CardText<'_>, width: f32) -> Option<Arc<RichLayout>> {
    let params = LayoutParams { width, scale: MEASURE_SCALE, look: text.look.clone() };
    cache::shared_layout_within_budget(ctx, text.source, &params)
}

/// The text laid out at exactly the card's zoom, as it is painted once the zoom has settled. For hit tests. Cached.
pub(super) fn display_layout(ctx: &egui::Context, text: &CardText<'_>, geo: &Geo) -> Arc<RichLayout> {
    let params = LayoutParams { width: text.width, scale: geo.scale, look: text.look.clone() };
    cache::shared_exact(ctx, text.source, &params)
}

/// What to draw the text with at the card's zoom, while this frame's layout time lasts. After that, a layout of
/// the same text at another scale stands in, drawn scaled to the right size, or `None` when it was never laid out.
fn try_display(ctx: &egui::Context, text: &CardText<'_>, geo: &Geo) -> Option<Shown> {
    let params = LayoutParams { width: text.width, scale: geo.scale, look: text.look.clone() };
    cache::shared_display(ctx, text.source, &params)
}

/// Paints a card's text. Nothing while the card is being edited (the editor shows it); grey bars, one per row of
/// `measured`, when the text is too small to read (level of detail: no glyphs, no layout at the zoom).
pub fn paint(paint: &CardPaint<'_>, view: &CardView<'_>, text: &CardText<'_>, measured: &RichLayout) {
    if view.editing.is_some() {
        return;
    }
    let geo = view.geo;
    if !geo.shows_text(text.look.font_size) {
        paint_bars(paint.painter, geo, text, measured);
        return;
    }
    let ctx = paint.painter.ctx();
    let Some(shown) = try_display(ctx, text, geo) else {
        // This frame's layout time is spent: bars stand in for the text (they need only `measured`) until a later one.
        paint_bars(paint.painter, geo, text, measured);
        return;
    };
    let origin = geo.at(text.min);
    let placed = shown.place(ctx, origin, geo.rotation);
    if geo.rotation != 0.0 {
        // ponytail: a rotated card shows its glyphs without checkboxes, bars or boxes (RichLayout paints upright
        // shapes only). Rotate the decorations too if rotated text cards become common.
        let shape = epaint::TextShape::new(placed.origin, placed.galley.clone(), text.look.text_color);
        paint.painter.add(shape.with_opacity_factor(geo.opacity).with_angle(geo.rotation));
        return;
    }
    if let Some(words) = crate::search::words_in(ctx, view.item.id) {
        crate::search::paint_words(paint.painter, view.item.id, &placed.galley, placed.origin, &words, geo.opacity);
    }
    super::comment_quotes::paint(paint.painter, view.item.id, &placed.galley, placed.origin, geo.opacity);
    shown.paint(paint.painter, &placed, geo.opacity);
    super::gradient_text::overlay(paint, view, &placed.galley, placed.origin);
    let exists = |link: &LinkTarget| link_exists(paint.ws, paint.board, paint.doc, link);
    strike_scaled_links(paint.painter, &shown.layout, origin, shown.factor, exists);
}

fn paint_bars(painter: &egui::Painter, geo: &Geo, text: &CardText<'_>, measured: &RichLayout) {
    let color = text.look.text_color.gamma_multiply(0.25 * geo.opacity);
    for row in &measured.galley.rows {
        let row_rect = row.rect();
        if row_rect.width() <= 0.5 {
            continue;
        }
        // A bar a bit thinner than the row, so rows read as separate lines.
        let size = vec2(row_rect.width(), row_rect.height() * 0.6);
        let min = text.min + row_rect.min.to_vec2() + vec2(0.0, row_rect.height() * 0.2);
        let shape = epaint::RectShape::filled(geo.sub(min, size), 0.0, color);
        painter.add(shape.with_angle(geo.rotation));
    }
}

/// Draws a line through every internal link whose board or item no longer exists (DR6.8). `exists` says whether a
/// link's target is there ([`link_exists`]); `origin` is where the layout is painted. Works on a card's text and on
/// the large page editor's, which lays out in edit mode.
pub fn strike_broken_links(
    painter: &egui::Painter,
    layout: &RichLayout,
    origin: Pos2,
    exists: impl Fn(&LinkTarget) -> bool,
) {
    strike_scaled_links(painter, layout, origin, 1.0, exists);
}

/// [`strike_broken_links`] for text drawn scaled by `factor` (between zoom steps, `richtext::zoom`).
fn strike_scaled_links(
    painter: &egui::Painter,
    layout: &RichLayout,
    origin: Pos2,
    factor: f32,
    exists: impl Fn(&LinkTarget) -> bool,
) {
    for (rect, link) in layout.link_regions() {
        if exists(link) {
            continue;
        }
        let rect = egui::Rect::from_min_max(origin + rect.min.to_vec2() * factor, origin + rect.max.to_vec2() * factor);
        let stroke = Stroke::new((BROKEN_LINK_STROKE * layout.scale * factor).max(1.0), theme::danger());
        painter.line_segment([rect.left_center(), rect.right_center()], stroke);
    }
}

/// Does the board or item an internal link points at exist? URLs always do. `doc` is the open board's document,
/// which is newer than its copy in `ws` while the board is open.
pub fn link_exists(ws: &Workspace, current: BoardId, doc: &Document, link: &LinkTarget) -> bool {
    match link {
        LinkTarget::Url { .. } => true,
        LinkTarget::Board { board } => ws.board(*board).is_some(),
        LinkTarget::Item { board, item } if *board == current => doc.item(*item).is_some(),
        LinkTarget::Item { board, item } => ws.board(*board).is_some_and(|found| found.doc.item(*item).is_some()),
    }
}

/// A Select-tool click at `screen` on a card's checkbox, toggle arrow or link: ticks the box, opens or closes the
/// toggle, or follows the link. Returns true when the click was one of those, so it doesn't also select.
pub fn click(app: &mut FrankApp, ctx: &egui::Context, point: V2, screen: Pos2) -> bool {
    let Some(target) = target_at(app, ctx, point, screen) else { return false };
    let (item, target) = target;
    let board = app.current;
    match target {
        HitTarget::Check { line } => {
            let toggle = RichTextCheckToggle { board, item, line };
            emit(app, Command::RichText(RichTextCommand::CheckToggle(toggle)));
        }
        HitTarget::Fold { line } => {
            let toggle = RichTextFoldToggle { board, item, line };
            emit(app, Command::RichText(RichTextCommand::FoldToggle(toggle)));
        }
        HitTarget::Link(link) => follow_link(app, ctx, &link),
    }
    true
}

/// The clickable part of a card's text under the pointer, with the card's id.
fn target_at(app: &FrankApp, ctx: &egui::Context, point: V2, screen: Pos2) -> Option<(Id, HitTarget)> {
    let id = hit::hit(&app.doc, point, app.time)?;
    if app.canvas.editing.is_some_and(|(editing, _)| editing == id) {
        return None;
    }
    let item = app.doc.item(id)?;
    let transform = app.doc.transform_at(item, app.time);
    let geo = Geo::new(&app.canvas.cam, app.canvas.rect, &transform);
    let context = RichContext::for_board(ctx, &app.ws, app.current);
    let text = cards::card(&item.kind).rich_text(item, Field::Main, transform.size, &context)?;
    if geo.rotation != 0.0 || !geo.shows_text(text.look.font_size) {
        return None;
    }
    let layout = display_layout(ctx, &text, &geo);
    let target = layout.hit(geo.at(text.min), screen)?.clone();
    Some((id, target))
}

/// Opens a URL in the browser, or goes to the board or item an internal link points at and centres it (DR6.8).
fn follow_link(app: &mut FrankApp, ctx: &egui::Context, link: &LinkTarget) {
    if !link_exists(&app.ws, app.current, &app.doc, link) {
        app.status = "This link points at a board or item that was deleted".into();
        return;
    }
    match link {
        LinkTarget::Url { url } => {
            if crate::search::open_link(app, url) {
                return;
            }
            if OPENABLE_SCHEMES.iter().any(|scheme| url.starts_with(scheme)) {
                ctx.open_url(egui::OpenUrl::new_tab(url));
            } else {
                app.status = trf("Links like {} don't open from a card", &[&url]);
            }
        }
        LinkTarget::Board { board } => app.open_board(*board),
        LinkTarget::Item { board, item } => {
            if *board != app.current {
                app.open_board(*board);
            }
            // A page of a project's documents board has no canvas to centre: the board stays as it is.
            if *board == app.current {
                center_on_item(app, *item);
            }
            crate::page_editor::open(app, *board, *item);
        }
    }
}

/// Selects `item` on the open board and moves the camera so it is in the middle, at the same zoom.
pub fn center_on_item(app: &mut FrankApp, item: Id) {
    let Some(found) = app.doc.item(item) else { return };
    let center = app.doc.transform_at(found, app.time).pos;
    app.sel.set(item);
    let rect = app.canvas.rect;
    app.canvas.cam.center_on(rect, center);
    // Opening a board for the first time asks for a fit; the item wins.
    app.canvas.fit_requested = false;
}

/// Typing a letter or digit while exactly one card with rich text is selected starts editing it, with what was
/// typed added at the end (DR5.1.1). Returns true when it did, so the one-key tool shortcuts don't also fire.
/// Called before the shortcuts run.
pub fn start_typing_on_selection(app: &mut FrankApp, ctx: &egui::Context) -> bool {
    if app.canvas.editing.is_some() || ctx.egui_wants_keyboard_input() {
        return false;
    }
    let [id] = app.sel.items[..] else { return false };
    let typed = typed_text(ctx);
    if !typed.chars().next().is_some_and(char::is_alphanumeric) {
        return false;
    }
    let Some(item) = app.doc.item(id) else { return false };
    let context = RichContext::for_board(ctx, &app.ws, app.current);
    let size = app.doc.transform_at(item, app.time).size;
    let Some(text) = cards::card(&item.kind).rich_text(item, Field::Main, size, &context) else { return false };
    let source = format!("{}{typed}", text.source);
    let update = text.update;
    ctx.input_mut(|input| input.events.retain(|event| !matches!(event, Event::Text(_))));
    let caret = source.chars().count();
    emit(app, update(app.current, id, source));
    app.canvas.start_editing(id, Field::Main);
    super::editor::place_caret(ctx, id, caret);
    true
}

/// This frame's typed text, when no modifier but Shift is held (Ctrl+letter is a shortcut, not typing).
fn typed_text(ctx: &egui::Context) -> String {
    ctx.input(|input| {
        let modifiers = input.modifiers;
        if modifiers.command || modifiers.ctrl || modifiers.alt || modifiers.mac_cmd {
            return String::new();
        }
        let typed = input.events.iter().filter_map(|event| match event {
            Event::Text(text) => Some(text.as_str()),
            _ => None,
        });
        typed.collect()
    })
}

/// The project colours as one shared list, replaced only when they change.
fn shared_project_colors(ctx: &egui::Context, colors: &[ProjectColor]) -> Arc<[ProjectColor]> {
    let key = egui::Id::unique("fc-rich-card-project-colors");
    ctx.data_mut(|data| {
        let shared = data.get_temp_mut_or_default::<SharedColors>(key);
        if *shared.0 != *colors {
            shared.0 = Arc::from(colors);
        }
        shared.0.clone()
    })
}

#[derive(Clone, Default)]
struct SharedColors(Arc<[ProjectColor]>);

/// The project's labels as tags see them, as one shared list replaced only when they change.
fn shared_tag_labels(ctx: &egui::Context, project: &ProjectInfo) -> Arc<[TagLabel]> {
    let key = egui::Id::unique("fc-rich-card-tag-labels");
    ctx.data_mut(|data| {
        let shared = data.get_temp_mut_or_default::<SharedTags>(key);
        let labels = &project.labels;
        let is_current =
            shared.0.len() == labels.len() && shared.0.iter().zip(labels).all(|(tag, label)| tag.is_of(label));
        if !is_current {
            shared.0 = labels.iter().map(TagLabel::of).collect();
        }
        shared.0.clone()
    })
}

#[derive(Clone, Default)]
struct SharedTags(Arc<[TagLabel]>);

#[cfg(test)]
mod literal_color_tests {
    use super::*;

    #[test]
    fn a_literal_text_colour_is_read_on_the_side_it_contrasts_with() {
        assert_eq!(literal_backdrop(Rgba::rgb(24, 24, 27)), Rgba::rgb(255, 255, 255));
        assert_eq!(literal_backdrop(Rgba::rgb(240, 240, 240)), Rgba::rgb(0, 0, 0));
        let dark_ink = Rgba::rgb(24, 24, 27);
        let kept = fc_core::color::palette::readable(dark_ink, literal_backdrop(dark_ink));
        assert_eq!(kept, dark_ink, "dark text on a white frame stays dark in the dark theme");
    }
}

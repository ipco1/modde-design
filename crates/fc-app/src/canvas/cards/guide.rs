//! Guide step card (DR9.4): one step of a step-by-step guide. The front is where the user works (title, subtitle,
//! content, image); the back is the guide for the step (why it matters, how, questions, examples, exercise). A
//! flip button turns the card (DR9.4.3) and a check marks the step done (DR9.4.5); the hovered or selected card
//! shows the guide's progress. The front grows to fit its content; the back is cut to the card with "…", and the
//! step view (`templates::step_view`) shows all of it.

use super::{AddEntry, Card, CardPaint, CardView, DoubleClick, PartEdit};
use crate::app::FrankApp;
use crate::canvas::paint::{Anchor, CARD_RADIUS, Geo, Line, PlainText, card, cover_uv, radius_top, skeleton};
use crate::canvas::rich_card::{self, CardText, RichContext, TextStyle};
use crate::canvas::{Field, Part};
use crate::icons::Icon;
use crate::media::MediaFrame;
use crate::richtext::look::Weight;
use crate::theme;
use eframe::egui::{self, Color32, CursorIcon, FontId, Pos2, Rect, Sense, Vec2, epaint, pos2, vec2};
use eframe::egui::text::TextWrapping;
use fc_core::kinds::guide::{self, GuideCommand, GuideCreate, GuideFlipAll, GuideStepAdd, GuideStepUpdate, StepContent};
use fc_core::kinds::{GuideStep, StepFront};
use fc_core::{BoardId, Command, Id, Item, ItemKind, MediaKind, V2, v2};
use crate::i18n::tr;

pub const ADD: &[AddEntry] = &[AddEntry { label: "New guide", icon: Icon::ListChecks, add: add_guide }];

// ponytail: the step card's layout, sizes and copy are my call (no design for guides yet).
/// Inner padding (world units).
const PAD: f32 = 16.0;
/// The "Step 2 · Three-act story" line.
const LABEL_FONT: f32 = 11.0;
const LABEL_HEIGHT: f32 = 20.0;
const TITLE_FONT: f32 = 20.0;
const TITLE_HEIGHT: f32 = 30.0;
const SUBTITLE_FONT: f32 = 14.0;
const SUBTITLE_HEIGHT: f32 = 22.0;
/// Gap above the content (world units).
const CONTENT_GAP: f32 = 8.0;
const CONTENT_FONT: f32 = 14.0;
/// The bottom row with the flip button and the progress.
const FOOTER_HEIGHT: f32 = 40.0;
const FOOTER_FONT: f32 = 12.0;
/// The done check and the flip icon (world units).
const ICON_SIZE: f32 = 20.0;
/// Share of the card's height an image takes on the front.
const IMAGE_SHARE: f32 = 0.3;
/// The back: section headings and their text.
const SECTION_FONT: f32 = 11.0;
const SECTION_GAP: f32 = 10.0;
const BACK_FONT: f32 = 13.0;
/// Controls smaller than this on screen (points) take no clicks.
const MIN_CONTROL_PX: f32 = 10.0;
/// Board items the inspector's image list looks through, so a 1 000-card board stays cheap to inspect.
const MAX_IMAGE_SCAN: usize = 2_000;

/// Parts edited in place (`Field::Part`): the step's title and subtitle.
pub const TITLE_PART: Part = Part { id: 0, aspect: 0 };
pub const SUBTITLE_PART: Part = Part { id: 0, aspect: 1 };

pub struct GuideStepCard;

/// Fill of a card's back: a darker grey than the front, as guide text is chrome, not the user's content.
fn back_fill() -> Color32 {
    theme::bg_section()
}

/// Where the front's parts sit (world units from the card's top-left corner).
struct FrontLayout {
    image_height: f32,
    label_top: f32,
    title_top: f32,
    subtitle_top: f32,
    content_top: f32,
}

fn front_layout(step: &GuideStep, size: V2) -> FrontLayout {
    let image_height = if step.front.image.is_some() { (size.y * IMAGE_SHARE).round() } else { 0.0 };
    let label_top = image_height + PAD;
    let title_top = label_top + LABEL_HEIGHT;
    let subtitle_top = title_top + TITLE_HEIGHT;
    let subtitle_height = if step.front.subtitle.is_empty() { 0.0 } else { SUBTITLE_HEIGHT };
    let content_top = subtitle_top + subtitle_height + CONTENT_GAP;
    FrontLayout { image_height, label_top, title_top, subtitle_top, content_top }
}

impl Card for GuideStepCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        let ItemKind::GuideStep(step) = &view.item.kind else { return None };
        let geo = view.geo;
        let fill = if step.is_flipped { back_fill() } else { view.fill() };
        card(paint.painter, geo, fill);
        let is_focused = paint.hovered == Some(view.item.id) || paint.selection.contains(&view.item.id);
        let progress = if is_focused { Some(guide::progress(paint.doc, step.guide)) } else { None };
        let grown = if step.is_flipped {
            paint_back(paint, geo, step);
            None
        } else {
            paint_front(paint, view, step)
        };
        paint_header_check(paint, geo, step);
        paint_footer(paint, geo, step, progress);
        grown
    }

    fn outline_radius(&self) -> f32 {
        CARD_RADIUS
    }

    fn double_click(&self, item: &Item, local: V2, size: V2) -> DoubleClick {
        let ItemKind::GuideStep(step) = &item.kind else { return DoubleClick::Nothing };
        if step.is_flipped {
            return DoubleClick::Nothing;
        }
        let layout = front_layout(step, size);
        if local.y < layout.title_top {
            return DoubleClick::Nothing;
        }
        if local.y < layout.subtitle_top {
            return DoubleClick::Edit(Field::Part(TITLE_PART));
        }
        if local.y < layout.content_top {
            return DoubleClick::Edit(Field::Part(SUBTITLE_PART));
        }
        DoubleClick::Edit(Field::Main)
    }

    fn edit_part(&self, ui: &mut egui::Ui, edit: PartEdit<'_>) -> Option<egui::Response> {
        let ItemKind::GuideStep(step) = &edit.item.kind else { return None };
        let layout = front_layout(step, edit.item.transform.size);
        let scale = edit.scale;
        let (text, top, height, font, hint) = match edit.part {
            TITLE_PART => {
                let font = theme::semibold(TITLE_FONT * scale);
                (&step.front.title, layout.title_top, TITLE_HEIGHT, font, "Step title")
            }
            SUBTITLE_PART => {
                let font = theme::regular(SUBTITLE_FONT * scale);
                (&step.front.subtitle, layout.subtitle_top, SUBTITLE_HEIGHT, font, "Subtitle")
            }
            _ => return None,
        };
        if !edit.is_loaded {
            *edit.buffer = text.clone();
        }
        let row = Rect::from_min_max(
            pos2(edit.card.left() + PAD * edit.scale, edit.card.top() + top * edit.scale),
            pos2(edit.card.right() - PAD * edit.scale, edit.card.top() + (top + height) * edit.scale),
        );
        let text_edit = egui::TextEdit::singleline(edit.buffer)
            .id_salt(("fc-guide-part", edit.item.id, edit.part.aspect))
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .font(font)
            .text_color(theme::text_primary())
            .hint_text(hint)
            .desired_width(row.width());
        let response = ui.put(row, text_edit);
        if response.changed() {
            let mut update = step_update(edit.board, edit.item.id);
            match edit.part {
                TITLE_PART => update.title = Some(edit.buffer.clone()),
                _ => update.subtitle = Some(edit.buffer.clone()),
            }
            edit.commands.push(Command::Guide(GuideCommand::StepUpdate(update)));
        }
        Some(response)
    }

    fn rich_text<'a>(&self, item: &'a Item, field: Field, size: V2, context: &RichContext) -> Option<CardText<'a>> {
        let (ItemKind::GuideStep(step), Field::Main) = (&item.kind, field) else { return None };
        if step.is_flipped {
            return None;
        }
        let layout = front_layout(step, size);
        let style = TextStyle {
            font_size: CONTENT_FONT,
            weight: Weight::Regular,
            text_color: item.style.text_color,
            background: rich_card::background_of(item.style.fill),
        };
        Some(CardText {
            source: &step.front.content,
            min: vec2(PAD, layout.content_top),
            width: (size.x - PAD * 2.0).max(1.0),
            look: rich_card::look(context, &style),
            editor_slack: 0.0,
            hint: "Your work on this step…",
            is_document: false,
            update: content_update,
        })
    }

    fn interact(&self, ui: &egui::Ui, paint: &mut CardPaint<'_>, view: &CardView<'_>) {
        let ItemKind::GuideStep(step) = &view.item.kind else { return };
        let geo = view.geo;
        if geo.rotation != 0.0 || ICON_SIZE * geo.scale < MIN_CONTROL_PX {
            return;
        }
        let ctx = ui.ctx();
        let is_on_card = |pointer: Pos2| geo.full().contains(pointer) && paint.rect.contains(pointer);
        let is_over = ctx.pointer_hover_pos().is_some_and(is_on_card);
        if !is_over {
            return;
        }
        let item = view.item.id;
        let check = ui.interact(check_rect(geo), egui::Id::unique(("fc-guide-done", item)), Sense::click());
        if check.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            let update = GuideStepUpdate { is_done: Some(!step.is_done), ..step_update(paint.board, item) };
            paint.commands.push(Command::Guide(GuideCommand::StepUpdate(update)));
        }
        let flip = ui.interact(flip_rect(geo), egui::Id::unique(("fc-guide-flip", item)), Sense::click());
        if flip.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            let update = GuideStepUpdate { is_flipped: Some(!step.is_flipped), ..step_update(paint.board, item) };
            paint.commands.push(Command::Guide(GuideCommand::StepUpdate(update)));
        }
    }

    fn has_text_color(&self) -> bool {
        true
    }

    fn inspector_with_app(&self, ui: &mut egui::Ui, item: &Item, app: &mut FrankApp, edits: &mut Vec<Command>) {
        let ItemKind::GuideStep(step) = &item.kind else { return };
        let board = app.current;
        let mut update = step_update(board, item.id);
        let mut is_changed = false;
        ui.horizontal(|ui| {
            let mut is_done = step.is_done;
            is_changed |= ui.checkbox(&mut is_done, tr("Done")).changed();
            if is_done != step.is_done {
                update.is_done = Some(is_done);
            }
            let face = if step.is_flipped { "Show my work" } else { "Show the guide" };
            if ui.button(face).clicked() {
                update.is_flipped = Some(!step.is_flipped);
                is_changed = true;
            }
        });
        is_changed |= text_row(ui, "Guide", &step.guide_name, &mut update.guide_name, false);
        is_changed |= text_row(ui, "Title", &step.front.title, &mut update.title, false);
        is_changed |= text_row(ui, "Subtitle", &step.front.subtitle, &mut update.subtitle, false);
        is_changed |= text_row(ui, "My work", &step.front.content, &mut update.content, true);
        is_changed |= image_row(ui, app, step, &mut update);
        ui.collapsing("The guide (back)", |ui| {
            let back = &step.back;
            is_changed |= text_row(ui, "Why it matters", &back.why, &mut update.why, true);
            is_changed |= text_row(ui, "How", &back.how, &mut update.how, true);
            is_changed |= text_row(ui, "Questions", &back.questions, &mut update.questions, true);
            is_changed |= text_row(ui, "Weak example", &back.weak_example, &mut update.weak_example, true);
            is_changed |= text_row(ui, "Strong example", &back.strong_example, &mut update.strong_example, true);
            is_changed |= text_row(ui, "Exercise", &back.exercise, &mut update.exercise, true);
        });
        if is_changed {
            edits.push(Command::Guide(GuideCommand::StepUpdate(update)));
        }
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("Add a step")).clicked() {
                edits.push(Command::Guide(GuideCommand::StepAdd(GuideStepAdd { board, item: item.id })));
            }
            if ui.button(tr("Show every back")).clicked() {
                edits.push(flip_all(board, step, true));
            }
            if ui.button(tr("Show every front")).clicked() {
                edits.push(flip_all(board, step, false));
            }
            if ui.button(tr("Step view")).clicked() {
                crate::templates::open_step_view(app, item.id);
            }
        });
    }
}

/// One labelled text field of the inspector. Sets `out` and returns true when the user changed the text.
fn text_row(ui: &mut egui::Ui, label: &str, current: &str, out: &mut Option<String>, is_multiline: bool) -> bool {
    ui.label(egui::RichText::new(label).color(theme::text_secondary()));
    let mut text = current.to_owned();
    let field = if is_multiline {
        egui::TextEdit::multiline(&mut text).desired_rows(3).desired_width(f32::INFINITY)
    } else {
        egui::TextEdit::singleline(&mut text).desired_width(f32::INFINITY)
    };
    let is_changed = ui.add(field).changed();
    if is_changed {
        *out = Some(text);
    }
    is_changed
}

/// The front's image: none, or one of the images on the board (drop or import it first). Sets `update.image` and
/// returns true when the user picked another one.
// ponytail: only images already on the board are offered; an upload button comes with the image picker work.
fn image_row(ui: &mut egui::Ui, app: &FrankApp, step: &GuideStep, update: &mut GuideStepUpdate) -> bool {
    let mut images: Vec<(&str, &str)> = Vec::new();
    for item in app.doc.items.iter().take(MAX_IMAGE_SCAN) {
        if let ItemKind::Media { asset, media: MediaKind::Image | MediaKind::Gif } = &item.kind
            && !images.iter().any(|(known, _)| known == asset)
        {
            images.push((asset.as_str(), item.name.as_str()));
        }
    }
    let mut chosen = step.front.image.clone();
    let shown = chosen
        .as_deref()
        .and_then(|asset| images.iter().find(|(known, _)| *known == asset).map(|(_, name)| *name))
        .unwrap_or(if chosen.is_some() { "Image" } else { "None" });
    ui.label(egui::RichText::new(tr("Image")).color(theme::text_secondary()));
    egui::ComboBox::from_id_salt(("fc-guide-image", step.guide.0, step.number)).selected_text(shown).show_ui(ui, |ui| {
        ui.selectable_value(&mut chosen, None, "None");
        for (asset, name) in &images {
            ui.selectable_value(&mut chosen, Some((*asset).to_owned()), *name);
        }
    });
    if chosen == step.front.image {
        return false;
    }
    update.image = Some(chosen);
    true
}

fn flip_all(board: BoardId, step: &GuideStep, is_flipped: bool) -> Command {
    Command::Guide(GuideCommand::FlipAll(GuideFlipAll { board, guide: step.guide, is_flipped }))
}

/// A `GuideStepUpdate` for `item` with no fields set.
pub fn step_update(board: BoardId, item: Id) -> GuideStepUpdate {
    GuideStepUpdate { board, item, ..Default::default() }
}

/// The command that stores a step's new content (rich text).
fn content_update(board: BoardId, item: Id, content: String) -> Command {
    Command::Guide(GuideCommand::StepUpdate(GuideStepUpdate { content: Some(content), ..step_update(board, item) }))
}

/// Paints the front and returns the card's new height when the content needs more or less room.
fn paint_front(paint: &mut CardPaint<'_>, view: &CardView<'_>, step: &GuideStep) -> Option<V2> {
    let geo = view.geo;
    let size = view.transform.size;
    let layout = front_layout(step, size);
    if let Some(asset) = &step.front.image {
        paint_image(paint, geo, asset, layout.image_height);
    }
    if !geo.shows_text(LABEL_FONT) {
        return None;
    }
    let width = size.x - PAD * 2.0 - ICON_SIZE - 8.0;
    let label = step_label(step);
    let label_line = Line { text: &label, font: paint.fonts.strong(LABEL_FONT), color: theme::text_secondary() };
    geo.line_mid(paint.painter, label_line, vec2(PAD, layout.label_top + LABEL_HEIGHT * 0.5), width, Anchor::Start);
    if view.editing != Some(Field::Part(TITLE_PART)) {
        let (text, color) = placeholder(&step.front.title, "Untitled step", view.text_color());
        let title = Line { text, font: paint.fonts.strong(TITLE_FONT), color };
        let at = vec2(PAD, layout.title_top + TITLE_HEIGHT * 0.5);
        geo.line_mid(paint.painter, title, at, size.x - PAD * 2.0, Anchor::Start);
    }
    if !step.front.subtitle.is_empty() && view.editing != Some(Field::Part(SUBTITLE_PART)) {
        let subtitle = Line {
            text: &step.front.subtitle,
            font: paint.fonts.regular(SUBTITLE_FONT),
            color: theme::text_secondary(),
        };
        let at = vec2(PAD, layout.subtitle_top + SUBTITLE_HEIGHT * 0.5);
        geo.line_mid(paint.painter, subtitle, at, size.x - PAD * 2.0, Anchor::Start);
    }
    let ctx = paint.painter.ctx();
    let context = RichContext::for_board(ctx, paint.ws, paint.board);
    let rich = GuideStepCard.rich_text(view.item, Field::Main, size, &context)?;
    let measured = rich_card::measure(ctx, &rich, rich.width);
    if step.front.content.is_empty() && view.editing.is_none() {
        let hint = Line { text: rich.hint, font: paint.fonts.regular(CONTENT_FONT), color: theme::text_secondary() };
        let at = vec2(PAD, layout.content_top + CONTENT_FONT * 0.75);
        geo.line_mid(paint.painter, hint, at, size.x - PAD * 2.0, Anchor::Start);
    } else {
        rich_card::paint(paint, view, &rich, &measured);
    }
    let needed = layout.content_top + measured.height() + CONTENT_GAP + FOOTER_HEIGHT;
    let height = needed.max(guide::STEP_SIZE.y).ceil();
    if (height - size.y).abs() > 0.5 { Some(v2(size.x, height)) } else { None }
}

/// "Step 2 · Three-act story".
fn step_label(step: &GuideStep) -> String {
    if step.guide_name.is_empty() {
        return format!("STEP {}", step.number);
    }
    format!("STEP {} · {}", step.number, step.guide_name.to_uppercase())
}

/// `text`, or a muted placeholder when it is empty.
fn placeholder<'a>(text: &'a str, hint: &'a str, color: Color32) -> (&'a str, Color32) {
    if text.is_empty() { (hint, theme::text_secondary()) } else { (text, color) }
}

/// The back: the step's title, then each section of the guide, cut to the card.
fn paint_back(paint: &CardPaint<'_>, geo: &Geo, step: &GuideStep) {
    if !geo.shows_text(BACK_FONT) {
        return;
    }
    let size = geo.size;
    let width = size.x - PAD * 2.0;
    let label = format!("HOW TO · STEP {}", step.number);
    let label_line = Line { text: &label, font: paint.fonts.strong(LABEL_FONT), color: theme::text_secondary() };
    geo.line_mid(paint.painter, label_line, vec2(PAD, PAD + LABEL_HEIGHT * 0.5), width - ICON_SIZE, Anchor::Start);
    let (title, color) = placeholder(&step.front.title, "Untitled step", theme::text_primary());
    let title_line = Line { text: title, font: paint.fonts.strong(SUBTITLE_FONT + 2.0), color };
    let title_at = vec2(PAD, PAD + LABEL_HEIGHT + SUBTITLE_HEIGHT * 0.5);
    geo.line_mid(paint.painter, title_line, title_at, width, Anchor::Start);
    let bottom = size.y - FOOTER_HEIGHT;
    let mut top = PAD + LABEL_HEIGHT + SUBTITLE_HEIGHT + SECTION_GAP;
    let sections = step.back.sections();
    if sections.is_empty() {
        let text = "No guide yet: write it in the inspector.";
        let hint = Line { text, font: paint.fonts.regular(BACK_FONT), color: theme::text_secondary() };
        geo.line_mid(paint.painter, hint, vec2(PAD, top + BACK_FONT), width, Anchor::Start);
        return;
    }
    for (heading, text) in sections {
        // A heading needs room for itself and one line of its text.
        if top + SECTION_FONT + 6.0 + BACK_FONT * 1.3 > bottom {
            break;
        }
        let heading_line = Line {
            text: heading,
            font: paint.fonts.strong(SECTION_FONT),
            color: theme::text_secondary(),
        };
        geo.line_mid(paint.painter, heading_line, vec2(PAD, top + SECTION_FONT * 0.6), width, Anchor::Start);
        top += SECTION_FONT + 6.0;
        let plain = fc_core::richtext::plain_text(text);
        let used = paint_clipped(paint, geo, &plain, vec2(PAD, top), width, bottom - top);
        top += used + SECTION_GAP;
    }
}

/// Wrapped text at local `min`, with as many lines as fit in `max_height` and "…" after the last one. Returns
/// the height it used (world units).
fn paint_clipped(paint: &CardPaint<'_>, geo: &Geo, text: &str, min: Vec2, width: f32, max_height: f32) -> f32 {
    let line_height = BACK_FONT * 1.3;
    let rows = (max_height / line_height).floor();
    if rows < 1.0 {
        return 0.0;
    }
    let color = theme::text_primary().gamma_multiply(geo.opacity);
    let wrap = TextWrapping {
        max_width: width,
        max_rows: rows as usize,
        break_anywhere: false,
        overflow_character: Some('…'),
    };
    let plain = PlainText { text, font: FontId::proportional(BACK_FONT), color, wrap, breaks_on_newline: true };
    let zoomed = geo.zoomed_plain(paint.painter, &plain);
    let height = zoomed.reference_size.y;
    let (galley, origin) = zoomed.placed(paint.painter, geo.at(min), geo.rotation);
    let shape = epaint::TextShape::new(origin, galley, color).with_angle(geo.rotation);
    paint.painter.add(shape);
    height
}

/// The done check, top-right on both faces.
fn paint_header_check(paint: &CardPaint<'_>, geo: &Geo, step: &GuideStep) {
    let color = if step.is_done { theme::accent() } else { theme::border_control() };
    let icon = if step.is_done { Icon::CheckCircle } else { Icon::Circle };
    let center = vec2(geo.size.x - PAD - ICON_SIZE * 0.5, PAD + LABEL_HEIGHT * 0.5);
    geo.icon(paint.painter, icon, center, ICON_SIZE, color);
}

/// The flip button, and the guide's progress on the hovered or selected card.
fn paint_footer(paint: &CardPaint<'_>, geo: &Geo, step: &GuideStep, progress: Option<guide::Progress>) {
    if !geo.shows_text(FOOTER_FONT) {
        return;
    }
    let middle = geo.size.y - FOOTER_HEIGHT * 0.5;
    geo.icon(
        paint.painter,
        Icon::ArrowsClockwise,
        vec2(PAD + ICON_SIZE * 0.5, middle),
        ICON_SIZE * 0.8,
        theme::text_secondary(),
    );
    let label = if step.is_flipped { "My work" } else { "How to" };
    let flip = Line { text: label, font: paint.fonts.regular(FOOTER_FONT), color: theme::text_secondary() };
    geo.line_mid(paint.painter, flip, vec2(PAD + ICON_SIZE + 4.0, middle), geo.size.x * 0.5, Anchor::Start);
    if let Some(progress) = progress {
        let text = format!("{} of {} done", progress.done, progress.total);
        let line = Line { text: &text, font: paint.fonts.regular(FOOTER_FONT), color: theme::text_secondary() };
        geo.line_mid(paint.painter, line, vec2(geo.size.x - PAD, middle), geo.size.x * 0.5, Anchor::End);
    }
}

fn check_rect(geo: &Geo) -> Rect {
    let min = vec2(geo.size.x - PAD - ICON_SIZE, PAD + (LABEL_HEIGHT - ICON_SIZE) * 0.5);
    geo.sub(min, Vec2::splat(ICON_SIZE))
}

fn flip_rect(geo: &Geo) -> Rect {
    let min = vec2(PAD, geo.size.y - FOOTER_HEIGHT);
    geo.sub(min, vec2(geo.size.x * 0.4, FOOTER_HEIGHT))
}

/// The front's image across the top of the card.
fn paint_image(paint: &mut CardPaint<'_>, geo: &Geo, asset: &str, height: f32) {
    let area = vec2(geo.size.x, height);
    let display_px = geo.size.x * geo.scale * paint.painter.ctx().pixels_per_point();
    let frame = paint.media.frame_sized(paint.painter.ctx(), asset, MediaKind::Image, false, false, display_px);
    let corners = radius_top(CARD_RADIUS * geo.scale);
    match frame {
        MediaFrame::Ready { texture, size } => {
            let tint = Color32::WHITE.gamma_multiply(geo.opacity);
            let shape = epaint::RectShape::filled(geo.sub(Vec2::ZERO, area), corners, tint)
                .with_texture(texture, cover_uv(size, area * geo.scale));
            paint.painter.add(shape.with_angle(geo.rotation));
        }
        MediaFrame::Loading => {
            paint.is_loading = true;
            geo.fill(paint.painter, Vec2::ZERO, area, corners, skeleton());
        }
        MediaFrame::Failed(_) => geo.fill(paint.painter, Vec2::ZERO, area, corners, skeleton()),
    }
}

/// "New guide": a guide of one empty step at the clicked point, ready for its title.
fn add_guide(app: &mut FrankApp, at: V2) {
    let step = StepContent { front: StepFront { title: "Step 1".into(), ..Default::default() }, ..Default::default() };
    let name = "My guide".to_owned();
    let create = GuideCreate { board: app.current, name, steps: vec![step], at: Some(at), columns: None };
    if let Ok(outcome) = app.dispatch(Command::Guide(GuideCommand::Create(create)))
        && let Some(item) = outcome.items.first()
    {
        app.sel.set(*item);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_front_leaves_room_for_an_image_and_skips_an_empty_subtitle() {
        let mut step = GuideStep::default();
        let plain = front_layout(&step, guide::STEP_SIZE);
        step.front.image = Some("abc.png".into());
        step.front.subtitle = "Why".into();
        let full = front_layout(&step, guide::STEP_SIZE);
        assert_eq!(plain.image_height, 0.0);
        assert!(full.label_top > plain.label_top);
        assert_eq!(full.content_top - full.subtitle_top, SUBTITLE_HEIGHT + CONTENT_GAP);
        assert_eq!(plain.content_top - plain.subtitle_top, CONTENT_GAP);
    }

    #[test]
    fn the_label_names_the_step_and_its_guide() {
        let step = GuideStep { number: 2, guide_name: "Three acts".into(), ..Default::default() };
        assert_eq!(step_label(&step), "STEP 2 · THREE ACTS");
    }
}

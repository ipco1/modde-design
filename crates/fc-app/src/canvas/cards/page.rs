//! Page card (DR5.3, the spec's Document): a compact white card with the page's icon, title and word count
//! (DR5.3.1), or its title over the start of its text (DR5.3.2, "Card view"). A cover image, when the page has
//! one, fills the top of the card. Double-click opens the large editor (`page_editor`).

use super::{Card, CardPaint, CardView, DoubleClick, PartEdit, card_text};
use crate::app::FrankApp;
use crate::canvas::create::create_item;
use crate::canvas::menu::AddEntry;
use crate::canvas::paint::{Anchor, CARD_RADIUS, Fonts, Geo, Line, MUTED, SKELETON, card, cover_uv, radius_top};
use crate::canvas::rich_card::{self, RichContext, TextStyle};
use crate::canvas::{Field, Part};
use crate::icons::Icon;
use crate::media::{MediaCache, MediaFrame};
use crate::page_editor;
use crate::richtext::cache;
use crate::richtext::layout::LayoutParams;
use crate::richtext::look::{RichLook, Weight};
use crate::theme::{self, color};
use eframe::egui::{self, Color32, Painter, Vec2, epaint, vec2};
use fc_core::board_settings::CardIcon;
use fc_core::kinds::page::{Page, PageCommand, PageUpdate};
use fc_core::{BoardId, Command, Item, ItemKind, MediaKind, V2};

/// Context menu entries that add this kind at the clicked point.
pub const ADD: &[AddEntry] = &[AddEntry { label: "New page", icon: Icon::FileText, add: add_page }];

/// Size of a new page card (world units): a little wider than a note, for a title and a few preview lines.
const PAGE_SIZE: V2 = V2 { x: 240.0, y: 160.0 };
/// Inner padding of the card (world units).
const PAD: f32 = 16.0;
const ICON_SIZE: f32 = 24.0;
/// Space between the icon and the title below it (world units).
const ICON_GAP: f32 = 12.0;
const TITLE_FONT: f32 = 15.0;
const META_FONT: f32 = 12.0;
/// Height of the word count row at the bottom of the card (world units).
const META_ROW_HEIGHT: f32 = 32.0;
/// Body size of the preview text (world units): smaller than a note, so a few lines fit.
const PREVIEW_FONT: f32 = 12.0;
/// Space between the title and the preview below it (world units).
const PREVIEW_GAP: f32 = 8.0;
/// The preview lays out at most this much of the text; the card shows only its first lines.
const PREVIEW_MAX_BYTES: usize = 800;
/// Share of the card's height the cover takes.
const COVER_SHARE: f32 = 0.45;
/// The double-click part that opens the editor (a page has no inline parts).
const OPEN_EDITOR: Part = Part { id: 0, aspect: 0 };
/// Shown when the page has no title yet.
const UNTITLED: &str = "Untitled page";

pub struct PageCard;

impl Card for PageCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        let ItemKind::Page(page) = &view.item.kind else { return None };
        let geo = view.geo;
        let painter = paint.painter;
        card(painter, geo, color(view.item.style.fill, 1.0));
        let cover_height = match &page.cover {
            Some(asset) => paint_cover(paint, geo, asset),
            None => 0.0,
        };
        if !geo.shows_text(META_FONT) {
            return None;
        }
        let look = PageLook { fonts: paint.fonts, text_color: view.text_color(), top: cover_height };
        // Text laid out unrotated can't follow a rotated card; a rotated page shows its icon instead.
        let can_preview = page.shows_preview && geo.rotation == 0.0 && geo.shows_text(PREVIEW_FONT);
        if can_preview {
            let context = RichContext::for_board(painter.ctx(), paint.ws, paint.board);
            let preview_look = preview_look(&context, view.item);
            paint_preview(painter, geo, page, &look, preview_look);
        } else {
            paint_compact(painter, geo, page, &look);
        }
        let words = card_text::word_count(painter.ctx(), &page.content);
        let meta = Line { text: &word_label(words), font: paint.fonts.regular(META_FONT), color: MUTED };
        let meta_mid = vec2(PAD, geo.size.y - META_ROW_HEIGHT * 0.5);
        geo.line_mid(painter, meta, meta_mid, geo.size.x - PAD * 2.0, Anchor::Start);
        None
    }

    fn outline_radius(&self) -> f32 {
        CARD_RADIUS
    }

    fn double_click(&self, item: &Item, _local: V2, _size: V2) -> DoubleClick {
        match item.kind {
            ItemKind::Page(_) => DoubleClick::Edit(Field::Part(OPEN_EDITOR)),
            _ => DoubleClick::Nothing,
        }
    }

    /// The page is edited in the large editor, not on the card: ask for it and end editing on the card.
    fn edit_part(&self, ui: &mut egui::Ui, edit: PartEdit<'_>) -> Option<egui::Response> {
        if matches!(edit.item.kind, ItemKind::Page(_)) && edit.part == OPEN_EDITOR {
            page_editor::request_open(ui.ctx(), edit.board, edit.item.id);
        }
        None
    }

    fn has_text_color(&self) -> bool {
        true
    }

    fn inspector(&self, ui: &mut egui::Ui, item: &Item, board: BoardId, edits: &mut Vec<Command>) {
        let ItemKind::Page(page) = &item.kind else { return };
        let update = || PageUpdate { board, item: item.id, ..Default::default() };
        let mut title = page.title.clone();
        let title_edit = egui::TextEdit::singleline(&mut title).hint_text(UNTITLED).desired_width(f32::INFINITY);
        if ui.add(title_edit).changed() {
            edits.push(Command::Page(PageCommand::Update(PageUpdate { title: Some(title), ..update() })));
        }
        let mut shows_preview = page.shows_preview;
        if ui.checkbox(&mut shows_preview, "Show the start of the text").changed() {
            let toggle = PageUpdate { shows_preview: Some(shows_preview), ..update() };
            edits.push(Command::Page(PageCommand::Update(toggle)));
        }
        if page.cover.is_some() && ui.button("Remove cover").clicked() {
            edits.push(Command::Page(PageCommand::Update(PageUpdate { cover: Some(None), ..update() })));
        }
        ui.label(egui::RichText::new(word_label(page.word_count())).color(theme::text_secondary()));
        if ui.button("Open page").clicked() {
            page_editor::request_open(ui.ctx(), board, item.id);
        }
    }
}

/// "New page": adds an empty page at `point`, selects it and opens it in the editor, so the user types right away.
fn add_page(app: &mut FrankApp, point: V2) {
    let Some(id) = create_item(app, ItemKind::Page(Page::default()), point, PAGE_SIZE, None) else { return };
    app.sel.set(id);
    page_editor::open(app, app.current, id);
}

/// "1 word", "1,234 words".
pub fn word_label(words: usize) -> String {
    let digits = words.to_string();
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    if words == 1 { "1 word".to_owned() } else { format!("{grouped} words") }
}

/// What the text parts of the card share.
struct PageLook<'a> {
    fonts: &'a Fonts,
    text_color: Color32,
    /// Where the text area starts (below the cover), world units.
    top: f32,
}

/// Icon, then the title under it (DR5.3.1). With a cover, the icon sits left of the title instead.
fn paint_compact(painter: &Painter, geo: &Geo, page: &Page, look: &PageLook<'_>) {
    let title_width = geo.size.x - PAD * 2.0;
    let title = Line { text: title_of(page), font: look.fonts.strong(TITLE_FONT), color: look.text_color };
    if look.top > 0.0 {
        let row_mid = look.top + PAD + TITLE_FONT * 0.5;
        paint_icon(painter, geo, page, vec2(PAD + META_FONT * 0.5, row_mid), META_FONT + 4.0);
        let x = PAD + META_FONT + 12.0;
        geo.line_mid(painter, title, vec2(x, row_mid), title_width - (x - PAD), Anchor::Start);
        return;
    }
    let icon_center = vec2(PAD + ICON_SIZE * 0.5, PAD + ICON_SIZE * 0.5);
    paint_icon(painter, geo, page, icon_center, ICON_SIZE);
    let title_mid = PAD + ICON_SIZE + ICON_GAP + TITLE_FONT * 0.5;
    geo.line_mid(painter, title, vec2(PAD, title_mid), title_width, Anchor::Start);
}

/// The preview text's look, from the card's style: the same rules as a note's text (readable on the card's fill,
/// project colours).
fn preview_look(context: &RichContext, item: &Item) -> RichLook {
    let style = TextStyle {
        font_size: PREVIEW_FONT,
        weight: Weight::Regular,
        text_color: item.style.text_color,
        background: rich_card::background_of(item.style.fill),
    };
    rich_card::look(context, &style)
}

/// Title on top, then the first lines of the text, cut at the word count row (DR5.3.2).
fn paint_preview(painter: &Painter, geo: &Geo, page: &Page, look: &PageLook<'_>, preview_look: RichLook) {
    let width = geo.size.x - PAD * 2.0;
    let title_mid = look.top + PAD + TITLE_FONT * 0.5;
    let title = Line { text: title_of(page), font: look.fonts.strong(TITLE_FONT), color: look.text_color };
    geo.line_mid(painter, title, vec2(PAD, title_mid), width, Anchor::Start);
    let text_top = look.top + PAD + TITLE_FONT + PREVIEW_GAP;
    let text_bottom = geo.size.y - META_ROW_HEIGHT;
    if text_bottom <= text_top || page.content.trim().is_empty() {
        return;
    }
    let params = LayoutParams { width, scale: geo.scale, look: preview_look };
    let source = card_text::start_of(&page.content, PREVIEW_MAX_BYTES);
    let layout = cache::shared_layout(painter.ctx(), source, &params);
    let clip = geo.sub(vec2(PAD, text_top), vec2(width, text_bottom - text_top));
    let clipped = painter.with_clip_rect(clip.intersect(painter.clip_rect()));
    layout.paint(&clipped, geo.at(vec2(PAD, text_top)), geo.opacity);
}

fn title_of(page: &Page) -> &str {
    if page.title.trim().is_empty() { UNTITLED } else { &page.title }
}

/// The page's icon: the one it chose from the icon set, its letters, or the document icon.
fn paint_icon(painter: &Painter, geo: &Geo, page: &Page, center: Vec2, size: f32) {
    let icon = match &page.icon {
        CardIcon::Library { name } => Icon::ALL.iter().copied().find(|icon| icon.slug() == name),
        CardIcon::Initials { text } => {
            let font = egui::FontId::proportional(size * 0.6);
            let letters = Line { text, font, color: theme::text_secondary() };
            geo.line_mid(painter, letters, center - vec2(size * 0.5, 0.0), size, Anchor::Start);
            return;
        }
        // ponytail: an image icon shows the document icon on the card; draw the image once boards draw theirs.
        CardIcon::Auto | CardIcon::Image { .. } => None,
    };
    geo.icon(painter, icon.unwrap_or(Icon::FileText), center, size, theme::text_secondary());
}

/// Paints the cover across the top of the card and returns its height (world units).
fn paint_cover(paint: &mut CardPaint<'_>, geo: &Geo, asset: &str) -> f32 {
    let height = (geo.size.y * COVER_SHARE).round();
    let area = vec2(geo.size.x, height);
    let display_px = geo.size.x * geo.scale * paint.painter.ctx().pixels_per_point();
    let frame = cover_frame(paint.media, paint.painter.ctx(), asset, display_px);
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
            geo.fill(paint.painter, Vec2::ZERO, area, corners, paint.skeleton);
        }
        MediaFrame::Failed(_) => geo.fill(paint.painter, Vec2::ZERO, area, corners, SKELETON),
    }
    height
}

fn cover_frame(media: &mut MediaCache, ctx: &egui::Context, asset: &str, display_px: f32) -> MediaFrame {
    media.frame_sized(ctx, asset, MediaKind::Image, false, false, display_px)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_labels_group_thousands_and_say_one_word() {
        assert_eq!(word_label(0), "0 words");
        assert_eq!(word_label(1), "1 word");
        assert_eq!(word_label(999), "999 words");
        assert_eq!(word_label(1234567), "1,234,567 words");
    }
}

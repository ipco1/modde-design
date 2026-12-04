//! Painting a table card: the title, the header with column letters and names, row numbers, grid lines and each
//! cell by what it shows (text, rich text, numbers, checkboxes, stars, chips, links, pages, marked errors).
//!
//! Only the rows and columns on screen are painted. Too small to read, the card shows its grid without text.

use super::cache::TableView;
use super::display::{CellShow, Chip};
use super::layout::{ADD_COLUMN_WIDTH, PADDING, ROW_HEIGHT, TableLayout};
use crate::canvas::cards::{CardPaint, CardView};
use crate::canvas::paint::{Anchor, Geo, Line, card, radius, card_surface, content_theme, flatten};
use crate::canvas::rich_card::{self, RichContext, TextStyle};
use crate::icons::Icon;
use crate::richtext::cache as rich_cache;
use crate::richtext::layout::LayoutParams;
use crate::richtext::look::Weight;
use crate::theme;
use eframe::egui::{Color32, Rect, Stroke, StrokeKind, Vec2, epaint, pos2, vec2};
use fc_core::Rgba;
use fc_core::color::ColorRef;
use fc_core::color::palette;
use fc_core::formula::column_letters;
use fc_core::kinds::table::cell::MAX_RATING;
use fc_core::kinds::{CellAlign, Table};
use fc_core::project_info::ProjectColor;

pub const TITLE_FONT: f32 = 15.0;
pub const HEADER_FONT: f32 = 12.0;
pub const CELL_FONT: f32 = 13.0;
/// Row numbers, column letters, chips.
pub const SMALL_FONT: f32 = 11.0;
/// Inset of a cell's content from its left and right edges.
pub const CELL_PAD: f32 = 8.0;
const CHIP_HEIGHT: f32 = 18.0;
const CHIP_PAD: f32 = 6.0;
const CHIP_GAP: f32 = 4.0;
const CHECK_SIZE: f32 = 14.0;
const STAR_SIZE: f32 = 14.0;
const STAR_GAP: f32 = 2.0;
const ICON_SIZE: f32 = 14.0;
/// Side of the red corner that marks a value that doesn't fit its column.
const INVALID_MARK: f32 = 6.0;
/// A chip's colour is mixed this far toward white, so its text stays readable.
const CHIP_TINT: f32 = 0.6;
/// Row lines are left out when rows are closer than this on screen (points).
const MIN_ROW_LINE_GAP_PX: f32 = 4.0;
const HAIRLINE: f32 = 1.0;


/// How a card paints this frame.
pub struct PaintState {
    /// Selected or open: the "+ Row" and "+" buttons show.
    pub is_active: bool,
    /// The cell under the open editor (stored row, column), left out.
    pub hidden_cell: Option<(usize, usize)>,
    /// Columns whose header shows a filter is set, by position.
    pub filtered: Vec<bool>,
}

/// Everything painting one cell needs.
struct CellPainter<'a> {
    paint: &'a CardPaint<'a>,
    geo: &'a Geo,
    context: RichContext,
    project_colors: &'a [ProjectColor],
}

pub fn paint(paint: &CardPaint<'_>, view: &CardView<'_>, table: &Table, table_view: &TableView, state: &PaintState) {
    let geo = view.geo;
    let layout = &table_view.layout;
    card(paint.painter, geo, view.fill());
    paint_title(paint, geo, table, layout);
    paint_header_band(paint, geo, layout);
    let band = visible_band(paint, geo, layout);
    paint_grid(paint, geo, layout, &band);
    if !geo.shows_text(SMALL_FONT) {
        return;
    }
    let project = paint.ws.project_info(paint.board);
    let painter = CellPainter {
        paint,
        geo,
        context: RichContext::for_board(paint.painter.ctx(), paint.ws, paint.board),
        project_colors: &project.colors,
    };
    paint_headers(paint, geo, table, layout, &band, state);
    for position in band.rows.clone() {
        let row = layout.rows[position];
        paint_row_number(paint, geo, layout, position, row);
        for column in band.columns.clone() {
            if layout.is_covered(row, column) || state.hidden_cell == Some((row, column)) {
                continue;
            }
            if let Some(rect) = layout.cell_rect(row, column) {
                painter.cell(table, table_view, row, column, rect);
            }
        }
    }
    for block in layout.blocks() {
        let is_hidden = state.hidden_cell == Some((block.row, block.column));
        if !is_hidden && block.rect.max.y >= band.top && block.rect.min.y <= band.bottom {
            // The block covers the grid lines between its cells.
            let inset = vec2(HAIRLINE, HAIRLINE);
            let (min, size) = (block.rect.min.to_vec2() + inset, block.rect.size() - inset * 2.0);
            geo.fill(paint.painter, min, size, radius(0.0), view.fill());
            painter.cell(table, table_view, block.row, block.column, block.rect);
        }
    }
    if state.is_active {
        paint_add_buttons(paint, geo, layout);
    }
}

/// The part of the card on screen: shown positions and column positions, and its local top and bottom.
struct Band {
    rows: std::ops::Range<usize>,
    columns: std::ops::Range<usize>,
    top: f32,
    bottom: f32,
}

fn visible_band(paint: &CardPaint<'_>, geo: &Geo, layout: &TableLayout) -> Band {
    let column_count = layout.column_x.len() - 1;
    if geo.rotation != 0.0 {
        // ponytail: a rotated table paints every row; cull in rotated space if someone rotates big tables.
        return Band { rows: 0..layout.rows.len(), columns: 0..column_count, top: 0.0, bottom: layout.size.y };
    }
    let origin = geo.at(Vec2::ZERO);
    let top = (paint.rect.min.y - origin.y) / geo.scale;
    let bottom = (paint.rect.max.y - origin.y) / geo.scale;
    let left = (paint.rect.min.x - origin.x) / geo.scale;
    let right = (paint.rect.max.x - origin.x) / geo.scale;
    let first_column = layout.column_x.partition_point(|edge| *edge < left).saturating_sub(1);
    let end_column = layout.column_x.partition_point(|edge| *edge < right).min(column_count);
    Band { rows: layout.positions_between(top, bottom), columns: first_column..end_column, top, bottom }
}

fn paint_title(paint: &CardPaint<'_>, geo: &Geo, table: &Table, layout: &TableLayout) {
    if !geo.shows_text(TITLE_FONT) {
        return;
    }
    let line = match table.title.trim() {
        "" => Line { text: "Untitled table", font: paint.fonts.strong(TITLE_FONT), color: theme::text_secondary() },
        title => Line { text: title, font: paint.fonts.strong(TITLE_FONT), color: theme::text_primary() },
    };
    let title = layout.title;
    geo.line_mid(paint.painter, line, vec2(title.min.x, title.center().y), title.width(), Anchor::Start);
}

fn paint_header_band(paint: &CardPaint<'_>, geo: &Geo, layout: &TableLayout) {
    let header = layout.header;
    let min = vec2(PADDING, header.min.y);
    let size = vec2(header.max.x + ADD_COLUMN_WIDTH - PADDING, header.height());
    geo.fill(paint.painter, min, size, radius(0.0), theme::bg_hover());
}

/// Row lines across the shown band, and column lines from the header to the last row.
fn paint_grid(paint: &CardPaint<'_>, geo: &Geo, layout: &TableLayout, band: &Band) {
    let stroke = Stroke::new(HAIRLINE, theme::border().gamma_multiply(geo.opacity));
    let line = |from: Vec2, to: Vec2| paint.painter.line_segment([geo.at(from), geo.at(to)], stroke);
    let left = PADDING;
    let right = layout.header.max.x;
    let body_bottom = layout.add_row.min.y;
    if ROW_HEIGHT * geo.scale >= MIN_ROW_LINE_GAP_PX {
        for position in band.rows.start..=band.rows.end {
            let y = layout.body_top + position as f32 * ROW_HEIGHT;
            line(vec2(left, y), vec2(right, y));
        }
    } else {
        line(vec2(left, body_bottom), vec2(right, body_bottom));
    }
    for x in &layout.column_x {
        line(vec2(*x, layout.header.min.y), vec2(*x, body_bottom));
    }
}

/// Each column's letter (as formulas name it) and its name. A filtered column's name is blue.
fn paint_headers(
    paint: &CardPaint<'_>,
    geo: &Geo,
    table: &Table,
    layout: &TableLayout,
    band: &Band,
    state: &PaintState,
) {
    let y = layout.header.center().y;
    for column in band.columns.clone() {
        let Some(data) = table.columns.get(column) else { continue };
        let cell = layout.header_cell(column);
        let letters = column_letters(column);
        let letter = Line { text: &letters, font: paint.fonts.regular(SMALL_FONT), color: theme::text_secondary() };
        let letter_at = vec2(cell.min.x + CELL_PAD, y);
        let letter_width = geo.line_mid(paint.painter, letter, letter_at, cell.width(), Anchor::Start);
        let name_x = cell.min.x + CELL_PAD + letter_width + CHIP_GAP;
        let is_filtered = state.filtered.get(column).copied().unwrap_or(false);
        let color = if is_filtered { theme::accent() } else { theme::text_secondary() };
        let name = if data.name.trim().is_empty() { "Untitled" } else { data.name.as_str() };
        let name_line = Line { text: name, font: paint.fonts.strong(HEADER_FONT), color };
        geo.line_mid(paint.painter, name_line, vec2(name_x, y), cell.max.x - CELL_PAD - name_x, Anchor::Start);
    }
}

fn paint_row_number(paint: &CardPaint<'_>, geo: &Geo, layout: &TableLayout, position: usize, row: usize) {
    let number_box = layout.row_number(position);
    let number = (row + 1).to_string();
    let line = Line { text: &number, font: paint.fonts.regular(SMALL_FONT), color: theme::text_secondary() };
    let at = vec2(number_box.max.x - CELL_PAD, number_box.center().y);
    geo.line_mid(paint.painter, line, at, number_box.width(), Anchor::End);
}

fn paint_add_buttons(paint: &CardPaint<'_>, geo: &Geo, layout: &TableLayout) {
    let add_row = layout.add_row;
    let line = Line { text: "+ Row", font: paint.fonts.regular(SMALL_FONT), color: theme::text_secondary() };
    let at = vec2(add_row.min.x + CELL_PAD, add_row.center().y);
    geo.line_mid(paint.painter, line, at, add_row.width(), Anchor::Start);
    let add_column = layout.add_column;
    geo.icon(paint.painter, Icon::Plus, add_column.center().to_vec2(), ICON_SIZE, theme::text_secondary());
}

impl CellPainter<'_> {
    fn cell(&self, table: &Table, table_view: &TableView, row: usize, column: usize, rect: Rect) {
        let Some(column_data) = table.columns.get(column) else { return };
        let style = table.rows[row].styles.get(&column_data.id).copied().unwrap_or_default();
        let fill = style.fill.map(|color| self.fill_of(color));
        if let Some(fill) = fill {
            let inset = vec2(HAIRLINE, HAIRLINE);
            let (min, size) = (rect.min.to_vec2() + inset, rect.size() - inset);
            self.geo.fill(self.paint.painter, min, size, radius(0.0), theme::color(fill, 1.0));
        }
        let background = fill.unwrap_or_else(|| rgba(card_surface()));
        let show = table_view.cell(row, column);
        let align = cell_align(table, row, column, show);
        let text_color = theme::color(palette::readable(rgba(theme::text_primary()), background), 1.0);
        match show {
            CellShow::Empty => {}
            CellShow::Text { is_rich: true, .. } if self.geo.rotation == 0.0 => {
                self.rich(table.cell(row, column), rect, background);
            }
            CellShow::Text { text, .. } | CellShow::Number(text) => self.text(text, rect, align, text_color),
            CellShow::Link(text) => {
                let link = theme::color(palette::readable(rgba(theme::accent()), background), 1.0);
                self.text(text, rect, align, link);
            }
            CellShow::Invalid(text) => {
                self.text(text, rect, align, text_color);
                self.invalid_mark(rect);
            }
            CellShow::Error(code) => {
                self.text(code, rect, align, theme::color(palette::readable(rgba(theme::danger()), background), 1.0));
            }
            CellShow::Check(is_checked) => self.check(rect, align, *is_checked),
            CellShow::Stars(stars) => self.stars(rect, align, *stars),
            CellShow::Chips(chips) => self.chips(chips, rect),
            CellShow::Page(has_page) => self.page(rect, *has_page),
        }
    }

    fn fill_of(&self, color: ColorRef) -> Rgba {
        color.fill(content_theme(), self.project_colors)
    }

    /// One line in the cell, cut with "…".
    fn text(&self, text: &str, rect: Rect, align: CellAlign, color: Color32) {
        if text.is_empty() {
            return;
        }
        let geo = self.geo;
        let font = self.paint.fonts.regular(CELL_FONT);
        let width = rect.width() - CELL_PAD * 2.0;
        let y = rect.min.y + ROW_HEIGHT.min(rect.height()) * 0.5;
        let line = Line { text, font: font.clone(), color };
        match align {
            CellAlign::Right => {
                geo.content_line_mid(self.paint.painter, line, vec2(rect.max.x - CELL_PAD, y), width, Anchor::End);
            }
            CellAlign::Center => {
                let measured = geo.galley(self.paint.painter, text, font, color, width).size().x / geo.scale;
                let x = rect.center().x - measured * 0.5;
                geo.content_line_mid(self.paint.painter, line, vec2(x, y), width, Anchor::Start);
            }
            CellAlign::Left | CellAlign::Auto => {
                let at = vec2(rect.min.x + CELL_PAD, y);
                geo.content_line_mid(self.paint.painter, line, at, width, Anchor::Start);
            }
        }
    }

    /// Formatted text, laid out through the shared rich text cache and clipped to the cell.
    fn rich(&self, source: &str, rect: Rect, background: Rgba) {
        let geo = self.geo;
        let text_color = rgba(theme::text_primary());
        let style = TextStyle { font_size: CELL_FONT, weight: Weight::Regular, text_color, background };
        let look = rich_card::look(&self.context, &style);
        let params = LayoutParams { width: rect.width() - CELL_PAD * 2.0, scale: geo.scale, look };
        let ctx = self.paint.painter.ctx();
        let shown = rich_cache::shared_display_now(ctx, source, &params);
        let top = rect.min.y + ((ROW_HEIGHT.min(rect.height()) - shown.layout.height()) * 0.5).max(0.0);
        let placed = shown.place(ctx, geo.at(vec2(rect.min.x + CELL_PAD, top)), geo.rotation);
        let clip = geo.sub(rect.min.to_vec2(), rect.size()).intersect(self.paint.rect);
        let clipped = self.paint.painter.with_clip_rect(clip);
        crate::search::paint_card_words(&clipped, geo, &placed.galley, placed.origin);
        shown.paint(&clipped, &placed, geo.opacity);
    }

    fn invalid_mark(&self, rect: Rect) {
        let corner = rect.right_top().to_vec2();
        let points = [corner, corner - vec2(INVALID_MARK, 0.0), corner + vec2(0.0, INVALID_MARK)];
        let points = points.map(|local| self.geo.at(local)).to_vec();
        let fill = theme::danger().gamma_multiply(self.geo.opacity);
        let shape = epaint::PathShape::convex_polygon(points, fill, Stroke::NONE);
        self.paint.painter.add(shape);
    }

    fn row_mid(rect: Rect) -> f32 {
        rect.min.y + ROW_HEIGHT.min(rect.height()) * 0.5
    }

    fn check(&self, rect: Rect, align: CellAlign, is_checked: bool) {
        let geo = self.geo;
        let x = mark_x(rect, align, CHECK_SIZE);
        let local = Rect::from_min_size(pos2(x, Self::row_mid(rect) - CHECK_SIZE * 0.5), Vec2::splat(CHECK_SIZE));
        let screen = geo.sub(local.min.to_vec2(), local.size());
        let corner = radius(3.0 * geo.scale);
        if is_checked {
            let fill = epaint::RectShape::filled(screen, corner, theme::accent().gamma_multiply(geo.opacity));
            self.paint.painter.add(fill.with_angle(geo.rotation));
            let tick = [vec2(0.25, 0.52), vec2(0.43, 0.70), vec2(0.76, 0.32)]
                .map(|fraction| geo.at(local.min.to_vec2() + fraction * CHECK_SIZE))
                .to_vec();
            let stroke = Stroke::new((1.5 * geo.scale).max(1.0), theme::icon_on_accent().gamma_multiply(geo.opacity));
            self.paint.painter.add(epaint::PathShape::line(tick, stroke));
            return;
        }
        let stroke = Stroke::new((1.5 * geo.scale).max(1.0), theme::text_secondary().gamma_multiply(geo.opacity));
        let outline = epaint::RectShape::stroke(screen, corner, stroke, StrokeKind::Inside);
        self.paint.painter.add(outline.with_angle(geo.rotation));
    }

    fn stars(&self, rect: Rect, align: CellAlign, stars: u8) {
        let x = mark_x(rect, align, stars_width());
        let y = Self::row_mid(rect);
        for star in 0..MAX_RATING {
            // ponytail: stars are amber (theme::warning()), my choice: rating is content, not chrome.
            let color = if star < stars { theme::warning() } else { theme::border_strong() };
            let center = vec2(x + f32::from(star) * (STAR_SIZE + STAR_GAP) + STAR_SIZE * 0.5, y);
            self.geo.icon(self.paint.painter, Icon::Star, center, STAR_SIZE, color);
        }
    }

    /// Status, tags and people as rounded chips, left to right while they fit.
    fn chips(&self, chips: &[Chip], rect: Rect) {
        let geo = self.geo;
        let mut x = rect.min.x + CELL_PAD;
        let right = rect.max.x - CELL_PAD;
        let y = Self::row_mid(rect);
        for chip in chips {
            if x >= right {
                return;
            }
            let fill = match chip.color {
                Some(color) => palette::mix(self.fill_of(color), rgba(card_surface()), CHIP_TINT),
                None => rgba(flatten(theme::bg_hover(), card_surface())),
            };
            let text_color = theme::color(palette::readable(rgba(theme::text_primary()), fill), 1.0);
            let font = self.paint.fonts.regular(SMALL_FONT);
            let room = right - x - CHIP_PAD * 2.0;
            let galley = geo.galley(self.paint.painter, &chip.name, font.clone(), text_color, room);
            let text_width = galley.size().x / geo.scale;
            let width = (text_width + CHIP_PAD * 2.0).min(right - x);
            let min = vec2(x, y - CHIP_HEIGHT * 0.5);
            let corners = radius(CHIP_HEIGHT * 0.5 * geo.scale);
            geo.fill(self.paint.painter, min, vec2(width, CHIP_HEIGHT), corners, theme::color(fill, 1.0));
            let line = Line { text: &chip.name, font, color: text_color };
            geo.line_mid(self.paint.painter, line, vec2(x + CHIP_PAD, y), room, Anchor::Start);
            x += width + CHIP_GAP;
        }
    }

    fn page(&self, rect: Rect, has_page: bool) {
        if !has_page {
            return;
        }
        let geo = self.geo;
        let y = Self::row_mid(rect);
        let icon_center = vec2(rect.min.x + CELL_PAD + ICON_SIZE * 0.5, y);
        geo.icon(self.paint.painter, Icon::FileText, icon_center, ICON_SIZE, theme::text_secondary());
        let line = Line { text: "Page", font: self.paint.fonts.regular(CELL_FONT), color: theme::text_secondary() };
        let x = rect.min.x + CELL_PAD + ICON_SIZE + CHIP_GAP;
        geo.line_mid(self.paint.painter, line, vec2(x, y), rect.max.x - CELL_PAD - x, Anchor::Start);
    }
}

/// How a cell's content is aligned: its own alignment, else its column's, else numbers right and the rest left.
pub fn cell_align(table: &Table, row: usize, column: usize, show: &CellShow) -> CellAlign {
    let Some(column_data) = table.columns.get(column) else { return CellAlign::Left };
    let style = table.rows.get(row).and_then(|row| row.styles.get(&column_data.id)).copied().unwrap_or_default();
    match (style.align, column_data.align) {
        (CellAlign::Auto, CellAlign::Auto) if show.is_numeric() => CellAlign::Right,
        (CellAlign::Auto, CellAlign::Auto) => CellAlign::Left,
        (CellAlign::Auto, column_align) => column_align,
        (cell_align, _) => cell_align,
    }
}

/// Where a mark of `width` sits in the cell for `align`, as the x of its left edge.
fn mark_x(rect: Rect, align: CellAlign, width: f32) -> f32 {
    match align {
        CellAlign::Right => rect.max.x - CELL_PAD - width,
        CellAlign::Center => rect.center().x - width * 0.5,
        CellAlign::Left | CellAlign::Auto => rect.min.x + CELL_PAD,
    }
}

fn stars_width() -> f32 {
    let total = f32::from(MAX_RATING);
    total * STAR_SIZE + (total - 1.0) * STAR_GAP
}

/// The rating a click at local `x` in a rating cell sets: the star under it (1 to 5), `None` beside the stars.
pub fn star_at(rect: Rect, align: CellAlign, x: f32) -> Option<u8> {
    let offset = x - mark_x(rect, align, stars_width());
    if offset < 0.0 || offset > stars_width() {
        return None;
    }
    let star = (offset / (STAR_SIZE + STAR_GAP)).floor() as u8 + 1;
    Some(star.min(MAX_RATING))
}

pub fn rgba(color: Color32) -> Rgba {
    let [r, g, b, _] = color.to_array();
    Rgba::rgb(r, g, b)
}

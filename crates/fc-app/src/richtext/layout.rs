//! Markdown source → one egui [`Galley`] plus the shapes drawn with it (bullets, boxes, bars, rules).
//!
//! The card and the editor use the same layout, so text doesn't move when editing starts:
//! - The galley holds the **whole source**, character for character, so the editor's `TextEdit` can map its caret.
//!   Markup is laid out at [`HIDDEN_FONT_SIZE`] and transparent, so it takes no room. Inline markup and the markers
//!   of text lines stay hidden in [`Mode::Edit`] too; only code fences, table rows and a video's address show on
//!   the caret's line, muted.
//! - Each source line is laid out on its own at its own wrap width. Its rows are then moved right (indent, list
//!   gutter, centring) and down (block spacing), and the lines are joined with [`Galley::concat`]. Moving rows gives
//!   hanging indents and per-line centring, which a single `LayoutJob` can't do.
//! - Bullets, numbers, checkboxes, quote bars, callout and code boxes, dividers, toggle arrows and table rules are
//!   [`Decoration`]s placed from the final row positions.
//! - At any scale but the measuring one, the rows come from a reference layout of the same text
//!   ([`layout_pinned`], `rows.rs`): the same line breaks and the same row positions times the scale, so zooming
//!   never re-wraps a text or moves its rows against its card.
//!
//! Everything is in layout points: world units × the scale the layout was made at.

use super::rows::{self, RowPlan, RowSnap};
use super::look::{
    self, BOX_CORNER, BOX_GAP, BOX_PADDING, BULLET_RADIUS, CALLOUT_BAR_WIDTH, CHECKBOX_SIZE, FormatContext,
    HEADING_GAP, INDENT_STEP, LIST_GUTTER, QUOTE_BAR_STRENGTH, QUOTE_BAR_WIDTH, QUOTE_GUTTER, RichLook,
    TABLE_CELL_PADDING, TOGGLE_GUTTER, VIDEO_ASPECT, VIDEO_GAP, VIDEO_MAX_HEIGHT, line_metrics,
};
use crate::theme;
use eframe::egui::epaint::{CornerRadius, TextShape};
use eframe::egui::epaint::FontsView;
use eframe::egui::text::{Galley, LayoutJob, TextFormat, TextWrapping};
use eframe::egui::{self, Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, pos2, vec2};
use fc_core::richtext::edit::{hidden_prefix, line_at};
use fc_core::richtext::inline::{RunRole, runs};
use fc_core::richtext::lines::{
    LineInfo, LineKind, column_align, lines, lines_of_short_text, list_numbers, table_cells, video_line,
};
use fc_core::richtext::{Align, ColumnAlign, LinkTarget, VideoSource};
use fc_core::typography::{TextAlign, TextCase, apply_case};
use std::ops::Range;
use std::sync::Arc;

/// What to lay out at: the text area's width and the zoom.
#[derive(Clone, Debug, PartialEq)]
pub struct LayoutParams {
    /// Width of the text area in world units.
    pub width: f32,
    /// Screen points per world unit (zoom × the item's scale).
    pub scale: f32,
    pub look: RichLook,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// On a card: every marker hidden, closed toggles folded.
    Display,
    /// In the editor: markers around the caret (a byte offset) shown, nothing folded.
    Edit { caret: usize },
}

/// Something a click on displayed text can act on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HitTarget {
    /// The checkbox of source line `line` (see `fc_core::richtext::edit::toggle_check`).
    Check { line: usize },
    /// The arrow of the toggle on source line `line` (see `fc_core::richtext::edit::toggle_fold`).
    Fold { line: usize },
    Link(LinkTarget),
}

#[derive(Clone, Debug)]
struct Hit {
    rect: Rect,
    target: HitTarget,
}

/// The coloured bar on a callout's left edge.
#[derive(Clone, Copy, Debug)]
struct Bar {
    width: f32,
    color: Color32,
}

/// A shape drawn with the text, in layout points from the galley's origin.
#[derive(Clone, Debug)]
enum Decoration {
    /// Code and callout backgrounds, with an optional bar on the left edge.
    Panel { rect: Rect, fill: Color32, bar: Option<Bar> },
    QuoteBar { rect: Rect, color: Color32 },
    /// List marks take the look's text colours, so a dark or coloured card shows them in its own ink.
    Bullet { center: Pos2, radius: f32, is_hollow: bool, color: Color32 },
    Number { galley: Arc<Galley>, pos: Pos2 },
    CheckBox { rect: Rect, is_checked: bool, edge: Color32 },
    FoldArrow { center: Pos2, size: f32, is_open: bool, color: Color32 },
    Rule { from: Pos2, to: Pos2, color: Color32 },
    /// The empty box a media block's picture goes in (DR5.3.3, DR6.6). Callers with a picture paint it over this
    /// box ([`RichLayout::videos`]); without one, the grey box is what shows, with a play mark unless the block is a
    /// picture (an image or a GIF file).
    Poster { rect: Rect, has_play_mark: bool },
}

impl Decoration {
    /// Panels and bars go under the text; marks in the gutter go over it.
    fn is_behind_text(&self) -> bool {
        matches!(self, Decoration::Panel { .. } | Decoration::QuoteBar { .. } | Decoration::Poster { .. })
    }

    fn shape(&self, origin: Vec2, opacity: f32, scale: f32) -> Shape {
        let fade = |color: Color32| color.gamma_multiply(opacity);
        let hairline = (scale * 1.0).max(1.0);
        match self {
            Decoration::Panel { rect, fill, bar } => {
                let corner = CornerRadius::same((BOX_CORNER * scale).round().clamp(0.0, 255.0) as u8);
                let mut shapes = vec![Shape::rect_filled(rect.translate(origin), corner, fade(*fill))];
                if let Some(bar) = bar {
                    let bar_rect = Rect::from_min_size(rect.min, vec2(bar.width, rect.height())).translate(origin);
                    shapes.push(Shape::rect_filled(bar_rect, CornerRadius::ZERO, fade(bar.color)));
                }
                Shape::Vec(shapes)
            }
            Decoration::QuoteBar { rect, color } => Shape::rect_filled(rect.translate(origin), 0.0, fade(*color)),
            Decoration::Bullet { center, radius, is_hollow: false, color } => {
                Shape::circle_filled(*center + origin, *radius, fade(*color))
            }
            Decoration::Bullet { center, radius, is_hollow: true, color } => {
                Shape::circle_stroke(*center + origin, *radius, Stroke::new(hairline, fade(*color)))
            }
            Decoration::Number { galley, pos } => {
                // The number's colour is in its galley; the fallback is never used.
                Shape::Text(
                    TextShape::new(*pos + origin, galley.clone(), theme::text_secondary()).with_opacity_factor(opacity),
                )
            }
            Decoration::CheckBox { rect, is_checked, edge } => {
                check_box_shape(rect.translate(origin), *is_checked, *edge, opacity, scale)
            }
            Decoration::FoldArrow { center, size, is_open, color } => {
                fold_arrow_shape(*center + origin, *size, *is_open, *color, opacity)
            }
            Decoration::Rule { from, to, color } => {
                Shape::line_segment([*from + origin, *to + origin], Stroke::new(hairline, fade(*color)))
            }
            Decoration::Poster { rect, has_play_mark } => {
                poster_shape(rect.translate(origin), *has_play_mark, opacity, scale)
            }
        }
    }
}

/// The box of a media block with no picture yet: a grey panel, with a play mark in the middle for a video.
fn poster_shape(rect: Rect, has_play_mark: bool, opacity: f32, scale: f32) -> Shape {
    let corner = CornerRadius::same((BOX_CORNER * scale).round().clamp(0.0, 255.0) as u8);
    let panel = Shape::rect_filled(rect, corner, theme::bg_hover().gamma_multiply(opacity));
    if !has_play_mark {
        return panel;
    }
    let half = (rect.height() * 0.12).clamp(4.0, 16.0 * scale.max(1.0));
    let center = rect.center();
    let mark = vec![
        center + vec2(-half * 0.6, -half),
        center + vec2(-half * 0.6, half),
        center + vec2(half, 0.0),
    ];
    let play = Shape::convex_polygon(mark, theme::icon_secondary().gamma_multiply(opacity), Stroke::NONE);
    Shape::Vec(vec![panel, play])
}

fn check_box_shape(rect: Rect, is_checked: bool, edge: Color32, opacity: f32, scale: f32) -> Shape {
    let corner = CornerRadius::same((3.0 * scale).round().clamp(0.0, 255.0) as u8);
    let stroke_width = (1.5 * scale).max(1.0);
    if !is_checked {
        let stroke = Stroke::new(stroke_width, edge.gamma_multiply(opacity));
        return Shape::rect_stroke(rect, corner, stroke, StrokeKind::Inside);
    }
    let fill = Shape::rect_filled(rect, corner, theme::accent().gamma_multiply(opacity));
    let (w, h) = (rect.width(), rect.height());
    let tick = vec![
        rect.min + vec2(w * 0.25, h * 0.52),
        rect.min + vec2(w * 0.43, h * 0.70),
        rect.min + vec2(w * 0.76, h * 0.32),
    ];
    let tick = Shape::line(tick, Stroke::new(stroke_width, theme::icon_on_accent().gamma_multiply(opacity)));
    Shape::Vec(vec![fill, tick])
}

fn fold_arrow_shape(center: Pos2, size: f32, is_open: bool, color: Color32, opacity: f32) -> Shape {
    let half = size * 0.5;
    let points = if is_open {
        vec![center + vec2(-half, -half * 0.5), center + vec2(half, -half * 0.5), center + vec2(0.0, half * 0.6)]
    } else {
        vec![center + vec2(-half * 0.5, -half), center + vec2(half * 0.6, 0.0), center + vec2(-half * 0.5, half)]
    };
    Shape::convex_polygon(points, color.gamma_multiply(opacity), Stroke::NONE)
}

/// Laid-out rich text, ready to paint at any position.
pub struct RichLayout {
    /// The whole source as one galley, in layout points.
    pub galley: Arc<Galley>,
    /// Screen points per world unit this layout was made at.
    pub scale: f32,
    /// Width of the text area in world units.
    #[expect(dead_code, reason = "kept with the layout for callers that place it; the canvas knows its widths")]
    pub width: f32,
    /// Width of the widest line's text in world units, indent and gutter included, before centring. A heading's box
    /// hugs it (DR5.2).
    pub natural_width: f32,
    decorations: Vec<Decoration>,
    hits: Vec<Hit>,
    /// Links under their text in [`Mode::Edit`], where `hits` is empty (the editor strikes broken ones).
    edit_links: Vec<Hit>,
    videos: Vec<VideoRegion>,
}

/// Where a video's poster goes: the box in layout points from the galley's origin, and which video it shows.
#[derive(Clone, Debug, PartialEq)]
pub struct VideoRegion {
    pub rect: Rect,
    pub source: VideoSource,
    /// The source line the video is on (counted from 0).
    pub line: usize,
}

impl RichLayout {
    /// The videos in the text, in order, with their poster boxes. Hidden or folded lines have none.
    pub fn videos(&self) -> &[VideoRegion] {
        &self.videos
    }

    /// Every link and the box of its text, in either mode (the click targets are empty while editing).
    pub fn link_regions(&self) -> impl Iterator<Item = (Rect, &LinkTarget)> {
        let links = self.hits.iter().chain(&self.edit_links);
        links.filter_map(|hit| match &hit.target {
            HitTarget::Link(link) => Some((hit.rect, link)),
            HitTarget::Check { .. } | HitTarget::Fold { .. } => None,
        })
    }

    /// Height in world units (DR5.1.2: a note's height follows its text).
    pub fn height(&self) -> f32 {
        self.galley.rect.max.y / self.scale
    }

    /// Where this layout wrapped and placed its rows, for laying the same text out at another scale with the same
    /// rows ([`layout_pinned`]). `None` for a truncated text.
    pub fn row_plan(&self) -> Option<RowPlan> {
        RowPlan::of(&self.galley, self.scale)
    }

    /// The clickable parts (checkboxes, toggle arrows, links) in layout points from the galley's origin. Empty in
    /// [`Mode::Edit`]. Tests read them; the canvas asks [`RichLayout::hit`] for the one under the pointer.
    #[cfg(test)]
    pub fn hit_regions(&self) -> impl Iterator<Item = (Rect, &HitTarget)> {
        self.hits.iter().map(|hit| (hit.rect, &hit.target))
    }

    /// The decorations that go under the text: one shape, so the editor can put it in a slot reserved earlier.
    pub fn behind_shape(&self, origin: Pos2, opacity: f32) -> Shape {
        let shapes = self.decorations.iter().filter(|decoration| decoration.is_behind_text());
        Shape::Vec(shapes.map(|decoration| decoration.shape(origin.to_vec2(), opacity, self.scale)).collect())
    }

    pub fn paint_in_front(&self, painter: &Painter, origin: Pos2, opacity: f32) {
        painter.add(self.front_shape(origin, opacity));
    }

    /// The decorations that go over the text (list marks, checkboxes, arrows, rules), as one shape.
    pub fn front_shape(&self, origin: Pos2, opacity: f32) -> Shape {
        let shapes = self.decorations.iter().filter(|decoration| !decoration.is_behind_text());
        Shape::Vec(shapes.map(|decoration| decoration.shape(origin.to_vec2(), opacity, self.scale)).collect())
    }

    /// What is under `pointer` when the text is painted at `origin`: a checkbox, a toggle arrow or a link.
    pub fn hit(&self, origin: Pos2, pointer: Pos2) -> Option<&HitTarget> {
        let local = (pointer - origin).to_pos2();
        self.hits.iter().find(|hit| hit.rect.contains(local)).map(|hit| &hit.target)
    }
}

/// Where the caret is, for deciding which markup to show.
struct Caret {
    line: usize,
    /// The source lines of the code block the caret is in, fences included.
    code_block: Option<Range<usize>>,
}

/// How one source line is placed.
struct Plan {
    is_collapsed: bool,
    /// Left of the line's text, in layout points.
    x: f32,
    /// Left of the line's box or bar (indentation only).
    indent_x: f32,
    wrap: f32,
    space_above: f32,
    /// Height of the video poster in the space above the line (layout points); 0 for a line that is not a shown video.
    poster_height: f32,
    table_columns: Vec<ColumnAlign>,
    /// Where the rows sit across the wrap width: the label's alignment, or the line's own centring.
    align: TextAlign,
}

/// Lays out `source`, wrapping it at `params.width`. Called on a cache miss (see `cache.rs`) for the reference
/// layout a card is measured by, and by the editor.
pub fn layout(ctx: &egui::Context, source: &str, params: &LayoutParams, mode: Mode) -> RichLayout {
    lay_out(ctx, source, params, mode, None)
}

/// Lays out `source` with the rows of `plan` (another layout of the same text, `RichLayout::row_plan`): its line
/// breaks, and its row positions times `params.scale`. When the rows can't be matched (the text changed), the
/// layout keeps the breaks it could force and its own row positions.
pub fn layout_pinned(
    ctx: &egui::Context,
    source: &str,
    params: &LayoutParams,
    mode: Mode,
    pin: Pin<'_>,
) -> RichLayout {
    lay_out(ctx, source, params, mode, Some(pin))
}

/// The rows a pinned layout keeps, and whether they go on whole pixels.
#[derive(Clone, Copy)]
pub struct Pin<'a> {
    pub plan: &'a RowPlan,
    pub snap: RowSnap,
}

/// How the rows of one layout are made: from a plan or by wrapping, at the screen's pixel size.
#[derive(Clone, Copy)]
struct RowRules<'a> {
    plan: Option<&'a RowPlan>,
    pixels_per_point: f32,
}

fn lay_out(ctx: &egui::Context, source: &str, params: &LayoutParams, mode: Mode, pin: Option<Pin<'_>>) -> RichLayout {
    // A label's letter case changes what is drawn, never the source; `apply_case` keeps every offset valid.
    let case = params.look.typesetting.as_ref().map_or(TextCase::Original, |typesetting| typesetting.case);
    let cased;
    let source = if mode == Mode::Display && case != TextCase::Original {
        cased = apply_case(source, case);
        cased.as_str()
    } else {
        source
    };
    let infos = if params.look.is_document { lines(source) } else { lines_of_short_text(source) };
    let caret = match mode {
        Mode::Display => None,
        Mode::Edit { caret } => {
            let line = line_at(&infos, caret);
            Some(Caret { line, code_block: code_block_around(&infos, line) })
        }
    };
    let mut plans = plan_lines(source, &infos, params, caret.as_ref());
    let pixels_per_point = ctx.pixels_per_point();
    let rules = RowRules { plan: pin.map(|pin| pin.plan), pixels_per_point };
    let (line_galleys, full_job, link_runs) =
        ctx.fonts_mut(|fonts| lay_out_lines(fonts, source, &infos, &mut plans, params, caret.as_ref(), rules));
    let row_counts: Vec<usize> = line_galleys.iter().map(|galley| galley.rows.len()).collect();
    let natural_width = natural_width(&line_galleys, &plans) / params.scale;
    let mut galley = Galley::concat(Arc::new(full_job), &line_galleys, pixels_per_point);
    galley.rect.max.y += trailing_space(&infos, &plans) * points_per_reference(params);
    if let Some(pin) = pin {
        rows::pin(&mut galley, pin.plan, params.scale, pixels_per_point, pin.snap);
    }
    let boxes = line_boxes(&galley, &row_counts);
    let numbers = list_numbers(&infos);
    let mut decorations = ctx.fonts_mut(|fonts| {
        decorate(fonts, &infos, &plans, &boxes, &numbers, params, caret.as_ref())
    });
    let (hits, edit_links) = match mode {
        Mode::Display => (hit_regions(&galley, &infos, &plans, &boxes, &link_runs, params), Vec::new()),
        Mode::Edit { .. } => (Vec::new(), link_hits(&galley, &link_runs)),
    };
    let videos = video_regions(source, &infos, &plans, &boxes, params);
    let posters = videos.iter().map(|region| Decoration::Poster {
        rect: region.rect,
        has_play_mark: !region.source.is_picture_file(),
    });
    decorations.extend(posters);
    RichLayout {
        galley: Arc::new(galley),
        scale: params.scale,
        width: params.width,
        natural_width,
        decorations,
        hits,
        edit_links,
        videos,
    }
}

/// The widest visible row's right edge without centring, in layout points.
fn natural_width(line_galleys: &[Arc<Galley>], plans: &[Plan]) -> f32 {
    let visible = line_galleys.iter().zip(plans).filter(|(_, plan)| !plan.is_collapsed);
    let widths = visible.flat_map(|(galley, plan)| galley.rows.iter().map(move |row| plan.x + row.size.x));
    widths.fold(0.0, f32::max)
}

/// Layout points per reference unit (see `look.rs`).
fn points_per_reference(params: &LayoutParams) -> f32 {
    params.look.world(1.0) * params.scale
}

fn code_block_around(infos: &[LineInfo], line: usize) -> Option<Range<usize>> {
    let is_code = |kind: LineKind| matches!(kind, LineKind::CodeLine | LineKind::CodeFence { .. });
    if !is_code(infos[line].kind) {
        return None;
    }
    let start = if infos[line].kind == (LineKind::CodeFence { is_opening: true }) {
        line
    } else {
        (0..line).rev().find(|&index| infos[index].kind == LineKind::CodeFence { is_opening: true })?
    };
    let end = (start + 1..infos.len())
        .find(|&index| infos[index].kind == LineKind::CodeFence { is_opening: false })
        .map_or(infos.len(), |index| index + 1);
    Some(start..end)
}

fn is_collapsed(line: &LineInfo, index: usize, caret: Option<&Caret>) -> bool {
    let Some(caret) = caret else {
        let is_markup_line =
            matches!(line.kind, LineKind::CodeFence { .. } | LineKind::ToggleEnd | LineKind::TableDelimiter);
        return line.is_folded || is_markup_line;
    };
    match line.kind {
        LineKind::CodeFence { .. } => !caret.code_block.as_ref().is_some_and(|block| block.contains(&index)),
        LineKind::ToggleEnd | LineKind::TableDelimiter => caret.line != index,
        _ => false,
    }
}

/// Which box a line belongs to, for block spacing.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Group {
    Code,
    Callout(fc_core::richtext::CalloutTone, u8),
    Table,
    Heading,
    Text,
}

fn group_of(line: &LineInfo) -> Group {
    match line.kind {
        LineKind::CodeFence { .. } | LineKind::CodeLine => Group::Code,
        LineKind::Callout(tone) => Group::Callout(tone, line.indent),
        LineKind::TableHeader | LineKind::TableDelimiter | LineKind::TableRow => Group::Table,
        LineKind::Heading(_) => Group::Heading,
        _ => Group::Text,
    }
}

/// Space above a line, in reference units, from the line before it.
fn space_above(previous: Option<(&LineInfo, Group)>, line: &LineInfo) -> f32 {
    let group = group_of(line);
    let Some((previous_line, previous_group)) = previous else {
        let starts_box = matches!(group, Group::Code | Group::Callout(..));
        return if starts_box { BOX_PADDING } else { 0.0 };
    };
    if line.kind == (LineKind::CodeFence { is_opening: false }) {
        return BOX_PADDING;
    }
    let closed_code = previous_line.kind == (LineKind::CodeFence { is_opening: false });
    let mut space: f32 = 0.0;
    if group != previous_group {
        space = match (previous_group, group) {
            (Group::Code, _) if closed_code => BOX_GAP,
            (Group::Code | Group::Callout(..), _) => BOX_PADDING + BOX_GAP,
            (_, Group::Code | Group::Callout(..)) => BOX_GAP + BOX_PADDING,
            (Group::Table, _) | (_, Group::Table) => BOX_GAP,
            _ => 0.0,
        };
    }
    if line.kind == (LineKind::CodeFence { is_opening: true }) && previous_group == Group::Code {
        space = BOX_GAP + BOX_PADDING;
    }
    if group == Group::Heading {
        space = space.max(HEADING_GAP);
    }
    space
}

fn plan_lines(source: &str, infos: &[LineInfo], params: &LayoutParams, caret: Option<&Caret>) -> Vec<Plan> {
    let unit = points_per_reference(params);
    let width = params.width * params.scale;
    let mut toggle_depth = 0usize;
    let mut previous: Option<(&LineInfo, Group)> = None;
    let mut table_columns = Vec::new();
    let mut plans = Vec::with_capacity(infos.len());
    let typesetting = params.look.typesetting.as_ref();
    let paragraph_spacing = typesetting.map_or(0.0, |typesetting| typesetting.paragraph_spacing * params.scale);
    let label_align = typesetting.map_or(TextAlign::Left, |typesetting| typesetting.align);
    for (index, line) in infos.iter().enumerate() {
        if line.kind == LineKind::ToggleEnd {
            toggle_depth = toggle_depth.saturating_sub(1);
        }
        if line.kind == LineKind::TableHeader
            && let Some(delimiter) = infos.get(index + 1)
        {
            table_columns = table_cells(source, delimiter.content.clone())
                .into_iter()
                .map(|cell| column_align(&source[cell]).unwrap_or_default())
                .collect();
        }
        let is_collapsed = is_collapsed(line, index, caret);
        let indent_x = (f32::from(line.indent) * INDENT_STEP + toggle_depth as f32 * TOGGLE_GUTTER) * unit;
        let (gutter, right_padding) = match line.kind {
            LineKind::Bullet(_) | LineKind::Numbered(_) | LineKind::Check { .. } => (LIST_GUTTER, 0.0),
            LineKind::Quote => (QUOTE_GUTTER, 0.0),
            LineKind::ToggleStart { .. } => (TOGGLE_GUTTER, 0.0),
            LineKind::Callout(_) => (BOX_PADDING + CALLOUT_BAR_WIDTH, BOX_PADDING),
            LineKind::CodeLine | LineKind::CodeFence { .. } => (BOX_PADDING, BOX_PADDING),
            _ => (0.0, 0.0),
        };
        let x = indent_x + gutter * unit;
        let wrap = (width - x - right_padding * unit).max(1.0);
        let is_spacing_neutral = line.is_folded || line.kind == LineKind::ToggleEnd;
        let mut space = if is_spacing_neutral { 0.0 } else { space_above(previous, line) * unit };
        if previous.is_some() && !is_spacing_neutral {
            space += paragraph_spacing;
        }
        let shows_poster = line.kind == LineKind::Video && !line.is_folded && !is_collapsed;
        let poster_height = if shows_poster { (wrap / VIDEO_ASPECT).min(VIDEO_MAX_HEIGHT * unit) } else { 0.0 };
        if shows_poster {
            space += poster_height + VIDEO_GAP * unit;
        }
        let columns = if group_of(line) == Group::Table { table_columns.clone() } else { Vec::new() };
        let align = match (label_align, line.align) {
            (TextAlign::Left, Align::Center) => TextAlign::Center,
            (label_align, _) => label_align,
        };
        plans.push(Plan {
            is_collapsed,
            x,
            indent_x,
            wrap,
            space_above: space,
            poster_height,
            table_columns: columns,
            align,
        });
        if !is_spacing_neutral {
            previous = Some((line, group_of(line)));
        }
        if matches!(line.kind, LineKind::ToggleStart { .. }) {
            toggle_depth += 1;
        }
    }
    plans
}

/// A link run, by char range in the whole source, for click targets.
struct LinkRun {
    chars: Range<usize>,
    target: LinkTarget,
}

fn lay_out_lines(
    fonts: &mut FontsView<'_>,
    source: &str,
    infos: &[LineInfo],
    plans: &mut [Plan],
    params: &LayoutParams,
    caret: Option<&Caret>,
    rules: RowRules<'_>,
) -> (Vec<Arc<Galley>>, LayoutJob, Vec<LinkRun>) {
    // Rows a truncated label still shows (display only: the editor shows every line).
    let mut rows_left = match caret {
        None => params.look.typesetting.as_ref().and_then(|typesetting| typesetting.max_lines),
        Some(_) => None,
    }
    .map(|count| count as usize);
    let mut galleys = Vec::with_capacity(infos.len());
    let mut links = Vec::new();
    // The joined galley's job: the whole source with every line's sections. egui treats a galley whose job has
    // no sections as empty and doesn't paint it.
    let mut full_job = LayoutJob::default();
    let mut line_first_char = 0;
    for (index, (line, plan)) in infos.iter().zip(plans.iter_mut()).enumerate() {
        let metrics = line_metrics(line.kind, &params.look);
        let context = FormatContext { look: &params.look, metrics, scale: params.scale };
        let mut job = LayoutJob {
            wrap: TextWrapping { max_width: plan.wrap, ..Default::default() },
            break_on_newline: false,
            // Justified rows are spread by `rows::justify`, which also spreads rows a plan wrapped.
            justify: false,
            ..Default::default()
        };
        if rows_left == Some(0) {
            plan.is_collapsed = true;
        }
        if let Some(rows) = rows_left.filter(|_| !plan.is_collapsed) {
            job.wrap.max_rows = rows;
            job.wrap.overflow_character = Some('…');
        }
        if plan.is_collapsed {
            job.append(&source[line.range.clone()], 0.0, look::hidden_format());
        } else {
            job.first_row_min_height = context.row_height();
            let is_caret_line = caret.is_some_and(|caret| caret.line == index);
            let pieces = LinePieces { source, line, context: &context, caret, is_caret_line };
            if matches!(line.kind, LineKind::TableHeader | LineKind::TableRow) {
                job.wrap.max_width = f32::INFINITY;
                pieces.append_table_row(fonts, &mut job, plan);
            } else {
                pieces.append(&mut job, &mut links);
            }
        }
        append_to_full_job(&mut full_job, &job, index + 1 < infos.len());
        let line_chars = job.text.chars().count();
        let chars = line_first_char..line_first_char + line_chars;
        // The `\n` that joins this line to the next is one char of the joined galley.
        line_first_char += line_chars + 1;
        let is_forced = rules.plan.is_some();
        let job = match rules.plan {
            Some(row_plan) => with_plan_breaks(job, row_plan.breaks_in(chars)),
            None => job,
        };
        let laid_out = fonts.layout_job(job);
        if let Some(rows) = rows_left.as_mut().filter(|_| !plan.is_collapsed) {
            *rows = rows.saturating_sub(laid_out.rows.len());
        }
        let mut placed = place_rows(&laid_out, plan);
        if is_forced {
            rows::join_rows(&mut placed);
        }
        if plan.align == TextAlign::Justify && !plan.is_collapsed {
            rows::justify(&mut placed, plan.wrap, rules.pixels_per_point);
        }
        galleys.push(Arc::new(placed));
    }
    (galleys, full_job, links)
}

/// A line's job with the reference's soft breaks (`breaks`, char offsets in the line) as paragraph breaks, and no
/// wrap width left, so it wraps where the reference did and nowhere else.
fn with_plan_breaks(job: LayoutJob, breaks: Vec<usize>) -> LayoutJob {
    let mut forced = if breaks.is_empty() { job } else { rows::with_breaks(&job, &breaks) };
    forced.wrap.max_width = f32::INFINITY;
    forced
}

/// Copies a line's text and sections into the whole-source job, with the `\n` that ends the line.
fn append_to_full_job(full_job: &mut LayoutJob, line_job: &LayoutJob, has_newline: bool) {
    for section in &line_job.sections {
        let text = &line_job.text[section.byte_range.start.0..section.byte_range.end.0];
        full_job.append(text, section.leading_space, section.format.clone());
    }
    if has_newline {
        full_job.append("\n", 0.0, look::hidden_format());
    }
}

impl FormatContext<'_> {
    fn points_for(&self, reference: f32) -> f32 {
        self.look.world(reference) * self.scale
    }
}

/// Moves a line's rows to their place: right by the indent and gutter (and to the middle when centred), down by
/// the space above.
fn place_rows(laid_out: &Galley, plan: &Plan) -> Galley {
    let mut galley = laid_out.clone();
    for row in &mut galley.rows {
        let room = (plan.wrap - row.size.x).max(0.0);
        let shift = match plan.align {
            _ if plan.is_collapsed => 0.0,
            TextAlign::Left | TextAlign::Justify => 0.0,
            TextAlign::Center => room * 0.5,
            TextAlign::Right => room,
        };
        row.pos.x += plan.x + shift;
        row.pos.y += plan.space_above;
    }
    galley
}

/// Builds the sections of one visible line.
struct LinePieces<'a> {
    source: &'a str,
    line: &'a LineInfo,
    context: &'a FormatContext<'a>,
    caret: Option<&'a Caret>,
    is_caret_line: bool,
}

impl LinePieces<'_> {
    fn push(&self, job: &mut LayoutJob, range: Range<usize>, format: TextFormat) {
        if !range.is_empty() {
            job.append(&self.source[range], 0.0, format);
        }
    }

    /// The marker format: shown muted when `is_shown`, hidden otherwise.
    fn marker(&self, is_shown: bool) -> TextFormat {
        if is_shown { self.context.revealed_marker() } else { look::hidden_format() }
    }

    fn append(&self, job: &mut LayoutJob, links: &mut Vec<LinkRun>) {
        let line = self.line;
        let always_hidden = hidden_prefix(line);
        self.push(job, always_hidden.clone(), look::hidden_format());
        let is_in_code_block = self.caret.is_some_and(|caret| caret.code_block.is_some());
        let is_fence = matches!(line.kind, LineKind::CodeFence { .. });
        let shows_line_markup = self.is_caret_line || (is_in_code_block && is_fence);
        self.push(job, always_hidden.end..line.content.start, self.marker(shows_line_markup));
        match line.kind {
            LineKind::CodeLine => self.push(job, line.content.clone(), self.context.base()),
            LineKind::CodeFence { .. } | LineKind::TableDelimiter => {
                self.push(job, line.content.clone(), self.marker(shows_line_markup));
            }
            LineKind::Divider | LineKind::ToggleEnd => {}
            _ => self.append_inline(job, line.content.clone(), links),
        }
        // The address after a video's caption shows with the rest of its markup while the caret is on the line.
        let is_video_markup_shown = line.kind == LineKind::Video && self.is_caret_line;
        self.push(job, line.content.end..line.range.end, self.marker(is_video_markup_shown));
    }

    fn append_inline(&self, job: &mut LayoutJob, content: Range<usize>, links: &mut Vec<LinkRun>) {
        for run in runs(self.source, content) {
            let format = match &run.role {
                // Inline markup (`**`, backticks, `](address)`) never shows, even around the caret: the owner wants
                // no Markdown in sight (2026-12-03). The caret steps over it (`edit::snap_caret`).
                RunRole::Marker { .. } => look::hidden_format(),
                _ => look::run_format(self.context, &run, self.source),
            };
            if let (Some(target), false) = (&run.style.link, matches!(run.role, RunRole::Marker { .. })) {
                let start = self.source[..run.range.start].chars().count();
                let end = start + self.source[run.range.clone()].chars().count();
                links.push(LinkRun { chars: start..end, target: target.clone() });
            }
            self.push(job, run.range, format);
        }
    }

    /// A table row: each cell starts at its column (by measuring the text before it), pipes are markup.
    fn append_table_row(&self, fonts: &mut FontsView<'_>, job: &mut LayoutJob, plan: &Plan) {
        let line = self.line;
        let unit = self.context.points_for(1.0);
        self.push(job, line.range.start..line.content.start, look::hidden_format());
        let cells = table_cells(self.source, line.content.clone());
        let column_count = plan.table_columns.len().max(cells.len()).max(1);
        let column_width = plan.wrap / column_count as f32;
        let mut x = 0.0;
        let mut at = line.content.start;
        for (column, cell) in cells.iter().enumerate() {
            x += self.measured_push(fonts, job, at..cell.start, self.marker(self.is_caret_line), 0.0);
            let cell_width = self.cell_width(fonts, cell.clone());
            let column_left = column as f32 * column_width + TABLE_CELL_PADDING * unit;
            let room = column_width - 2.0 * TABLE_CELL_PADDING * unit;
            let target = match plan.table_columns.get(column).copied().unwrap_or_default() {
                ColumnAlign::Default | ColumnAlign::Left => column_left,
                ColumnAlign::Center => column_left + ((room - cell_width) * 0.5).max(0.0),
                ColumnAlign::Right => column_left + (room - cell_width).max(0.0),
            };
            let leading_space = (target - x).max(0.0);
            let mut first = true;
            for run in runs(self.source, cell.clone()) {
                let format = match &run.role {
                    RunRole::Marker { .. } => self.marker(self.is_caret_line),
                    _ => look::run_format(self.context, &run, self.source),
                };
                let space = if first { leading_space } else { 0.0 };
                first = false;
                x += self.measured_push(fonts, job, run.range, format, space);
            }
            at = cell.end;
        }
        self.push(job, at..line.range.end, self.marker(self.is_caret_line));
    }

    fn cell_width(&self, fonts: &mut FontsView<'_>, cell: Range<usize>) -> f32 {
        let mut job = LayoutJob::default();
        for run in runs(self.source, cell) {
            let format = match &run.role {
                RunRole::Marker { .. } => self.marker(self.is_caret_line),
                _ => look::run_format(self.context, &run, self.source),
            };
            job.append(&self.source[run.range], 0.0, format);
        }
        fonts.layout_job(job).rect.width()
    }

    /// Appends a piece and returns how wide it is (leading space included).
    fn measured_push(
        &self,
        fonts: &mut FontsView<'_>,
        job: &mut LayoutJob,
        range: Range<usize>,
        format: TextFormat,
        leading_space: f32,
    ) -> f32 {
        if range.is_empty() {
            return 0.0;
        }
        let text = &self.source[range];
        let mut measure = LayoutJob::default();
        measure.append(text, 0.0, format.clone());
        let width = fonts.layout_job(measure).rect.width();
        job.append(text, leading_space, format);
        width + leading_space
    }
}

/// Room below the last line when it ends inside a box, so the box's bottom padding is part of the height.
fn trailing_space(infos: &[LineInfo], plans: &[Plan]) -> f32 {
    let last = infos.iter().zip(plans).rev().find(|(line, _)| !line.is_folded && line.kind != LineKind::ToggleEnd);
    match last.map(|(line, _)| line.kind) {
        Some(LineKind::Callout(_) | LineKind::CodeLine | LineKind::CodeFence { is_opening: true }) => BOX_PADDING,
        _ => 0.0,
    }
}

/// The top, bottom and first-row middle of every line in the joined galley.
#[derive(Clone, Copy)]
struct LineBox {
    top: f32,
    bottom: f32,
    first_row_middle: f32,
}

fn line_boxes(galley: &Galley, row_counts: &[usize]) -> Vec<LineBox> {
    let mut boxes = Vec::with_capacity(row_counts.len());
    let mut row = 0;
    for &count in row_counts {
        let rows = &galley.rows[row..row + count];
        let first = rows.first().map_or(Rect::ZERO, |placed| placed.rect());
        let last = rows.last().map_or(Rect::ZERO, |placed| placed.rect());
        boxes.push(LineBox { top: first.top(), bottom: last.bottom(), first_row_middle: first.center().y });
        row += count;
    }
    boxes
}

fn decorate(
    fonts: &mut FontsView<'_>,
    infos: &[LineInfo],
    plans: &[Plan],
    boxes: &[LineBox],
    numbers: &[Option<u32>],
    params: &LayoutParams,
    caret: Option<&Caret>,
) -> Vec<Decoration> {
    let unit = points_per_reference(params);
    let right = params.width * params.scale;
    let ink = params.look.text_color;
    let muted = look::muted(&params.look);
    let mut decorations = Vec::new();
    let mut panel: Option<OpenPanel> = None;
    for (index, ((line, plan), line_box)) in infos.iter().zip(plans).zip(boxes).enumerate() {
        if line.is_folded && caret.is_none() {
            continue;
        }
        let place = PanelPlace { plan, line_box, params, right };
        panel = extend_panel(&mut decorations, panel, line, &place);
        let gutter_middle = |gutter: f32| pos2(plan.x - gutter * unit * 0.5, line_box.first_row_middle);
        match line.kind {
            LineKind::Bullet(_) => decorations.push(Decoration::Bullet {
                center: gutter_middle(LIST_GUTTER),
                radius: BULLET_RADIUS * unit,
                is_hollow: line.indent % 2 == 1,
                color: ink,
            }),
            LineKind::Numbered(_) => {
                let shown = numbers[index].unwrap_or(1);
                let metrics = line_metrics(line.kind, &params.look);
                let context = FormatContext { look: &params.look, metrics, scale: params.scale };
                let format = TextFormat { color: muted, ..context.base() };
                let galley = fonts.layout_job(LayoutJob::single_section(format!("{shown}."), format));
                let pos = pos2(plan.x - 4.0 * unit - galley.rect.width(), line_box.top);
                decorations.push(Decoration::Number { galley, pos });
            }
            LineKind::Check { is_checked, .. } => {
                let size = CHECKBOX_SIZE * unit;
                let rect = Rect::from_center_size(gutter_middle(LIST_GUTTER), Vec2::splat(size));
                decorations.push(Decoration::CheckBox { rect, is_checked, edge: muted });
            }
            LineKind::Quote => {
                let left = plan.x - QUOTE_GUTTER * unit;
                let bar_right = left + QUOTE_BAR_WIDTH * unit;
                let rect = Rect::from_min_max(pos2(left, line_box.top), pos2(bar_right, line_box.bottom));
                decorations.push(Decoration::QuoteBar { rect, color: muted.gamma_multiply(QUOTE_BAR_STRENGTH) });
            }
            LineKind::ToggleStart { is_open } => decorations.push(Decoration::FoldArrow {
                center: gutter_middle(TOGGLE_GUTTER),
                size: 8.0 * unit,
                is_open: is_open || caret.is_some(),
                color: muted,
            }),
            LineKind::Divider if caret.is_none_or(|caret| caret.line != index) => {
                let y = line_box.first_row_middle;
                let rule = Decoration::Rule {
                    from: pos2(plan.indent_x, y),
                    to: pos2(right, y),
                    color: theme::border(),
                };
                decorations.push(rule);
            }
            LineKind::TableHeader | LineKind::TableRow => {
                let color = if line.kind == LineKind::TableHeader { theme::border_strong() } else { theme::border() };
                let y = line_box.bottom;
                decorations.push(Decoration::Rule { from: pos2(plan.indent_x, y), to: pos2(right, y), color });
            }
            _ => {}
        }
    }
    if let Some(open) = panel {
        decorations.push(open.close(unit));
    }
    decorations
}

/// A code or callout panel that is still growing line by line.
struct OpenPanel {
    group: Group,
    rect: Rect,
    fill: Color32,
    bar: Option<Bar>,
}

impl OpenPanel {
    /// The finished panel, with its bottom padding.
    fn close(self, unit: f32) -> Decoration {
        let rect = self.rect.with_max_y(self.rect.max.y + BOX_PADDING * unit);
        Decoration::Panel { rect, fill: self.fill, bar: self.bar }
    }
}

/// Where the current line is, for [`extend_panel`].
struct PanelPlace<'a> {
    plan: &'a Plan,
    line_box: &'a LineBox,
    params: &'a LayoutParams,
    /// Right edge of the text area.
    right: f32,
}

/// Grows the open code or callout panel over `line`, or closes it and opens the next one.
fn extend_panel(
    decorations: &mut Vec<Decoration>,
    panel: Option<OpenPanel>,
    line: &LineInfo,
    place: &PanelPlace,
) -> Option<OpenPanel> {
    let unit = points_per_reference(place.params);
    let group = group_of(line);
    let starts_new_block = line.kind == (LineKind::CodeFence { is_opening: true });
    match panel {
        Some(open) if open.group == group && !starts_new_block => {
            // A closing fence already sits one padding below the code: the panel ends there.
            let is_closing_fence = line.kind == (LineKind::CodeFence { is_opening: false });
            let bottom = if is_closing_fence {
                place.line_box.top - BOX_PADDING * unit
            } else {
                place.line_box.bottom
            };
            return Some(OpenPanel { rect: open.rect.with_max_y(bottom), ..open });
        }
        Some(open) => decorations.push(open.close(unit)),
        None => {}
    }
    let (fill, bar) = match line.kind {
        LineKind::Callout(tone) => {
            let (fill, bar_color) = look::callout_colors(tone, &place.params.look);
            (fill, Some(Bar { width: CALLOUT_BAR_WIDTH * unit, color: bar_color }))
        }
        LineKind::CodeFence { .. } | LineKind::CodeLine => (theme::bg_hover(), None),
        _ => return None,
    };
    let top = place.line_box.top - BOX_PADDING * unit;
    let rect = Rect::from_min_max(pos2(place.plan.indent_x, top), pos2(place.right, place.line_box.bottom));
    Some(OpenPanel { group, rect, fill, bar })
}

fn hit_regions(
    galley: &Galley,
    infos: &[LineInfo],
    plans: &[Plan],
    boxes: &[LineBox],
    links: &[LinkRun],
    params: &LayoutParams,
) -> Vec<Hit> {
    let unit = points_per_reference(params);
    let mut hits = Vec::new();
    for (index, ((line, plan), line_box)) in infos.iter().zip(plans).zip(boxes).enumerate() {
        if line.is_folded {
            continue;
        }
        let gutter_rect = |gutter: f32| {
            let height = (line_box.bottom - line_box.top).max(CHECKBOX_SIZE * unit);
            Rect::from_min_size(pos2(plan.x - gutter * unit, line_box.top), vec2(gutter * unit, height))
        };
        match line.kind {
            LineKind::Check { .. } => {
                hits.push(Hit { rect: gutter_rect(LIST_GUTTER), target: HitTarget::Check { line: index } });
            }
            LineKind::ToggleStart { .. } => {
                hits.push(Hit { rect: gutter_rect(TOGGLE_GUTTER), target: HitTarget::Fold { line: index } });
            }
            _ => {}
        }
    }
    hits.extend(link_hits(galley, links));
    hits
}

fn link_hits(galley: &Galley, links: &[LinkRun]) -> Vec<Hit> {
    let mut hits = Vec::new();
    for link in links {
        for rect in char_rects(galley, link.chars.clone()) {
            hits.push(Hit { rect, target: HitTarget::Link(link.target.clone()) });
        }
    }
    hits
}

/// The box of a shown video's poster: in the space above its caption line, as wide as 16:9 at that height.
fn poster_rect(plan: &Plan, line_box: &LineBox, params: &LayoutParams) -> Rect {
    let gap = VIDEO_GAP * points_per_reference(params);
    let bottom = line_box.top - gap;
    let size = vec2(plan.poster_height * VIDEO_ASPECT, plan.poster_height);
    Rect::from_min_size(pos2(plan.x, bottom - plan.poster_height), size)
}

/// Which video each shown video line is, and where its poster box is.
fn video_regions(
    source: &str,
    infos: &[LineInfo],
    plans: &[Plan],
    boxes: &[LineBox],
    params: &LayoutParams,
) -> Vec<VideoRegion> {
    let mut regions = Vec::new();
    for (index, ((line, plan), line_box)) in infos.iter().zip(plans).zip(boxes).enumerate() {
        if line.kind != LineKind::Video || plan.poster_height <= 0.0 {
            continue;
        }
        // The caption starts right after `![`; the line's text runs to its end.
        let rest = line.content.start.saturating_sub("![".len())..line.range.end;
        let Some(video) = video_line(source, rest) else { continue };
        regions.push(VideoRegion { rect: poster_rect(plan, line_box, params), source: video.source, line: index });
    }
    regions
}

/// One rectangle per row covering the characters `chars` (char offsets into the galley's text).
fn char_rects(galley: &Galley, chars: Range<usize>) -> Vec<Rect> {
    let mut rects = Vec::new();
    let mut first_char = 0;
    for row in &galley.rows {
        let row_chars = row.glyphs.len() + usize::from(row.ends_with_newline);
        let from = chars.start.max(first_char);
        let to = chars.end.min(first_char + row.glyphs.len());
        if from < to {
            let left = row.glyphs[from - first_char].pos.x;
            let last = &row.glyphs[to - 1 - first_char];
            let span = Rect::from_x_y_ranges(left..=last.pos.x + last.advance_width, 0.0..=row.size.y);
            rects.push(span.translate(row.pos.to_vec2()));
        }
        first_char += row_chars;
    }
    rects
}

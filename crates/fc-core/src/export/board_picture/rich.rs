//! Rich text in the board picture, laid out the way the app lays out it (`richtext/look.rs`: body 14/20, headings
//! 22/28, 18/24 and 16/24, small 12/16, 20 per indent level and per list marker), as rows of words with the mark
//! (bullet, number, box, bar, rule) that goes in the gutter of a block's first row.
//!
//! Only the structure of the text is drawn (headings, lists, boxes ticked or not, quotes, code), not the inline
//! formatting inside a line: bold, colours and links are read as plain words.

use super::look::{BODY, BODY_LINE, INK_MUTED, SMALL, SMALL_LINE, WHITE};
use super::svg::{Anchor, Area, Font, Look, Svg};
use super::text::{MEDIUM, MONO_FAMILY, REGULAR, SEMIBOLD, baseline, capped, ending_in_ellipsis, wrap};
use crate::color::palette::{PaletteColor, Theme};
use crate::math::{V2, v2};
use crate::model::Rgba;
use crate::richtext::{self, Block, BlockKind, CalloutTone, HeadingLevel, Span, TextSize};

/// Rows of one rich text the picture lays out.
const MAX_ROWS: usize = 300;

/// Space above a heading that follows other text (world units at body size 14).
const HEADING_GAP: f32 = 8.0;
/// Width of one indent level, and room left of a list item's text for its marker or of a quote's for its bar.
const INDENT_STEP: f32 = 20.0;
const LIST_GUTTER: f32 = 20.0;
const QUOTE_GUTTER: f32 = 16.0;
const BAR_WIDTH: f32 = 3.0;
const CHECKBOX_SIZE: f32 = 12.0;
const BULLET_RADIUS: f32 = 2.5;
/// Height of a divider's row.
const RULE_HEIGHT: f32 = 12.0;
/// Size and line height of code, in body-size units.
const CODE_SIZE: f32 = 13.0;

/// What a rich text is set in.
#[derive(Clone, Copy, Debug)]
pub(super) struct RichStyle {
    /// Body size; every other size scales with it.
    pub size: f32,
    pub weight: u16,
    pub color: Rgba,
    /// Colour of quotes, numbers and ticked tasks.
    pub muted: Rgba,
}

impl RichStyle {
    /// Body text at the app's note size.
    pub fn body(color: Rgba) -> RichStyle {
        RichStyle {
            size: BODY,
            weight: REGULAR,
            color,
            muted: INK_MUTED,
        }
    }

    fn factor(&self) -> f32 {
        self.size / BODY
    }
}

/// What is drawn in the gutter of a block's first row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Mark {
    None,
    Bullet,
    Number(u32),
    Check {
        is_checked: bool,
    },
    /// The bar of a quote or a callout, on every row of the block.
    Bar(Rgba),
    Rule,
    Toggle {
        is_open: bool,
    },
}

/// One line of a rich text, laid out.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Row {
    /// Top of the line box, from the top of the text.
    pub top: f32,
    pub height: f32,
    /// Left of the words, from the text's left edge: the indent and the gutter.
    pub left: f32,
    pub gutter: f32,
    pub text: String,
    pub size: f32,
    pub weight: u16,
    pub color: Rgba,
    pub is_mono: bool,
    pub mark: Mark,
}

impl Row {
    pub fn bottom(&self) -> f32 {
        self.top + self.height
    }
}

/// How tall the rows are together.
pub(super) fn height_of(rows: &[Row]) -> f32 {
    rows.last().map_or(0.0, Row::bottom)
}

/// The rows of the rich text `source`, set in `width`.
pub(super) fn layout(source: &str, width: f32, style: &RichStyle) -> Vec<Row> {
    let parsed = richtext::parse(capped(source));
    let mut layout = Layout {
        width,
        style: *style,
        rows: Vec::new(),
        cursor: 0.0,
        next_number: [None; 9],
    };
    layout.blocks(&parsed.blocks, 0.0);
    layout.rows
}

struct Layout {
    width: f32,
    style: RichStyle,
    rows: Vec<Row>,
    /// Top of the next row.
    cursor: f32,
    /// The number the next item of a numbered list shows, per indent level.
    next_number: [Option<u32>; 9],
}

/// A line's measure: the face and the line box.
#[derive(Clone, Copy)]
struct Metrics {
    size: f32,
    line_height: f32,
    weight: u16,
    color: Rgba,
    is_mono: bool,
}

impl Layout {
    fn blocks(&mut self, blocks: &[Block], extra_indent: f32) {
        for block in blocks {
            if self.rows.len() >= MAX_ROWS {
                return;
            }
            self.block(block, extra_indent);
        }
    }

    fn block(&mut self, block: &Block, extra_indent: f32) {
        let factor = self.style.factor();
        let indent = extra_indent + f32::from(block.indent) * INDENT_STEP * factor;
        let indent_level = usize::from(block.indent).min(self.next_number.len() - 1);
        if !matches!(block.kind, BlockKind::Numbered { .. }) {
            self.next_number[indent_level] = None;
        }
        for deeper in self.next_number.iter_mut().skip(indent_level + 1) {
            *deeper = None;
        }
        let style = self.style;
        let body = self.metrics(BODY, BODY_LINE, style.weight, style.color);
        match &block.kind {
            BlockKind::Paragraph {
                size: TextSize::Body,
                content,
            } => self.text(content, body, indent, 0.0, Mark::None),
            BlockKind::Paragraph {
                size: TextSize::Small,
                content,
            } => {
                let small = self.metrics(SMALL, SMALL_LINE, style.weight, style.color);
                self.text(content, small, indent, 0.0, Mark::None);
            }
            BlockKind::Heading { level, content } => {
                let (size, line_height) = match level {
                    HeadingLevel::One => (22.0, 28.0),
                    HeadingLevel::Two => (18.0, 24.0),
                    HeadingLevel::Three => (16.0, 24.0),
                };
                if self.cursor > 0.0 {
                    self.cursor += HEADING_GAP * factor;
                }
                let metrics = self.metrics(size, line_height, SEMIBOLD, style.color);
                self.text(content, metrics, indent, 0.0, Mark::None);
            }
            BlockKind::Quote { content } => {
                let muted = Metrics {
                    color: style.muted,
                    ..body
                };
                self.text(
                    content,
                    muted,
                    indent,
                    QUOTE_GUTTER * factor,
                    Mark::Bar(muted_bar(style.muted)),
                );
            }
            BlockKind::Callout { tone, content } => {
                let bar = tone_color(*tone);
                self.text(content, body, indent, QUOTE_GUTTER * factor, Mark::Bar(bar));
            }
            BlockKind::Bullet { content, .. } => self.text(content, body, indent, LIST_GUTTER * factor, Mark::Bullet),
            BlockKind::Numbered { number, content } => {
                let shown = self.next_number[indent_level].unwrap_or(*number);
                self.next_number[indent_level] = Some(shown.saturating_add(1));
                self.text(content, body, indent, LIST_GUTTER * factor, Mark::Number(shown));
            }
            BlockKind::Check {
                is_checked, content, ..
            } => {
                let metrics = if *is_checked {
                    Metrics {
                        color: style.muted,
                        ..body
                    }
                } else {
                    body
                };
                let mark = Mark::Check {
                    is_checked: *is_checked,
                };
                self.text(content, metrics, indent, LIST_GUTTER * factor, mark);
            }
            BlockKind::Code { code, .. } => {
                let code_style = self.metrics(CODE_SIZE, BODY_LINE, style.weight, style.color);
                let code_style = Metrics {
                    is_mono: true,
                    ..code_style
                };
                for line in code.lines().take(MAX_ROWS) {
                    self.plain(line, &code_style, indent, 0.0, Mark::None);
                }
            }
            BlockKind::Divider => {
                let height = RULE_HEIGHT * factor;
                self.push(String::new(), &body, height, indent, 0.0, Mark::Rule);
            }
            BlockKind::Toggle {
                is_open,
                summary,
                children,
            } => {
                let mark = Mark::Toggle { is_open: *is_open };
                self.text(
                    summary,
                    Metrics { weight: MEDIUM, ..body },
                    indent,
                    LIST_GUTTER * factor,
                    mark,
                );
                if *is_open {
                    self.blocks(children, indent + LIST_GUTTER * factor);
                }
            }
            BlockKind::Table(table) => {
                let header: Vec<String> = table.header.iter().map(|cell| plain(cell)).collect();
                self.plain(
                    &header.join("  |  "),
                    &Metrics {
                        weight: SEMIBOLD,
                        ..body
                    },
                    indent,
                    0.0,
                    Mark::None,
                );
                for row in table.rows.iter().take(MAX_ROWS) {
                    let cells: Vec<String> = row.iter().map(|cell| plain(cell)).collect();
                    self.plain(&cells.join("  |  "), &body, indent, 0.0, Mark::None);
                }
            }
            BlockKind::Video { caption, .. } => {
                let small = self.metrics(SMALL, SMALL_LINE, style.weight, style.muted);
                self.plain(&format!("▶ {caption}"), &small, indent, 0.0, Mark::None);
            }
        }
    }

    /// A line's metrics at this text's body size.
    fn metrics(&self, size: f32, line_height: f32, weight: u16, color: Rgba) -> Metrics {
        let factor = self.style.factor();
        Metrics {
            size: size * factor,
            line_height: line_height * factor,
            weight,
            color,
            is_mono: false,
        }
    }

    /// The spans of a block as wrapped rows. An empty block is one empty row, as a blank line is in a note.
    fn text(&mut self, content: &[Span], metrics: Metrics, indent: f32, gutter: f32, mark: Mark) {
        self.plain(&plain(content), &metrics, indent, gutter, mark);
    }

    fn plain(&mut self, text: &str, metrics: &Metrics, indent: f32, gutter: f32, mark: Mark) {
        let room = (self.width - indent - gutter).max(metrics.size);
        let family = metrics.is_mono.then_some(MONO_FAMILY);
        let lines = wrap(text, metrics.size, metrics.weight, family, room);
        for (index, line) in lines.into_iter().enumerate() {
            if self.rows.len() >= MAX_ROWS {
                return;
            }
            // A bar runs down every row of its block; the other marks sit on the first row only.
            let row_mark = match mark {
                Mark::Bar(_) => mark,
                _ if index == 0 => mark,
                _ => Mark::None,
            };
            self.push(line, metrics, metrics.line_height, indent + gutter, gutter, row_mark);
        }
    }

    fn push(&mut self, text: String, metrics: &Metrics, height: f32, left: f32, gutter: f32, mark: Mark) {
        self.rows.push(Row {
            top: self.cursor,
            height,
            left,
            gutter,
            text,
            size: metrics.size,
            weight: metrics.weight,
            color: metrics.color,
            is_mono: metrics.is_mono,
            mark,
        });
        self.cursor += height;
    }
}

fn plain(spans: &[Span]) -> String {
    spans.iter().map(Span::display_text).collect()
}

fn muted_bar(muted: Rgba) -> Rgba {
    Rgba([muted.0[0], muted.0[1], muted.0[2], 128])
}

fn tone_color(tone: CalloutTone) -> Rgba {
    let color = match tone {
        CalloutTone::Info => PaletteColor::Blue,
        CalloutTone::Warning => PaletteColor::Yellow,
        CalloutTone::Success => PaletteColor::Green,
        CalloutTone::Error => PaletteColor::Red,
    };
    color.fill(Theme::Light)
}

/// Draws `rows` with their text area's top-left corner at `origin`, leaving out rows below `bottom` (local y) and
/// rows whose text is smaller than `min_size`. When rows were cut off, the last one drawn ends with "…". `width` is
/// the text area's width.
pub(super) fn draw_rows(svg: &mut Svg, rows: &[Row], origin: V2, width: f32, bottom: f32, min_size: f32) {
    let fitting = rows
        .iter()
        .take_while(|row| origin.y + row.bottom() <= bottom + 0.5)
        .count();
    let is_cut = fitting < rows.len();
    for (index, row) in rows.iter().take(fitting).enumerate() {
        let top = origin.y + row.top;
        draw_mark(svg, row, v2(origin.x, top), width);
        if row.size < min_size || row.text.is_empty() {
            continue;
        }
        let family = row.is_mono.then_some(MONO_FAMILY);
        let is_last = index + 1 == fitting;
        let room = (width - row.left).max(row.size);
        let shown = if is_cut && is_last {
            ending_in_ellipsis(&row.text, row.size, row.weight, family, room)
        } else {
            row.text.clone()
        };
        let font = Font::new(row.size, row.weight, row.color).family(family);
        svg.text(origin.x + row.left, baseline(top, row.height, row.size), &shown, &font);
    }
}

fn draw_mark(svg: &mut Svg, row: &Row, at: V2, width: f32) {
    let middle = at.y + row.height * 0.5;
    let gutter_left = at.x + row.left - row.gutter;
    match row.mark {
        Mark::None => {}
        Mark::Bullet => {
            let center = v2(gutter_left + row.gutter * 0.3, middle);
            let area = Area::new(
                center.x - BULLET_RADIUS,
                center.y - BULLET_RADIUS,
                BULLET_RADIUS * 2.0,
                BULLET_RADIUS * 2.0,
            );
            svg.ellipse(area, Look::fill(row.color));
        }
        Mark::Number(shown) => {
            let font = Font::new(row.size, row.weight, INK_MUTED).anchored(Anchor::End);
            let baseline = baseline(at.y, row.height, row.size);
            svg.text(gutter_left + row.gutter - 6.0, baseline, &format!("{shown}."), &font);
        }
        Mark::Check { is_checked } => {
            let side = CHECKBOX_SIZE;
            let area = Area::new(gutter_left + 1.0, middle - side * 0.5, side, side);
            if is_checked {
                svg.rect(area, 3.0, Look::fill(row.color));
                let tick = [
                    v2(area.x + 2.5, middle),
                    v2(area.x + 5.0, middle + 3.0),
                    v2(area.x + 9.5, middle - 3.0),
                ];
                svg.polyline(&tick, false, Look::outline(WHITE, 1.5));
            } else {
                svg.rect(area, 3.0, Look::outline(row.color, 1.2));
            }
        }
        Mark::Bar(color) => {
            let area = Area::new(gutter_left, at.y, BAR_WIDTH, row.height);
            svg.rect(area, 0.0, Look::fill(color));
        }
        Mark::Rule => {
            let from = v2(at.x + row.left, middle);
            svg.line(from, v2(at.x + width, middle), INK_MUTED, 1.0, None);
        }
        Mark::Toggle { is_open } => {
            let x = gutter_left + 2.0;
            let triangle = if is_open {
                [
                    v2(x, middle - 2.5),
                    v2(x + 8.0, middle - 2.5),
                    v2(x + 4.0, middle + 3.5),
                ]
            } else {
                [
                    v2(x + 1.0, middle - 4.0),
                    v2(x + 1.0, middle + 4.0),
                    v2(x + 6.5, middle),
                ]
            };
            svg.polyline(&triangle, true, Look::fill(INK_MUTED));
        }
    }
}

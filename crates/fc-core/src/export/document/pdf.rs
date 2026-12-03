//! A document as PDF: A4 pages, text set in the app's bundled faces (Inter Regular and SemiBold, Geist Mono),
//! wrapped at spaces and broken across pages line by line.
//!
//! The faces are embedded whole (Type 0 fonts with `Identity-H` encoding, so any character the face has can be
//! written) with a `ToUnicode` map, so text can be selected, searched and copied out of the file. Web links become
//! link annotations. Italic is the regular face slanted, since the app bundles no italic face.
// ponytail: faces are embedded whole (about 0.5 MB per file, compressed), not subset; characters the faces lack
// (emoji, CJK, Arabic) print as the face's empty glyph, are left out of the `ToUnicode` map, and are reported in
// [`Written::missing_characters`]. Add subsetting and fallback faces when exports need them.

use super::{ExportDocument, list_numbers};
use crate::model::Rgba;
use crate::richtext::{Align, Block, BlockKind, CalloutTone, ColumnAlign, HeadingLevel, LinkTarget, Span, SpanContent};
use crate::richtext::{Table, TextSize};
use crate::text_metrics::BUNDLED_FACES;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io::Write as _;

/// A4 in points.
const PAGE_WIDTH: f32 = 595.28;
const PAGE_HEIGHT: f32 = 841.89;
/// Space around the text on every side (points).
const MARGIN: f32 = 64.0;
const TITLE_SIZE: f32 = 24.0;
const HEADING_SIZES: [f32; 3] = [20.0, 16.0, 13.0];
const BODY_SIZE: f32 = 11.0;
const SMALL_SIZE: f32 = 9.0;
const CODE_SIZE: f32 = 9.5;
/// Distance between baselines, as a multiple of the font size.
const LINE_HEIGHT: f32 = 1.45;
/// Space above a heading, and under the title (points).
const HEADING_GAP: f32 = 10.0;
const TITLE_GAP: f32 = 16.0;
/// One indent level, and the room a list mark takes before its text (points).
const INDENT_STEP: f32 = 18.0;
const LIST_GUTTER: f32 = 16.0;
const QUOTE_GUTTER: f32 = 14.0;
const QUOTE_BAR_WIDTH: f32 = 2.5;
/// Padding inside code, callout and table boxes (points).
const BOX_PADDING: f32 = 6.0;
const CHECKBOX_SIDE: f32 = 8.0;
/// How far italic text leans (the text matrix's shear).
const ITALIC_SHEAR: f32 = 0.2;
/// A video's box: 16:9 of the text width, at most this tall (points).
const VIDEO_MAX_HEIGHT: f32 = 180.0;
const SPACES_PER_TAB: usize = 4;
/// Objects each embedded face takes (see `write_face`).
const OBJECTS_PER_FACE: usize = 5;
/// Most entries in one `beginbfchar` section of a `ToUnicode` map (the PDF limit).
const BFCHAR_CHUNK: usize = 100;

// ponytail: print colours picked for paper here, the light theme's text and line greys; the kit has no print tokens.
const INK: Rgba = Rgba([0x18, 0x18, 0x1B, 255]);
const MUTED_INK: Rgba = Rgba([0x52, 0x52, 0x5B, 255]);
const RULE: Rgba = Rgba([0xD4, 0xD4, 0xD8, 255]);
const BOX_FILL: Rgba = Rgba([0xF4, 0xF4, 0xF5, 255]);
const LINK_INK: Rgba = Rgba([0x1D, 0x4E, 0xD8, 255]);
const CHECK_FILL: Rgba = Rgba([0xF2, 0x5B, 0x02, 255]);
const WHITE: Rgba = Rgba([255, 255, 255, 255]);

/// The three faces a document uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Face {
    Regular,
    Bold,
    Mono,
}

impl Face {
    const ALL: [Face; 3] = [Face::Regular, Face::Bold, Face::Mono];

    fn index(self) -> usize {
        match self {
            Face::Regular => 0,
            Face::Bold => 1,
            Face::Mono => 2,
        }
    }

    fn bytes(self) -> &'static [u8] {
        let (family, weight) = match self {
            Face::Regular => ("Inter", 400),
            Face::Bold => ("Inter", 600),
            Face::Mono => ("Geist Mono", 400),
        };
        let found = BUNDLED_FACES.iter().find(|(name, face_weight, _)| *name == family && *face_weight == weight);
        found.expect("the face is bundled").2
    }

    /// The PostScript name the file uses for it.
    fn base_name(self) -> &'static str {
        match self {
            Face::Regular => "Inter-Regular",
            Face::Bold => "Inter-SemiBold",
            Face::Mono => "GeistMono-Regular",
        }
    }
}

/// The parsed faces, and which glyphs the document used (with a character for each, for copy and search).
struct Fonts {
    faces: [ttf_parser::Face<'static>; 3],
    /// The character a glyph stands for, or `None` for the empty glyph 0, which stands for no character.
    used: [BTreeMap<u16, Option<char>>; 3],
    /// Characters drawn that the faces don't have.
    missing: BTreeSet<char>,
}

impl Fonts {
    fn new() -> Self {
        let parse = |face: Face| ttf_parser::Face::parse(face.bytes(), 0).expect("bundled faces parse");
        Fonts { faces: Face::ALL.map(parse), used: Default::default(), missing: BTreeSet::new() }
    }

    fn glyph(&self, face: Face, character: char) -> ttf_parser::GlyphId {
        self.faces[face.index()].glyph_index(character).unwrap_or(ttf_parser::GlyphId(0))
    }

    /// Advance of a glyph in thousandths of the font size.
    fn glyph_width(&self, face: Face, glyph: ttf_parser::GlyphId) -> f32 {
        let parsed = &self.faces[face.index()];
        let advance = f32::from(parsed.glyph_hor_advance(glyph).unwrap_or(0));
        advance * 1000.0 / f32::from(parsed.units_per_em())
    }

    /// Width of `text` at `size` (points).
    fn width(&self, face: Face, size: f32, text: &str) -> f32 {
        let thousandths: f32 = text.chars().map(|character| self.glyph_width(face, self.glyph(face, character))).sum();
        thousandths * size / 1000.0
    }

    /// The glyph ids of `text` as a PDF hex string, and the glyphs marked as used.
    fn encode(&mut self, face: Face, text: &str) -> String {
        let mut hex = String::with_capacity(text.len() * 4 + 2);
        hex.push('<');
        for character in text.chars() {
            let found = self.faces[face.index()].glyph_index(character);
            let glyph = found.unwrap_or(ttf_parser::GlyphId(0));
            self.used[face.index()].entry(glyph.0).or_insert(found.map(|_| character));
            if found.is_none() && !character.is_control() {
                self.missing.insert(character);
            }
            let _ = write!(hex, "{:04X}", glyph.0);
        }
        hex.push('>');
        hex
    }
}

/// How a piece of text is drawn.
#[derive(Clone, Debug, PartialEq)]
struct Style {
    face: Face,
    size: f32,
    color: Rgba,
    is_italic: bool,
    is_underlined: bool,
    is_struck: bool,
    highlight: Option<Rgba>,
    /// A web address the text links to.
    link: Option<String>,
}

impl Style {
    fn plain(face: Face, size: f32, color: Rgba) -> Self {
        Style { face, size, color, is_italic: false, is_underlined: false, is_struck: false, highlight: None, link: None }
    }
}

#[derive(Clone, Debug)]
struct Fragment {
    text: String,
    style: Style,
}

/// One wrapped line: its fragments and its width.
#[derive(Debug, Default)]
struct Line {
    fragments: Vec<Fragment>,
    width: f32,
}

/// A mark drawn before a block's first line.
enum Mark {
    Bullet,
    Number(u32),
    Check { is_checked: bool },
    Fold,
}

/// The lines `first_line..end` of a table row, drawn in one box.
struct RowPiece {
    face: Face,
    first_line: usize,
    end: usize,
    line_height: f32,
}

/// One page being written: its drawing operators and its link areas.
#[derive(Default)]
struct Page {
    ops: String,
    links: Vec<([f32; 4], String)>,
}

/// Places the document's blocks on pages, top to bottom.
struct Typesetter<'a> {
    document: &'a ExportDocument<'a>,
    fonts: Fonts,
    pages: Vec<Page>,
    /// Distance from the top of the current page to where the next line goes (points).
    y: f32,
}

/// A PDF file, and what it could not show.
pub struct Written {
    pub bytes: Vec<u8>,
    /// Characters the document uses that the bundled faces don't have, each once, in order. They print as empty
    /// boxes.
    pub missing_characters: Vec<char>,
}

/// Writes `document` as a PDF file.
pub fn write(document: &ExportDocument<'_>) -> Written {
    let mut typesetter = Typesetter { document, fonts: Fonts::new(), pages: vec![Page::default()], y: MARGIN };
    let title = document.title.trim();
    if !title.is_empty() {
        let fragments = vec![Fragment { text: title.to_owned(), style: Style::plain(Face::Bold, TITLE_SIZE, INK) }];
        typesetter.paragraph(&fragments, MARGIN, text_width(), Align::Left, None);
        typesetter.y += TITLE_GAP;
    }
    typesetter.blocks(&document.text.blocks, 0.0);
    let missing_characters = typesetter.fonts.missing.iter().copied().collect();
    Written { bytes: typesetter.finish(title), missing_characters }
}

/// Whether a line may break at `character`: white space except the no-break spaces, which belong to their word.
fn is_breaking_space(character: char) -> bool {
    character.is_whitespace() && !matches!(character, '\u{00A0}' | '\u{2007}' | '\u{202F}')
}

fn text_width() -> f32 {
    PAGE_WIDTH - 2.0 * MARGIN
}

fn color_ops(color: Rgba, operator: &str) -> String {
    let [red, green, blue, _] = color.0.map(|channel| f32::from(channel) / 255.0);
    format!("{red:.3} {green:.3} {blue:.3} {operator}\n")
}

impl Typesetter<'_> {
    fn page(&mut self) -> &mut Page {
        self.pages.last_mut().expect("there is always a page")
    }

    /// Starts a new page when `height` doesn't fit under the current line (unless the page is still empty).
    fn ensure_room(&mut self, height: f32) {
        if self.y + height > PAGE_HEIGHT - MARGIN && self.y > MARGIN {
            self.pages.push(Page::default());
            self.y = MARGIN;
        }
    }

    /// PDF's y (from the bottom) of a distance from the top.
    fn pdf_y(top: f32) -> f32 {
        PAGE_HEIGHT - top
    }

    fn fill_rect(&mut self, x: f32, top: f32, width: f32, height: f32, color: Rgba) {
        let bottom = Self::pdf_y(top + height);
        let ops = format!("{}{x:.2} {bottom:.2} {width:.2} {height:.2} re f\n", color_ops(color, "rg"));
        self.page().ops.push_str(&ops);
    }

    fn stroke_line(&mut self, from: (f32, f32), to: (f32, f32), thickness: f32, color: Rgba) {
        let (from_y, to_y) = (Self::pdf_y(from.1), Self::pdf_y(to.1));
        let ops = format!(
            "{}{thickness:.2} w {:.2} {from_y:.2} m {:.2} {to_y:.2} l S\n",
            color_ops(color, "RG"),
            from.0,
            to.0
        );
        self.page().ops.push_str(&ops);
    }

    fn blocks(&mut self, blocks: &[Block], toggle_x: f32) {
        let numbers = list_numbers(blocks);
        let mut previous: Option<&BlockKind> = None;
        for (block, number) in blocks.iter().zip(numbers) {
            let x = MARGIN + toggle_x + f32::from(block.indent) * INDENT_STEP;
            let width = (PAGE_WIDTH - MARGIN - x).max(INDENT_STEP);
            self.block(block, number, (x, width, toggle_x), previous);
            previous = Some(&block.kind);
        }
    }

    /// One block; `place` is its left edge, its width and how far enclosing toggles moved it right.
    fn block(&mut self, block: &Block, number: Option<u32>, place: (f32, f32, f32), previous: Option<&BlockKind>) {
        let (x, width, toggle_x) = place;
        let body = |color| Style::plain(Face::Regular, BODY_SIZE, color);
        let align = block.align;
        match &block.kind {
            BlockKind::Paragraph { size: TextSize::Body, content } => {
                let fragments = self.fragments(content, &body(INK));
                self.paragraph(&fragments, x, width, align, None);
            }
            BlockKind::Paragraph { size: TextSize::Small, content } => {
                let fragments = self.fragments(content, &Style::plain(Face::Regular, SMALL_SIZE, MUTED_INK));
                self.paragraph(&fragments, x, width, align, None);
            }
            BlockKind::Heading { level, content } => {
                let size = match level {
                    HeadingLevel::One => HEADING_SIZES[0],
                    HeadingLevel::Two => HEADING_SIZES[1],
                    HeadingLevel::Three => HEADING_SIZES[2],
                };
                if previous.is_some() {
                    self.y += HEADING_GAP;
                }
                let fragments = self.fragments(content, &Style::plain(Face::Bold, size, INK));
                // A heading stays with the line under it.
                self.ensure_room(size * LINE_HEIGHT * 2.0);
                self.paragraph(&fragments, x, width, align, None);
            }
            BlockKind::Quote { content } => {
                let fragments = self.fragments(content, &body(MUTED_INK));
                let lines = self.wrap(&fragments, width - QUOTE_GUTTER);
                for line in lines {
                    let height = BODY_SIZE * LINE_HEIGHT;
                    self.ensure_room(height);
                    self.fill_rect(x, self.y, QUOTE_BAR_WIDTH, height, RULE);
                    self.line(&line, x + QUOTE_GUTTER, width - QUOTE_GUTTER, align, height);
                }
            }
            BlockKind::Callout { tone, content } => {
                let fragments = self.fragments(content, &body(INK));
                let lines = self.wrap(&fragments, width - 2.0 * BOX_PADDING - QUOTE_BAR_WIDTH);
                self.boxed_lines(lines, (x, width), align, BODY_SIZE * LINE_HEIGHT, callout_color(*tone));
            }
            BlockKind::Bullet { content, .. } => {
                let fragments = self.fragments(content, &body(INK));
                self.paragraph(&fragments, x + LIST_GUTTER, width - LIST_GUTTER, align, Some(Mark::Bullet));
            }
            BlockKind::Numbered { number: written, content } => {
                let fragments = self.fragments(content, &body(INK));
                let mark = Mark::Number(number.unwrap_or(*written));
                self.paragraph(&fragments, x + LIST_GUTTER, width - LIST_GUTTER, align, Some(mark));
            }
            BlockKind::Check { is_checked, content, .. } => {
                let color = if *is_checked { MUTED_INK } else { INK };
                let fragments = self.fragments(content, &body(color));
                let mark = Mark::Check { is_checked: *is_checked };
                self.paragraph(&fragments, x + LIST_GUTTER, width - LIST_GUTTER, align, Some(mark));
            }
            BlockKind::Code { code, .. } => self.code(code, x, width),
            BlockKind::Divider => {
                let height = BODY_SIZE * LINE_HEIGHT;
                self.ensure_room(height);
                let middle = self.y + height * 0.5;
                self.stroke_line((x, middle), (x + width, middle), 0.75, RULE);
                self.y += height;
            }
            BlockKind::Toggle { summary, children, .. } => {
                let fragments = self.fragments(summary, &Style::plain(Face::Bold, BODY_SIZE, INK));
                self.paragraph(&fragments, x + LIST_GUTTER, width - LIST_GUTTER, Align::Left, Some(Mark::Fold));
                // Paper can't fold: the content is always shown, under the summary.
                self.blocks(children, toggle_x + LIST_GUTTER);
            }
            BlockKind::Table(table) => self.table(table, x, width),
            BlockKind::Video { caption, source } => self.video(caption, source.is_picture_file(), x, width),
        }
    }

    /// The spans as fragments drawn in `base`, with each span's own marks.
    fn fragments(&self, spans: &[Span], base: &Style) -> Vec<Fragment> {
        spans
            .iter()
            .map(|span| {
                let span_style = &span.style;
                let mut style = base.clone();
                if span_style.is_bold {
                    style.face = Face::Bold;
                }
                style.is_italic = span_style.is_italic;
                style.is_underlined = span_style.is_underlined;
                style.is_struck = span_style.is_struck;
                if let Some(color) = span_style.color {
                    style.color = self.document.text_color(color);
                }
                style.highlight = span_style.highlight.map(|color| self.document.highlight_color(color));
                if let Some(LinkTarget::Url { url }) = &span_style.link {
                    style.link = Some(url.clone());
                    style.color = LINK_INK;
                    style.is_underlined = true;
                }
                if let SpanContent::Code(_) = span.content {
                    style.face = Face::Mono;
                    style.highlight = style.highlight.or(Some(BOX_FILL));
                }
                Fragment { text: span.display_text().replace('\t', " "), style }
            })
            .collect()
    }

    /// Wraps fragments into lines no wider than `width`, breaking at spaces, or inside a word wider than a line.
    fn wrap(&self, fragments: &[Fragment], width: f32) -> Vec<Line> {
        let mut lines = Vec::new();
        let mut line = Line::default();
        // Pieces of the word being read (a word can change style midway: `**bold**er`), and the space before it.
        let mut word: Vec<Fragment> = Vec::new();
        let mut space: Option<Fragment> = None;
        let mut pieces = Vec::new();
        for fragment in fragments {
            let mut start = 0;
            let text = &fragment.text;
            let mut chars = text.char_indices().peekable();
            while let Some((_, character)) = chars.next() {
                let is_space = is_breaking_space(character);
                let next_is_space = chars.peek().map(|(_, next)| is_breaking_space(*next));
                if next_is_space != Some(is_space) {
                    let end = chars.peek().map_or(text.len(), |(next_index, _)| *next_index);
                    let piece = Fragment { text: text[start..end].to_owned(), style: fragment.style.clone() };
                    pieces.push((piece, is_space));
                    start = end;
                }
            }
        }
        for (piece, is_space) in pieces {
            if is_space {
                self.place_word(&mut lines, &mut line, std::mem::take(&mut word), space.take(), width);
                space = Some(piece);
            } else {
                word.push(piece);
            }
        }
        self.place_word(&mut lines, &mut line, word, space, width);
        if !line.fragments.is_empty() || lines.is_empty() {
            lines.push(line);
        }
        lines
    }

    fn fragments_width(&self, fragments: &[Fragment]) -> f32 {
        fragments.iter().map(|fragment| self.fonts.width(fragment.style.face, fragment.style.size, &fragment.text)).sum()
    }

    fn place_word(&self, lines: &mut Vec<Line>, line: &mut Line, word: Vec<Fragment>, space: Option<Fragment>, width: f32) {
        if word.is_empty() {
            return;
        }
        let word_width = self.fragments_width(&word);
        let space_width = space.as_ref().map_or(0.0, |space| self.fragments_width(std::slice::from_ref(space)));
        if !line.fragments.is_empty() && line.width + space_width + word_width > width {
            lines.push(std::mem::take(line));
        } else if let Some(space) = space.filter(|_| !line.fragments.is_empty()) {
            line.width += space_width;
            line.fragments.push(space);
        }
        if word_width <= width {
            line.width += word_width;
            line.fragments.extend(word);
            return;
        }
        // Longer than a line: break it between characters.
        for fragment in word {
            for character in fragment.text.chars() {
                let character_width = self.fonts.width(fragment.style.face, fragment.style.size, &character.to_string());
                if !line.fragments.is_empty() && line.width + character_width > width {
                    lines.push(std::mem::take(line));
                }
                line.width += character_width;
                match line.fragments.last_mut().filter(|last| last.style == fragment.style) {
                    Some(last) => last.text.push(character),
                    None => line.fragments.push(Fragment { text: character.to_string(), style: fragment.style.clone() }),
                }
            }
        }
    }

    /// A block of wrapped text with an optional mark before its first line.
    fn paragraph(&mut self, fragments: &[Fragment], x: f32, width: f32, align: Align, mark: Option<Mark>) {
        let size = fragments.first().map_or(BODY_SIZE, |fragment| fragment.style.size);
        let lines = self.wrap(fragments, width);
        let line_height = lines
            .first()
            .and_then(|line| line.fragments.iter().map(|fragment| fragment.style.size).reduce(f32::max))
            .unwrap_or(size)
            * LINE_HEIGHT;
        let mut mark = mark;
        for line in lines {
            self.ensure_room(line_height);
            if let Some(mark) = mark.take() {
                self.mark(&mark, x, line_height);
            }
            self.line(&line, x, width, align, line_height);
        }
    }

    /// Lines in a box tinted with `bar`, and a bar of that colour on the left (callouts). `place` is the box's
    /// left edge and width.
    fn boxed_lines(&mut self, lines: Vec<Line>, place: (f32, f32), align: Align, line_height: f32, bar: Rgba) {
        let (x, width) = place;
        let inner_x = x + BOX_PADDING + QUOTE_BAR_WIDTH;
        let inner_width = width - 2.0 * BOX_PADDING - QUOTE_BAR_WIDTH;
        let count = lines.len();
        for (index, line) in lines.into_iter().enumerate() {
            let top_pad = if index == 0 { BOX_PADDING } else { 0.0 };
            let bottom_pad = if index + 1 == count { BOX_PADDING } else { 0.0 };
            let height = top_pad + line_height + bottom_pad;
            self.ensure_room(height);
            self.fill_rect(x, self.y, width, height, tint(bar));
            self.fill_rect(x, self.y, QUOTE_BAR_WIDTH, height, bar);
            self.y += top_pad;
            self.line(&line, inner_x, inner_width, align, line_height);
            self.y += bottom_pad;
        }
    }

    fn code(&mut self, code: &str, x: f32, width: f32) {
        let style = Style::plain(Face::Mono, CODE_SIZE, INK);
        let inner_width = width - 2.0 * BOX_PADDING;
        let mut lines = Vec::new();
        for source_line in code.split('\n') {
            let text = source_line.replace('\t', &" ".repeat(SPACES_PER_TAB));
            // Code keeps its spaces: wrap it between characters only.
            let mut line = Line::default();
            for character in text.chars() {
                let character_width = self.fonts.width(Face::Mono, CODE_SIZE, &character.to_string());
                if !line.fragments.is_empty() && line.width + character_width > inner_width {
                    lines.push(std::mem::take(&mut line));
                }
                line.width += character_width;
                match line.fragments.last_mut() {
                    Some(last) => last.text.push(character),
                    None => line.fragments.push(Fragment { text: character.to_string(), style: style.clone() }),
                }
            }
            lines.push(line);
        }
        let line_height = CODE_SIZE * LINE_HEIGHT;
        let count = lines.len();
        for (index, line) in lines.into_iter().enumerate() {
            let top_pad = if index == 0 { BOX_PADDING } else { 0.0 };
            let bottom_pad = if index + 1 == count { BOX_PADDING } else { 0.0 };
            let height = top_pad + line_height + bottom_pad;
            self.ensure_room(height);
            self.fill_rect(x, self.y, width, height, BOX_FILL);
            self.y += top_pad;
            self.line(&line, x + BOX_PADDING, inner_width, Align::Left, line_height);
            self.y += bottom_pad;
        }
    }

    fn table(&mut self, table: &Table, x: f32, width: f32) {
        let columns = table.columns.len().max(1);
        let column_width = width / columns as f32;
        let cell_width = (column_width - 2.0 * BOX_PADDING).max(1.0);
        let line_height = BODY_SIZE * LINE_HEIGHT;
        // A row taller than a page is cut between lines, like a paragraph, and each piece is boxed on its own.
        let most_lines_per_piece = (((PAGE_HEIGHT - 2.0 * MARGIN - 2.0 * BOX_PADDING) / line_height) as usize).max(1);
        let rows = std::iter::once((&table.header, Face::Bold)).chain(table.rows.iter().map(|row| (row, Face::Regular)));
        for (cells, face) in rows {
            let laid_out: Vec<Vec<Line>> = cells
                .iter()
                .map(|cell| self.wrap(&self.fragments(cell, &Style::plain(face, BODY_SIZE, INK)), cell_width))
                .collect();
            let most_lines = laid_out.iter().map(Vec::len).max().unwrap_or(1);
            let mut first_line = 0;
            while first_line < most_lines {
                let end = (first_line + most_lines_per_piece).min(most_lines);
                let piece = RowPiece { face, first_line, end, line_height };
                self.table_row_piece(table, &laid_out, &piece, (x, column_width));
                first_line = end;
            }
        }
    }

    /// The lines `piece.first_line..piece.end` of every cell of one table row, in a box of their own.
    fn table_row_piece(&mut self, table: &Table, laid_out: &[Vec<Line>], piece: &RowPiece, columns: (f32, f32)) {
        let (x, column_width) = columns;
        let cell_width = (column_width - 2.0 * BOX_PADDING).max(1.0);
        let row_height = (piece.end - piece.first_line) as f32 * piece.line_height + 2.0 * BOX_PADDING;
        self.ensure_room(row_height);
        let top = self.y;
        for (column, lines) in laid_out.iter().enumerate() {
            let cell_x = x + column as f32 * column_width;
            if piece.face == Face::Bold {
                self.fill_rect(cell_x, top, column_width, row_height, BOX_FILL);
            }
            let align = table.columns.get(column).copied().unwrap_or_default();
            self.y = top + BOX_PADDING;
            let shown = lines.get(piece.first_line..piece.end.min(lines.len())).unwrap_or_default();
            for line in shown {
                let shift = match align {
                    ColumnAlign::Center => (cell_width - line.width).max(0.0) * 0.5,
                    ColumnAlign::Right => (cell_width - line.width).max(0.0),
                    ColumnAlign::Default | ColumnAlign::Left => 0.0,
                };
                self.line(line, cell_x + BOX_PADDING + shift, cell_width, Align::Left, piece.line_height);
            }
            self.cell_border(cell_x, top, column_width, row_height);
        }
        self.y = top + row_height;
    }

    fn cell_border(&mut self, x: f32, top: f32, width: f32, height: f32) {
        let bottom = Self::pdf_y(top + height);
        let ops = format!("{}0.75 w {x:.2} {bottom:.2} {width:.2} {height:.2} re S\n", color_ops(RULE, "RG"));
        self.page().ops.push_str(&ops);
    }

    /// A video can't play on paper: a box with a play mark, and the caption under it. A picture block gets the box
    /// without the mark (ponytail: the picture itself isn't embedded yet).
    fn video(&mut self, caption: &str, is_picture: bool, x: f32, width: f32) {
        let box_height = (width * 9.0 / 16.0).min(VIDEO_MAX_HEIGHT);
        let caption_height = SMALL_SIZE * LINE_HEIGHT;
        self.ensure_room(box_height + caption_height + BOX_PADDING);
        self.y += BOX_PADDING * 0.5;
        self.fill_rect(x, self.y, width, box_height, BOX_FILL);
        if !is_picture {
            let center = (x + width * 0.5, Self::pdf_y(self.y + box_height * 0.5));
            let half = box_height.min(width) * 0.12;
            let triangle = format!(
                "{}{:.2} {:.2} m {:.2} {:.2} l {:.2} {:.2} l f\n",
                color_ops(MUTED_INK, "rg"),
                center.0 - half * 0.6,
                center.1 + half,
                center.0 + half,
                center.1,
                center.0 - half * 0.6,
                center.1 - half
            );
            self.page().ops.push_str(&triangle);
        }
        self.y += box_height;
        let name = if is_picture { "Image" } else { "Video" };
        let label = if caption.trim().is_empty() { name.to_owned() } else { format!("{name} · {}", caption.trim()) };
        let fragments = vec![Fragment { text: label, style: Style::plain(Face::Regular, SMALL_SIZE, MUTED_INK) }];
        self.paragraph(&fragments, x, width, Align::Left, None);
        self.y += BOX_PADDING * 0.5;
    }

    fn mark(&mut self, mark: &Mark, text_x: f32, line_height: f32) {
        let middle = self.y + line_height * 0.5;
        let mark_x = text_x - LIST_GUTTER;
        match mark {
            Mark::Bullet => {
                let fragment = Fragment { text: "•".into(), style: Style::plain(Face::Regular, BODY_SIZE, INK) };
                let baseline = self.baseline(line_height, BODY_SIZE);
                self.draw_fragment(&fragment, mark_x + 4.0, baseline);
            }
            Mark::Number(number) => {
                let text = format!("{number}.");
                let style = Style::plain(Face::Regular, BODY_SIZE, MUTED_INK);
                let width = self.fonts.width(Face::Regular, BODY_SIZE, &text);
                let baseline = self.baseline(line_height, BODY_SIZE);
                self.draw_fragment(&Fragment { text, style }, text_x - 4.0 - width, baseline);
            }
            Mark::Check { is_checked } => {
                let top = middle - CHECKBOX_SIDE * 0.5;
                if *is_checked {
                    self.fill_rect(mark_x, top, CHECKBOX_SIDE, CHECKBOX_SIDE, CHECK_FILL);
                    let tick = [(0.22, 0.52), (0.42, 0.72), (0.78, 0.3)]
                        .map(|(across, down)| (mark_x + CHECKBOX_SIDE * across, top + CHECKBOX_SIDE * down));
                    self.stroke_line(tick[0], tick[1], 1.0, WHITE);
                    self.stroke_line(tick[1], tick[2], 1.0, WHITE);
                } else {
                    let bottom = Self::pdf_y(top + CHECKBOX_SIDE);
                    let ops = format!(
                        "{}0.9 w {mark_x:.2} {bottom:.2} {CHECKBOX_SIDE:.2} {CHECKBOX_SIDE:.2} re S\n",
                        color_ops(MUTED_INK, "RG")
                    );
                    self.page().ops.push_str(&ops);
                }
            }
            Mark::Fold => {
                let half = 3.0;
                let center_x = mark_x + half + 1.0;
                let center_y = Self::pdf_y(middle);
                let ops = format!(
                    "{}{:.2} {:.2} m {:.2} {:.2} l {:.2} {:.2} l f\n",
                    color_ops(MUTED_INK, "rg"),
                    center_x - half,
                    center_y + half * 0.5,
                    center_x + half,
                    center_y + half * 0.5,
                    center_x,
                    center_y - half * 0.6
                );
                self.page().ops.push_str(&ops);
            }
        }
    }

    /// Distance from the page top to the baseline of text of `size` on the line at `self.y`.
    fn baseline(&self, line_height: f32, size: f32) -> f32 {
        self.y + (line_height - size) * 0.5 + size * 0.8
    }

    /// Draws one wrapped line at `self.y` and moves down by `line_height`.
    fn line(&mut self, line: &Line, x: f32, width: f32, align: Align, line_height: f32) {
        let shift = match align {
            Align::Center => (width - line.width).max(0.0) * 0.5,
            Align::Left => 0.0,
        };
        let size = line.fragments.iter().map(|fragment| fragment.style.size).reduce(f32::max).unwrap_or(BODY_SIZE);
        let baseline = self.baseline(line_height, size);
        let mut pen_x = x + shift;
        for fragment in &line.fragments {
            pen_x += self.draw_fragment(fragment, pen_x, baseline);
        }
        self.y += line_height;
    }

    /// Draws a fragment with its baseline at `baseline` (from the page top); returns its width.
    fn draw_fragment(&mut self, fragment: &Fragment, x: f32, baseline: f32) -> f32 {
        let style = &fragment.style;
        let width = self.fonts.width(style.face, style.size, &fragment.text);
        if let Some(highlight) = style.highlight {
            self.fill_rect(x, baseline - style.size * 0.9, width, style.size * 1.15, highlight);
        }
        let glyphs = self.fonts.encode(style.face, &fragment.text);
        let shear = if style.is_italic { ITALIC_SHEAR } else { 0.0 };
        let pdf_baseline = Self::pdf_y(baseline);
        let ops = format!(
            "BT /F{} {:.2} Tf {}1 0 {shear:.2} 1 {x:.2} {pdf_baseline:.2} Tm {glyphs} Tj ET\n",
            style.face.index(),
            style.size,
            color_ops(style.color, "rg"),
        );
        self.page().ops.push_str(&ops);
        let thickness = (style.size * 0.06).max(0.5);
        if style.is_underlined {
            let under = baseline + style.size * 0.12;
            self.stroke_line((x, under), (x + width, under), thickness, style.color);
        }
        if style.is_struck {
            let through = baseline - style.size * 0.3;
            self.stroke_line((x, through), (x + width, through), thickness, style.color);
        }
        if let Some(url) = &style.link {
            let area = [x, Self::pdf_y(baseline + style.size * 0.25), x + width, Self::pdf_y(baseline - style.size * 0.9)];
            self.page().links.push((area, url.clone()));
        }
        width
    }

    /// The finished file: catalog, info, the faces used and the pages.
    fn finish(self, title: &str) -> Vec<u8> {
        let used_faces: Vec<Face> =
            Face::ALL.into_iter().filter(|face| !self.fonts.used[face.index()].is_empty()).collect();
        let first_font = 4;
        let first_page = first_font + OBJECTS_PER_FACE * used_faces.len();
        let mut file = PdfFile::new();
        let kids: Vec<String> =
            (0..self.pages.len()).map(|index| format!("{} 0 R", first_page + 2 * index)).collect();
        file.object(b"<< /Type /Catalog /Pages 2 0 R >>");
        file.object(format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), self.pages.len()).as_bytes());
        file.object(format!("<< /Title {} /Producer (Modde) >>", pdf_text_string(title)).as_bytes());
        let mut font_resources = String::new();
        for (position, face) in used_faces.iter().enumerate() {
            let base = first_font + OBJECTS_PER_FACE * position;
            let _ = write!(font_resources, "/F{} {base} 0 R ", face.index());
            write_face(&mut file, &self.fonts, *face, base);
        }
        for (index, page) in self.pages.iter().enumerate() {
            let content_id = first_page + 2 * index + 1;
            let annotations: Vec<String> = page
                .links
                .iter()
                .map(|(area, url)| {
                    format!(
                        "<< /Type /Annot /Subtype /Link /Rect [{:.2} {:.2} {:.2} {:.2}] /Border [0 0 0] \
                         /A << /S /URI /URI {} >> >>",
                        area[0],
                        area[1],
                        area[2],
                        area[3],
                        pdf_ascii_string(url)
                    )
                })
                .collect();
            let page_dict = format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {PAGE_WIDTH:.2} {PAGE_HEIGHT:.2}] \
                 /Resources << /Font << {font_resources}>> >> /Contents {content_id} 0 R /Annots [{}] >>",
                annotations.join(" ")
            );
            file.object(page_dict.as_bytes());
            file.stream("", page.ops.as_bytes());
        }
        file.finish()
    }
}

/// A callout's bar colour by tone.
// ponytail: tone colours picked for paper (blue, the warning lemon, green, the error red of the kit).
fn callout_color(tone: CalloutTone) -> Rgba {
    match tone {
        CalloutTone::Info => Rgba([0x25, 0x63, 0xEB, 255]),
        CalloutTone::Warning => Rgba([0xD4, 0xB1, 0x06, 255]),
        CalloutTone::Success => Rgba([0x16, 0xA3, 0x4A, 255]),
        CalloutTone::Error => Rgba([0xDC, 0x26, 0x26, 255]),
    }
}

/// A light tint of `color` for a box's background.
fn tint(color: Rgba) -> Rgba {
    crate::color::palette::mix(color, WHITE, 0.9)
}

/// The five objects of one embedded face, numbered from `base`: the Type 0 font, its CID font, descriptor, font
/// file and `ToUnicode` map.
fn write_face(file: &mut PdfFile, fonts: &Fonts, face: Face, base: usize) {
    let (cid_font, descriptor, font_file, to_unicode) = (base + 1, base + 2, base + 3, base + 4);
    let name = face.base_name();
    let used = &fonts.used[face.index()];
    file.object(
        format!(
            "<< /Type /Font /Subtype /Type0 /BaseFont /{name} /Encoding /Identity-H \
             /DescendantFonts [{cid_font} 0 R] /ToUnicode {to_unicode} 0 R >>"
        )
        .as_bytes(),
    );
    let mut widths = String::new();
    for glyph in used.keys() {
        let width = fonts.glyph_width(face, ttf_parser::GlyphId(*glyph));
        let _ = write!(widths, "{glyph} [{width:.0}] ");
    }
    file.object(
        format!(
            "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{name} \
             /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> \
             /FontDescriptor {descriptor} 0 R /CIDToGIDMap /Identity /W [{widths}] >>"
        )
        .as_bytes(),
    );
    let parsed = &fonts.faces[face.index()];
    let scale = 1000.0 / f32::from(parsed.units_per_em());
    let bounds = parsed.global_bounding_box();
    let to_thousandths = |value: i16| (f32::from(value) * scale).round();
    let flags = if face == Face::Mono { 33 } else { 32 };
    file.object(
        format!(
            "<< /Type /FontDescriptor /FontName /{name} /Flags {flags} /FontBBox [{} {} {} {}] /ItalicAngle 0 \
             /Ascent {} /Descent {} /CapHeight {} /StemV 80 /FontFile2 {font_file} 0 R >>",
            to_thousandths(bounds.x_min),
            to_thousandths(bounds.y_min),
            to_thousandths(bounds.x_max),
            to_thousandths(bounds.y_max),
            to_thousandths(parsed.ascender()),
            to_thousandths(parsed.descender()),
            to_thousandths(parsed.capital_height().unwrap_or(parsed.ascender())),
        )
        .as_bytes(),
    );
    let bytes = face.bytes();
    file.stream(&format!("/Length1 {}", bytes.len()), bytes);
    file.stream("", to_unicode_map(used).as_bytes());
}

/// The `ToUnicode` CMap: which character each glyph stands for.
fn to_unicode_map(used: &BTreeMap<u16, Option<char>>) -> String {
    let mut map = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n\
         /CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n\
         /CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
    );
    // The empty glyph 0 stands for no character: it is not in the map.
    let entries: Vec<(u16, char)> = used.iter().filter_map(|(glyph, character)| Some((*glyph, (*character)?))).collect();
    for chunk in entries.chunks(BFCHAR_CHUNK) {
        let _ = writeln!(map, "{} beginbfchar", chunk.len());
        for (glyph, character) in chunk {
            let mut units = [0u16; 2];
            let utf16: String = character.encode_utf16(&mut units).iter().map(|unit| format!("{unit:04X}")).collect();
            let _ = writeln!(map, "<{glyph:04X}> <{utf16}>");
        }
        map.push_str("endbfchar\n");
    }
    map.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    map
}

/// A text string in UTF-16 with its byte order mark, as PDF wants for titles.
fn pdf_text_string(text: &str) -> String {
    let units: String = text.encode_utf16().map(|unit| format!("{unit:04X}")).collect();
    format!("<FEFF{units}>")
}

/// A literal string of ASCII: `\`, `(` and `)` escaped, other bytes percent-encoded (a URI is ASCII).
fn pdf_ascii_string(text: &str) -> String {
    let mut out = String::from("(");
    for byte in text.bytes() {
        match byte {
            b'\\' | b'(' | b')' => {
                out.push('\\');
                out.push(char::from(byte));
            }
            0x21..=0x7E => out.push(char::from(byte)),
            _ => {
                let _ = write!(out, "%{byte:02X}");
            }
        }
    }
    out.push(')');
    out
}

/// The bytes of a PDF file being written, with the offset of every object for the cross-reference table.
struct PdfFile {
    out: Vec<u8>,
    offsets: Vec<usize>,
}

impl PdfFile {
    fn new() -> Self {
        let mut out = Vec::new();
        out.extend_from_slice(b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n");
        PdfFile { out, offsets: Vec::new() }
    }

    /// Writes the next object (numbered from 1 in the order written).
    fn object(&mut self, body: &[u8]) {
        self.offsets.push(self.out.len());
        self.out.extend_from_slice(format!("{} 0 obj\n", self.offsets.len()).as_bytes());
        self.out.extend_from_slice(body);
        self.out.extend_from_slice(b"\nendobj\n");
    }

    /// Writes the next object as a Flate-compressed stream; `extra` goes into its dictionary.
    fn stream(&mut self, extra: &str, data: &[u8]) {
        let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        let compressed = encoder.write_all(data).and_then(|()| encoder.finish()).expect("writing to memory");
        let mut body = format!("<< /Length {} /Filter /FlateDecode {extra}>>\nstream\n", compressed.len()).into_bytes();
        body.extend_from_slice(&compressed);
        body.extend_from_slice(b"\nendstream");
        self.object(&body);
    }

    fn finish(mut self) -> Vec<u8> {
        let xref_at = self.out.len();
        let count = self.offsets.len() + 1;
        self.out.extend_from_slice(format!("xref\n0 {count}\n0000000000 65535 f \n").as_bytes());
        for offset in &self.offsets {
            self.out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
        }
        let trailer = format!("trailer\n<< /Size {count} /Root 1 0 R /Info 3 0 R >>\nstartxref\n{xref_at}\n%%EOF\n");
        self.out.extend_from_slice(trailer.as_bytes());
        self.out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::richtext::RichText;

    fn pdf_of(title: &str, source: &str) -> Vec<u8> {
        written_of(title, source).bytes
    }

    fn written_of(title: &str, source: &str) -> Written {
        let text = RichText::parse(source);
        write(&ExportDocument { title, text: &text, project_colors: &[] })
    }

    /// The text of each line `text` wraps into at `width`.
    fn wrapped(text: &str, width: f32) -> Vec<String> {
        let rich = RichText::parse("");
        let document = ExportDocument { title: "", text: &rich, project_colors: &[] };
        let typesetter = Typesetter { document: &document, fonts: Fonts::new(), pages: vec![Page::default()], y: MARGIN };
        let fragments = vec![Fragment { text: text.to_owned(), style: Style::plain(Face::Regular, BODY_SIZE, INK) }];
        let lines = typesetter.wrap(&fragments, width);
        lines.iter().map(|line| line.fragments.iter().map(|fragment| fragment.text.as_str()).collect()).collect()
    }

    fn count(haystack: &[u8], needle: &str) -> usize {
        haystack.windows(needle.len()).filter(|window| *window == needle.as_bytes()).count()
    }

    #[test]
    fn a_page_is_a_pdf_with_its_faces_embedded_and_a_valid_cross_reference_table() {
        let pdf = pdf_of("Act I", "# Hall\n**dark** and `code`\n- [x] done\n[site](https://modde.design)");
        assert!(pdf.starts_with(b"%PDF-1.7"));
        assert!(pdf.ends_with(b"%%EOF\n"));
        assert_eq!(count(&pdf, "/Type /Page "), 1);
        assert_eq!(count(&pdf, "/Subtype /Type0"), 3, "regular, semibold and mono are used");
        assert_eq!(count(&pdf, "/URI (https://modde.design)"), 1);
        // Every cross-reference entry points at the object it names.
        let text = String::from_utf8_lossy(&pdf);
        let xref = text.rfind("xref\n").unwrap();
        let entries: Vec<usize> = text[xref..]
            .lines()
            .skip(3)
            .take_while(|line| line.ends_with(" n "))
            .map(|line| line[..10].parse().unwrap())
            .collect();
        for (index, offset) in entries.iter().enumerate() {
            let expected = format!("{} 0 obj", index + 1);
            assert_eq!(&pdf[*offset..*offset + expected.len()], expected.as_bytes());
        }
    }

    #[test]
    fn long_text_flows_onto_more_pages() {
        let long = "A line of words that fills a page when repeated.\n".repeat(200);
        let pdf = pdf_of("", &long);
        assert!(count(&pdf, "/Type /Page ") >= 3);
    }

    #[test]
    fn the_unicode_map_names_each_glyph_used() {
        let mut fonts = Fonts::new();
        fonts.encode(Face::Regular, "Añ");
        let map = to_unicode_map(&fonts.used[Face::Regular.index()]);
        assert!(map.contains("<0041>") && map.contains("<00F1>"), "{map}");
    }

    #[test]
    fn a_table_row_taller_than_a_page_is_cut_between_lines_onto_more_pages() {
        let tall_cell = "word ".repeat(4_000);
        let pdf = pdf_of("", &format!("| a | b |\n| --- | --- |\n| {tall_cell} | x |"));
        assert!(count(&pdf, "/Type /Page ") >= 3, "the row runs over several pages");
    }

    #[test]
    fn characters_the_faces_lack_are_reported_and_never_named_by_the_unicode_map() {
        let written = written_of("", "Hello \u{65E5}\u{672C} \u{65E5} world \u{1F600}");
        assert_eq!(written.missing_characters, ['\u{65E5}', '\u{672C}', '\u{1F600}']);
        assert!(written_of("", "plain text").missing_characters.is_empty());
        let mut fonts = Fonts::new();
        fonts.encode(Face::Regular, "A\u{65E5}");
        let map = to_unicode_map(&fonts.used[Face::Regular.index()]);
        assert!(map.contains("1 beginbfchar\n<0002> <0041>\n"), "only the letter is named: {map}");
    }

    #[test]
    fn a_no_break_space_keeps_its_two_words_on_one_line() {
        let fonts = Fonts::new();
        let width = fonts.width(Face::Regular, BODY_SIZE, "bbbb\u{A0}cccc") + 5.0;
        assert_eq!(wrapped("aaaa bbbb\u{A0}cccc", width), ["aaaa", "bbbb\u{A0}cccc"]);
        assert_eq!(wrapped("aaaa bbbb cccc", width), ["aaaa bbbb", "cccc"], "an ordinary space breaks there");
    }

    #[test]
    fn every_block_kind_lays_out_without_panicking() {
        let source = "# H\n## H2\n### H3\n-# small\n> quote\n! info\n!error bad\n- a\n1. one\n2. two\n- [ ] open\n\
                      ```\ncode\twith tab\n```\n---\n:::+ More\ninside\n:::\n| a | b |\n| :-: | --: |\n| 1 | 2 |\n\
                      ![Clip](asset:ab12.mp4)\n[x]{color=red highlight=yellow} ~~s~~ ++u++ *i*";
        let pdf = pdf_of("All", source);
        assert_eq!(count(&pdf, "/Type /Page "), 1);
        let long_word = "x".repeat(400);
        assert!(!pdf_of("", &long_word).is_empty());
    }
}

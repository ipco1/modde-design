//! The typed rich-text tree: what a Markdown source means, with no source positions.
//!
//! A [`RichText`] is a list of [`Block`]s. Block content is a flat list of [`Span`]s, each with its own
//! [`SpanStyle`], so the renderer can turn a block into one text layout without walking a nested tree.
//! Two trees are equal when they look the same; [`RichText::normalized`] gives the one canonical form.

use crate::color::ColorRef;
use crate::{BoardId, Id};
use serde::{Deserialize, Serialize};

/// Deepest indent level. Tab past it does nothing; deeper source indentation stays as leading spaces.
pub const MAX_INDENT: u8 = 8;

/// A whole rich-text document: a note's text, a document's body, a table cell.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct RichText {
    pub blocks: Vec<Block>,
}

/// One block: a line of text with its style, a code block, a divider, a toggle or a table.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Block {
    pub kind: BlockKind,
    /// Indent level, 0 to [`MAX_INDENT`] (Tab / Shift+Tab). Two spaces per level in the source.
    #[serde(default)]
    pub indent: u8,
    /// Horizontal alignment. Only text blocks can be centred.
    #[serde(default)]
    pub align: Align,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    #[default]
    Left,
    Center,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BlockKind {
    /// Body text (`Body`) or small text (`-# ` in the source).
    Paragraph { size: TextSize, content: Vec<Span> },
    /// `# `, `## ` or `### `.
    Heading { level: HeadingLevel, content: Vec<Span> },
    /// `> `.
    Quote { content: Vec<Span> },
    /// `! ` (info), `!warning `, `!success `, `!error `.
    Callout { tone: CalloutTone, content: Vec<Span> },
    /// `- ` or `* `.
    Bullet { marker: BulletMarker, content: Vec<Span> },
    /// `1. `. `number` is the number written in the source; the renderer counts on from the first item of a list.
    Numbered { number: u32, content: Vec<Span> },
    /// `- [ ] ` or `- [x] `.
    Check { marker: BulletMarker, is_checked: bool, content: Vec<Span> },
    /// A fenced code block. `code` is the text between the fences, lines joined with `\n`.
    Code { language: String, code: String },
    /// `---`.
    Divider,
    /// A foldable block (`::: summary` ... `:::`, `:::+` when open). Documents only (DR6.2).
    Toggle { is_open: bool, summary: Vec<Span>, children: Vec<Block> },
    /// A GitHub-style pipe table. Documents only (DR6.2).
    Table(Table),
    /// A video shown inside the text (DR5.3.3), alone on its line: `![caption](asset:<file>)` for an uploaded
    /// video, `![caption](fc://item/<board>/<item>)` for a video card of the project. Documents only.
    Video { caption: String, source: VideoSource },
}

/// Which video (or picture, see [`VideoSource::is_picture_file`]) a [`BlockKind::Video`] shows.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum VideoSource {
    /// A file in the project's `assets/` folder (`asset:<hash>.<ext>`).
    Asset { asset: crate::assets::AssetId },
    /// A video card of the project (`fc://item/<board>/<item>`): the page shows that card's video.
    Item { board: BoardId, item: Id },
}

impl VideoSource {
    const ASSET_PREFIX: &'static str = "asset:";

    /// Reads a video destination. Anything else (a web address, a board) is not a video.
    pub fn from_url(url: &str) -> Option<Self> {
        if let Some(asset) = url.strip_prefix(Self::ASSET_PREFIX) {
            return crate::assets::is_asset_id(asset).then(|| VideoSource::Asset { asset: asset.to_owned() });
        }
        match LinkTarget::from_url(url) {
            LinkTarget::Item { board, item } => Some(VideoSource::Item { board, item }),
            LinkTarget::Url { .. } | LinkTarget::Board { .. } => None,
        }
    }

    /// The destination as written in the source.
    pub fn to_url(&self) -> String {
        match self {
            VideoSource::Asset { asset } => format!("{}{asset}", Self::ASSET_PREFIX),
            VideoSource::Item { board, item } => LinkTarget::Item { board: *board, item: *item }.to_url(),
        }
    }

    /// Whether the block shows a still or animated picture rather than a video (DR6.6 `/image`). A file says so by
    /// its extension; a card's kind is on the card, which the text doesn't have, so a card is `false` here and the
    /// page editor, which does have the board, decides.
    pub fn is_picture_file(&self) -> bool {
        use crate::assets::{MediaKind, media_kind_of};
        match self {
            VideoSource::Asset { asset } => matches!(media_kind_of(asset), Some(MediaKind::Image | MediaKind::Gif)),
            VideoSource::Item { .. } => false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TextSize {
    #[default]
    Body,
    Small,
}

/// Large heading (`#`), heading (`##`) and heading 3 (`###`). Source levels 4 to 6 read as `Three`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HeadingLevel {
    One,
    Two,
    Three,
}

impl HeadingLevel {
    /// Number of `#` in the source.
    pub fn hashes(self) -> usize {
        match self {
            HeadingLevel::One => 1,
            HeadingLevel::Two => 2,
            HeadingLevel::Three => 3,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CalloutTone {
    Info,
    Warning,
    Success,
    Error,
}

impl CalloutTone {
    pub const ALL: [CalloutTone; 4] =
        [CalloutTone::Info, CalloutTone::Warning, CalloutTone::Success, CalloutTone::Error];

    /// The line prefix in the source, with its trailing space. Info is the plain `! ` the user types.
    pub fn prefix(self) -> &'static str {
        match self {
            CalloutTone::Info => "! ",
            CalloutTone::Warning => "!warning ",
            CalloutTone::Success => "!success ",
            CalloutTone::Error => "!error ",
        }
    }
}

/// Which character a bullet was written with. Kept so a note's source doesn't change when it is re-serialized.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BulletMarker {
    #[default]
    Dash,
    Star,
}

impl BulletMarker {
    pub fn as_char(self) -> char {
        match self {
            BulletMarker::Dash => '-',
            BulletMarker::Star => '*',
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Table {
    /// One entry per column, from the `| --- | :---: |` row.
    pub columns: Vec<ColumnAlign>,
    /// The header row: one cell per column.
    pub header: Vec<Vec<Span>>,
    /// Body rows: one cell per column (short rows are padded, long rows cut when normalized).
    pub rows: Vec<Vec<Vec<Span>>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ColumnAlign {
    /// `---`
    #[default]
    Default,
    /// `:---`
    Left,
    /// `:---:`
    Center,
    /// `---:`
    Right,
}

/// A piece of inline content with one style.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Span {
    pub content: SpanContent,
    #[serde(default)]
    pub style: SpanStyle,
}

impl Span {
    pub fn text(text: impl Into<String>, style: SpanStyle) -> Self {
        Span { content: SpanContent::Text(text.into()), style }
    }

    pub fn plain(text: impl Into<String>) -> Self {
        Span::text(text, SpanStyle::default())
    }

    /// The text this span shows: the text itself, the code, `@handle` or `#tag`.
    pub fn display_text(&self) -> String {
        match &self.content {
            SpanContent::Text(text) | SpanContent::Code(text) => text.clone(),
            SpanContent::Mention(handle) => format!("@{handle}"),
            SpanContent::Hashtag(tag) => format!("#{tag}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum SpanContent {
    Text(String),
    /// Inline code: shown verbatim in the monospace font.
    Code(String),
    /// `@handle`: a person of the project (DR6.7). The handle is matched against the project's people list.
    Mention(String),
    /// `#tag`: a label (DR6.10), active only when the project turns hashtags on.
    Hashtag(String),
}

/// Inline formatting (DR6.3). Every field is independent; any mix is allowed.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct SpanStyle {
    pub is_bold: bool,
    pub is_italic: bool,
    pub is_underlined: bool,
    pub is_struck: bool,
    /// Text colour from the shared palette (DR6.1), a custom HEX or a project colour.
    pub color: Option<ColorRef>,
    /// Highlight (background) colour.
    pub highlight: Option<ColorRef>,
    pub link: Option<LinkTarget>,
    /// Font size of this span in world units, whole numbers from [`MIN_SPAN_FONT_SIZE`] to [`MAX_SPAN_FONT_SIZE`]
    /// (E3.3). `None` keeps the block's size. Written `[text]{size=24}`.
    pub font_size: Option<u16>,
    /// Font weight of this span, 100 to 900 (E12.1). `None` keeps the layer's weight, or bold's when `is_bold`. Written
    /// `[text]{weight=700}`.
    pub font_weight: Option<u16>,
    /// Font family of this span (E12.1): any family name the label could use, up to [`MAX_SPAN_FAMILY_LEN`] bytes and
    /// without `"`, `}` or a backslash. `None` keeps the layer's. Written `[text]{family="Playfair Display"}`.
    pub font_family: Option<String>,
    /// Extra room after every letter of this span, in percent of the span's size, whole numbers from
    /// [`MIN_SPAN_LETTER_SPACING`] to [`MAX_SPAN_LETTER_SPACING`] (E12.1). `None` keeps the layer's. Written
    /// `[text]{spacing=12}`.
    pub letter_spacing: Option<i16>,
}

/// Smallest and largest font size a span can set (world units); the same range as an item's own font size.
pub const MIN_SPAN_FONT_SIZE: u16 = 4;
pub const MAX_SPAN_FONT_SIZE: u16 = 1000;
/// Lightest and heaviest span weight (CSS `font-weight`).
pub const MIN_SPAN_FONT_WEIGHT: u16 = 100;
pub const MAX_SPAN_FONT_WEIGHT: u16 = 900;
/// The weight `**bold**` has when a span sets none (CSS `bold`).
pub const BOLD_FONT_WEIGHT: u16 = 700;
/// Tightest and loosest span letter spacing (percent of the span's size); the range a label's own spacing has.
pub const MIN_SPAN_LETTER_SPACING: i16 = -50;
pub const MAX_SPAN_LETTER_SPACING: i16 = 200;
/// Longest family name a span can carry (bytes).
pub const MAX_SPAN_FAMILY_LEN: usize = 64;

/// `name` as a span's font family: trimmed, or `None` when it is empty, too long or holds a character the
/// `{family="…"}` attribute can't carry (`"`, `}`, a backslash, a control character).
pub fn clean_span_family(name: &str) -> Option<String> {
    let name = name.trim();
    let is_writable = !name.is_empty()
        && name.len() <= MAX_SPAN_FAMILY_LEN
        && !name.chars().any(|character| character.is_control() || matches!(character, '"' | '}' | '\\'));
    is_writable.then(|| name.to_owned())
}

impl SpanStyle {
    /// The span's weight when it asks for one: its own, else bold's. `None` keeps the layer's.
    pub fn effective_weight(&self) -> Option<u16> {
        self.font_weight.or(self.is_bold.then_some(BOLD_FONT_WEIGHT))
    }

    /// Whether the span sets a size, weight, family or letter spacing of its own.
    pub fn has_font_override(&self) -> bool {
        self.font_size.is_some()
            || self.font_weight.is_some()
            || self.font_family.is_some()
            || self.letter_spacing.is_some()
    }
}

/// Where a link goes: a web address, or a board or item of this project (DR6.8).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LinkTarget {
    Url { url: String },
    /// `fc://board/<board>`
    Board { board: BoardId },
    /// `fc://item/<board>/<item>`
    Item { board: BoardId, item: Id },
}

impl LinkTarget {
    const BOARD_PREFIX: &'static str = "fc://board/";
    const ITEM_PREFIX: &'static str = "fc://item/";

    /// Reads a link destination. `fc://` addresses that don't parse stay plain URLs.
    pub fn from_url(url: &str) -> Self {
        if let Some(board) = url.strip_prefix(Self::BOARD_PREFIX).and_then(parse_id) {
            return LinkTarget::Board { board };
        }
        if let Some(rest) = url.strip_prefix(Self::ITEM_PREFIX)
            && let Some((board, item)) = rest.split_once('/')
            && let (Some(board), Some(item)) = (parse_id(board), parse_id(item))
        {
            return LinkTarget::Item { board, item };
        }
        LinkTarget::Url { url: url.to_owned() }
    }

    /// The destination as written in the source.
    pub fn to_url(&self) -> String {
        match self {
            LinkTarget::Url { url } => url.clone(),
            LinkTarget::Board { board } => format!("{}{board}", Self::BOARD_PREFIX),
            LinkTarget::Item { board, item } => format!("{}{board}/{item}", Self::ITEM_PREFIX),
        }
    }
}

/// Only plain decimal digits, so `fc://board/+1` or `fc://board/01` stay URLs and round-trip unchanged.
fn parse_id(text: &str) -> Option<u64> {
    let is_digits = !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    let is_canonical = is_digits && (text == "0" || !text.starts_with('0'));
    if is_canonical { text.parse().ok() } else { None }
}

impl Block {
    pub fn new(kind: BlockKind) -> Self {
        Block { kind, indent: 0, align: Align::Left }
    }

    /// The inline content of a text block; `None` for code, dividers, toggles and tables.
    pub fn content(&self) -> Option<&[Span]> {
        match &self.kind {
            BlockKind::Paragraph { content, .. }
            | BlockKind::Heading { content, .. }
            | BlockKind::Quote { content }
            | BlockKind::Callout { content, .. }
            | BlockKind::Bullet { content, .. }
            | BlockKind::Numbered { content, .. }
            | BlockKind::Check { content, .. } => Some(content),
            BlockKind::Code { .. }
            | BlockKind::Divider
            | BlockKind::Toggle { .. }
            | BlockKind::Table(_)
            | BlockKind::Video { .. } => None,
        }
    }

    fn content_mut(&mut self) -> Option<&mut Vec<Span>> {
        match &mut self.kind {
            BlockKind::Paragraph { content, .. }
            | BlockKind::Heading { content, .. }
            | BlockKind::Quote { content }
            | BlockKind::Callout { content, .. }
            | BlockKind::Bullet { content, .. }
            | BlockKind::Numbered { content, .. }
            | BlockKind::Check { content, .. } => Some(content),
            BlockKind::Code { .. }
            | BlockKind::Divider
            | BlockKind::Toggle { .. }
            | BlockKind::Table(_)
            | BlockKind::Video { .. } => None,
        }
    }

    /// The canonical form of this block (see [`RichText::normalized`]).
    pub fn normalized(&self) -> Block {
        let mut block = self.clone();
        block.indent = block.indent.min(MAX_INDENT);
        if let Some(content) = block.content_mut() {
            *content = normalize_spans(content);
        } else {
            block.align = Align::Left;
        }
        match &mut block.kind {
            BlockKind::Toggle { summary, children, .. } => {
                *summary = normalize_spans(summary);
                *children = children.iter().map(Block::normalized).collect();
            }
            BlockKind::Table(table) => normalize_table(table),
            // One line in the source: a caption can't hold a line break.
            BlockKind::Video { caption, .. } => *caption = caption.replace('\n', " ").trim().to_owned(),
            _ => {}
        }
        block
    }
}

impl RichText {
    /// The canonical form: what `parse(to_markdown(self))` gives back.
    ///
    /// Rules: adjacent spans with the same style merge, empty spans go, and bold, italic, underline and strike don't
    /// start or end on whitespace (Markdown can't write `** x**`), so edge spaces lose those marks. A document that
    /// is one empty body line is the empty document. Table rows get exactly one cell per column.
    pub fn normalized(&self) -> RichText {
        let blocks: Vec<Block> = self.blocks.iter().map(Block::normalized).collect();
        let is_one_empty_line = matches!(
            blocks.as_slice(),
            [Block { kind: BlockKind::Paragraph { size: TextSize::Body, content }, indent: 0, align: Align::Left }]
                if content.is_empty()
        );
        if is_one_empty_line { RichText::default() } else { RichText { blocks } }
    }
}

fn normalize_table(table: &mut Table) {
    if table.columns.is_empty() {
        table.columns.push(ColumnAlign::Default);
    }
    let column_count = table.columns.len();
    let fit = |row: &mut Vec<Vec<Span>>| {
        row.resize(column_count, Vec::new());
        for cell in row.iter_mut() {
            *cell = trim_plain_edges(normalize_spans(cell));
        }
    };
    fit(&mut table.header);
    for row in &mut table.rows {
        fit(row);
    }
}

/// Table cells are trimmed when read, so spaces at a cell's edges only survive inside a link or colour span.
fn trim_plain_edges(mut spans: Vec<Span>) -> Vec<Span> {
    let is_plain = |style: &SpanStyle| {
        style.link.is_none() && style.color.is_none() && style.highlight.is_none() && !style.has_font_override()
    };
    while let Some(Span { content: SpanContent::Text(text), style }) = spans.first_mut()
        && is_plain(style)
    {
        let trimmed = text.trim_start().to_owned();
        if !trimmed.is_empty() {
            *text = trimmed;
            break;
        }
        spans.remove(0);
    }
    while let Some(Span { content: SpanContent::Text(text), style }) = spans.last_mut()
        && is_plain(style)
    {
        let trimmed = text.trim_end().to_owned();
        if !trimmed.is_empty() {
            *text = trimmed;
            break;
        }
        spans.pop();
    }
    spans
}

/// Inline content in its canonical form (see [`RichText::normalized`]).
pub fn normalize_spans(spans: &[Span]) -> Vec<Span> {
    let mut units = to_units(spans);
    for mark in Mark::ALL {
        strip_mark_from_edge_whitespace(&mut units, mark);
    }
    from_units(units)
}

/// A span cut into units: one per character of text, and one per code, mention or hashtag span.
struct Unit {
    content: UnitContent,
    style: SpanStyle,
}

enum UnitContent {
    Char(char),
    Atom(SpanContent),
}

impl Unit {
    fn is_whitespace(&self) -> bool {
        matches!(self.content, UnitContent::Char(c) if c.is_whitespace())
    }
}

fn to_units(spans: &[Span]) -> Vec<Unit> {
    let mut units = Vec::new();
    for span in spans {
        match &span.content {
            SpanContent::Text(text) => {
                units.extend(text.chars().map(|c| Unit { content: UnitContent::Char(c), style: span.style.clone() }));
            }
            SpanContent::Code(text) | SpanContent::Mention(text) | SpanContent::Hashtag(text) if text.is_empty() => {}
            atom => units.push(Unit { content: UnitContent::Atom(atom.clone()), style: span.style.clone() }),
        }
    }
    units
}

fn from_units(units: Vec<Unit>) -> Vec<Span> {
    let mut spans: Vec<Span> = Vec::new();
    for unit in units {
        match unit.content {
            UnitContent::Char(c) => match spans.last_mut() {
                Some(Span { content: SpanContent::Text(text), style }) if *style == unit.style => text.push(c),
                _ => spans.push(Span::text(c.to_string(), unit.style)),
            },
            // Two code spans in a row read as one in Markdown, so they are one.
            UnitContent::Atom(SpanContent::Code(code)) => match spans.last_mut() {
                Some(Span { content: SpanContent::Code(last), style }) if *style == unit.style => last.push_str(&code),
                _ => spans.push(Span { content: SpanContent::Code(code), style: unit.style }),
            },
            UnitContent::Atom(atom) => spans.push(Span { content: atom, style: unit.style }),
        }
    }
    spans
}

/// The marks written with delimiters that must touch non-whitespace (`**`, `*`, `++`, `~~`).
#[derive(Clone, Copy)]
pub(crate) enum Mark {
    Bold,
    Italic,
    Underline,
    Strike,
}

impl Mark {
    /// Outermost first: the order the serializer opens them in.
    pub(crate) const ALL: [Mark; 4] = [Mark::Bold, Mark::Italic, Mark::Underline, Mark::Strike];

    pub(crate) fn delimiter(self) -> &'static str {
        match self {
            Mark::Bold => "**",
            Mark::Italic => "*",
            Mark::Underline => "++",
            Mark::Strike => "~~",
        }
    }

    /// The word that sets it in an attribute list: `[text]{bold}`.
    pub(crate) fn word(self) -> &'static str {
        match self {
            Mark::Bold => "bold",
            Mark::Italic => "italic",
            Mark::Underline => "underline",
            Mark::Strike => "strike",
        }
    }

    pub(crate) fn is_on(self, style: &SpanStyle) -> bool {
        match self {
            Mark::Bold => style.is_bold,
            Mark::Italic => style.is_italic,
            Mark::Underline => style.is_underlined,
            Mark::Strike => style.is_struck,
        }
    }

    pub(crate) fn set(self, style: &mut SpanStyle, is_on: bool) {
        match self {
            Mark::Bold => style.is_bold = is_on,
            Mark::Italic => style.is_italic = is_on,
            Mark::Underline => style.is_underlined = is_on,
            Mark::Strike => style.is_struck = is_on,
        }
    }
}

/// The bracket group a unit is serialized in: marks can't cross a `[...](url)` or `[...]{...}` boundary.
fn same_group(a: &SpanStyle, b: &SpanStyle) -> bool {
    a.link == b.link
        && a.color == b.color
        && a.highlight == b.highlight
        && a.font_size == b.font_size
        && a.font_weight == b.font_weight
        && a.font_family == b.font_family
        && a.letter_spacing == b.letter_spacing
}

/// Removes `mark` from whitespace at the start and end of every run that has it, so the delimiters touch text.
fn strip_mark_from_edge_whitespace(units: &mut [Unit], mark: Mark) {
    let mut start = 0;
    while start < units.len() {
        if !mark.is_on(&units[start].style) {
            start += 1;
            continue;
        }
        let mut end = start + 1;
        while end < units.len() && mark.is_on(&units[end].style) && same_group(&units[start].style, &units[end].style) {
            end += 1;
        }
        let mut first = start;
        while first < end && units[first].is_whitespace() {
            mark.set(&mut units[first].style, false);
            first += 1;
        }
        let mut last = end;
        while last > first && units[last - 1].is_whitespace() {
            mark.set(&mut units[last - 1].style, false);
            last -= 1;
        }
        start = end;
    }
}

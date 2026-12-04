//! A web page as Design layers (I7.4): HTML and CSS in, a [`NodeSpec`] tree out, the same tree an agent would hand
//! to `design_apply`.
//!
//! There is no browser here, so there is no layout engine either: the tree keeps what the CSS says and lets Design's
//! auto layout do the rest.
//!
//! - A block box is a frame with a vertical auto layout; `display: flex` is a horizontal or vertical one (`gap`,
//!   `justify-content`, `align-items`, `flex-wrap`, `flex: 1` as fill), `display: grid` is a grid (`grid-template-*`,
//!   `grid-column`, `grid-row`). Margins between siblings become the frame's `gap` (the commonest value).
//! - Text becomes text layers with family, size, weight, colour, line height, letter spacing and alignment; inline
//!   markup (`<a>`, `<strong>`, `<em>`, `<code>`, coloured or sized spans) becomes the rich-text spans of one layer.
//! - `<img>` and CSS `url()` backgrounds become image layers and image fills when the caller supplies the downloaded
//!   assets (`assets`); the URLs asked for come back in [`Converted::images`], so a first pass with no assets tells the
//!   caller what to fetch. A missing image is a grey rectangle.
//! - Backgrounds (colours, linear, radial and conic gradients), borders (uniform or per side), radii, shadows,
//!   `box-shadow` rings as strokes, blur and opacity are the node's paint. An inline `<svg>` is imported as layers too.
//! - `position: absolute` is an `absolute` child at its `left` and `top`.
//!
//! Left out, and said in the warnings: pseudo-classes and `@media` rules, `position: sticky`, transforms, `z-index`,
//! `float`, `<video>`, `<canvas>` and `<iframe>` (a grey rectangle), percentage heights, and `min-height`.

use super::css::{self, Stylesheet};
use super::html::{self, Document, Element, Node};
use super::style::{BackgroundLayer, Cascade, Display, ItemAlign, LineHeight, Margin, Style, TextTransform, Variables, WhiteSpace};
use super::values::{self, Length};
use super::{Converted, ImportError, ImportedImage, LayerTree, MAX_LAYERS, WebOptions, WebPage};
use crate::corners::CornerRadiiUpdate;
use crate::design_tree::spec::{
    Align, BoolValue, ColorValue, Dimension, LayoutMode, NumberValue, PaddingValue, SizeMode, TextGrowth, TracksValue,
};
use crate::design_tree::{NodeProps, NodeSpec, NodeType};
use crate::math::v2;
use crate::model::Rgba;
use crate::paint::{Effect, EffectKind, Fill, FillKind, Shadow, SideWidthsUpdate};
use crate::richtext::{Block, BlockKind, RichText, Span, SpanContent, SpanStyle, TextSize};
use std::collections::BTreeMap;
use std::rc::Rc;

/// Most images asked for, and most warnings kept.
const MAX_IMAGES: usize = 80;
const MAX_WARNINGS: usize = 40;
/// Longest `data:` URL kept as an image address (bytes).
const MAX_DATA_URL_BYTES: usize = 4 * 1024 * 1024;
/// Most stylesheets read (the supplied ones and the `<style>` blocks).
const MAX_STYLESHEETS: usize = 32;
/// Widest a placeholder or an image gets without a size (CSS px).
const DEFAULT_PLACEHOLDER: (f32, f32) = (320.0, 180.0);
/// The space an inline run of boxes leaves between them (CSS px): the width of a space.
const INLINE_GAP: f32 = 4.0;
/// The largest size a node gets (world units), as `design_apply` accepts.
const MAX_SIZE: f32 = 100_000.0;
/// A pill's radius when the box's size isn't known: the model fits it to the box.
const ROUND_RADIUS: f32 = 9_999.0;
/// An image's grey stand-in, and a placeholder's.
const PLACEHOLDER_FILL: Rgba = Rgba::rgb(0xE5, 0xE7, 0xEB);
/// A form control's hint text.
const HINT_COLOR: Rgba = Rgba::rgb(0x75, 0x75, 0x75);
const DEFAULT_PAGE_NAME: &str = "Imported page";

/// How a parent lays out its children, which decides what an `auto` size means for them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Flow {
    Block,
    Row,
    Column,
    Grid,
}

#[derive(Clone, Copy, Debug)]
struct Parent {
    flow: Flow,
    /// The room a percentage is a share of: the parent's content width, when known (CSS px).
    width: Option<f32>,
    /// The parent's `align-items`, for children that stretch.
    align: ItemAlign,
    /// The page's own box: the body margin becomes padding, and the width is the window's.
    is_root: bool,
}

/// What a text run needs of the style it was written in.
#[derive(Clone, Debug, PartialEq)]
struct PieceStyle {
    color: Rgba,
    weight: u16,
    size: f32,
    is_italic: bool,
    is_underlined: bool,
    is_struck: bool,
    transform: TextTransform,
    keeps_lines: bool,
}

impl PieceStyle {
    fn of(style: &Style) -> PieceStyle {
        PieceStyle {
            color: style.color,
            weight: style.font_weight,
            size: style.font_size,
            is_italic: style.is_italic,
            is_underlined: style.is_underlined,
            is_struck: style.is_struck,
            transform: style.text_transform,
            keeps_lines: style.white_space.keeps_lines(),
        }
    }
}

/// A run of inline text with one style.
#[derive(Clone, Debug, PartialEq)]
struct Piece {
    text: String,
    is_break: bool,
    style: PieceStyle,
    link: Option<String>,
    is_code: bool,
}

impl Piece {
    fn text(text: &str, style: &Style, link: Option<String>, is_code: bool) -> Piece {
        let style = PieceStyle::of(style);
        let text = if style.keeps_lines { text.to_owned() } else { collapse_spaces(text) };
        Piece { text, is_break: false, style, link, is_code }
    }

    fn line_break(style: &Style) -> Piece {
        Piece { text: String::new(), is_break: true, style: PieceStyle::of(style), link: None, is_code: false }
    }
}

/// CSS whitespace collapsing inside one text node: a run of spaces, tabs and line breaks is one space (a no-break
/// space stays).
fn collapse_spaces(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut was_space = false;
    for character in text.chars() {
        if matches!(character, ' ' | '\t' | '\n' | '\r' | '\u{0C}') {
            if !was_space {
                out.push(' ');
            }
            was_space = true;
        } else {
            out.push(character);
            was_space = false;
        }
    }
    out
}

/// Whitespace across the pieces of a run: no space at the start of a line or after another space, none at the end.
fn normalize(pieces: &mut Vec<Piece>) {
    let mut after_space = true;
    for piece in pieces.iter_mut() {
        if piece.is_break {
            after_space = true;
            continue;
        }
        if piece.style.keeps_lines {
            after_space = piece.text.ends_with(' ') || piece.text.ends_with('\n');
            continue;
        }
        let mut kept = String::with_capacity(piece.text.len());
        for character in piece.text.chars() {
            if character == ' ' {
                if !after_space {
                    kept.push(' ');
                }
                after_space = true;
            } else {
                kept.push(character);
                after_space = false;
            }
        }
        piece.text = kept;
    }
    // A space before a break or at the end of the run goes.
    for index in 0..pieces.len() {
        let ends_line = pieces.get(index + 1).is_none_or(|next| next.is_break);
        if ends_line && !pieces[index].is_break && !pieces[index].style.keeps_lines {
            let trimmed = pieces[index].text.trim_end_matches(' ').len();
            pieces[index].text.truncate(trimmed);
        }
    }
    pieces.retain(|piece| piece.is_break || !piece.text.is_empty());
}

fn has_words(pieces: &[Piece]) -> bool {
    pieces.iter().any(|piece| !piece.is_break && !piece.text.trim().is_empty())
}

/// Tags that are boxes of their own even when `display: inline`.
fn is_atomic_tag(tag: &str) -> bool {
    matches!(
        tag,
        "img" | "svg" | "video" | "canvas" | "iframe" | "embed" | "object" | "audio" | "input" | "textarea" | "select" | "button"
    )
}

/// An element whose content flows inside its parent's text.
fn is_inline_flow(tag: &str, style: &Style) -> bool {
    style.display == Display::Inline && !style.is_absolute && !is_atomic_tag(tag)
}

fn fill_dimension() -> Dimension {
    Dimension::Mode(SizeMode::Fill)
}

fn hug_dimension() -> Dimension {
    Dimension::Mode(SizeMode::Hug)
}

fn dimension_of(length: Length, basis: Option<f32>) -> Dimension {
    if length.is_percent() && length.percent >= 99.5 {
        return fill_dimension();
    }
    match length.resolve(basis) {
        Some(px) if px >= 1.0 => Dimension::Fixed(px.min(MAX_SIZE)),
        Some(_) => hug_dimension(),
        None => fill_dimension(),
    }
}

fn color_value(color: Rgba) -> ColorValue {
    ColorValue::Rgba(color.0)
}

/// The page's rules, the assets it may use and what has been found so far.
struct Builder<'a> {
    cascade: &'a Cascade,
    base_url: Option<&'a str>,
    assets: &'a BTreeMap<String, ImportedImage>,
    viewport_width: f32,
    warnings: Vec<String>,
    image_urls: Vec<String>,
    paths: BTreeMap<String, super::PathShape>,
    count: usize,
    svg_count: usize,
    /// The marker (`•`, `3.`) the next list item starts with.
    list_marker: Option<String>,
}

pub(super) fn convert(
    page: &WebPage,
    options: &WebOptions,
    assets: &BTreeMap<String, ImportedImage>,
) -> Result<Converted, ImportError> {
    if page.html.len() > super::MAX_HTML_BYTES {
        return Err(ImportError(format!("the page is over {} MB", super::MAX_HTML_BYTES / (1024 * 1024))));
    }
    let document = html::parse(&page.html);
    let mut sheets: Vec<Stylesheet> = page.stylesheets.iter().take(MAX_STYLESHEETS).map(|text| css::parse_stylesheet(text)).collect();
    document.root.descendants(&mut |element| {
        if element.tag == "style" && sheets.len() < MAX_STYLESHEETS {
            sheets.push(css::parse_stylesheet(&element.text_content()));
        }
    });
    let cascade = Cascade::new(&sheets);
    let mut builder = Builder {
        cascade: &cascade,
        base_url: page.base_url.as_deref(),
        assets,
        viewport_width: options.width.filter(|width| *width >= 1.0).unwrap_or(values::VIEWPORT_WIDTH).min(MAX_SIZE),
        warnings: Vec::new(),
        image_urls: Vec::new(),
        paths: BTreeMap::new(),
        count: 0,
        svg_count: 0,
        list_marker: None,
    };
    if document.is_cut {
        builder.warn(format!("the page has more than {} elements; the rest was left out", html::MAX_ELEMENTS));
    }
    if cascade.skipped > 0 {
        builder.warn(format!(
            "{} CSS rules were left out (hover and other states, pseudo-elements, @media, @font-face)",
            cascade.skipped
        ));
    }
    let mut root = builder.root(&document);
    // The checks while building count elements, and an element can make more than one layer (a frame and its
    // text), so the tree is cut to the limit once more at the end.
    let mut budget = MAX_LAYERS;
    if cut_to(&mut root, &mut budget) {
        builder.warn(format!("the page was cut at {MAX_LAYERS} layers"));
    }
    let Builder { warnings, image_urls, paths, .. } = builder;
    Ok(Converted { tree: LayerTree { root, paths }, images: image_urls, warnings })
}

/// The `href`s of the page's `<link rel="stylesheet">` elements, as written.
pub(super) fn stylesheet_links(html: &str) -> Vec<String> {
    let document = html::parse(html);
    let mut links = Vec::new();
    document.root.descendants(&mut |element| {
        let is_sheet = element.attr("rel").is_some_and(|rel| rel.split_whitespace().any(|word| word.eq_ignore_ascii_case("stylesheet")));
        if element.tag == "link"
            && is_sheet
            && let Some(href) = element.attr("href")
        {
            links.push(href.to_owned());
        }
    });
    links
}

impl Builder<'_> {
    fn warn(&mut self, message: impl Into<String>) {
        let message = message.into();
        if self.warnings.len() < MAX_WARNINGS && !self.warnings.contains(&message) {
            self.warnings.push(message);
        }
    }

    fn is_full(&mut self) -> bool {
        let is_full = self.count >= MAX_LAYERS;
        if is_full {
            self.warn(format!("the page was cut at {MAX_LAYERS} layers"));
        }
        is_full
    }

    fn spec(&mut self, node_type: NodeType, props: NodeProps) -> NodeSpec {
        self.count += 1;
        NodeSpec { node_type, key: None, props, children: Vec::new(), component: Default::default() }
    }

    // ------------------------------------------------------------- the page

    fn root<'d>(&mut self, document: &'d Document) -> NodeSpec {
        let name = document
            .find("title")
            .map(|title| title.text_content().trim().to_owned())
            .filter(|title| !title.is_empty())
            .unwrap_or_else(|| DEFAULT_PAGE_NAME.to_owned());
        let initial = Style::initial();
        let variables = Rc::new(Variables::new());
        let mut ancestors: Vec<&'d Element> = Vec::new();
        let html = document.find("html");
        let (html_style, html_variables) = match html {
            Some(html) => {
                ancestors.push(html);
                self.cascade.style_of(html, &[], &initial, &variables)
            }
            None => (initial, variables),
        };
        let parent = Parent { flow: Flow::Block, width: Some(self.viewport_width), align: ItemAlign::Stretch, is_root: true };
        let holder = document.find("body").unwrap_or(&document.root);
        let made = self.element(holder, &mut ancestors, &html_style, &html_variables, parent);
        let mut root = match made {
            Some(spec) if spec.node_type == NodeType::Frame => spec,
            Some(other) => {
                let mut frame = self.spec(NodeType::Frame, NodeProps::default());
                frame.children.push(other);
                frame
            }
            None => self.spec(NodeType::Frame, NodeProps::default()),
        };
        let props = &mut root.props;
        props.name = Some(name);
        props.x = None;
        props.y = None;
        props.absolute = None;
        props.width = Some(Dimension::Fixed(self.viewport_width));
        props.height = Some(hug_dimension());
        props.min_width = None;
        props.max_width = None;
        props.layout.get_or_insert(LayoutMode::Vertical);
        props.clip.get_or_insert(false);
        let has_fill = matches!(&props.fill, Some(ColorValue::Rgba(rgba)) if rgba[3] > 0) || props.fills.is_some();
        if !has_fill {
            let page_background = if html_style.background.0[3] > 0 { html_style.background } else { Rgba::rgb(255, 255, 255) };
            props.fill = Some(color_value(page_background));
        }
        root
    }

    // ------------------------------------------------------------- elements

    fn element<'d>(
        &mut self,
        el: &'d Element,
        ancestors: &mut Vec<&'d Element>,
        parent_style: &Style,
        parent_variables: &Rc<Variables>,
        parent: Parent,
    ) -> Option<NodeSpec> {
        if self.is_full() {
            return None;
        }
        let (style, variables) = self.cascade.style_of(el, ancestors, parent_style, parent_variables);
        self.element_styled(el, ancestors, style, variables, parent)
    }

    fn element_styled<'d>(
        &mut self,
        el: &'d Element,
        ancestors: &mut Vec<&'d Element>,
        style: Style,
        variables: Rc<Variables>,
        parent: Parent,
    ) -> Option<NodeSpec> {
        if style.display == Display::None || el.attr("hidden").is_some() {
            return None;
        }
        let made = match el.tag.as_str() {
            "br" | "wbr" => None,
            "img" => self.image(el, &style, parent),
            "svg" => self.svg(el, &style, parent),
            "video" | "canvas" | "iframe" | "embed" | "object" | "audio" => self.placeholder(el, &style, parent),
            "input" | "textarea" | "select" => self.form_control(el, &style, parent),
            _ => self.general(el, ancestors, &style, &variables, parent),
        };
        let mut spec = made?;
        self.place(&mut spec, &style, parent);
        Some(spec)
    }

    /// Position, grid cell, visibility and opacity: what the parent and the style say about the node as a whole.
    fn place(&mut self, spec: &mut NodeSpec, style: &Style, parent: Parent) {
        let props = &mut spec.props;
        if style.is_absolute && !parent.is_root {
            props.absolute = Some(true);
            props.x = Some(style.inset[3].unwrap_or(0.0).clamp(-MAX_SIZE, MAX_SIZE));
            props.y = Some(style.inset[0].unwrap_or(0.0).clamp(-MAX_SIZE, MAX_SIZE));
            let has_far_edge_only = style.inset[3].is_none() && style.inset[1].is_some() || style.inset[0].is_none() && style.inset[2].is_some();
            if has_far_edge_only {
                self.warn("an element placed from its right or bottom edge is put at the top left (no size to measure from)");
            }
        }
        if parent.flow == Flow::Grid {
            props.grid_column = style.grid_column.start;
            props.grid_row = style.grid_row.start;
            props.column_span = (style.grid_column.span > 1).then_some(style.grid_column.span);
            props.row_span = (style.grid_row.span > 1).then_some(style.grid_row.span);
        }
        if style.is_invisible {
            props.visible = Some(BoolValue::Bool(false));
        }
        if style.opacity < 1.0 {
            props.opacity = Some(style.opacity);
        }
    }

    fn general<'d>(
        &mut self,
        el: &'d Element,
        ancestors: &mut Vec<&'d Element>,
        style: &Style,
        variables: &Rc<Variables>,
        parent: Parent,
    ) -> Option<NodeSpec> {
        if style.display.is_flex() || style.display.is_grid() {
            return Some(self.container(el, ancestors, style, variables, parent));
        }
        let link = if el.tag == "a" { el.attr("href").and_then(|href| self.link_target(href)) } else { None };
        ancestors.push(el);
        let mut pieces = Vec::new();
        let is_text = self.inline_content(el, ancestors, style, variables, link, &mut pieces);
        ancestors.pop();
        if is_text {
            return self.text_element(el, style, parent, pieces);
        }
        Some(self.block_container(el, ancestors, style, variables, parent))
    }

    // ------------------------------------------------------------- text

    /// The inline content of `el` as text pieces. `false` when something in it is a box of its own (a block, an image,
    /// a button), which makes `el` a container instead. `ancestors` ends with `el`.
    fn inline_content<'d>(
        &mut self,
        el: &'d Element,
        ancestors: &mut Vec<&'d Element>,
        style: &Style,
        variables: &Rc<Variables>,
        link: Option<String>,
        out: &mut Vec<Piece>,
    ) -> bool {
        let is_code = matches!(el.tag.as_str(), "code" | "kbd" | "samp" | "tt");
        for child in &el.children {
            match child {
                Node::Text(text) => out.push(Piece::text(text, style, link.clone(), is_code)),
                Node::Element(child) => {
                    let (child_style, child_variables) = self.cascade.style_of(child, ancestors, style, variables);
                    if child_style.display == Display::None || child.attr("hidden").is_some() {
                        continue;
                    }
                    if child.tag == "br" {
                        out.push(Piece::line_break(&child_style));
                        continue;
                    }
                    if !is_inline_flow(&child.tag, &child_style) {
                        return false;
                    }
                    let child_link = match (child.tag.as_str(), child.attr("href")) {
                        ("a", Some(href)) => self.link_target(href).or_else(|| link.clone()),
                        _ => link.clone(),
                    };
                    ancestors.push(child);
                    let is_flat = self.inline_content(child, ancestors, &child_style, &child_variables, child_link, out);
                    ancestors.pop();
                    if !is_flat {
                        return false;
                    }
                }
            }
        }
        true
    }

    /// A link a page text can carry: a web address, resolved against the page; never `javascript:` or `data:`.
    fn link_target(&self, href: &str) -> Option<String> {
        let href = href.trim();
        let lower = href.to_ascii_lowercase();
        if lower.starts_with("mailto:") || lower.starts_with("tel:") {
            return Some(href.to_owned());
        }
        let resolved = super::resolve_url(self.base_url, href)?;
        (!resolved.starts_with("data:")).then_some(resolved)
    }

    /// An element that holds only text: a text layer, or a frame with a text layer when it has a box of its own.
    fn text_element(&mut self, el: &Element, style: &Style, parent: Parent, mut pieces: Vec<Piece>) -> Option<NodeSpec> {
        if let Some(marker) = self.list_marker.take() {
            pieces.insert(0, Piece::text(&marker, style, None, false));
        }
        normalize(&mut pieces);
        if !has_words(&pieces) {
            return self.empty_box(el, style, parent);
        }
        let has_own_box = style.has_box();
        let (width, height) = self.sizes(style, parent, true);
        if !has_own_box {
            return Some(self.text_node(&pieces, style, width, height));
        }
        let mut frame = self.frame(el, style, parent, ContainerKind::Block, 0.0, None);
        let inner_width = if width == hug_dimension() { hug_dimension() } else { fill_dimension() };
        let inner = self.text_node(&pieces, style, inner_width, hug_dimension());
        frame.children.push(inner);
        Some(frame)
    }

    /// Text that is a child of a flex or grid container, or a run between blocks.
    fn text_leaf(&mut self, mut pieces: Vec<Piece>, style: &Style, parent: Parent) -> Option<NodeSpec> {
        normalize(&mut pieces);
        if !has_words(&pieces) {
            return None;
        }
        let (width, height) = self.sizes(&Style { flex_grow: 0.0, width: None, height: None, ..style.clone() }, parent, true);
        Some(self.text_node(&pieces, style, width, height))
    }

    fn text_node(&mut self, pieces: &[Piece], style: &Style, width: Dimension, height: Dimension) -> NodeSpec {
        let base = PieceStyle::of(style);
        let (plain, rich) = text_content(pieces, &base);
        let mut props = NodeProps {
            text: plain,
            rich_text: rich,
            font_family: style.font_family.clone(),
            font_size: Some(NumberValue::Number(style.font_size.clamp(1.0, 1000.0))),
            font_weight: Some(style.font_weight),
            color: Some(color_value(style.color)),
            width: Some(width),
            height: Some(height),
            ..NodeProps::default()
        };
        props.line_height = match style.line_height {
            LineHeight::Normal => None,
            LineHeight::Ratio(ratio) => Some(ratio.clamp(0.1, 20.0)),
            LineHeight::Px(px) => Some((px / style.font_size.max(1.0)).clamp(0.1, 20.0)),
        };
        if style.letter_spacing != 0.0 {
            props.letter_spacing = Some(style.letter_spacing.clamp(-100.0, 100.0));
        }
        if style.text_align != crate::typography::TextAlign::Left {
            props.text_align = Some(style.text_align);
        }
        if width == hug_dimension() {
            props.text_growth = Some(TextGrowth::Auto);
        }
        if matches!(style.white_space, WhiteSpace::NoWrap) {
            props.text_growth = Some(TextGrowth::Auto);
            props.width = Some(hug_dimension());
        }
        self.spec(NodeType::Text, props)
    }

    // ------------------------------------------------------------- containers

    /// `display: flex` and `display: grid`: every child element is an item.
    fn container<'d>(
        &mut self,
        el: &'d Element,
        ancestors: &mut Vec<&'d Element>,
        style: &Style,
        variables: &Rc<Variables>,
        parent: Parent,
    ) -> NodeSpec {
        let (kind, flow) = if style.display.is_grid() {
            (ContainerKind::Grid, Flow::Grid)
        } else if style.is_column {
            (ContainerKind::Column, Flow::Column)
        } else {
            (ContainerKind::Row, Flow::Row)
        };
        let child_parent = Parent { flow, width: self.content_width(style, parent), align: style.align_items, is_root: false };
        let mut children = Vec::new();
        ancestors.push(el);
        for node in &el.children {
            match node {
                Node::Text(text) => {
                    let piece = Piece::text(text, style, None, false);
                    if let Some(leaf) = self.text_leaf(vec![piece], style, child_parent) {
                        children.push(leaf);
                    }
                }
                Node::Element(child) => {
                    if let Some(made) = self.element(child, ancestors, style, variables, child_parent) {
                        children.push(made);
                    }
                }
            }
        }
        ancestors.pop();
        if style.is_reversed {
            children.reverse();
        }
        let mut frame = self.frame(el, style, parent, kind, 0.0, None);
        frame.children = children;
        if style.has_unreadable_grid {
            self.warn("a grid with auto-fill or auto-fit columns was given a single column");
        }
        frame
    }

    /// A block box: its children stack, and text runs between them become text layers.
    fn block_container<'d>(
        &mut self,
        el: &'d Element,
        ancestors: &mut Vec<&'d Element>,
        style: &Style,
        variables: &Rc<Variables>,
        parent: Parent,
    ) -> NodeSpec {
        ancestors.push(el);
        let mut items: Vec<Item<'d>> = Vec::new();
        let mut run: Vec<Piece> = Vec::new();
        for node in &el.children {
            match node {
                Node::Text(text) => run.push(Piece::text(text, style, None, false)),
                Node::Element(child) => {
                    let (child_style, child_variables) = self.cascade.style_of(child, ancestors, style, variables);
                    if child_style.display == Display::None || child.attr("hidden").is_some() {
                        continue;
                    }
                    if child.tag == "br" {
                        run.push(Piece::line_break(&child_style));
                        continue;
                    }
                    if is_inline_flow(&child.tag, &child_style) {
                        let mut found = Vec::new();
                        ancestors.push(child);
                        let link = child.attr("href").filter(|_| child.tag == "a").and_then(|href| self.link_target(href));
                        let is_flat = self.inline_content(child, ancestors, &child_style, &child_variables, link, &mut found);
                        ancestors.pop();
                        if is_flat {
                            run.append(&mut found);
                            continue;
                        }
                    }
                    if !run.is_empty() {
                        items.push(Item::Inline(std::mem::take(&mut run)));
                    }
                    let is_atomic = !child_style.is_absolute
                        && child_style.display.is_inline_level()
                        && (is_atomic_tag(&child.tag) || child_style.display != Display::Inline);
                    items.push(if is_atomic {
                        Item::Atomic(child, child_style, child_variables)
                    } else {
                        Item::Block(child, child_style, child_variables)
                    });
                }
            }
        }
        if !run.is_empty() {
            items.push(Item::Inline(run));
        }
        let has_block = items.iter().any(|item| matches!(item, Item::Block(..)));
        let has_atomic = items.iter().any(|item| matches!(item, Item::Atomic(..)));
        let is_row = has_atomic && !has_block;
        let flow = if is_row { Flow::Row } else { Flow::Block };
        let child_parent = Parent { flow, width: self.content_width(style, parent), align: ItemAlign::Start, is_root: false };

        let is_list = matches!(el.tag.as_str(), "ul" | "ol");
        let mut list_number = 0;
        let mut children = Vec::new();
        let mut margins: Vec<(f32, f32)> = Vec::new();
        let mut centers_children = false;
        for item in items {
            match item {
                Item::Inline(pieces) => {
                    if let Some(leaf) = self.text_leaf(pieces, style, child_parent) {
                        children.push(leaf);
                        margins.push((0.0, 0.0));
                    }
                }
                Item::Atomic(child, child_style, child_variables) | Item::Block(child, child_style, child_variables) => {
                    if is_list && child.tag == "li" {
                        list_number += 1;
                        self.list_marker = match (child_style.has_list_marker, el.tag.as_str()) {
                            (false, _) => None,
                            (true, "ol") => Some(format!("{list_number}. ")),
                            (true, _) => Some("• ".to_owned()),
                        };
                    }
                    let (top, bottom) = (child_style.margin[0].px(), child_style.margin[2].px());
                    let is_centered = child_style.margin[1] == Margin::Auto
                        && child_style.margin[3] == Margin::Auto
                        && (child_style.width.is_some() || child_style.max_width.is_some());
                    let made = self.element_styled(child, ancestors, child_style, child_variables, child_parent);
                    self.list_marker = None;
                    if let Some(made) = made {
                        children.push(made);
                        margins.push((top, bottom));
                        centers_children |= is_centered;
                    }
                }
            }
        }
        ancestors.pop();

        let (kind, gap) = if is_row { (ContainerKind::Wrap, INLINE_GAP) } else { (ContainerKind::Block, self.gap_from_margins(&margins)) };
        let centers_atomics = style.text_align == crate::typography::TextAlign::Center && has_atomic;
        let align = (centers_children || centers_atomics).then_some(Align::Center);
        let mut frame = self.frame(el, style, parent, kind, gap, align);
        frame.children = children;
        frame
    }

    /// The `gap` that stands for the margins between siblings: the commonest space (the larger of the margins that
    /// meet). Spaces that differ are said in the warnings.
    fn gap_from_margins(&mut self, margins: &[(f32, f32)]) -> f32 {
        let spaces: Vec<f32> = margins.windows(2).map(|pair| pair[0].1.max(pair[1].0).max(0.0)).collect();
        let Some(first) = spaces.first().copied() else { return 0.0 };
        let mut counts: Vec<(f32, usize)> = Vec::new();
        for space in &spaces {
            match counts.iter_mut().find(|entry| (entry.0 - *space).abs() < 0.5) {
                Some(entry) => entry.1 += 1,
                None => counts.push((*space, 1)),
            }
        }
        let common = counts.iter().max_by_key(|(_, count)| *count).map_or(first, |(space, _)| *space);
        if counts.len() > 1 {
            self.warn("margins between siblings differ; the commonest one became the gap");
        }
        common
    }

    /// The width a child's percentages are measured against.
    fn content_width(&self, style: &Style, parent: Parent) -> Option<f32> {
        let own = match style.width {
            Some(length) => length.resolve(parent.width),
            None if style.display.is_inline_level() => None,
            None if matches!(parent.flow, Flow::Block | Flow::Grid) => parent.width,
            None if parent.flow == Flow::Column && style.align_self.unwrap_or(parent.align) == ItemAlign::Stretch => parent.width,
            None => None,
        };
        let own = own.map(|width| width.min(style.max_width.and_then(|max| max.resolve(parent.width)).unwrap_or(f32::MAX)));
        let spent = style.padding[1] + style.padding[3] + style.border[1].width() + style.border[3].width();
        own.map(|width| (width - spent).max(0.0))
    }

    // ------------------------------------------------------------- frames

    /// A frame for `el`: its sizes, paint and layout, no children yet.
    fn frame(&mut self, el: &Element, style: &Style, parent: Parent, kind: ContainerKind, gap: f32, align: Option<Align>) -> NodeSpec {
        let (width, height) = self.sizes(style, parent, false);
        let mut props = NodeProps {
            name: Some(layer_name(el)),
            width: Some(width),
            height: Some(height),
            ..NodeProps::default()
        };
        let (min_width, max_width) = (
            style.min_width.and_then(|length| length.resolve(parent.width)).filter(|px| *px > 0.0),
            style.max_width.and_then(|length| length.resolve(parent.width)).filter(|px| *px > 0.0),
        );
        props.min_width = min_width;
        props.max_width = max_width;
        let fixed = |dimension: Dimension| match dimension {
            Dimension::Fixed(px) => Some(px),
            Dimension::Mode(_) => None,
        };
        self.paint(&mut props, style, fixed(width), fixed(height));
        props.clip = Some(style.clips);
        let mut padding = style.padding;
        for (side, margin) in padding.iter_mut().zip(&style.margin) {
            if parent.is_root {
                *side += margin.px();
            }
        }
        for (side, border) in padding.iter_mut().zip(&style.border) {
            // A border sits outside the content in CSS and inside the box here.
            *side += border.width();
        }
        if padding.iter().any(|side| *side > 0.0) {
            let range = crate::auto_layout::PADDING_RANGE;
            let clamped = padding.iter().map(|side| side.clamp(*range.start(), *range.end())).collect();
            props.padding = Some(PaddingValue::Sides(clamped));
        }
        match kind {
            ContainerKind::Block => {
                props.layout = Some(LayoutMode::Vertical);
                props.gap = Some(NumberValue::Number(gap));
                props.align = Some(align.unwrap_or(Align::Start));
            }
            ContainerKind::Wrap => {
                props.layout = Some(LayoutMode::Wrap);
                props.gap = Some(NumberValue::Number(gap));
                props.row_gap = Some(NumberValue::Number(gap));
                props.align = Some(Align::Center);
            }
            ContainerKind::Row | ContainerKind::Column => {
                let is_row = kind == ContainerKind::Row;
                let wraps = is_row && style.wraps;
                props.layout = Some(if wraps {
                    LayoutMode::Wrap
                } else if is_row {
                    LayoutMode::Horizontal
                } else {
                    LayoutMode::Vertical
                });
                props.gap = Some(NumberValue::Number(if is_row { style.column_gap } else { style.row_gap }));
                if wraps {
                    props.row_gap = Some(NumberValue::Number(style.row_gap));
                }
                props.justify = Some(style.justify);
                props.align = Some(match style.align_items {
                    ItemAlign::Stretch | ItemAlign::Start => Align::Start,
                    ItemAlign::Center => Align::Center,
                    ItemAlign::End => Align::End,
                    ItemAlign::Baseline if is_row => Align::Baseline,
                    ItemAlign::Baseline => Align::Start,
                });
            }
            ContainerKind::Grid => {
                props.layout = Some(LayoutMode::Grid);
                props.gap = Some(NumberValue::Number(style.column_gap));
                props.row_gap = Some(NumberValue::Number(style.row_gap));
                let default_column = vec![crate::design_tree::spec::TrackValue::Text("1fr".to_owned())];
                props.columns = Some(TracksValue::Tracks(style.columns.clone().unwrap_or(default_column)));
                if let Some(rows) = &style.rows {
                    props.rows = Some(TracksValue::Tracks(rows.clone()));
                }
            }
        }
        self.spec(NodeType::Frame, props)
    }

    /// An element with nothing in it: a spacer or a painted box when it has a size or paint, else nothing.
    fn empty_box(&mut self, el: &Element, style: &Style, parent: Parent) -> Option<NodeSpec> {
        let has_size = style.width.is_some_and(|length| length.px > 0.0 || length.percent > 0.0)
            || style.height.is_some_and(|length| length.px > 0.0);
        if !style.has_box() && !has_size {
            return None;
        }
        Some(self.frame(el, style, parent, ContainerKind::Block, 0.0, None))
    }

    // ------------------------------------------------------------- sizes

    /// The width and height a node asks of its parent.
    fn sizes(&self, style: &Style, parent: Parent, is_text: bool) -> (Dimension, Dimension) {
        let is_row = parent.flow == Flow::Row;
        let is_column = parent.flow == Flow::Column;
        let cross_align = style.align_self.unwrap_or(parent.align);
        let width = if style.flex_grow > 0.0 && is_row {
            fill_dimension()
        } else if let Some(length) = style.width {
            dimension_of(length, parent.width)
        } else if is_row {
            match style.flex_basis {
                Some(basis) if basis.px >= 1.0 => Dimension::Fixed(basis.px),
                _ => hug_dimension(),
            }
        } else if is_column {
            if cross_align == ItemAlign::Stretch { fill_dimension() } else { hug_dimension() }
        } else if parent.flow == Flow::Grid {
            fill_dimension()
        } else if style.is_absolute || style.display.is_inline_level() {
            hug_dimension()
        } else {
            fill_dimension()
        };
        let height = if style.flex_grow > 0.0 && is_column {
            fill_dimension()
        } else if let Some(length) = style.height {
            // A percentage of the parent's height can't be measured here.
            if length.percent > 0.0 { hug_dimension() } else { dimension_of(length, None) }
        } else if is_row && cross_align == ItemAlign::Stretch && !is_text {
            fill_dimension()
        } else {
            hug_dimension()
        };
        (width, height)
    }

    // ------------------------------------------------------------- paint

    /// Fill, gradients, stroke, radius, shadows and blur of a box (`width` and `height` when they are fixed).
    fn paint(&mut self, props: &mut NodeProps, style: &Style, width: Option<f32>, height: Option<f32>) {
        props.fill = Some(color_value(style.background));
        let mut fills = Vec::new();
        for layer in style.layers.iter().rev() {
            match layer {
                BackgroundLayer::Gradient(kind) => fills.push(gradient_fill(kind)),
                BackgroundLayer::Image(url) => match self.lookup_image(url) {
                    Some(image) => fills.push(Fill {
                        kind: FillKind::Image { asset: image.asset.clone(), fit: style.image_fit, scale: 1.0 },
                        opacity: 1.0,
                        is_visible: true,
                    }),
                    None => self.warn(format!("background image `{}` was not loaded", short(url))),
                },
            }
        }
        if !fills.is_empty() {
            fills.truncate(crate::paint::MAX_LAYERS);
            props.fills = Some(fills);
        }
        // Borders: one width and colour for all sides is a stroke; sides that differ are per-side widths.
        let widths: Vec<f32> = style.border.iter().map(|side| side.width().min(crate::paint::MAX_SIDE_WIDTH)).collect();
        let color_of = |index: usize| style.border[index].color.unwrap_or(style.color);
        let first_side = widths.iter().position(|width| *width > 0.0);
        let mut stroke_width = None;
        if let Some(first) = first_side {
            props.stroke = Some(color_value(color_of(first)));
            let is_uniform = widths.iter().all(|width| (*width - widths[first]).abs() < 0.01) && (0..4).all(|i| color_of(i) == color_of(first));
            if is_uniform {
                stroke_width = Some(widths[first]);
            } else {
                props.stroke_widths = Some(SideWidthsUpdate {
                    top: Some(widths[0]),
                    right: Some(widths[1]),
                    bottom: Some(widths[2]),
                    left: Some(widths[3]),
                });
            }
        }
        // `box-shadow: inset 0 0 0 Npx c` is how a stroke inside the box is written (our own export does).
        let mut effects = Vec::new();
        let mut inside_ring = None;
        let mut outside_ring = None;
        for shadow in &style.shadows {
            let is_ring = shadow.x == 0.0 && shadow.y == 0.0 && shadow.blur == 0.0 && shadow.spread > 0.0;
            if is_ring && stroke_width.is_none() && first_side.is_none() {
                let slot = if shadow.is_inset { &mut inside_ring } else { &mut outside_ring };
                if slot.is_none() {
                    *slot = Some((shadow.spread, shadow.color));
                    continue;
                }
            }
            let within = |value: f32| value.clamp(-crate::paint::MAX_OFFSET, crate::paint::MAX_OFFSET);
            let data = Shadow {
                offset: v2(within(shadow.x), within(shadow.y)),
                blur: shadow.blur.clamp(0.0, crate::paint::MAX_BLUR),
                spread: within(shadow.spread),
                color: shadow.color,
                variable: None,
            };
            let kind = if shadow.is_inset { EffectKind::InnerShadow(data) } else { EffectKind::DropShadow(data) };
            effects.push(Effect { kind, is_visible: true });
        }
        match (inside_ring, outside_ring) {
            (Some((inside, color)), Some((outside, _))) => {
                props.stroke = Some(color_value(color));
                stroke_width = Some(inside + outside);
            }
            (Some((width, color)), None) | (None, Some((width, color))) => {
                props.stroke = Some(color_value(color));
                stroke_width = Some(width);
            }
            (None, None) => {}
        }
        if let Some(width) = stroke_width {
            props.stroke_width = Some(NumberValue::Number(width.min(1_000.0)));
        }
        if style.blur > 0.0 {
            effects.push(Effect { kind: EffectKind::LayerBlur { radius: (style.blur * 2.0).min(crate::paint::MAX_BLUR) }, is_visible: true });
        }
        if style.backdrop_blur > 0.0 {
            effects.push(Effect { kind: EffectKind::BackgroundBlur { radius: (style.backdrop_blur * 2.0).min(crate::paint::MAX_BLUR) }, is_visible: true });
        }
        if !effects.is_empty() {
            effects.truncate(crate::paint::MAX_LAYERS);
            props.effects = Some(effects);
        }
        self.radius(props, style, width, height);
    }

    fn radius(&mut self, props: &mut NodeProps, style: &Style, width: Option<f32>, height: Option<f32>) {
        if style.is_round {
            let side = match (width, height) {
                (Some(width), Some(height)) => width.min(height) / 2.0,
                _ => ROUND_RADIUS,
            };
            props.radius = Some(NumberValue::Number(side));
            return;
        }
        let [top_left, top_right, bottom_right, bottom_left] = style.radius.map(|radius| radius.min(crate::corners::MAX_RADIUS));
        if [top_right, bottom_right, bottom_left].iter().all(|radius| *radius == top_left) {
            if top_left > 0.0 {
                props.radius = Some(NumberValue::Number(top_left));
            }
            return;
        }
        props.corner_radii = Some(CornerRadiiUpdate {
            top_left: Some(top_left),
            top_right: Some(top_right),
            bottom_right: Some(bottom_right),
            bottom_left: Some(bottom_left),
        });
    }

    // ------------------------------------------------------------- images, svg, controls

    /// The downloaded image for `url`, noting that the page asks for it.
    fn lookup_image(&mut self, url: &str) -> Option<&ImportedImage> {
        let Some(resolved) = super::resolve_url(self.base_url, url) else {
            self.warn(format!("image `{}` has no usable address", short(url)));
            return None;
        };
        if resolved.starts_with("data:") && resolved.len() > MAX_DATA_URL_BYTES {
            self.warn("an embedded image is over 4 MB and was left out");
            return None;
        }
        if self.image_urls.len() < MAX_IMAGES && !self.image_urls.contains(&resolved) {
            self.image_urls.push(resolved.clone());
        }
        self.assets.get(&resolved)
    }

    fn image(&mut self, el: &Element, style: &Style, parent: Parent) -> Option<NodeSpec> {
        let source = el.attr("src").or_else(|| el.attr("data-src")).or_else(|| el.attr("data-lazy-src"))?.to_owned();
        let found = self.lookup_image(&source).cloned();
        let attribute = |name: &str| el.attr(name).and_then(|value| value.trim().parse::<f32>().ok()).filter(|value| *value >= 1.0);
        let natural = found.as_ref().map(|image| (image.width.max(1.0), image.height.max(1.0)));
        let ratio = natural.map(|(width, height)| height / width);
        let own_width = style.width.and_then(|length| if length.is_percent() { None } else { length.resolve(None) }).or_else(|| attribute("width"));
        let own_height = style.height.and_then(|length| length.resolve(None)).or_else(|| attribute("height"));
        let is_full_width = style.width.is_some_and(|length| length.is_percent() && length.percent >= 99.5);
        let (mut width, mut height) = match (own_width, own_height, natural) {
            (Some(width), Some(height), _) => (width, height),
            (Some(width), None, _) => (width, width * ratio.unwrap_or(0.75)),
            (None, Some(height), _) => (height / ratio.unwrap_or(0.75), height),
            (None, None, Some(natural)) => natural,
            (None, None, None) => DEFAULT_PLACEHOLDER,
        };
        if is_full_width && let Some(basis) = parent.width {
            let own_ratio = height / width.max(1.0);
            width = basis;
            height = basis * ratio.unwrap_or(own_ratio);
        } else if own_width.is_none()
            && let Some(basis) = parent.width
            && width > basis
        {
            // `img { max-width: 100% }` is on nearly every page.
            height *= basis / width;
            width = basis;
        }
        let (width, height) = (width.clamp(1.0, MAX_SIZE), height.clamp(1.0, MAX_SIZE));
        let name = el
            .attr("alt")
            .map(str::trim)
            .filter(|alt| !alt.is_empty())
            .map(|alt| alt.chars().take(40).collect::<String>())
            .unwrap_or_else(|| "Image".to_owned());
        let mut props = NodeProps { name: Some(name), width: Some(Dimension::Fixed(width)), height: Some(Dimension::Fixed(height)), ..NodeProps::default() };
        self.paint(&mut props, style, Some(width), Some(height));
        // An image has no fill of its own; its radius, stroke and effects are what carries over.
        props.fill = None;
        props.fills = None;
        match found {
            Some(image) => {
                props.asset = Some(image.asset);
                Some(self.spec(NodeType::Image, props))
            }
            None => {
                self.warn(format!("image `{}` was not loaded; a grey rectangle stands in", short(&source)));
                props.fill = Some(color_value(PLACEHOLDER_FILL));
                Some(self.spec(NodeType::Rect, props))
            }
        }
    }

    /// `<video>`, `<canvas>`, `<iframe>`, `<audio>` and friends: a grey rectangle of their size.
    fn placeholder(&mut self, el: &Element, style: &Style, _parent: Parent) -> Option<NodeSpec> {
        let attribute = |name: &str| el.attr(name).and_then(|value| value.trim().parse::<f32>().ok()).filter(|value| *value >= 1.0);
        let width = style.width.and_then(|length| length.resolve(None)).or_else(|| attribute("width")).unwrap_or(DEFAULT_PLACEHOLDER.0);
        let height = style.height.and_then(|length| length.resolve(None)).or_else(|| attribute("height")).unwrap_or(DEFAULT_PLACEHOLDER.1);
        let kind = match el.tag.as_str() {
            "video" => "Video",
            "canvas" => "Canvas",
            "iframe" => "Embed",
            "audio" => "Audio",
            _ => "Object",
        };
        self.warn(format!("<{}> is not imported; a grey rectangle stands in", el.tag));
        let mut props = NodeProps {
            name: Some(kind.to_owned()),
            width: Some(Dimension::Fixed(width.clamp(1.0, MAX_SIZE))),
            height: Some(Dimension::Fixed(height.clamp(1.0, MAX_SIZE))),
            fill: Some(color_value(PLACEHOLDER_FILL)),
            ..NodeProps::default()
        };
        self.radius(&mut props, style, Some(width), Some(height));
        Some(self.spec(NodeType::Rect, props))
    }

    /// `<input>`, `<textarea>` and `<select>`: a box with the value, placeholder or chosen option as its text.
    fn form_control(&mut self, el: &Element, style: &Style, parent: Parent) -> Option<NodeSpec> {
        let kind = el.attr("type").unwrap_or("text").to_ascii_lowercase();
        if kind == "hidden" {
            return None;
        }
        let words = match el.tag.as_str() {
            "select" => {
                let mut chosen = None;
                el.descendants(&mut |option| {
                    let is_selected = option.attr("selected").is_some();
                    if option.tag == "option" && (is_selected || chosen.is_none()) {
                        chosen = Some(option.text_content().trim().to_owned());
                    }
                });
                chosen
            }
            "textarea" => Some(el.text_content().trim().to_owned()).filter(|text| !text.is_empty()),
            _ => el.attr("value").map(str::to_owned),
        };
        let shown = words.clone().or_else(|| el.attr("placeholder").map(str::to_owned)).unwrap_or_default();
        let is_hint = words.is_none_or(|text| text.is_empty());
        let mut frame_style = style.clone();
        if matches!(kind.as_str(), "checkbox" | "radio") {
            frame_style.width = frame_style.width.or(Some(Length::pixels(16.0)));
            frame_style.height = frame_style.height.or(Some(Length::pixels(16.0)));
            frame_style.is_round = frame_style.is_round || kind == "radio";
        }
        let mut frame = self.frame(el, &frame_style, parent, ContainerKind::Block, 0.0, None);
        if frame.props.width == Some(hug_dimension()) && el.tag != "select" {
            frame.props.width = Some(Dimension::Fixed(160.0));
        }
        if !shown.trim().is_empty() && !matches!(kind.as_str(), "checkbox" | "radio") {
            let mut text_style = style.clone();
            if is_hint {
                text_style.color = HINT_COLOR;
            }
            let pieces = vec![Piece::text(&shown, &text_style, None, false)];
            let text = self.text_node(&pieces, &text_style, fill_dimension(), hug_dimension());
            frame.children.push(text);
        }
        Some(frame)
    }

    /// An inline `<svg>`: its layers, in a frame of its CSS size.
    fn svg(&mut self, el: &Element, style: &Style, parent: Parent) -> Option<NodeSpec> {
        self.svg_count += 1;
        let prefix = format!("svg{}_", self.svg_count);
        let attribute = |name: &str| el.attr(name).and_then(|value| value.trim().trim_end_matches("px").parse::<f32>().ok()).filter(|value| *value >= 1.0);
        let width = style.width.and_then(|length| length.resolve(parent.width)).or_else(|| attribute("width"));
        let height = style.height.and_then(|length| length.resolve(None)).or_else(|| attribute("height"));
        let options = super::SvgOptions {
            width,
            height,
            current_color: style.color,
            key_prefix: prefix,
            name: None,
        };
        let converted = match super::svg::convert(&el.to_markup(), &options) {
            Ok(converted) => converted,
            Err(error) => {
                self.warn(format!("an inline <svg> was left out: {}", error.0));
                return None;
            }
        };
        for warning in converted.warnings {
            self.warn(warning);
        }
        self.count += count_nodes(&converted.tree.root);
        self.paths.extend(converted.tree.paths);
        let mut root = converted.tree.root;
        // The CSS box decides the size the parent sees; the drawing was scaled to it.
        let (own_width, own_height) = (root.props.width, root.props.height);
        let (css_width, css_height) = self.sizes(style, parent, false);
        root.props.width = Some(if style.width.is_some() { css_width } else { own_width.unwrap_or(css_width) });
        root.props.height = Some(if style.height.is_some() { css_height } else { own_height.unwrap_or(css_height) });
        root.props.name = Some("SVG".to_owned());
        Some(root)
    }
}

/// Which auto layout a frame gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ContainerKind {
    /// Vertical, children stacked.
    Block,
    /// Inline boxes that flow and wrap.
    Wrap,
    Row,
    Column,
    Grid,
}

/// What a block's children are, in order.
enum Item<'d> {
    /// Text and inline elements between boxes.
    Inline(Vec<Piece>),
    /// An inline box of its own: an image, a button, an `inline-block`.
    Atomic(&'d Element, Style, Rc<Variables>),
    Block(&'d Element, Style, Rc<Variables>),
}

/// A gradient fill; one whose stops are all the same colour is a solid fill.
fn gradient_fill(kind: &FillKind) -> Fill {
    if let Some(stops) = kind.stops()
        && let Some(first) = stops.first()
        && stops.iter().all(|stop| stop.color == first.color)
    {
        return Fill::solid(first.color);
    }
    Fill { kind: kind.clone(), opacity: 1.0, is_visible: true }
}

/// The layer's name: its `id`, else its first class, else its tag, as words.
fn layer_name(el: &Element) -> String {
    let source = el
        .attr("id")
        .filter(|id| !id.trim().is_empty())
        .or_else(|| el.attr("class").and_then(|classes| classes.split_whitespace().next()))
        .unwrap_or(el.tag.as_str());
    let words = source.replace(['-', '_'], " ");
    let mut characters = words.trim().chars();
    let name: String = match characters.next() {
        Some(first) => first.to_uppercase().chain(characters).take(40).collect(),
        None => "Frame".to_owned(),
    };
    if name.is_empty() { "Frame".to_owned() } else { name }
}

/// A URL for a message: its first 60 characters.
fn short(url: &str) -> String {
    let cut: String = url.chars().take(60).collect();
    if cut.len() < url.len() { format!("{cut}…") } else { cut }
}

/// The words of a run as plain text, or as rich text when something in it is marked differently from the layer.
fn text_content(pieces: &[Piece], base: &PieceStyle) -> (Option<String>, Option<String>) {
    let mut lines: Vec<Vec<Span>> = vec![Vec::new()];
    let mut has_marks = false;
    for piece in pieces {
        if piece.is_break {
            lines.push(Vec::new());
            continue;
        }
        let text = apply_transform(&piece.text, piece.style.transform);
        let mut segments = text.split('\n');
        if let Some(first) = segments.next() {
            push_span(&mut lines, first, piece, base, &mut has_marks);
        }
        for segment in segments {
            lines.push(Vec::new());
            push_span(&mut lines, segment, piece, base, &mut has_marks);
        }
    }
    if !has_marks {
        let plain: Vec<String> = lines.iter().map(|spans| spans.iter().map(Span::display_text).collect::<String>()).collect();
        return (Some(plain.join("\n")), None);
    }
    let blocks = lines
        .into_iter()
        .map(|content| Block::new(BlockKind::Paragraph { size: TextSize::Body, content }))
        .collect();
    (None, Some(RichText { blocks }.to_markdown()))
}

fn push_span(lines: &mut [Vec<Span>], text: &str, piece: &Piece, base: &PieceStyle, has_marks: &mut bool) {
    if text.is_empty() {
        return;
    }
    let mut style = SpanStyle::default();
    let own = &piece.style;
    if own.weight != base.weight {
        if own.weight == crate::richtext::BOLD_FONT_WEIGHT {
            style.is_bold = true;
        } else {
            style.font_weight = Some(own.weight);
        }
    }
    style.is_italic = own.is_italic && !base.is_italic;
    style.is_underlined = own.is_underlined && !base.is_underlined && piece.link.is_none();
    style.is_struck = own.is_struck && !base.is_struck;
    if own.color != base.color {
        style.color = Some(crate::color::ColorRef::Custom { rgba: own.color });
    }
    if (own.size - base.size).abs() >= 0.5 {
        style.font_size = Some(own.size.round().clamp(f32::from(crate::richtext::MIN_SPAN_FONT_SIZE), f32::from(crate::richtext::MAX_SPAN_FONT_SIZE)) as u16);
    }
    if let Some(url) = &piece.link {
        style.link = Some(crate::richtext::LinkTarget::Url { url: url.clone() });
    }
    let is_marked = style != SpanStyle::default() || piece.is_code;
    *has_marks |= is_marked;
    let content = if piece.is_code { SpanContent::Code(text.to_owned()) } else { SpanContent::Text(text.to_owned()) };
    if let Some(line) = lines.last_mut() {
        line.push(Span { content, style });
    }
}

fn apply_transform(text: &str, transform: TextTransform) -> String {
    match transform {
        TextTransform::None => text.to_owned(),
        TextTransform::Upper => text.to_uppercase(),
        TextTransform::Lower => text.to_lowercase(),
        TextTransform::Capitalize => {
            let mut out = String::with_capacity(text.len());
            let mut at_word_start = true;
            for character in text.chars() {
                if at_word_start && character.is_alphabetic() {
                    out.extend(character.to_uppercase());
                } else {
                    out.push(character);
                }
                at_word_start = character.is_whitespace();
            }
            out
        }
    }
}

/// How many nodes a tree has, itself included.
/// Keeps at most `budget` layers of `spec` (itself first, then its children in order). Returns whether any was cut.
fn cut_to(spec: &mut NodeSpec, budget: &mut usize) -> bool {
    *budget = budget.saturating_sub(1);
    let mut was_cut = false;
    let mut kept = 0;
    for child in &mut spec.children {
        if *budget == 0 {
            was_cut = true;
            break;
        }
        was_cut |= cut_to(child, budget);
        kept += 1;
    }
    was_cut |= kept < spec.children.len();
    spec.children.truncate(kept);
    was_cut
}

fn count_nodes(spec: &NodeSpec) -> usize {
    1 + spec.children.iter().map(count_nodes).sum::<usize>()
}

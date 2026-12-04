//! The cascade of the web import (I7.4): which declarations apply to an element (a small user-agent sheet, the
//! page's style sheets, then the `style` attribute), and the [`Style`] they make, with the inherited properties
//! carried down from the parent. Custom properties (`--brand`) inherit and `var()` is substituted.
//!
//! Only what a design can show is read: box, flex, grid, paint (backgrounds, borders, radius, shadows, blur) and
//! text. Everything else is ignored.

use super::css::{self, Declaration, INLINE_SPECIFICITY, Rule, Stylesheet, split_top_level, split_words};
use super::html::Element;
use super::values::{self, Length, ParsedShadow, Units};
use crate::design_tree::spec::{Justify, TrackValue};
use crate::model::Rgba;
use crate::paint::{FillKind, ImageFit};
use crate::typography::TextAlign;
use std::collections::HashMap;
use std::rc::Rc;

/// The browser's own rules, under the page's: which elements are blocks, headings' sizes, link colour…
const USER_AGENT_CSS: &str = "
html, body, div, section, article, aside, header, footer, main, nav, form, fieldset, figure, figcaption, details,
summary, address, blockquote, pre, p, ul, ol, li, dl, dt, dd, h1, h2, h3, h4, h5, h6, hr, legend, menu, center { display: block }
head, script, style, title, meta, link, base, template, noscript, area, datalist, param, source, track, dialog { display: none }
img, svg, button, input, select, textarea, video, canvas, iframe, object, embed, audio { display: inline-block }
table { display: flex; flex-direction: column }
thead, tbody, tfoot { display: block }
tr { display: flex }
td, th { display: block; flex: 1 1 0 }
body { margin: 8px }
p, ul, ol, dl, pre { margin: 16px 0 }
blockquote { margin: 16px 40px }
ul, ol { padding-left: 40px }
h1 { font-size: 2em; font-weight: 700; margin: 0.67em 0 }
h2 { font-size: 1.5em; font-weight: 700; margin: 0.83em 0 }
h3 { font-size: 1.17em; font-weight: 700; margin: 1em 0 }
h4 { font-weight: 700; margin: 1.33em 0 }
h5 { font-size: 0.83em; font-weight: 700; margin: 1.67em 0 }
h6 { font-size: 0.67em; font-weight: 700; margin: 2.33em 0 }
a { color: #0000ee; text-decoration: underline }
b, strong, th { font-weight: 700 }
i, em, cite, dfn, var { font-style: italic }
code, kbd, samp, pre, tt { font-family: monospace }
small, sub, sup { font-size: 0.83em }
u, ins { text-decoration: underline }
s, strike, del { text-decoration: line-through }
pre { white-space: pre }
center { text-align: center }
hr { height: 1px; background: #cccccc; margin: 8px 0 }
button { border: 1px solid #767676; padding: 1px 6px; background: #efefef; border-radius: 3px; text-align: center }
input, textarea, select { border: 1px solid #767676; padding: 2px 4px; background: #ffffff }
";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Display {
    None,
    Block,
    Inline,
    InlineBlock,
    Flex,
    InlineFlex,
    Grid,
    InlineGrid,
}

impl Display {
    pub fn is_flex(self) -> bool {
        matches!(self, Display::Flex | Display::InlineFlex)
    }

    pub fn is_grid(self) -> bool {
        matches!(self, Display::Grid | Display::InlineGrid)
    }

    /// Whether the box shrinks to its content instead of filling the line.
    pub fn is_inline_level(self) -> bool {
        matches!(self, Display::Inline | Display::InlineBlock | Display::InlineFlex | Display::InlineGrid)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ItemAlign {
    Stretch,
    Start,
    Center,
    End,
    Baseline,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TextTransform {
    None,
    Upper,
    Lower,
    Capitalize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WhiteSpace {
    Normal,
    NoWrap,
    Pre,
    PreWrap,
}

impl WhiteSpace {
    pub fn keeps_lines(self) -> bool {
        matches!(self, WhiteSpace::Pre | WhiteSpace::PreWrap)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum LineHeight {
    Normal,
    Ratio(f32),
    Px(f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Margin {
    Px(f32),
    Auto,
}

impl Margin {
    pub fn px(self) -> f32 {
        match self {
            Margin::Px(px) => px,
            Margin::Auto => 0.0,
        }
    }
}

/// One side of a border. `color` of `None` is `currentcolor`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Border {
    width: f32,
    pub color: Option<Rgba>,
    is_visible: bool,
}

impl Border {
    /// CSS's initial border: medium, no style (so nothing is drawn).
    const INITIAL: Border = Border { width: 3.0, color: None, is_visible: false };

    pub fn width(&self) -> f32 {
        if self.is_visible { self.width } else { 0.0 }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum BackgroundLayer {
    Gradient(FillKind),
    Image(String),
}

/// A grid child's place along one axis: a first line (from 0) and how many tracks it covers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct GridPlace {
    pub start: Option<u16>,
    pub span: u16,
}

impl Default for GridPlace {
    fn default() -> Self {
        GridPlace { start: None, span: 1 }
    }
}

/// An element's computed style, reduced to what the import uses.
#[derive(Clone, Debug)]
pub(super) struct Style {
    // Not inherited.
    pub display: Display,
    pub is_absolute: bool,
    pub is_column: bool,
    pub is_reversed: bool,
    pub wraps: bool,
    pub justify: Justify,
    pub align_items: ItemAlign,
    pub align_self: Option<ItemAlign>,
    pub column_gap: f32,
    pub row_gap: f32,
    pub flex_grow: f32,
    pub flex_shrink: f32,
    pub flex_basis: Option<Length>,
    pub width: Option<Length>,
    pub height: Option<Length>,
    pub min_width: Option<Length>,
    pub max_width: Option<Length>,
    pub margin: [Margin; 4],
    pub padding: [f32; 4],
    pub inset: [Option<f32>; 4],
    pub background: Rgba,
    /// Top layer first, as CSS lists them.
    pub layers: Vec<BackgroundLayer>,
    pub image_fit: ImageFit,
    pub border: [Border; 4],
    pub radius: [f32; 4],
    /// `border-radius: 50%`: a pill or a circle, whatever the box turns out to be.
    pub is_round: bool,
    pub shadows: Vec<ParsedShadow>,
    pub blur: f32,
    pub backdrop_blur: f32,
    pub opacity: f32,
    pub clips: bool,
    pub is_invisible: bool,
    pub columns: Option<Vec<TrackValue>>,
    pub rows: Option<Vec<TrackValue>>,
    /// `grid-template-*` was there but couldn't be read (`repeat(auto-fill, …)`).
    pub has_unreadable_grid: bool,
    pub grid_column: GridPlace,
    pub grid_row: GridPlace,
    pub has_list_marker: bool,
    // Inherited.
    pub color: Rgba,
    pub font_family: Option<String>,
    pub font_size: f32,
    pub font_weight: u16,
    pub is_italic: bool,
    pub line_height: LineHeight,
    pub letter_spacing: f32,
    pub text_align: TextAlign,
    pub text_transform: TextTransform,
    pub white_space: WhiteSpace,
    pub is_underlined: bool,
    pub is_struck: bool,
}

impl Style {
    /// The style of the document: black 16 px text, nothing else.
    pub fn initial() -> Style {
        Style {
            display: Display::Inline,
            is_absolute: false,
            is_column: false,
            is_reversed: false,
            wraps: false,
            justify: Justify::Start,
            align_items: ItemAlign::Stretch,
            align_self: None,
            column_gap: 0.0,
            row_gap: 0.0,
            flex_grow: 0.0,
            flex_shrink: 1.0,
            flex_basis: None,
            width: None,
            height: None,
            min_width: None,
            max_width: None,
            margin: [Margin::Px(0.0); 4],
            padding: [0.0; 4],
            inset: [None; 4],
            background: Rgba::TRANSPARENT,
            layers: Vec::new(),
            image_fit: ImageFit::Fill,
            border: [Border::INITIAL; 4],
            radius: [0.0; 4],
            is_round: false,
            shadows: Vec::new(),
            blur: 0.0,
            backdrop_blur: 0.0,
            opacity: 1.0,
            clips: false,
            is_invisible: false,
            columns: None,
            rows: None,
            has_unreadable_grid: false,
            grid_column: GridPlace::default(),
            grid_row: GridPlace::default(),
            has_list_marker: true,
            color: Rgba::rgb(0, 0, 0),
            font_family: None,
            font_size: values::ROOT_FONT_SIZE,
            font_weight: 400,
            is_italic: false,
            line_height: LineHeight::Normal,
            letter_spacing: 0.0,
            text_align: TextAlign::Left,
            text_transform: TextTransform::None,
            white_space: WhiteSpace::Normal,
            is_underlined: false,
            is_struck: false,
        }
    }

    /// A child's starting point: the parent's inherited properties, the rest initial.
    fn inherit(parent: &Style) -> Style {
        Style {
            color: parent.color,
            font_family: parent.font_family.clone(),
            font_size: parent.font_size,
            font_weight: parent.font_weight,
            is_italic: parent.is_italic,
            line_height: parent.line_height,
            letter_spacing: parent.letter_spacing,
            text_align: parent.text_align,
            text_transform: parent.text_transform,
            white_space: parent.white_space,
            is_invisible: parent.is_invisible,
            has_list_marker: parent.has_list_marker,
            ..Style::initial()
        }
    }

    pub fn units(&self) -> Units {
        Units { font_size: self.font_size }
    }

    /// Whether the element has anything of its own to paint or space: a background, a border, a shadow, padding.
    pub fn has_box(&self) -> bool {
        self.background.0[3] > 0
            || !self.layers.is_empty()
            || self.border.iter().any(|side| side.width() > 0.0)
            || !self.shadows.is_empty()
            || self.padding.iter().any(|side| *side > 0.0)
            || self.blur > 0.0
            || self.backdrop_blur > 0.0
    }
}

/// Custom properties by name (with their `--`), shared down the tree until an element sets one.
pub(super) type Variables = HashMap<String, String>;

/// The rules of the user-agent sheet and the page's sheets, in cascade order.
pub(super) struct Cascade {
    rules: Vec<Rule>,
    /// Rules the page's sheets had that were left out (pseudo-classes, `@media`…).
    pub skipped: usize,
}

impl Cascade {
    pub fn new(page_sheets: &[Stylesheet]) -> Cascade {
        let user_agent = css::parse_stylesheet(USER_AGENT_CSS);
        let mut rules = user_agent.rules;
        let mut skipped = 0;
        for sheet in page_sheets {
            rules.extend(sheet.rules.iter().cloned());
            skipped += sheet.skipped;
        }
        Cascade { rules, skipped }
    }

    /// The style of `element` given its ancestors' (`ancestors`, parent last), its parent's style and variables.
    pub fn style_of(
        &self,
        element: &Element,
        ancestors: &[&Element],
        parent: &Style,
        parent_variables: &Rc<Variables>,
    ) -> (Style, Rc<Variables>) {
        let inline = element.attr("style").map(css::parse_declarations).unwrap_or_default();
        let mut matched: Vec<(bool, u32, usize, &Declaration)> = Vec::new();
        for (order, rule) in self.rules.iter().enumerate() {
            let best = rule
                .selectors
                .iter()
                .filter(|selector| selector.matches(element, ancestors))
                .map(|selector| selector.specificity)
                .max();
            if let Some(specificity) = best {
                for declaration in &rule.declarations {
                    matched.push((declaration.is_important, specificity, order, declaration));
                }
            }
        }
        for declaration in &inline {
            matched.push((declaration.is_important, INLINE_SPECIFICITY, usize::MAX, declaration));
        }
        matched.sort_by_key(|(is_important, specificity, order, _)| (*is_important, *specificity, *order));

        let mut variables = Rc::clone(parent_variables);
        if matched.iter().any(|(_, _, _, declaration)| declaration.name.starts_with("--")) {
            let mut own: Variables = (**parent_variables).clone();
            for (_, _, _, declaration) in &matched {
                if declaration.name.starts_with("--") {
                    own.insert(declaration.name.clone(), declaration.value.clone());
                }
            }
            variables = Rc::new(own);
        }

        let mut style = Style::inherit(parent);
        let lookup = |name: &str| variables.get(name).cloned();
        for phase in [Phase::Early, Phase::Late] {
            for (_, _, _, declaration) in &matched {
                if declaration.name.starts_with("--") {
                    continue;
                }
                let value = values::substitute_variables(&declaration.value, &lookup);
                let value = value.trim();
                let is_keyword = ["inherit", "initial", "unset", "revert"].iter().any(|word| value.eq_ignore_ascii_case(word));
                if value.is_empty() || is_keyword {
                    continue;
                }
                apply(&mut style, parent, &declaration.name, value, phase);
            }
        }
        if element.tag == "#document" {
            // A fragment without a `<body>`: its top level is laid out as a block.
            style.display = Display::Block;
        }
        (style, variables)
    }
}

/// `font-size`, `font` and `color` come first, because `em` and `currentcolor` in the other properties depend on them.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Early,
    Late,
}

fn apply(style: &mut Style, parent: &Style, name: &str, value: &str, phase: Phase) {
    if phase == Phase::Early {
        match name {
            "font-size" => {
                if let Some(size) = font_size(value, parent) {
                    style.font_size = size;
                }
            }
            "font" => apply_font(style, parent, value, phase),
            "color" => {
                if let Some(color) = values::color(value, parent.color) {
                    style.color = color;
                }
            }
            _ => {}
        }
        return;
    }
    let units = style.units();
    match name {
        "display" => apply_display(style, value),
        "position" => style.is_absolute = matches!(value.to_ascii_lowercase().as_str(), "absolute" | "fixed"),
        "visibility" => style.is_invisible = matches!(value.to_ascii_lowercase().as_str(), "hidden" | "collapse"),
        "opacity" => {
            let parsed = match value.strip_suffix('%') {
                Some(percent) => values::number(percent).map(|number| number / 100.0),
                None => values::number(value),
            };
            if let Some(opacity) = parsed {
                style.opacity = opacity.clamp(0.0, 1.0);
            }
        }
        "overflow" | "overflow-x" | "overflow-y" => {
            let first = value.split_whitespace().next().unwrap_or("");
            match first.to_ascii_lowercase().as_str() {
                "hidden" | "clip" | "auto" | "scroll" => style.clips = true,
                "visible" => style.clips = false,
                _ => {}
            }
        }
        "flex-direction" => apply_direction(style, value),
        "flex-wrap" => style.wraps = value.to_ascii_lowercase().starts_with("wrap"),
        "flex-flow" => {
            for word in value.split_whitespace() {
                apply_direction(style, word);
                if word.to_ascii_lowercase().starts_with("wrap") {
                    style.wraps = true;
                } else if word.eq_ignore_ascii_case("nowrap") {
                    style.wraps = false;
                }
            }
        }
        "justify-content" => {
            if let Some(justify) = justify_of(value) {
                style.justify = justify;
            }
        }
        "align-items" => {
            if let Some(align) = align_of(value) {
                style.align_items = align;
            }
        }
        "align-self" => style.align_self = align_of(value),
        "gap" | "grid-gap" => {
            let words = split_words(value);
            let first = words.first().and_then(|word| pixels(word, units));
            let second = words.get(1).and_then(|word| pixels(word, units)).or(first);
            if let (Some(row), Some(column)) = (first, second) {
                style.row_gap = row;
                style.column_gap = column;
            }
        }
        "row-gap" | "grid-row-gap" => style.row_gap = pixels(value, units).unwrap_or(style.row_gap),
        "column-gap" | "grid-column-gap" => style.column_gap = pixels(value, units).unwrap_or(style.column_gap),
        "flex" => apply_flex(style, value, units),
        "flex-grow" => style.flex_grow = values::number(value).unwrap_or(style.flex_grow).max(0.0),
        "flex-shrink" => style.flex_shrink = values::number(value).unwrap_or(style.flex_shrink).max(0.0),
        "flex-basis" => style.flex_basis = values::length(value, units),
        "width" => style.width = values::length(value, units),
        "height" => style.height = values::length(value, units),
        "min-width" => style.min_width = values::length(value, units),
        "max-width" => style.max_width = values::length(value, units),
        "margin" => {
            if let Some(sides) = expand_four(&split_words(value)) {
                for (slot, word) in style.margin.iter_mut().zip(sides) {
                    *slot = margin_of(word, units);
                }
            }
        }
        "margin-top" => style.margin[0] = margin_of(value, units),
        "margin-right" => style.margin[1] = margin_of(value, units),
        "margin-bottom" => style.margin[2] = margin_of(value, units),
        "margin-left" => style.margin[3] = margin_of(value, units),
        "margin-inline" | "margin-block" => {
            let words = split_words(value);
            if let Some([start, _, end, _]) = expand_four(&words) {
                let (first, second) = if name == "margin-inline" { (3, 1) } else { (0, 2) };
                style.margin[first] = margin_of(start, units);
                style.margin[second] = margin_of(end, units);
            }
        }
        "padding" => {
            if let Some(sides) = expand_four(&split_words(value)) {
                for (slot, word) in style.padding.iter_mut().zip(sides) {
                    *slot = pixels(word, units).unwrap_or(0.0).max(0.0);
                }
            }
        }
        "padding-top" => style.padding[0] = pixels(value, units).unwrap_or(0.0).max(0.0),
        "padding-right" => style.padding[1] = pixels(value, units).unwrap_or(0.0).max(0.0),
        "padding-bottom" => style.padding[2] = pixels(value, units).unwrap_or(0.0).max(0.0),
        "padding-left" => style.padding[3] = pixels(value, units).unwrap_or(0.0).max(0.0),
        "padding-inline" | "padding-block" => {
            let words = split_words(value);
            if let Some([start, _, end, _]) = expand_four(&words) {
                let (first, second) = if name == "padding-inline" { (3, 1) } else { (0, 2) };
                style.padding[first] = pixels(start, units).unwrap_or(0.0).max(0.0);
                style.padding[second] = pixels(end, units).unwrap_or(0.0).max(0.0);
            }
        }
        "top" => style.inset[0] = pixels(value, units),
        "right" => style.inset[1] = pixels(value, units),
        "bottom" => style.inset[2] = pixels(value, units),
        "left" => style.inset[3] = pixels(value, units),
        "inset" => {
            if let Some(sides) = expand_four(&split_words(value)) {
                for (slot, word) in style.inset.iter_mut().zip(sides) {
                    *slot = pixels(word, units);
                }
            }
        }
        "background" => apply_background(style, value),
        "background-color" => {
            if let Some(color) = values::color(value, style.color) {
                style.background = color;
            }
        }
        "background-image" => style.layers = background_layers(value, style.color),
        "background-size" => {
            let lower = value.to_ascii_lowercase();
            if lower.contains("contain") {
                style.image_fit = ImageFit::Fit;
            } else if lower.contains("cover") {
                style.image_fit = ImageFit::Fill;
            }
        }
        "border" => apply_border(style, [0, 1, 2, 3], value, units),
        "border-top" => apply_border(style, [0, 0, 0, 0], value, units),
        "border-right" => apply_border(style, [1, 1, 1, 1], value, units),
        "border-bottom" => apply_border(style, [2, 2, 2, 2], value, units),
        "border-left" => apply_border(style, [3, 3, 3, 3], value, units),
        "border-width" | "border-style" | "border-color" => {
            if let Some(sides) = expand_four(&split_words(value)) {
                for (index, word) in sides.into_iter().enumerate() {
                    let side = &mut style.border[index];
                    match name {
                        "border-width" => side.width = values::border_width(word, units).unwrap_or(side.width),
                        "border-style" => side.is_visible = !matches!(word.to_ascii_lowercase().as_str(), "none" | "hidden"),
                        _ => side.color = values::color(word, style.color).filter(|_| !word.eq_ignore_ascii_case("currentcolor")),
                    }
                }
            }
        }
        "border-top-width" | "border-right-width" | "border-bottom-width" | "border-left-width" => {
            if let Some(width) = values::border_width(value, units) {
                style.border[side_index(name)].width = width;
            }
        }
        "border-top-style" | "border-right-style" | "border-bottom-style" | "border-left-style" => {
            style.border[side_index(name)].is_visible = !matches!(value.to_ascii_lowercase().as_str(), "none" | "hidden");
        }
        "border-top-color" | "border-right-color" | "border-bottom-color" | "border-left-color" => {
            style.border[side_index(name)].color =
                values::color(value, style.color).filter(|_| !value.eq_ignore_ascii_case("currentcolor"));
        }
        "border-radius" => apply_radius(style, value, units),
        "border-top-left-radius" => style.radius[0] = corner(value, units, style.radius[0]),
        "border-top-right-radius" => style.radius[1] = corner(value, units, style.radius[1]),
        "border-bottom-right-radius" => style.radius[2] = corner(value, units, style.radius[2]),
        "border-bottom-left-radius" => style.radius[3] = corner(value, units, style.radius[3]),
        "box-shadow" => style.shadows = values::shadows(value, units, style.color),
        "filter" => style.blur = blur_of(value, units),
        "backdrop-filter" | "-webkit-backdrop-filter" => style.backdrop_blur = blur_of(value, units),
        "grid-template-columns" => apply_tracks(style, value, units, true),
        "grid-template-rows" => apply_tracks(style, value, units, false),
        "grid-column" => style.grid_column = grid_place(value),
        "grid-row" => style.grid_row = grid_place(value),
        "list-style" | "list-style-type" => style.has_list_marker = !value.to_ascii_lowercase().starts_with("none"),
        "color" => {}
        "font-family" => style.font_family = values::font_family(value),
        "font-weight" => style.font_weight = values::font_weight(value, parent.font_weight).unwrap_or(style.font_weight),
        "font-style" => style.is_italic = matches!(value.to_ascii_lowercase().as_str(), "italic" | "oblique"),
        "font" => apply_font(style, parent, value, phase),
        "line-height" => apply_line_height(style, value, units),
        "letter-spacing" => {
            style.letter_spacing =
                if value.eq_ignore_ascii_case("normal") { 0.0 } else { pixels(value, units).unwrap_or(style.letter_spacing) };
        }
        "text-align" => {
            style.text_align = match value.to_ascii_lowercase().as_str() {
                "center" => TextAlign::Center,
                "right" | "end" => TextAlign::Right,
                "justify" => TextAlign::Justify,
                "left" | "start" => TextAlign::Left,
                _ => style.text_align,
            }
        }
        "text-transform" => {
            style.text_transform = match value.to_ascii_lowercase().as_str() {
                "uppercase" => TextTransform::Upper,
                "lowercase" => TextTransform::Lower,
                "capitalize" => TextTransform::Capitalize,
                _ => TextTransform::None,
            }
        }
        "white-space" => {
            style.white_space = match value.to_ascii_lowercase().as_str() {
                "nowrap" => WhiteSpace::NoWrap,
                "pre" => WhiteSpace::Pre,
                "pre-wrap" | "pre-line" | "break-spaces" => WhiteSpace::PreWrap,
                _ => WhiteSpace::Normal,
            }
        }
        "text-decoration" | "text-decoration-line" => {
            let lower = value.to_ascii_lowercase();
            style.is_underlined = lower.contains("underline");
            style.is_struck = lower.contains("line-through");
        }
        _ => {}
    }
}

/// `12px` as 12 (a percentage has no meaning outside a layout, so it is `None`).
fn pixels(text: &str, units: Units) -> Option<f32> {
    values::length(text, units).and_then(|length| length.resolve(None))
}

fn margin_of(text: &str, units: Units) -> Margin {
    if text.trim().eq_ignore_ascii_case("auto") {
        return Margin::Auto;
    }
    Margin::Px(pixels(text, units).unwrap_or(0.0))
}

/// The four sides from one to four values, as CSS does.
fn expand_four<'a>(words: &[&'a str]) -> Option<[&'a str; 4]> {
    match words {
        [all] => Some([all, all, all, all]),
        [vertical, horizontal] => Some([vertical, horizontal, vertical, horizontal]),
        [top, horizontal, bottom] => Some([top, horizontal, bottom, horizontal]),
        [top, right, bottom, left] => Some([top, right, bottom, left]),
        _ => None,
    }
}

fn side_index(name: &str) -> usize {
    if name.contains("top") {
        0
    } else if name.contains("right") {
        1
    } else if name.contains("bottom") {
        2
    } else {
        3
    }
}

fn apply_display(style: &mut Style, value: &str) {
    let lower = value.to_ascii_lowercase();
    let first = lower.split_whitespace().next().unwrap_or("");
    style.display = match first {
        "none" => Display::None,
        "block" | "list-item" | "flow-root" | "table-cell" | "table-row-group" | "table-header-group" => Display::Block,
        "inline" => Display::Inline,
        "inline-block" | "inline-table" => Display::InlineBlock,
        "flex" => Display::Flex,
        "inline-flex" => Display::InlineFlex,
        "grid" => Display::Grid,
        "inline-grid" => Display::InlineGrid,
        "table" => Display::Flex,
        "table-row" => Display::Flex,
        // `contents` has no box: its children are laid out in the parent. A block is the nearest thing.
        "contents" => Display::Block,
        _ => style.display,
    };
    if first == "table" {
        style.is_column = true;
    }
}

fn apply_direction(style: &mut Style, value: &str) {
    match value.to_ascii_lowercase().as_str() {
        "row" => (style.is_column, style.is_reversed) = (false, false),
        "row-reverse" => (style.is_column, style.is_reversed) = (false, true),
        "column" => (style.is_column, style.is_reversed) = (true, false),
        "column-reverse" => (style.is_column, style.is_reversed) = (true, true),
        _ => {}
    }
}

fn justify_of(value: &str) -> Option<Justify> {
    Some(match value.to_ascii_lowercase().as_str() {
        "flex-start" | "start" | "left" | "normal" | "stretch" | "self-start" => Justify::Start,
        "center" => Justify::Center,
        "flex-end" | "end" | "right" | "self-end" => Justify::End,
        "space-between" => Justify::SpaceBetween,
        "space-around" => Justify::SpaceAround,
        "space-evenly" => Justify::SpaceEvenly,
        _ => return None,
    })
}

fn align_of(value: &str) -> Option<ItemAlign> {
    Some(match value.to_ascii_lowercase().as_str() {
        "normal" | "stretch" => ItemAlign::Stretch,
        "flex-start" | "start" | "self-start" => ItemAlign::Start,
        "center" => ItemAlign::Center,
        "flex-end" | "end" | "self-end" => ItemAlign::End,
        "baseline" | "first baseline" => ItemAlign::Baseline,
        _ => return None,
    })
}

fn apply_flex(style: &mut Style, value: &str, units: Units) {
    let lower = value.to_ascii_lowercase();
    match lower.as_str() {
        "none" => {
            (style.flex_grow, style.flex_shrink, style.flex_basis) = (0.0, 0.0, None);
            return;
        }
        "auto" => {
            (style.flex_grow, style.flex_shrink, style.flex_basis) = (1.0, 1.0, None);
            return;
        }
        _ => {}
    }
    let words = split_words(&lower);
    let mut numbers = Vec::new();
    let mut basis = None;
    for word in &words {
        match values::number(word) {
            Some(number) => numbers.push(number),
            None => basis = values::length(word, units),
        }
    }
    style.flex_grow = numbers.first().copied().unwrap_or(1.0).max(0.0);
    style.flex_shrink = numbers.get(1).copied().unwrap_or(1.0).max(0.0);
    // `flex: 1` means a basis of 0, `flex: 2 2 auto` leaves it unset.
    style.flex_basis = match (basis, numbers.len()) {
        (Some(found), _) => Some(found),
        (None, 1) => Some(Length::ZERO),
        _ => None,
    };
}

fn apply_background(style: &mut Style, value: &str) {
    let parts = split_top_level(value, ',');
    let mut layers = Vec::new();
    let mut color = Rgba::TRANSPARENT;
    let last = parts.len().saturating_sub(1);
    for (index, part) in parts.iter().enumerate() {
        for word in split_words(part) {
            let lower = word.to_ascii_lowercase();
            if lower == "cover" {
                style.image_fit = ImageFit::Fill;
            } else if lower == "contain" {
                style.image_fit = ImageFit::Fit;
            } else if let Some(fill) = layer_of(word, style.color) {
                layers.push(fill);
            } else if index == last
                && let Some(found) = values::color(word, style.color)
            {
                color = found;
            }
        }
    }
    style.background = color;
    style.layers = layers;
}

fn background_layers(value: &str, current: Rgba) -> Vec<BackgroundLayer> {
    split_top_level(value, ',').into_iter().filter_map(|part| layer_of(part.trim(), current)).collect()
}

/// A gradient or `url()` image.
fn layer_of(word: &str, current: Rgba) -> Option<BackgroundLayer> {
    if let Some(inner) = values::function_arguments(word, "url") {
        let url = inner.trim().trim_matches(|c| c == '"' || c == '\'').trim();
        return (!url.is_empty()).then(|| BackgroundLayer::Image(url.to_owned()));
    }
    values::gradient(word, current).map(BackgroundLayer::Gradient)
}

/// `border: 1px solid #ccc` for the sides named by `sides` (indices into `Style::border`).
fn apply_border(style: &mut Style, sides: [usize; 4], value: &str, units: Units) {
    let mut border = Border::INITIAL;
    for word in split_words(value) {
        let lower = word.to_ascii_lowercase();
        if matches!(lower.as_str(), "none" | "hidden") {
            border.is_visible = false;
        } else if matches!(lower.as_str(), "solid" | "dashed" | "dotted" | "double" | "groove" | "ridge" | "inset" | "outset") {
            border.is_visible = true;
        } else if let Some(width) = values::border_width(word, units) {
            border.width = width;
        } else if lower == "currentcolor" {
            border.color = None;
        } else if let Some(color) = values::color(word, style.color) {
            border.color = Some(color);
        }
    }
    for side in sides {
        style.border[side] = border;
    }
}

fn apply_radius(style: &mut Style, value: &str, units: Units) {
    let corners_text = value.split('/').next().unwrap_or(value);
    let words = split_words(corners_text);
    style.is_round = words.iter().any(|word| word.trim() == "50%");
    // The corners go top-left, top-right, bottom-right, bottom-left, like the four sides.
    if let Some(corners) = expand_four(&words) {
        for (slot, word) in style.radius.iter_mut().zip(corners) {
            *slot = pixels(word, units).unwrap_or(0.0).max(0.0);
        }
    }
}

fn corner(value: &str, units: Units, current: f32) -> f32 {
    pixels(value.split_whitespace().next().unwrap_or(""), units).map_or(current, |radius| radius.max(0.0))
}

/// The deviation of `blur(Npx)` in a `filter` value.
fn blur_of(value: &str) -> f32 {
    let units = Units { font_size: values::ROOT_FONT_SIZE };
    for word in split_words(value) {
        if let Some(inner) = values::function_arguments(word, "blur") {
            return pixels(inner, units).unwrap_or(0.0).max(0.0);
        }
    }
    0.0
}

fn apply_tracks(style: &mut Style, value: &str, units: Units, is_columns: bool) {
    let found = values::tracks(value, units, None);
    if found.is_none() && !value.trim().eq_ignore_ascii_case("none") {
        style.has_unreadable_grid = true;
    }
    if is_columns {
        style.columns = found;
    } else {
        style.rows = found;
    }
}

/// `2 / span 3`, `span 2`, `3`.
fn grid_place(value: &str) -> GridPlace {
    let mut parts = value.split('/');
    let first = parts.next().unwrap_or("").trim().to_ascii_lowercase();
    let second = parts.next().map(|part| part.trim().to_ascii_lowercase());
    let line = |text: &str| text.trim().parse::<u16>().ok().filter(|line| *line >= 1);
    let span = |text: &str| text.trim().strip_prefix("span").and_then(|count| count.trim().parse::<u16>().ok());
    let mut place = GridPlace::default();
    match span(&first) {
        Some(count) => place.span = count.max(1),
        None => place.start = line(&first).map(|line| line - 1),
    }
    if let Some(second) = second {
        match (span(&second), line(&second), place.start) {
            (Some(count), _, _) => place.span = count.max(1),
            (None, Some(end), Some(start)) if end > start + 1 => place.span = end - start - 1,
            _ => {}
        }
    }
    place
}

fn font_size(value: &str, parent: &Style) -> Option<f32> {
    let lower = value.trim().to_ascii_lowercase();
    let keyword = match lower.as_str() {
        "xx-small" => Some(9.0),
        "x-small" => Some(10.0),
        "small" => Some(13.0),
        "medium" => Some(16.0),
        "large" => Some(18.0),
        "x-large" => Some(24.0),
        "xx-large" => Some(32.0),
        "smaller" => Some(parent.font_size / 1.2),
        "larger" => Some(parent.font_size * 1.2),
        _ => None,
    };
    if keyword.is_some() {
        return keyword;
    }
    let length = values::length(&lower, Units { font_size: parent.font_size })?;
    length.resolve(Some(parent.font_size)).filter(|size| *size > 0.0)
}

/// `font: italic 700 16px/1.5 "Inter", sans-serif`. In the early phase only the size is read.
fn apply_font(style: &mut Style, parent: &Style, value: &str, phase: Phase) {
    let words = split_words(value);
    let Some(size_at) = words.iter().position(|word| {
        let size_part = word.split('/').next().unwrap_or("");
        font_size(size_part, parent).is_some() && !size_part.chars().all(|c| c.is_ascii_digit()) || size_part.ends_with("px")
    }) else {
        return;
    };
    let (size_text, line_text) = match words[size_at].split_once('/') {
        Some((size, line)) => (size, Some(line)),
        None => (words[size_at], None),
    };
    if phase == Phase::Early {
        if let Some(size) = font_size(size_text, parent) {
            style.font_size = size;
        }
        return;
    }
    for word in &words[..size_at] {
        let lower = word.to_ascii_lowercase();
        if lower == "italic" || lower == "oblique" {
            style.is_italic = true;
        } else if let Some(weight) = values::font_weight(word, parent.font_weight)
            && (lower.chars().all(|c| c.is_ascii_digit()) || lower == "bold" || lower == "bolder" || lower == "lighter")
        {
            style.font_weight = weight;
        }
    }
    let units = style.units();
    if let Some(line) = line_text {
        apply_line_height(style, line, units);
    }
    let family = words[size_at + 1..].join(" ");
    style.font_family = values::font_family(&family);
}

fn apply_line_height(style: &mut Style, value: &str, units: Units) {
    let lower = value.trim().to_ascii_lowercase();
    if lower == "normal" {
        style.line_height = LineHeight::Normal;
    } else if let Some(percent) = lower.strip_suffix('%').and_then(|percent| percent.parse::<f32>().ok()) {
        style.line_height = LineHeight::Ratio(percent / 100.0);
    } else if let Some(ratio) = values::number(&lower) {
        style.line_height = LineHeight::Ratio(ratio);
    } else if let Some(px) = pixels(&lower, units) {
        style.line_height = LineHeight::Px(px);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import_layers::html;

    fn style_of(markup: &str, css: &str, id: &str) -> Style {
        let document = html::parse(markup);
        let sheet = css::parse_stylesheet(css);
        let cascade = Cascade::new(&[sheet]);
        let mut found = None;
        walk(&document.root, &cascade, &Style::initial(), &Rc::new(Variables::new()), &mut Vec::new(), id, &mut found);
        found.expect("element with that id")
    }

    fn walk<'a>(
        element: &'a Element,
        cascade: &Cascade,
        parent: &Style,
        variables: &Rc<Variables>,
        chain: &mut Vec<&'a Element>,
        id: &str,
        found: &mut Option<Style>,
    ) {
        let (style, own) = cascade.style_of(element, chain, parent, variables);
        if element.attr("id") == Some(id) {
            *found = Some(style.clone());
        }
        chain.push(element);
        for child in element.child_elements() {
            walk(child, cascade, &style, &own, chain, id, found);
        }
        chain.pop();
    }

    #[test]
    fn specificity_importance_and_the_style_attribute_decide_the_winner() {
        let style = style_of(
            "<div id=a class=c style='margin: 2px'></div>",
            "div { margin: 1px } .c { margin: 9px; width: 10px !important } #a { width: 20px }",
            "a",
        );
        assert_eq!(style.margin[0], Margin::Px(2.0), "the style attribute beats the sheets");
        assert_eq!(style.width, Some(Length::pixels(10.0)), "!important beats the id");
    }

    #[test]
    fn em_follows_the_font_size_whatever_the_order_and_text_inherits() {
        let style = style_of(
            "<div style='font-size: 20px; color: #112233'><p id=a style='padding: 1em; font-size: 10px'>x</p></div>",
            "",
            "a",
        );
        assert_eq!(style.padding, [10.0; 4]);
        assert_eq!(style.color, Rgba::rgb(0x11, 0x22, 0x33));
    }

    #[test]
    fn custom_properties_inherit_and_substitute() {
        let style = style_of(
            "<html><body><div id=a style='gap: var(--g); background: var(--bg, #fff)'></div></body></html>",
            ":root { --g: 12px }",
            "a",
        );
        assert_eq!(style.row_gap, 12.0);
        assert_eq!(style.background, Rgba::rgb(255, 255, 255));
    }

    #[test]
    fn flex_grid_border_and_background_shorthands_are_read() {
        let style = style_of(
            "<div id=a></div>",
            "div { display: flex; flex-direction: column; justify-content: space-between; gap: 8px 16px; flex: 1 1 0px; \
             border: 1px solid #ccc; border-radius: 4px 8px; background: linear-gradient(red, blue), #eee; \
             box-shadow: inset 0 0 0 2px #000; grid-column: 2 / span 3 }",
            "a",
        );
        assert!(style.display.is_flex() && style.is_column);
        assert_eq!(style.justify, Justify::SpaceBetween);
        assert_eq!((style.row_gap, style.column_gap), (8.0, 16.0));
        assert_eq!(style.flex_grow, 1.0);
        assert_eq!(style.border[2].width(), 1.0);
        assert_eq!(style.radius, [4.0, 8.0, 4.0, 8.0]);
        assert_eq!(style.layers.len(), 1);
        assert_eq!(style.background, Rgba::rgb(0xee, 0xee, 0xee));
        assert!(style.shadows[0].is_inset);
        assert_eq!(style.grid_column, GridPlace { start: Some(1), span: 3 });
    }

    #[test]
    fn the_user_agent_sheet_makes_blocks_headings_and_links() {
        let style = style_of("<h1 id=a>t</h1>", "", "a");
        assert_eq!(style.display, Display::Block);
        assert_eq!((style.font_size, style.font_weight), (32.0, 700));
        let link = style_of("<a id=a href=x>t</a>", "", "a");
        assert!(link.is_underlined);
        assert_eq!(link.color, Rgba::rgb(0, 0, 0xee));
    }

    #[test]
    fn the_font_shorthand_sets_style_weight_size_line_height_and_family() {
        let style = style_of("<p id=a style='font: italic 700 20px/1.5 \"Inter\", sans-serif'>t</p>", "", "a");
        assert!(style.is_italic);
        assert_eq!((style.font_weight, style.font_size), (700, 20.0));
        assert_eq!(style.line_height, LineHeight::Ratio(1.5));
        assert_eq!(style.font_family.as_deref(), Some("Inter"));
    }
}

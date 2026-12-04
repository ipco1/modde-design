//! An SVG as editable Design layers (C12.1): the `<svg>` becomes a frame, `<g>` a group, `<rect>` and `<circle>` /
//! `<ellipse>` rectangle and ellipse layers, `<path>`, `<line>`, `<polyline>` and `<polygon>` path layers with bezier
//! points ([`path`](super::path)), `<text>` a text layer, `<use>` a copy of what it points at.
//!
//! Fills and strokes (colours, `currentColor`, opacity, linear and radial gradients), `opacity`, and `transform` are
//! carried over: a transform is applied to the geometry (a rotated rectangle becomes a path), so layers are never
//! rotated. The file is sanitised first (`crate::svg::sanitize`), then read with the same forgiving reader as the web
//! import, so a `<style>` block with simple selectors works too.
//!
//! What is left out, and said in the warnings: clip paths, masks, filters, patterns, markers, gradient transforms,
//! dashes, embedded images (a grey rectangle stands in), text on a path, per-glyph positions.
//!
//! A path layer has to be made by the caller's `design_apply` with the rest of the tree: it is inserted as a
//! rectangle with a key, and [`LayerTree::paths`] holds the points that replace the rectangle's shape.

use super::css::{self, Declaration, Stylesheet};
use super::html::{self, Element, Node};
use super::path::{self, Matrix, Segment};
use super::values::{self, Units};
use super::{Converted, ImportError, LayerTree, MAX_LAYERS, PathShape, SvgOptions};
use crate::design_tree::spec::{ColorValue, Dimension, NumberValue};
use crate::design_tree::{NodeProps, NodeSpec, NodeType};
use crate::math::{V2, v2};
use crate::model::{Item, PathPoint, Rgba};
use crate::paint::{Fill, FillKind, GradientStop};
use crate::typography::TextAlign;
use std::collections::{BTreeMap, HashMap};

/// Deepest `<use>` inside `<use>`.
const MAX_USE_DEPTH: usize = 6;
/// How far an `href` chain between gradients is followed.
const MAX_GRADIENT_HOPS: usize = 8;
/// The frame's size when the file says none (user units).
const FALLBACK_SIZE: f32 = 100.0;
/// Biggest frame an import makes (world units).
const MAX_FRAME: f32 = 100_000.0;
/// A character's average width as a share of the font size, to place right-aligned and centred text.
// ponytail: an estimate; Design measures the real text once the layer exists.
const AVERAGE_GLYPH_WIDTH: f32 = 0.55;
/// Where the baseline sits below the top of a line, as a share of the font size.
const ASCENT: f32 = 0.8;
/// Presentation attributes (an attribute is the weakest way to set them; `style` and sheets win).
const PRESENTATION: &[&str] = &[
    "fill",
    "fill-opacity",
    "stroke",
    "stroke-width",
    "stroke-opacity",
    "opacity",
    "display",
    "visibility",
    "color",
    "font-family",
    "font-size",
    "font-weight",
    "text-anchor",
    "stop-color",
    "stop-opacity",
];
/// Elements that draw nothing themselves (definitions, metadata) or that the import leaves out.
const NOT_DRAWN: &[&str] = &[
    "defs",
    "style",
    "title",
    "desc",
    "metadata",
    "lineargradient",
    "radialgradient",
    "stop",
    "clippath",
    "mask",
    "pattern",
    "filter",
    "marker",
    "symbol",
    "script",
    "font",
    "font-face",
];

#[derive(Clone, Debug, PartialEq)]
enum PaintRef {
    None,
    Color(Rgba),
    Gradient(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Anchor {
    Start,
    Middle,
    End,
}

/// The inherited properties.
#[derive(Clone, Debug)]
struct State {
    fill: PaintRef,
    fill_opacity: f32,
    stroke: PaintRef,
    stroke_opacity: f32,
    stroke_width: f32,
    color: Rgba,
    font_family: Option<String>,
    font_size: f32,
    font_weight: u16,
    anchor: Anchor,
}

impl State {
    fn initial(color: Rgba) -> State {
        State {
            fill: PaintRef::Color(Rgba::rgb(0, 0, 0)),
            fill_opacity: 1.0,
            stroke: PaintRef::None,
            stroke_opacity: 1.0,
            stroke_width: 1.0,
            color,
            font_family: None,
            font_size: values::ROOT_FONT_SIZE,
            font_weight: 400,
            anchor: Anchor::Start,
        }
    }
}

pub(super) fn convert(svg: &str, options: &SvgOptions) -> Result<Converted, ImportError> {
    let clean = crate::svg::sanitize(svg.as_bytes()).map_err(|error| ImportError(error.0))?;
    let document = html::parse(&clean);
    let Some(root) = document.find("svg") else { return Err(ImportError("the file has no <svg> element".into())) };

    let mut style_text = String::new();
    let mut ids: HashMap<String, &Element> = HashMap::new();
    document.root.descendants(&mut |element| {
        if element.tag == "style" {
            style_text.push_str(&element.text_content().replace("<![CDATA[", "").replace("]]>", ""));
        }
        if let Some(id) = element.attr("id")
            && !id.is_empty()
        {
            ids.entry(id.to_owned()).or_insert(element);
        }
    });

    let natural = natural_size(root);
    let (width, height) = target_size(natural, options);
    let view_box = view_box(root).unwrap_or((0.0, 0.0, natural.0, natural.1));
    let matrix = viewport_matrix(view_box, (width, height), root.attr("preserveAspectRatio"));

    let mut converter = Converter {
        sheet: css::parse_stylesheet(&style_text),
        ids,
        prefix: options.key_prefix.clone(),
        warnings: Vec::new(),
        paths: BTreeMap::new(),
        count: 0,
        path_count: 0,
        view_box,
        use_depth: 0,
    };
    if converter.sheet.skipped > 0 {
        converter.warn(format!("{} CSS rules in the file were left out", converter.sheet.skipped));
    }
    let state = State::initial(options.current_color);
    let mut ancestors: Vec<&Element> = Vec::new();
    let root_properties = converter.properties(root, &ancestors);
    let root_state = converter.inherit(&state, &root_properties);
    ancestors.push(root);
    let mut children = Vec::new();
    for child in root.child_elements() {
        converter.walk(child, &mut ancestors, &root_state, matrix, &mut children);
    }
    let name = options
        .name
        .clone()
        .or_else(|| document.find("title").map(|title| title.text_content().trim().to_owned()).filter(|title| !title.is_empty()))
        .unwrap_or_else(|| "SVG".to_owned());
    let props = NodeProps {
        name: Some(name),
        width: Some(Dimension::Fixed(width)),
        height: Some(Dimension::Fixed(height)),
        fill: Some(ColorValue::Rgba([0, 0, 0, 0])),
        clip: Some(true),
        ..NodeProps::default()
    };
    let mut frame = converter.spec(NodeType::Frame, props);
    frame.children = children;
    let Converter { warnings, paths, .. } = converter;
    Ok(Converted { tree: LayerTree { root: frame, paths }, images: Vec::new(), warnings })
}

/// The root's own size: `width` and `height` in user units, else the `viewBox`'s, else [`FALLBACK_SIZE`].
fn natural_size(root: &Element) -> (f32, f32) {
    let attribute = |name: &str| root.attr(name).and_then(absolute_length).filter(|length| *length > 0.0);
    let box_size = view_box(root).map(|(_, _, width, height)| (width, height));
    match (attribute("width"), attribute("height"), box_size) {
        (Some(width), Some(height), _) => (width, height),
        (Some(width), None, Some((box_width, box_height))) => (width, width * box_height / box_width),
        (None, Some(height), Some((box_width, box_height))) => (height * box_width / box_height, height),
        (Some(width), None, None) => (width, width),
        (None, Some(height), None) => (height, height),
        (None, None, Some(size)) => size,
        (None, None, None) => (FALLBACK_SIZE, FALLBACK_SIZE),
    }
}

/// A length that doesn't depend on the parent (no percentage): `24`, `24px`, `2em`, `1in`.
fn absolute_length(text: &str) -> Option<f32> {
    let text = text.trim();
    if let Some(number) = values::number(text) {
        return Some(number);
    }
    values::length(text, Units { font_size: values::ROOT_FONT_SIZE }).filter(|length| length.percent == 0.0).map(|length| length.px)
}

fn view_box(root: &Element) -> Option<(f32, f32, f32, f32)> {
    let numbers: Vec<f32> = root
        .attr("viewBox")?
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|part| !part.is_empty())
        .map(|part| part.parse::<f32>().ok().filter(|number| number.is_finite()))
        .collect::<Option<Vec<f32>>>()?;
    match numbers.as_slice() {
        [x, y, width, height] if *width > 0.0 && *height > 0.0 => Some((*x, *y, *width, *height)),
        _ => None,
    }
}

/// The frame's size: what the caller asked, else the file's, keeping the file's proportions when only one is given.
fn target_size(natural: (f32, f32), options: &SvgOptions) -> (f32, f32) {
    let (width, height) = match (options.width, options.height) {
        (Some(width), Some(height)) => (width, height),
        (Some(width), None) => (width, width * natural.1 / natural.0),
        (None, Some(height)) => (height * natural.0 / natural.1, height),
        (None, None) => natural,
    };
    (width.clamp(1.0, MAX_FRAME), height.clamp(1.0, MAX_FRAME))
}

/// The transform from user units (inside the `viewBox`) to the frame's pixels, following `preserveAspectRatio`.
fn viewport_matrix(view_box: (f32, f32, f32, f32), size: (f32, f32), preserve: Option<&str>) -> Matrix {
    let (x, y, box_width, box_height) = view_box;
    let (scale_x, scale_y) = (size.0 / box_width, size.1 / box_height);
    let preserve = preserve.unwrap_or("xMidYMid").to_ascii_lowercase();
    let mut words = preserve.split_whitespace();
    let align = words.next().unwrap_or("xmidymid");
    if align == "none" {
        return Matrix::scale(scale_x, scale_y).after(Matrix::translate(-x, -y));
    }
    let is_slice = words.next() == Some("slice");
    let scale = if is_slice { scale_x.max(scale_y) } else { scale_x.min(scale_y) };
    let spare = (size.0 - box_width * scale, size.1 - box_height * scale);
    let share = |is_min: bool, is_max: bool| if is_min { 0.0 } else if is_max { 1.0 } else { 0.5 };
    let offset = (
        spare.0 * share(align.contains("xmin"), align.contains("xmax")),
        spare.1 * share(align.contains("ymin"), align.contains("ymax")),
    );
    Matrix::translate(offset.0, offset.1).after(Matrix::scale(scale, scale)).after(Matrix::translate(-x, -y))
}

struct Converter<'a> {
    sheet: Stylesheet,
    ids: HashMap<String, &'a Element>,
    prefix: String,
    warnings: Vec<String>,
    paths: BTreeMap<String, PathShape>,
    count: usize,
    path_count: usize,
    view_box: (f32, f32, f32, f32),
    use_depth: usize,
}

impl<'a> Converter<'a> {
    fn warn(&mut self, message: impl Into<String>) {
        let message = message.into();
        if self.warnings.len() < 40 && !self.warnings.contains(&message) {
            self.warnings.push(message);
        }
    }

    fn spec(&mut self, node_type: NodeType, props: NodeProps) -> NodeSpec {
        self.count += 1;
        NodeSpec { node_type, key: None, props, children: Vec::new(), component: Default::default() }
    }

    fn is_full(&mut self) -> bool {
        let is_full = self.count >= MAX_LAYERS;
        if is_full {
            self.warn(format!("the drawing was cut at {MAX_LAYERS} layers"));
        }
        is_full
    }

    // ------------------------------------------------------------- properties

    /// The element's properties: presentation attributes, then the file's style rules, then its `style`.
    fn properties(&self, element: &Element, ancestors: &[&Element]) -> HashMap<String, String> {
        let mut map: HashMap<String, String> = HashMap::new();
        for name in PRESENTATION {
            if let Some(value) = element.attr(name) {
                map.insert((*name).to_owned(), value.trim().to_owned());
            }
        }
        let mut matched: Vec<(bool, u32, usize, &Declaration)> = Vec::new();
        for (order, rule) in self.sheet.rules.iter().enumerate() {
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
        matched.sort_by_key(|(is_important, specificity, order, _)| (*is_important, *specificity, *order));
        for (_, _, _, declaration) in matched {
            map.insert(declaration.name.clone(), declaration.value.trim().to_owned());
        }
        if let Some(style) = element.attr("style") {
            for declaration in css::parse_declarations(style) {
                map.insert(declaration.name, declaration.value.trim().to_owned());
            }
        }
        map
    }

    fn inherit(&mut self, parent: &State, properties: &HashMap<String, String>) -> State {
        let mut state = parent.clone();
        if let Some(color) = properties.get("color").and_then(|value| values::color(value, parent.color)) {
            state.color = color;
        }
        if let Some(value) = properties.get("fill") {
            state.fill = self.paint_ref(value, state.color, state.fill.clone());
        }
        if let Some(value) = properties.get("stroke") {
            state.stroke = self.paint_ref(value, state.color, state.stroke.clone());
        }
        let opacity = |name: &str| properties.get(name).and_then(|value| opacity_of(value));
        state.fill_opacity = opacity("fill-opacity").unwrap_or(state.fill_opacity);
        state.stroke_opacity = opacity("stroke-opacity").unwrap_or(state.stroke_opacity);
        if let Some(font_size) = properties.get("font-size").and_then(|value| values::length(value, Units { font_size: parent.font_size })) {
            if let Some(size) = font_size.resolve(Some(parent.font_size)).filter(|size| *size > 0.0) {
                state.font_size = size;
            }
        } else if let Some(size) = properties.get("font-size").and_then(|value| values::number(value)).filter(|size| *size > 0.0) {
            state.font_size = size;
        }
        if let Some(width) = properties.get("stroke-width").and_then(|value| self.length(value, Basis::Diagonal, state.font_size)) {
            state.stroke_width = width.max(0.0);
        }
        if let Some(family) = properties.get("font-family").and_then(|value| values::font_family(value)) {
            state.font_family = Some(family);
        }
        if let Some(weight) = properties.get("font-weight").and_then(|value| values::font_weight(value, parent.font_weight)) {
            state.font_weight = weight;
        }
        state.anchor = match properties.get("text-anchor").map(String::as_str) {
            Some("middle") => Anchor::Middle,
            Some("end") => Anchor::End,
            Some("start") => Anchor::Start,
            _ => state.anchor,
        };
        state
    }

    fn paint_ref(&mut self, value: &str, current: Rgba, fallback: PaintRef) -> PaintRef {
        let value = value.trim();
        if value.eq_ignore_ascii_case("none") {
            return PaintRef::None;
        }
        if value.to_ascii_lowercase().starts_with("url(") {
            let close = value.find(')').unwrap_or(value.len());
            let inner = value.get(4..close).unwrap_or("").trim().trim_matches(|c| c == '"' || c == '\'');
            return match inner.strip_prefix('#') {
                Some(id) if self.ids.contains_key(id) => PaintRef::Gradient(id.to_owned()),
                _ => {
                    // A reference that can't be followed falls back to the colour after it, if any.
                    let after = value.get(close + 1..).unwrap_or("").trim();
                    self.warn("a pattern or missing paint server was replaced by its fallback colour");
                    values::color(after, current).map_or(PaintRef::None, PaintRef::Color)
                }
            };
        }
        match values::color(value, current) {
            Some(color) => PaintRef::Color(color),
            None => fallback,
        }
    }

    fn length(&self, text: &str, basis: Basis, font_size: f32) -> Option<f32> {
        let text = text.trim();
        if let Some(number) = values::number(text) {
            return Some(number);
        }
        let (_, _, width, height) = self.view_box;
        let share = match basis {
            Basis::Width => width,
            Basis::Height => height,
            Basis::Diagonal => ((width * width + height * height) / 2.0).sqrt(),
        };
        values::length(text, Units { font_size }).and_then(|length| length.resolve(Some(share)))
    }

    // ------------------------------------------------------------- walking

    fn walk(&mut self, element: &'a Element, ancestors: &mut Vec<&'a Element>, parent: &State, matrix: Matrix, out: &mut Vec<NodeSpec>) {
        if self.is_full() {
            return;
        }
        let tag = element.tag.as_str();
        if NOT_DRAWN.contains(&tag) {
            return;
        }
        if tag.contains(':') {
            // Editor metadata (`sodipodi:namedview`) draws nothing.
            return;
        }
        let properties = self.properties(element, ancestors);
        if properties.get("display").is_some_and(|value| value == "none") {
            return;
        }
        let state = self.inherit(parent, &properties);
        let opacity = properties.get("opacity").and_then(|value| opacity_of(value)).unwrap_or(1.0);
        let own_matrix = match element.attr("transform") {
            Some(text) => match path::parse_transform(text) {
                Some(local) => matrix.after(local),
                None => {
                    self.warn(format!("a transform `{}` could not be read and was ignored", text.chars().take(40).collect::<String>()));
                    matrix
                }
            },
            None => matrix,
        };
        match tag {
            "g" | "a" | "switch" => self.group(element, ancestors, &state, own_matrix, opacity, out),
            "svg" => {
                let nested = self.nested_matrix(element, own_matrix);
                self.group(element, ancestors, &state, nested, opacity, out);
            }
            "use" => self.use_element(element, ancestors, &state, own_matrix, opacity, out),
            "rect" => self.rect(element, &state, own_matrix, opacity, out),
            "circle" | "ellipse" => self.ellipse(element, &state, own_matrix, opacity, out),
            "line" | "polyline" | "polygon" | "path" => self.path_element(element, &state, own_matrix, opacity, out),
            "text" => self.text(element, &state, own_matrix, opacity, out),
            "image" => {
                self.warn("an embedded <image> is not converted; a grey rectangle stands in");
                self.image_placeholder(element, own_matrix, out);
            }
            other => self.warn(format!("<{other}> was left out")),
        }
    }

    /// A nested `<svg>`: its `x`, `y`, size and `viewBox` as a transform.
    fn nested_matrix(&self, element: &Element, matrix: Matrix) -> Matrix {
        let number = |name: &str| element.attr(name).and_then(absolute_length).unwrap_or(0.0);
        let moved = matrix.after(Matrix::translate(number("x"), number("y")));
        match (view_box(element), element.attr("width").and_then(absolute_length), element.attr("height").and_then(absolute_length)) {
            (Some(found), Some(width), Some(height)) => moved.after(viewport_matrix(found, (width, height), element.attr("preserveAspectRatio"))),
            _ => moved,
        }
    }

    fn group(&mut self, element: &'a Element, ancestors: &mut Vec<&'a Element>, state: &State, matrix: Matrix, opacity: f32, out: &mut Vec<NodeSpec>) {
        ancestors.push(element);
        let mut children = Vec::new();
        for child in element.child_elements() {
            self.walk(child, ancestors, state, matrix, &mut children);
        }
        ancestors.pop();
        if children.is_empty() {
            return;
        }
        let mut props = NodeProps { name: Some(layer_name(element, "Group")), ..NodeProps::default() };
        if opacity < 1.0 {
            props.opacity = Some(opacity);
        }
        let mut group = self.spec(NodeType::Group, props);
        group.children = children;
        out.push(group);
    }

    fn use_element(&mut self, element: &'a Element, ancestors: &mut Vec<&'a Element>, state: &State, matrix: Matrix, opacity: f32, out: &mut Vec<NodeSpec>) {
        let href = element.attr("href").or_else(|| element.attr("xlink:href")).unwrap_or("");
        let Some(target) = href.strip_prefix('#').and_then(|id| self.ids.get(id).copied()) else {
            self.warn("a <use> that points outside the file was left out");
            return;
        };
        if self.use_depth >= MAX_USE_DEPTH || ancestors.iter().any(|open| std::ptr::eq(*open, target)) {
            self.warn("a <use> that points at itself was left out");
            return;
        }
        let number = |name: &str| element.attr(name).and_then(absolute_length).unwrap_or(0.0);
        let moved = matrix.after(Matrix::translate(number("x"), number("y")));
        self.use_depth += 1;
        let mut shown = Vec::new();
        if matches!(target.tag.as_str(), "symbol" | "svg") {
            let target_matrix = self.nested_matrix(target, moved);
            self.group(target, ancestors, state, target_matrix, 1.0, &mut shown);
        } else {
            // The target is drawn as if it were here, with the `use`'s own properties as its parent's.
            let target_properties = self.properties(target, ancestors);
            let target_state = self.inherit(state, &target_properties);
            let target_opacity = target_properties.get("opacity").and_then(|value| opacity_of(value)).unwrap_or(1.0);
            let target_matrix = match target.attr("transform").and_then(path::parse_transform) {
                Some(local) => moved.after(local),
                None => moved,
            };
            match target.tag.as_str() {
                "g" | "a" => self.group(target, ancestors, &target_state, target_matrix, target_opacity, &mut shown),
                "rect" => self.rect(target, &target_state, target_matrix, target_opacity, &mut shown),
                "circle" | "ellipse" => self.ellipse(target, &target_state, target_matrix, target_opacity, &mut shown),
                "line" | "polyline" | "polygon" | "path" => self.path_element(target, &target_state, target_matrix, target_opacity, &mut shown),
                "text" => self.text(target, &target_state, target_matrix, target_opacity, &mut shown),
                _ => {}
            }
        }
        self.use_depth -= 1;
        if shown.is_empty() {
            return;
        }
        let mut props = NodeProps { name: Some(layer_name(element, "Use")), ..NodeProps::default() };
        if opacity < 1.0 {
            props.opacity = Some(opacity);
        }
        let mut group = self.spec(NodeType::Group, props);
        group.children = shown;
        out.push(group);
    }

    // ------------------------------------------------------------- shapes

    fn rect(&mut self, element: &Element, state: &State, matrix: Matrix, opacity: f32, out: &mut Vec<NodeSpec>) {
        let get = |this: &Self, name: &str, basis: Basis| element.attr(name).and_then(|value| this.length(value, basis, state.font_size)).unwrap_or(0.0);
        let (x, y) = (get(self, "x", Basis::Width), get(self, "y", Basis::Height));
        let (width, height) = (get(self, "width", Basis::Width), get(self, "height", Basis::Height));
        if width <= 0.0 || height <= 0.0 {
            return;
        }
        let rx = element.attr("rx").and_then(|value| self.length(value, Basis::Width, state.font_size));
        let ry = element.attr("ry").and_then(|value| self.length(value, Basis::Height, state.font_size));
        let radius = rx.or(ry).unwrap_or(0.0).clamp(0.0, width.min(height) / 2.0);
        if matrix.is_axis_aligned() {
            let corners = [matrix.apply(v2(x, y)), matrix.apply(v2(x + width, y + height))];
            let low = corners[0].min(corners[1]);
            let size = (corners[0] - corners[1]).abs();
            let mut props = self.box_props(element, "Rectangle", low, size);
            if radius > 0.0 {
                props.radius = Some(NumberValue::Number(radius * matrix.a.abs().max(matrix.d.abs())));
            }
            self.apply_paint(&mut props, state, &matrix, size, opacity);
            let node = self.spec(NodeType::Rect, props);
            out.push(node);
            return;
        }
        if radius > 0.0 {
            self.warn("a rotated rectangle with rounded corners became a path with square corners");
        }
        let data = format!("M{x} {y} H{} V{} H{x} Z", x + width, y + height);
        self.push_paths(element, state, &matrix, opacity, &path::parse(&data), out);
    }

    fn ellipse(&mut self, element: &Element, state: &State, matrix: Matrix, opacity: f32, out: &mut Vec<NodeSpec>) {
        let get = |this: &Self, name: &str, basis: Basis| element.attr(name).and_then(|value| this.length(value, basis, state.font_size)).unwrap_or(0.0);
        let (cx, cy) = (get(self, "cx", Basis::Width), get(self, "cy", Basis::Height));
        let (rx, ry) = if element.tag == "circle" {
            let radius = get(self, "r", Basis::Diagonal);
            (radius, radius)
        } else {
            (get(self, "rx", Basis::Width), get(self, "ry", Basis::Height))
        };
        if rx <= 0.0 || ry <= 0.0 {
            return;
        }
        if matrix.is_axis_aligned() {
            let corners = [matrix.apply(v2(cx - rx, cy - ry)), matrix.apply(v2(cx + rx, cy + ry))];
            let low = corners[0].min(corners[1]);
            let size = (corners[0] - corners[1]).abs();
            let mut props = self.box_props(element, if element.tag == "circle" { "Circle" } else { "Ellipse" }, low, size);
            self.apply_paint(&mut props, state, &matrix, size, opacity);
            let node = self.spec(NodeType::Ellipse, props);
            out.push(node);
            return;
        }
        let data = format!("M{} {cy} a{rx} {ry} 0 1 0 {} 0 a{rx} {ry} 0 1 0 {} 0 Z", cx - rx, rx * 2.0, -rx * 2.0);
        self.push_paths(element, state, &matrix, opacity, &path::parse(&data), out);
    }

    fn path_element(&mut self, element: &Element, state: &State, matrix: Matrix, opacity: f32, out: &mut Vec<NodeSpec>) {
        let segments = match element.tag.as_str() {
            "path" => path::parse(element.attr("d").unwrap_or("")),
            "line" => {
                let get = |name: &str| element.attr(name).and_then(|value| self.length(value, Basis::Width, state.font_size)).unwrap_or(0.0);
                vec![Segment::Move(v2(get("x1"), get("y1"))), Segment::Line(v2(get("x2"), get("y2")))]
            }
            _ => {
                let numbers: Vec<f32> = element
                    .attr("points")
                    .unwrap_or("")
                    .split(|c: char| c.is_whitespace() || c == ',')
                    .filter_map(|part| part.parse::<f32>().ok().filter(|number| number.is_finite()))
                    .collect();
                let mut segments: Vec<Segment> = numbers
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .enumerate()
                    .map(|(index, pair)| if index == 0 { Segment::Move(v2(pair[0], pair[1])) } else { Segment::Line(v2(pair[0], pair[1])) })
                    .collect();
                if element.tag == "polygon" && segments.len() > 2 {
                    segments.push(Segment::Close);
                }
                segments
            }
        };
        self.push_paths(element, state, &matrix, opacity, &segments, out);
    }

    /// The layers of some path segments: one path layer per outer contour, grouped when there are several.
    fn push_paths(&mut self, element: &Element, state: &State, matrix: &Matrix, opacity: f32, segments: &[Segment], out: &mut Vec<NodeSpec>) {
        let contours = path::contours(segments, matrix);
        if contours.is_empty() {
            return;
        }
        let has_fill = state.fill != PaintRef::None;
        let groups = path::nest(&contours);
        let mut nodes = Vec::new();
        let base_name = layer_name(element, "Path");
        for (outer, holes) in &groups {
            if self.is_full() {
                break;
            }
            let (points, is_closed) = if holes.is_empty() {
                let (points, is_closed) = path::fit(&contours[*outer]);
                let closes = is_closed || (has_fill && points.len() >= 3);
                (points, closes)
            } else {
                self.warn("a path with holes was flattened into straight segments");
                let hole_polygons: Vec<Vec<V2>> = holes.iter().map(|hole| contours[*hole].flattened()).collect();
                let polygon = crate::vector::triangulate::keyhole(&contours[*outer].flattened(), &hole_polygons);
                (polygon.into_iter().map(|p| PathPoint { p, handle: V2::ZERO }).collect(), true)
            };
            if points.len() < 2 {
                continue;
            }
            if let Some(node) = self.path_node(&base_name, points, is_closed, state, matrix, opacity) {
                nodes.push(node);
            }
        }
        match nodes.len() {
            0 => {}
            1 => out.extend(nodes),
            _ => {
                let mut group = self.spec(NodeType::Group, NodeProps { name: Some(base_name), ..NodeProps::default() });
                group.children = nodes;
                out.push(group);
            }
        }
    }

    /// A path layer: a rectangle with a key over the path's box, and the points kept in `paths`.
    fn path_node(&mut self, name: &str, points: Vec<PathPoint>, is_closed: bool, state: &State, matrix: &Matrix, opacity: f32) -> Option<NodeSpec> {
        let outline = Item::path_outline(&points, is_closed);
        let first = *outline.first()?;
        let (low, high) = outline.iter().fold((first, first), |(low, high), point| (low.min(*point), high.max(*point)));
        if ![low.x, low.y, high.x, high.y].iter().all(|value| value.is_finite() && value.abs() < MAX_FRAME) {
            return None;
        }
        let size = v2((high.x - low.x).max(1.0), (high.y - low.y).max(1.0));
        self.path_count += 1;
        let key = format!("{}p{}", self.prefix, self.path_count);
        let shape_points: Vec<PathPoint> = points.iter().map(|point| PathPoint { p: point.p - low, handle: point.handle }).collect();
        self.paths.insert(key.clone(), PathShape { points: shape_points, closed: is_closed });
        let mut props = NodeProps {
            name: Some(name.to_owned()),
            x: Some(low.x),
            y: Some(low.y),
            width: Some(Dimension::Fixed(size.x)),
            height: Some(Dimension::Fixed(size.y)),
            ..NodeProps::default()
        };
        self.apply_paint(&mut props, state, matrix, size, opacity);
        if !is_closed {
            props.fill = Some(ColorValue::Rgba([0, 0, 0, 0]));
            props.fills = None;
        }
        let mut node = self.spec(NodeType::Rect, props);
        node.key = Some(key);
        Some(node)
    }

    fn box_props(&self, element: &Element, default_name: &str, low: V2, size: V2) -> NodeProps {
        NodeProps {
            name: Some(layer_name(element, default_name)),
            x: Some(low.x),
            y: Some(low.y),
            width: Some(Dimension::Fixed(size.x.max(1.0))),
            height: Some(Dimension::Fixed(size.y.max(1.0))),
            ..NodeProps::default()
        }
    }

    fn image_placeholder(&mut self, element: &Element, matrix: Matrix, out: &mut Vec<NodeSpec>) {
        let get = |name: &str| element.attr(name).and_then(absolute_length).unwrap_or(0.0);
        let corners = [matrix.apply(v2(get("x"), get("y"))), matrix.apply(v2(get("x") + get("width"), get("y") + get("height")))];
        let size = (corners[0] - corners[1]).abs();
        if size.x < 1.0 || size.y < 1.0 {
            return;
        }
        let mut props = self.box_props(element, "Image", corners[0].min(corners[1]), size);
        props.fill = Some(ColorValue::Rgba([0xE5, 0xE7, 0xEB, 255]));
        let node = self.spec(NodeType::Rect, props);
        out.push(node);
    }

    // ------------------------------------------------------------- paint

    /// Fill, gradient, stroke and opacity of a shape of `size` (frame pixels).
    fn apply_paint(&mut self, props: &mut NodeProps, state: &State, matrix: &Matrix, size: V2, opacity: f32) {
        props.fill = Some(ColorValue::Rgba([0, 0, 0, 0]));
        match &state.fill {
            PaintRef::None => {}
            PaintRef::Color(color) => props.fill = Some(ColorValue::Rgba(with_opacity(*color, state.fill_opacity).0)),
            PaintRef::Gradient(id) => {
                let id = id.clone();
                match self.gradient_fill(&id, size, matrix, state.fill_opacity) {
                    Some(fill) => props.fills = Some(vec![fill]),
                    None => self.warn(format!("gradient `{id}` has no stops and was left out")),
                }
            }
        }
        let stroke_width = state.stroke_width * matrix.mean_scale();
        let stroke = match &state.stroke {
            PaintRef::None => None,
            PaintRef::Color(color) => Some(*color),
            PaintRef::Gradient(id) => {
                let id = id.clone();
                self.warn("a gradient stroke became its first colour");
                self.gradient_stops(&id).and_then(|stops| stops.first().map(|stop| stop.color))
            }
        };
        if let Some(color) = stroke
            && stroke_width > 0.0
        {
            props.stroke = Some(ColorValue::Rgba(with_opacity(color, state.stroke_opacity).0));
            props.stroke_width = Some(NumberValue::Number(stroke_width.min(1_000.0)));
        }
        if opacity < 1.0 {
            props.opacity = Some(opacity);
        }
    }

    /// The stops of a gradient, following `href` to another gradient when this one has none.
    fn gradient_stops(&self, id: &str) -> Option<Vec<GradientStop>> {
        let mut current = *self.ids.get(id)?;
        for _ in 0..MAX_GRADIENT_HOPS {
            let stops: Vec<&Element> = current.child_elements().filter(|child| child.tag == "stop").collect();
            if !stops.is_empty() {
                let mut found = Vec::new();
                let mut floor = 0.0f32;
                for stop in stops {
                    let properties = self.properties(stop, &[]);
                    let offset = stop.attr("offset").map_or(0.0, |value| {
                        let value = value.trim();
                        match value.strip_suffix('%') {
                            Some(percent) => percent.trim().parse::<f32>().map_or(0.0, |share| share / 100.0),
                            None => value.parse::<f32>().unwrap_or(0.0),
                        }
                    });
                    floor = offset.clamp(0.0, 1.0).max(floor);
                    let color = properties.get("stop-color").and_then(|value| values::color(value, Rgba::rgb(0, 0, 0))).unwrap_or(Rgba::rgb(0, 0, 0));
                    let stop_opacity = properties.get("stop-opacity").and_then(|value| opacity_of(value)).unwrap_or(1.0);
                    found.push(GradientStop::new(floor, with_opacity(color, stop_opacity)));
                }
                found.truncate(crate::paint::MAX_STOPS);
                return Some(found);
            }
            let href = current.attr("href").or_else(|| current.attr("xlink:href"))?;
            current = *self.ids.get(href.strip_prefix('#')?)?;
        }
        None
    }

    fn gradient_fill(&mut self, id: &str, size: V2, matrix: &Matrix, opacity: f32) -> Option<Fill> {
        let stops = self.gradient_stops(id)?;
        let element = *self.ids.get(id)?;
        if element.attr("gradientTransform").is_some() {
            self.warn("a gradientTransform was ignored");
        }
        let first = stops.first()?;
        if stops.len() == 1 {
            return Some(Fill { kind: FillKind::Solid { color: first.color }, opacity, is_visible: true });
        }
        let is_user_space = element.attr("gradientUnits").is_some_and(|units| units == "userSpaceOnUse");
        let kind = if element.tag == "radialgradient" {
            FillKind::Radial { stops }
        } else {
            let fraction = |name: &str, default: f32| {
                element.attr(name).map_or(default, |value| {
                    let value = value.trim();
                    match value.strip_suffix('%') {
                        Some(percent) => percent.trim().parse::<f32>().map_or(default, |share| share / 100.0),
                        None => value.parse::<f32>().unwrap_or(default),
                    }
                })
            };
            let (x1, y1, x2, y2) = (fraction("x1", 0.0), fraction("y1", 0.0), fraction("x2", 1.0), fraction("y2", 0.0));
            let (dx, dy) = if is_user_space {
                (x2 - x1, y2 - y1)
            } else {
                ((x2 - x1) * size.x, (y2 - y1) * size.y)
            };
            // The matrix only matters for the direction's handedness; a mirrored drawing flips the angle.
            let flips = matrix.a * matrix.d - matrix.b * matrix.c < 0.0;
            let angle = dy.atan2(dx).to_degrees();
            FillKind::Linear { angle_degrees: if flips { -angle } else { angle }, stops }
        };
        Some(Fill { kind, opacity, is_visible: true })
    }

    // ------------------------------------------------------------- text

    fn text(&mut self, element: &Element, state: &State, matrix: Matrix, opacity: f32, out: &mut Vec<NodeSpec>) {
        let mut content = String::new();
        collect_text(element, &mut content);
        let content = content.trim_end().to_owned();
        if content.trim().is_empty() {
            return;
        }
        let first_number = |name: &str| {
            element.attr(name).and_then(|list| list.split(|c: char| c.is_whitespace() || c == ',').find(|part| !part.is_empty())).and_then(|part| self.length(part, Basis::Width, state.font_size))
        };
        let anchor_point = matrix.apply(v2(first_number("x").unwrap_or(0.0), first_number("y").unwrap_or(0.0)));
        let font_size = (state.font_size * matrix.mean_scale()).clamp(1.0, 1_000.0);
        let longest_line = content.lines().map(|line| line.chars().count()).max().unwrap_or(1) as f32;
        let estimated_width = (longest_line * font_size * AVERAGE_GLYPH_WIDTH).max(1.0);
        let mut props = NodeProps {
            name: None,
            y: Some(anchor_point.y - font_size * ASCENT),
            text: Some(content),
            font_family: state.font_family.clone(),
            font_size: Some(NumberValue::Number(font_size)),
            font_weight: Some(state.font_weight),
            ..NodeProps::default()
        };
        match state.anchor {
            Anchor::Start => props.x = Some(anchor_point.x),
            Anchor::Middle => {
                props.x = Some(anchor_point.x - estimated_width / 2.0);
                props.width = Some(Dimension::Fixed(estimated_width));
                props.text_align = Some(TextAlign::Center);
            }
            Anchor::End => {
                props.x = Some(anchor_point.x - estimated_width);
                props.width = Some(Dimension::Fixed(estimated_width));
                props.text_align = Some(TextAlign::Right);
            }
        }
        if !matrix.is_axis_aligned() {
            self.warn("rotated or skewed text was placed without its rotation");
        }
        let color = match &state.fill {
            PaintRef::Color(color) => with_opacity(*color, state.fill_opacity),
            PaintRef::Gradient(id) => {
                let id = id.clone();
                self.gradient_stops(&id).and_then(|stops| stops.first().map(|stop| stop.color)).unwrap_or(Rgba::rgb(0, 0, 0))
            }
            PaintRef::None => Rgba::TRANSPARENT,
        };
        props.color = Some(ColorValue::Rgba(color.0));
        if opacity < 1.0 {
            props.opacity = Some(opacity);
        }
        let node = self.spec(NodeType::Text, props);
        out.push(node);
    }
}

#[derive(Clone, Copy)]
enum Basis {
    Width,
    Height,
    Diagonal,
}

/// `0.5`, `50%`.
fn opacity_of(value: &str) -> Option<f32> {
    let value = value.trim();
    let parsed = match value.strip_suffix('%') {
        Some(percent) => percent.trim().parse::<f32>().ok().map(|share| share / 100.0),
        None => value.parse::<f32>().ok(),
    };
    parsed.filter(|number| number.is_finite()).map(|number| number.clamp(0.0, 1.0))
}

fn with_opacity(color: Rgba, opacity: f32) -> Rgba {
    let [red, green, blue, alpha] = color.0;
    Rgba([red, green, blue, (f32::from(alpha) * opacity.clamp(0.0, 1.0)).round() as u8])
}

/// The layer's name: its `id` (as words), else `default`.
fn layer_name(element: &Element, default: &str) -> String {
    match element.attr("id").map(str::trim).filter(|id| !id.is_empty()) {
        Some(id) => id.replace(['-', '_'], " ").chars().take(40).collect(),
        None => default.to_owned(),
    }
}

/// The words of a `<text>`: its text and its `<tspan>`s', a new line where a `<tspan>` starts a new `x` or moves by
/// `dy`.
fn collect_text(element: &Element, out: &mut String) {
    for child in &element.children {
        match child {
            Node::Text(text) => {
                let mut was_space = out.is_empty() || out.ends_with(' ') || out.ends_with('\n');
                for character in text.chars() {
                    if character.is_whitespace() {
                        if !was_space {
                            out.push(' ');
                        }
                        was_space = true;
                    } else {
                        out.push(character);
                        was_space = false;
                    }
                }
            }
            Node::Element(child) if child.tag == "tspan" => {
                if (child.attr("x").is_some() || child.attr("dy").is_some()) && !out.is_empty() && !out.ends_with('\n') {
                    let trimmed = out.trim_end_matches(' ').len();
                    out.truncate(trimmed);
                    out.push('\n');
                }
                collect_text(child, out);
            }
            Node::Element(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn convert_text(svg: &str) -> Converted {
        convert(svg, &SvgOptions::default()).expect("a valid svg")
    }

    fn find<'a>(spec: &'a NodeSpec, node_type: NodeType, out: &mut Vec<&'a NodeSpec>) {
        if spec.node_type == node_type {
            out.push(spec);
        }
        for child in &spec.children {
            find(child, node_type, out);
        }
    }

    #[test]
    fn shapes_become_layers_with_fills_strokes_and_the_viewbox_scale() {
        let converted = convert_text(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 10" width="40" height="20">
                <g id="Icons" opacity="0.5">
                  <rect x="2" y="1" width="6" height="4" rx="1" fill="#ff0000" stroke="#000" stroke-width="1"/>
                  <circle cx="15" cy="5" r="3" fill="none" stroke="blue"/>
                </g>
            </svg>"##,
        );
        let root = &converted.tree.root;
        assert_eq!(root.node_type, NodeType::Frame);
        assert_eq!(root.props.width, Some(Dimension::Fixed(40.0)), "the size comes from width and height");
        let mut rects = Vec::new();
        find(root, NodeType::Rect, &mut rects);
        assert_eq!(rects.len(), 1);
        assert_eq!(rects[0].props.x, Some(4.0), "the viewBox is scaled by 2");
        assert_eq!(rects[0].props.width, Some(Dimension::Fixed(12.0)));
        assert_eq!(rects[0].props.fill, Some(ColorValue::Rgba([255, 0, 0, 255])));
        assert_eq!(rects[0].props.stroke_width, Some(NumberValue::Number(2.0)));
        assert_eq!(rects[0].props.radius, Some(NumberValue::Number(2.0)));
        let mut ellipses = Vec::new();
        find(root, NodeType::Ellipse, &mut ellipses);
        assert_eq!(ellipses.len(), 1);
        assert_eq!(ellipses[0].props.fill, Some(ColorValue::Rgba([0, 0, 0, 0])), "fill none is transparent");
        let mut groups = Vec::new();
        find(root, NodeType::Group, &mut groups);
        assert_eq!(groups[0].props.opacity, Some(0.5));
        assert_eq!(groups[0].props.name.as_deref(), Some("Icons"));
    }

    #[test]
    fn a_path_becomes_a_keyed_rectangle_and_its_points() {
        let converted = convert_text(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M2 2 C8 2 8 12 14 12 L2 12 Z" fill="#123456"/></svg>"##,
        );
        assert_eq!(converted.tree.paths.len(), 1);
        let (key, shape) = converted.tree.paths.iter().next().unwrap();
        assert!(shape.closed && shape.points.len() >= 3);
        let node = &converted.tree.root.children[0];
        assert_eq!(node.key.as_deref(), Some(key.as_str()));
        assert_eq!(node.node_type, NodeType::Rect);
        assert!(shape.points.iter().all(|point| point.p.x >= -0.01 && point.p.y >= -0.01), "points are from the box's corner");
    }

    #[test]
    fn a_rotated_rectangle_is_a_path_and_a_donut_keeps_its_hole() {
        let rotated = convert_text(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="4" height="2" transform="rotate(30)"/></svg>"##,
        );
        assert_eq!(rotated.tree.paths.len(), 1);
        let donut = convert_text(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><path d="M0 0H10V10H0Z M3 3H7V7H3Z"/></svg>"##,
        );
        assert_eq!(donut.tree.paths.len(), 1, "the hole is joined into one path");
        assert!(donut.warnings.iter().any(|warning| warning.contains("holes")));
    }

    #[test]
    fn gradients_text_use_and_styles_are_carried_over() {
        let converted = convert_text(
            r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 100 50">
                <style>.big { font-size: 20px; fill: #00ff00 } </style>
                <defs>
                  <linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#ff0000"/><stop offset="100%" stop-color="#0000ff" stop-opacity="0.5"/></linearGradient>
                  <rect id="box" width="10" height="10"/>
                </defs>
                <rect width="100" height="50" fill="url(#g)"/>
                <use xlink:href="#box" x="5" y="5" fill="#fff"/>
                <text class="big" x="50" y="30" text-anchor="middle">Hi <tspan>there</tspan></text>
            </svg>"##,
        );
        let mut rects = Vec::new();
        find(&converted.tree.root, NodeType::Rect, &mut rects);
        let fills = rects[0].props.fills.as_ref().expect("a gradient fill");
        let FillKind::Linear { angle_degrees, stops } = &fills[0].kind else { panic!("linear") };
        assert!((*angle_degrees - 90.0).abs() < 1e-3, "x1 = x2 and y1 < y2 runs top to bottom");
        assert_eq!(stops.len(), 2);
        assert_eq!(stops[1].color.0[3], 128);
        let mut texts = Vec::new();
        find(&converted.tree.root, NodeType::Text, &mut texts);
        assert_eq!(texts.len(), 1);
        assert_eq!(texts[0].props.text.as_deref(), Some("Hi there"));
        assert_eq!(texts[0].props.font_size, Some(NumberValue::Number(20.0)));
        assert_eq!(texts[0].props.color, Some(ColorValue::Rgba([0, 255, 0, 255])), "the style sheet's fill");
        assert_eq!(texts[0].props.text_align, Some(TextAlign::Center));
        let mut groups = Vec::new();
        find(&converted.tree.root, NodeType::Group, &mut groups);
        assert!(groups.iter().any(|group| group.props.name.as_deref() == Some("Use")), "a <use> is a group of the copy");
    }

    #[test]
    fn hostile_files_are_refused_or_bounded() {
        assert!(convert("<html></html>", &SvgOptions::default()).is_err());
        assert!(convert("not xml at all", &SvgOptions::default()).is_err());
        let looping = r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink"><g id="a"><use xlink:href="#a"/></g></svg>"##;
        let converted = convert_text(looping);
        assert!(converted.tree.root.children.is_empty(), "a use that loops draws nothing");
        let scripted = r##"<svg xmlns="http://www.w3.org/2000/svg" onload="x()"><script>alert(1)</script><rect width="5" height="5"/></svg>"##;
        assert_eq!(convert_text(scripted).tree.root.children.len(), 1);
        let many = format!(r##"<svg xmlns="http://www.w3.org/2000/svg">{}</svg>"##, r##"<rect width="1" height="1"/>"##.repeat(MAX_LAYERS + 50));
        let capped = convert_text(&many);
        assert!(capped.tree.root.children.len() <= MAX_LAYERS);
    }
}

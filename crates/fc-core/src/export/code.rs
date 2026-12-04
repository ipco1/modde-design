//! Code export (K2, K3): a design node (a screen's frame, usually) as HTML and CSS, and as HTML with Tailwind
//! classes, from **one intermediate tree** of elements with their CSS declarations ([`Element`]). Both outputs are
//! written from that tree by `code/emit.rs`, so they can't disagree.
//!
//! How the design maps to CSS:
//! - Auto layout is flexbox (horizontal, vertical, wrap) or CSS grid (grid: tracks as `px`, `minmax(0, Nfr)` and
//!   `auto`; spans and cells as `grid-column` / `grid-row`). Fill along the flow is `flex: 1 1 0`, fill across is
//!   `align-self: stretch`, hug is the element's own size, fixed is a `px` size that doesn't shrink.
//! - A frame without auto layout, and a child left out of the flow (`absolute`), place children with
//!   `position: absolute` and `left` / `top`, relative to the frame's top-left corner (as `design_read` does).
//! - Variables (tokens) are CSS custom properties: the first mode on `:root`, each other mode on
//!   `[data-mode="…"]`; a frame with a mode carries `data-mode`. A bound fill, colour, radius, gap, padding or font
//!   size is written as `var(--name)`, so switching a frame to dark in the page is one attribute.
//! - Text keeps its family, weight, size, line height, letter spacing, alignment and case; a text that hugs its
//!   words doesn't wrap (`white-space: pre`). The faces it uses are listed in [`CodeExport::fonts`] and declared
//!   with `@font-face` from `fonts/`: the bundled ones (Inter, Geist, Geist Mono) and the project's copies of any
//!   other family (`project_font_embed`, upright, nearest weight).
//! - Icons are the Phosphor SVG inline, in `currentColor`; images are `<img>` from `assets/<asset id>` (an SVG file
//!   is inline `<svg>` when [`export_with_assets`] is given a reader for it); polygons,
//!   paths and other vector shapes are their SVG export inline.
//!
//! - Design paint is CSS (`code/paint.rs`): stacked fills and gradients (linear, radial, and angular as
//!   `conic-gradient`) as `background-image` layers, stops and shadow colours that follow a variable as `var()`, image
//!   fills with their size and repeat, a gradient on a text as `background-clip: text`, corners that differ as a
//!   four-value `border-radius`, widths that differ per side as a `border`, shadows as `box-shadow` / `text-shadow` / `drop-shadow()`, blur as `filter` and
//!   `backdrop-filter`, the blend mode as `mix-blend-mode`, an image card's adjustments as `filter`. A video card is
//!   `<video autoplay muted loop playsinline>`.
//!
//! - React (`code/react.rs`, K3.3): the same design as `.tsx` files in [`CodeExport::react`] with `react_css`: a
//!   page component, and one component per main component the page uses (a component set is one component) with
//!   typed props from its component properties (a boolean shows or hides, a text is a `string`, an instance swap is
//!   a component), a union type per variant axis, and `children` for a slot.
//!
//! What can't be expressed is listed in [`CodeExport::notes`] (a dashed stroke's dash lengths, an image fill's
//! opacity next to other paint, an inner shadow on text, cards with no code form). The function only reads; [`CodeExport::files`] lists what a hand-off folder holds,
//! and the app and `fc-mcp` write it.

mod emit;
mod paint;
mod react;
mod structure;

use crate::auto_layout::grid::Track;
use crate::auto_layout::{AutoLayout, ChildLayout, Direction, Distribution, FrameSizing, Place, Sizing};
use crate::command::CommandError;
use crate::design_tree::{self, text as design_text};
use crate::kinds::frame::Frame;
use crate::math::V2;
use crate::model::{Document, Id, Item, ItemKind, Rgba};
use crate::project_info::ProjectFont;
use crate::typography::{TextAlign, TextCase, TextResize, VerticalAlign};
use crate::variables::Palette;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};

/// Most nodes one export writes, so a bad call can't stall the board.
pub const MAX_NODES: usize = 10_000;
/// The family written when a text has none.
const DEFAULT_FAMILY: &str = "Inter";

/// What a code export gives: the pages and the stylesheet, and the files they point at.
#[derive(Clone, Debug, PartialEq)]
pub struct CodeExport {
    /// A page that links `styles.css`.
    pub html: String,
    pub css: String,
    /// The same page with Tailwind classes (Tailwind's browser build, the tokens and fonts in a `<style>`).
    pub tailwind: String,
    /// Asset ids the pages show, as `assets/<id>`.
    pub assets: Vec<String>,
    /// Font faces the text uses (bundled, or the project's copies), as `fonts/<file_name>`.
    pub fonts: Vec<FontFile>,
    pub notes: Vec<CodeNote>,
    /// The root's size (CSS pixels).
    pub size: V2,
    /// The React components (K3.3): one `.tsx` per component and one for the page, in `react/`.
    pub react: Vec<ReactFile>,
    /// `react/styles.css`: the tokens, fonts and the rules the `.tsx` files' classes point at. Assets and fonts are
    /// root-absolute (`/assets/…`, `/fonts/…`: copy the folders into the app's public folder).
    pub react_css: String,
}

/// One `.tsx` file of the React export.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReactFile {
    /// `Button.tsx`.
    pub file_name: String,
    pub source: String,
}

impl CodeExport {
    /// Every React file, then the stylesheet, as one text for a preview or the clipboard: each file after a
    /// `// ---- <file> ----` line.
    pub fn react_bundle(&self) -> String {
        let mut bundle = String::new();
        for file in &self.react {
            bundle.push_str(&format!("// ---- react/{} ----\n{}\n", file.file_name, file.source));
        }
        bundle.push_str(&format!("/* ---- react/styles.css ---- */\n{}", self.react_css));
        bundle
    }
}

/// A font face a page uses: a bundled one, or the project's copy of a font (`project_font_embed`).
#[derive(Clone, Debug, PartialEq)]
pub struct FontFile {
    pub family: String,
    pub weight: u16,
    pub file_name: String,
    pub body: FontBody,
}

/// Where a font file's bytes come from.
#[derive(Clone, Debug, PartialEq)]
pub enum FontBody {
    Bundled(&'static [u8]),
    /// This asset in the project's `assets/`.
    Asset(String),
}

/// Something the code doesn't carry over exactly.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CodeNote {
    pub node: Id,
    pub message: String,
}

/// One file of a hand-off folder: its path inside the folder and where its bytes come from.
pub struct CodeFile<'a> {
    pub path: String,
    pub body: CodeFileBody<'a>,
}

pub enum CodeFileBody<'a> {
    Text(&'a str),
    /// The asset with this id, from the project's `assets/`.
    Asset(&'a str),
    Font(&'static [u8]),
}

impl CodeExport {
    /// `index.html`, `styles.css`, `tailwind.html`, `react/…`, `assets/…` and `fonts/…`.
    pub fn files(&self) -> Vec<CodeFile<'_>> {
        let mut files = vec![
            CodeFile { path: "index.html".into(), body: CodeFileBody::Text(&self.html) },
            CodeFile { path: "styles.css".into(), body: CodeFileBody::Text(&self.css) },
            CodeFile { path: "tailwind.html".into(), body: CodeFileBody::Text(&self.tailwind) },
        ];
        for file in &self.react {
            files.push(CodeFile { path: format!("react/{}", file.file_name), body: CodeFileBody::Text(&file.source) });
        }
        files.push(CodeFile { path: "react/styles.css".into(), body: CodeFileBody::Text(&self.react_css) });
        for asset in &self.assets {
            files.push(CodeFile { path: format!("assets/{asset}"), body: CodeFileBody::Asset(asset) });
        }
        for font in &self.fonts {
            let body = match &font.body {
                FontBody::Bundled(bytes) => CodeFileBody::Font(bytes),
                FontBody::Asset(asset) => CodeFileBody::Asset(asset),
            };
            files.push(CodeFile { path: format!("fonts/{}", font.file_name), body });
        }
        files
    }
}

/// An element of the intermediate tree.
#[derive(Clone, Debug, PartialEq)]
struct Element {
    class: String,
    tag: Tag,
    /// CSS declarations in the order they are written.
    styles: Vec<(&'static str, String)>,
    attributes: Vec<(&'static str, String)>,
    body: Body,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tag {
    Div,
    Header,
    Nav,
    Main,
    Footer,
    Aside,
    Section,
    Article,
    Button,
    /// A link; its `href` is in the element's attributes.
    A,
    /// `h1` to `h6`.
    Heading(u8),
    P,
    Span,
    Img,
    Video,
    /// Inline SVG markup (`Body::Markup` is the whole `<svg>`).
    Svg,
}

#[derive(Clone, Debug, PartialEq)]
enum Body {
    Children(Vec<Element>),
    Text(String),
    /// Inline markup (links, bold…) already escaped, written as it is.
    Html(String),
    Markup(String),
    Empty,
}

/// How a node's parent places it.
#[derive(Clone, Copy)]
enum Placement<'a> {
    /// The exported root.
    Root,
    /// By `left` / `top` from `origin` (the parent frame's or group's top-left corner, world units).
    Free { origin: V2 },
    /// In the parent's flexbox or grid, with the child's settings there.
    Flow { layout: &'a AutoLayout, settings: ChildLayout },
}

/// A node's size on one axis, as CSS sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Extent {
    Fixed(f32),
    Hug,
    Fill,
}

/// The HTML and CSS of `root` and what is inside it. `palette` gives the project's variables and modes;
/// `project_fonts` the project's fonts, whose copied faces ship in `fonts/` next to the bundled ones.
pub fn export(
    doc: &Document,
    palette: &Palette,
    project_fonts: &[ProjectFont],
    root: Id,
) -> Result<CodeExport, CommandError> {
    export_with(doc, palette, project_fonts, root, &|_| None)
}

/// [`export`], with `image_size` giving the pixel size of a picture file by asset id: an image fill shown at a
/// scale other than 100 % needs it (see [`asset_size_reader`]). Without a size the fill's scale is left out.
pub fn export_with(
    doc: &Document,
    palette: &Palette,
    project_fonts: &[ProjectFont],
    root: Id,
    image_size: &dyn Fn(&str) -> Option<V2>,
) -> Result<CodeExport, CommandError> {
    export_with_assets(doc, palette, project_fonts, root, image_size, &|_| None)
}

/// The bytes of an asset by id (see [`asset_bytes_reader`]).
type AssetReader<'a> = &'a dyn Fn(&str) -> Option<Vec<u8>>;

/// [`export_with`], with `read_asset` giving the bytes of an asset by id: an SVG card is then written as inline
/// `<svg>` markup instead of an `<img>` (see [`asset_bytes_reader`]).
pub fn export_with_assets(
    doc: &Document,
    palette: &Palette,
    project_fonts: &[ProjectFont],
    root: Id,
    image_size: &dyn Fn(&str) -> Option<V2>,
    read_asset: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Result<CodeExport, CommandError> {
    let item = doc.item(root).ok_or_else(|| CommandError(format!("node {root} does not exist on this board")))?;
    if !crate::projection::Scopes::new(doc).selected_roots(doc, &[root]).is_empty() {
        return Err(CommandError("HTML/CSS hand-off does not support Design 3D projection; export a PNG instead".into()));
    }
    if item.parent.is_some() {
        return Err(CommandError(format!("item {root} is stacked in a wall, not a design node")));
    }
    if matches!(&item.kind, ItemKind::Frame(frame) if frame.role == crate::kinds::frame::FrameRole::Slice) {
        return Err(CommandError("export a slice as SVG or a PNG render, not as code".into()));
    }
    let mut children: HashMap<Id, Vec<&Item>> = HashMap::new();
    for child in doc.items.iter().filter(|child| child.parent.is_none() && !child.is_hidden) {
        if let Some(parent) = design_tree::tree_parent(child) {
            children.entry(parent).or_default().push(child);
        }
    }
    let mut builder = Builder::default_for(doc, palette, image_size, read_asset);
    builder.children = children;
    let mut element = builder.element(item, Placement::Root)?;
    let first_mode = palette.modes.first().map(String::as_str);
    if let Some(mode) = palette.board_mode.as_deref().filter(|mode| first_mode != Some(*mode))
        && !element.attributes.iter().any(|(name, _)| *name == "data-mode")
    {
        element.attributes.push(("data-mode", mode.to_owned()));
    }
    // The React export is a second walk over the same design, with its own classes (instances become components).
    let mut react_builder = Builder::default_for(doc, palette, image_size, read_asset);
    react_builder.url_root = "/";
    react_builder.children = react::children_map(doc);
    react_builder.react = Some(react::State::new(doc, &item.name));
    let react = react_builder.react_files(item)?;
    builder.assets.extend(react_builder.assets.iter().cloned());
    builder.fonts.extend(react_builder.fonts.iter().cloned());
    for note in react_builder.notes {
        if !builder.notes.contains(&note) {
            builder.notes.push(note);
        }
    }
    let mut fonts: Vec<FontFile> = Vec::new();
    for (family, weight) in &builder.fonts {
        let face = bundled_face(family, *weight).or_else(|| project_face(project_fonts, family, *weight));
        // Two weights can share the nearest face; the page declares each file once.
        if let Some(face) = face.filter(|face| !fonts.iter().any(|known| known.file_name == face.file_name)) {
            fonts.push(face);
        }
    }
    let page = emit::Page {
        title: &item.name,
        root: &element,
        palette,
        fonts: &fonts,
        uses_links: builder.links_used,
        url_root: "",
    };
    let react_page = emit::Page { uses_links: react_builder.links_used, url_root: "/", ..page };
    let react_roots: Vec<&Element> = react.roots.iter().collect();
    let react_css = emit::stylesheet_of(&react_page, &react_roots, react.component_roots);
    Ok(CodeExport {
        html: emit::html_page(&page),
        css: emit::stylesheet(&page),
        tailwind: emit::tailwind_page(&page),
        assets: builder.assets.into_iter().collect(),
        fonts,
        notes: builder.notes,
        size: item.transform.size,
        react_css,
        react: react.files,
    })
}

/// The picture sizes in a project's `assets/` folder, read from the file headers, for [`export_with`].
pub fn asset_size_reader(assets_dir: std::path::PathBuf) -> impl Fn(&str) -> Option<V2> {
    move |asset| {
        let size = imagesize::size(crate::assets::asset_path(&assets_dir, asset)).ok()?;
        Some(V2 { x: size.width as f32, y: size.height as f32 })
    }
}

/// The bytes of the SVG files in a project's `assets/` folder, for [`export_with_assets`]. Other files, and SVGs
/// over [`crate::svg::MAX_SVG_BYTES`], read as `None`: they stay `<img>`.
pub fn asset_bytes_reader(assets_dir: std::path::PathBuf) -> impl Fn(&str) -> Option<Vec<u8>> {
    move |asset| {
        if !asset.to_ascii_lowercase().ends_with(".svg") {
            return None;
        }
        let path = crate::assets::asset_path(&assets_dir, asset);
        let is_small = std::fs::metadata(&path).ok()?.len() <= crate::svg::MAX_SVG_BYTES as u64;
        is_small.then(|| std::fs::read(path).ok()).flatten()
    }
}

/// The bundled face of `family` nearest `weight`, as a font file.
fn bundled_face(family: &str, weight: u16) -> Option<FontFile> {
    let (family, weight, bytes) = crate::text_metrics::BUNDLED_FACES
        .iter()
        .filter(|(name, _, _)| name.eq_ignore_ascii_case(family))
        .min_by_key(|(_, face_weight, _)| face_weight.abs_diff(weight))?;
    let file_name = format!("{}-{weight}.ttf", family.replace(' ', ""));
    Some(FontFile { family: (*family).to_owned(), weight: *weight, file_name, body: FontBody::Bundled(bytes) })
}

/// The project's copied upright face of `family` nearest `weight`, as a font file named after its asset.
fn project_face(project_fonts: &[ProjectFont], family: &str, weight: u16) -> Option<FontFile> {
    let font = project_fonts.iter().find(|font| font.family.eq_ignore_ascii_case(family))?;
    let face = font.nearest_face(weight, false)?;
    Some(FontFile {
        family: font.family.clone(),
        weight: face.weight,
        file_name: face.asset.clone(),
        body: FontBody::Asset(face.asset.clone()),
    })
}

struct Builder<'a> {
    doc: &'a Document,
    palette: &'a Palette,
    children: HashMap<Id, Vec<&'a Item>>,
    classes: HashMap<String, usize>,
    notes: Vec<CodeNote>,
    assets: BTreeSet<String>,
    fonts: BTreeSet<(String, u16)>,
    /// Pixel size of a picture by asset id (image fills shown at a scale).
    image_size: paint::ImageSize<'a>,
    /// The bytes of an asset by id (an SVG card goes inline).
    read_asset: AssetReader<'a>,
    /// Whether the page has a link, so its stylesheet resets their colour.
    links_used: bool,
    /// How many buttons and links are open around the node being written (their text is a `<span>`), and whether
    /// one of them is a link (the text inside doesn't link again).
    inside_action: usize,
    inside_link: bool,
    count: usize,
    /// What goes before `assets/…` and `fonts/…` in a path: nothing for the pages next to their folders, `/` for the
    /// React files, which sit in `react/` and are served from an app's public folder.
    url_root: &'static str,
    /// Set for the React walk: the components found, and what each element is in JSX (see `react.rs`).
    react: Option<react::State>,
}

impl<'a> Builder<'a> {
    fn default_for(
        doc: &'a Document,
        palette: &'a Palette,
        image_size: paint::ImageSize<'a>,
        read_asset: AssetReader<'a>,
    ) -> Builder<'a> {
        Builder {
            doc,
            palette,
            children: HashMap::new(),
            classes: HashMap::new(),
            notes: Vec::new(),
            assets: BTreeSet::new(),
            fonts: BTreeSet::new(),
            image_size,
            read_asset,
            links_used: false,
            inside_action: 0,
            inside_link: false,
            count: 0,
            url_root: "",
            react: None,
        }
    }

    fn note(&mut self, node: Id, message: impl Into<String>) {
        self.notes.push(CodeNote { node, message: message.into() });
    }

    /// A unique class from the layer name: `sidebar`, `nav-customers`, then `sidebar-2`…
    fn class(&mut self, item: &Item) -> String {
        let mut slug = slug(&item.name);
        if slug.is_empty() || slug.starts_with(|first: char| first.is_ascii_digit()) {
            slug = format!("{}-{slug}", item.kind.label().to_lowercase()).trim_end_matches('-').to_owned();
        }
        let count = self.classes.entry(slug.clone()).or_insert(0);
        *count += 1;
        if *count == 1 { slug } else { format!("{slug}-{count}") }
    }

    fn element(&mut self, item: &'a Item, placement: Placement<'_>) -> Result<Element, CommandError> {
        if self.react.is_some()
            && let Some(usage) = self.component_usage(item, placement)?
        {
            return Ok(usage);
        }
        self.count += 1;
        if self.count > MAX_NODES {
            return Err(CommandError(format!("a code export takes at most {MAX_NODES} nodes")));
        }
        let mut element = Element {
            class: self.class(item),
            tag: Tag::Div,
            styles: Vec::new(),
            attributes: Vec::new(),
            body: Body::Empty,
        };
        if let Some(react) = &mut self.react {
            react.classes.insert(item.id, element.class.clone());
        }
        self.place(&mut element, item, placement);
        match &item.kind {
            ItemKind::Frame(frame) => self.frame(&mut element, item, frame)?,
            ItemKind::Group(_) => self.group(&mut element, item)?,
            ItemKind::Text { .. } => self.text(&mut element, item),
            ItemKind::Rect { radius } => {
                self.box_paint(&mut element, item);
                self.radius(&mut element, item, *radius);
            }
            ItemKind::Ellipse => {
                self.box_paint(&mut element, item);
                element.styles.push(("border-radius", "50%".into()));
            }
            ItemKind::Icon(icon) => self.icon(&mut element, item, &icon.name),
            ItemKind::Media { asset, media: crate::assets::MediaKind::Image | crate::assets::MediaKind::Gif }
                if self.inline_svg(&mut element, item, asset) => {}
            ItemKind::Media { asset, media: crate::assets::MediaKind::Image | crate::assets::MediaKind::Gif } => {
                element.tag = Tag::Img;
                self.radius(&mut element, item, 0.0);
                element.attributes.push(("src", format!("{}assets/{asset}", self.url_root)));
                element.attributes.push(("alt", self.alt_text(item)));
                element.styles.push(("object-fit", "cover".into()));
                element.styles.push(("display", "block".into()));
                self.assets.insert(asset.clone());
            }
            ItemKind::Media { asset, media: crate::assets::MediaKind::Video } => {
                element.tag = Tag::Video;
                element.attributes.push(("src", format!("{}assets/{asset}", self.url_root)));
                // Boolean attributes: an empty value is written as the bare name.
                for name in ["autoplay", "muted", "loop", "playsinline"] {
                    element.attributes.push((name, String::new()));
                }
                element.styles.push(("object-fit", "cover".into()));
                element.styles.push(("display", "block".into()));
                self.assets.insert(asset.clone());
            }
            _ => self.vector(&mut element, item),
        }
        self.effects(&mut element, item);
        // A rectangle whose only paint is a translucent image gives that fade to the element (see `paint.rs`).
        let opacity = item.transform.opacity * paint::image_fill_opacity(item).unwrap_or(1.0);
        if opacity < 1.0 {
            element.styles.push(("opacity", number(opacity)));
        }
        Ok(element)
    }

    // ------------------------------------------------------------- placement

    /// Where the parent puts the node, and its size on each axis.
    fn place(&mut self, element: &mut Element, item: &Item, placement: Placement<'_>) {
        let size = item.transform.size;
        match placement {
            Placement::Root => {
                element.styles.push(("position", "relative".into()));
                self.own_size(element, item, None);
            }
            Placement::Free { origin } => {
                let corner = item.transform.pos - size * 0.5 - origin;
                element.styles.push(("position", "absolute".into()));
                element.styles.push(("left", px(corner.x)));
                element.styles.push(("top", px(corner.y)));
                self.own_size(element, item, None);
                if item.transform.rotation != 0.0 {
                    element.styles.push(("transform", format!("rotate({}rad)", number(item.transform.rotation))));
                }
            }
            Placement::Flow { layout, settings } if layout.direction == Direction::Grid => {
                grid_cell(element, item, layout, &settings);
            }
            Placement::Flow { layout, settings } => {
                let is_horizontal = layout.direction != Direction::Vertical;
                let (main, cross) = if is_horizontal { (0, 1) } else { (1, 0) };
                let extents = [extent(item, &settings, 0), extent(item, &settings, 1)];
                let main_property = if is_horizontal { "width" } else { "height" };
                let cross_property = if is_horizontal { "height" } else { "width" };
                match extents[main] {
                    Extent::Fill => {
                        element.styles.push(("flex", "1 1 0px".into()));
                        element.styles.push((if is_horizontal { "min-width" } else { "min-height" }, "0".into()));
                    }
                    Extent::Fixed(length) => {
                        element.styles.push((main_property, px(length)));
                        element.styles.push(("flex-shrink", "0".into()));
                    }
                    Extent::Hug => element.styles.push(("flex-shrink", "0".into())),
                }
                match extents[cross] {
                    Extent::Fill => element.styles.push(("align-self", "stretch".into())),
                    Extent::Fixed(length) => element.styles.push((cross_property, px(length))),
                    Extent::Hug => {}
                }
                limits(element, &settings);
            }
        }
    }

    /// Width and height for a node its parent doesn't size: fixed axes in `px`, hugging ones left to the content.
    fn own_size(&self, element: &mut Element, item: &Item, settings: Option<&ChildLayout>) {
        let settings = settings.copied().unwrap_or_default();
        for (axis, property) in [(0, "width"), (1, "height")] {
            if let Extent::Fixed(_) | Extent::Fill = extent(item, &settings, axis) {
                let length = if axis == 0 { item.transform.size.x } else { item.transform.size.y };
                element.styles.push((property, px(length)));
            }
        }
    }

    // ------------------------------------------------------------- kinds

    fn frame(&mut self, element: &mut Element, item: &'a Item, frame: &Frame) -> Result<(), CommandError> {
        if !element.styles.iter().any(|(name, _)| *name == "position") {
            element.styles.push(("position", "relative".into()));
        }
        if let Some(layout) = &frame.layout {
            self.layout(element, item, layout);
        }
        self.box_paint(element, item);
        self.radius(element, item, frame.radius);
        if frame.clips_content {
            element.styles.push(("overflow", "hidden".into()));
        }
        if let Some(mode) = &frame.variable_mode {
            element.attributes.push(("data-mode", mode.clone()));
        }
        let opened = self.open_container(element, item);
        let origin = item.transform.pos - item.transform.size * 0.5;
        let mut children = Vec::new();
        for child in self.children.get(&item.id).cloned().unwrap_or_default() {
            let settings = frame.children.get(&child.id).copied().unwrap_or_default();
            let placement = match &frame.layout {
                Some(layout) if !settings.is_absolute => Placement::Flow { layout, settings },
                _ => Placement::Free { origin },
            };
            children.push(self.element(child, placement)?);
        }
        element.body = Body::Children(children);
        self.close_container(element, opened);
        Ok(())
    }

    fn group(&mut self, element: &mut Element, item: &'a Item) -> Result<(), CommandError> {
        if !element.styles.iter().any(|(name, _)| *name == "position") {
            element.styles.push(("position", "relative".into()));
        }
        // Members are placed from the group's corner; a group has no paint of its own.
        let opened = self.open_container(element, item);
        let origin = item.transform.pos - item.transform.size * 0.5;
        let mut children = Vec::new();
        for child in self.children.get(&item.id).cloned().unwrap_or_default() {
            children.push(self.element(child, Placement::Free { origin })?);
        }
        element.body = Body::Children(children);
        self.close_container(element, opened);
        Ok(())
    }

    fn layout(&mut self, element: &mut Element, item: &Item, layout: &AutoLayout) {
        let tokens = item.tokens.clone().unwrap_or_default();
        let gap = self.length(layout.gap, tokens.gap.as_deref());
        let styles = &mut element.styles;
        if layout.direction == Direction::Grid {
            styles.push(("display", "grid".into()));
            styles.push(("grid-template-columns", tracks(&layout.columns, Track::Fraction(1.0))));
            if !layout.rows.is_empty() {
                styles.push(("grid-template-rows", tracks(&layout.rows, Track::Hug)));
            }
            styles.push(("column-gap", gap));
            styles.push(("row-gap", px(layout.line_gap)));
            styles.push(("justify-items", "start".into()));
            styles.push(("align-items", "start".into()));
        } else {
            let is_horizontal = layout.direction != Direction::Vertical;
            styles.push(("display", "flex".into()));
            styles.push(("flex-direction", if is_horizontal { "row" } else { "column" }.into()));
            if layout.direction == Direction::Wrap {
                styles.push(("flex-wrap", "wrap".into()));
                styles.push(("row-gap", px(layout.line_gap)));
                styles.push(("column-gap", gap));
            } else {
                styles.push(("gap", gap));
            }
            let (along, across) =
                if is_horizontal { (layout.align_x, layout.align_y) } else { (layout.align_y, layout.align_x) };
            let justify = match layout.distribution {
                Distribution::SpaceBetween => "space-between",
                Distribution::SpaceAround => "space-around",
                Distribution::SpaceEvenly => "space-evenly",
                Distribution::Packed => flex_place(along),
            };
            styles.push(("justify-content", justify.into()));
            let align_items = if layout.is_baseline_aligned && is_horizontal { "baseline" } else { flex_place(across) };
            styles.push(("align-items", align_items.into()));
        }
        let padding = layout.padding;
        let value = match tokens.padding.as_deref() {
            Some(name) => self.variable(name),
            None => [padding.top, padding.right, padding.bottom, padding.left].map(px).join(" "),
        };
        if value != "0px 0px 0px 0px" {
            element.styles.push(("padding", value));
        }
    }

    fn radius(&mut self, element: &mut Element, item: &Item, radius: f32) {
        // Corners that differ (or an image's, which has no radius of its own) are `border-radius` with one value per
        // corner, clockwise from the top left.
        if let Some(radii) = item.corners {
            if radii.is_uniform() {
                if radii.top_left > 0.0 {
                    element.styles.push(("border-radius", px(radii.top_left)));
                }
            } else {
                let values = [radii.top_left, radii.top_right, radii.bottom_right, radii.bottom_left].map(px);
                element.styles.push(("border-radius", values.join(" ")));
            }
            return;
        }
        let binding = item.tokens.as_ref().and_then(|tokens| tokens.radius.clone());
        if radius > 0.0 || binding.is_some() {
            let value = self.length(radius, binding.as_deref());
            element.styles.push(("border-radius", value));
        }
    }

    fn text(&mut self, element: &mut Element, item: &Item) {
        let ItemKind::Text { text, font_size } = &item.kind else { return };
        let tokens = item.tokens.clone().unwrap_or_default();
        let typeface = item.typeface.clone().unwrap_or_default();
        let typography = &typeface.typography;
        let family = typeface.family.clone().unwrap_or_else(|| DEFAULT_FAMILY.to_owned());
        self.fonts.insert((family.clone(), typeface.weight));
        let setting = design_text::setting(item);
        let line_height = setting.as_ref().map_or(*font_size * 1.43, |setting| setting.line_height);
        let letter_spacing = setting.as_ref().map_or(0.0, |setting| setting.letter_spacing);
        let styles = vec![
            ("margin", "0".to_owned()),
            ("font-family", format!("\"{}\", sans-serif", family.replace(['"', '\\', '<', '>'], ""))),
            ("font-size", self.length(*font_size, tokens.font_size.as_deref())),
            ("font-weight", typeface.weight.to_string()),
            ("line-height", px(line_height)),
            ("color", self.color(item.style.text_color, tokens.color.as_deref())),
        ];
        element.styles.extend(styles);
        if letter_spacing != 0.0 {
            element.styles.push(("letter-spacing", px(letter_spacing)));
        }
        let align = match typography.align {
            TextAlign::Left => None,
            TextAlign::Center => Some("center"),
            TextAlign::Right => Some("right"),
            TextAlign::Justify => Some("justify"),
        };
        if let Some(align) = align {
            element.styles.push(("text-align", align.into()));
        }
        let case = match typography.case {
            TextCase::Original => None,
            TextCase::Upper => Some("uppercase"),
            TextCase::Lower => Some("lowercase"),
            TextCase::Title => Some("capitalize"),
        };
        if let Some(case) = case {
            element.styles.push(("text-transform", case.into()));
        }
        if typography.is_italic {
            element.styles.push(("font-style", "italic".into()));
        }
        let wraps = design_text::resize(item) != TextResize::AutoWidth;
        element.styles.push(("white-space", if wraps { "pre-wrap" } else { "pre" }.into()));
        if let Some(lines) = typography.max_lines {
            element.styles.push(("display", "-webkit-box".into()));
            element.styles.push(("-webkit-line-clamp", lines.to_string()));
            element.styles.push(("-webkit-box-orient", "vertical".into()));
            element.styles.push(("overflow", "hidden".into()));
        } else if design_text::resize(item) == TextResize::Fixed && typography.vertical_align != VerticalAlign::Top {
            let place = if typography.vertical_align == VerticalAlign::Middle { "center" } else { "flex-end" };
            element.styles.push(("display", "flex".into()));
            element.styles.push(("flex-direction", "column".into()));
            element.styles.push(("justify-content", place.into()));
        }
        self.text_fills(element, item);
        self.text_body(element, item, text);
    }

    fn icon(&mut self, element: &mut Element, item: &Item, name: &str) {
        let Some(content) = crate::kinds::icon::svg_content(name) else {
            self.note(item.id, format!("no Phosphor icon `{name}`"));
            return;
        };
        let side = crate::kinds::icon::VIEW_BOX_SIDE;
        let binding = item.tokens.as_ref().and_then(|tokens| tokens.color.clone());
        let color = self.color(item.style.fill, binding.as_deref());
        element.tag = Tag::Svg;
        element.styles.push(("color", color));
        element.styles.push(("display", "block".into()));
        element.body = Body::Markup(format!(
            r#"<svg class="{}" viewBox="0 0 {side} {side}" fill="currentColor" aria-hidden="true">{content}</svg>"#,
            element.class
        ));
    }

    /// An SVG file as inline markup instead of an `<img>` (C12.1): the page then styles it, and the file needs no
    /// copy in `assets/`. Whether it was written; `false` leaves the picture to the `<img>` path (no reader, a
    /// file that isn't SVG, or one that can't be read, which says so in the notes).
    fn inline_svg(&mut self, element: &mut Element, item: &Item, asset: &str) -> bool {
        if !asset.to_ascii_lowercase().ends_with(".svg") {
            return false;
        }
        let Some(bytes) = (self.read_asset)(asset) else { return false };
        match crate::svg::inline(&bytes) {
            Ok(inline) => {
                element.tag = Tag::Svg;
                element.body = Body::Markup(inline.markup(&element.class));
                element.styles.push(("display", "block".into()));
                true
            }
            Err(error) => {
                self.note(item.id, format!("SVG `{asset}` could not be inlined ({}); it stays an image", error.0));
                false
            }
        }
    }

    /// Polygons, paths and anything else with an SVG form: its SVG export, inline.
    fn vector(&mut self, element: &mut Element, item: &Item) {
        let read_nothing = |_: &str| None;
        match super::svg::export(self.doc, &[item.id], &read_nothing) {
            Ok(export) => {
                let svg = export.svg.replacen("<svg ", &format!(r#"<svg class="{}" "#, element.class), 1);
                element.tag = Tag::Svg;
                element.styles.push(("display", "block".into()));
                element.body = Body::Markup(svg);
            }
            Err(error) if matches!(item.kind, ItemKind::Polygon(_) | ItemKind::Path { .. }) => {
                self.note(item.id, format!("left out: {}", error.0));
            }
            // A Draft card (note, link, table…) inside a design: it stays an empty box of its size, so the layout
            // around it holds.
            Err(_) => self.note(
                item.id,
                format!("a {} card has no code form, so it is an empty box of its size (use text, a frame or an image)", item.kind.label()),
            ),
        }
    }

    // ------------------------------------------------------------- values

    fn variable(&self, name: &str) -> String {
        format!("var(--{})", emit::variable_name(name))
    }

    fn color(&self, color: Rgba, binding: Option<&str>) -> String {
        match binding.filter(|name| self.palette.variables.contains_key(*name)) {
            Some(name) => self.variable(name),
            None => css_color(color),
        }
    }

    fn length(&self, value: f32, binding: Option<&str>) -> String {
        match binding.filter(|name| self.palette.variables.contains_key(*name)) {
            Some(name) => self.variable(name),
            None => px(value),
        }
    }
}

/// A child's cell in a CSS grid: its column and row (with spans), and its size and alignment in the cell.
fn grid_cell(element: &mut Element, item: &Item, layout: &AutoLayout, settings: &ChildLayout) {
    let cell = settings.grid.unwrap_or_default();
    let span = |start: Option<u16>, count: u16| match start {
        Some(start) => format!("{} / span {}", u32::from(start) + 1, count.max(1)),
        None => format!("span {}", count.max(1)),
    };
    element.styles.push(("grid-column", span(cell.column, cell.column_span)));
    if cell.row.is_some() || cell.row_span > 1 {
        element.styles.push(("grid-row", span(cell.row, cell.row_span)));
    }
    let axes = [
        ("width", "justify-self", cell.align_x.unwrap_or(layout.align_x)),
        ("height", "align-self", cell.align_y.unwrap_or(layout.align_y)),
    ];
    for (axis, (size_property, self_property, place)) in axes.into_iter().enumerate() {
        match extent(item, settings, axis) {
            Extent::Fill => element.styles.push((self_property, "stretch".into())),
            Extent::Fixed(length) => {
                element.styles.push((size_property, px(length)));
                element.styles.push((self_property, grid_place(place).into()));
            }
            Extent::Hug => element.styles.push((self_property, grid_place(place).into())),
        }
    }
    element.styles.push(("min-width", "0".into()));
    limits(element, settings);
}

/// The node's size on `axis` (0 = width) as CSS should write it.
fn extent(item: &Item, settings: &ChildLayout, axis: usize) -> Extent {
    let sizing = if axis == 0 { settings.width } else { settings.height };
    let length = if axis == 0 { item.transform.size.x } else { item.transform.size.y };
    match sizing {
        Sizing::Fill => return Extent::Fill,
        Sizing::Hug => return Extent::Hug,
        Sizing::Fixed => {}
    }
    if matches!(item.kind, ItemKind::Text { .. }) {
        let resize = design_text::resize(item);
        let hugs = match axis {
            0 => resize == TextResize::AutoWidth,
            _ => resize != TextResize::Fixed,
        };
        return if hugs { Extent::Hug } else { Extent::Fixed(length) };
    }
    if let ItemKind::Frame(Frame { layout: Some(layout), .. }) = &item.kind {
        let own = if axis == 0 { layout.width } else { layout.height };
        if own == FrameSizing::Hug {
            return Extent::Hug;
        }
    }
    Extent::Fixed(length)
}

fn limits(element: &mut Element, settings: &ChildLayout) {
    let limits = [
        ("min-width", settings.min_width),
        ("max-width", settings.max_width),
        ("min-height", settings.min_height),
        ("max-height", settings.max_height),
    ];
    for (property, value) in limits {
        if let Some(value) = value.filter(|value| *value > 0.0) {
            element.styles.push((property, px(value)));
        }
    }
}

fn tracks(tracks: &[Track], default: Track) -> String {
    let listed = if tracks.is_empty() { vec![default] } else { tracks.to_vec() };
    listed
        .iter()
        .map(|track| match track {
            Track::Fixed(size) => px(*size),
            Track::Fraction(share) => format!("minmax(0, {}fr)", number(*share)),
            Track::Hug => "auto".into(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn flex_place(place: Place) -> &'static str {
    match place {
        Place::Start => "flex-start",
        Place::Center => "center",
        Place::End => "flex-end",
    }
}

fn grid_place(place: Place) -> &'static str {
    match place {
        Place::Start => "start",
        Place::Center => "center",
        Place::End => "end",
    }
}

/// `#RRGGBB`, `#RRGGBBAA` or `transparent`.
fn css_color(color: Rgba) -> String {
    match design_tree::hex(color).as_str() {
        "none" => "transparent".into(),
        hex => hex.to_owned(),
    }
}

/// A number without float noise: two decimals at most, no trailing zeros.
fn number(value: f32) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    let text = format!("{rounded:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".into() } else { text.to_owned() }
}

fn px(value: f32) -> String {
    format!("{}px", number(value))
}

/// Lowercase ASCII letters, digits and single dashes: `Nav/Customers` → `nav-customers`.
fn slug(name: &str) -> String {
    let mut slug = String::new();
    for character in name.chars() {
        if character.is_ascii_alphanumeric() {
            slug.push(character.to_ascii_lowercase());
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
    }
    slug.trim_end_matches('-').to_owned()
}

#[cfg(test)]
mod tests;

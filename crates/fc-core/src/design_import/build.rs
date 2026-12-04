//! Pieces both readers use: the list of what was dropped, a layer's look (fills, stroke, effects, corners) as
//! `design_apply` properties, node specs, fonts from file names and pen paths boxed for Design.

use super::{Fixup, ImportError, MAX_NODES, PathData};
use crate::corners::{CornerRadiiUpdate, MAX_RADIUS};
use crate::design_tree::apply::{ComponentSpec, MAX_NEW_NODES};
use crate::design_tree::spec::{ColorValue, Dimension, NumberValue};
use crate::design_tree::{NodeProps, NodeSpec, NodeType};
use crate::math::{V2, v2};
use crate::model::{Item, PathPoint, Rgba};
use crate::paint::{Effect, EffectKind, Fill, FillKind, MAX_BLUR, MAX_LAYERS, MAX_OFFSET};
use crate::vector::MAX_POINTS;
use std::collections::BTreeMap;

/// Most different things the list of dropped parts names; the rest count as "other things".
const MAX_NOTE_KINDS: usize = 200;
/// Longest a line of the list is (characters). Names come from the file.
const MAX_NOTE_CHARS: usize = 120;
/// Sizes and positions `design_apply` accepts (world units).
const MAX_COORDINATE: f32 = 1_000_000.0;
/// Smallest size a node is given; `design_apply` refuses zero.
const MIN_SIDE: f32 = 1.0;
/// Longest text a text layer keeps (characters).
const MAX_TEXT_CHARS: usize = 50_000;
/// Longest layer name and font family kept (characters).
const MAX_NAME_CHARS: usize = 120;
const MAX_FAMILY_CHARS: usize = 60;
/// A rotation smaller than this is not worth a fixup (degrees).
const MIN_ROTATION: f32 = 0.01;
/// Handles that differ by less than this from a mirror count as mirrored (world units).
const HANDLE_TOLERANCE: f32 = 1.0;

/// What the reader left out or simplified, counted by kind: `3 × clipping masks`.
#[derive(Default)]
pub(super) struct Notes {
    counts: BTreeMap<String, usize>,
}

impl Notes {
    pub(super) fn add(&mut self, what: &str) {
        self.add_many(what, 1);
    }

    pub(super) fn add_many(&mut self, what: &str, count: usize) {
        if count == 0 {
            return;
        }
        let what: String = what.chars().take(MAX_NOTE_CHARS).collect();
        let is_new = !self.counts.contains_key(&what);
        let key = if is_new && self.counts.len() >= MAX_NOTE_KINDS { "other things".to_owned() } else { what };
        *self.counts.entry(key).or_default() += count;
    }

    pub(super) fn lines(&self) -> Vec<String> {
        self.counts.iter().map(|(what, count)| format!("{count} × {what}")).collect()
    }
}

/// The state of one import while its layers are converted: what is dropped, the fixups, key numbers and the node
/// budgets.
pub(super) struct Ctx {
    pub notes: Notes,
    /// Fixups of the page being converted; [`Ctx::take_fixups`] hands them over when it is done.
    fixups: BTreeMap<String, Fixup>,
    next_key: u32,
    total_nodes: usize,
    layer_nodes: usize,
}

impl Ctx {
    pub(super) fn new() -> Ctx {
        Ctx { notes: Notes::default(), fixups: BTreeMap::new(), next_key: 0, total_nodes: 0, layer_nodes: 0 }
    }

    /// A key for a node that needs a fixup. Unique over the whole import.
    fn key(&mut self) -> String {
        self.next_key += 1;
        format!("fx-{}", self.next_key)
    }

    pub(super) fn take_fixups(&mut self) -> BTreeMap<String, Fixup> {
        std::mem::take(&mut self.fixups)
    }

    /// Starts counting the nodes of a new top-level layer: one `design_apply` call takes a whole layer, and a call
    /// creates at most `MAX_NEW_NODES` nodes.
    pub(super) fn begin_layer(&mut self) {
        self.layer_nodes = 0;
    }

    /// Whether one more node fits the budgets. A layer that doesn't fit is dropped and counted.
    pub(super) fn take_node(&mut self) -> bool {
        if self.total_nodes >= MAX_NODES || self.layer_nodes >= MAX_NEW_NODES {
            self.notes.add("layers over the size limit");
            return false;
        }
        self.total_nodes += 1;
        self.layer_nodes += 1;
        true
    }

    /// Turns `spec` by `degrees` (clockwise on screen) about its centre once it exists.
    pub(super) fn rotate(&mut self, spec: &mut NodeSpec, degrees: f32) {
        if !degrees.is_finite() || degrees.abs() < MIN_ROTATION {
            return;
        }
        let key = self.key_of(spec);
        self.fixups.entry(key).or_default().rotation_degrees = Some(degrees);
    }

    /// Makes `spec` (a rectangle of the path's box) the pen path `path` once it exists.
    pub(super) fn make_path(&mut self, spec: &mut NodeSpec, path: PathData) {
        let key = self.key_of(spec);
        self.fixups.entry(key).or_default().path = Some(path);
    }

    fn key_of(&mut self, spec: &mut NodeSpec) -> String {
        if let Some(key) = &spec.key {
            return key.clone();
        }
        let key = self.key();
        spec.key = Some(key.clone());
        key
    }
}

/// Whether a page called `name` is one of the pages asked for: every page when `only_pages` is empty, else the ones
/// it names (case-insensitive).
pub(super) fn is_wanted(only_pages: &[String], name: &str) -> bool {
    only_pages.is_empty() || only_pages.iter().any(|asked| asked.trim().eq_ignore_ascii_case(name.trim()))
}

/// The error for an import that made no page: the pages asked for aren't in the file (`names` are the file's).
pub(super) fn no_pages(only_pages: &[String], names: &[String]) -> ImportError {
    ImportError::NoSuchPage { asked: only_pages.join(", "), available: names.join(", ") }
}

/// A page name that `design_page_create` accepts: trimmed, not empty, not absurdly long.
pub(super) fn page_name(name: &str, index: usize) -> String {
    let name: String = name.trim().chars().take(MAX_NAME_CHARS).collect();
    if name.is_empty() { format!("Page {}", index + 1) } else { name }
}

/// The words of a text layer, cut at `MAX_TEXT_CHARS` (counted in `notes` when they were).
pub(super) fn clip_text(text: &str, notes: &mut Notes) -> String {
    if text.chars().nth(MAX_TEXT_CHARS).is_none() {
        return text.to_owned();
    }
    notes.add("text longer than 50 000 characters (cut)");
    text.chars().take(MAX_TEXT_CHARS).collect()
}

/// `value` when it is a number, else 0.
pub(super) fn finite(value: f32) -> f32 {
    if value.is_finite() { value } else { 0.0 }
}

/// A colour from channels in 0..=1.
pub(super) fn rgba(red: f32, green: f32, blue: f32, alpha: f32) -> Rgba {
    let byte = |channel: f32| (finite(channel).clamp(0.0, 1.0) * 255.0).round() as u8;
    Rgba([byte(red), byte(green), byte(blue), byte(alpha)])
}

/// The look of a layer: what `design_apply` is told as `fill`, `fills`, `stroke`, `effects`, `radius` and `opacity`.
#[derive(Clone, Default)]
pub(super) struct Look {
    /// Bottom to top, visible ones only.
    pub fills: Vec<Fill>,
    pub stroke: Option<(Rgba, f32)>,
    pub effects: Vec<Effect>,
    /// Top left, top right, bottom right, bottom left.
    pub radii: Option<[f32; 4]>,
    pub opacity: Option<f32>,
}

impl Look {
    /// Brings the look within what `design_apply` accepts: at most `MAX_LAYERS` fills and effects, blur and offsets
    /// within their ranges. A value past a limit would refuse the whole layer.
    pub(super) fn limit(&mut self) {
        self.fills.truncate(MAX_LAYERS);
        self.effects.truncate(MAX_LAYERS);
        let blur = |value: f32| finite(value).clamp(0.0, MAX_BLUR);
        let offset = |value: f32| finite(value).clamp(-MAX_OFFSET, MAX_OFFSET);
        for effect in &mut self.effects {
            match &mut effect.kind {
                EffectKind::DropShadow(shadow) | EffectKind::InnerShadow(shadow) => {
                    shadow.offset = v2(offset(shadow.offset.x), offset(shadow.offset.y));
                    shadow.spread = offset(shadow.spread);
                    shadow.blur = blur(shadow.blur);
                }
                EffectKind::LayerBlur { radius } | EffectKind::BackgroundBlur { radius } => *radius = blur(*radius),
            }
        }
    }

    /// Sets the properties of `props` this look decides.
    pub(super) fn apply_to(self, props: &mut NodeProps) {
        let plain = match self.fills.as_slice() {
            [only] => plain_solid(only),
            _ => None,
        };
        match plain {
            Some(color) => props.fill = Some(ColorValue::Rgba(color.0)),
            None => {
                // A new shape or frame starts filled, so "no fill" has to be said.
                props.fill = Some(ColorValue::Rgba(Rgba::TRANSPARENT.0));
                if !self.fills.is_empty() {
                    props.fills = Some(self.fills);
                }
            }
        }
        if let Some((color, width)) = self.stroke {
            props.stroke = Some(ColorValue::Rgba(color.0));
            props.stroke_width = Some(NumberValue::Number(finite(width).clamp(0.0, 1_000.0)));
        }
        if !self.effects.is_empty() {
            props.effects = Some(self.effects);
        }
        if let Some([top_left, top_right, bottom_right, bottom_left]) = self.radii {
            let radii = [top_left, top_right, bottom_right, bottom_left]
                .map(|radius| finite(radius).clamp(0.0, MAX_RADIUS));
            if radii.iter().all(|radius| *radius == radii[0]) {
                if radii[0] > 0.0 {
                    props.radius = Some(NumberValue::Number(radii[0]));
                }
            } else {
                props.corner_radii = Some(CornerRadiiUpdate {
                    top_left: Some(radii[0]),
                    top_right: Some(radii[1]),
                    bottom_right: Some(radii[2]),
                    bottom_left: Some(radii[3]),
                });
            }
        }
        props.opacity = self.opacity.filter(|opacity| *opacity < 0.999).map(|opacity| opacity.clamp(0.0, 1.0));
    }
}

/// The colour of a fill that is one opaque solid layer, which `fill` says on its own.
fn plain_solid(fill: &Fill) -> Option<Rgba> {
    match &fill.kind {
        FillKind::Solid { color } if fill.is_visible && (fill.opacity - 1.0).abs() < 0.001 => Some(*color),
        FillKind::Solid { .. } | FillKind::Linear { .. } | FillKind::Radial { .. } | FillKind::Angular { .. }
        | FillKind::Image { .. } => None,
    }
}

/// A node with a name and properties, and no children.
pub(super) fn node(node_type: NodeType, name: &str, mut props: NodeProps) -> NodeSpec {
    let name: String = name.trim().chars().take(MAX_NAME_CHARS).collect();
    props.name = if name.is_empty() { None } else { Some(name) };
    NodeSpec { node_type, key: None, props, children: Vec::new(), component: ComponentSpec::default() }
}

/// Puts the box of a layer into `props`: its top-left corner in the parent's space and its size.
pub(super) fn set_box(props: &mut NodeProps, x: f32, y: f32, width: f32, height: f32) {
    props.x = Some(finite(x).clamp(-MAX_COORDINATE, MAX_COORDINATE));
    props.y = Some(finite(y).clamp(-MAX_COORDINATE, MAX_COORDINATE));
    props.width = Some(Dimension::Fixed(finite(width).clamp(MIN_SIDE, MAX_COORDINATE)));
    props.height = Some(Dimension::Fixed(finite(height).clamp(MIN_SIDE, MAX_COORDINATE)));
}

/// A pen path boxed for Design: the rectangle's box that stands for it, and the path in the box's space.
pub(super) struct PlacedPath {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub path: PathData,
}

/// Boxes a path drawn in its layer's own space. The box is the path's bounds (as `ItemKind::Path` expects), and
/// `to_parent` takes a point of the layer's space to its parent's, so a rotated layer's box lands where its
/// centre really is and the later rotation turns it about that centre. `None` for a path with fewer than two
/// points, more than `MAX_POINTS`, or a point that isn't a number.
pub(super) fn place_path(
    points: Vec<PathPoint>,
    closed: bool,
    to_parent: impl Fn(V2) -> V2,
) -> Option<PlacedPath> {
    let is_finite = |point: &V2| point.x.is_finite() && point.y.is_finite();
    if points.len() < 2 || points.len() > MAX_POINTS {
        return None;
    }
    if !points.iter().all(|point| is_finite(&point.p) && is_finite(&point.handle)) {
        return None;
    }
    let outline = Item::path_outline(&points, closed);
    let first = *outline.first()?;
    let (mut low, mut high) = (first, first);
    for point in &outline {
        low = low.min(*point);
        high = high.max(*point);
    }
    let centre = (low + high) * 0.5;
    let size = (high - low).max(v2(MIN_SIDE, MIN_SIDE));
    let middle = to_parent(centre);
    let points = points.into_iter().map(|point| PathPoint { p: point.p - centre, handle: point.handle }).collect();
    Some(PlacedPath {
        x: middle.x - size.x * 0.5,
        y: middle.y - size.y * 0.5,
        width: size.x,
        height: size.y,
        path: PathData { points, closed },
    })
}

/// The rectangle that stands for a pen path until its fixup turns it into one.
pub(super) fn path_node(ctx: &mut Ctx, name: &str, placed: PlacedPath, look: Look, rotation_degrees: f32) -> NodeSpec {
    let mut props = NodeProps::default();
    set_box(&mut props, placed.x, placed.y, placed.width, placed.height);
    look.apply_to(&mut props);
    let mut spec = node(NodeType::Rect, name, props);
    ctx.make_path(&mut spec, placed.path);
    ctx.rotate(&mut spec, rotation_degrees);
    spec
}

/// Whether the handles of a path point and its neighbour's mirror agree: our paths keep one handle per point (the
/// incoming one mirrors the outgoing one), so a point whose two handles differ is drawn a little differently.
pub(super) fn is_mirrored(outgoing: V2, incoming: V2) -> bool {
    (incoming + outgoing).length() <= HANDLE_TOLERANCE
}

/// The family and weight of a font from its PostScript name (`Helvetica-Bold`, `SFProText-Semibold`).
// ponytail: splits CamelCase into words ("SFProText" is "SF Pro Text"), which breaks names like ABeeZee; a lookup of
// the installed fonts' PostScript names would be exact.
pub(super) fn font_from_postscript(postscript: &str) -> (String, u16) {
    let (family, style) = postscript.rsplit_once('-').unwrap_or((postscript, ""));
    (spaced_family(family), weight_of(style))
}

/// A family name cut to `MAX_FAMILY_CHARS` and without control characters.
pub(super) fn clean_family(family: &str) -> String {
    family.chars().filter(|character| !character.is_control()).take(MAX_FAMILY_CHARS).collect::<String>()
}

fn spaced_family(family: &str) -> String {
    let characters: Vec<char> = family.chars().collect();
    let mut spaced = String::with_capacity(family.len() + 4);
    for (index, character) in characters.iter().enumerate() {
        let previous = index.checked_sub(1).and_then(|before| characters.get(before));
        let next = characters.get(index + 1);
        let starts_word = character.is_uppercase()
            && match previous {
                Some(before) if before.is_lowercase() => true,
                Some(before) if before.is_uppercase() => next.is_some_and(|after| after.is_lowercase()),
                _ => false,
            };
        if starts_word {
            spaced.push(' ');
        }
        spaced.push(*character);
    }
    clean_family(&spaced)
}

/// A CSS weight from a style name (`Bold`, `Semi Bold`, `ExtraLight`); regular when nothing matches.
pub(super) fn weight_of(style: &str) -> u16 {
    let style: String = style.chars().filter(|character| !character.is_whitespace()).collect::<String>().to_lowercase();
    // Longer words first: "semibold" holds "bold" and "extralight" holds "light".
    const WEIGHTS: [(&str, u16); 18] = [
        ("extrablack", 900),
        ("ultrablack", 900),
        ("black", 900),
        ("heavy", 900),
        ("extrabold", 800),
        ("ultrabold", 800),
        ("semibold", 600),
        ("demibold", 600),
        ("bold", 700),
        ("medium", 500),
        ("extralight", 200),
        ("ultralight", 200),
        ("hairline", 100),
        ("thin", 100),
        ("light", 300),
        ("regular", 400),
        ("book", 400),
        ("roman", 400),
    ];
    WEIGHTS.iter().find(|(word, _)| style.contains(word)).map_or(400, |(_, weight)| *weight)
}

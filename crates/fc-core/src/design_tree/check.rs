//! What looks wrong in a design, found without a picture (`design_check`, and `problems` in `design_read`):
//! text that overflows its box, nodes clipped by their frame or outside their parent, partial overlaps between
//! siblings placed by hand, fonts that aren't installed, unknown icons, and text whose contrast with what is under
//! it is below WCAG AA (4.5:1, or 3:1 for large text).
//!
//! Hidden nodes, and what is inside hidden frames, are skipped. Numbers in messages are world units.

use super::text;
use crate::kinds::frame::{self, Frame};
use crate::math::{Aabb, V2};
use crate::model::{Document, Id, Item, ItemKind, Rgba};
use crate::typography::TextResize;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Slack before a box counts as past an edge (world units), so float noise isn't reported.
const TOLERANCE: f32 = 0.5;
/// WCAG AA contrast for text, and for large text (24 px, or 18.66 px at semibold and above).
const MIN_CONTRAST: f32 = 4.5;
const MIN_CONTRAST_LARGE: f32 = 3.0;
const LARGE_TEXT: f32 = 24.0;
const LARGE_BOLD_TEXT: f32 = 18.66;
/// Ratios within this of the minimum pass, so rounding in a shown ratio doesn't flag a colour that reads 4.50.
const CONTRAST_SLACK: f32 = 0.005;
/// Most siblings compared for overlaps in one frame (the check is pairwise).
const MAX_OVERLAP_SIBLINGS: usize = 300;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProblemKind {
    /// A fixed-size text box is too small for its text.
    TextOverflow,
    /// Part (or all) of the node is cut off by a frame that clips.
    Clipped,
    /// The node sticks out of a parent frame that doesn't clip.
    OutsideParent,
    /// Two siblings placed by hand cover part of each other.
    Overlap,
    /// The text's font isn't bundled, installed on this computer or carried by the project; it is drawn in Inter.
    MissingFont,
    /// The icon's name isn't a Phosphor icon.
    MissingIcon,
    /// Text contrast with what is under it is below WCAG AA.
    LowContrast,
    /// Two variants of a component set have the same values, so an instance can't tell them apart.
    DuplicateVariant,
}

/// One problem of one node.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Problem {
    pub node: Id,
    pub kind: ProblemKind,
    pub message: String,
}

/// The problems of the nodes under `roots` (every node when `None`), in stacking order.
pub fn problems(doc: &Document, roots: Option<&[Id]>) -> Vec<Problem> {
    let parents = frame::parents(doc);
    let hidden = frame::hidden_content(doc);
    let scope: Option<HashSet<Id>> = roots.map(|roots| {
        roots.iter().flat_map(|root| super::subtree(doc, *root)).collect()
    });
    let mut found = Vec::new();
    for (index, item) in doc.items.iter().enumerate() {
        let is_in_scope = scope.as_ref().is_none_or(|scope| scope.contains(&item.id));
        if !is_in_scope || item.is_hidden || hidden.contains(&item.id) || item.parent.is_some() {
            continue;
        }
        let mut add = |kind: ProblemKind, message: String| found.push(Problem { node: item.id, kind, message });
        if let Some((kind, message)) = text_problem(item) {
            add(kind, message);
        }
        if let ItemKind::Icon(icon) = &item.kind
            && crate::kinds::icon::svg(&icon.name).is_none()
        {
            add(ProblemKind::MissingIcon, format!("no Phosphor icon `{}`", icon.name));
        }
        if let Some((kind, message)) = edge_problem(doc, &parents, item) {
            add(kind, message);
        }
        if let Some(message) = contrast_problem(doc, index, item) {
            add(ProblemKind::LowContrast, message);
        }
    }
    found.extend(overlaps(doc, &hidden, scope.as_ref()));
    found.extend(duplicate_variants(doc, scope.as_ref()));
    found
}

/// A warning on each component set whose variants repeat a combination of values. The set is not refused: the
/// first variant with a combination is the one an instance picks.
fn duplicate_variants(doc: &Document, scope: Option<&HashSet<Id>>) -> Vec<Problem> {
    use crate::components::{ComponentRole, role};
    let mut combinations: HashMap<Id, HashSet<&std::collections::BTreeMap<String, String>>> = HashMap::new();
    let mut found = Vec::new();
    let is_in_scope = |id: Id| scope.is_none_or(|scope| scope.contains(&id));
    for item in &doc.items {
        let (Some(set), Some(ComponentRole::Main(main))) = (item.frame, role(item)) else { continue };
        if !is_in_scope(set) || main.variant.is_empty() {
            continue;
        }
        if !combinations.entry(set).or_default().insert(&main.variant) {
            let values: Vec<String> = main.variant.iter().map(|(name, value)| format!("{name}={value}")).collect();
            let message = format!("variant \"{}\" repeats {}; give it another value", item.name, values.join(", "));
            found.push(Problem { node: set, kind: ProblemKind::DuplicateVariant, message });
        }
    }
    found
}

fn text_problem(item: &Item) -> Option<(ProblemKind, String)> {
    let ItemKind::Text { .. } = &item.kind else { return None };
    if let Some(family) = item.typeface.as_ref().and_then(|typeface| typeface.family.as_deref())
        && !crate::text_metrics::has_family(family)
    {
        let message =
            format!("font `{family}` isn't installed here and the project doesn't carry it; it is drawn in Inter");
        return Some((ProblemKind::MissingFont, message));
    }
    let measured = text::measure(item)?;
    let size = item.transform.size;
    let has_max_lines = item.typeface.as_ref().is_some_and(|typeface| typeface.typography.max_lines.is_some());
    match text::resize(item) {
        TextResize::Fixed if !has_max_lines && measured.height > size.y + TOLERANCE => Some((
            ProblemKind::TextOverflow,
            format!("text needs {:.0} high, its box is {:.0}", measured.height, size.y),
        )),
        TextResize::AutoHeight | TextResize::Fixed if measured.width > size.x + TOLERANCE => Some((
            ProblemKind::TextOverflow,
            format!("a word needs {:.0} wide, its box is {:.0}", measured.width, size.x),
        )),
        _ => None,
    }
}

/// Clipped by the nearest clipping frame, or outside the parent frame.
fn edge_problem(doc: &Document, parents: &HashMap<Id, Id>, item: &Item) -> Option<(ProblemKind, String)> {
    let bounds = item.transform.aabb();
    let parent = item.frame.and_then(|frame| doc.item(frame))?;
    let clipper = frame::ancestors(parents, item.id)
        .filter_map(|frame| doc.item(frame))
        .find(|frame| matches!(frame.kind, ItemKind::Frame(Frame { clips_content: true, .. })));
    if let Some(clipper) = clipper {
        let frame_box = clipper.transform.aabb();
        if !contains(&frame_box, &bounds) {
            let how = if frame_box.intersects(&bounds) { "partly" } else { "fully" };
            return Some((ProblemKind::Clipped, format!("{how} clipped by frame {} `{}`", clipper.id, clipper.name)));
        }
        return None;
    }
    let parent_box = parent.transform.aabb();
    if !contains(&parent_box, &bounds) {
        return Some((ProblemKind::OutsideParent, format!("sticks out of frame {} `{}`", parent.id, parent.name)));
    }
    None
}

fn contains(outer: &Aabb, inner: &Aabb) -> bool {
    inner.min.x >= outer.min.x - TOLERANCE
        && inner.min.y >= outer.min.y - TOLERANCE
        && inner.max.x <= outer.max.x + TOLERANCE
        && inner.max.y <= outer.max.y + TOLERANCE
}

/// Siblings in frames without auto layout (or absolute in one) whose boxes partly overlap. One covering the other
/// whole is layering (a card's background), not a problem.
fn overlaps(doc: &Document, hidden: &HashSet<Id>, scope: Option<&HashSet<Id>>) -> Vec<Problem> {
    let mut siblings: HashMap<Id, Vec<&Item>> = HashMap::new();
    for item in &doc.items {
        let Some(frame) = item.frame else { continue };
        let is_skipped = item.group.is_some() || item.is_hidden || hidden.contains(&item.id) || item.parent.is_some()
            || matches!(&item.kind, ItemKind::Frame(frame) if !frame.role.is_artboard());
        if is_skipped || scope.is_some_and(|scope| !scope.contains(&item.id)) {
            continue;
        }
        siblings.entry(frame).or_default().push(item);
    }
    let mut found = Vec::new();
    for (frame, items) in siblings {
        let Some(ItemKind::Frame(data)) = doc.item(frame).map(|frame| &frame.kind) else { continue };
        let is_placed = |item: &Item| {
            data.layout.is_none() || data.children.get(&item.id).is_some_and(|child| child.is_absolute)
        };
        let placed: Vec<&Item> = items.into_iter().filter(|item| is_placed(item)).take(MAX_OVERLAP_SIBLINGS).collect();
        for (index, first) in placed.iter().enumerate() {
            for second in &placed[index + 1..] {
                let (a, b) = (first.transform.aabb(), second.transform.aabb());
                let overlap = intersection_area(&a, &b);
                if overlap <= TOLERANCE * TOLERANCE || contains(&a, &b) || contains(&b, &a) {
                    continue;
                }
                found.push(Problem {
                    node: second.id,
                    kind: ProblemKind::Overlap,
                    message: format!("overlaps sibling {} `{}`", first.id, first.name),
                });
            }
        }
    }
    found
}

fn intersection_area(a: &Aabb, b: &Aabb) -> f32 {
    let width = a.max.x.min(b.max.x) - a.min.x.max(b.min.x);
    let height = a.max.y.min(b.max.y) - a.min.y.max(b.min.y);
    if width <= 0.0 || height <= 0.0 { 0.0 } else { width * height }
}

/// What a text must reach to be readable: the colour drawn under it and the WCAG ratio that asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextContrast {
    pub background: Rgba,
    /// 4.5, or 3 for large text.
    pub needed: f32,
}

impl TextContrast {
    /// The contrast ratio of `text_color` (blended over the background when it is see-through).
    pub fn ratio(&self, text_color: Rgba) -> f32 {
        contrast(blend(text_color, self.background), self.background)
    }

    /// Whether `text_color` is readable on the background.
    pub fn is_met_by(&self, text_color: Rgba) -> bool {
        self.ratio(text_color) + CONTRAST_SLACK >= self.needed
    }
}

/// What text `id` must reach against what is drawn under it (the picker's contrast line). `None` when `id` isn't
/// a text label.
pub fn text_contrast(doc: &Document, id: Id) -> Option<TextContrast> {
    let index = doc.items.iter().position(|item| item.id == id)?;
    text_contrast_at(doc, index, &doc.items[index])
}

fn text_contrast_at(doc: &Document, index: usize, item: &Item) -> Option<TextContrast> {
    let ItemKind::Text { font_size, .. } = &item.kind else { return None };
    let bounds = item.transform.aabb();
    let center = (bounds.min + bounds.max) * 0.5;
    let weight = item.typeface.as_ref().map_or(crate::typeface::DEFAULT_WEIGHT, |typeface| typeface.weight);
    let is_large = *font_size >= LARGE_TEXT || (*font_size >= LARGE_BOLD_TEXT && weight >= 600);
    let needed = if is_large { MIN_CONTRAST_LARGE } else { MIN_CONTRAST };
    Some(TextContrast { background: background_at(doc, index, center), needed })
}

/// Text contrast against what is drawn under its centre (white where nothing is).
fn contrast_problem(doc: &Document, index: usize, item: &Item) -> Option<String> {
    let ItemKind::Text { text: content, .. } = &item.kind else { return None };
    if content.trim().is_empty() {
        return None;
    }
    let target = text_contrast_at(doc, index, item)?;
    let foreground = blend(item.style.text_color, target.background);
    if target.is_met_by(item.style.text_color) {
        return None;
    }
    let ratio = target.ratio(item.style.text_color);
    Some(format!(
        "contrast {ratio:.2}:1 of {} on {}, needs {}:1",
        super::hex(foreground),
        super::hex(target.background),
        target.needed
    ))
}

/// The colour under `point` below the item at `index`: the fills of shapes and frames drawn before it, blended
/// over white.
fn background_at(doc: &Document, index: usize, point: V2) -> Rgba {
    let mut layers: Vec<Rgba> = Vec::new();
    for below in doc.items[..index].iter().rev() {
        let has_fill = matches!(
            below.kind,
            ItemKind::Frame(_) | ItemKind::Rect { .. } | ItemKind::Ellipse | ItemKind::Polygon(_)
        );
        if !has_fill || below.is_hidden || below.style.fill.0[3] == 0 || !below.transform.aabb().contains(point) {
            continue;
        }
        layers.push(below.style.fill);
        if below.style.fill.0[3] == 255 {
            break;
        }
    }
    layers.into_iter().rev().fold(Rgba::rgb(255, 255, 255), |under, over| blend(over, under))
}

/// `over` drawn on an opaque `under`.
fn blend(over: Rgba, under: Rgba) -> Rgba {
    let alpha = f32::from(over.0[3]) / 255.0;
    let channel = |index: usize| {
        let mixed = f32::from(over.0[index]) * alpha + f32::from(under.0[index]) * (1.0 - alpha);
        mixed.round().clamp(0.0, 255.0) as u8
    };
    Rgba::rgb(channel(0), channel(1), channel(2))
}

/// WCAG contrast ratio of two opaque colours.
pub fn contrast(a: Rgba, b: Rgba) -> f32 {
    let luminance = |color: Rgba| {
        let linear = |channel: u8| {
            let value = f32::from(channel) / 255.0;
            if value <= 0.039_28 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * linear(color.0[0]) + 0.7152 * linear(color.0[1]) + 0.0722 * linear(color.0[2])
    };
    let (first, second) = (luminance(a), luminance(b));
    let (light, dark) = if first > second { (first, second) } else { (second, first) };
    (light + 0.05) / (dark + 0.05)
}

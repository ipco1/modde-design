//! Override groups: the closed list of item fields an instance can change on a part, and the one place that knows
//! which fields each group covers.
//!
//! A part (or an instance root) keeps its own values in its own fields. Its `overridden` set names the groups it
//! changed; every other group follows the node it mirrors (`source`). Two functions work on a group: [`is_equal`]
//! says whether two items agree on it, and [`copy`] writes one item's values of it into another. Both read a
//! variable binding instead of the resolved value where an item follows one, so a mode switch is not a change
//! (`C2.3`).
//!
//! A field added to `Item` later must be put in a group (here, [`group_fields`]) or listed in
//! [`NEVER_OVERRIDDEN`]; a test destructures `Item` and fails until it is.

use crate::auto_layout::ChildLayout;
use crate::kinds::frame::Frame;
use crate::model::{Item, ItemKind};
use crate::paint::{BlendMode, Effect, Fill, Paint, StrokeLayer, StrokeStyle};
use crate::variables::TokenBindings;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// What an instance can change on one node. Serialized in snake_case, in the order of the properties panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    /// The words of a text.
    Text,
    /// Typeface, font size, alignment and spacing of a text.
    Typography,
    Fill,
    Stroke,
    /// A text's or an icon's colour.
    TextColor,
    /// Effects and the blend mode.
    Effects,
    Opacity,
    /// Shown or hidden.
    Visible,
    Name,
    /// Corner radii.
    Corners,
    /// Auto layout padding, gap and alignment (not its direction).
    Layout,
    /// The size, when layout and constraints don't produce it.
    Size,
    /// Hug, fill or fixed of the part in its parent's layout.
    Sizing,
    /// Clip content.
    Clip,
    /// An icon's name.
    Icon,
    /// A media item's asset.
    Media,
    /// A frame's variable mode.
    Mode,
    /// A nested instance's main component (instance swap).
    Swap,
    /// A nested instance's variant.
    Variant,
    /// A nested instance's property values.
    Props,
    /// What an instance puts in its copy of a slot.
    Slot,
}

/// Every group, in the order of [`Group`].
pub const ALL_GROUPS: [Group; 21] = [
    Group::Text,
    Group::Typography,
    Group::Fill,
    Group::Stroke,
    Group::TextColor,
    Group::Effects,
    Group::Opacity,
    Group::Visible,
    Group::Name,
    Group::Corners,
    Group::Layout,
    Group::Size,
    Group::Sizing,
    Group::Clip,
    Group::Icon,
    Group::Media,
    Group::Mode,
    Group::Swap,
    Group::Variant,
    Group::Props,
    Group::Slot,
];

impl Group {
    /// The name the properties panel and messages use.
    pub fn label(self) -> &'static str {
        match self {
            Group::Text => "text",
            Group::Typography => "typography",
            Group::Fill => "fill",
            Group::Stroke => "stroke",
            Group::TextColor => "text color",
            Group::Effects => "effects",
            Group::Opacity => "opacity",
            Group::Visible => "visibility",
            Group::Name => "name",
            Group::Corners => "corners",
            Group::Layout => "layout",
            Group::Size => "size",
            Group::Sizing => "sizing",
            Group::Clip => "clip content",
            Group::Icon => "icon",
            Group::Media => "image",
            Group::Mode => "variable mode",
            Group::Swap => "instance swap",
            Group::Variant => "variant",
            Group::Props => "properties",
            Group::Slot => "slot content",
        }
    }
}

/// The item fields a group covers, as `field` or `field.subfield` of `Item` (the only place that knows the mapping).
pub fn group_fields(group: Group) -> &'static [&'static str] {
    match group {
        Group::Text => &["kind.text"],
        Group::Typography => &["typeface", "font_size", "kind.font_size", "tokens.font_size", "tokens.font_family", "tokens.text_style"],
        Group::Fill => &["style.fill", "paint.fills", "paint.hidden_fill", "tokens.fill"],
        Group::Stroke => &[
            "style.stroke",
            "style.stroke_width",
            "paint.strokes",
            "paint.stroke",
            "paint.hidden_stroke",
            "tokens.stroke",
            "tokens.stroke_width",
        ],
        Group::TextColor => &["style.text_color", "tokens.color"],
        Group::Effects => &["paint.effects", "paint.blend"],
        Group::Opacity => &["transform.opacity"],
        Group::Visible => &["is_hidden", "tokens.visible"],
        Group::Name => &["name"],
        Group::Corners => &["corners", "kind.radius", "tokens.radius"],
        Group::Layout => &["tokens.gap", "tokens.padding", "kind.layout"],
        Group::Size => &["transform.size"],
        Group::Sizing => &["kind.children"],
        Group::Clip => &["kind.clips_content"],
        Group::Icon => &["kind.icon"],
        Group::Media => &["kind.asset"],
        Group::Mode => &["kind.variable_mode"],
        Group::Swap | Group::Variant | Group::Props => &["component"],
        Group::Slot => &["kind.slot"],
    }
}

/// The `Item` fields (whole, or `field.subfield`) that are never an override: an instance cannot change them on a
/// part, or they belong to the instance as a whole. Every other `Item` field is in a group ([`group_fields`]).
pub const NEVER_OVERRIDDEN: &[&str] = &[
    "id",
    "parent",
    "caption",
    "is_locked",
    "labels",
    "reactions",
    "created",
    "edited",
    "synced",
    "origin",
    "image",
    "description",
    "group",
    "frame",
    "projection",
    "key",
    "transform.pos",
    "transform.rotation",
    "transform.scale",
    "kind.variant",
    "kind.points",
    "kind.role",
    "kind.guides",
    "kind.exports",
    "kind.is_cover",
    "kind.corners",
    "kind.star_ratio",
    "kind.direction",
    "kind.columns",
    "kind.rows",
];

/// Whether the group means something for this item (a text's words mean nothing on a rectangle).
pub fn applies(item: &Item, group: Group) -> bool {
    match group {
        Group::Text | Group::Typography => matches!(item.kind, ItemKind::Text { .. }),
        Group::Corners => matches!(item.kind, ItemKind::Rect { .. } | ItemKind::Frame(_) | ItemKind::Media { .. }),
        Group::Layout | Group::Clip | Group::Mode | Group::Slot => matches!(item.kind, ItemKind::Frame(_)),
        Group::Icon => matches!(item.kind, ItemKind::Icon(_)),
        Group::Media => matches!(item.kind, ItemKind::Media { .. }),
        Group::Swap | Group::Variant | Group::Props => super::instance(item).is_some(),
        Group::Fill
        | Group::Stroke
        | Group::TextColor
        | Group::Effects
        | Group::Opacity
        | Group::Visible
        | Group::Name
        | Group::Size
        | Group::Sizing => true,
    }
}

// ------------------------------------------------------------------ equality

fn binding<'a>(item: &'a Item, pick: fn(&TokenBindings) -> &Option<String>) -> Option<&'a String> {
    item.tokens.as_ref().and_then(|tokens| pick(tokens).as_ref())
}

/// Whether two items agree on a field that can follow a variable: the same variable, or no variable and the same value.
fn same_bound<T: PartialEq>(
    a: &Item,
    b: &Item,
    pick: fn(&TokenBindings) -> &Option<String>,
    value_a: &T,
    value_b: &T,
) -> bool {
    match (binding(a, pick), binding(b, pick)) {
        (None, None) => value_a == value_b,
        (Some(name_a), Some(name_b)) => name_a == name_b,
        _ => false,
    }
}

fn fills(item: &Item) -> &[Fill] {
    item.paint.as_ref().map_or(&[], |paint| &paint.fills)
}

fn strokes(item: &Item) -> &[StrokeLayer] {
    item.paint.as_ref().map_or(&[], |paint| &paint.strokes)
}

fn effects(item: &Item) -> &[Effect] {
    item.paint.as_ref().map_or(&[], |paint| &paint.effects)
}

fn blend(item: &Item) -> BlendMode {
    item.paint.as_ref().map_or_else(BlendMode::default, |paint| paint.blend)
}

fn stroke_style_equal(a: &Item, b: &Item) -> bool {
    match (a.paint.as_ref().map(|paint| &paint.stroke), b.paint.as_ref().map(|paint| &paint.stroke)) {
        (Some(left), Some(right)) => left == right,
        (Some(style), None) | (None, Some(style)) => style.is_default(),
        (None, None) => true,
    }
}

fn hidden_fill(item: &Item) -> Option<crate::model::Rgba> {
    item.paint.as_ref().and_then(|paint| paint.hidden_fill)
}

fn hidden_stroke(item: &Item) -> Option<crate::model::Rgba> {
    item.paint.as_ref().and_then(|paint| paint.hidden_stroke)
}

fn frame(item: &Item) -> Option<&Frame> {
    match &item.kind {
        ItemKind::Frame(frame) => Some(frame),
        _ => None,
    }
}

fn corner_radius(item: &Item) -> Option<f32> {
    match &item.kind {
        ItemKind::Rect { radius } => Some(*radius),
        ItemKind::Frame(frame) => Some(frame.radius),
        _ => None,
    }
}

fn text_of(item: &Item) -> Option<&String> {
    match &item.kind {
        ItemKind::Text { text, .. } => Some(text),
        _ => None,
    }
}

fn font_size(item: &Item) -> Option<f32> {
    match &item.kind {
        ItemKind::Text { font_size, .. } => Some(*font_size),
        _ => None,
    }
}

/// The auto layout settings an instance can change: everything but the direction and the grid tracks.
fn layout_equal(a: &Frame, b: &Frame) -> bool {
    match (&a.layout, &b.layout) {
        (Some(left), Some(right)) => {
            left.gap == right.gap
                && left.line_gap == right.line_gap
                && left.padding == right.padding
                && left.align_x == right.align_x
                && left.align_y == right.align_y
                && left.distribution == right.distribution
                && left.is_baseline_aligned == right.is_baseline_aligned
                && left.width == right.width
                && left.height == right.height
        }
        (None, None) => true,
        _ => false,
    }
}

/// Whether two items agree on `group`. A group that doesn't apply to either item is equal.
pub fn is_equal(a: &Item, b: &Item, group: Group) -> bool {
    match group {
        Group::Text => text_of(a) == text_of(b),
        Group::Typography => {
            a.typeface == b.typeface
                && a.font_size == b.font_size
                && same_bound(a, b, |tokens| &tokens.font_size, &font_size(a), &font_size(b))
                && binding(a, |tokens| &tokens.font_family) == binding(b, |tokens| &tokens.font_family)
                && binding(a, |tokens| &tokens.text_style) == binding(b, |tokens| &tokens.text_style)
        }
        Group::Fill => {
            same_bound(a, b, |tokens| &tokens.fill, &a.style.fill, &b.style.fill)
                && fills(a) == fills(b)
                && hidden_fill(a) == hidden_fill(b)
        }
        Group::Stroke => {
            same_bound(a, b, |tokens| &tokens.stroke, &a.style.stroke, &b.style.stroke)
                && same_bound(a, b, |tokens| &tokens.stroke_width, &a.style.stroke_width, &b.style.stroke_width)
                && strokes(a) == strokes(b)
                && stroke_style_equal(a, b)
                && hidden_stroke(a) == hidden_stroke(b)
        }
        Group::TextColor => same_bound(a, b, |tokens| &tokens.color, &a.style.text_color, &b.style.text_color),
        Group::Effects => effects(a) == effects(b) && blend(a) == blend(b),
        Group::Opacity => a.transform.opacity == b.transform.opacity,
        Group::Visible => same_bound(a, b, |tokens| &tokens.visible, &a.is_hidden, &b.is_hidden),
        Group::Name => a.name == b.name,
        Group::Corners => {
            a.corners == b.corners
                && same_bound(a, b, |tokens| &tokens.radius, &corner_radius(a), &corner_radius(b))
        }
        Group::Layout => match (frame(a), frame(b)) {
            (Some(left), Some(right)) => {
                layout_equal(left, right)
                    && binding(a, |tokens| &tokens.gap) == binding(b, |tokens| &tokens.gap)
                    && binding(a, |tokens| &tokens.padding) == binding(b, |tokens| &tokens.padding)
            }
            _ => true,
        },
        Group::Size => a.transform.size == b.transform.size,
        Group::Clip => frame(a).map(|data| data.clips_content) == frame(b).map(|data| data.clips_content),
        Group::Icon => match (&a.kind, &b.kind) {
            (ItemKind::Icon(left), ItemKind::Icon(right)) => left.name == right.name,
            _ => true,
        },
        Group::Media => match (&a.kind, &b.kind) {
            (ItemKind::Media { asset: left, .. }, ItemKind::Media { asset: right, .. }) => left == right,
            _ => true,
        },
        Group::Mode => frame(a).map(|data| &data.variable_mode) == frame(b).map(|data| &data.variable_mode),
        Group::Swap | Group::Variant => match (super::instance(a), super::instance(b)) {
            (Some(left), Some(right)) => left.main == right.main,
            _ => true,
        },
        Group::Props => match (super::instance(a), super::instance(b)) {
            (Some(left), Some(right)) => left.properties == right.properties,
            _ => true,
        },
        // Sizing lives in the parent's layout and Slot is its content: both are handled where the parent and the
        // children are known (`sizing_equal`, `watch.rs`, `sync.rs`).
        Group::Sizing | Group::Slot => true,
    }
}

/// Whether two children's layout settings agree on hug, fill and fixed (the `sizing` group).
pub fn sizing_equal(a: Option<&ChildLayout>, b: Option<&ChildLayout>) -> bool {
    let default = ChildLayout::default();
    let (a, b) = (a.unwrap_or(&default), b.unwrap_or(&default));
    a.width == b.width
        && a.height == b.height
        && a.min_width == b.min_width
        && a.max_width == b.max_width
        && a.min_height == b.min_height
        && a.max_height == b.max_height
}

/// Writes the `sizing` group of `from` into `to`.
pub fn copy_sizing(from: &ChildLayout, to: &mut ChildLayout) {
    to.width = from.width;
    to.height = from.height;
    to.min_width = from.min_width;
    to.max_width = from.max_width;
    to.min_height = from.min_height;
    to.max_height = from.max_height;
}

// ------------------------------------------------------------------ copying

fn set_binding(item: &mut Item, pick: fn(&mut TokenBindings) -> &mut Option<String>, value: Option<String>) {
    if value.is_none() && item.tokens.is_none() {
        return;
    }
    let tokens = item.tokens.get_or_insert_with(TokenBindings::default);
    *pick(tokens) = value;
    if tokens.is_empty() {
        item.tokens = None;
    }
}

fn copy_binding(from: &Item, to: &mut Item, pick: fn(&TokenBindings) -> &Option<String>, pick_mut: fn(&mut TokenBindings) -> &mut Option<String>) {
    set_binding(to, pick_mut, binding(from, pick).cloned());
}

fn paint_mut(item: &mut Item) -> &mut Paint {
    item.paint.get_or_insert_with(Paint::default)
}

fn tidy_paint(item: &mut Item) {
    if item.paint.as_ref().is_some_and(Paint::is_empty) {
        item.paint = None;
    }
}

/// Writes `from`'s values of `group` into `to`. Does nothing when the group doesn't apply to both.
pub fn copy(from: &Item, to: &mut Item, group: Group) {
    if !applies(from, group) || !applies(to, group) {
        return;
    }
    match group {
        Group::Text => {
            if let (ItemKind::Text { text: source, .. }, ItemKind::Text { text, .. }) = (&from.kind, &mut to.kind) {
                text.clone_from(source);
            }
        }
        Group::Typography => {
            to.typeface.clone_from(&from.typeface);
            to.font_size = from.font_size;
            if let (ItemKind::Text { font_size: source, .. }, ItemKind::Text { font_size, .. }) =
                (&from.kind, &mut to.kind)
            {
                *font_size = *source;
            }
            copy_binding(from, to, |t| &t.font_size, |t| &mut t.font_size);
            copy_binding(from, to, |t| &t.font_family, |t| &mut t.font_family);
            copy_binding(from, to, |t| &t.text_style, |t| &mut t.text_style);
        }
        Group::Fill => {
            to.style.fill = from.style.fill;
            copy_binding(from, to, |t| &t.fill, |t| &mut t.fill);
            let (new_fills, new_hidden) = (fills(from).to_vec(), hidden_fill(from));
            let paint = paint_mut(to);
            paint.fills = new_fills;
            paint.hidden_fill = new_hidden;
            tidy_paint(to);
        }
        Group::Stroke => {
            to.style.stroke = from.style.stroke;
            to.style.stroke_width = from.style.stroke_width;
            copy_binding(from, to, |t| &t.stroke, |t| &mut t.stroke);
            copy_binding(from, to, |t| &t.stroke_width, |t| &mut t.stroke_width);
            let new_strokes = strokes(from).to_vec();
            let new_style = from.paint.as_ref().map_or_else(StrokeStyle::default, |paint| paint.stroke.clone());
            let new_hidden = hidden_stroke(from);
            let paint = paint_mut(to);
            paint.strokes = new_strokes;
            paint.stroke = new_style;
            paint.hidden_stroke = new_hidden;
            tidy_paint(to);
        }
        Group::TextColor => {
            to.style.text_color = from.style.text_color;
            copy_binding(from, to, |t| &t.color, |t| &mut t.color);
        }
        Group::Effects => {
            let (new_effects, new_blend) = (effects(from).to_vec(), blend(from));
            let paint = paint_mut(to);
            paint.effects = new_effects;
            paint.blend = new_blend;
            tidy_paint(to);
        }
        Group::Opacity => to.transform.opacity = from.transform.opacity,
        Group::Visible => {
            to.is_hidden = from.is_hidden;
            copy_binding(from, to, |t| &t.visible, |t| &mut t.visible);
        }
        Group::Name => to.name.clone_from(&from.name),
        Group::Corners => {
            to.corners = from.corners;
            copy_binding(from, to, |t| &t.radius, |t| &mut t.radius);
            match (&from.kind, &mut to.kind) {
                (ItemKind::Rect { radius: source }, ItemKind::Rect { radius }) => *radius = *source,
                (ItemKind::Frame(source), ItemKind::Frame(frame)) => frame.radius = source.radius,
                _ => {}
            }
        }
        Group::Layout => {
            if let (ItemKind::Frame(source), ItemKind::Frame(frame)) = (&from.kind, &mut to.kind) {
                match (&source.layout, &mut frame.layout) {
                    (Some(from_layout), Some(layout)) => {
                        layout.gap = from_layout.gap;
                        layout.line_gap = from_layout.line_gap;
                        layout.padding = from_layout.padding;
                        layout.align_x = from_layout.align_x;
                        layout.align_y = from_layout.align_y;
                        layout.distribution = from_layout.distribution;
                        layout.is_baseline_aligned = from_layout.is_baseline_aligned;
                        layout.width = from_layout.width;
                        layout.height = from_layout.height;
                    }
                    (from_layout, layout) => layout.clone_from(from_layout),
                }
            }
            copy_binding(from, to, |t| &t.gap, |t| &mut t.gap);
            copy_binding(from, to, |t| &t.padding, |t| &mut t.padding);
        }
        Group::Size => to.transform.size = from.transform.size,
        Group::Clip => {
            if let (ItemKind::Frame(source), ItemKind::Frame(frame)) = (&from.kind, &mut to.kind) {
                frame.clips_content = source.clips_content;
            }
        }
        Group::Icon => {
            if let (ItemKind::Icon(source), ItemKind::Icon(icon)) = (&from.kind, &mut to.kind) {
                icon.name.clone_from(&source.name);
            }
        }
        Group::Media => {
            if let (ItemKind::Media { asset: source, .. }, ItemKind::Media { asset, .. }) = (&from.kind, &mut to.kind) {
                asset.clone_from(source);
            }
        }
        Group::Mode => {
            if let (ItemKind::Frame(source), ItemKind::Frame(frame)) = (&from.kind, &mut to.kind) {
                frame.variable_mode.clone_from(&source.variable_mode);
            }
        }
        Group::Swap | Group::Variant => {
            if let (Some(source), Some(super::ComponentRole::Instance(instance))) =
                (super::instance(from), to.component.as_mut())
            {
                instance.main = source.main;
            }
        }
        Group::Props => {
            if let (Some(source), Some(super::ComponentRole::Instance(instance))) =
                (super::instance(from), to.component.as_mut())
            {
                instance.properties.clone_from(&source.properties);
            }
        }
        // Sizing is written with `copy_sizing` where the parent is known; Slot is content, moved by the sync.
        Group::Sizing | Group::Slot => {}
    }
}

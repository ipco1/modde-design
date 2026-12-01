//! The layers of a composition's frame, in the order the SVG export paints them, and how each one goes into a
//! Lottie file: as vector shapes, as a picture, or not at all. [`super::check`] turns the same list into the
//! compatibility notes, so what the output section warns about is what the export does.

use crate::assets::MediaKind;
use crate::kinds::frame;
use crate::model::{Document, Id, Item, ItemKind};
use crate::paint::{FillKind, Paint, StrokeAlign};
use std::collections::{HashMap, HashSet};

/// One node of the frame's tree, at rest.
#[derive(Clone, Debug)]
pub(super) struct Node<'a> {
    pub item: &'a Item,
    /// Where the item is in `doc.items` (the posed copies keep the order).
    pub index: usize,
    /// The node it is drawn inside (an index in [`Tree::nodes`]); `None` for the frame itself.
    pub parent: Option<usize>,
    pub drawing: Drawing,
    /// Whether nodes are drawn inside it (a frame or group with content).
    pub has_children: bool,
    /// A clip it puts on what is inside it: a frame that clips its content, or a mask group's shape.
    pub clip: Option<Clip>,
}

/// How a node is drawn.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Drawing {
    /// Lottie shapes: the outline with its fills and stroke.
    Vector(Outline),
    /// A picture of the item inside the file (texts, icons, images, paint Lottie has no form for).
    Picture(PictureKind),
    /// Nothing of its own (a group).
    Nothing,
    /// The lowest member of a mask group: not drawn, it clips the group's other members.
    MaskShape,
    /// Not in the file, and why.
    LeftOut(String),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Outline {
    /// A rectangle or a frame, with its corner radius.
    Rect,
    Ellipse,
    Polygon,
    Path { is_closed: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PictureKind {
    Text,
    Icon,
    Image,
    Gif,
    /// A shape whose paint Lottie can't carry as shapes.
    Paint,
}

/// A clip a node puts on the nodes inside it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Clip {
    /// The frame's own box and corner radius.
    FrameBox,
    /// The outline of this mask-group member (an index in [`Tree::nodes`]).
    Shape { node: usize, outline: Outline },
}

#[derive(Clone, Debug)]
pub(super) struct Tree<'a> {
    /// Paint order: each node before what is drawn inside it, siblings in board order. The frame is first.
    pub nodes: Vec<Node<'a>>,
}

impl<'a> Tree<'a> {
    /// The tree under `frame`; hidden nodes and what is inside them are left out, as the SVG export does.
    pub fn new(doc: &'a Document, frame: Id) -> Option<Tree<'a>> {
        let parents = crate::export::svg::drawing_parents(doc);
        let mut children: HashMap<Id, Vec<usize>> = HashMap::new();
        for (index, item) in doc.items.iter().enumerate() {
            if let Some(parent) = parents.get(&item.id) {
                children.entry(*parent).or_default().push(index);
            }
        }
        let root = doc.items.iter().position(|item| item.id == frame)?;
        let mut tree = Tree { nodes: Vec::new() };
        let mut is_seen = HashSet::new();
        tree.visit(doc, &children, root, None, 0, &mut is_seen);
        tree.mark_masks();
        Some(tree)
    }

    fn visit(
        &mut self,
        doc: &'a Document,
        children: &HashMap<Id, Vec<usize>>,
        index: usize,
        parent: Option<usize>,
        depth: usize,
        is_seen: &mut HashSet<Id>,
    ) {
        let item = &doc.items[index];
        // A corrupt file's cycle, or a tree deeper than any frame can be, stops here.
        if item.is_hidden || depth > frame::MAX_DEPTH || !is_seen.insert(item.id) {
            return;
        }
        let node = self.nodes.len();
        let clip = match &item.kind {
            ItemKind::Frame(data) if data.clips_content => Some(Clip::FrameBox),
            _ => None,
        };
        self.nodes.push(Node { item, index, parent, drawing: drawing(item), has_children: false, clip });
        let inside = children.get(&item.id).map(Vec::as_slice).unwrap_or_default();
        for &child in inside {
            self.visit(doc, children, child, Some(node), depth + 1, is_seen);
        }
        self.nodes[node].has_children = self.nodes.len() > node + 1;
    }

    /// A mask group's lowest member with an outline becomes its clip, and is not drawn (as in the SVG export). A
    /// group's first member comes right after it in paint order.
    fn mask_marks(&self) -> Vec<(usize, usize, Outline)> {
        let mut marks = Vec::new();
        for (group, node) in self.nodes.iter().enumerate() {
            let ItemKind::Group(data) = &node.item.kind else { continue };
            if !data.is_mask {
                continue;
            }
            let member = group + 1;
            let first = self.nodes.get(member).filter(|child| child.parent == Some(group));
            if let Some(outline) = first.and_then(|child| outline(child.item)) {
                marks.push((group, member, outline));
            }
        }
        marks
    }

    fn mark_masks(&mut self) {
        for (group, member, outline) in self.mask_marks() {
            self.nodes[member].drawing = Drawing::MaskShape;
            self.nodes[group].clip = Some(Clip::Shape { node: member, outline });
        }
    }

    /// The nodes around `node`, innermost first.
    pub fn ancestors(&self, node: usize) -> impl Iterator<Item = usize> + '_ {
        let mut current = self.nodes[node].parent;
        std::iter::from_fn(move || {
            let found = current?;
            current = self.nodes[found].parent;
            Some(found)
        })
    }
}

/// How an item goes into the file.
fn drawing(item: &Item) -> Drawing {
    match &item.kind {
        ItemKind::Text { .. } => Drawing::Picture(PictureKind::Text),
        ItemKind::Icon(_) => Drawing::Picture(PictureKind::Icon),
        ItemKind::Media { media: MediaKind::Image, .. } => Drawing::Picture(PictureKind::Image),
        ItemKind::Media { media: MediaKind::Gif, .. } => Drawing::Picture(PictureKind::Gif),
        ItemKind::Media { media: MediaKind::Video, .. } => Drawing::LeftOut("a video has no Lottie form".into()),
        ItemKind::Group(_) => Drawing::Nothing,
        _ => match outline(item) {
            Some(outline) if has_plain_paint(item, outline) => Drawing::Vector(outline),
            Some(_) => Drawing::Picture(PictureKind::Paint),
            None => Drawing::LeftOut(format!("a {} card has no Lottie form", item.kind.label().to_lowercase())),
        },
    }
}

/// The item's outline, for the shapes that have one.
pub(super) fn outline(item: &Item) -> Option<Outline> {
    match &item.kind {
        ItemKind::Rect { .. } | ItemKind::Frame(_) => Some(Outline::Rect),
        ItemKind::Ellipse => Some(Outline::Ellipse),
        ItemKind::Polygon(_) => Some(Outline::Polygon),
        ItemKind::Path { closed, .. } => Some(Outline::Path { is_closed: *closed }),
        _ => None,
    }
}

/// Whether Lottie shapes can paint the item as Design does: solid fills only, a centred stroke, no effects.
fn has_plain_paint(item: &Item, outline: Outline) -> bool {
    let Some(paint) = &item.paint else { return true };
    let are_fills_solid = paint
        .fills
        .iter()
        .filter(|fill| fill.is_visible)
        .all(|fill| matches!(fill.kind, FillKind::Solid { .. }));
    let has_effects = paint.visible_effects().next().is_some();
    are_fills_solid && !has_effects && is_stroke_centred(item, paint, outline)
}

/// Lottie strokes are centred on the outline; an inside or outside stroke of a closed shape has no Lottie form.
fn is_stroke_centred(item: &Item, paint: &Paint, outline: Outline) -> bool {
    let has_stroke = item.style.stroke_width > 0.0 && item.style.stroke.0[3] > 0;
    let is_open = outline == Outline::Path { is_closed: false };
    if !has_stroke || is_open {
        return true;
    }
    let align = paint.stroke.align.unwrap_or(crate::vector::default_align(&item.kind));
    align == StrokeAlign::Center
}

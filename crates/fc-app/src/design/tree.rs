//! The layer tree of the open design space, worked out once per board revision: each item's parent (the group it
//! is a member of, else the frame that holds it) and each parent's children back to front. The selection rules
//! (`pick.rs`), the snapping (`guides.rs`), the layers panel and the hover outline read it instead of walking the
//! board every frame.
//!
//! Frame containment is the stored `Item::frame` (through `FrameCache`), group membership `Item::group`.

use super::frames::FrameCache;
use fc_core::{BoardId, Document, Id};
use std::collections::HashMap;

/// The tree of one board revision.
#[derive(Default)]
pub struct DesignTree {
    key: Option<(BoardId, u64)>,
    parents: HashMap<Id, Id>,
    /// Each parent's children, back to front (the board's draw order).
    children: HashMap<Id, Vec<Id>>,
    /// Items without a parent, back to front.
    roots: Vec<Id>,
    /// Index of each item in `doc.items` at this revision.
    index: HashMap<Id, usize>,
}

impl DesignTree {
    /// Rebuilds the tree when the board or its revision changed since the last call.
    pub fn refresh(&mut self, doc: &Document, frames: &FrameCache, board: BoardId, revision: u64) {
        if self.key == Some((board, revision)) {
            return;
        }
        self.key = Some((board, revision));
        self.parents.clear();
        self.children.clear();
        self.roots.clear();
        self.index.clear();
        for (index, item) in doc.items.iter().enumerate() {
            self.index.insert(item.id, index);
            match item.parent.or(item.group).or_else(|| frames.parent(item.id)) {
                Some(parent) => {
                    self.parents.insert(item.id, parent);
                    self.children.entry(parent).or_default().push(item.id);
                }
                None => self.roots.push(item.id),
            }
        }
    }

    /// The item's parent (group, frame or wall), `None` at the top level.
    pub fn parent(&self, item: Id) -> Option<Id> {
        self.parents.get(&item).copied()
    }

    /// The item's children back to front; empty for a leaf.
    pub fn children(&self, item: Id) -> &[Id] {
        self.children.get(&item).map_or(&[], Vec::as_slice)
    }

    /// The items at the top level, back to front.
    pub fn roots(&self) -> &[Id] {
        &self.roots
    }

    /// The items sharing the item's parent (itself included), back to front.
    pub fn siblings(&self, item: Id) -> &[Id] {
        match self.parent(item) {
            Some(parent) => self.children(parent),
            None => &self.roots,
        }
    }

    /// The item and its ancestors, the item first and the top-level one last.
    pub fn chain(&self, item: Id) -> Vec<Id> {
        let mut chain = vec![item];
        let mut current = item;
        while let Some(parent) = self.parent(current) {
            // A cycle can't come from the rules above; the cap only guards against a broken file.
            if chain.len() > self.parents.len() {
                break;
            }
            chain.push(parent);
            current = parent;
        }
        chain
    }

    /// Whether `item` is `ancestor` or inside it at any depth.
    pub fn is_within(&self, item: Id, ancestor: Id) -> bool {
        self.chain(item).contains(&ancestor)
    }

    /// Where the item is in `doc.items` at this revision.
    pub fn index_of(&self, item: Id) -> Option<usize> {
        self.index.get(&item).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::kinds::Frame;
    use fc_core::{ItemKind, v2};

    #[test]
    fn a_group_member_belongs_to_its_group_and_the_group_to_its_frame() {
        let mut doc = Document::default();
        let frame = doc.add_item(ItemKind::Frame(Frame::default()), v2(0.0, 0.0), v2(400.0, 400.0));
        let group = doc.add_item(ItemKind::Group(Default::default()), v2(0.0, 0.0), v2(20.0, 10.0));
        let member = doc.add_item(ItemKind::Ellipse, v2(0.0, 0.0), v2(10.0, 10.0));
        let outside = doc.add_item(ItemKind::Ellipse, v2(900.0, 0.0), v2(10.0, 10.0));
        doc.item_mut(member).unwrap().group = Some(group);
        doc.item_mut(group).unwrap().frame = Some(frame);
        doc.item_mut(member).unwrap().frame = Some(frame);
        let mut frames = FrameCache::default();
        frames.refresh(&doc, 1, 1);
        let mut tree = DesignTree::default();
        tree.refresh(&doc, &frames, 1, 1);
        assert_eq!(tree.chain(member), vec![member, group, frame]);
        assert_eq!(tree.roots(), &[frame, outside]);
        assert_eq!(tree.children(frame), &[group]);
        assert!(tree.is_within(member, frame));
        assert!(!tree.is_within(outside, frame));
    }
}

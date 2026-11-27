//! Who is inside which frame on the open board, worked out once per board revision for everything that runs each
//! frame: the paint loop clips an item to the frames around it that clip their content and skips what a hidden frame
//! holds (`canvas/items.rs`), and the layers panel nests rows (`layers.rs`). The rule itself is
//! `fc_core::kinds::frame::parents`.

use fc_core::kinds::frame;
use fc_core::{BoardId, Document, Id, ItemKind};
use std::collections::{HashMap, HashSet};

/// The containment of one board revision.
#[derive(Default)]
pub struct FrameCache {
    key: Option<(BoardId, u64)>,
    /// The frame each item is directly inside.
    parents: HashMap<Id, Id>,
    /// For each item inside a frame that clips, the innermost such frame.
    clipping_frame: HashMap<Id, Id>,
    /// Items inside a hidden frame (at any depth).
    hidden_by_frame: HashSet<Id>,
    /// The frames that clip something, with their index in `doc.items`, back to front (outer frames first).
    clippers: Vec<(Id, usize)>,
}

impl FrameCache {
    /// Recomputes the cache when the board or its revision changed since the last call.
    pub fn refresh(&mut self, doc: &Document, board: BoardId, revision: u64) -> &FrameCache {
        if self.key == Some((board, revision)) {
            return self;
        }
        self.key = Some((board, revision));
        self.parents = frame::parents(doc);
        self.clipping_frame.clear();
        self.hidden_by_frame.clear();
        self.clippers.clear();
        if self.parents.is_empty() {
            return self;
        }
        let frames: HashMap<Id, (bool, bool)> = doc
            .items
            .iter()
            .filter_map(|item| match &item.kind {
                ItemKind::Frame(data) => Some((item.id, (data.clips_content, item.is_hidden))),
                _ => None,
            })
            .collect();
        for item in &doc.items {
            let mut current = item.id;
            let mut has_clip = false;
            while let Some(parent) = self.parents.get(&current) {
                let (clips, is_hidden) = frames.get(parent).copied().unwrap_or_default();
                if clips && !has_clip {
                    self.clipping_frame.insert(item.id, *parent);
                    has_clip = true;
                }
                if is_hidden {
                    self.hidden_by_frame.insert(item.id);
                }
                current = *parent;
            }
        }
        let clipping: HashSet<Id> = self.clipping_frame.values().copied().collect();
        for (index, item) in doc.items.iter().enumerate() {
            if clipping.contains(&item.id) {
                self.clippers.push((item.id, index));
            }
        }
        self
    }

    /// The frames that clip something, with their index in the board's items at this revision, outer first.
    pub fn clippers(&self) -> &[(Id, usize)] {
        &self.clippers
    }

    /// The frame `item` is directly inside, if any.
    pub fn parent(&self, item: Id) -> Option<Id> {
        self.parents.get(&item).copied()
    }

    /// The innermost frame around `item` that clips its content.
    pub fn clipping_frame(&self, item: Id) -> Option<Id> {
        self.clipping_frame.get(&item).copied()
    }

    /// Whether some item is inside a hidden frame at this revision (hit tests then skip the board index).
    pub fn has_hidden_content(&self) -> bool {
        !self.hidden_by_frame.is_empty()
    }

    /// Whether a frame around `item` is hidden.
    pub fn is_hidden_by_frame(&self, item: Id) -> bool {
        self.hidden_by_frame.contains(&item)
    }
}

/// The frame whose title is under the screen point `screen`, topmost first (a click on a title selects its frame,
/// as in Figma).
pub fn title_at(app: &crate::app::FrankApp, screen: eframe::egui::Pos2, rect: eframe::egui::Rect) -> Option<Id> {
    if !super::is_design_board(app) {
        return None;
    }
    app.doc.items.iter().rev().filter(|item| frame::is_frame(&item.kind) && !item.is_hidden).find_map(|item| {
        let transform = app.doc.transform_at(item, app.time);
        let title = crate::canvas::cards::frame_title_rect(&app.canvas.cam, rect, item, &transform)?;
        title.contains(screen).then_some(item.id)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::kinds::Frame;
    use fc_core::v2;

    #[test]
    fn items_inside_a_clipping_frame_are_clipped_and_a_hidden_frame_hides_them() {
        let mut doc = Document::default();
        let outer = doc.add_item(ItemKind::Frame(Frame::default()), v2(0.0, 0.0), v2(400.0, 400.0));
        let open_frame = Frame { clips_content: false, ..Frame::default() };
        let inner = doc.add_item(ItemKind::Frame(open_frame), v2(0.0, 0.0), v2(100.0, 100.0));
        let dot = doc.add_item(ItemKind::Ellipse, v2(0.0, 0.0), v2(10.0, 10.0));
        doc.item_mut(inner).unwrap().frame = Some(outer);
        doc.item_mut(dot).unwrap().frame = Some(inner);
        doc.item_mut(outer).unwrap().is_hidden = true;
        let mut cache = FrameCache::default();
        let cache = cache.refresh(&doc, 1, 1);
        assert_eq!(cache.parent(dot), Some(inner));
        assert_eq!(cache.clipping_frame(dot), Some(outer));
        assert!(cache.is_hidden_by_frame(dot));
        assert!(!cache.is_hidden_by_frame(outer));
    }
}

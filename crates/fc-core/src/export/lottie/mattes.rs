//! Track mattes in a Lottie file (MO8.9): Lottie's own `tt` / `td`. The matte layer goes right above the matted
//! layer with `td: 1` (players use it only as that layer's matte), and the matted layer says the mode in `tt`. A
//! matted node that holds other layers becomes a precomposition, so the matte covers it and its content as one
//! picture, as the SVG's `<mask>` does.
//!
//! Lottie's matte is one layer, so a source must be drawn as one shape or picture with nothing drawn inside it. Any
//! other source is left out with a note, and its node shows without the matte. A source isn't drawn as a layer of
//! its own unless its matte asks for it.

use super::tree::{Drawing, Tree};
use crate::model::Id;
use crate::motion::composition::{Matte, MatteMode};
use std::collections::{BTreeMap, HashMap, HashSet};

/// A matte the file carries, by node index in the tree.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct FileMatte {
    pub source: usize,
    pub mode: MatteMode,
}

/// The mattes of one file.
#[derive(Clone, Debug, Default)]
pub(super) struct FileMattes {
    /// By matted node.
    pub by_target: HashMap<usize, FileMatte>,
    /// Sources that aren't drawn as layers of their own.
    pub hidden_sources: HashSet<usize>,
    /// Matted items whose matte the file can't carry.
    pub left_out: Vec<Id>,
}

impl FileMattes {
    pub fn new(tree: &Tree<'_>, mattes: &BTreeMap<Id, Matte>) -> Self {
        let index_of: HashMap<Id, usize> =
            tree.nodes.iter().enumerate().map(|(index, node)| (node.item.id, index)).collect();
        let mut file = FileMattes::default();
        let mut shown = HashSet::new();
        for (target_id, matte) in mattes {
            let (Some(&target), source) = (index_of.get(target_id), index_of.get(&matte.source).copied()) else {
                continue;
            };
            if let Some(source) = source {
                if matte.is_source_shown {
                    shown.insert(source);
                }
                file.hidden_sources.insert(source);
            }
            let is_one_layer = source.is_some_and(|source| {
                let node = &tree.nodes[source];
                matches!(node.drawing, Drawing::Vector(_) | Drawing::Picture(_)) && !node.has_children
            });
            match source.filter(|_| is_one_layer) {
                Some(source) => {
                    file.by_target.insert(target, FileMatte { source, mode: matte.mode });
                }
                None => file.left_out.push(*target_id),
            }
        }
        file.hidden_sources.retain(|source| !shown.contains(source));
        file
    }
}

/// Lottie's `tt` value for a mode.
pub(super) fn track_type(mode: MatteMode) -> u8 {
    match mode {
        MatteMode::Alpha => 1,
        MatteMode::AlphaInverted => 2,
        MatteMode::Luma => 3,
        MatteMode::LumaInverted => 4,
    }
}

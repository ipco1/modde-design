//! The onion skin (MO4.5): faint copies of the selected layers (every layer when none is selected) at the instants
//! before and after the playhead, each with a thin outline in the side's colour, to judge arcs and spacing.
//!
//! Each copy is the board posed at its instant (`PosedBoard`, which only re-poses the animated nodes), kept between
//! frames and posed again only when the board revision, the composition or the copy's instant changes. A copy
//! costs the layers it draws, so only the selected layers are drawn, and at most five copies a side.

use crate::app::FrankApp;
use eframe::egui::Color32;
use fc_core::Id;
use fc_core::motion::pose_cache::PosedBoard;
use fc_core::motion::viewer_view::{Ghost, ghost_opacity, onion_ghosts, parse_color};
use std::collections::HashSet;

/// What a posed copy was made for: the board revision, the composition and the instant (as bits).
type PoseKey = (u64, Id, u32);

#[derive(Default)]
struct PosedCopy {
    key: Option<PoseKey>,
    board: PosedBoard,
}

/// The posed copies of the open composition, nearest-last as [`onion_ghosts`] orders them.
#[derive(Default)]
pub struct OnionCache {
    copies: Vec<PosedCopy>,
    ghosts: Vec<Ghost>,
}

/// One copy to draw.
pub struct OnionCopy<'a> {
    pub doc: &'a fc_core::Document,
    pub opacity: f32,
    pub color: Color32,
}

impl OnionCache {
    /// The copies to draw this frame, farthest first.
    pub fn copies<'a>(&'a self, aids: &fc_core::motion::viewer_view::OnionSkin) -> Vec<OnionCopy<'a>> {
        let color_of = |hex: &str| parse_color(hex).map_or(Color32::GRAY, |c| Color32::from_rgb(c.0[0], c.0[1], c.0[2]));
        self.ghosts
            .iter()
            .zip(&self.copies)
            .map(|(ghost, copy)| {
                let (count, hex) = if ghost.is_before { (aids.before, &aids.before_color) } else { (aids.after, &aids.after_color) };
                OnionCopy { doc: &copy.board.doc, opacity: ghost_opacity(ghost.steps, count), color: color_of(hex) }
            })
            .collect()
    }
}

/// Poses the copies for the playhead (nothing, and the old ones dropped, while the onion skin is off).
pub fn prepare(app: &mut FrankApp) {
    let FrankApp { doc, doc_revision, motion_ui, .. } = app;
    let Some(composition) = motion_ui.active.and_then(|id| doc.timeline.composition_by_id(id)) else { return };
    let skin = &motion_ui.viewer.aids.onion;
    let ghosts = onion_ghosts(skin, motion_ui.playhead_ms, composition.fps, composition.duration_ms);
    let cache = &mut motion_ui.viewer.onion;
    if ghosts.is_empty() {
        cache.copies.clear();
        cache.ghosts.clear();
        return;
    }
    cache.copies.resize_with(ghosts.len(), PosedCopy::default);
    for (copy, ghost) in cache.copies.iter_mut().zip(&ghosts) {
        let key = (*doc_revision, composition.id(), ghost.time_ms.to_bits());
        if copy.key != Some(key) {
            copy.board.pose_at(doc, *doc_revision, composition, ghost.time_ms);
            copy.key = Some(key);
        }
    }
    cache.ghosts = ghosts;
}

/// The ids whose copies are drawn: the selection and everything inside it; `None`: every layer.
pub fn drawn_ids(app: &FrankApp) -> Option<HashSet<Id>> {
    if app.sel.items.is_empty() {
        return None;
    }
    let mut ids = HashSet::new();
    for id in &app.sel.items {
        ids.extend(super::viewer::inside_frame(&app.motion_ui.posed.doc, *id));
    }
    Some(ids)
}

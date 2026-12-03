//! The colours a design page already uses (kit G-07's "On this page"): the most used fills, strokes and text
//! colours of the open board, worked out once per board revision and kept in egui's memory.
//!
//! The properties panel refreshes it every frame it draws a layer; a picker takes it only when it is that fresh, so a
//! picker opened on another board (or in Draft) never shows a stale list.

use eframe::egui::{self, Id};
use fc_core::{BoardId, Document, ItemKind, Rgba};
use std::collections::HashMap;
use std::sync::Arc;

/// Most colours listed (one row of the kit's swatches).
pub const MAX_PAGE_COLORS: usize = 8;
/// A cache older than this many egui passes isn't this frame's panel any more.
const FRESH_PASSES: u64 = 2;

#[derive(Clone)]
struct Cached {
    board: BoardId,
    revision: u64,
    pass: u64,
    colors: Arc<Vec<Rgba>>,
}

fn cache_id() -> Id {
    Id::unique("fc-design-page-colors")
}

/// The page colours of `doc` (revision `revision` of `board`), most used first; cached while neither changes.
pub fn refresh(ctx: &egui::Context, doc: &Document, board: BoardId, revision: u64) -> Arc<Vec<Rgba>> {
    let pass = ctx.cumulative_pass_nr();
    let known = ctx.data(|data| data.get_temp::<Cached>(cache_id()));
    if let Some(known) = known.filter(|known| known.board == board && known.revision == revision) {
        let colors = known.colors.clone();
        ctx.data_mut(|data| data.insert_temp(cache_id(), Cached { pass, ..known }));
        return colors;
    }
    let colors = Arc::new(most_used(doc));
    ctx.data_mut(|data| data.insert_temp(cache_id(), Cached { board, revision, pass, colors: colors.clone() }));
    colors
}

/// The list the properties panel refreshed in this pass or the one before, if any.
pub fn current(ctx: &egui::Context) -> Arc<Vec<Rgba>> {
    let pass = ctx.cumulative_pass_nr();
    let known = ctx.data(|data| data.get_temp::<Cached>(cache_id()));
    match known {
        Some(known) if pass.saturating_sub(known.pass) < FRESH_PASSES => known.colors,
        _ => Arc::default(),
    }
}

/// The colours the layers show, by how many layers show them, ties by value so the order is stable.
fn most_used(doc: &Document) -> Vec<Rgba> {
    let mut counts: HashMap<[u8; 4], usize> = HashMap::new();
    for item in doc.items.iter().filter(|item| !item.is_hidden) {
        let style = &item.style;
        let mut count = |color: Rgba| {
            if color.0[3] > 0 {
                *counts.entry(color.0).or_default() += 1;
            }
        };
        match &item.kind {
            ItemKind::Text { .. } => count(style.text_color),
            ItemKind::Frame(_) | ItemKind::Rect { .. } | ItemKind::Ellipse | ItemKind::Polygon(_) => {
                count(style.fill);
                if style.stroke_width > 0.0 {
                    count(style.stroke);
                }
            }
            ItemKind::Icon(_) => count(style.fill),
            _ => {}
        }
    }
    let mut ranked: Vec<([u8; 4], usize)> = counts.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    ranked.into_iter().take(MAX_PAGE_COLORS).map(|(color, _)| Rgba(color)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::kinds::frame::Frame;
    use fc_core::v2;

    #[test]
    fn the_most_used_colours_come_first_and_clear_ones_are_left_out() {
        let mut doc = Document::default();
        for (fill, copies) in [(Rgba::rgb(255, 0, 0), 3), (Rgba::rgb(0, 0, 255), 1), (Rgba::TRANSPARENT, 5)] {
            for _ in 0..copies {
                let id = doc.add_item(ItemKind::Frame(Frame::default()), v2(0.0, 0.0), v2(10.0, 10.0));
                doc.item_mut(id).unwrap().style.fill = fill;
                doc.item_mut(id).unwrap().style.stroke_width = 0.0;
            }
        }
        assert_eq!(most_used(&doc), vec![Rgba::rgb(255, 0, 0), Rgba::rgb(0, 0, 255)]);
    }

    #[test]
    fn at_most_eight_colours_are_listed() {
        let mut doc = Document::default();
        for shade in 0..20u8 {
            let id = doc.add_item(ItemKind::Ellipse, v2(0.0, 0.0), v2(10.0, 10.0));
            doc.item_mut(id).unwrap().style.fill = Rgba::rgb(shade, 0, 0);
        }
        assert_eq!(most_used(&doc).len(), MAX_PAGE_COLORS);
    }

    #[test]
    fn a_list_from_an_earlier_pass_is_not_offered() {
        let ctx = egui::Context::default();
        let mut doc = Document::default();
        let id = doc.add_item(ItemKind::Ellipse, v2(0.0, 0.0), v2(10.0, 10.0));
        doc.item_mut(id).unwrap().style.fill = Rgba::rgb(9, 9, 9);
        let mut output = ctx.run_ui(egui::RawInput::default(), |_| {
            let shown = refresh(&ctx, &doc, 1, 1);
            assert_eq!(shown.len(), 1);
            assert_eq!(current(&ctx).len(), 1);
        });
        output.textures_delta.clear(); // no renderer in tests
        for _ in 0..FRESH_PASSES + 1 {
            let mut output = ctx.run_ui(egui::RawInput::default(), |_| {});
            output.textures_delta.clear();
        }
        assert!(current(&ctx).is_empty());
    }
}

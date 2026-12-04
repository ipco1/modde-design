//! Track mattes in the SVG (MO8.9): the matted node and what is inside it are drawn inside a `<g mask>`, and the
//! mask is a luminance mask over the export's whole area holding the source's picture.
//!
//! Every mode is a luminance mask, so one SVG feature carries all four:
//! - alpha: black under the source, the source painted white where it is opaque (a colour matrix keeps its
//!   alpha), so the mask is the source's opacity;
//! - luma: black under the source as it is, so the mask is its brightness times its opacity (black and clear
//!   hide, as in After Effects);
//! - inverted: the same, then every channel inverted.
//!
//! The source keeps its own placement, opacity and paint; what holds it in Design doesn't fade or clip it inside
//! the mask (After Effects reads a matte layer on its own). A source is left out of the drawing unless a matte
//! asks for it to show.
//!
//! Writing into a `String` can't fail, so the `let _ = write!(...)` here drop a result that is always `Ok`.

use super::{Tree, color_attribute, num};
use crate::math::Aabb;
use crate::model::{Id, Rgba};
use crate::motion::composition::Matte;
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fmt::Write;

/// Most mattes inside mattes one drawing follows (a matte's source matted by another, and so on). `layer_update`
/// refuses loops; this stops a corrupt file's.
const MAX_MATTE_DEPTH: usize = 8;
/// Keeps a picture's opacity and paints it white.
const WHITE_MATRIX: &str = "0 0 0 0 1 0 0 0 0 1 0 0 0 0 1 0 0 0 1 0";

/// The mattes of one drawing.
pub(super) struct Mattes<'s> {
    by_target: &'s BTreeMap<Id, Matte>,
    /// Nodes with Preserve transparency (MO8.8).
    keeps_transparency: &'s BTreeSet<Id>,
    hidden_sources: HashSet<Id>,
    area: Aabb,
    /// How many masks the writer is inside now.
    depth: Cell<usize>,
}

impl<'s> Mattes<'s> {
    pub(super) fn new(by_target: &'s BTreeMap<Id, Matte>, keeps_transparency: &'s BTreeSet<Id>, area: Aabb) -> Self {
        let shown: HashSet<Id> =
            by_target.values().filter(|matte| matte.is_source_shown).map(|matte| matte.source).collect();
        let hidden_sources =
            by_target.values().map(|matte| matte.source).filter(|source| !shown.contains(source)).collect();
        Mattes { by_target, keeps_transparency, hidden_sources, area, depth: Cell::new(0) }
    }

    pub(super) fn is_hidden_source(&self, id: Id) -> bool {
        self.hidden_sources.contains(&id)
    }

    pub(super) fn of(&self, id: Id) -> Option<Matte> {
        self.by_target.get(&id).copied()
    }

    fn keeps_transparency(&self, id: Id) -> bool {
        self.keeps_transparency.contains(&id)
    }
}

impl Tree<'_, '_> {
    /// Writes `siblings` in draw order; one with Preserve transparency (MO8.8) is drawn only where the siblings
    /// before it are, so the first sibling with it draws nothing (After Effects' bottom layer too).
    pub(super) fn write_siblings(&self, out: &mut String, siblings: &[Id]) {
        for (index, id) in siblings.iter().enumerate() {
            if self.mattes.keeps_transparency(*id) && !self.mattes.is_hidden_source(*id) {
                self.write_over(out, *id, &siblings[..index]);
            } else {
                self.write(out, *id);
            }
        }
    }

    /// Writes `id` inside a mask of `below`'s picture: opaque where something below is, clear elsewhere.
    fn write_over(&self, out: &mut String, id: Id, below: &[Id]) {
        let depth = self.mattes.depth.get();
        if depth >= MAX_MATTE_DEPTH {
            self.write(out, id);
            return;
        }
        let area = self.mattes.area;
        let size = area.max - area.min;
        let (x, y, width, height) = (num(area.min.x), num(area.min.y), num(size.x), num(size.y));
        let _ = write!(
            out,
            concat!(
                r#"<defs><filter id="fc-keep-white-{id}" color-interpolation-filters="sRGB">"#,
                r#"<feColorMatrix type="matrix" values="{matrix}"/></filter>"#,
                r#"<mask id="fc-keep-{id}" maskUnits="userSpaceOnUse" x="{x}" y="{y}" width="{width}" height="{height}">"#,
                r#"<g filter="url(#fc-keep-white-{id})">"#
            ),
            id = id,
            matrix = WHITE_MATRIX,
            x = x,
            y = y,
            width = width,
            height = height,
        );
        self.mattes.depth.set(depth + 1);
        self.write_siblings(out, below);
        self.mattes.depth.set(depth);
        let _ = write!(out, r#"</g></mask></defs><g mask="url(#fc-keep-{id})">"#);
        self.write(out, id);
        out.push_str("</g>");
    }

    /// Writes `id` masked by `matte`'s source.
    pub(super) fn write_with_matte(&self, out: &mut String, id: Id, matte: Matte) {
        let depth = self.mattes.depth.get();
        if depth >= MAX_MATTE_DEPTH {
            self.write_item(out, id);
            return;
        }
        let area = self.mattes.area;
        let size = area.max - area.min;
        let (x, y, width, height) = (num(area.min.x), num(area.min.y), num(size.x), num(size.y));
        let box_attributes = format!(r#"x="{x}" y="{y}" width="{width}" height="{height}""#);
        out.push_str("<defs>");
        let invert = matte.mode.is_inverted().then(|| {
            let _ = write!(
                out,
                concat!(
                    r#"<filter id="fc-matte-invert-{id}" color-interpolation-filters="sRGB">"#,
                    r#"<feComponentTransfer><feFuncR type="table" tableValues="1 0"/>"#,
                    r#"<feFuncG type="table" tableValues="1 0"/><feFuncB type="table" tableValues="1 0"/>"#,
                    "</feComponentTransfer></filter>"
                ),
                id = id
            );
            format!(r#" filter="url(#fc-matte-invert-{id})""#)
        });
        let white = (!matte.mode.uses_luma()).then(|| {
            let _ = write!(
                out,
                concat!(
                    r#"<filter id="fc-matte-white-{id}" color-interpolation-filters="sRGB">"#,
                    r#"<feColorMatrix type="matrix" values="{matrix}"/></filter>"#
                ),
                id = id,
                matrix = WHITE_MATRIX
            );
            format!(r#" filter="url(#fc-matte-white-{id})""#)
        });
        let _ = write!(
            out,
            r#"<mask id="fc-matte-{id}" maskUnits="userSpaceOnUse" {box_attributes}><g{}><rect {box_attributes}{}/>"#,
            invert.unwrap_or_default(),
            color_attribute("fill", Rgba::rgb(0, 0, 0)),
        );
        let _ = write!(out, "<g{}>", white.unwrap_or_default());
        self.mattes.depth.set(depth + 1);
        self.write_matted(out, matte.source);
        self.mattes.depth.set(depth);
        let _ = write!(out, r#"</g></g></mask></defs><g mask="url(#fc-matte-{id})">"#);
        self.write_item(out, id);
        out.push_str("</g>");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion::composition::MatteMode;
    use crate::export::svg::{Framing, export_framed};
    use crate::math::v2;
    use crate::model::{Document, ItemKind};

    fn board() -> (Document, Id, Id) {
        let mut doc = Document::default();
        let word = doc.add_item(ItemKind::Rect { radius: 0.0 }, v2(50.0, 50.0), v2(100.0, 40.0));
        let wipe = doc.add_item(ItemKind::Rect { radius: 0.0 }, v2(25.0, 50.0), v2(50.0, 40.0));
        (doc, word, wipe)
    }

    fn matted(mode: MatteMode, is_source_shown: bool) -> String {
        let (doc, word, wipe) = board();
        let mattes = BTreeMap::from([(word, Matte { source: wipe, mode, is_source_shown })]);
        let framing = Framing { mattes, ..Framing::default() };
        export_framed(&doc, &[word, wipe], &|_| None, framing).unwrap().svg
    }

    #[test]
    fn a_node_that_keeps_transparency_is_drawn_inside_a_mask_of_what_is_behind_it() {
        let (doc, word, wipe) = board();
        let framing = Framing { keeps_transparency: BTreeSet::from([wipe]), ..Framing::default() };
        let svg = export_framed(&doc, &[word, wipe], &|_| None, framing).unwrap().svg;
        assert_eq!(svg.matches("<rect").count(), 3, "the word in the mask, the word, the wipe");
        assert!(svg.contains("fc-keep-white-") && svg.contains(r#"mask="url(#fc-keep-"#));
        let plain = export_framed(&doc, &[word, wipe], &|_| None, Framing::default()).unwrap().svg;
        assert!(!plain.contains("fc-keep-") && plain.matches("<rect").count() == 2);
    }

    #[test]
    fn a_matted_node_is_drawn_inside_a_mask_of_its_source_and_the_source_is_not_drawn_itself() {
        let svg = matted(MatteMode::Alpha, false);
        assert_eq!(svg.matches("<rect").count(), 3, "the mask's black box, the source in it, the matted node");
        assert!(svg.contains(r#"mask="url(#fc-matte-"#));
        assert!(svg.contains("fc-matte-white-"));
        assert!(!svg.contains("fc-matte-invert-"));
    }

    #[test]
    fn a_shown_source_is_drawn_too() {
        assert_eq!(matted(MatteMode::Alpha, true).matches("<rect").count(), 4);
    }

    #[test]
    fn inverted_modes_invert_the_mask_and_luma_modes_keep_the_sources_colours() {
        let svg = matted(MatteMode::LumaInverted, false);
        assert!(svg.contains("fc-matte-invert-"));
        assert!(!svg.contains("fc-matte-white-"));
    }
}

//! Constraints bound to a band of a layout guide (inventory B12.4): which band a [`ConstraintReference`] names in a
//! frame of a given length, and whether it names one at all.

use super::ConstraintReference;
use crate::layout_guides::{self, GuideAlignment, GuideKind, LayoutGuide};

/// The band `reference` names along one axis of a frame `length` long: its start and end from the frame's edge.
/// `kind` is the guide the axis takes: `Columns` for a horizontal constraint, `Rows` for a vertical one.
///
/// `None` means "measure from the frame": the reference is the frame, or the band is gone (the guide was removed,
/// edited into another kind, made fixed, or has fewer bands now). A child never keeps a binding that points at
/// nothing, so a layout guide edit can't make a frame refuse to lay out.
pub(crate) fn span(
    guides: &[LayoutGuide],
    kind: GuideKind,
    reference: ConstraintReference,
    length: f32,
) -> Option<(f32, f32)> {
    let ConstraintReference::Track { guide, track } = reference else { return None };
    let guide = guides.get(usize::from(guide))?;
    if guide.kind != kind || guide.alignment != GuideAlignment::Stretch {
        return None;
    }
    layout_guides::tracks(guide, length).get(usize::from(track)).copied()
}

/// Refuses a reference that names no band a constraint can follow, with the reason.
pub(crate) fn check(guides: &[LayoutGuide], kind: GuideKind, reference: ConstraintReference) -> Result<(), String> {
    let ConstraintReference::Track { guide, track } = reference else { return Ok(()) };
    let axis = if kind == GuideKind::Columns { "horizontal" } else { "vertical" };
    let wanted = if kind == GuideKind::Columns { "columns" } else { "rows" };
    let Some(found) = guides.get(usize::from(guide)) else {
        return Err(format!("the frame has no layout guide {guide}; it has {}", guides.len()));
    };
    if found.kind != kind {
        return Err(format!("layout guide {guide} is not a `{wanted}` guide, which a {axis} constraint needs"));
    }
    if found.alignment != GuideAlignment::Stretch {
        return Err(format!("layout guide {guide} has a fixed size; only a stretching guide can hold a constraint"));
    }
    if usize::from(track) >= usize::from(found.count) {
        return Err(format!("layout guide {guide} has {} bands; band {track} does not exist", found.count));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn columns(count: u16, alignment: GuideAlignment) -> LayoutGuide {
        LayoutGuide { count, gutter: 0.0, alignment, size: Some(50.0), ..LayoutGuide::default() }
    }

    #[test]
    fn a_band_is_found_for_the_frames_length_and_follows_its_resize() {
        let guides = [columns(4, GuideAlignment::Stretch)];
        let reference = ConstraintReference::Track { guide: 0, track: 2 };
        assert_eq!(span(&guides, GuideKind::Columns, reference, 400.0), Some((200.0, 300.0)));
        assert_eq!(span(&guides, GuideKind::Columns, reference, 800.0), Some((400.0, 600.0)));
    }

    #[test]
    fn a_reference_to_nothing_measures_from_the_frame() {
        let guides = [columns(4, GuideAlignment::Stretch), columns(2, GuideAlignment::Start)];
        let band = |guide, track| ConstraintReference::Track { guide, track };
        assert_eq!(span(&guides, GuideKind::Columns, ConstraintReference::Frame, 400.0), None);
        assert_eq!(span(&guides, GuideKind::Columns, band(0, 4), 400.0), None, "no fifth band");
        assert_eq!(span(&guides, GuideKind::Columns, band(2, 0), 400.0), None, "no third guide");
        assert_eq!(span(&guides, GuideKind::Rows, band(0, 0), 400.0), None, "columns are not rows");
        assert_eq!(span(&guides, GuideKind::Columns, band(1, 0), 400.0), None, "a fixed guide is not followed");
    }

    #[test]
    fn a_reference_that_names_no_band_is_refused_with_the_reason() {
        let guides = [columns(4, GuideAlignment::Stretch), columns(2, GuideAlignment::Center)];
        let band = |guide, track| ConstraintReference::Track { guide, track };
        assert!(check(&guides, GuideKind::Columns, band(0, 3)).is_ok());
        assert!(check(&guides, GuideKind::Columns, ConstraintReference::Frame).is_ok());
        assert!(check(&guides, GuideKind::Columns, band(0, 4)).unwrap_err().contains("band 4"));
        assert!(check(&guides, GuideKind::Columns, band(5, 0)).unwrap_err().contains("no layout guide 5"));
        assert!(check(&guides, GuideKind::Rows, band(0, 0)).unwrap_err().contains("`rows`"));
        assert!(check(&guides, GuideKind::Columns, band(1, 0)).unwrap_err().contains("fixed size"));
    }
}

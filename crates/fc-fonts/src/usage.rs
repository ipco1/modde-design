//! Which fonts a board uses, and whether its project already carries them: the check the app and fc-mcp both run
//! before copying a family into a project (`obtain::carry`).

use crate::{Style, catalogue, installed};
use fc_core::model::{Item, ItemKind};
use fc_core::project_info::{FontSource, ProjectFont};
use fc_core::variables::TextStyle;
use std::collections::{BTreeMap, BTreeSet};

/// Families and the styles wanted of each, by lower-case name; the value keeps the name as first written.
pub type Wanted = BTreeMap<String, (String, BTreeSet<Style>)>;

/// Adds `style` of `family` to `wanted`, unless the family is bundled, empty or a variable reference (`$name`).
pub fn want(wanted: &mut Wanted, family: &str, style: Style) {
    let family = family.trim();
    if family.is_empty() || family.starts_with('$') || is_bundled(family) {
        return;
    }
    let entry = wanted.entry(family.to_lowercase()).or_insert_with(|| (family.to_owned(), BTreeSet::new()));
    entry.1.insert(style);
}

/// Whether the app and fc-core carry `family` themselves (Inter, Geist, Geist Mono).
pub fn is_bundled(family: &str) -> bool {
    fc_core::text_metrics::BUNDLED_FACES.iter().any(|(bundled, _, _)| bundled.eq_ignore_ascii_case(family.trim()))
}

/// Every family the text labels in `items`, the project's `text_styles` and its fonts (font cards) use, with their
/// styles. Uploaded fonts are left out: they are files in the project already.
pub fn families_used(items: &[Item], text_styles: &[TextStyle], fonts: &[ProjectFont]) -> Wanted {
    let mut wanted = Wanted::new();
    for font in fonts {
        if matches!(font.source, FontSource::Uploaded { .. }) {
            continue;
        }
        for weight in &font.weights {
            want(&mut wanted, &font.family, Style::upright(*weight));
        }
    }
    for item in items {
        let ItemKind::Text { text, .. } = &item.kind else { continue };
        let Some(typeface) = &item.typeface else { continue };
        let style = Style::new(typeface.weight, typeface.typography.is_italic);
        if let Some(family) = &typeface.family {
            want(&mut wanted, family, style);
        }
        // Words set in another family (E12.1) need that family too, at the label's weight.
        for family in fc_core::richtext::span_families_of(text) {
            want(&mut wanted, &family, style);
        }
    }
    for style in text_styles {
        if let Some(family) = &style.font_family {
            want(&mut wanted, family, Style::upright(style.font_weight));
        }
    }
    wanted
}

/// Whether `font` carries a face for every style in `styles`: the nearest style its source has (Google Fonts or the
/// installed family), or, when neither is known here, any face of the same slant. An uploaded font is its file.
/// Asks the installed fonts for a system font: scans them on first use, so call it on a worker or after the scan.
pub fn carries(font: &ProjectFont, styles: &[Style]) -> bool {
    let available: Option<Vec<Style>> = match &font.source {
        FontSource::Library { .. } => catalogue::catalogue().find(&font.family).map(|family| family.styles.clone()),
        FontSource::System => installed::find(&font.family).map(|family| family.styles.clone()),
        FontSource::Uploaded { .. } => return true,
    };
    styles.iter().all(|wanted| {
        let snapped = available.as_deref().and_then(|available| crate::nearest_style(available, *wanted));
        match snapped {
            Some(snapped) => {
                font.faces.iter().any(|face| face.weight == snapped.weight && face.is_italic == snapped.is_italic)
            }
            None => font.faces.iter().any(|face| face.is_italic == wanted.is_italic),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::ids::FontId;
    use fc_core::project_info::FontFace;

    fn playfair(faces: &[(u16, bool)]) -> ProjectFont {
        ProjectFont {
            id: FontId(1),
            family: "Playfair Display".into(),
            source: FontSource::google_fonts(),
            weights: faces.iter().map(|(weight, _)| *weight).collect(),
            faces: faces
                .iter()
                .map(|(weight, is_italic)| FontFace { weight: *weight, is_italic: *is_italic, asset: "a.ttf".into() })
                .collect(),
        }
    }

    #[test]
    fn a_family_set_on_one_word_is_wanted_at_the_labels_weight() {
        let kind = ItemKind::Text { text: "a [b]{family=\"Fraunces\"} c".into(), font_size: 14.0 };
        let transform = fc_core::Transform::new(fc_core::v2(0.0, 0.0), fc_core::v2(10.0, 10.0));
        let mut item = Item::new(1, "t".into(), kind, transform);
        item.typeface = Some(fc_core::typeface::Typeface { weight: 500, ..Default::default() });
        let wanted = families_used(&[item], &[], &[]);
        assert!(wanted["fraunces"].1.contains(&Style::new(500, false)));
    }

    #[test]
    fn a_google_font_is_carried_when_it_has_the_nearest_style_of_each_wanted_one() {
        let font = playfair(&[(400, false), (700, false)]);
        assert!(carries(&font, &[Style::upright(400), Style::upright(700)]));
        assert!(!carries(&font, &[Style::upright(600)]), "Playfair has a 600 of its own");
        assert!(!carries(&font, &[Style::new(400, true)]));
        assert!(!carries(&playfair(&[]), &[Style::upright(400)]));
    }

    #[test]
    fn bundled_families_and_variable_references_are_never_wanted() {
        let mut wanted = Wanted::new();
        want(&mut wanted, "geist mono", Style::upright(400));
        want(&mut wanted, "$font-display", Style::upright(400));
        want(&mut wanted, "  ", Style::upright(400));
        want(&mut wanted, "Lora", Style::upright(400));
        want(&mut wanted, "lora", Style::upright(700));
        assert_eq!(wanted.len(), 1);
        assert_eq!(wanted["lora"].0, "Lora");
        assert_eq!(wanted["lora"].1.len(), 2);
    }
}

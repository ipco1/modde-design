//! The faces a Design text label draws with (E3.1, E3.2, E7.1): the label's family at its weight, and the bold
//! face for bold spans.
//!
//! - **Inter** (or no family), **Geist** and **Geist Mono** are bundled (`theme.rs`), each in Regular, Medium and
//!   SemiBold. Bolder weights draw as SemiBold.
//! - **Any other family** is loaded through the font cards' library (`swatch_font::fonts`), which reads one face per
//!   (font, style) on its worker thread, registers it with egui and keeps the budget (`FONT_BYTES_BUDGET`,
//!   `MAX_FACES`). A project font of that family is used as it is (its copied faces first); a family that isn't a
//!   project font yet is looked for among the installed fonts, then on Google Fonts (downloaded once into the
//!   cache). An italic label asks for the italic faces. Until a face is ready the label draws in the app font.
//!
//! [`resolve`] runs in the label's paint (it needs the egui context) and remembers the answer; [`cached`] gives it
//! back without a context, for `Card::rich_text`, which the editor calls too.

use crate::richtext::look::FontFaces;
use crate::swatch_font::fonts::{self, Face};
use eframe::egui::{self, FontFamily, mutex::Mutex};
use fc_core::ids::FontId;
use fc_core::project_info::{FontSource, ProjectFont};
use fc_core::typeface::Typeface;
use fc_fonts::Style;
use std::collections::HashMap;
use std::sync::OnceLock;

/// The weight bold spans of a label get: its own weight plus this, up to 900 (CSS's "bolder" is about this).
const BOLDER_STEP: u16 = 300;
/// Families answered at most; one entry is a family, a weight and two egui family names.
// ponytail: 512 entries is far more than a board's labels use; the map is cleared when it fills rather than evicted.
const MAX_CACHED: usize = 512;
/// The high bit marks the id of an installed family that isn't a project font, so it never meets a real
/// project font id (those count up from 1).
const INSTALLED_FONT_ID_BIT: u64 = 1 << 63;

#[derive(Clone, PartialEq, Eq, Hash)]
struct FaceRequest {
    family: String,
    weight: u16,
    is_italic: bool,
}

fn answers() -> &'static Mutex<HashMap<FaceRequest, FontFaces>> {
    static ANSWERS: OnceLock<Mutex<HashMap<FaceRequest, FontFaces>>> = OnceLock::new();
    ANSWERS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// The faces for a label's typeface, starting to load them if they aren't yet. `None`: draw the label's own look
/// (no family chosen, or the faces aren't ready).
pub fn resolve(ctx: &egui::Context, project_fonts: &[ProjectFont], typeface: Option<&Typeface>) -> Option<FontFaces> {
    let typeface = typeface?;
    let family = typeface.family.as_deref()?;
    resolve_family(ctx, project_fonts, family, typeface.weight, typeface.typography.is_italic)
}

/// The faces of `family` at `weight`, starting to load them if they aren't yet: what a label's family, or a span's
/// own family (E12.1), draws with. `None` until the faces are ready.
pub fn resolve_family(
    ctx: &egui::Context,
    project_fonts: &[ProjectFont],
    family: &str,
    weight: u16,
    is_italic: bool,
) -> Option<FontFaces> {
    if let Some(bundled) = bundled(family, weight) {
        return Some(bundled);
    }
    let request = FaceRequest { family: family.to_owned(), weight, is_italic };
    let font = project_font(project_fonts, family);
    let library = fonts::library(ctx);
    let mut library = library.lock();
    let regular = ready_family(library.face_in_style(ctx, &font, Style::new(weight, is_italic)))?;
    let bold_weight = (weight + BOLDER_STEP).min(fc_core::typeface::MAX_WEIGHT);
    // The bold face loads after the regular one; until then bold spans use the regular face.
    let bold_face = library.face_in_style(ctx, &font, Style::new(bold_weight, is_italic));
    let bold = ready_family(bold_face).unwrap_or_else(|| regular.clone());
    let faces = FontFaces { regular, bold };
    let mut answers = answers().lock();
    if answers.len() >= MAX_CACHED {
        answers.clear();
    }
    answers.insert(request, faces.clone());
    Some(faces)
}

/// What [`resolve`] last answered for this typeface.
pub fn cached(typeface: Option<&Typeface>) -> Option<FontFaces> {
    let typeface = typeface?;
    let family = typeface.family.as_deref()?;
    cached_family(family, typeface.weight, typeface.typography.is_italic)
}

/// What [`resolve_family`] last answered for this family, weight and slant.
pub fn cached_family(family: &str, weight: u16, is_italic: bool) -> Option<FontFaces> {
    if let Some(bundled) = bundled(family, weight) {
        return Some(bundled);
    }
    let request = FaceRequest { family: family.to_owned(), weight, is_italic };
    answers().lock().get(&request).cloned()
}

/// Why `family` can't be drawn, once the font loader has given up on it: not installed, not on Google Fonts, not
/// copied into the project. `None` for a bundled family, one still loading and one that is ready (E7.5, the missing
/// fonts list). Asks for the face like drawing does, so the first call starts the load.
pub fn missing_reason(
    ctx: &egui::Context,
    project_fonts: &[ProjectFont],
    family: &str,
    style: Style,
) -> Option<String> {
    if bundled(family, style.weight).is_some() {
        return None;
    }
    let font = project_font(project_fonts, family);
    let library = fonts::library(ctx);
    let mut library = library.lock();
    match library.face_in_style(ctx, &font, style) {
        Face::Missing(reason) => Some(reason.to_owned()),
        Face::Ready { .. } | Face::Loading => None,
    }
}

fn ready_family(face: Face<'_>) -> Option<FontFamily> {
    match face {
        Face::Ready { family, .. } => Some(family),
        Face::Loading | Face::Missing(_) => None,
    }
}

/// The bundled faces for Inter, Geist and Geist Mono.
fn bundled(family: &str, weight: u16) -> Option<FontFaces> {
    let geist = if family.eq_ignore_ascii_case("Geist") {
        Some(crate::theme::GEIST_FAMILIES)
    } else if family.eq_ignore_ascii_case("Geist Mono") {
        Some(crate::theme::GEIST_MONO_FAMILIES)
    } else {
        None
    };
    if let Some(names) = geist {
        let bold = (weight + BOLDER_STEP).min(fc_core::typeface::MAX_WEIGHT);
        return Some(FontFaces { regular: geist_family(names, weight), bold: geist_family(names, bold) });
    }
    if !family.eq_ignore_ascii_case("Inter") {
        return None;
    }
    let bold = (weight + BOLDER_STEP).min(fc_core::typeface::MAX_WEIGHT);
    Some(FontFaces { regular: fonts::bundled_family(weight), bold: fonts::bundled_family(bold) })
}

/// The bundled Geist (or Geist Mono) face nearest `weight`: Regular, Medium or SemiBold.
fn geist_family(names: [&str; 3], weight: u16) -> FontFamily {
    let name = match weight {
        0..=449 => names[0],
        450..=549 => names[1],
        _ => names[2],
    };
    FontFamily::Name(name.into())
}

/// The project font of `family`, or a family that isn't one yet (installed or on Google Fonts) asked for under an
/// id of its own.
fn project_font(project_fonts: &[ProjectFont], family: &str) -> ProjectFont {
    let found = project_fonts.iter().find(|font| font.family.eq_ignore_ascii_case(family));
    if let Some(found) = found {
        return found.clone();
    }
    ProjectFont {
        id: FontId(installed_font_id(family)),
        family: family.to_owned(),
        source: FontSource::System,
        weights: Vec::new(),
        faces: Vec::new(),
    }
}

/// A stable id for an installed family (FNV-1a of its name, with the high bit set).
fn installed_font_id(family: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in family.to_lowercase().bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash | INSTALLED_FONT_ID_BIT
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inter_geist_and_geist_mono_are_bundled_and_other_families_are_not() {
        assert!(bundled("Inter", 400).is_some());
        assert!(bundled("geist mono", 700).is_some());
        let geist = bundled("Geist", 500).expect("bundled");
        assert_eq!(geist.regular, FontFamily::Name("Geist-Medium".into()));
        assert_eq!(geist.bold, FontFamily::Name("Geist-SemiBold".into()));
        assert!(bundled("Fraunces", 400).is_none());
    }

    #[test]
    fn an_installed_familys_id_is_stable_and_never_a_project_font_id() {
        let id = installed_font_id("Fraunces");
        assert_eq!(id, installed_font_id("fraunces"));
        assert_ne!(id & INSTALLED_FONT_ID_BIT, 0);
    }
}

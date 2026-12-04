//! The bundled fonts: Inter for the interface, Geist and Geist Mono for Design text, the named families that pick a
//! weight, and the `FontId` helpers the widgets use.

use eframe::egui::{FontData, FontDefinitions, FontFamily, FontId};
use std::sync::Arc;

pub const INTER_REGULAR: &[u8] = include_bytes!("../../assets/fonts/Inter-Regular.ttf");
const INTER_MEDIUM: &[u8] = include_bytes!("../../assets/fonts/Inter-Medium.ttf");
const INTER_SEMIBOLD: &[u8] = include_bytes!("../../assets/fonts/Inter-SemiBold.ttf");
const GEIST_MONO: &[u8] = include_bytes!("../../assets/fonts/GeistMono-Regular.ttf");
const GEIST_MONO_MEDIUM: &[u8] = include_bytes!("../../assets/fonts/GeistMono-Medium.ttf");
const GEIST_MONO_SEMIBOLD: &[u8] = include_bytes!("../../assets/fonts/GeistMono-SemiBold.ttf");
const GEIST_REGULAR: &[u8] = include_bytes!("../../assets/fonts/Geist-Regular.ttf");
const GEIST_MEDIUM: &[u8] = include_bytes!("../../assets/fonts/Geist-Medium.ttf");
const GEIST_SEMIBOLD: &[u8] = include_bytes!("../../assets/fonts/Geist-SemiBold.ttf");

/// Named font family for Inter Medium (500).
pub const FAMILY_MEDIUM: &str = "Inter-Medium";
/// Named font family for Inter SemiBold (600).
pub const FAMILY_SEMIBOLD: &str = "Inter-SemiBold";

/// Named egui families of the bundled Geist and Geist Mono faces (Design text labels), by weight: 400, 500, 600.
pub const GEIST_FAMILIES: [&str; 3] = ["Geist-Regular", "Geist-Medium", "Geist-SemiBold"];
pub const GEIST_MONO_FAMILIES: [&str; 3] = ["GeistMono-Regular", "GeistMono-Medium", "GeistMono-SemiBold"];

/// Inter Regular (400) at `size`.
pub fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}

/// Inter Medium (500) at `size`.
pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FAMILY_MEDIUM.into()))
}

/// Inter SemiBold (600) at `size`.
pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FAMILY_SEMIBOLD.into()))
}

/// Geist Mono at `size` (numbers, code).
pub fn mono(size: f32) -> FontId {
    FontId::monospace(size)
}

/// Inter as Proportional, Geist Mono as Monospace, egui's default fonts kept after them as fallback for symbols.
/// Every Inter, Geist and Geist Mono weight is also a named family, with Inter after it for missing characters.
pub(super) fn fonts() -> FontDefinitions {
    let mut defs = FontDefinitions::default();
    for (name, bytes) in [
        ("Inter-Regular", INTER_REGULAR),
        (FAMILY_MEDIUM, INTER_MEDIUM),
        (FAMILY_SEMIBOLD, INTER_SEMIBOLD),
        ("GeistMono-Regular", GEIST_MONO),
        ("GeistMono-Medium", GEIST_MONO_MEDIUM),
        ("GeistMono-SemiBold", GEIST_MONO_SEMIBOLD),
        ("Geist-Regular", GEIST_REGULAR),
        ("Geist-Medium", GEIST_MEDIUM),
        ("Geist-SemiBold", GEIST_SEMIBOLD),
    ] {
        defs.font_data.insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    }

    let proportional = defs.families.entry(FontFamily::Proportional).or_default();
    proportional.insert(0, "Inter-Regular".to_owned());
    let fallback = proportional.clone();

    defs.families.entry(FontFamily::Monospace).or_default().insert(0, "GeistMono-Regular".to_owned());

    let named = [FAMILY_MEDIUM, FAMILY_SEMIBOLD].into_iter().chain(GEIST_FAMILIES).chain(GEIST_MONO_FAMILIES);
    for name in named {
        let mut list = vec![name.to_owned()];
        list.extend(fallback.iter().cloned());
        defs.families.insert(FontFamily::Name(name.into()), list);
    }
    defs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fonts_register_named_families() {
        let defs = fonts();
        assert_eq!(defs.families[&FontFamily::Proportional][0], "Inter-Regular");
        assert_eq!(defs.families[&FontFamily::Monospace][0], "GeistMono-Regular");
        assert!(defs.families.contains_key(&FontFamily::Name(FAMILY_MEDIUM.into())));
        assert!(defs.families.contains_key(&FontFamily::Name(FAMILY_SEMIBOLD.into())));
    }
}

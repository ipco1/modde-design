//! Icons (Design): an item that draws one Phosphor regular icon (owner rule: Phosphor regular, one weight) in its
//! box, in one colour, `style.fill`. Its size is the item's.
//!
//! The 1,512 icons vendored for the app (`fc-app/assets/icons/regular`, MIT) are compiled into fc-core by
//! `build.rs`, so an icon is checked when it is created, found with [`search`] (`icon_search`), and written into
//! the SVG export without reading files. An unknown name is refused with the closest names.
//!
//! Created with `item_create` and kind `{"Icon": {"name": "house"}}` or as an `icon` node of `design_apply`, which
//! also changes its name and colour.

use crate::command::CommandError;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

include!(concat!(env!("OUT_DIR"), "/phosphor_icons.rs"));

/// Side of a new icon (world units), the kit's toolbar icon size.
pub const DEFAULT_SIZE: f32 = 20.0;
/// Most results one search returns.
pub const MAX_RESULTS: usize = 100;
/// Side of the Phosphor `viewBox` (every icon is `0 0 256 256`).
pub const VIEW_BOX_SIDE: f32 = 256.0;

/// Where an icon comes from. Phosphor regular is the only set today.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum IconLibrary {
    #[default]
    Phosphor,
}

/// An icon's own data. Its colour is the item's `style.fill`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Icon {
    #[serde(default)]
    pub library: IconLibrary,
    /// The icon's slug as on phosphoricons.com: `house`, `magnifying-glass`, `caret-down`.
    pub name: String,
}

impl Icon {
    pub fn check(&self) -> Result<(), CommandError> {
        check_name(&self.name).map(|_| ())
    }
}

/// The SVG file of an icon by slug.
pub fn svg(name: &str) -> Option<&'static str> {
    let index = PHOSPHOR_REGULAR.binary_search_by(|(slug, _)| (*slug).cmp(name)).ok()?;
    Some(PHOSPHOR_REGULAR[index].1)
}

/// The markup inside the icon's `<svg>` root (its paths), to nest in another SVG.
pub fn svg_content(name: &str) -> Option<&'static str> {
    let file = svg(name)?;
    let start = file.find('>')? + 1;
    let end = file.rfind("</svg>")?;
    file.get(start..end)
}

/// The slug of a known icon, or an error that names the closest ones.
pub fn check_name(name: &str) -> Result<&'static str, CommandError> {
    let wanted = name.trim().to_ascii_lowercase();
    if let Ok(index) = PHOSPHOR_REGULAR.binary_search_by(|(slug, _)| (*slug).cmp(wanted.as_str())) {
        return Ok(PHOSPHOR_REGULAR[index].0);
    }
    let close = search(&wanted, 6);
    let hint = if close.is_empty() { "icon_search lists them".to_owned() } else { format!("try {}", close.join(", ")) };
    Err(CommandError(format!("no Phosphor icon `{name}`; {hint}")))
}

/// Common UI words and the Phosphor slug that draws them, for searches that use another set's names.
// ponytail: a short hand-made list (Lucide and Material names the agent tends to use); Phosphor's own tags aren't
// vendored. Extend it when searches miss.
const SYNONYMS: &[(&str, &str)] = &[
    ("search", "magnifying-glass"),
    ("settings", "gear"),
    ("cog", "gear"),
    ("home", "house"),
    ("delete", "trash"),
    ("remove", "trash"),
    ("edit", "pencil-simple"),
    ("close", "x"),
    ("menu", "list"),
    ("hamburger", "list"),
    ("filter", "funnel"),
    ("mail", "envelope"),
    ("email", "envelope"),
    ("alert", "warning"),
    ("error", "warning-circle"),
    ("cart", "shopping-cart"),
    ("bag", "shopping-bag"),
    ("logout", "sign-out"),
    ("login", "sign-in"),
    ("add", "plus"),
    ("more", "dots-three"),
    ("chevron", "caret-down"),
    ("users", "users"),
    ("customers", "users"),
    ("orders", "receipt"),
    ("dashboard", "squares-four"),
    ("analytics", "chart-bar"),
    ("chart", "chart-bar"),
    ("products", "package"),
    ("help", "question"),
    ("notification", "bell"),
    ("download", "download-simple"),
    ("upload", "upload-simple"),
    ("refresh", "arrows-clockwise"),
    ("sort", "arrows-down-up"),
    ("external", "arrow-square-out"),
    ("money", "currency-dollar"),
    ("dollar", "currency-dollar"),
    ("discount", "tag"),
    ("store", "storefront"),
    ("shop", "storefront"),
    ("time", "clock"),
    ("date", "calendar-blank"),
];

/// Icon slugs matching `query`, best first: the exact slug, synonyms, slugs that start with it, slugs holding
/// every word of it, then slugs one or two edits away. At most `limit` (and [`MAX_RESULTS`]).
pub fn search(query: &str, limit: usize) -> Vec<&'static str> {
    let query = query.trim().to_ascii_lowercase().replace([' ', '_'], "-");
    let limit = limit.clamp(1, MAX_RESULTS);
    if query.is_empty() {
        return PHOSPHOR_REGULAR.iter().take(limit).map(|(slug, _)| *slug).collect();
    }
    let words: Vec<&str> = query.split('-').filter(|word| !word.is_empty()).collect();
    let mut ranked: Vec<(u8, usize, usize, &'static str)> = Vec::new();
    for (slug, _) in PHOSPHOR_REGULAR {
        let distance = edit_distance(slug, &query);
        let rank = if *slug == query {
            0
        } else if SYNONYMS.iter().any(|(word, target)| *word == query && target == slug) {
            1
        } else if slug.starts_with(query.as_str()) {
            2
        } else if words.iter().all(|word| slug.contains(word)) {
            3
        } else if distance <= 2 {
            4
        } else {
            continue;
        };
        ranked.push((rank, distance, slug.len(), slug));
    }
    ranked.sort();
    ranked.into_iter().take(limit).map(|(_, _, _, slug)| slug).collect()
}

/// Levenshtein distance between two ASCII slugs.
fn edit_distance(a: &str, b: &str) -> usize {
    let b = b.as_bytes();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, a_byte) in a.bytes().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, b_byte) in b.iter().enumerate() {
            let above = row[j + 1];
            let cost = usize::from(a_byte != *b_byte);
            row[j + 1] = (above + 1).min(row[j] + 1).min(diagonal + cost);
            diagonal = above;
        }
    }
    row[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_vendored_set_is_compiled_in_and_sorted() {
        assert!(PHOSPHOR_REGULAR.len() > 1_500);
        assert!(PHOSPHOR_REGULAR.windows(2).all(|pair| pair[0].0 < pair[1].0));
        assert!(svg_content("house").unwrap().starts_with("<path"));
    }

    #[test]
    fn search_finds_the_slug_synonyms_and_near_misses() {
        assert_eq!(search("house", 3)[0], "house");
        assert_eq!(search("search", 3)[0], "magnifying-glass");
        assert!(search("magnifying", 5).contains(&"magnifying-glass"));
        assert!(search("housse", 5).contains(&"house"));
    }

    #[test]
    fn an_unknown_name_is_refused_with_suggestions() {
        let error = check_name("hous").unwrap_err();
        assert!(error.0.contains("house"), "{}", error.0);
        assert_eq!(check_name("Caret-Down").unwrap(), "caret-down");
    }
}

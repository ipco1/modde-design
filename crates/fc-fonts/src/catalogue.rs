//! The Google Fonts catalogue: every family with its category, styles, popularity and licence.
//!
//! A snapshot (`data/google-fonts.tsv`, written by `scripts/fonts/google_fonts_snapshot.py`) is compiled in, so
//! search works offline from the first run. [`refresh_in_background`] fetches the live list from
//! `https://fonts.google.com/metadata/fonts` (no API key) at most once a day, writes it to the cache folder and
//! swaps it in; families Google added since the snapshot then show up too. [`catalogue`] never touches the disk
//! or the network, so the UI thread can call it.
//!
//! The snapshot's line format, one family per line:
//!
//! ```text
//! family <TAB> category <TAB> normal weights / italic weights <TAB> popularity rank <TAB> licence
//! Playfair Display→serif→400,500,600,700,800,900/400,500,600,700,800,900→22→ofl    (→ is a tab)
//! ```

use crate::Style;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Once, RwLock};
use std::time::{Duration, SystemTime};

/// The catalogue compiled into the binary.
const SNAPSHOT: &str = include_str!("../data/google-fonts.tsv");
/// Where the live list comes from.
pub const METADATA_URL: &str = "https://fonts.google.com/metadata/fonts";
/// How old the cached list may get before it is fetched again.
pub const REFRESH_AFTER: Duration = Duration::from_secs(24 * 60 * 60);
/// The cached list, inside the cache folder.
const CACHE_FILE: &str = "google-fonts.tsv";
/// Largest metadata response read. It was 2.7 MB in November 2026.
const MAX_METADATA_BYTES: u64 = 16 * 1024 * 1024;
/// Time for the whole metadata request.
const METADATA_TIMEOUT: Duration = Duration::from_secs(30);
/// Families read at most from any list, so a hostile or broken file can't grow memory without end.
const MAX_FAMILIES: usize = 10_000;
/// A refreshed list with fewer families than this is taken as broken and ignored (the snapshot has ~1 960).
const MIN_FAMILIES: usize = 1_000;
/// Styles one family lists at most (nine weights, upright and italic, with room to spare).
const MAX_STYLES: usize = 40;

/// What a family looks like, as Google Fonts sorts them.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Sans,
    Serif,
    Display,
    Handwriting,
    Mono,
}

impl Category {
    pub const ALL: [Category; 5] =
        [Category::Sans, Category::Serif, Category::Display, Category::Handwriting, Category::Mono];

    /// The name a person reads, such as "Sans serif".
    pub fn label(self) -> &'static str {
        match self {
            Category::Sans => "Sans serif",
            Category::Serif => "Serif",
            Category::Display => "Display",
            Category::Handwriting => "Handwriting",
            Category::Mono => "Monospace",
        }
    }

    /// The snapshot's short name, such as `sans`.
    pub fn key(self) -> &'static str {
        match self {
            Category::Sans => "sans",
            Category::Serif => "serif",
            Category::Display => "display",
            Category::Handwriting => "handwriting",
            Category::Mono => "mono",
        }
    }

    fn from_key(key: &str) -> Option<Category> {
        Category::ALL.into_iter().find(|category| category.key() == key)
    }

    /// Google's own name in the metadata, such as "Sans Serif".
    fn from_google(name: &str) -> Option<Category> {
        match name {
            "Sans Serif" => Some(Category::Sans),
            "Serif" => Some(Category::Serif),
            "Display" => Some(Category::Display),
            "Handwriting" => Some(Category::Handwriting),
            "Monospace" => Some(Category::Mono),
            _ => None,
        }
    }
}

/// The licence a Google Fonts family is under. All of them let a project carry the files and an export ship them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Licence {
    /// SIL Open Font License 1.1 (most families).
    Ofl,
    Apache,
    /// Ubuntu Font Licence 1.0.
    Ufl,
}

impl Licence {
    pub fn name(self) -> &'static str {
        match self {
            Licence::Ofl => "SIL Open Font License 1.1",
            Licence::Apache => "Apache License 2.0",
            Licence::Ufl => "Ubuntu Font Licence 1.0",
        }
    }

    pub fn url(self) -> &'static str {
        match self {
            Licence::Ofl => "https://openfontlicense.org",
            Licence::Apache => "https://www.apache.org/licenses/LICENSE-2.0",
            Licence::Ufl => "https://ubuntu.com/legal/font-licence",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Licence::Ofl => "ofl",
            Licence::Apache => "apache",
            Licence::Ufl => "ufl",
        }
    }

    fn from_key(key: &str) -> Option<Licence> {
        [Licence::Ofl, Licence::Apache, Licence::Ufl].into_iter().find(|licence| licence.key() == key)
    }
}

/// One Google Fonts family.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GoogleFamily {
    /// As Google writes it, such as "Playfair Display".
    pub family: String,
    pub category: Category,
    /// Every style the family has, upright first, lightest first.
    pub styles: Vec<Style>,
    /// Rank on Google Fonts, 1 = the most used.
    pub popularity: u32,
    pub licence: Licence,
}

impl GoogleFamily {
    /// The style of this family nearest `wanted`.
    pub fn nearest(&self, wanted: Style) -> Style {
        crate::nearest_style(&self.styles, wanted).unwrap_or(wanted)
    }
}

/// Every Google Fonts family, alphabetical, with a lookup by name that ignores case.
#[derive(Debug, Default)]
pub struct Catalogue {
    families: Vec<GoogleFamily>,
    by_name: HashMap<String, usize>,
}

impl Catalogue {
    /// A catalogue of `families`, sorted by name; a repeated name (ignoring case) keeps the first.
    pub fn from_families(mut families: Vec<GoogleFamily>) -> Catalogue {
        families.sort_by_key(|family| family.family.to_lowercase());
        families.dedup_by(|a, b| a.family.eq_ignore_ascii_case(&b.family));
        let by_name = families.iter().enumerate().map(|(index, family)| (family.family.to_lowercase(), index)).collect();
        Catalogue { families, by_name }
    }

    pub fn families(&self) -> &[GoogleFamily] {
        &self.families
    }

    pub fn len(&self) -> usize {
        self.families.len()
    }

    pub fn is_empty(&self) -> bool {
        self.families.is_empty()
    }

    /// The family named `family`, ignoring case and surrounding spaces.
    pub fn find(&self, family: &str) -> Option<&GoogleFamily> {
        let index = self.by_name.get(&family.trim().to_lowercase())?;
        self.families.get(*index)
    }
}

static CURRENT: RwLock<Option<Arc<Catalogue>>> = RwLock::new(None);
static REFRESH_STARTED: Once = Once::new();

/// The catalogue in use: the refreshed list once one is loaded, else the compiled-in snapshot. No I/O.
pub fn catalogue() -> Arc<Catalogue> {
    if let Some(current) = CURRENT.read().unwrap_or_else(|poisoned| poisoned.into_inner()).as_ref() {
        return Arc::clone(current);
    }
    let mut current = CURRENT.write().unwrap_or_else(|poisoned| poisoned.into_inner());
    let catalogue = current.get_or_insert_with(|| Arc::new(Catalogue::from_families(parse_snapshot(SNAPSHOT))));
    Arc::clone(catalogue)
}

fn replace(catalogue: Catalogue) {
    *CURRENT.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Arc::new(catalogue));
}

/// Loads the cached list and, when it is older than [`REFRESH_AFTER`] (or missing), fetches the live one, on a
/// thread of its own. Runs once per process; later calls do nothing. `on_change` runs when a new list is in use
/// (the app asks for a repaint).
pub fn refresh_in_background(on_change: impl FnOnce() + Send + 'static) {
    REFRESH_STARTED.call_once(|| {
        let spawned = std::thread::Builder::new().name("fc-fonts-catalogue".to_owned()).spawn(move || {
            let Some(path) = crate::cache::cache_dir().map(|folder| folder.join(CACHE_FILE)) else { return };
            if refresh(&path, SystemTime::now()) {
                on_change();
            }
        });
        if let Err(error) = spawned {
            eprintln!("font catalogue refresh: {error}");
        }
    });
}

/// Uses the list cached at `path` and fetches a new one when it is stale. Returns whether the list in use
/// changed. Failures keep the list in use: the catalogue is a convenience, never a reason to stop.
fn refresh(path: &Path, now: SystemTime) -> bool {
    let mut changed = false;
    if let Some(cached) = read_cached(path) {
        replace(cached);
        changed = true;
    }
    if !is_stale(path, now) {
        return changed;
    }
    match fetch_live() {
        Ok(families) => {
            let text = write_snapshot(&families);
            if let Err(error) = crate::cache::write_atomically(path, text.as_bytes()) {
                eprintln!("font catalogue: can't write {}: {error}", path.display());
            }
            replace(Catalogue::from_families(families));
            true
        }
        Err(error) => {
            eprintln!("font catalogue: {error}");
            changed
        }
    }
}

fn read_cached(path: &Path) -> Option<Catalogue> {
    let text = std::fs::read_to_string(path).ok()?;
    let families = parse_snapshot(&text);
    if families.len() < MIN_FAMILIES {
        return None;
    }
    Some(Catalogue::from_families(families))
}

/// Whether the file at `path` is missing or older than [`REFRESH_AFTER`].
fn is_stale(path: &Path, now: SystemTime) -> bool {
    let modified = std::fs::metadata(path).and_then(|metadata| metadata.modified());
    let Ok(modified) = modified else { return true };
    now.duration_since(modified).is_ok_and(|age| age > REFRESH_AFTER)
}

/// The path of the cached list, for reports (`font_search` tells the agent where things live).
pub fn cache_file() -> Option<PathBuf> {
    crate::cache::cache_dir().map(|folder| folder.join(CACHE_FILE))
}

fn fetch_live() -> Result<Vec<GoogleFamily>, String> {
    let limits = fc_net::Limits { timeout: METADATA_TIMEOUT, max_bytes: MAX_METADATA_BYTES, max_redirects: 3 };
    let fetched = fc_net::fetch(METADATA_URL, limits).map_err(|error| error.to_string())?;
    let text = String::from_utf8(fetched.body).map_err(|_| "the font list isn't UTF-8 text".to_owned())?;
    let families = parse_metadata(&text, &catalogue())?;
    if families.len() < MIN_FAMILIES {
        return Err(format!("the font list has only {} families", families.len()));
    }
    Ok(families)
}

/// Reads the snapshot format. Lines that don't parse are skipped.
pub fn parse_snapshot(text: &str) -> Vec<GoogleFamily> {
    text.lines().take(MAX_FAMILIES).filter_map(parse_line).collect()
}

fn parse_line(line: &str) -> Option<GoogleFamily> {
    let mut fields = line.split('\t');
    let family = check_family(fields.next()?)?;
    let category = Category::from_key(fields.next()?)?;
    let (normal, italic) = fields.next()?.split_once('/')?;
    let popularity = fields.next()?.parse().ok()?;
    let licence = Licence::from_key(fields.next()?.trim())?;
    let mut styles = weights(normal, false)?;
    styles.extend(weights(italic, true)?);
    if styles.is_empty() || styles.len() > MAX_STYLES {
        return None;
    }
    Some(GoogleFamily { family, category, styles, popularity, licence })
}

/// `"400,700"` as upright or italic styles. `None` when a weight isn't a number in 1–1000.
fn weights(list: &str, is_italic: bool) -> Option<Vec<Style>> {
    let mut styles = Vec::new();
    for weight in list.split(',').filter(|weight| !weight.is_empty()) {
        let weight: u16 = weight.trim().parse().ok()?;
        if !fc_core::kinds::font::WEIGHT_RANGE.contains(&weight) {
            return None;
        }
        styles.push(Style { weight, is_italic });
    }
    Some(styles)
}

/// A family name as stored: trimmed, not empty, no tabs or line breaks, within fc-core's length limit.
fn check_family(name: &str) -> Option<String> {
    let name = name.trim();
    let is_ok = !name.is_empty()
        && name.chars().count() <= fc_core::typeface::MAX_FAMILY_CHARS
        && !name.chars().any(char::is_control);
    if is_ok { Some(name.to_owned()) } else { None }
}

/// The metadata's shape: only the fields the catalogue keeps.
#[derive(serde::Deserialize)]
struct Metadata {
    #[serde(rename = "familyMetadataList")]
    families: Vec<FamilyMetadata>,
}

#[derive(serde::Deserialize)]
struct FamilyMetadata {
    family: String,
    category: String,
    /// Keys such as `"400"` and `"700i"`.
    fonts: HashMap<String, serde::de::IgnoredAny>,
    #[serde(default)]
    popularity: u32,
}

/// Reads Google's metadata JSON (with or without its `)]}'` guard line). Licences aren't in it: a family keeps
/// the one `known` gives it, and a new family is taken as OFL, like most of Google Fonts.
pub fn parse_metadata(text: &str, known: &Catalogue) -> Result<Vec<GoogleFamily>, String> {
    let json = text.trim_start().strip_prefix(")]}'").unwrap_or(text);
    let metadata: Metadata = serde_json::from_str(json).map_err(|error| format!("the font list didn't parse: {error}"))?;
    let mut families = Vec::new();
    for entry in metadata.families.into_iter().take(MAX_FAMILIES) {
        let Some(family) = check_family(&entry.family) else { continue };
        let Some(category) = Category::from_google(&entry.category) else { continue };
        let mut styles: Vec<Style> = entry.fonts.keys().filter_map(|key| metadata_style(key)).collect();
        styles.sort_by_key(|style| (style.is_italic, style.weight));
        if styles.is_empty() || styles.len() > MAX_STYLES {
            continue;
        }
        let licence = known.find(&family).map_or(Licence::Ofl, |known| known.licence);
        families.push(GoogleFamily { family, category, styles, popularity: entry.popularity, licence });
    }
    Ok(families)
}

/// `"400"` or `"400i"`.
fn metadata_style(key: &str) -> Option<Style> {
    let (weight, is_italic) = match key.strip_suffix('i') {
        Some(weight) => (weight, true),
        None => (key, false),
    };
    let weight: u16 = weight.parse().ok()?;
    if !fc_core::kinds::font::WEIGHT_RANGE.contains(&weight) {
        return None;
    }
    Some(Style { weight, is_italic })
}

/// The snapshot format of `families`.
fn write_snapshot(families: &[GoogleFamily]) -> String {
    let mut text = String::new();
    for family in families {
        let list = |is_italic: bool| -> String {
            let weights: Vec<String> = family
                .styles
                .iter()
                .filter(|style| style.is_italic == is_italic)
                .map(|style| style.weight.to_string())
                .collect();
            weights.join(",")
        };
        let line = format!(
            "{}\t{}\t{}/{}\t{}\t{}\n",
            family.family,
            family.category.key(),
            list(false),
            list(true),
            family.popularity,
            family.licence.key()
        );
        text.push_str(&line);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_compiled_in_snapshot_has_every_google_family() {
        let catalogue = catalogue();
        assert!(catalogue.len() >= 1_900, "{} families", catalogue.len());
        let playfair = catalogue.find("playfair display").expect("Playfair Display is on Google Fonts");
        assert_eq!(playfair.family, "Playfair Display");
        assert_eq!(playfair.category, Category::Serif);
        assert!(playfair.styles.contains(&Style::new(700, true)));
        assert_eq!(playfair.licence, Licence::Ofl);
        assert_eq!(catalogue.find("Roboto").map(|roboto| roboto.licence), Some(Licence::Ofl));
        assert_eq!(catalogue.find("Ubuntu").map(|ubuntu| ubuntu.licence), Some(Licence::Ufl));
    }

    #[test]
    fn a_bad_snapshot_line_is_skipped_and_the_rest_still_reads() {
        let text = "Good\tserif\t400,700/400\t5\tofl\n\
                    \n\
                    No tabs here\n\
                    Bad weight\tsans\t0/\t1\tofl\n\
                    Huge weight\tsans\t99999/\t1\tofl\n\
                    Bad category\tcomic\t400/\t1\tofl\n\
                    No styles\tsans\t/\t1\tofl\n\
                    Ünïcödé Sans\tsans\t400/\t2\tapache\n";
        let families = parse_snapshot(text);
        let names: Vec<&str> = families.iter().map(|family| family.family.as_str()).collect();
        assert_eq!(names, ["Good", "Ünïcödé Sans"]);
        assert_eq!(families[0].styles, [Style::upright(400), Style::upright(700), Style::new(400, true)]);
        assert_eq!(families[1].licence, Licence::Apache);
    }

    #[test]
    fn a_family_name_too_long_or_with_control_characters_is_refused() {
        assert!(check_family(&"x".repeat(fc_core::typeface::MAX_FAMILY_CHARS + 1)).is_none());
        assert!(check_family("Bell\u{7}").is_none());
        assert!(check_family("   ").is_none());
        assert_eq!(check_family(" Lora ").as_deref(), Some("Lora"));
    }

    #[test]
    fn writing_then_reading_the_snapshot_format_gives_the_same_families() {
        let families = parse_snapshot(SNAPSHOT);
        assert_eq!(parse_snapshot(&write_snapshot(&families)), families);
    }

    #[test]
    fn the_metadata_json_reads_with_its_guard_line_and_keeps_known_licences() {
        let json = r#")]}'
{"familyMetadataList": [
  {"family": "Ubuntu", "category": "Sans Serif", "fonts": {"400": {}, "700i": {}}, "popularity": 40},
  {"family": "Brand New", "category": "Display", "fonts": {"400": {}}, "popularity": 1900},
  {"family": "Odd", "category": "Unknown", "fonts": {"400": {}}},
  {"family": "No styles", "category": "Serif", "fonts": {"abc": {}}}
]}"#;
        let known = Catalogue::from_families(parse_snapshot(SNAPSHOT));
        let families = parse_metadata(json, &known).unwrap();
        let names: Vec<&str> = families.iter().map(|family| family.family.as_str()).collect();
        assert_eq!(names, ["Ubuntu", "Brand New"]);
        assert_eq!(families[0].licence, Licence::Ufl);
        assert_eq!(families[0].styles, [Style::upright(400), Style::new(700, true)]);
        assert_eq!(families[1].licence, Licence::Ofl);
        assert!(parse_metadata("not json", &known).is_err());
        assert!(parse_metadata("", &known).is_err());
    }

    #[test]
    fn a_missing_or_old_cache_file_is_stale_and_a_fresh_one_is_not() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(CACHE_FILE);
        let now = SystemTime::now();
        assert!(is_stale(&path, now));
        std::fs::write(&path, "x").unwrap();
        assert!(!is_stale(&path, now));
        assert!(is_stale(&path, now + REFRESH_AFTER + Duration::from_secs(60)));
    }

    #[test]
    fn a_cached_list_with_too_few_families_is_ignored() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(CACHE_FILE);
        std::fs::write(&path, "Lonely\tsans\t400/\t1\tofl\n").unwrap();
        assert!(read_cached(&path).is_none());
        std::fs::write(&path, SNAPSHOT).unwrap();
        assert!(read_cached(&path).is_some_and(|cached| cached.len() >= MIN_FAMILIES));
    }

    #[test]
    #[ignore = "network: fetches the live Google Fonts list"]
    fn the_live_list_parses_into_as_many_families_as_the_snapshot() {
        let families = fetch_live().unwrap();
        assert!(families.len() >= parse_snapshot(SNAPSHOT).len() - 50, "{}", families.len());
    }
}

//! One search over the fonts a project can use: the project's own fonts, the installed families and every
//! Google Fonts family. The font picker and the `font_search` tool both read it.
//!
//! A family is listed once, in the first section that has it (project, then installed, then Google Fonts), with
//! flags for the others. Within a section, names that start with the query come before names that only contain
//! it; the project and installed sections are alphabetical, Google Fonts goes by popularity. Installed families
//! that aren't on Google Fonts have no category, so a category filter leaves them out.

use crate::catalogue::{Catalogue, Category, Licence};
use crate::installed::InstalledFamily;
use crate::Style;
use fc_core::project_info::ProjectFont;
use serde::Serialize;
use std::collections::{HashMap, HashSet};

/// Where a family is listed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Section {
    /// The project's fonts (font cards, uploads, fonts its text uses that it carries).
    Project,
    Installed,
    GoogleFonts,
}

/// What to search for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query<'a> {
    /// Part of the family name, ignoring case. Empty: everything.
    pub text: &'a str,
    pub category: Option<Category>,
    /// Only this section.
    pub section: Option<Section>,
    pub limit: usize,
}

/// One family found.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FontMatch {
    pub family: String,
    pub section: Section,
    pub is_installed: bool,
    pub on_google_fonts: bool,
    /// The project has a font of this family.
    pub in_project: bool,
    /// The project carries the files, so it shows the same on any computer.
    pub travels_with_project: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<Category>,
    /// The styles there are: the installed ones, else Google's, else the project font's weights.
    pub styles: Vec<Style>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub licence: Option<Licence>,
}

/// Searches `project`, `installed` and `google` (in that order) for `query`.
pub fn search(
    query: &Query<'_>,
    project: &[ProjectFont],
    installed: &[InstalledFamily],
    google: &Catalogue,
) -> Vec<FontMatch> {
    let needle = query.text.trim().to_lowercase();
    let lookup = Lookup::new(project, installed, google);
    let mut seen: HashSet<String> = HashSet::new();
    let mut sections: [Vec<(u8, FontMatch)>; 3] = Default::default();
    let project_names = project.iter().map(|font| font.family.as_str());
    let installed_names = installed.iter().map(|family| family.family.as_str());
    let mut by_popularity: Vec<_> = google.families().iter().collect();
    by_popularity.sort_by_key(|family| family.popularity);
    let google_names = by_popularity.into_iter().map(|family| family.family.as_str());
    let all: [(Section, Box<dyn Iterator<Item = &str>>); 3] = [
        (Section::Project, Box::new(project_names)),
        (Section::Installed, Box::new(installed_names)),
        (Section::GoogleFonts, Box::new(google_names)),
    ];
    for (index, (section, names)) in all.into_iter().enumerate() {
        for name in names {
            let Some(rank) = name_rank(name, &needle) else { continue };
            if !seen.insert(name.to_lowercase()) {
                continue;
            }
            sections[index].push((rank, lookup.describe(name, section)));
        }
    }
    let mut found: Vec<FontMatch> = Vec::new();
    for (index, section) in [Section::Project, Section::Installed, Section::GoogleFonts].into_iter().enumerate() {
        if query.section.is_some_and(|only| only != section) {
            continue;
        }
        let mut list = std::mem::take(&mut sections[index]);
        // Stable: alphabetical (project, installed) or by popularity (Google) within each rank.
        list.sort_by_key(|(rank, _)| *rank);
        let is_wanted = |matched: &FontMatch| query.category.is_none_or(|category| matched.category == Some(category));
        found.extend(list.into_iter().map(|(_, matched)| matched).filter(is_wanted));
    }
    found.truncate(query.limit);
    found
}

/// 0 when `name` starts with `needle` (lower case), 1 when it only contains it, `None` when it doesn't, ignoring
/// case.
fn name_rank(name: &str, needle: &str) -> Option<u8> {
    if needle.is_empty() {
        return Some(0);
    }
    let name = name.to_lowercase();
    if name.starts_with(needle) {
        return Some(0);
    }
    if name.contains(needle) { Some(1) } else { None }
}

/// The three lists by lower-case family name, built once per search so describing a family costs no scan.
struct Lookup<'a> {
    project: HashMap<String, &'a ProjectFont>,
    installed: HashMap<String, &'a InstalledFamily>,
    google: &'a Catalogue,
}

impl<'a> Lookup<'a> {
    fn new(project: &'a [ProjectFont], installed: &'a [InstalledFamily], google: &'a Catalogue) -> Lookup<'a> {
        Lookup {
            project: project.iter().map(|font| (font.family.to_lowercase(), font)).collect(),
            installed: installed.iter().map(|family| (family.family.to_lowercase(), family)).collect(),
            google,
        }
    }

    fn describe(&self, family: &str, section: Section) -> FontMatch {
        let key = family.to_lowercase();
        let project_font = self.project.get(&key).copied();
        let installed_family = self.installed.get(&key).copied();
        let google_family = self.google.find(family);
        let styles = match (installed_family, google_family, project_font) {
            (Some(installed), _, _) => installed.styles.clone(),
            (None, Some(google), _) => google.styles.clone(),
            (None, None, Some(font)) => font.weights.iter().map(|weight| Style::upright(*weight)).collect(),
            (None, None, None) => Vec::new(),
        };
        FontMatch {
            family: family.to_owned(),
            section,
            is_installed: installed_family.is_some(),
            on_google_fonts: google_family.is_some(),
            in_project: project_font.is_some(),
            travels_with_project: project_font.is_some_and(ProjectFont::travels_with_project),
            category: google_family.map(|google| google.category),
            styles,
            licence: google_family.map(|google| google.licence),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalogue::parse_snapshot;
    use fc_core::ids::FontId;
    use fc_core::project_info::FontSource;

    fn google() -> Catalogue {
        let text = "Lora\tserif\t400,700/400\t30\tofl\n\
                    Playfair Display\tserif\t400,700/400\t20\tofl\n\
                    Play\tsans\t400/\t90\tofl\n\
                    Roboto\tsans\t400/\t2\tofl\n";
        Catalogue::from_families(parse_snapshot(text))
    }

    fn installed() -> Vec<InstalledFamily> {
        vec![
            InstalledFamily { family: "DejaVu Sans".into(), styles: vec![Style::upright(400)] },
            InstalledFamily { family: "Roboto".into(), styles: vec![Style::upright(100), Style::upright(400)] },
        ]
    }

    fn project() -> Vec<ProjectFont> {
        vec![ProjectFont {
            id: FontId(1),
            family: "Lora".into(),
            source: FontSource::google_fonts(),
            weights: vec![400],
            faces: Vec::new(),
        }]
    }

    fn families(found: &[FontMatch]) -> Vec<(&str, Section)> {
        found.iter().map(|matched| (matched.family.as_str(), matched.section)).collect()
    }

    #[test]
    fn every_family_is_listed_once_in_its_first_section() {
        let query = Query { limit: 100, ..Default::default() };
        let found = search(&query, &project(), &installed(), &google());
        assert_eq!(
            families(&found),
            [
                ("Lora", Section::Project),
                ("DejaVu Sans", Section::Installed),
                ("Roboto", Section::Installed),
                ("Playfair Display", Section::GoogleFonts),
                ("Play", Section::GoogleFonts),
            ]
        );
        let roboto = &found[2];
        assert!(roboto.is_installed && roboto.on_google_fonts && !roboto.in_project);
        assert_eq!(roboto.styles.len(), 2, "the installed styles");
        assert_eq!(found[0].category, Some(Category::Serif));
    }

    #[test]
    fn names_that_start_with_the_query_come_first() {
        let query = Query { text: "PLAY", limit: 100, ..Default::default() };
        let found = search(&query, &[], &[], &google());
        assert_eq!(families(&found), [("Playfair Display", Section::GoogleFonts), ("Play", Section::GoogleFonts)]);
        let query = Query { text: "ay", limit: 100, ..Default::default() };
        assert_eq!(search(&query, &[], &[], &google()).len(), 2);
    }

    #[test]
    fn a_category_or_section_filter_and_the_limit_narrow_the_list() {
        let serif = Query { category: Some(Category::Serif), limit: 100, ..Default::default() };
        let found = search(&serif, &project(), &installed(), &google());
        assert_eq!(families(&found), [("Lora", Section::Project), ("Playfair Display", Section::GoogleFonts)]);
        let only_installed = Query { section: Some(Section::Installed), limit: 1, ..Default::default() };
        let found = search(&only_installed, &project(), &installed(), &google());
        assert_eq!(families(&found), [("DejaVu Sans", Section::Installed)]);
    }

    #[test]
    fn a_query_with_accents_or_odd_characters_does_not_panic() {
        for text in ["é", "🦇", "\u{0}", "  "] {
            let query = Query { text, limit: 10, ..Default::default() };
            let _ = search(&query, &project(), &installed(), &google());
        }
    }
}

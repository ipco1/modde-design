//! Replacing one section of a page (DR16.5.3), so an agent can rewrite the part under one heading without sending
//! the whole text back. A section runs from its heading to the next heading of the same or a higher level (fewer
//! `#`), or to the end of the page: under `## Cast`, a `### Butler` heading is part of the section.

use super::{OutlineEntry, outline};
use crate::command::CommandError;
use crate::model::Id;
use crate::richtext::lines::lines;
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::ops::Range;

/// Replaces one section of a page's text: what is under a heading, down to the next heading of the same or a higher
/// level. The heading stays unless `include_heading` is set; then `content` replaces the heading too (start it with
/// the new heading, or leave it out to merge the section into the one above). Empty `content` clears the section.
/// The headings a page has are `page_read`'s outline.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PageSectionReplace {
    pub board: BoardId,
    pub item: Id,
    /// The heading's text as a reader sees it (as the outline lists it), compared without case and outer spaces.
    pub heading: String,
    /// Which heading, when several have that text: 0 is the first (default).
    #[serde(default)]
    pub occurrence: usize,
    /// The section's new Markdown.
    pub content: String,
    /// Also replace the heading line. Default: keep it.
    #[serde(default)]
    pub include_heading: bool,
}

/// `text` with the section `replace` names swapped for its content.
pub(crate) fn replace(text: &str, replace: &PageSectionReplace) -> Result<String, CommandError> {
    let headings = outline(text);
    let wanted = replace.heading.trim().to_lowercase();
    let mut matching = headings.iter().enumerate().filter(|(_, entry)| entry.text.trim().to_lowercase() == wanted);
    let Some((position, heading)) = matching.nth(replace.occurrence) else {
        return Err(not_found(replace, &headings));
    };
    let range = section_range(text, &headings, position, heading, replace.include_heading);
    let before = &text[..range.start];
    let after = &text[range.end..];
    let new_body = replace.content.trim_end_matches('\n');
    let mut result = String::with_capacity(before.len() + new_body.len() + after.len() + 2);
    result.push_str(before);
    if !new_body.is_empty() {
        if !result.is_empty() && !result.ends_with('\n') {
            result.push('\n');
        }
        result.push_str(new_body);
        // A blank line keeps the next heading apart from the new text.
        if !after.is_empty() {
            result.push_str("\n\n");
        }
    }
    result.push_str(after);
    // A page that ended with a line break still does.
    if after.is_empty() && text.ends_with('\n') && !result.ends_with('\n') {
        result.push('\n');
    }
    Ok(result)
}

/// The bytes of the section under `heading` (the `position`-th entry of `headings`): from the line after the heading
/// (or the heading itself, with `include_heading`) up to the next heading of the same or a higher level.
fn section_range(
    text: &str,
    headings: &[OutlineEntry],
    position: usize,
    heading: &OutlineEntry,
    include_heading: bool,
) -> Range<usize> {
    let end = headings[position + 1..]
        .iter()
        .find(|later| later.level.hashes() <= heading.level.hashes())
        .map_or(text.len(), |later| later.start_byte);
    if include_heading {
        return heading.start_byte..end;
    }
    let infos = lines(text);
    let start = infos.get(heading.line + 1).map_or(text.len(), |next| next.range.start);
    start.min(end)..end
}

fn not_found(replace: &PageSectionReplace, headings: &[OutlineEntry]) -> CommandError {
    let names: Vec<String> = headings.iter().map(|entry| format!("\"{}\"", entry.text)).collect();
    let listed = if names.is_empty() { "the page has no headings".to_owned() } else { names.join(", ") };
    let which = if replace.occurrence == 0 { String::new() } else { format!(" (occurrence {})", replace.occurrence) };
    CommandError(format!("no heading \"{}\"{which} on this page; its headings: {listed}", replace.heading))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn section(heading: &str, content: &str) -> PageSectionReplace {
        PageSectionReplace { heading: heading.into(), content: content.into(), ..Default::default() }
    }

    const PLOT: &str = "# Plot\nIntro\n\n## Cast\nThe butler\n### Butler\nOld\n\n## Places\nThe hall\n";

    #[test]
    fn the_section_runs_to_the_next_heading_of_the_same_level_and_keeps_its_heading() {
        let result = replace(PLOT, &section("cast", "- The maid\n- The cook\n")).unwrap();
        assert_eq!(result, "# Plot\nIntro\n\n## Cast\n- The maid\n- The cook\n\n## Places\nThe hall\n");
    }

    #[test]
    fn include_heading_replaces_the_heading_line_too() {
        let mut request = section("Places", "## Rooms\nThe cellar");
        request.include_heading = true;
        let result = replace(PLOT, &request).unwrap();
        assert!(result.ends_with("## Rooms\nThe cellar\n"), "{result}");
        assert!(result.contains("### Butler\nOld\n\n## Rooms"), "{result}");
    }

    #[test]
    fn empty_content_clears_the_section() {
        let result = replace(PLOT, &section("Butler", "")).unwrap();
        assert_eq!(result, "# Plot\nIntro\n\n## Cast\nThe butler\n### Butler\n## Places\nThe hall\n");
    }

    #[test]
    fn a_heading_on_the_last_line_gets_its_body_on_a_new_line() {
        assert_eq!(replace("# End", &section("End", "Fin")).unwrap(), "# End\nFin");
    }

    #[test]
    fn occurrence_picks_between_headings_with_the_same_text() {
        let text = "## Notes\na\n## Notes\nb\n";
        let mut request = section("Notes", "c");
        request.occurrence = 1;
        assert_eq!(replace(text, &request).unwrap(), "## Notes\na\n## Notes\nc\n");
    }

    #[test]
    fn a_missing_heading_lists_the_headings_there_are() {
        let error = replace(PLOT, &section("Ending", "x")).unwrap_err();
        assert!(error.0.contains("\"Cast\"") && error.0.contains("\"Places\""), "{error}");
    }
}

//! Exporting a page (DR5.3.7): its title and text as Markdown or plain text. Side notes are not
//! part of the text and stay out.
// ponytail: PDF and Word export belong to DR14 (export). Add their formats here when it lands;
// both can start from the Markdown below.

use super::Page;
use crate::richtext::{escape_plain, plain_text};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The formats a page exports to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    /// The title as a `#` heading, then the text as written (the app's Markdown dialect).
    #[default]
    Markdown,
    /// The title, then the words a reader sees, without markup.
    PlainText,
}

impl ExportFormat {
    /// The file name extension, without the dot.
    pub fn extension(self) -> &'static str {
        match self {
            ExportFormat::Markdown => "md",
            ExportFormat::PlainText => "txt",
        }
    }
}

/// The page as one text in `format`, ending with a line break.
pub fn export(page: &Page, format: ExportFormat) -> String {
    let title = page.title.trim();
    let body = match format {
        ExportFormat::Markdown => page.content.clone(),
        ExportFormat::PlainText => plain_text(&page.content),
    };
    let mut text = match (title.is_empty(), format) {
        (true, _) => body,
        // The title is plain text: escape it, so `5*3` or `# x` stays the title the user typed.
        (false, ExportFormat::Markdown) => format!("# {}\n\n{body}", escape_plain(title)),
        (false, ExportFormat::PlainText) => format!("{title}\n\n{body}"),
    };
    let trimmed_len = text.trim_end().len();
    text.truncate(trimmed_len);
    text.push('\n');
    text
}

/// A file name for the export: the title with characters that file systems refuse replaced, or
/// "Untitled page".
pub fn file_name(page: &Page, format: ExportFormat) -> String {
    let safe: String = page
        .title
        .trim()
        .chars()
        .map(|character| if is_unsafe_in_file_names(character) { '-' } else { character })
        .collect();
    let stem = safe.trim_matches(|character: char| character == '.' || character.is_whitespace());
    let stem = if stem.is_empty() { "Untitled page" } else { stem };
    format!("{stem}.{}", format.extension())
}

/// Characters Windows, macOS or Linux refuse in a file name, and control characters.
fn is_unsafe_in_file_names(character: char) -> bool {
    matches!(character, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || character.is_control()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(title: &str, content: &str) -> Page {
        Page { title: title.into(), content: content.into(), side_notes: "secret".into(), ..Default::default() }
    }

    #[test]
    fn markdown_export_puts_the_title_as_a_heading_over_the_text() {
        let exported = export(&page("Act I", "## Hall\n**dark**\n\n"), ExportFormat::Markdown);
        assert_eq!(exported, "# Act I\n\n## Hall\n**dark**\n");
    }

    #[test]
    fn a_title_with_markup_characters_stays_plain_in_markdown() {
        let exported = export(&page("5*3*2", "x"), ExportFormat::Markdown);
        assert_eq!(crate::richtext::plain_text(&exported), "5*3*2\n\nx\n");
    }

    #[test]
    fn plain_text_export_drops_markup_and_side_notes() {
        let exported = export(&page("Act I", "## Hall\n- [x] **dark**"), ExportFormat::PlainText);
        assert_eq!(exported, "Act I\n\nHall\ndark\n");
        assert!(!exported.contains("secret"));
    }

    #[test]
    fn a_page_without_a_title_exports_only_its_text() {
        assert_eq!(export(&page("  ", "Text"), ExportFormat::Markdown), "Text\n");
    }

    #[test]
    fn file_names_come_from_the_title_without_unsafe_characters() {
        assert_eq!(file_name(&page("Act I: the hall?", ""), ExportFormat::Markdown), "Act I- the hall-.md");
        assert_eq!(file_name(&page(" .. ", ""), ExportFormat::PlainText), "Untitled page.txt");
    }
}

//! Exporting pages (DR5.3.7, DR14.2): a page's title and text as Markdown, plain text, Word or PDF, and several
//! pages as one zip. Side notes are not part of the text and stay out.
//!
//! Markdown and plain text are text; Word and PDF are files ([`export_bytes`]), written from the same rich text
//! by `export::document`. Writing a document is pure CPU work on the page's text, so the app and the MCP server
//! call it off the UI thread and write the bytes themselves.

use super::Page;
use crate::export::document::{self, ExportDocument};
use crate::project_info::ProjectColor;
use crate::richtext::{RichText, escape_plain, plain_text};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use std::io::Write as _;

/// Pages in one zip. A project of pages is a few dozen; the cap keeps a bad call from writing gigabytes.
pub const MAX_ZIP_PAGES: usize = 500;
/// Pages in one zip of PDFs. Each PDF embeds its fonts (about 0.5 MB), and the zip is built in memory:
/// 100 files are about 50 MB.
pub const MAX_ZIP_PDF_PAGES: usize = 100;

/// The formats a page exports to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    /// The title as a `#` heading, then the text as written (the app's Markdown dialect).
    #[default]
    Markdown,
    /// The title, then the words a reader sees, without markup.
    PlainText,
    /// A Word file (`.docx`): headings, lists, checkboxes, tables, links and colours as the page shows them.
    Word,
    /// A PDF on A4 pages, text set in the app's fonts.
    Pdf,
}

impl ExportFormat {
    /// The file name extension, without the dot.
    pub fn extension(self) -> &'static str {
        match self {
            ExportFormat::Markdown => "md",
            ExportFormat::PlainText => "txt",
            ExportFormat::Word => "docx",
            ExportFormat::Pdf => "pdf",
        }
    }

    /// Whether the export is text a person can read in a message (Markdown, plain text), as against a file.
    pub fn is_text(self) -> bool {
        match self {
            ExportFormat::Markdown | ExportFormat::PlainText => true,
            ExportFormat::Word | ExportFormat::Pdf => false,
        }
    }
}

/// The page as one text in `format`, ending with a line break. Word and PDF are files, written by
/// [`export_bytes`]; for them this is the Markdown they are made from.
pub fn export(page: &Page, format: ExportFormat) -> String {
    let title = page.title.trim();
    let body = match format {
        ExportFormat::Markdown | ExportFormat::Word | ExportFormat::Pdf => page.content.clone(),
        ExportFormat::PlainText => plain_text(&page.content),
    };
    let mut text = match (title.is_empty(), format) {
        (true, _) => body,
        // The title is plain text: escape it, so `5*3` or `# x` stays the title the user typed.
        (false, ExportFormat::Markdown | ExportFormat::Word | ExportFormat::Pdf) => {
            format!("# {}\n\n{body}", escape_plain(title))
        }
        (false, ExportFormat::PlainText) => format!("{title}\n\n{body}"),
    };
    let trimmed_len = text.trim_end().len();
    text.truncate(trimmed_len);
    text.push('\n');
    text
}

/// A page's file, and what the format could not show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportedFile {
    pub bytes: Vec<u8>,
    /// Characters the PDF's fonts lack (CJK, Arabic, emoji), each once: they print as empty boxes. Always empty for
    /// the other formats.
    pub missing_characters: Vec<char>,
}

/// The page as its file: UTF-8 text for Markdown and plain text, a `.docx` or a PDF otherwise.
/// `project_colors` are the project's, for text coloured `project-3`.
pub fn export_file(page: &Page, format: ExportFormat, project_colors: &[ProjectColor]) -> ExportedFile {
    let text = RichText::parse(&page.content);
    match format {
        ExportFormat::Markdown | ExportFormat::PlainText => {
            ExportedFile { bytes: export(page, format).into_bytes(), missing_characters: Vec::new() }
        }
        ExportFormat::Word => {
            let bytes = document::docx::write(&document_of(page, &text, project_colors));
            ExportedFile { bytes, missing_characters: Vec::new() }
        }
        ExportFormat::Pdf => {
            let written = document::pdf::write(&document_of(page, &text, project_colors));
            ExportedFile { bytes: written.bytes, missing_characters: written.missing_characters }
        }
    }
}

/// The bytes of [`export_file`].
pub fn export_bytes(page: &Page, format: ExportFormat, project_colors: &[ProjectColor]) -> Vec<u8> {
    export_file(page, format, project_colors).bytes
}

/// What to tell the user about [`ExportedFile::missing_characters`]: how many characters could not be set and
/// which, or `None` when every character was.
pub fn missing_characters_note(missing: &[char]) -> Option<String> {
    if missing.is_empty() {
        return None;
    }
    let shown: String = missing.iter().take(MAX_MISSING_SHOWN).collect();
    let more = if missing.len() > MAX_MISSING_SHOWN { ", ..." } else { "" };
    Some(format!(
        "{} characters are not in the PDF's fonts and print as empty boxes ({shown}{more}); Word keeps them",
        missing.len()
    ))
}

/// Characters [`missing_characters_note`] lists.
const MAX_MISSING_SHOWN: usize = 12;

fn document_of<'a>(page: &'a Page, text: &'a RichText, project_colors: &'a [ProjectColor]) -> ExportDocument<'a> {
    ExportDocument { title: page.title.trim(), text, project_colors }
}

/// Why a zip of pages could not be made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ZipError {
    /// More pages than one zip of that format takes ([`MAX_ZIP_PAGES`], [`MAX_ZIP_PDF_PAGES`]).
    TooManyPages { count: usize, most: usize },
    Write(String),
}

impl std::fmt::Display for ZipError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ZipError::TooManyPages { count, most } => {
                write!(formatter, "{count} pages is too many for one zip of this format (the most is {most})")
            }
            ZipError::Write(message) => write!(formatter, "could not write the zip: {message}"),
        }
    }
}

/// A zip of pages, and what the format could not show in them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZippedPages {
    pub bytes: Vec<u8>,
    /// Characters the PDFs' fonts lack in any page, each once (see [`ExportedFile::missing_characters`]).
    pub missing_characters: Vec<char>,
}

/// Several pages as one zip, each as its own file in `format`, named after its title. Pages with the same title get
/// ` (2)`, ` (3)` after it. The zip keeps the pages' order.
pub fn export_zip(
    pages: &[&Page],
    format: ExportFormat,
    project_colors: &[ProjectColor],
) -> Result<ZippedPages, ZipError> {
    let most = if format == ExportFormat::Pdf { MAX_ZIP_PDF_PAGES } else { MAX_ZIP_PAGES };
    if pages.len() > most {
        return Err(ZipError::TooManyPages { count: pages.len(), most });
    }
    let write_error = |error: zip::result::ZipError| ZipError::Write(error.to_string());
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    // Word and PDF files are compressed already; deflating them again only costs time.
    let method = if format.is_text() { zip::CompressionMethod::Deflated } else { zip::CompressionMethod::Stored };
    let options = zip::write::SimpleFileOptions::default().compression_method(method);
    let mut taken: HashSet<String> = HashSet::new();
    let mut missing_characters = BTreeSet::new();
    for page in pages {
        let name = unique_name(&file_name(page, format), &mut taken);
        zip.start_file(name, options).map_err(write_error)?;
        let file = export_file(page, format, project_colors);
        zip.write_all(&file.bytes).map_err(|error| ZipError::Write(error.to_string()))?;
        missing_characters.extend(file.missing_characters);
    }
    let cursor = zip.finish().map_err(write_error)?;
    Ok(ZippedPages { bytes: cursor.into_inner(), missing_characters: missing_characters.into_iter().collect() })
}

/// `name`, or `name (2)`, `name (3)`... before its extension when an earlier file took it. Names compare without
/// case, since Windows and macOS file systems do.
fn unique_name(name: &str, taken: &mut HashSet<String>) -> String {
    let (stem, extension) = name.rsplit_once('.').unwrap_or((name, ""));
    let mut candidate = name.to_owned();
    let mut number = 1;
    while !taken.insert(candidate.to_lowercase()) {
        number += 1;
        candidate = format!("{stem} ({number}).{extension}");
    }
    candidate
}

/// A file name for the export: the title with characters that file systems refuse replaced, or
/// "Untitled page".
pub fn file_name(page: &Page, format: ExportFormat) -> String {
    format!("{}.{}", file_stem(&page.title, "Untitled page"), format.extension())
}

/// A file name stem from `title`: characters that file systems refuse become `-`, dots and spaces at the ends go,
/// and an empty result is `fallback`. Cut to [`MAX_STEM_CHARS`] characters.
pub fn file_stem(title: &str, fallback: &str) -> String {
    let safe: String = title
        .trim()
        .chars()
        .take(MAX_STEM_CHARS)
        .map(|character| if is_unsafe_in_file_names(character) { '-' } else { character })
        .collect();
    let stem = safe.trim_matches(|character: char| character == '.' || character.is_whitespace());
    if stem.is_empty() {
        fallback.to_owned()
    } else if is_reserved_on_windows(stem) {
        format!("_{stem}")
    } else {
        stem.to_owned()
    }
}

/// Whether Windows refuses `stem` as a file name: the device names, with or without an extension, in any case.
fn is_reserved_on_windows(stem: &str) -> bool {
    let name = stem.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let is_numbered_device = |prefix: &str| {
        name.strip_prefix(prefix).is_some_and(|number| matches!(number.as_bytes(), [b'1'..=b'9']))
    };
    matches!(name.as_str(), "CON" | "PRN" | "AUX" | "NUL") || is_numbered_device("COM") || is_numbered_device("LPT")
}

/// Longest file name stem, in characters; with the extension and a ` (12)` it stays under the 255 bytes of most
/// file systems even for four-byte characters.
const MAX_STEM_CHARS: usize = 60;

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

    #[test]
    fn word_and_pdf_exports_are_files_with_their_own_signature() {
        let page = page("Act I", "## Hall\n- [x] **dark**\n\n| a | b |\n| --- | --- |\n| 1 | 2 |");
        let word = export_bytes(&page, ExportFormat::Word, &[]);
        assert_eq!(&word[..2], b"PK", "a docx is a zip");
        let pdf = export_bytes(&page, ExportFormat::Pdf, &[]);
        assert!(pdf.starts_with(b"%PDF-"));
        assert!(pdf.ends_with(b"%%EOF\n") || pdf.ends_with(b"%%EOF"));
        assert_eq!(file_name(&page, ExportFormat::Word), "Act I.docx");
        assert_eq!(file_name(&page, ExportFormat::Pdf), "Act I.pdf");
    }

    #[test]
    fn an_empty_page_and_a_hostile_page_still_export_as_files() {
        let hostile = "\u{0}\u{202e}![x](asset:../../a)\n:::+ \n:::\n| a\n```\nunclosed".repeat(50);
        for text in ["", hostile.as_str()] {
            for format in [ExportFormat::Word, ExportFormat::Pdf] {
                assert!(!export_bytes(&page("", text), format, &[]).is_empty());
            }
        }
    }

    #[test]
    fn a_zip_holds_one_file_per_page_and_numbers_equal_titles() {
        let pages = [page("Act I", "one"), page("act i", "two"), page("Act II", "three")];
        let refs: Vec<&Page> = pages.iter().collect();
        let bytes = export_zip(&refs, ExportFormat::Markdown, &[]).unwrap().bytes;
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        let names: Vec<String> = (0..archive.len()).map(|index| archive.by_index(index).unwrap().name().unwrap().into_owned()).collect();
        assert_eq!(names, ["Act I.md", "act i (2).md", "Act II.md"]);
        let mut second = String::new();
        std::io::Read::read_to_string(&mut archive.by_name("act i (2).md").unwrap(), &mut second).unwrap();
        assert_eq!(second, "# act i\n\ntwo\n");
    }

    #[test]
    fn a_zip_of_too_many_pages_is_refused() {
        let one = page("x", "y");
        let refs: Vec<&Page> = (0..=MAX_ZIP_PAGES).map(|_| &one).collect();
        assert_eq!(
            export_zip(&refs, ExportFormat::Markdown, &[]),
            Err(ZipError::TooManyPages { count: MAX_ZIP_PAGES + 1, most: MAX_ZIP_PAGES })
        );
        let some: Vec<&Page> = refs.iter().take(MAX_ZIP_PDF_PAGES + 1).copied().collect();
        assert_eq!(
            export_zip(&some, ExportFormat::Pdf, &[]),
            Err(ZipError::TooManyPages { count: MAX_ZIP_PDF_PAGES + 1, most: MAX_ZIP_PDF_PAGES })
        );
    }

    #[test]
    fn long_and_unsafe_titles_make_short_safe_file_names() {
        let long = "é".repeat(200);
        let name = file_name(&page(&long, ""), ExportFormat::Pdf);
        assert_eq!(name.chars().count(), MAX_STEM_CHARS + ".pdf".len());
        assert_eq!(file_stem("CON/../x", "Untitled"), "CON-..-x");
        for reserved in ["CON", "nul", "Com1", "LPT9", "aux.txt", "prn .x"] {
            assert_eq!(file_stem(reserved, "Untitled"), format!("_{}", reserved.trim()), "{reserved}");
        }
        for fine in ["COM0", "COM10", "CONSOLE", "Aux-1"] {
            assert_eq!(file_stem(fine, "Untitled"), fine);
        }
    }
}
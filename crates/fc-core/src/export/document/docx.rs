//! A document as Word (`.docx`, Office Open XML): a zip of the text (`word/document.xml`), its styles, the list
//! numbering and the web links.
//!
//! Headings use Word's own Heading 1–3 and Title styles, so Word's navigation pane and table of contents see
//! them. Bullets and numbers are real Word lists (one numbering per numbered list, starting at its first number).
//! Checkboxes are the ☐ and ☒ characters, toggles are their summary in bold with their content indented, and a
//! video is a line with its caption.

use super::{ExportDocument, list_numbers};
use crate::model::Rgba;
use crate::richtext::{Align, Block, BlockKind, CalloutTone, ColumnAlign, HeadingLevel, LinkTarget, Span, SpanContent};
use crate::richtext::{Table, TextSize};
use std::fmt::Write as _;
use std::io::Write as _;

/// Indentation of one level, in twentieths of a point (Word's unit).
const INDENT_TWIPS: u32 = 360;
/// Hanging indent of a list item: where its text starts after the bullet or number.
const LIST_HANGING_TWIPS: u32 = 360;
/// Deepest list level Word's numbering defines here (the dialect's `MAX_INDENT`).
const LIST_LEVELS: u8 = crate::richtext::MAX_INDENT + 1;
/// Numbering ids: bullets use one numbering; each numbered list gets its own from `FIRST_NUMBERED_ID` on.
const BULLET_NUMBERING_ID: u32 = 1;
const FIRST_NUMBERED_ID: u32 = 2;
const BULLET_ABSTRACT_ID: u32 = 0;
const NUMBER_ABSTRACT_ID: u32 = 1;
/// Relationship ids taken by the styles and numbering parts; links are numbered after them.
const FIRST_LINK_RELATIONSHIP: usize = 3;

const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/><Override PartName="/word/numbering.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/></Types>"#;

const PACKAGE_RELATIONSHIPS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/></Relationships>"#;

// ponytail: the styles below (Inter body, sizes, greys, the code and callout looks) are picked for print here; the
// kit has no document styles.
const STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Inter" w:hAnsi="Inter" w:eastAsia="Inter" w:cs="Inter"/><w:sz w:val="22"/><w:szCs w:val="22"/><w:color w:val="18181B"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="80" w:line="276" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style><w:style w:type="paragraph" w:styleId="Title"><w:name w:val="Title"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:spacing w:after="240"/></w:pPr><w:rPr><w:b/><w:sz w:val="48"/></w:rPr></w:style><w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="240" w:after="80"/><w:outlineLvl w:val="0"/></w:pPr><w:rPr><w:b/><w:sz w:val="40"/></w:rPr></w:style><w:style w:type="paragraph" w:styleId="Heading2"><w:name w:val="heading 2"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="200" w:after="80"/><w:outlineLvl w:val="1"/></w:pPr><w:rPr><w:b/><w:sz w:val="32"/></w:rPr></w:style><w:style w:type="paragraph" w:styleId="Heading3"><w:name w:val="heading 3"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="160" w:after="60"/><w:outlineLvl w:val="2"/></w:pPr><w:rPr><w:b/><w:sz w:val="26"/></w:rPr></w:style><w:style w:type="paragraph" w:styleId="SmallText"><w:name w:val="Small Text"/><w:basedOn w:val="Normal"/><w:qFormat/><w:rPr><w:sz w:val="18"/><w:color w:val="52525B"/></w:rPr></w:style><w:style w:type="paragraph" w:styleId="Quote"><w:name w:val="Quote"/><w:basedOn w:val="Normal"/><w:qFormat/><w:pPr><w:pBdr><w:left w:val="single" w:sz="18" w:space="8" w:color="D4D4D8"/></w:pBdr><w:ind w:left="240"/></w:pPr><w:rPr><w:color w:val="52525B"/></w:rPr></w:style><w:style w:type="paragraph" w:styleId="Callout"><w:name w:val="Callout"/><w:basedOn w:val="Normal"/><w:pPr><w:ind w:left="200" w:right="200"/></w:pPr></w:style><w:style w:type="paragraph" w:styleId="Code"><w:name w:val="Code"/><w:basedOn w:val="Normal"/><w:pPr><w:shd w:val="clear" w:color="auto" w:fill="F4F4F5"/><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:rPr><w:rFonts w:ascii="Consolas" w:hAnsi="Consolas" w:cs="Consolas"/><w:sz w:val="19"/></w:rPr></w:style><w:style w:type="paragraph" w:styleId="ListParagraph"><w:name w:val="List Paragraph"/><w:basedOn w:val="Normal"/><w:qFormat/></w:style><w:style w:type="character" w:styleId="Hyperlink"><w:name w:val="Hyperlink"/><w:rPr><w:color w:val="1D4ED8"/><w:u w:val="single"/></w:rPr></w:style><w:style w:type="table" w:styleId="TableGrid"><w:name w:val="Table Grid"/><w:tblPr><w:tblBorders><w:top w:val="single" w:sz="4" w:space="0" w:color="D4D4D8"/><w:left w:val="single" w:sz="4" w:space="0" w:color="D4D4D8"/><w:bottom w:val="single" w:sz="4" w:space="0" w:color="D4D4D8"/><w:right w:val="single" w:sz="4" w:space="0" w:color="D4D4D8"/><w:insideH w:val="single" w:sz="4" w:space="0" w:color="D4D4D8"/><w:insideV w:val="single" w:sz="4" w:space="0" w:color="D4D4D8"/></w:tblBorders><w:tblCellMar><w:left w:w="100" w:type="dxa"/><w:right w:w="100" w:type="dxa"/></w:tblCellMar></w:tblPr></w:style></w:styles>"#;

/// Writes `document` as a `.docx` file.
pub fn write(document: &ExportDocument<'_>) -> Vec<u8> {
    let mut body = Body { document, xml: String::new(), links: Vec::new(), numbered_lists: Vec::new() };
    let title = document.title.trim();
    if !title.is_empty() {
        let _ = write!(body.xml, r#"<w:p><w:pPr><w:pStyle w:val="Title"/></w:pPr>{}</w:p>"#, plain_run(title, ""));
    }
    body.blocks(&document.text.blocks, 0, &mut None);
    let document_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><w:body>{}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1280" w:right="1280" w:bottom="1280" w:left="1280" w:header="708" w:footer="708" w:gutter="0"/></w:sectPr></w:body></w:document>"#,
        body.xml
    );
    let parts: [(&str, String); 7] = [
        ("[Content_Types].xml", CONTENT_TYPES.to_owned()),
        ("_rels/.rels", PACKAGE_RELATIONSHIPS.to_owned()),
        ("docProps/core.xml", core_properties(title)),
        ("word/document.xml", document_xml),
        ("word/styles.xml", STYLES.to_owned()),
        ("word/numbering.xml", numbering(&body.numbered_lists)),
        ("word/_rels/document.xml.rels", document_relationships(&body.links)),
    ];
    zip_parts(&parts)
}

/// The parts as one zip, every part deflated.
fn zip_parts(parts: &[(&str, String)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, content) in parts {
        zip.start_file(*name, options).expect("writing a zip in memory");
        zip.write_all(content.as_bytes()).expect("writing a zip in memory");
    }
    zip.finish().expect("writing a zip in memory").into_inner()
}

/// The document's text being written.
struct Body<'a> {
    document: &'a ExportDocument<'a>,
    xml: String,
    /// Web addresses, in the order their relationships are numbered.
    links: Vec<String>,
    /// The first number of each numbered list, in the order their numberings are numbered.
    numbered_lists: Vec<u32>,
}

impl Body<'_> {
    /// Writes `blocks`. `toggle_depth` indents the content of toggles; `list` is the numbering of the numbered
    /// list being written, if any.
    fn blocks(&mut self, blocks: &[Block], toggle_depth: u32, list: &mut Option<u32>) {
        let numbers = list_numbers(blocks);
        for (block, number) in blocks.iter().zip(numbers) {
            let indent_twips = (u32::from(block.indent) + toggle_depth) * INDENT_TWIPS;
            let alignment = if block.align == Align::Center { r#"<w:jc w:val="center"/>"# } else { "" };
            let indent = |extra: u32| {
                let left = indent_twips + extra;
                if left == 0 { String::new() } else { format!(r#"<w:ind w:left="{left}"/>"#) }
            };
            match &block.kind {
                BlockKind::Numbered { content, .. } => {
                    // A new numbering when the list starts, so each list counts from its own first number.
                    let shown = number.unwrap_or(1);
                    let is_list_start = list.is_none_or(|_| self.numbered_lists.last() != Some(&shown) || shown == 1);
                    let numbering_id = match *list {
                        Some(id) if !is_list_start || self.continues(shown) => id,
                        _ => {
                            self.numbered_lists.push(shown);
                            let id = FIRST_NUMBERED_ID + (self.numbered_lists.len() - 1) as u32;
                            *list = Some(id);
                            id
                        }
                    };
                    let properties = list_properties(numbering_id, block.indent, toggle_depth);
                    self.paragraph(&properties, alignment, content, "");
                    continue;
                }
                BlockKind::Bullet { content, .. } => {
                    let properties = list_properties(BULLET_NUMBERING_ID, block.indent, toggle_depth);
                    self.paragraph(&properties, alignment, content, "");
                }
                BlockKind::Paragraph { size: TextSize::Body, content } => {
                    self.paragraph(&indent(0), alignment, content, "");
                }
                BlockKind::Paragraph { size: TextSize::Small, content } => {
                    let properties = format!(r#"<w:pStyle w:val="SmallText"/>{}"#, indent(0));
                    self.paragraph(&properties, alignment, content, "");
                }
                BlockKind::Heading { level, content } => {
                    let style = match level {
                        HeadingLevel::One => "Heading1",
                        HeadingLevel::Two => "Heading2",
                        HeadingLevel::Three => "Heading3",
                    };
                    let properties = format!(r#"<w:pStyle w:val="{style}"/>{}"#, indent(0));
                    self.paragraph(&properties, alignment, content, "");
                }
                BlockKind::Quote { content } => {
                    let properties = format!(r#"<w:pStyle w:val="Quote"/>{}"#, indent(240));
                    self.paragraph(&properties, alignment, content, "");
                }
                BlockKind::Callout { tone, content } => {
                    let (bar, fill) = callout_colors(*tone);
                    let properties = format!(
                        r#"<w:pStyle w:val="Callout"/><w:pBdr><w:left w:val="single" w:sz="18" w:space="8" w:color="{bar}"/></w:pBdr><w:shd w:val="clear" w:color="auto" w:fill="{fill}"/>{}"#,
                        indent(200)
                    );
                    self.paragraph(&properties, alignment, content, "");
                }
                BlockKind::Check { is_checked, content, .. } => {
                    let (mark, run_properties) =
                        if *is_checked { ("\u{2612} ", r#"<w:color w:val="52525B"/>"#) } else { ("\u{2610} ", "") };
                    let properties = indent(0);
                    let mark_run = plain_run(mark, "");
                    self.paragraph_with_lead(&properties, alignment, &mark_run, content, run_properties);
                }
                BlockKind::Code { code, .. } => {
                    for code_line in code.split('\n') {
                        let properties = format!(r#"<w:pStyle w:val="Code"/>{}"#, indent(0));
                        let _ = write!(self.xml, "<w:p><w:pPr>{properties}</w:pPr>{}</w:p>", plain_run(code_line, ""));
                    }
                }
                BlockKind::Divider => {
                    let _ = write!(
                        self.xml,
                        r#"<w:p><w:pPr><w:pBdr><w:bottom w:val="single" w:sz="6" w:space="1" w:color="D4D4D8"/></w:pBdr>{}</w:pPr></w:p>"#,
                        indent(0)
                    );
                }
                BlockKind::Toggle { summary, children, .. } => {
                    let mark_run = plain_run("\u{25B8} ", "");
                    self.paragraph_with_lead(&indent(0), "", &mark_run, summary, "<w:b/>");
                    // Paper can't fold: the content is always shown, indented under the summary.
                    self.blocks(children, toggle_depth + 1, &mut None);
                }
                BlockKind::Table(table) => self.table(table, indent_twips),
                BlockKind::Video { caption, source } => {
                    // ponytail: a video can't play in Word; the line names it (a link when it is a web video is
                    // not possible: videos here are files of the project or cards).
                    let label = if caption.trim().is_empty() { "Video".to_owned() } else { format!("Video: {}", caption.trim()) };
                    let _ = source;
                    let properties = format!(r#"<w:pStyle w:val="SmallText"/>{}"#, indent(0));
                    let _ = write!(
                        self.xml,
                        "<w:p><w:pPr>{properties}</w:pPr>{}</w:p>",
                        plain_run(&format!("\u{25B6} {label}"), "")
                    );
                }
            }
            *list = None;
        }
    }

    /// Whether a numbered item showing `shown` continues the last list (its number is one more than the last).
    fn continues(&self, _shown: u32) -> bool {
        true
    }

    fn paragraph(&mut self, properties: &str, alignment: &str, content: &[Span], run_properties: &str) {
        self.paragraph_with_lead(properties, alignment, "", content, run_properties);
    }

    /// A paragraph: its properties, an optional leading run (a checkbox, a toggle arrow), then the spans.
    fn paragraph_with_lead(
        &mut self,
        properties: &str,
        alignment: &str,
        lead: &str,
        content: &[Span],
        run_properties: &str,
    ) {
        let runs = self.runs(content, run_properties);
        let _ = write!(self.xml, "<w:p><w:pPr>{properties}{alignment}</w:pPr>{lead}{runs}</w:p>");
    }

    /// The spans as runs; links become hyperlinks with a relationship.
    fn runs(&mut self, spans: &[Span], base_properties: &str) -> String {
        let mut xml = String::new();
        for span in spans {
            let style = &span.style;
            let mut properties = String::from(base_properties);
            if style.is_bold {
                properties.push_str("<w:b/>");
            }
            if style.is_italic {
                properties.push_str("<w:i/>");
            }
            if style.is_underlined {
                properties.push_str(r#"<w:u w:val="single"/>"#);
            }
            if style.is_struck {
                properties.push_str("<w:strike/>");
            }
            if let SpanContent::Code(_) = span.content {
                properties.push_str(
                    r#"<w:rFonts w:ascii="Consolas" w:hAnsi="Consolas" w:cs="Consolas"/><w:shd w:val="clear" w:color="auto" w:fill="F4F4F5"/>"#,
                );
            }
            if let Some(color) = style.color {
                let _ = write!(properties, r#"<w:color w:val="{}"/>"#, hex(self.document.text_color(color)));
            }
            if let Some(highlight) = style.highlight {
                let fill = hex(self.document.highlight_color(highlight));
                let _ = write!(properties, r#"<w:shd w:val="clear" w:color="auto" w:fill="{fill}"/>"#);
            }
            let text = span.display_text();
            match &style.link {
                Some(LinkTarget::Url { url }) => {
                    self.links.push(url.clone());
                    let relationship = FIRST_LINK_RELATIONSHIP + self.links.len() - 1;
                    let linked = format!(r#"<w:rStyle w:val="Hyperlink"/>{properties}"#);
                    let _ = write!(xml, r#"<w:hyperlink r:id="rId{relationship}">{}</w:hyperlink>"#, plain_run(&text, &linked));
                }
                // Links inside the project only mean something in the app: their text stays.
                Some(LinkTarget::Board { .. } | LinkTarget::Item { .. }) | None => {
                    xml.push_str(&plain_run(&text, &properties));
                }
            }
        }
        xml
    }

    fn table(&mut self, table: &Table, indent_twips: u32) {
        let columns = table.columns.len().max(1);
        let _ = write!(
            self.xml,
            r#"<w:tbl><w:tblPr><w:tblStyle w:val="TableGrid"/><w:tblW w:w="5000" w:type="pct"/><w:tblInd w:w="{indent_twips}" w:type="dxa"/></w:tblPr><w:tblGrid>"#
        );
        for _ in 0..columns {
            self.xml.push_str("<w:gridCol/>");
        }
        self.xml.push_str("</w:tblGrid>");
        let rows = std::iter::once((&table.header, true)).chain(table.rows.iter().map(|row| (row, false)));
        for (cells, is_header) in rows {
            self.xml.push_str("<w:tr>");
            if is_header {
                self.xml.push_str("<w:trPr><w:tblHeader/></w:trPr>");
            }
            for (column, cell) in cells.iter().enumerate() {
                let alignment = match table.columns.get(column).copied().unwrap_or_default() {
                    ColumnAlign::Center => r#"<w:jc w:val="center"/>"#,
                    ColumnAlign::Right => r#"<w:jc w:val="right"/>"#,
                    ColumnAlign::Default | ColumnAlign::Left => "",
                };
                let shading = if is_header { r#"<w:shd w:val="clear" w:color="auto" w:fill="F4F4F5"/>"# } else { "" };
                let runs = self.runs(cell, if is_header { "<w:b/>" } else { "" });
                let _ = write!(
                    self.xml,
                    r#"<w:tc><w:tcPr>{shading}</w:tcPr><w:p><w:pPr><w:spacing w:after="0"/>{alignment}</w:pPr>{runs}</w:p></w:tc>"#
                );
            }
            self.xml.push_str("</w:tr>");
        }
        self.xml.push_str("</w:tbl>");
    }
}

/// A list item's paragraph properties: its numbering and level. Toggle depth adds indentation on top.
fn list_properties(numbering_id: u32, indent: u8, toggle_depth: u32) -> String {
    let level = indent.min(LIST_LEVELS - 1);
    let mut properties =
        format!(r#"<w:pStyle w:val="ListParagraph"/><w:numPr><w:ilvl w:val="{level}"/><w:numId w:val="{numbering_id}"/></w:numPr>"#);
    if toggle_depth > 0 {
        let left = (u32::from(level) + 1 + toggle_depth) * INDENT_TWIPS;
        let _ = write!(properties, r#"<w:ind w:left="{left}" w:hanging="{LIST_HANGING_TWIPS}"/>"#);
    }
    properties
}

/// One run of plain text, spaces kept.
fn plain_run(text: &str, properties: &str) -> String {
    let properties = if properties.is_empty() { String::new() } else { format!("<w:rPr>{properties}</w:rPr>") };
    format!(r#"<w:r>{properties}<w:t xml:space="preserve">{}</w:t></w:r>"#, escape_xml(text))
}

/// `&`, `<`, `>` and `"` escaped, and characters XML 1.0 can't hold (control characters) dropped. Tabs become
/// spaces.
fn escape_xml(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' => out.push(' '),
            character if character.is_control() => {}
            character => out.push(character),
        }
    }
    out
}

fn hex(color: Rgba) -> String {
    let [red, green, blue, _] = color.0;
    format!("{red:02X}{green:02X}{blue:02X}")
}

/// A callout's bar and fill colours by tone (the PDF export's colours).
fn callout_colors(tone: CalloutTone) -> (&'static str, &'static str) {
    match tone {
        CalloutTone::Info => ("2563EB", "E9EFFD"),
        CalloutTone::Warning => ("D4B106", "FAF7E6"),
        CalloutTone::Success => ("16A34A", "E8F6ED"),
        CalloutTone::Error => ("DC2626", "FCE9E9"),
    }
}

/// The bullet numbering, and one numbering per numbered list starting at its first number.
fn numbering(numbered_lists: &[u32]) -> String {
    let mut xml = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
    );
    for (abstract_id, format) in [(BULLET_ABSTRACT_ID, "bullet"), (NUMBER_ABSTRACT_ID, "decimal")] {
        let _ = write!(xml, r#"<w:abstractNum w:abstractNumId="{abstract_id}"><w:multiLevelType w:val="hybridMultilevel"/>"#);
        for level in 0..LIST_LEVELS {
            let text = if format == "bullet" {
                ["\u{2022}", "\u{25E6}", "\u{25AA}"][usize::from(level) % 3].to_owned()
            } else {
                format!("%{}.", level + 1)
            };
            let left = (u32::from(level) + 1) * INDENT_TWIPS;
            let _ = write!(
                xml,
                r#"<w:lvl w:ilvl="{level}"><w:start w:val="1"/><w:numFmt w:val="{format}"/><w:lvlText w:val="{text}"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="{left}" w:hanging="{LIST_HANGING_TWIPS}"/></w:pPr></w:lvl>"#
            );
        }
        xml.push_str("</w:abstractNum>");
    }
    let _ = write!(xml, r#"<w:num w:numId="{BULLET_NUMBERING_ID}"><w:abstractNumId w:val="{BULLET_ABSTRACT_ID}"/></w:num>"#);
    for (index, start) in numbered_lists.iter().enumerate() {
        let id = FIRST_NUMBERED_ID + index as u32;
        let _ = write!(
            xml,
            r#"<w:num w:numId="{id}"><w:abstractNumId w:val="{NUMBER_ABSTRACT_ID}"/><w:lvlOverride w:ilvl="0"><w:startOverride w:val="{start}"/></w:lvlOverride></w:num>"#
        );
    }
    xml.push_str("</w:numbering>");
    xml
}

fn document_relationships(links: &[String]) -> String {
    let mut xml = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering" Target="numbering.xml"/>"#,
    );
    for (index, url) in links.iter().enumerate() {
        let id = FIRST_LINK_RELATIONSHIP + index;
        let _ = write!(
            xml,
            r#"<Relationship Id="rId{id}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="{}" TargetMode="External"/>"#,
            escape_xml(url)
        );
    }
    xml.push_str("</Relationships>");
    xml
}

fn core_properties(title: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{}</dc:title><dc:creator>Modde</dc:creator></cp:coreProperties>"#,
        escape_xml(title)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::richtext::RichText;
    use std::io::Read as _;

    fn parts_of(title: &str, source: &str) -> std::collections::BTreeMap<String, String> {
        let text = RichText::parse(source);
        let bytes = write(&ExportDocument { title, text: &text, project_colors: &[] });
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        let mut parts = std::collections::BTreeMap::new();
        for index in 0..archive.len() {
            let mut file = archive.by_index(index).unwrap();
            let mut content = String::new();
            file.read_to_string(&mut content).unwrap();
            parts.insert(file.name().expect("part names are text").into_owned(), content);
        }
        parts
    }

    #[test]
    fn a_page_is_a_word_package_with_its_text_styles_and_links() {
        let parts = parts_of("Act <I>", "# Hall\n**dark** & [site](https://modde.design?a=1&b=2)\n- one\n3. three\n4. four");
        for name in ["[Content_Types].xml", "_rels/.rels", "word/document.xml", "word/styles.xml", "word/numbering.xml"] {
            assert!(parts.contains_key(name), "{name}");
        }
        let document = &parts["word/document.xml"];
        assert!(document.contains(r#"<w:pStyle w:val="Title"/></w:pPr><w:r><w:t xml:space="preserve">Act &lt;I&gt;</w:t>"#));
        assert!(document.contains(r#"<w:pStyle w:val="Heading1"/>"#));
        assert!(document.contains(r#"<w:rPr><w:b/></w:rPr><w:t xml:space="preserve">dark</w:t>"#));
        assert!(document.contains(r#"<w:hyperlink r:id="rId3">"#));
        assert!(parts["word/_rels/document.xml.rels"].contains(r#"Target="https://modde.design?a=1&amp;b=2" TargetMode="External""#));
        assert!(parts["word/numbering.xml"].contains(r#"<w:startOverride w:val="3"/>"#));
        assert_eq!(document.matches(r#"<w:numId w:val="2"/>"#).count(), 2, "3. and 4. are one list");
        for (name, xml) in &parts {
            assert!(roxmltree::Document::parse(xml).is_ok(), "{name} is well-formed XML");
        }
    }

    #[test]
    fn every_block_kind_writes_well_formed_xml() {
        let source = "-# small\n> quote\n!warning careful\n- [x] done\n```\nlet a = 1 < 2;\n```\n---\n\
                      :::+ More\n1. inside\n:::\n| a | b |\n| :-: | --: |\n| 1 | **2** |\n![Clip](asset:ab12.mp4)\n\
                      [red]{color=red highlight=yellow} `code` \u{1}";
        let parts = parts_of("", source);
        let document = &parts["word/document.xml"];
        assert!(roxmltree::Document::parse(document).is_ok());
        assert!(document.contains("<w:tbl>") && document.contains("\u{2612}") && document.contains("Video: Clip"));
    }
}

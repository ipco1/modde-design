//! Reads a Word file (`.docx`, DR14.3.2) into rich text. A `.docx` is a zip of XML parts: the text lives in
//! `word/document.xml`, the style names in `word/styles.xml`, list kinds in `word/numbering.xml` and link
//! addresses in `word/_rels/document.xml.rels`.
//!
//! What carries over: headings (Title, Heading 1–3, deeper headings as level 3), quotes, bullet and numbered lists
//! with their level, tables (first row as the header), bold, italic, underline, strikethrough and web links.
//! Pictures, text boxes, comments, footnotes and tracked deletions are left out.
//!
//! The file is outside data: every part is read with a size cap, the XML refuses DTDs (no entity expansion) and
//! has a node cap, and a broken file is a [`DocumentError`], never a panic.

use super::document::DocumentError;
use crate::richtext::{Block, BlockKind, BulletMarker, HeadingLevel, MAX_INDENT, RichText, Span, SpanContent};
use crate::richtext::{LinkTarget, SpanStyle, Table, TextSize};
use roxmltree::{Node, ParsingOptions};
use std::collections::HashMap;
use std::io::{Cursor, Read};

/// Largest `document.xml` read out of the zip once unpacked (bytes). A 500-page report's is ~20 MB.
const MAX_PART_BYTES: u64 = 24 * 1024 * 1024;
/// Largest side part (styles, numbering, links) once unpacked: they are small in real files.
const MAX_SIDE_PART_BYTES: u64 = 4 * 1024 * 1024;
/// Most XML nodes one part may hold. A 500-page report has about a million and a half.
const MAX_XML_NODES: u32 = 2_000_000;
/// Deepest element nesting a part may have. Real documents stay under 30; the readers below walk the tree by
/// recursion, so a file nesting thousands of `<w:ins>` would overflow the stack (an abort, not an error).
const MAX_XML_DEPTH: usize = 128;
/// Most entries the zip may list: a Word file has a few dozen; millions of tiny ones would only cost memory.
const MAX_ZIP_ENTRIES: usize = 10_000;

const BODY_PART: &str = "word/document.xml";
const STYLES_PART: &str = "word/styles.xml";
const NUMBERING_PART: &str = "word/numbering.xml";
const RELATIONS_PART: &str = "word/_rels/document.xml.rels";

/// The text of a `.docx` file as rich text.
pub(super) fn read(bytes: &[u8]) -> Result<RichText, DocumentError> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|error| not_word(error.to_string()))?;
    if zip.len() > MAX_ZIP_ENTRIES {
        return Err(not_word(format!("its zip lists {} entries (a Word file has a few dozen)", zip.len())));
    }
    let Some(body_xml) = read_part(&mut zip, BODY_PART, MAX_PART_BYTES)? else {
        return Err(not_word("it has no word/document.xml"));
    };
    let mut side_part = |name| read_part(&mut zip, name, MAX_SIDE_PART_BYTES);
    let styles = side_part(STYLES_PART)?.map(|xml| style_names(&xml)).transpose()?.unwrap_or_default();
    let numbering = side_part(NUMBERING_PART)?.map(|xml| list_kinds(&xml)).transpose()?;
    let links = side_part(RELATIONS_PART)?.map(|xml| web_links(&xml)).transpose()?.unwrap_or_default();
    let parts = Parts { styles, numbering: numbering.unwrap_or_default(), links };
    let xml = parse_xml(&body_xml)?;
    let Some(body) = xml.root_element().children().find(|node| is_word(node, "body")) else {
        return Err(not_word("its document has no body"));
    };
    let mut blocks = Vec::new();
    push_body_blocks(body, &parts, &mut blocks);
    Ok(RichText { blocks })
}

/// What the side parts say, by the ids the document uses.
struct Parts {
    /// Style id → style name, lower case (`Heading1` → `heading 1`; localized files keep English names here).
    styles: HashMap<String, String>,
    numbering: ListKinds,
    /// Relationship id → web address, for the links.
    links: HashMap<String, String>,
}

/// Whether each list level is a bullet list: `(numId, ilvl)` → is a bullet.
#[derive(Default)]
struct ListKinds {
    is_bullet: HashMap<(String, u8), bool>,
}

fn not_word(reason: impl Into<String>) -> DocumentError {
    DocumentError::NotWord(reason.into())
}

/// A part of the zip as text, or `None` when the file doesn't have it.
fn read_part(zip: &mut zip::ZipArchive<Cursor<&[u8]>>, name: &str, max: u64) -> Result<Option<String>, DocumentError> {
    let mut entry = match zip.by_name(name) {
        Ok(entry) => entry,
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(error) => return Err(not_word(error.to_string())),
    };
    if entry.size() > max {
        return Err(DocumentError::TooLarge { bytes: entry.size(), max });
    }
    let mut bytes = Vec::new();
    // The header's size can lie, so the read is capped too.
    entry.by_ref().take(max + 1).read_to_end(&mut bytes).map_err(|error| not_word(error.to_string()))?;
    if bytes.len() as u64 > max {
        return Err(DocumentError::TooLarge { bytes: bytes.len() as u64, max });
    }
    let text = String::from_utf8(bytes).map_err(|_| not_word(format!("{name} is not UTF-8 XML")))?;
    Ok(Some(text))
}

fn parse_xml(text: &str) -> Result<roxmltree::Document<'_>, DocumentError> {
    let options = ParsingOptions { allow_dtd: false, nodes_limit: MAX_XML_NODES, ..ParsingOptions::default() };
    let xml = roxmltree::Document::parse_with_options(text, options).map_err(|error| not_word(error.to_string()))?;
    check_depth(&xml)?;
    Ok(xml)
}

/// Refuses a part nested deeper than [`MAX_XML_DEPTH`] before any reader below walks it by recursion. It doesn't
/// recurse itself: nodes come in document order, so each one's depth is its parent's plus one.
fn check_depth(xml: &roxmltree::Document<'_>) -> Result<(), DocumentError> {
    let mut depths = vec![0usize; xml.descendants().count()];
    for node in xml.descendants() {
        let depth = node.parent().map_or(0, |parent| depths[parent.id().get_usize()] + 1);
        if depth > MAX_XML_DEPTH {
            return Err(not_word(format!("its XML nests deeper than {MAX_XML_DEPTH} levels")));
        }
        depths[node.id().get_usize()] = depth;
    }
    Ok(())
}

/// The WordprocessingML namespace; elements and attributes are matched in it so other markup is never mistaken.
const WORD_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const RELATIONSHIP_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn is_word(node: &Node, name: &str) -> bool {
    node.is_element() && node.tag_name().name() == name && node.tag_name().namespace() == Some(WORD_NS)
}

fn word_child<'a, 'input>(node: Node<'a, 'input>, name: &str) -> Option<Node<'a, 'input>> {
    node.children().find(|child| is_word(child, name))
}

fn word_value<'a>(node: Node<'a, '_>) -> Option<&'a str> {
    node.attribute((WORD_NS, "val"))
}

// ---------------------------------------------------------------------------------------------
// Side parts

fn style_names(xml: &str) -> Result<HashMap<String, String>, DocumentError> {
    let xml = parse_xml(xml)?;
    let mut names = HashMap::new();
    for style in xml.root_element().children().filter(|node| is_word(node, "style")) {
        let Some(id) = style.attribute((WORD_NS, "styleId")) else { continue };
        let Some(name) = word_child(style, "name").and_then(word_value) else { continue };
        names.insert(id.to_owned(), name.to_lowercase());
    }
    Ok(names)
}

fn list_kinds(xml: &str) -> Result<ListKinds, DocumentError> {
    let xml = parse_xml(xml)?;
    let root = xml.root_element();
    let mut abstract_levels: HashMap<&str, Vec<(u8, bool)>> = HashMap::new();
    for list in root.children().filter(|node| is_word(node, "abstractNum")) {
        let Some(id) = list.attribute((WORD_NS, "abstractNumId")) else { continue };
        let levels = list.children().filter(|node| is_word(node, "lvl")).filter_map(|level| {
            let index = level.attribute((WORD_NS, "ilvl"))?.parse().ok()?;
            let format = word_child(level, "numFmt").and_then(word_value).unwrap_or("bullet");
            Some((index, format == "bullet"))
        });
        abstract_levels.insert(id, levels.collect());
    }
    let mut kinds = ListKinds::default();
    for num in root.children().filter(|node| is_word(node, "num")) {
        let Some(num_id) = num.attribute((WORD_NS, "numId")) else { continue };
        let Some(abstract_id) = word_child(num, "abstractNumId").and_then(word_value) else { continue };
        for &(level, is_bullet) in abstract_levels.get(abstract_id).into_iter().flatten() {
            kinds.is_bullet.insert((num_id.to_owned(), level), is_bullet);
        }
    }
    Ok(kinds)
}

/// The external web links of the relationships part, by id. Other targets (pictures, files) are left out.
fn web_links(xml: &str) -> Result<HashMap<String, String>, DocumentError> {
    let xml = parse_xml(xml)?;
    let mut links = HashMap::new();
    for relation in xml.root_element().children().filter(|node| node.tag_name().name() == "Relationship") {
        let (Some(id), Some(target)) = (relation.attribute("Id"), relation.attribute("Target")) else { continue };
        if crate::kinds::is_web_url(target) {
            links.insert(id.to_owned(), target.to_owned());
        }
    }
    Ok(links)
}

// ---------------------------------------------------------------------------------------------
// Body

/// Appends the blocks of `container`'s paragraphs and tables, going into content controls (`sdt`).
fn push_body_blocks(container: Node, parts: &Parts, blocks: &mut Vec<Block>) {
    for child in container.children().filter(Node::is_element) {
        if is_word(&child, "p") {
            if let Some(block) = paragraph_block(child, parts) {
                blocks.push(block);
            }
        } else if is_word(&child, "tbl") {
            blocks.push(table_block(child, parts));
        } else if is_word(&child, "sdt")
            && let Some(content) = word_child(child, "sdtContent")
        {
            push_body_blocks(content, parts, blocks);
        }
    }
}

/// What a paragraph's style makes of it.
enum ParagraphRole {
    Body,
    Heading(HeadingLevel),
    Quote,
    Bullet,
    Numbered,
}

/// One paragraph as a block, or `None` for an empty one (blank lines between blocks are added when joining).
fn paragraph_block(paragraph: Node, parts: &Parts) -> Option<Block> {
    let mut content = Vec::new();
    push_runs(paragraph, parts, None, &mut content);
    let content = tidy_spans(content);
    if content.is_empty() {
        return None;
    }
    let properties = word_child(paragraph, "pPr");
    let style_id = properties.and_then(|props| word_child(props, "pStyle")).and_then(word_value).unwrap_or("");
    let style_name = parts.styles.get(style_id).map_or_else(|| style_id.to_lowercase(), Clone::clone);
    let list = properties.and_then(|props| word_child(props, "numPr"));
    let level_value = list.and_then(|num| word_child(num, "ilvl")).and_then(word_value);
    let list_level: u8 = level_value.and_then(|value| value.parse().ok()).unwrap_or(0);
    let role = match (role_of_style(&style_name), list) {
        (ParagraphRole::Body, Some(num)) => {
            let num_id = word_child(num, "numId").and_then(word_value).unwrap_or("");
            let is_bullet = parts.numbering.is_bullet.get(&(num_id.to_owned(), list_level)).copied().unwrap_or(true);
            if is_bullet { ParagraphRole::Bullet } else { ParagraphRole::Numbered }
        }
        (role, _) => role,
    };
    let kind = match role {
        ParagraphRole::Body => BlockKind::Paragraph { size: TextSize::Body, content },
        ParagraphRole::Heading(level) => BlockKind::Heading { level, content },
        ParagraphRole::Quote => BlockKind::Quote { content },
        ParagraphRole::Bullet => BlockKind::Bullet { marker: BulletMarker::Dash, content },
        ParagraphRole::Numbered => BlockKind::Numbered { number: 1, content },
    };
    let mut block = Block::new(kind);
    if matches!(role, ParagraphRole::Bullet | ParagraphRole::Numbered) {
        block.indent = list_level.min(MAX_INDENT);
    }
    Some(block)
}

/// The role of a style by its name: `title`, `heading 1` (or the id `heading1`), `quote`, `list bullet`.
fn role_of_style(name: &str) -> ParagraphRole {
    if name == "title" {
        return ParagraphRole::Heading(HeadingLevel::One);
    }
    if let Some(level) = name.strip_prefix("heading").map(str::trim) {
        return match level {
            "1" => ParagraphRole::Heading(HeadingLevel::One),
            "2" => ParagraphRole::Heading(HeadingLevel::Two),
            "" => ParagraphRole::Body,
            _ if level.bytes().all(|byte| byte.is_ascii_digit()) => ParagraphRole::Heading(HeadingLevel::Three),
            _ => ParagraphRole::Body,
        };
    }
    if name.ends_with("quote") {
        return ParagraphRole::Quote;
    }
    if name.starts_with("list bullet") || name.starts_with("listbullet") {
        return ParagraphRole::Bullet;
    }
    if name.starts_with("list number") || name.starts_with("listnumber") {
        return ParagraphRole::Numbered;
    }
    ParagraphRole::Body
}

/// Appends the text runs under `node` as spans, in reading order. `link` is the web link they sit in.
fn push_runs(node: Node, parts: &Parts, link: Option<&str>, spans: &mut Vec<Span>) {
    for child in node.children().filter(Node::is_element) {
        if child.tag_name().namespace() != Some(WORD_NS) {
            continue;
        }
        match child.tag_name().name() {
            "r" => push_run(child, link, spans),
            "hyperlink" => {
                let target = child.attribute((RELATIONSHIP_NS, "id")).and_then(|id| parts.links.get(id));
                push_runs(child, parts, target.map(String::as_str).or(link), spans);
            }
            // Properties, deleted text and the old place of moved text are not part of what a reader sees.
            "pPr" | "del" | "moveFrom" => {}
            // Inserted text, smart tags, content controls, simple fields: their runs are text.
            _ => push_runs(child, parts, link, spans),
        }
    }
}

fn push_run(run: Node, link: Option<&str>, spans: &mut Vec<Span>) {
    let style = run_style(run, link);
    for child in run.children().filter(Node::is_element) {
        if child.tag_name().namespace() != Some(WORD_NS) {
            continue;
        }
        let text = match child.tag_name().name() {
            "t" => child.text().unwrap_or("").to_owned(),
            // A paragraph is one line here, so tabs and line breaks read as spaces.
            "tab" | "br" | "cr" => " ".to_owned(),
            "noBreakHyphen" => "-".to_owned(),
            _ => continue,
        };
        spans.push(Span::text(text, style.clone()));
    }
}

fn run_style(run: Node, link: Option<&str>) -> SpanStyle {
    let properties = word_child(run, "rPr");
    let is_on = |name: &str| properties.and_then(|props| word_child(props, name)).is_some_and(is_toggle_on);
    let underline = properties.and_then(|props| word_child(props, "u")).and_then(word_value);
    SpanStyle {
        is_bold: is_on("b"),
        is_italic: is_on("i"),
        is_underlined: underline.is_some_and(|value| value != "none"),
        is_struck: is_on("strike") || is_on("dstrike"),
        link: link.map(|url| LinkTarget::Url { url: url.to_owned() }),
        ..SpanStyle::default()
    }
}

/// `<w:b/>` and `<w:b w:val="true"/>` turn a format on; `w:val="0"`, `"false"` and `"off"` turn it off.
fn is_toggle_on(node: Node) -> bool {
    !matches!(word_value(node), Some("0" | "false" | "off"))
}

/// Joins neighbouring spans of the same style, and trims the spaces at both ends of the line.
fn tidy_spans(spans: Vec<Span>) -> Vec<Span> {
    let mut joined: Vec<Span> = Vec::with_capacity(spans.len());
    for span in spans {
        let SpanContent::Text(text) = &span.content else { continue };
        if text.is_empty() {
            continue;
        }
        if let Some(last) = joined.last_mut()
            && last.style == span.style
            && let SpanContent::Text(last_text) = &mut last.content
        {
            last_text.push_str(text);
            continue;
        }
        joined.push(span);
    }
    if let Some(SpanContent::Text(text)) = joined.first_mut().map(|span| &mut span.content) {
        *text = text.trim_start().to_owned();
    }
    if let Some(SpanContent::Text(text)) = joined.last_mut().map(|span| &mut span.content) {
        *text = text.trim_end().to_owned();
    }
    joined.retain(|span| !matches!(&span.content, SpanContent::Text(text) if text.is_empty()));
    joined
}

/// A Word table as a pipe table: the first row is the header, each cell's paragraphs joined by spaces.
fn table_block(table: Node, parts: &Parts) -> Block {
    let mut rows: Vec<Vec<Vec<Span>>> = table
        .children()
        .filter(|node| is_word(node, "tr"))
        .map(|row| row.children().filter(|node| is_word(node, "tc")).map(|cell| cell_spans(cell, parts)).collect())
        .collect();
    let column_count = rows.iter().map(Vec::len).max().unwrap_or(0);
    for row in &mut rows {
        row.resize_with(column_count, Vec::new);
    }
    let header = if rows.is_empty() { Vec::new() } else { rows.remove(0) };
    let columns = vec![Default::default(); column_count];
    Block::new(BlockKind::Table(Table { columns, header, rows }))
}

fn cell_spans(cell: Node, parts: &Parts) -> Vec<Span> {
    let mut spans = Vec::new();
    for paragraph in cell.children().filter(|node| is_word(node, "p")) {
        if !spans.is_empty() {
            spans.push(Span::plain(" "));
        }
        push_runs(paragraph, parts, None, &mut spans);
    }
    tidy_spans(spans)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::io::Write;

    /// A `.docx` with `body` as the inside of `<w:body>` and the given side parts.
    pub(crate) fn docx(body: &str, styles: Option<&str>, numbering: Option<&str>, rels: Option<&str>) -> Vec<u8> {
        let wrap = |root: &str, inner: &str| {
            format!(
                r#"<?xml version="1.0" encoding="UTF-8"?><w:{root} xmlns:w="{WORD_NS}" xmlns:r="{RELATIONSHIP_NS}">{inner}</w:{root}>"#
            )
        };
        let mut parts = vec![(BODY_PART, wrap("document", &format!("<w:body>{body}</w:body>")))];
        if let Some(styles) = styles {
            parts.push((STYLES_PART, wrap("styles", styles)));
        }
        if let Some(numbering) = numbering {
            parts.push((NUMBERING_PART, wrap("numbering", numbering)));
        }
        if let Some(rels) = rels {
            let xml = format!(
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{rels}</Relationships>"#
            );
            parts.push((RELATIONS_PART, xml));
        }
        zip_of(&parts)
    }

    /// A zip holding `parts` (name, text).
    fn zip_of(parts: &[(&str, String)]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for (name, text) in parts {
            zip.start_file(*name, options).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    fn markdown(bytes: &[u8]) -> String {
        read(bytes).unwrap().to_markdown()
    }

    #[test]
    fn a_file_nested_far_too_deep_is_refused_not_a_crash() {
        // 100 000 nested insertions: walking them by recursion would overflow the stack and abort the process.
        let levels = 100_000;
        let body = format!("<w:p>{}<w:r><w:t>deep</w:t></w:r>{}</w:p>", "<w:ins>".repeat(levels), "</w:ins>".repeat(levels));
        let error = read(&docx(&body, None, None, None)).unwrap_err();
        assert!(error.to_string().contains("nests deeper"), "{error}");
        let shallow = "<w:p><w:ins><w:ins><w:r><w:t>fine</w:t></w:r></w:ins></w:ins></w:p>";
        assert!(markdown(&docx(shallow, None, None, None)).contains("fine"));
    }

    #[test]
    fn styles_become_headings_quotes_and_lists_by_their_names_even_in_a_localized_file() {
        let styles = r#"<w:style w:styleId="Titel"><w:name w:val="Title"/></w:style>
            <w:style w:styleId="berschrift2"><w:name w:val="heading 2"/></w:style>
            <w:style w:styleId="Zitat"><w:name w:val="Quote"/></w:style>"#;
        let body = r#"<w:p><w:pPr><w:pStyle w:val="Titel"/></w:pPr><w:r><w:t>Haunted house</w:t></w:r></w:p>
            <w:p><w:pPr><w:pStyle w:val="berschrift2"/></w:pPr><w:r><w:t>Rooms</w:t></w:r></w:p>
            <w:p><w:pPr><w:pStyle w:val="Zitat"/></w:pPr><w:r><w:t>Nobody leaves.</w:t></w:r></w:p>
            <w:p><w:pPr><w:pStyle w:val="Heading5"/></w:pPr><w:r><w:t>Deep</w:t></w:r></w:p>"#;
        let text = read(&docx(body, Some(styles), None, None)).unwrap();
        let kinds: Vec<&BlockKind> = text.blocks.iter().map(|block| &block.kind).collect();
        assert!(matches!(kinds[0], BlockKind::Heading { level: HeadingLevel::One, .. }));
        assert!(matches!(kinds[1], BlockKind::Heading { level: HeadingLevel::Two, .. }));
        assert!(matches!(kinds[2], BlockKind::Quote { .. }));
        assert!(matches!(kinds[3], BlockKind::Heading { level: HeadingLevel::Three, .. }));
    }

    #[test]
    fn runs_keep_bold_italic_underline_strike_and_web_links() {
        let body = r#"<w:p>
            <w:r><w:rPr><w:b/></w:rPr><w:t>Bold</w:t></w:r><w:r><w:t xml:space="preserve"> and </w:t></w:r>
            <w:r><w:rPr><w:i/><w:b w:val="0"/></w:rPr><w:t>italic</w:t></w:r>
            <w:r><w:rPr><w:u w:val="single"/></w:rPr><w:t> under</w:t></w:r>
            <w:r><w:rPr><w:strike/></w:rPr><w:t> gone</w:t></w:r>
            <w:hyperlink r:id="rId5"><w:r><w:t> site</w:t></w:r></w:hyperlink>
            <w:del><w:r><w:delText>deleted</w:delText></w:r></w:del>
        </w:p>"#;
        let rels = r#"<Relationship Id="rId5" Target="https://example.com/ghosts" TargetMode="External"/>
            <Relationship Id="rId6" Target="media/image1.png"/>"#;
        let text = read(&docx(body, None, None, Some(rels))).unwrap();
        let spans = text.blocks[0].content().unwrap();
        assert!(spans[0].style.is_bold);
        assert!(spans[2].style.is_italic && !spans[2].style.is_bold, "w:val=0 turns bold off");
        assert!(spans[3].style.is_underlined);
        assert!(spans[4].style.is_struck);
        let link = Some(LinkTarget::Url { url: "https://example.com/ghosts".into() });
        assert_eq!(spans[5].style.link, link);
        assert_eq!(text.plain_text(), "Bold and italic under gone site");
    }

    #[test]
    fn lists_are_bullets_or_numbers_by_the_numbering_part_with_their_level() {
        let numbering = r#"<w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:numFmt w:val="bullet"/></w:lvl>
            <w:lvl w:ilvl="1"><w:numFmt w:val="bullet"/></w:lvl></w:abstractNum>
            <w:abstractNum w:abstractNumId="1"><w:lvl w:ilvl="0"><w:numFmt w:val="decimal"/></w:lvl></w:abstractNum>
            <w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num><w:num w:numId="2"><w:abstractNumId w:val="1"/></w:num>"#;
        let item = |num: u8, level: u8, text: &str| {
            format!(
                r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="{level}"/><w:numId w:val="{num}"/></w:numPr></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#
            )
        };
        let body = [item(1, 0, "fog"), item(1, 1, "thick fog"), item(2, 0, "first")].concat();
        let text = read(&docx(&body, None, Some(numbering), None)).unwrap();
        assert!(matches!(text.blocks[0].kind, BlockKind::Bullet { .. }));
        assert_eq!(text.blocks[1].indent, 1);
        assert!(matches!(text.blocks[2].kind, BlockKind::Numbered { .. }));
    }

    #[test]
    fn a_table_keeps_its_first_row_as_the_header_and_pads_short_rows() {
        let cell = |text: &str| format!("<w:tc><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:tc>");
        let body = format!(
            "<w:tbl><w:tr>{}{}</w:tr><w:tr>{}</w:tr></w:tbl>",
            cell("Room"),
            cell("Ghost"),
            cell("Attic")
        );
        let text = read(&docx(&body, None, None, None)).unwrap();
        let BlockKind::Table(table) = &text.blocks[0].kind else { panic!("not a table") };
        assert_eq!(table.header.len(), 2);
        assert_eq!(table.rows, vec![vec![vec![Span::plain("Attic")], Vec::new()]]);
    }

    #[test]
    fn markup_characters_in_word_text_stay_text() {
        let body = r#"<w:p><w:r><w:t># not a heading *5*3* [x](y)</w:t></w:r></w:p>"#;
        let source = markdown(&docx(body, None, None, None));
        assert_eq!(crate::richtext::plain_text(&source), "# not a heading *5*3* [x](y)");
    }

    #[test]
    fn broken_and_hostile_files_are_errors_not_panics() {
        assert!(matches!(read(b""), Err(DocumentError::NotWord(_))));
        assert!(matches!(read(b"PK\x03\x04 truncated"), Err(DocumentError::NotWord(_))));
        let no_body = zip_of(&[("other.xml", String::new())]);
        assert!(matches!(read(&no_body), Err(DocumentError::NotWord(_))));
        let entity_bomb = format!(
            r#"<?xml version="1.0"?><!DOCTYPE w:document [<!ENTITY a "aaaaaaaaaa">]><w:document xmlns:w="{WORD_NS}"><w:body><w:p><w:r><w:t>&a;</w:t></w:r></w:p></w:body></w:document>"#
        );
        let with_dtd = zip_of(&[(BODY_PART, entity_bomb)]);
        assert!(matches!(read(&with_dtd), Err(DocumentError::NotWord(_))), "DTDs (entity bombs) are refused");
        let not_xml = docx("<w:p><w:r><w:t>unclosed", None, None, None);
        assert!(read(&not_xml).is_err());
        let non_ascii = docx(r#"<w:p><w:r><w:t>  é😀ü  </w:t></w:r></w:p>"#, None, None, None);
        assert_eq!(read(&non_ascii).unwrap().plain_text(), "é😀ü");
    }
}

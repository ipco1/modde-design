//! The readable text of a web page for `file_read_text`: tags dropped, scripts and styles left out, headings and
//! list items kept as Markdown (`# Title`, `- item`), blocks on their own lines, entities decoded.
//!
//! It is a reading aid, not an HTML parser: it never fails and never panics on any input (a page is outside data),
//! and it makes no attempt to pick the "main" article of a page. Menus and footers come through as short lines.
//! Every cut is at an ASCII character (`<`, `>`), so it always lands on a character boundary.

/// Tags whose content is not text for a reader.
const SKIPPED_TAGS: [&str; 6] = ["script", "style", "noscript", "svg", "template", "iframe"];

/// How a tag separates the text around it.
enum Break {
    /// Nothing (`b`, `a`, `span`).
    None,
    /// A new line (`div`, `br`, `tr`).
    Line,
    /// A blank line (`p`, `ul`, `table`).
    Paragraph,
    /// A blank line, and `level` `#` marks when it opens (`h1` to `h6`, `title`).
    Heading(usize),
    /// A new line, and `- ` when it opens (`li`).
    Item,
    /// A space (`td`, `th`).
    Cell,
}

/// A tag or comment at the start of some text.
struct Tag {
    /// The name in lower case, without `/`; empty for a comment, a declaration or an instruction.
    name: String,
    is_closing: bool,
    /// Bytes from `<` to the end of the tag, `>` included.
    length: usize,
}

/// The text of `html`, with at most one blank line between blocks.
pub fn html_to_text(html: &str) -> String {
    let mut raw = String::with_capacity(html.len() / 2);
    let mut rest = html;
    while let Some(open) = rest.find('<') {
        raw.push_str(&rest[..open]);
        rest = &rest[open..];
        let Some(tag) = tag_at(rest) else {
            // A `<` that starts no tag ("a < b") is text.
            raw.push('<');
            rest = &rest[1..];
            continue;
        };
        let after_tag = &rest[tag.length..];
        if !tag.is_closing && SKIPPED_TAGS.contains(&tag.name.as_str()) {
            rest = after_closing_tag(after_tag, &tag.name);
            continue;
        }
        push_break(&mut raw, &tag);
        rest = after_tag;
    }
    raw.push_str(rest);
    tidy(&fc_net::page::decode_entities(&raw))
}

/// The tag or comment that starts `text`, which starts with `<`; `None` when it is a stray `<`.
fn tag_at(text: &str) -> Option<Tag> {
    if let Some(comment) = text.strip_prefix("<!--") {
        let length = comment.find("-->").map_or(text.len(), |end| "<!--".len() + end + "-->".len());
        return Some(Tag { name: String::new(), is_closing: false, length });
    }
    let after = text.get(1..)?;
    let is_closing = after.starts_with('/');
    let name_start = usize::from(is_closing);
    let name: String = after
        .get(name_start..)?
        .chars()
        .take_while(char::is_ascii_alphanumeric)
        .map(|character| character.to_ascii_lowercase())
        .collect();
    // `<!doctype html>` and `<?xml ?>` have no name but are tags; `< b` and `<3` are text.
    let is_declaration = after.starts_with('!') || after.starts_with('?');
    let starts_like_a_name = name.chars().next().is_some_and(|character| character.is_ascii_alphabetic());
    if !starts_like_a_name && !is_declaration {
        return None;
    }
    Some(Tag { name, is_closing, length: tag_length(text) })
}

/// Bytes from the `<` that starts `text` to its closing `>`, skipping a `>` inside a quoted attribute. A tag that
/// never closes runs to the end of the text.
fn tag_length(text: &str) -> usize {
    let mut quote: Option<u8> = None;
    for (index, byte) in text.bytes().enumerate() {
        match (quote, byte) {
            (Some(open), byte) if byte == open => quote = None,
            (Some(_), _) => {}
            (None, b'"' | b'\'') => quote = Some(byte),
            (None, b'>') => return index + 1,
            (None, _) => {}
        }
    }
    text.len()
}

/// The text after the closing tag of `name`, or nothing when it never closes. Looks for `</name` without regard
/// to case.
fn after_closing_tag<'a>(text: &'a str, name: &str) -> &'a str {
    let needle = format!("</{name}");
    let found = text.as_bytes().windows(needle.len()).position(|window| window.eq_ignore_ascii_case(needle.as_bytes()));
    let Some(start) = found else { return "" };
    let closing = &text[start..];
    &closing[tag_length(closing)..]
}

fn push_break(text: &mut String, tag: &Tag) {
    match break_of(&tag.name) {
        Break::None => {}
        Break::Line => text.push('\n'),
        Break::Paragraph => text.push_str("\n\n"),
        Break::Heading(_) if tag.is_closing => text.push_str("\n\n"),
        Break::Heading(level) => {
            text.push_str("\n\n");
            text.push_str(&"#".repeat(level));
            text.push(' ');
        }
        Break::Item if tag.is_closing => {}
        Break::Item => text.push_str("\n- "),
        Break::Cell => text.push(' '),
    }
}

fn break_of(name: &str) -> Break {
    match name {
        "h1" | "title" => Break::Heading(1),
        "h2" => Break::Heading(2),
        "h3" => Break::Heading(3),
        "h4" | "h5" | "h6" => Break::Heading(4),
        "p" | "ul" | "ol" | "table" | "blockquote" | "pre" | "section" | "article" | "header" | "footer" | "nav"
        | "figure" | "dl" | "form" => Break::Paragraph,
        "li" | "dt" | "dd" => Break::Item,
        "br" | "div" | "tr" | "hr" | "main" | "aside" | "figcaption" | "details" | "summary" | "caption" => Break::Line,
        "td" | "th" => Break::Cell,
        _ => Break::None,
    }
}

/// Whitespace made plain: runs of spaces become one space, each line is trimmed, and any run of blank lines (or of
/// empty list items) becomes one blank line.
fn tidy(text: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    for line in text.lines() {
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if line.is_empty() || line == "-" {
            if lines.last().is_some_and(|last| !last.is_empty()) {
                lines.push(String::new());
            }
            continue;
        }
        lines.push(line);
    }
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_becomes_headings_paragraphs_and_list_items_without_scripts_or_styles() {
        let html = "<!doctype html><html><head><title>Manor &amp; Moor</title><style>p{color:red}</style></head>\
            <body><h1>The manor</h1><p>Dark <b>and</b> <a href=\"/x?a>b\">cold</a>.</p>\
            <script>if (a < b) { document.write('<p>no</p>') }</script>\
            <ul><li>fog</li><li>bones</li></ul><!-- hidden --><p>1 &lt; 2</p></body></html>";
        assert_eq!(
            html_to_text(html),
            "# Manor & Moor\n\n# The manor\n\nDark and cold.\n\n- fog\n- bones\n\n1 < 2"
        );
    }

    #[test]
    fn tags_are_matched_without_case_and_a_script_that_never_closes_drops_the_rest() {
        assert_eq!(html_to_text("<P>one</P><SCRIPT>x</Script><p>two</p>"), "one\n\ntwo");
        assert_eq!(html_to_text("<p>kept</p><script>never closes <p>gone</p>"), "kept");
    }

    #[test]
    fn hostile_input_never_panics_and_keeps_plain_text() {
        let pages = ["", "<", "<<", "a < b > c", "<a", "<a href=\"", "<!--", "<!"];
        let more_pages = ["<p>é<", "&#xZZ; &", "</", "</p", "<3"];
        for html in pages.into_iter().chain(more_pages) {
            let _ = html_to_text(html);
        }
        assert_eq!(html_to_text("a < b and 2<3"), "a < b and 2<3");
        assert_eq!(html_to_text("café<br>über"), "café\nüber");
    }
}

//! A forgiving HTML reader for the web import (I7.4): text in, a tree of elements out. It is not a browser's parser:
//! it knows void elements, raw-text elements (`script` is dropped, `style` and `title` keep their text), entities,
//! and the end tags that HTML lets you leave out (`<p>`, `<li>`, table cells). Anything it can't read is skipped,
//! never an error: a page is outside data, so the reader is bounded by [`MAX_ELEMENTS`], [`MAX_DEPTH`] and
//! [`MAX_ATTRIBUTES`] and never panics.
//!
//! Elements nested deeper than [`MAX_DEPTH`] are kept as leaves of the deepest open element, so every walk over the
//! tree is bounded too.

/// Most elements one page is read to; the rest is dropped and the document says so (`is_cut`).
pub const MAX_ELEMENTS: usize = 20_000;
/// Deepest open element; a deeper one is added without being opened.
pub const MAX_DEPTH: usize = 48;
/// Most attributes kept on one element.
pub const MAX_ATTRIBUTES: usize = 64;
/// Longest entity name looked up after an `&`.
const MAX_ENTITY_CHARS: usize = 12;

/// Elements that never have content or an end tag.
const VOID: &[&str] =
    &["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr"];
/// Elements whose content is text up to the matching end tag.
const RAW_TEXT: &[&str] = &["script", "style", "textarea", "title"];
/// Elements that close an open `<p>` when they start.
const CLOSES_PARAGRAPH: &[&str] = &[
    "p", "div", "ul", "ol", "dl", "h1", "h2", "h3", "h4", "h5", "h6", "table", "section", "article", "header",
    "footer", "nav", "aside", "main", "form", "blockquote", "pre", "hr", "figure", "fieldset",
];

/// A piece of a page: an element or a run of text (entities already decoded).
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Element(Element),
    Text(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Attribute {
    /// As written (SVG's `viewBox` keeps its case); look attributes up with [`Element::attr`].
    pub name: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Element {
    /// As written.
    pub name: String,
    /// Lowercase, for matching.
    pub tag: String,
    pub attributes: Vec<Attribute>,
    pub children: Vec<Node>,
}

impl Element {
    fn new(name: &str, attributes: Vec<Attribute>) -> Element {
        Element { name: name.to_owned(), tag: name.to_ascii_lowercase(), attributes, children: Vec::new() }
    }

    /// An attribute's value, by name without regard to case.
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attributes.iter().find(|attribute| attribute.name.eq_ignore_ascii_case(name)).map(|a| a.value.as_str())
    }

    pub fn has_class(&self, class: &str) -> bool {
        self.attr("class").is_some_and(|classes| classes.split_whitespace().any(|found| found == class))
    }

    /// The elements among the children.
    pub fn child_elements(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|child| match child {
            Node::Element(element) => Some(element),
            Node::Text(_) => None,
        })
    }

    /// All the text inside, in order.
    pub fn text_content(&self) -> String {
        let mut text = String::new();
        self.push_text(&mut text);
        text
    }

    fn push_text(&self, out: &mut String) {
        for child in &self.children {
            match child {
                Node::Text(text) => out.push_str(text),
                Node::Element(element) => element.push_text(out),
            }
        }
    }

    /// This element and every element inside it, parents before children.
    pub fn descendants<'a>(&'a self, visit: &mut impl FnMut(&'a Element)) {
        visit(self);
        for child in self.child_elements() {
            child.descendants(visit);
        }
    }

    /// The element as markup again (for an inline `<svg>` that goes to the SVG reader).
    pub fn to_markup(&self) -> String {
        let mut out = String::new();
        self.write_markup(&mut out);
        out
    }

    fn write_markup(&self, out: &mut String) {
        out.push('<');
        out.push_str(&self.name);
        for attribute in &self.attributes {
            out.push(' ');
            out.push_str(&attribute.name);
            out.push_str("=\"");
            escape_into(out, &attribute.value, true);
            out.push('"');
        }
        if self.children.is_empty() {
            out.push_str("/>");
            return;
        }
        out.push('>');
        for child in &self.children {
            match child {
                Node::Text(text) => escape_into(out, text, false),
                Node::Element(element) => element.write_markup(out),
            }
        }
        out.push_str("</");
        out.push_str(&self.name);
        out.push('>');
    }
}

fn escape_into(out: &mut String, text: &str, is_attribute: bool) {
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if is_attribute => out.push_str("&quot;"),
            other => out.push(other),
        }
    }
}

/// A read page: its top-level nodes are the children of `root`.
#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    pub root: Element,
    /// The page had more elements than [`MAX_ELEMENTS`]; the rest was dropped.
    pub is_cut: bool,
}

impl Document {
    /// The first element with this tag, anywhere.
    pub fn find(&self, tag: &str) -> Option<&Element> {
        let mut found = None;
        self.root.descendants(&mut |element| {
            if found.is_none() && element.tag == tag {
                found = Some(element);
            }
        });
        found
    }
}

/// Reads `html`. Never fails.
pub fn parse(html: &str) -> Document {
    let mut parser = Parser { text: html, position: 0, stack: vec![Element::new("#document", Vec::new())], count: 0, is_cut: false };
    parser.run();
    while parser.stack.len() > 1 {
        parser.close_top();
    }
    let root = parser.stack.pop().unwrap_or_default();
    Document { root, is_cut: parser.is_cut }
}

struct Parser<'a> {
    text: &'a str,
    position: usize,
    /// Open elements; the first is the document.
    stack: Vec<Element>,
    count: usize,
    is_cut: bool,
}

impl Parser<'_> {
    fn run(&mut self) {
        while self.position < self.text.len() && !self.is_cut {
            if self.starts_markup(self.position) {
                self.markup();
            } else {
                self.text_run();
            }
        }
    }

    /// Whether the `<` at `at` begins a tag, comment or declaration (and not a stray `<` in the text).
    fn starts_markup(&self, at: usize) -> bool {
        let bytes = self.text.as_bytes();
        bytes.get(at) == Some(&b'<')
            && bytes.get(at + 1).is_some_and(|next| next.is_ascii_alphabetic() || matches!(next, b'/' | b'!' | b'?'))
    }

    fn text_run(&mut self) {
        let rest = &self.text[self.position..];
        let mut end = rest.len();
        let mut search = 0;
        while let Some(found) = rest[search..].find('<') {
            let at = search + found;
            if at > 0 && self.starts_markup(self.position + at) {
                end = at;
                break;
            }
            search = at + 1;
        }
        let raw = &rest[..end];
        self.position += end;
        self.push_text(decode_entities(raw));
    }

    fn push_text(&mut self, text: String) {
        let Some(top) = self.stack.last_mut() else { return };
        if let Some(Node::Text(last)) = top.children.last_mut() {
            last.push_str(&text);
        } else {
            top.children.push(Node::Text(text));
        }
    }

    fn markup(&mut self) {
        let rest = &self.text[self.position..];
        if let Some(after_open) = rest.strip_prefix("<!--") {
            self.position = match after_open.find("-->") {
                Some(end) => self.position + 4 + end + 3,
                None => self.text.len(),
            };
        } else if rest.starts_with("<!") || rest.starts_with("<?") {
            self.position = match rest.find('>') {
                Some(end) => self.position + end + 1,
                None => self.text.len(),
            };
        } else if rest.starts_with("</") {
            self.end_tag();
        } else {
            self.start_tag();
        }
    }

    fn end_tag(&mut self) {
        let rest = &self.text[self.position + 2..];
        let name_end = rest.find(|c: char| c.is_whitespace() || c == '>' || c == '/').unwrap_or(rest.len());
        let name = rest[..name_end].to_ascii_lowercase();
        self.position = match rest.find('>') {
            Some(end) => self.position + 2 + end + 1,
            None => self.text.len(),
        };
        let target = self.stack.iter().rposition(|open| open.tag == name).filter(|index| *index > 0);
        if let Some(index) = target {
            while self.stack.len() > index {
                self.close_top();
            }
        }
    }

    fn start_tag(&mut self) {
        let bytes = self.text.as_bytes();
        let length = bytes.len();
        let mut at = self.position + 1;
        let name_start = at;
        while at < length && (bytes[at].is_ascii_alphanumeric() || matches!(bytes[at], b'-' | b'_' | b':' | b'.')) {
            at += 1;
        }
        let name = self.text[name_start..at].to_owned();
        let mut attributes = Vec::new();
        let mut is_self_closing = false;
        loop {
            while at < length && bytes[at].is_ascii_whitespace() {
                at += 1;
            }
            if at >= length {
                break;
            }
            match bytes[at] {
                b'>' => {
                    at += 1;
                    break;
                }
                b'/' if bytes.get(at + 1) == Some(&b'>') => {
                    is_self_closing = true;
                    at += 2;
                    break;
                }
                b'/' => {
                    at += 1;
                    continue;
                }
                _ => {}
            }
            let start = at;
            while at < length && !bytes[at].is_ascii_whitespace() && !matches!(bytes[at], b'=' | b'>' | b'/') {
                at += 1;
            }
            if at == start {
                // A stray `=`: skip it (an ASCII byte, so `at` stays on a character boundary).
                at += 1;
                continue;
            }
            let attribute_name = self.text[start..at].to_owned();
            while at < length && bytes[at].is_ascii_whitespace() {
                at += 1;
            }
            let mut value = String::new();
            if at < length && bytes[at] == b'=' {
                at += 1;
                while at < length && bytes[at].is_ascii_whitespace() {
                    at += 1;
                }
                if at < length && (bytes[at] == b'"' || bytes[at] == b'\'') {
                    let quote = bytes[at];
                    let value_start = at + 1;
                    let value_end =
                        bytes[value_start..].iter().position(|byte| *byte == quote).map_or(length, |i| value_start + i);
                    value = decode_entities(&self.text[value_start..value_end]);
                    at = (value_end + 1).min(length);
                } else {
                    let value_start = at;
                    while at < length && !bytes[at].is_ascii_whitespace() && bytes[at] != b'>' {
                        at += 1;
                    }
                    value = decode_entities(&self.text[value_start..at]);
                }
            }
            if attributes.len() < MAX_ATTRIBUTES {
                attributes.push(Attribute { name: attribute_name, value });
            }
        }
        self.position = at;
        if name.is_empty() {
            return;
        }
        self.count += 1;
        if self.count > MAX_ELEMENTS {
            self.is_cut = true;
            return;
        }
        let element = Element::new(&name, attributes);
        self.implied_ends(&element.tag);
        if is_self_closing || VOID.contains(&element.tag.as_str()) || self.stack.len() >= MAX_DEPTH {
            self.add_leaf(element);
        } else if RAW_TEXT.contains(&element.tag.as_str()) {
            self.raw_text_element(element);
        } else {
            self.stack.push(element);
        }
    }

    fn add_leaf(&mut self, element: Element) {
        if let Some(top) = self.stack.last_mut() {
            top.children.push(Node::Element(element));
        }
    }

    /// `<style>`, `<script>`, `<title>` and `<textarea>`: everything up to the end tag is their text.
    fn raw_text_element(&mut self, mut element: Element) {
        let rest = &self.text[self.position..];
        let closing = format!("</{}", element.tag);
        let end = find_ignoring_case(rest, &closing).unwrap_or(rest.len());
        let content = &rest[..end];
        let after = &rest[end..];
        self.position += end + after.find('>').map_or(after.len(), |close| close + 1);
        match element.tag.as_str() {
            "script" => {}
            "style" => element.children.push(Node::Text(content.to_owned())),
            _ => element.children.push(Node::Text(decode_entities(content))),
        }
        self.add_leaf(element);
    }

    /// The end tags HTML lets you leave out: a new `<li>` ends the open one, a block ends an open `<p>`, …
    fn implied_ends(&mut self, tag: &str) {
        match tag {
            "li" => self.close_nearest(&["li"], &["ul", "ol"]),
            "dt" | "dd" => self.close_nearest(&["dt", "dd"], &["dl"]),
            "td" | "th" => self.close_nearest(&["td", "th"], &["tr", "table"]),
            "tr" => self.close_nearest(&["tr", "td", "th"], &["table"]),
            "option" => self.close_nearest(&["option"], &["select"]),
            _ => {}
        }
        if CLOSES_PARAGRAPH.contains(&tag) && self.stack.last().is_some_and(|open| open.tag == "p") {
            self.close_top();
        }
    }

    /// Closes the nearest open element in `closes` (and what is inside it), unless a `stops` element is nearer.
    fn close_nearest(&mut self, closes: &[&str], stops: &[&str]) {
        let target = self.stack.iter().enumerate().rev().find_map(|(index, open)| {
            if index == 0 || stops.contains(&open.tag.as_str()) {
                Some(None)
            } else if closes.contains(&open.tag.as_str()) {
                Some(Some(index))
            } else {
                None
            }
        });
        if let Some(Some(index)) = target {
            while self.stack.len() > index {
                self.close_top();
            }
        }
    }

    fn close_top(&mut self) {
        if self.stack.len() <= 1 {
            return;
        }
        if let Some(done) = self.stack.pop()
            && let Some(parent) = self.stack.last_mut()
        {
            parent.children.push(Node::Element(done));
        }
    }
}

/// Where `needle` (lowercase ASCII) first appears in `haystack`, ignoring ASCII case.
fn find_ignoring_case(haystack: &str, needle: &str) -> Option<usize> {
    let needle = needle.as_bytes();
    if needle.is_empty() {
        return Some(0);
    }
    haystack.as_bytes().windows(needle.len()).position(|window| window.eq_ignore_ascii_case(needle))
}

/// `&amp;`, `&nbsp;`, `&#169;`, `&#x1F600;`: the common named entities and every numeric one. An unknown name stays
/// as typed.
pub fn decode_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let window_end = rest.char_indices().nth(MAX_ENTITY_CHARS).map_or(rest.len(), |(index, _)| index);
        let decoded = rest[..window_end].find(';').and_then(|semicolon| {
            let name = &rest[1..semicolon];
            entity(name).map(|character| (character, semicolon + 1))
        });
        match decoded {
            Some((character, used)) => {
                out.push(character);
                rest = &rest[used..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn entity(name: &str) -> Option<char> {
    if let Some(number) = name.strip_prefix('#') {
        let code = match number.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => number.parse::<u32>().ok()?,
        };
        return Some(char::from_u32(code).filter(|character| *character != '\0').unwrap_or('\u{FFFD}'));
    }
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{A0}',
        "copy" => '©',
        "reg" => '®',
        "trade" => '™',
        "hellip" => '…',
        "mdash" => '—',
        "ndash" => '–',
        "lsquo" => '‘',
        "rsquo" => '’',
        "ldquo" => '“',
        "rdquo" => '”',
        "bull" => '•',
        "middot" => '·',
        "laquo" => '«',
        "raquo" => '»',
        "times" => '×',
        "euro" => '€',
        "pound" => '£',
        "yen" => '¥',
        "cent" => '¢',
        "deg" => '°',
        "plusmn" => '±',
        "rarr" => '→',
        "larr" => '←',
        "uarr" => '↑',
        "darr" => '↓',
        "check" => '✓',
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_becomes_a_tree_with_attributes_and_decoded_text() {
        let document = parse("<div id=a class='x y'><p>Fish &amp; chips &#169;</p><img src=\"a.png\" alt=A></div>");
        let div = document.find("div").unwrap();
        assert_eq!(div.attr("ID"), Some("a"));
        assert!(div.has_class("y"));
        assert_eq!(document.find("p").unwrap().text_content(), "Fish & chips ©");
        assert_eq!(document.find("img").unwrap().attr("alt"), Some("A"));
        assert!(div.child_elements().any(|child| child.tag == "img"), "void elements stay in the tree");
    }

    #[test]
    fn end_tags_that_html_lets_you_omit_are_implied() {
        let document = parse("<ul><li>One<li>Two</ul><p>A<p>B<div>C</div>");
        let list = document.find("ul").unwrap();
        assert_eq!(list.child_elements().count(), 2);
        let paragraphs: Vec<_> = document.root.child_elements().filter(|element| element.tag == "p").collect();
        assert_eq!(paragraphs.len(), 2);
        assert_eq!(paragraphs[0].text_content(), "A");
        assert!(document.root.child_elements().any(|element| element.tag == "div"), "a div ends the paragraph");
    }

    #[test]
    fn style_keeps_its_text_and_script_is_dropped() {
        let document = parse("<style>a > b { color: red }</style><script>alert('<b>')</script><b>x</b>");
        assert_eq!(document.find("style").unwrap().text_content(), "a > b { color: red }");
        assert!(document.find("script").is_some_and(|script| script.children.is_empty()));
        assert_eq!(document.find("b").unwrap().text_content(), "x");
    }

    #[test]
    fn hostile_text_never_panics_and_stays_bounded() {
        for hostile in ["<", "<<<<", "<div", "<div a=", "<div a='", "</", "<!--", "<a b=\"\u{1F600}", "&#xFFFFFFFF;&", "\u{FEFF}<é>"] {
            let _ = parse(hostile);
        }
        let deep = "<div>".repeat(MAX_DEPTH * 4);
        let document = parse(&deep);
        let mut depth = 0;
        let mut at = &document.root;
        while let Some(next) = at.child_elements().next() {
            depth += 1;
            at = next;
        }
        assert!(depth <= MAX_DEPTH + 1, "{depth}");
        let many = "<i></i>".repeat(MAX_ELEMENTS + 10);
        assert!(parse(&many).is_cut);
    }

    #[test]
    fn markup_written_back_reads_the_same() {
        let document = parse("<svg viewBox=\"0 0 4 4\"><path d=\"M0 0\"/><text>a &lt; b</text></svg>");
        let svg = document.find("svg").unwrap();
        let again = parse(&svg.to_markup());
        assert_eq!(again.find("svg").unwrap().attr("viewBox"), Some("0 0 4 4"));
        assert_eq!(again.find("text").unwrap().text_content(), "a < b");
    }
}

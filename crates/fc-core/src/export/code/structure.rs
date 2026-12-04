//! The structure writer of the code export (K2.3, E9.3): which tag each design node becomes, and the attributes and
//! inline markup that go with it. `paint.rs` writes the styles; this file writes the tags.
//!
//! Tags come from what the node is and what the designer called it:
//! - A frame or group named `Header`, `Nav` (or `Navbar`, `Navigation`), `Main`, `Footer`, `Aside` (`Sidebar`),
//!   `Section` (`Hero`) or `Article` becomes that landmark; the name is read after its last `/` and without its
//!   trailing numbers (`Site/Header 2` is a `header`). A frame whose role is Section is a `section`.
//! - A frame or group whose name starts with `Button` or `Btn` (`Button/Primary`) is a `<button type="button">`,
//!   and a `Link` one an `<a>`. When the text inside it is a link, a button becomes an `<a href>` too, since a link
//!   can't sit inside a button.
//! - A text named `H1` to `H6` or `Heading 1` to `Heading 6` (or bound to a text style so named) is `<h1>` to
//!   `<h6>`; a plain `Heading` is an `<h2>`. Any other text is a `<p>`, or a `<span>` inside a button or link.
//! - A text that is entirely one link is an `<a href>`; links inside a text are `<a>` runs next to `<strong>`,
//!   `<em>`, `<u>`, `<s>` and `<code>` runs, so what the designer marked stays marked.
//! - An image gets `alt` from its description, else its caption, else its layer name; a default name such as
//!   `Image 2` means a decorative picture and gives `alt=""`.
//!
//! A link goes out as `href` when it is a web address (`http`, `https`, `mailto`, `tel`), a `#anchor` or a relative
//! path. A link to a board or card of the project has no address on the web, and a `javascript:` or `data:` one is
//! refused; both leave the words unlinked and say so in the notes.
// ponytail: the names above (`Hero` = section, a plain `Heading` = h2, `Btn`) are the lead's reading of how designers
// name layers; the kit has no role field for a node. Add one (and an MCP property) if names turn out too fragile.

use super::{Body, Builder, Element, Tag};
use crate::model::{Id, Item, ItemKind};
use crate::richtext::{Block, BlockKind, LinkTarget, RichText, Span, SpanContent};

/// What a container changed in the builder, to put back after its children.
pub(super) struct Opened {
    was_inside_link: bool,
    is_action: bool,
}

impl<'a> Builder<'a> {
    /// The tag of a frame or group, and the attributes it needs. A button or link frame is told by its name.
    pub(super) fn container_tag(&mut self, item: &Item) -> (Tag, Vec<(&'static str, String)>) {
        if let Some(action) = self.action_tag(item) {
            return action;
        }
        if let ItemKind::Frame(frame) = &item.kind
            && frame.role == crate::kinds::frame::FrameRole::Section
        {
            return (Tag::Section, Vec::new());
        }
        (landmark(&item.name).unwrap_or(Tag::Div), Vec::new())
    }

    /// Gives a frame or group its tag and attributes before its children are written. Hand the result to
    /// [`Builder::close_container`] after them.
    pub(super) fn open_container(&mut self, element: &mut Element, item: &Item) -> Opened {
        let (tag, attributes) = self.container_tag(item);
        element.tag = tag;
        element.attributes.extend(attributes);
        let opened = Opened { was_inside_link: self.inside_link, is_action: matches!(tag, Tag::A | Tag::Button) };
        if opened.is_action {
            self.inside_action += 1;
        }
        if tag == Tag::A {
            self.inside_link = true;
        }
        opened
    }

    /// Ends what [`Builder::open_container`] began, once the children are written.
    pub(super) fn close_container(&mut self, element: &mut Element, opened: Opened) {
        if opened.is_action {
            self.inside_action -= 1;
        }
        self.inside_link = opened.was_inside_link;
        self.finish_action(element);
    }

    /// A button or a link: `<button>`, or `<a href>` when the words inside are linked.
    fn action_tag(&mut self, item: &Item) -> Option<(Tag, Vec<(&'static str, String)>)> {
        let first = first_word(&item.name)?;
        if !matches!(first.as_str(), "button" | "btn" | "link") {
            return None;
        }
        let href = self.linked_text(item).and_then(|target| self.href(item.id, &target));
        match href {
            Some(href) => {
                self.links_used = true;
                Some((Tag::A, vec![("href", href)]))
            }
            None if first == "link" => None,
            None => Some((Tag::Button, vec![("type", "button".to_owned())])),
        }
    }

    /// The link a node's own text carries as a whole: the first direct child text that is one link.
    fn linked_text(&self, item: &Item) -> Option<LinkTarget> {
        self.children.get(&item.id)?.iter().find_map(|child| match &child.kind {
            ItemKind::Text { text, .. } => whole_link(&RichText::parse(text)),
            _ => None,
        })
    }

    /// The tag of a text: a heading by name or text style, else a paragraph (a span inside a button or link).
    fn text_tag(&self, item: &Item) -> Tag {
        let style = item.tokens.as_ref().and_then(|tokens| tokens.text_style.as_deref());
        let level = style.and_then(heading_level).or_else(|| heading_level(&item.name));
        match level {
            Some(level) => Tag::Heading(level),
            None if self.inside_action > 0 => Tag::Span,
            None => Tag::P,
        }
    }

    /// Sets the tag, links and body of a text from its words.
    pub(super) fn text_body(&mut self, element: &mut Element, item: &Item, source: &str) {
        element.tag = self.text_tag(item);
        let rich = RichText::parse(source);
        if !has_marks(&rich) {
            element.body = Body::Text(crate::richtext::plain_text(source));
            return;
        }
        if self.inside_link {
            // The frame around it is the link.
            element.body = Body::Html(self.blocks_html(item.id, &rich, false));
            return;
        }
        let whole = if element.tag == Tag::P || element.tag == Tag::Span { whole_link(&rich) } else { None };
        if let Some(target) = whole {
            let href = self.href(item.id, &target);
            self.links_used |= href.is_some();
            if let Some(href) = &href {
                element.tag = Tag::A;
                element.attributes.push(("href", href.clone()));
                element.styles.push(("text-decoration", "none".into()));
            }
            // With no address the words stay plain (and the note is written once).
            element.body = Body::Html(self.blocks_html(item.id, &rich, false));
            return;
        }
        element.body = Body::Html(self.blocks_html(item.id, &rich, true));
    }

    /// The text's blocks as inline markup, one line each. `with_links` is false once the whole element is the link.
    fn blocks_html(&mut self, node: Id, rich: &RichText, with_links: bool) -> String {
        let mut lines = Vec::new();
        for block in &rich.blocks {
            match spans_of(block) {
                Some(spans) => lines.push(self.spans_html(node, spans, with_links)),
                None => lines.push(escape(&RichText { blocks: vec![block.clone()] }.plain_text())),
            }
        }
        lines.join("\n")
    }

    fn spans_html(&mut self, node: Id, spans: &[Span], with_links: bool) -> String {
        let mut html = String::new();
        let mut index = 0;
        while index < spans.len() {
            // Neighbours with one link share one `<a>`.
            let link = spans[index].style.link.clone();
            let run_end =
                spans[index..].iter().position(|span| span.style.link != link).map_or(spans.len(), |at| index + at);
            let run: String = spans[index..run_end].iter().map(span_html).collect();
            let href = link.filter(|_| with_links).and_then(|target| self.href(node, &target));
            match href {
                Some(href) => {
                    self.links_used = true;
                    html.push_str(&format!("<a href=\"{}\">{run}</a>", escape_attribute(&href)));
                }
                None => html.push_str(&run),
            }
            index = run_end;
        }
        html
    }

    /// The web address a link goes to, or `None` (with a note) when it has none.
    fn href(&mut self, node: Id, target: &LinkTarget) -> Option<String> {
        match target {
            LinkTarget::Url { url } => {
                let url = url.trim();
                if is_web_address(url) {
                    return Some(url.to_owned());
                }
                self.note(node, format!("link `{url}` is not a web address; its words are left unlinked"));
                None
            }
            LinkTarget::Board { .. } | LinkTarget::Item { .. } => {
                self.note(
                    node,
                    "a link to a board or card of the project has no web address; its words are left unlinked",
                );
                None
            }
        }
    }

    /// The `alt` of an image card.
    pub(super) fn alt_text(&self, item: &Item) -> String {
        let described =
            item.description.as_ref().map(|description| description.text.trim()).filter(|text| !text.is_empty());
        if let Some(text) = described {
            return text.to_owned();
        }
        let caption = item.caption.trim();
        if !caption.is_empty() {
            return caption.to_owned();
        }
        if is_default_name(&item.name) { String::new() } else { item.name.clone() }
    }

    /// What a button or link needs so it doesn't look like the browser's: no border or grey face, and the pointer.
    pub(super) fn finish_action(&self, element: &mut Element) {
        let has = |element: &Element, name: &str| element.styles.iter().any(|(property, _)| *property == name);
        match element.tag {
            Tag::Button => {
                if !has(element, "border") {
                    element.styles.push(("border", "0".into()));
                }
                if !has(element, "padding") {
                    element.styles.push(("padding", "0".into()));
                }
                if !has(element, "background") && !has(element, "background-color") && !has(element, "background-image")
                {
                    element.styles.push(("background", "transparent".into()));
                }
                element.styles.push(("cursor", "pointer".into()));
            }
            Tag::A => {
                if !has(element, "display") {
                    element.styles.push(("display", "block".into()));
                }
                if !has(element, "text-decoration") {
                    element.styles.push(("text-decoration", "none".into()));
                }
            }
            _ => {}
        }
    }
}

/// The words of a name after its last `/`, lowercased, as letters and digits only.
fn words(name: &str) -> Vec<String> {
    let last = name.rsplit('/').next().unwrap_or(name);
    last.split(|character: char| !character.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_ascii_lowercase)
        .collect()
}

/// The first word of a name (of its first `/` part): `Button/Primary` is `button`.
fn first_word(name: &str) -> Option<String> {
    let first = name.split('/').next().unwrap_or(name);
    first
        .split(|character: char| !character.is_ascii_alphanumeric())
        .find(|word| !word.is_empty())
        .map(str::to_ascii_lowercase)
}

/// A landmark by the name's last part, without its trailing numbers.
fn landmark(name: &str) -> Option<Tag> {
    let mut words = words(name);
    while words.last().is_some_and(|word| word.bytes().all(|byte| byte.is_ascii_digit())) {
        words.pop();
    }
    let key: Vec<&str> = words.iter().map(String::as_str).collect();
    match key.as_slice() {
        ["header"] | ["site" | "page" | "app", "header"] => Some(Tag::Header),
        ["nav"]
        | ["navbar"]
        | ["nav", "bar"]
        | ["navigation"]
        | ["main" | "site" | "top" | "primary", "nav" | "navigation"] => Some(Tag::Nav),
        ["footer"] | ["site" | "page", "footer"] => Some(Tag::Footer),
        ["main"] | ["main", "content"] => Some(Tag::Main),
        ["aside"] | ["sidebar"] | ["side", "bar"] => Some(Tag::Aside),
        ["section"] | ["hero"] => Some(Tag::Section),
        ["article"] => Some(Tag::Article),
        _ => None,
    }
}

/// `h1`..`h6`, `heading 1`..`heading 6` and a plain `heading` (an `h2`), by the last part of a name.
fn heading_level(name: &str) -> Option<u8> {
    let words = words(name);
    let level = |digits: &str| digits.parse::<u8>().ok().filter(|level| (1..=6).contains(level));
    match words.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["heading"] => Some(2),
        ["heading", number] => level(number),
        [single] if single.starts_with('h') => level(&single[1..]),
        _ => None,
    }
}

/// Names a node gets when nobody named it: `Image`, `Image 2`, `Rectangle 5`, `Frame`.
fn is_default_name(name: &str) -> bool {
    let words = words(name);
    let defaults = ["image", "img", "photo", "picture", "rectangle", "frame", "media", "untitled"];
    words.first().is_some_and(|word| defaults.contains(&word.as_str()))
        && words[1..].iter().all(|word| word.bytes().all(|byte| byte.is_ascii_digit()))
}

/// The spans of a block that has words in a line.
fn spans_of(block: &Block) -> Option<&[Span]> {
    match &block.kind {
        BlockKind::Paragraph { content, .. }
        | BlockKind::Heading { content, .. }
        | BlockKind::Quote { content }
        | BlockKind::Callout { content, .. }
        | BlockKind::Bullet { content, .. }
        | BlockKind::Numbered { content, .. }
        | BlockKind::Check { content, .. } => Some(content),
        _ => None,
    }
}

/// Whether any span of the text has formatting that HTML marks up: a link, bold, italic, underline, strike or code.
fn has_marks(rich: &RichText) -> bool {
    rich.blocks.iter().filter_map(spans_of).flatten().any(|span| {
        let style = &span.style;
        style.link.is_some()
            || style.has_font_override()
            || style.is_bold
            || style.is_italic
            || style.is_underlined
            || style.is_struck
            || matches!(span.content, SpanContent::Code(_))
    })
}

/// The link every word of a one-line text goes to, when there is one.
fn whole_link(rich: &RichText) -> Option<LinkTarget> {
    let [block] = rich.blocks.as_slice() else { return None };
    let spans = spans_of(block)?;
    let first = spans.first()?.style.link.clone()?;
    spans.iter().all(|span| span.style.link.as_ref() == Some(&first)).then_some(first)
}

/// One span as markup, without its link: `<strong><em>words</em></strong>`. A span with a size or weight of its
/// own is a `<span style="font-size:24px;font-weight:700;font-family:'Open Sans';letter-spacing:0.1em">`, and its
/// bold is that weight (700 unless it names one).
fn span_html(span: &Span) -> String {
    let mut html = escape(&span.display_text());
    if matches!(span.content, SpanContent::Code(_)) {
        html = format!("<code>{html}</code>");
    }
    let style = &span.style;
    let has_font = style.has_font_override();
    for (is_on, tag) in [
        (style.is_struck, "s"),
        (style.is_underlined, "u"),
        (style.is_italic, "em"),
        (style.is_bold && !has_font, "strong"),
    ] {
        if is_on {
            html = format!("<{tag}>{html}</{tag}>");
        }
    }
    if has_font {
        let mut declarations = Vec::new();
        if let Some(size) = style.font_size {
            declarations.push(format!("font-size:{size}px"));
        }
        if let Some(weight) = style.effective_weight() {
            declarations.push(format!("font-weight:{weight}"));
        }
        if let Some(family) = &style.font_family {
            // Single quotes keep the family inside the double-quoted style attribute.
            declarations.push(format!("font-family:'{}'", escape_attribute(&family.replace('\'', ""))));
        }
        if let Some(spacing) = style.letter_spacing {
            declarations.push(format!("letter-spacing:{}em", f32::from(spacing) / 100.0));
        }
        html = format!("<span style=\"{}\">{html}</span>", declarations.join(";"));
    }
    html
}

/// Whether a link can be followed from a web page: a scheme the browser opens, an anchor, or a relative path.
fn is_web_address(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    if ["http://", "https://", "mailto:", "tel:"].iter().any(|scheme| lower.starts_with(scheme)) {
        return true;
    }
    if url.is_empty() || url.starts_with("//") {
        return false;
    }
    // Anything else with a scheme (`javascript:`, `data:`, `fc://`) is refused; a path or `#anchor` has none.
    let before_path = lower.split(['/', '?', '#']).next().unwrap_or("");
    !before_path.contains(':')
}

fn escape(words: &str) -> String {
    words.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn escape_attribute(value: &str) -> String {
    escape(value).replace('"', "&quot;")
}

#[cfg(test)]
mod tests;

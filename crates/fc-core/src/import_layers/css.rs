//! A small CSS reader for the web import (I7.4): style sheets and `style` attributes into rules and declarations,
//! and the simple selectors that match an element.
//!
//! Selectors understood: `tag`, `.class`, `#id`, `*`, `[attr]`, `[attr=value]` (and `~=`, `|=`, `^=`, `$=`, `*=`),
//! `:root`, compounds of those (`a.btn#go`), commas, and the descendant (` `) and child (`>`) combinators. A selector
//! with anything else (`:hover`, `::before`, `:not()`, `+`, `~`, escapes) is skipped and counted in
//! [`Stylesheet::skipped`]: such a rule styles a state or a pseudo-element, which a still design doesn't have.
//! At-rules (`@media`, `@font-face`, `@keyframes`, `@import`…) are skipped whole.
//!
//! Everything is bounded ([`MAX_CSS_BYTES`], [`MAX_RULES`], [`MAX_DECLARATIONS`]); malformed text is skipped, never
//! an error.

use super::html::Element;

/// Most bytes of one style sheet that are read; the rest is ignored.
pub const MAX_CSS_BYTES: usize = 2 * 1024 * 1024;
/// Most rules kept from one style sheet.
pub const MAX_RULES: usize = 8_000;
/// Most declarations kept from one block.
pub const MAX_DECLARATIONS: usize = 400;
/// Specificity of a `style` attribute: above any selector.
pub const INLINE_SPECIFICITY: u32 = 1_000_000;

/// `name: value`, the name lowercase (custom properties keep their case) and the value as written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Declaration {
    pub name: String,
    pub value: String,
    pub is_important: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    pub selectors: Vec<Selector>,
    pub declarations: Vec<Declaration>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Stylesheet {
    pub rules: Vec<Rule>,
    /// Rules and at-rules that were left out.
    pub skipped: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Combinator {
    Descendant,
    Child,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AttributeTest {
    Equals,
    Includes,
    DashMatch,
    Prefix,
    Suffix,
    Substring,
}

#[derive(Clone, Debug, PartialEq)]
struct AttributeSelector {
    name: String,
    /// `None`: the attribute only has to exist.
    test: Option<(AttributeTest, String)>,
}

#[derive(Clone, Debug, PartialEq, Default)]
struct Compound {
    tag: Option<String>,
    id: Option<String>,
    classes: Vec<String>,
    attributes: Vec<AttributeSelector>,
    is_root: bool,
}

/// A selector: compounds joined by combinators (`combinators[i]` is between `compounds[i]` and `compounds[i + 1]`).
#[derive(Clone, Debug, PartialEq)]
pub struct Selector {
    compounds: Vec<Compound>,
    combinators: Vec<Combinator>,
    pub specificity: u32,
}

impl Selector {
    /// Whether the selector matches `element`, whose ancestors are `ancestors` (the parent is last).
    pub fn matches(&self, element: &Element, ancestors: &[&Element]) -> bool {
        self.match_at(self.compounds.len() - 1, element, ancestors)
    }

    fn match_at(&self, index: usize, element: &Element, ancestors: &[&Element]) -> bool {
        if !self.compounds[index].matches(element) {
            return false;
        }
        if index == 0 {
            return true;
        }
        match self.combinators[index - 1] {
            Combinator::Child => match ancestors.split_last() {
                Some((parent, above)) => self.match_at(index - 1, parent, above),
                None => false,
            },
            Combinator::Descendant => {
                (0..ancestors.len()).rev().any(|at| self.match_at(index - 1, ancestors[at], &ancestors[..at]))
            }
        }
    }
}

impl Compound {
    fn matches(&self, element: &Element) -> bool {
        if self.tag.as_ref().is_some_and(|tag| element.tag != *tag) {
            return false;
        }
        if self.is_root && element.tag != "html" {
            return false;
        }
        if self.id.as_ref().is_some_and(|id| element.attr("id") != Some(id.as_str())) {
            return false;
        }
        self.classes.iter().all(|class| element.has_class(class))
            && self.attributes.iter().all(|attribute| attribute.matches(element))
    }

    fn specificity(&self) -> u32 {
        let ids = u32::from(self.id.is_some());
        let classes = self.classes.len() as u32 + self.attributes.len() as u32 + u32::from(self.is_root);
        ids * 10_000 + classes.min(99) * 100 + u32::from(self.tag.is_some())
    }
}

impl AttributeSelector {
    fn matches(&self, element: &Element) -> bool {
        let Some(value) = element.attr(&self.name) else { return false };
        let Some((test, wanted)) = &self.test else { return true };
        match test {
            AttributeTest::Equals => value == wanted,
            AttributeTest::Includes => value.split_whitespace().any(|word| word == wanted),
            AttributeTest::DashMatch => value == wanted || value.starts_with(&format!("{wanted}-")),
            AttributeTest::Prefix => !wanted.is_empty() && value.starts_with(wanted.as_str()),
            AttributeTest::Suffix => !wanted.is_empty() && value.ends_with(wanted.as_str()),
            AttributeTest::Substring => !wanted.is_empty() && value.contains(wanted.as_str()),
        }
    }
}

/// Reads a style sheet.
pub fn parse_stylesheet(css: &str) -> Stylesheet {
    let css = strip_comments(truncate_at_boundary(css, MAX_CSS_BYTES));
    let mut sheet = Stylesheet::default();
    let mut rest = css.as_str();
    loop {
        rest = rest.trim_start();
        if rest.is_empty() || sheet.rules.len() >= MAX_RULES {
            break;
        }
        if rest.starts_with('@') {
            rest = &rest[at_rule_end(rest)..];
            sheet.skipped += 1;
            continue;
        }
        let Some(open) = find_outside_quotes(rest, '{') else { break };
        let prelude = &rest[..open];
        let after_open = &rest[open + 1..];
        let close = block_end(after_open);
        let body = &after_open[..close];
        rest = after_open.get(close + 1..).unwrap_or("");
        let selectors: Vec<Selector> =
            split_top_level(prelude, ',').into_iter().filter_map(|piece| parse_selector(piece.trim())).collect();
        if selectors.is_empty() {
            sheet.skipped += 1;
            continue;
        }
        sheet.rules.push(Rule { selectors, declarations: parse_declarations(body) });
    }
    sheet
}

/// Reads the declarations of a block or a `style` attribute: `color: red; margin: 0 auto !important`.
pub fn parse_declarations(block: &str) -> Vec<Declaration> {
    let mut declarations = Vec::new();
    for piece in split_top_level(block, ';') {
        if declarations.len() >= MAX_DECLARATIONS {
            break;
        }
        let Some((name, value)) = piece.split_once(':') else { continue };
        let name = name.trim();
        let mut value = value.trim();
        let mut is_important = false;
        if let Some(without) = strip_important(value) {
            value = without;
            is_important = true;
        }
        if name.is_empty() || value.is_empty() || name.contains(char::is_whitespace) {
            continue;
        }
        let name = if name.starts_with("--") { name.to_owned() } else { name.to_ascii_lowercase() };
        declarations.push(Declaration { name, value: value.to_owned(), is_important });
    }
    declarations
}

fn strip_important(value: &str) -> Option<&str> {
    let lower = value.to_ascii_lowercase();
    let without_flag = lower.strip_suffix("important")?.trim_end();
    let without_bang = without_flag.strip_suffix('!')?;
    Some(value[..without_bang.len()].trim_end())
}

fn truncate_at_boundary(text: &str, max: usize) -> &str {
    if text.len() <= max {
        return text;
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// `/* … */` removed (an unterminated comment runs to the end).
fn strip_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        match rest[start + 2..].find("*/") {
            Some(end) => rest = &rest[start + 2 + end + 2..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

/// Where an at-rule ends: after its `;`, or after its block.
fn at_rule_end(text: &str) -> usize {
    let mut quote: Option<char> = None;
    let mut is_escaped = false;
    let mut parens = 0usize;
    for (index, character) in text.char_indices() {
        if is_escaped {
            is_escaped = false;
            continue;
        }
        match (quote, character) {
            (_, '\\') => is_escaped = true,
            (Some(open), found) if found == open => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(character),
            (None, '(') => parens += 1,
            (None, ')') => parens = parens.saturating_sub(1),
            (None, ';') if parens == 0 => return index + 1,
            (None, '{') if parens == 0 => return (index + 2 + block_end(&text[index + 1..])).min(text.len()),
            _ => {}
        }
    }
    text.len()
}

/// The byte index of `target` outside quotes, if any.
fn find_outside_quotes(text: &str, target: char) -> Option<usize> {
    let mut quote: Option<char> = None;
    let mut is_escaped = false;
    for (index, character) in text.char_indices() {
        if is_escaped {
            is_escaped = false;
            continue;
        }
        match (quote, character) {
            (_, '\\') => is_escaped = true,
            (Some(open), found) if found == open => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(character),
            (None, found) if found == target => return Some(index),
            _ => {}
        }
    }
    None
}

/// The index of the `}` that closes a block whose `{` was just before `text` (the length when it never closes).
fn block_end(text: &str) -> usize {
    let mut depth = 1usize;
    let mut quote: Option<char> = None;
    let mut is_escaped = false;
    for (index, character) in text.char_indices() {
        if is_escaped {
            is_escaped = false;
            continue;
        }
        match (quote, character) {
            (_, '\\') => is_escaped = true,
            (Some(open), found) if found == open => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(character),
            (None, '{') => depth += 1,
            (None, '}') => {
                depth -= 1;
                if depth == 0 {
                    return index;
                }
            }
            _ => {}
        }
    }
    text.len()
}

/// `text` cut at `separator`, outside parentheses, brackets and quotes.
pub fn split_top_level(text: &str, separator: char) -> Vec<&str> {
    let mut pieces = Vec::new();
    let mut depth = 0usize;
    let mut quote: Option<char> = None;
    let mut is_escaped = false;
    let mut start = 0;
    for (index, character) in text.char_indices() {
        if is_escaped {
            is_escaped = false;
            continue;
        }
        match (quote, character) {
            (_, '\\') => is_escaped = true,
            (Some(open), found) if found == open => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(character),
            (None, '(' | '[') => depth += 1,
            (None, ')' | ']') => depth = depth.saturating_sub(1),
            (None, found) if found == separator && depth == 0 => {
                pieces.push(&text[start..index]);
                start = index + character.len_utf8();
            }
            _ => {}
        }
    }
    pieces.push(&text[start..]);
    pieces
}

/// `text` cut at whitespace, outside parentheses and quotes.
pub fn split_words(text: &str) -> Vec<&str> {
    let mut words = Vec::new();
    let mut depth = 0usize;
    let mut quote: Option<char> = None;
    let mut start: Option<usize> = None;
    for (index, character) in text.char_indices() {
        let is_break = quote.is_none() && depth == 0 && character.is_whitespace();
        if is_break {
            if let Some(from) = start.take() {
                words.push(&text[from..index]);
            }
            continue;
        }
        if start.is_none() {
            start = Some(index);
        }
        match (quote, character) {
            (Some(open), found) if found == open => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(character),
            (None, '(') => depth += 1,
            (None, ')') => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    if let Some(from) = start {
        words.push(&text[from..]);
    }
    words
}

fn parse_selector(text: &str) -> Option<Selector> {
    let bytes = text.as_bytes();
    let mut index = 0;
    let mut compounds: Vec<Compound> = Vec::new();
    let mut combinators: Vec<Combinator> = Vec::new();
    let mut pending: Option<Combinator> = None;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte.is_ascii_whitespace() {
            index += 1;
            if !compounds.is_empty() && pending.is_none() {
                pending = Some(Combinator::Descendant);
            }
            continue;
        }
        if byte == b'>' {
            index += 1;
            pending = Some(Combinator::Child);
            continue;
        }
        if byte == b'+' || byte == b'~' {
            return None;
        }
        if !compounds.is_empty() {
            combinators.push(pending.take().unwrap_or(Combinator::Descendant));
        }
        let (compound, next) = parse_compound(text, index)?;
        compounds.push(compound);
        index = next;
        pending = None;
    }
    if compounds.is_empty() || pending == Some(Combinator::Child) {
        return None;
    }
    let specificity = compounds.iter().map(Compound::specificity).sum();
    Some(Selector { compounds, combinators, specificity })
}

fn parse_compound(text: &str, start: usize) -> Option<(Compound, usize)> {
    let bytes = text.as_bytes();
    let mut index = start;
    let mut compound = Compound::default();
    while index < bytes.len() {
        match bytes[index] {
            b'*' => index += 1,
            b'.' => {
                let (name, next) = identifier(text, index + 1);
                if name.is_empty() {
                    return None;
                }
                compound.classes.push(name);
                index = next;
            }
            b'#' => {
                let (name, next) = identifier(text, index + 1);
                if name.is_empty() {
                    return None;
                }
                compound.id = Some(name);
                index = next;
            }
            b'[' => {
                let close = text[index..].find(']')? + index;
                compound.attributes.push(parse_attribute(&text[index + 1..close])?);
                index = close + 1;
            }
            b':' => {
                let (name, next) = identifier(text, index + 1);
                if name != "root" {
                    return None;
                }
                compound.is_root = true;
                index = next;
            }
            byte if byte.is_ascii_whitespace() || matches!(byte, b'>' | b'+' | b'~') => break,
            byte if is_identifier_byte(byte) => {
                let (name, next) = identifier(text, index);
                compound.tag = Some(name.to_ascii_lowercase());
                index = next;
            }
            _ => return None,
        }
    }
    Some((compound, index))
}

fn is_identifier_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_' || byte >= 0x80
}

fn identifier(text: &str, start: usize) -> (String, usize) {
    let bytes = text.as_bytes();
    let mut end = start;
    while end < bytes.len() && is_identifier_byte(bytes[end]) {
        end += 1;
    }
    (text[start..end].to_owned(), end)
}

fn parse_attribute(inner: &str) -> Option<AttributeSelector> {
    let Some((left, value)) = inner.split_once('=') else {
        let name = inner.trim();
        if name.is_empty() {
            return None;
        }
        return Some(AttributeSelector { name: name.to_ascii_lowercase(), test: None });
    };
    let (name, test) = match left.chars().last() {
        Some('~') => (&left[..left.len() - 1], AttributeTest::Includes),
        Some('|') => (&left[..left.len() - 1], AttributeTest::DashMatch),
        Some('^') => (&left[..left.len() - 1], AttributeTest::Prefix),
        Some('$') => (&left[..left.len() - 1], AttributeTest::Suffix),
        Some('*') => (&left[..left.len() - 1], AttributeTest::Substring),
        _ => (left, AttributeTest::Equals),
    };
    let name = name.trim();
    let value = value.trim();
    let value = value
        .strip_suffix(" i")
        .or_else(|| value.strip_suffix(" s"))
        .unwrap_or(value)
        .trim()
        .trim_matches(|character| character == '"' || character == '\'');
    if name.is_empty() {
        return None;
    }
    Some(AttributeSelector { name: name.to_ascii_lowercase(), test: Some((test, value.to_owned())) })
}

#[cfg(test)]
mod tests {
    use super::super::html;
    use super::*;

    fn matching(selector: &str, markup: &str, target: &str) -> bool {
        let document = html::parse(markup);
        let found = parse_stylesheet(&format!("{selector} {{ color: red }}"));
        let Some(rule) = found.rules.first() else { return false };
        let mut chain: Vec<&Element> = Vec::new();
        let mut result = false;
        walk(&document.root, &mut chain, &mut |element, ancestors| {
            if element.attr("id") == Some(target) {
                result = rule.selectors.iter().any(|selector| selector.matches(element, ancestors));
            }
        });
        result
    }

    fn walk<'a>(
        element: &'a Element,
        chain: &mut Vec<&'a Element>,
        visit: &mut impl FnMut(&'a Element, &[&'a Element]),
    ) {
        visit(element, chain);
        chain.push(element);
        for child in element.child_elements() {
            walk(child, chain, visit);
        }
        chain.pop();
    }

    #[test]
    fn rules_and_declarations_are_read_with_importance_and_custom_properties() {
        let sheet = parse_stylesheet(
            "/* c */ :root { --Brand: #f25b02; } a.btn, #x > b { color: red; margin: 0 auto !important; background: url(data:image/png;base64,AA==) }",
        );
        assert_eq!(sheet.rules.len(), 2);
        assert_eq!(sheet.rules[0].declarations[0].name, "--Brand");
        let second = &sheet.rules[1];
        assert_eq!(second.selectors.len(), 2);
        assert_eq!(second.declarations.len(), 3);
        assert!(second.declarations[1].is_important);
        assert_eq!(second.declarations[1].value, "0 auto");
        assert!(second.declarations[2].value.contains("base64,AA=="), "the `;` inside url() does not cut the value");
    }

    #[test]
    fn at_rules_and_unsupported_selectors_are_skipped_not_errors() {
        let sheet = parse_stylesheet(
            "@import url(x.css); @media (min-width: 1px) { a { color: red } } @font-face { font-family: X } a:hover { color: red } b + i { color: red } p { margin: 0 }",
        );
        assert_eq!(sheet.rules.len(), 1);
        assert_eq!(sheet.skipped, 5);
    }

    #[test]
    fn selectors_match_by_tag_class_id_attribute_and_combinator() {
        let page = "<div id=a class='card big'><p id=b><span id=c data-x='yes'>t</span></p></div><i id=d>x</i>";
        assert!(matching("span", page, "c"));
        assert!(matching(".card span", page, "c"));
        assert!(matching("div > p", page, "b"));
        assert!(!matching("div > span", page, "c"), "a child combinator needs the parent");
        assert!(matching("div span", page, "c"));
        assert!(matching("[data-x=yes]", page, "c"));
        assert!(matching("[data-x^='ye']", page, "c"));
        assert!(!matching(".missing", page, "a"));
        assert!(matching(".card.big#a", page, "a"));
        assert!(matching("*", page, "d"));
    }

    #[test]
    fn specificity_orders_ids_over_classes_over_tags() {
        let sheet = parse_stylesheet("p { } .a { } #i { } p.a { } div p { }");
        let specificity: Vec<u32> = sheet.rules.iter().map(|rule| rule.selectors[0].specificity).collect();
        assert!(specificity[0] < specificity[1] && specificity[1] < specificity[2]);
        assert_eq!(specificity[3], 101);
        assert_eq!(specificity[4], 2);
    }

    #[test]
    fn hostile_css_stays_bounded() {
        for hostile in ["{", "}", "a {", "a { b: ", "@", "@media {{{", "a { b: url(\"", ":::: { }", "[", "a[ { }"] {
            let _ = parse_stylesheet(hostile);
            let _ = parse_declarations(hostile);
        }
        let many = "a{color:red}".repeat(MAX_RULES + 100);
        assert_eq!(parse_stylesheet(&many).rules.len(), MAX_RULES);
        assert_eq!(split_words("a b(c d) \"e f\" g"), vec!["a", "b(c d)", "\"e f\"", "g"]);
    }
}

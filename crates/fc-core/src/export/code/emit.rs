//! Writes the intermediate tree of `code.rs` as text: the stylesheet (fonts, tokens, one rule per element), the
//! page that links it, and the Tailwind page (the same elements with utility classes; values Tailwind has no
//! utility for become arbitrary properties such as `[grid-column:span_3]`).

use super::{Body, Element, FontFile, Tag};
use crate::variables::{Palette, VariableKind, VariableValue};
use std::fmt::Write;

/// Tailwind's browser build, so `tailwind.html` opens as it is.
const TAILWIND_SCRIPT: &str = "https://cdn.tailwindcss.com";

pub(super) struct Page<'a> {
    pub title: &'a str,
    pub root: &'a Element,
    pub palette: &'a Palette,
    pub fonts: &'a [FontFile],
}

/// A variable's name as a CSS custom property name (without `--`): letters, digits, `-` and `_`.
pub(super) fn variable_name(name: &str) -> String {
    let is_kept = |character: char| character.is_ascii_alphanumeric() || character == '_';
    name.chars().map(|character| if is_kept(character) { character } else { '-' }).collect()
}

/// `@font-face` rules, the tokens and the base rules every page needs.
fn preamble(page: &Page<'_>) -> String {
    let mut css = String::from("/* Exported from Frankencanvas Design. */\n");
    for font in page.fonts {
        let _ = writeln!(
            css,
            "@font-face {{ font-family: \"{}\"; font-weight: {}; src: url(\"fonts/{}\") format(\"truetype\"); }}",
            font.family, font.weight, font.file_name
        );
    }
    let mut variables: Vec<_> = page.palette.variables.values().collect();
    variables.sort_by(|a, b| a.name.cmp(&b.name));
    for (index, mode) in page.palette.modes.iter().enumerate() {
        let selector = if index == 0 { ":root".to_owned() } else { format!("[data-mode=\"{}\"]", attribute(mode)) };
        let mut rules = String::new();
        for variable in &variables {
            // The first mode fills in for every variable; the others only override what differs.
            let first = page.palette.modes.first().and_then(|first| variable.value_in(first, &page.palette.modes));
            let value = if index == 0 { first } else { variable.values.get(mode).filter(|value| Some(*value) != first) };
            let Some(value) = value.and_then(|value| css_value(variable.kind, value)) else { continue };
            let _ = writeln!(rules, "  --{}: {value};", variable_name(&variable.name));
        }
        if !rules.is_empty() {
            let _ = writeln!(css, "{selector} {{\n{rules}}}");
        }
    }
    css.push_str("*, *::before, *::after { box-sizing: border-box; }\nbody { margin: 0; }\n");
    css
}

fn css_value(kind: VariableKind, value: &VariableValue) -> Option<String> {
    match (kind, value) {
        (VariableKind::Color, VariableValue::Text(text)) => {
            let color = crate::color::Color16::from_hex(text)?;
            Some(color.to_hex())
        }
        (VariableKind::Number, value) => {
            crate::variables::number_of(value).map(|number| format!("{}px", super::number(number)))
        }
        _ => None,
    }
}

/// The stylesheet: the preamble, then one rule per element in tree order.
pub(super) fn stylesheet(page: &Page<'_>) -> String {
    let mut css = preamble(page);
    write_rules(&mut css, page.root);
    css
}

fn write_rules(css: &mut String, element: &Element) {
    if !element.styles.is_empty() {
        let _ = writeln!(css, ".{} {{", element.class);
        for (property, value) in &element.styles {
            let _ = writeln!(css, "  {property}: {value};");
        }
        css.push_str("}\n");
    }
    if let Body::Children(children) = &element.body {
        for child in children {
            write_rules(css, child);
        }
    }
}

/// The page that links `styles.css`.
pub(super) fn html_page(page: &Page<'_>) -> String {
    let mut html = head(page.title);
    html.push_str("  <link rel=\"stylesheet\" href=\"styles.css\">\n</head>\n<body>\n");
    write_element(&mut html, page.root, 1, &|element| element.class.clone());
    html.push_str("</body>\n</html>\n");
    html
}

/// The page with Tailwind classes.
pub(super) fn tailwind_page(page: &Page<'_>) -> String {
    let mut html = head(page.title);
    let _ = writeln!(html, "  <script src=\"{TAILWIND_SCRIPT}\"></script>");
    let _ = writeln!(html, "  <style>\n{}  </style>\n</head>\n<body>", preamble(page));
    write_element(&mut html, page.root, 1, &|element| {
        element.styles.iter().map(|(property, value)| utility(property, value)).collect::<Vec<_>>().join(" ")
    });
    html.push_str("</body>\n</html>\n");
    html
}

fn head(title: &str) -> String {
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n  <meta charset=\"utf-8\">\n  <title>{}</title>\n",
        text(title)
    )
}

fn write_element(html: &mut String, element: &Element, depth: usize, classes: &dyn Fn(&Element) -> String) {
    let indent = "  ".repeat(depth);
    let mut attributes = format!(" class=\"{}\"", attribute(&classes(element)));
    for (name, value) in &element.attributes {
        let _ = write!(attributes, " {name}=\"{}\"", attribute(value));
    }
    match (&element.tag, &element.body) {
        (Tag::Svg, Body::Markup(markup)) => {
            // The markup carries the element's own class; Tailwind pages put the utilities on a wrapper.
            let wrapped = markup.replacen(&format!("class=\"{}\"", element.class), &attributes[1..], 1);
            let _ = writeln!(html, "{indent}{wrapped}");
        }
        (Tag::Img, _) => {
            let _ = writeln!(html, "{indent}<img{attributes}>");
        }
        (tag, Body::Text(words)) => {
            let name = tag_name(*tag);
            let _ = writeln!(html, "{indent}<{name}{attributes}>{}</{name}>", text(words));
        }
        (tag, Body::Children(children)) => {
            let name = tag_name(*tag);
            let _ = writeln!(html, "{indent}<{name}{attributes}>");
            for child in children {
                write_element(html, child, depth + 1, classes);
            }
            let _ = writeln!(html, "{indent}</{name}>");
        }
        (tag, Body::Markup(_) | Body::Empty) => {
            let name = tag_name(*tag);
            let _ = writeln!(html, "{indent}<{name}{attributes}></{name}>");
        }
    }
}

fn tag_name(tag: Tag) -> &'static str {
    match tag {
        Tag::Div | Tag::Svg | Tag::Img => "div",
        Tag::P => "p",
    }
}

fn text(words: &str) -> String {
    words.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn attribute(value: &str) -> String {
    text(value).replace('"', "&quot;")
}

/// One CSS declaration as a Tailwind class: the common utilities by name, the rest as arbitrary values.
fn utility(property: &str, value: &str) -> String {
    let named = match (property, value) {
        ("display", "flex") => Some("flex"),
        ("display", "grid") => Some("grid"),
        ("display", "block") => Some("block"),
        ("flex-direction", "row") => Some("flex-row"),
        ("flex-direction", "column") => Some("flex-col"),
        ("flex-wrap", "wrap") => Some("flex-wrap"),
        ("flex-shrink", "0") => Some("shrink-0"),
        ("position", "relative") => Some("relative"),
        ("position", "absolute") => Some("absolute"),
        ("overflow", "hidden") => Some("overflow-hidden"),
        ("align-items", "center") => Some("items-center"),
        ("align-items", "flex-start" | "start") => Some("items-start"),
        ("align-items", "flex-end") => Some("items-end"),
        ("justify-content", "space-between") => Some("justify-between"),
        ("justify-content", "center") => Some("justify-center"),
        ("justify-content", "flex-start") => Some("justify-start"),
        ("justify-content", "flex-end") => Some("justify-end"),
        ("justify-items", "start") => Some("justify-items-start"),
        ("align-self", "stretch") => Some("self-stretch"),
        ("white-space", "pre") => Some("whitespace-pre"),
        ("white-space", "pre-wrap") => Some("whitespace-pre-wrap"),
        ("text-align", "center") => Some("text-center"),
        ("text-align", "right") => Some("text-right"),
        ("text-align", "justify") => Some("text-justify"),
        ("margin", "0") => Some("m-0"),
        ("object-fit", "cover") => Some("object-cover"),
        ("font-style", "italic") => Some("italic"),
        ("text-transform", "uppercase") => Some("uppercase"),
        _ => None,
    };
    if let Some(named) = named {
        return named.to_owned();
    }
    let value = value.replace(' ', "_");
    let prefix = match property {
        "width" => "w",
        "height" => "h",
        "min-width" => "min-w",
        "max-width" => "max-w",
        "min-height" => "min-h",
        "max-height" => "max-h",
        "gap" => "gap",
        "column-gap" => "gap-x",
        "row-gap" => "gap-y",
        "padding" => "p",
        "left" => "left",
        "top" => "top",
        "background" => "bg",
        "border-radius" => "rounded",
        "font-weight" => "font",
        "line-height" => "leading",
        "letter-spacing" => "tracking",
        "opacity" => "opacity",
        "color" => return format!("text-[color:{value}]"),
        "font-size" => return format!("text-[length:{value}]"),
        _ => return format!("[{property}:{value}]"),
    };
    format!("{prefix}-[{value}]")
}

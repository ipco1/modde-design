//! A picture of a Draft board for agents that see (DR16.4.5, DR16.7): an SVG of where everything is, so an agent
//! can check a mood board it built or compare a board with a screenshot. It is a sketch, not the app's drawing:
//!
//! - images and GIFs are their pictures (the caller hands in a small copy of each, see [`picture`]);
//! - notes, text labels, walls, scenes and pages are boxes with their first words;
//! - every other card is a box with its kind and name;
//! - rectangles and ellipses keep their fill; links are straight grey lines between their ends, behind the cards.
//!
//! Hidden items are left out, as on the board. Rotation is ignored (boxes are drawn upright). For the exact look of
//! design shapes, `export::svg` draws them in full.

use crate::assets::{AssetId, MediaKind};
use crate::math::{Aabb, V2, v2};
use crate::model::{Document, Id, Item, ItemKind, Rgba};
use crate::richtext;
use std::collections::HashSet;
use std::fmt::Write;

/// Space around the content in the picture (world units).
const MARGIN: f32 = 24.0;
/// Size of the words written on a card (world units).
const CARD_TEXT_SIZE: f32 = 14.0;
/// Lines of words a card shows at most.
const MAX_CARD_LINES: usize = 8;
/// About how wide one character of the card font is, as a share of its size, to wrap lines without measuring.
// ponytail: 0.55 fits Inter's average letter; the sketch doesn't need exact wrapping.
const CHARACTER_WIDTH: f32 = 0.55;
/// Inner padding of a card's words (world units).
const CARD_PADDING: f32 = 8.0;

// Sketch colours, as on the app's light theme. ponytail: picked for the sketch, not tokens of `theme.rs`.
const BACKGROUND: &str = "#FFFFFF";
const CARD_FILL: &str = "#FFFFFF";
const CARD_STROKE: &str = "#D4D4D8";
const WALL_FILL: &str = "#F4F4F5";
const OTHER_FILL: &str = "#FAFAFA";
const TEXT_COLOR: &str = "#18181B";
const MUTED_TEXT: &str = "#52525B";
const LINK_COLOR: &str = "#71717A";
const MISSING_FILL: &str = "#E4E4E7";
const VIDEO_FILL: &str = "#3F3F46";

/// An SVG picture of a board and where it sits in world units.
#[derive(Clone, Debug, PartialEq)]
pub struct BoardPicture {
    pub svg: String,
    /// The picture's size (world units, margin included).
    pub size: V2,
    /// The world point at the picture's top-left corner.
    pub origin: V2,
    /// Images whose small copy wasn't given (their file is missing or unreadable): drawn as grey boxes.
    pub missing_images: Vec<Id>,
}

/// A picture of `items` (and the cards in their walls), or of every item of `doc` when `items` is `None`.
/// `picture(asset, item_size)` gives a `data:` URI of a small copy of an image file, sized for an item of
/// `item_size` world units, or `None` when the file can't be read. `None` when there is nothing to draw.
pub fn board_picture(
    doc: &Document,
    items: Option<&[Id]>,
    picture: &mut dyn FnMut(&AssetId, V2) -> Option<String>,
) -> Option<BoardPicture> {
    let drawn = drawn_items(doc, items);
    let bounds = drawn
        .iter()
        .map(|item| item.transform.aabb())
        .reduce(|all, next| Aabb { min: all.min.min(next.min), max: all.max.max(next.max) })?;
    let origin = bounds.min - v2(MARGIN, MARGIN);
    let size = bounds.max - bounds.min + v2(MARGIN * 2.0, MARGIN * 2.0);
    let mut svg = String::new();
    let _ = write!(
        svg,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="{x} {y} {w} {h}">"#,
        x = number(origin.x),
        y = number(origin.y),
        w = number(size.x),
        h = number(size.y),
    );
    let _ = write!(
        svg,
        r#"<rect x="{}" y="{}" width="{}" height="{}" fill="{BACKGROUND}"/>"#,
        number(origin.x),
        number(origin.y),
        number(size.x),
        number(size.y)
    );
    let ids: HashSet<Id> = drawn.iter().map(|item| item.id).collect();
    // Links go behind the cards, so a line from centre to centre shows only between them.
    draw_links(&mut svg, doc, &ids);
    let mut missing_images = Vec::new();
    for item in &drawn {
        if !draw_item(&mut svg, item, picture) {
            missing_images.push(item.id);
        }
    }
    svg.push_str("</svg>");
    Some(BoardPicture { svg, size, origin, missing_images })
}

/// The visible items to draw, in board order (back to front): the named ones and the cards in their walls.
fn drawn_items<'a>(doc: &'a Document, items: Option<&[Id]>) -> Vec<&'a Item> {
    let wanted: Option<HashSet<Id>> = items.map(|ids| ids.iter().copied().collect());
    let is_wanted = |item: &Item| match &wanted {
        None => true,
        Some(set) => set.contains(&item.id) || item.parent.is_some_and(|wall| set.contains(&wall)),
    };
    // A hidden frame hides what is inside it, as a hidden linked copy of another page's component hides its parts.
    let hidden_content = crate::kinds::frame::hidden_content(doc);
    doc.items.iter().filter(|item| {
        !item.is_hidden && !hidden_content.contains(&item.id) && is_wanted(item)
            && !matches!(&item.kind, ItemKind::Frame(frame) if !frame.role.is_artboard())
    }).collect()
}

/// Draws one item. Returns `false` for an image whose picture wasn't given.
fn draw_item(svg: &mut String, item: &Item, picture: &mut dyn FnMut(&AssetId, V2) -> Option<String>) -> bool {
    let bounds = item.transform.aabb();
    match &item.kind {
        ItemKind::Media { asset, media: MediaKind::Image | MediaKind::Gif } => match picture(asset, bounds.max - bounds.min) {
            Some(uri) => {
                let _ = write!(
                    svg,
                    r#"<image x="{}" y="{}" width="{}" height="{}" preserveAspectRatio="xMidYMid slice" href="{}"/>"#,
                    number(bounds.min.x),
                    number(bounds.min.y),
                    number(bounds.max.x - bounds.min.x),
                    number(bounds.max.y - bounds.min.y),
                    escape(&uri)
                );
                true
            }
            None => {
                card(svg, bounds, MISSING_FILL, CARD_STROKE, &[], "Image (file missing)");
                false
            }
        },
        ItemKind::Media { media: MediaKind::Video, .. } => {
            card(svg, bounds, VIDEO_FILL, VIDEO_FILL, &[], "");
            words(svg, bounds, &[format!("Video {}", item.name).trim().to_owned()], "#FFFFFF");
            true
        }
        ItemKind::Note { text } => {
            card(svg, bounds, CARD_FILL, CARD_STROKE, &wrapped(&richtext::plain_text(text), bounds), "");
            true
        }
        ItemKind::Text { text, font_size } => {
            let line = richtext::plain_text(text);
            let first = line.lines().next().unwrap_or_default();
            let _ = write!(
                svg,
                r#"<text x="{}" y="{}" font-family="Inter, sans-serif" font-size="{}" fill="{TEXT_COLOR}">{}</text>"#,
                number(bounds.min.x),
                number(bounds.min.y + font_size),
                number(*font_size),
                escape(first)
            );
            true
        }
        ItemKind::Wall { title } => {
            card(svg, bounds, WALL_FILL, CARD_STROKE, std::slice::from_ref(title), "");
            true
        }
        ItemKind::Rect { radius } => {
            let _ = write!(
                svg,
                r#"<rect x="{}" y="{}" width="{}" height="{}" rx="{}" fill="{}"/>"#,
                number(bounds.min.x),
                number(bounds.min.y),
                number(bounds.max.x - bounds.min.x),
                number(bounds.max.y - bounds.min.y),
                number(*radius),
                color(item.style.fill)
            );
            true
        }
        ItemKind::Ellipse => {
            let center = (bounds.min + bounds.max) * 0.5;
            let radius = (bounds.max - bounds.min) * 0.5;
            let _ = write!(
                svg,
                r#"<ellipse cx="{}" cy="{}" rx="{}" ry="{}" fill="{}"/>"#,
                number(center.x),
                number(center.y),
                number(radius.x),
                number(radius.y),
                color(item.style.fill)
            );
            true
        }
        ItemKind::Scene { title, body } => {
            let mut lines = vec![title.clone()];
            lines.extend(wrapped(&richtext::plain_text(body), bounds));
            card(svg, bounds, CARD_FILL, CARD_STROKE, &lines, "Scene");
            true
        }
        ItemKind::Page(page) => {
            let mut lines = vec![page.title.clone()];
            lines.extend(wrapped(&richtext::plain_text(&page.content), bounds));
            card(svg, bounds, CARD_FILL, CARD_STROKE, &lines, "Page");
            true
        }
        other => {
            let name = if item.name.is_empty() { String::new() } else { item.name.clone() };
            card(svg, bounds, OTHER_FILL, CARD_STROKE, &[name], other.label());
            true
        }
    }
}

/// A box with a thin border, an optional kind tag in small grey letters, then `lines`.
fn card(svg: &mut String, bounds: Aabb, fill: &str, stroke: &str, lines: &[String], tag: &str) {
    let _ = write!(
        svg,
        r#"<rect x="{}" y="{}" width="{}" height="{}" rx="4" fill="{fill}" stroke="{stroke}" stroke-width="1"/>"#,
        number(bounds.min.x),
        number(bounds.min.y),
        number(bounds.max.x - bounds.min.x),
        number(bounds.max.y - bounds.min.y),
    );
    let mut all = Vec::new();
    if !tag.is_empty() {
        all.push(tag.to_owned());
    }
    all.extend(lines.iter().filter(|line| !line.trim().is_empty()).cloned());
    let color = if tag.is_empty() { TEXT_COLOR } else { MUTED_TEXT };
    words(svg, bounds, &all, color);
}

/// Up to [`MAX_CARD_LINES`] lines of words inside `bounds`, one `<tspan>` each, cut at the box's bottom edge.
fn words(svg: &mut String, bounds: Aabb, lines: &[String], fill: &str) {
    let line_height = CARD_TEXT_SIZE * 1.3;
    let fitting = ((bounds.max.y - bounds.min.y - CARD_PADDING) / line_height).floor().max(0.0) as usize;
    let count = lines.len().min(MAX_CARD_LINES).min(fitting);
    if count == 0 {
        return;
    }
    let x = number(bounds.min.x + CARD_PADDING);
    let _ = write!(svg, r#"<text font-family="Inter, sans-serif" font-size="{}" fill="{fill}">"#, number(CARD_TEXT_SIZE));
    for (index, line) in lines.iter().take(count).enumerate() {
        let y = bounds.min.y + CARD_PADDING + CARD_TEXT_SIZE + line_height * index as f32;
        let _ = write!(svg, r#"<tspan x="{x}" y="{}">{}</tspan>"#, number(y), escape(line));
    }
    svg.push_str("</text>");
}

/// `text` wrapped to the width of `bounds` by an average character width, at most [`MAX_CARD_LINES`] lines.
fn wrapped(text: &str, bounds: Aabb) -> Vec<String> {
    let usable = (bounds.max.x - bounds.min.x - CARD_PADDING * 2.0).max(CARD_TEXT_SIZE);
    let per_line = ((usable / (CARD_TEXT_SIZE * CHARACTER_WIDTH)).floor() as usize).max(4);
    let mut lines = Vec::new();
    for paragraph in text.lines() {
        let mut current = String::new();
        for word in paragraph.split_whitespace() {
            let extra = if current.is_empty() { 0 } else { 1 };
            if !current.is_empty() && current.chars().count() + extra + word.chars().count() > per_line {
                lines.push(std::mem::take(&mut current));
            }
            if !current.is_empty() {
                current.push(' ');
            }
            current.push_str(word);
        }
        lines.push(current);
        if lines.len() >= MAX_CARD_LINES {
            break;
        }
    }
    lines.truncate(MAX_CARD_LINES);
    lines
}

/// Straight grey lines for the links whose ends are drawn items or free points.
fn draw_links(svg: &mut String, doc: &Document, ids: &HashSet<Id>) {
    for link in &doc.links {
        let Some(from) = end_point(doc, &link.from, ids) else { continue };
        let Some(to) = end_point(doc, &link.to, ids) else { continue };
        let _ = write!(
            svg,
            r#"<line x1="{}" y1="{}" x2="{}" y2="{}" stroke="{LINK_COLOR}" stroke-width="2"/>"#,
            number(from.x),
            number(from.y),
            number(to.x),
            number(to.y)
        );
    }
}

/// Where a link end is drawn: the centre of its item when that item is drawn, or its free point.
fn end_point(doc: &Document, end: &crate::link::Endpoint, ids: &HashSet<Id>) -> Option<V2> {
    match end {
        crate::link::Endpoint::Point { point } => Some(*point),
        crate::link::Endpoint::Item { item, .. } => {
            if !ids.contains(item) {
                return None;
            }
            doc.item(*item).map(|found| found.transform.pos)
        }
    }
}

fn color(fill: Rgba) -> String {
    let [red, green, blue, alpha] = fill.0;
    format!("rgba({red},{green},{blue},{})", number(f32::from(alpha) / 255.0))
}

fn number(value: f32) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    if rounded == 0.0 || !rounded.is_finite() {
        return "0".into();
    }
    let text = format!("{rounded:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// Text safe inside an element or a double-quoted attribute.
fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            other if other.is_control() && other != '\t' => {}
            other => escaped.push(other),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc_with(kinds: Vec<(ItemKind, V2, V2)>) -> (Document, Vec<Id>) {
        let mut doc = Document::default();
        let ids = kinds.into_iter().map(|(kind, pos, size)| doc.add_item(kind, pos, size)).collect();
        (doc, ids)
    }

    #[test]
    fn notes_images_and_links_are_drawn_and_the_view_fits_them_with_a_margin() {
        let note = ItemKind::Note { text: "**Fog** on the moor".into() };
        let image = ItemKind::Media { asset: "abc.png".into(), media: MediaKind::Image };
        let (mut doc, ids) = doc_with(vec![(note, v2(0.0, 0.0), v2(200.0, 100.0)), (image, v2(300.0, 0.0), v2(100.0, 100.0))]);
        doc.add_link(ids[0], ids[1]);
        let mut asked = Vec::new();
        let mut picture = |asset: &AssetId, size: V2| {
            asked.push((asset.clone(), size));
            Some("data:image/png;base64,AAAA".to_owned())
        };
        let drawn = board_picture(&doc, None, &mut picture).unwrap();
        assert_eq!(asked, vec![("abc.png".to_owned(), v2(100.0, 100.0))]);
        assert_eq!(drawn.origin, v2(-100.0 - MARGIN, -50.0 - MARGIN));
        assert_eq!(drawn.size, v2(450.0 + MARGIN * 2.0, 100.0 + MARGIN * 2.0));
        assert!(drawn.svg.contains("Fog on the moor"), "markup is dropped: {}", drawn.svg);
        assert!(drawn.svg.contains("<image") && drawn.svg.contains("<line"), "{}", drawn.svg);
        assert!(drawn.missing_images.is_empty());
    }

    #[test]
    fn a_missing_image_is_a_grey_box_and_is_reported() {
        let image = ItemKind::Media { asset: "gone.png".into(), media: MediaKind::Image };
        let (doc, ids) = doc_with(vec![(image, V2::ZERO, v2(100.0, 100.0))]);
        let drawn = board_picture(&doc, None, &mut |_, _| None).unwrap();
        assert_eq!(drawn.missing_images, ids);
        assert!(drawn.svg.contains("file missing"));
    }

    #[test]
    fn only_the_named_items_and_their_walls_cards_are_drawn() {
        let (mut doc, ids) = doc_with(vec![
            (ItemKind::Wall { title: "Mood".into() }, V2::ZERO, v2(200.0, 300.0)),
            (ItemKind::Note { text: "inside".into() }, V2::ZERO, v2(180.0, 60.0)),
            (ItemKind::Note { text: "far away".into() }, v2(5000.0, 0.0), v2(100.0, 60.0)),
        ]);
        doc.item_mut(ids[1]).unwrap().parent = Some(ids[0]);
        let drawn = board_picture(&doc, Some(&ids[..1]), &mut |_, _| None).unwrap();
        assert!(drawn.svg.contains("inside") && !drawn.svg.contains("far away"), "{}", drawn.svg);
        assert!(drawn.size.x < 1000.0);
    }

    #[test]
    fn an_empty_board_has_no_picture_and_text_is_escaped() {
        assert!(board_picture(&Document::default(), None, &mut |_, _| None).is_none());
        let (doc, _) = doc_with(vec![(ItemKind::Note { text: "<b> & \"q\"".into() }, V2::ZERO, v2(200.0, 100.0))]);
        let drawn = board_picture(&doc, None, &mut |_, _| None).unwrap();
        assert!(drawn.svg.contains("&lt;b&gt; &amp; &quot;q&quot;"), "{}", drawn.svg);
    }

    #[test]
    fn long_text_wraps_to_the_card_width() {
        let lines = wrapped("one two three four five six seven", Aabb { min: V2::ZERO, max: v2(80.0, 200.0) });
        assert!(lines.len() > 1 && lines.iter().all(|line| line.chars().count() <= 10), "{lines:?}");
    }
}

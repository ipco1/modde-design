//! Editing one span's font size, weight, family, letter spacing and link address in a Markdown source (E3.3, E12.1,
//! E9.3): pure functions on (text, selection) → (text, selection), like [`super::edit`], so the text toolbar and
//! its link popover are tested without a UI.
//!
//! A size, weight, family or spacing is an attribute of a `[text]{size=24 weight=700}` span. Setting one on text
//! that already is exactly such a span rewrites that span's attribute list instead of nesting a second bracket, so
//! picking sizes one after the other keeps the source short.

use super::edit::{Edited, Selection, apply_edits, replace, trim_range};
use super::inline::{self, RunRole, attribute_words};
use super::lines::lines;
use super::serialize::escape_url;
use super::tree::{
    MAX_SPAN_FONT_SIZE, MAX_SPAN_FONT_WEIGHT, MAX_SPAN_LETTER_SPACING, MIN_SPAN_FONT_SIZE, MIN_SPAN_FONT_WEIGHT,
    MIN_SPAN_LETTER_SPACING, SpanStyle, clean_span_family,
};
use std::ops::Range;

/// The two font settings a span can carry besides marks and colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontAttribute {
    /// World units.
    Size,
    /// CSS weight, 100 to 900.
    Weight,
}

impl FontAttribute {
    fn key(self) -> &'static str {
        match self {
            FontAttribute::Size => "size",
            FontAttribute::Weight => "weight",
        }
    }

    /// `value` kept inside the range the dialect reads back.
    pub fn clamp(self, value: u16) -> u16 {
        match self {
            FontAttribute::Size => value.clamp(MIN_SPAN_FONT_SIZE, MAX_SPAN_FONT_SIZE),
            FontAttribute::Weight => value.clamp(MIN_SPAN_FONT_WEIGHT, MAX_SPAN_FONT_WEIGHT),
        }
    }
}

/// Sets (`Some`) or clears (`None`) the size or weight of the selected text: `[text]{size=24}`, one span per line
/// when the selection covers several. With a caret inside a word, the word; with a caret elsewhere nothing changes
/// (an empty span would show as `[]{…}`). Clearing text that no span of its own sets leaves it as it is. Never
/// changes what shows (`edit::keep_visible`).
pub fn set_font(text: &str, selection: Selection, attribute: FontAttribute, value: Option<u16>) -> Edited {
    let value = value.map(|value| attribute.clamp(value).to_string());
    set_attribute(text, selection, attribute.key(), value)
}

/// Sets (`Some`) or clears (`None`) the font family of the selected text: `[text]{family="Open Sans"}`, like
/// [`set_font`]. A name the attribute can't carry (see [`clean_span_family`]) changes nothing.
pub fn set_font_family(text: &str, selection: Selection, family: Option<&str>) -> Edited {
    let value = match family {
        Some(name) => match clean_span_family(name) {
            Some(clean) => Some(format!("\"{clean}\"")),
            None => return Edited { text: text.to_owned(), selection },
        },
        None => None,
    };
    set_attribute(text, selection, "family", value)
}

/// Sets (`Some`) or clears (`None`) the letter spacing of the selected text, in percent of its size:
/// `[text]{spacing=12}`, like [`set_font`]. Values are kept inside the range the dialect reads back.
pub fn set_letter_spacing(text: &str, selection: Selection, percent: Option<i16>) -> Edited {
    let value = percent.map(|percent| percent.clamp(MIN_SPAN_LETTER_SPACING, MAX_SPAN_LETTER_SPACING).to_string());
    set_attribute(text, selection, "spacing", value)
}

/// The shared edit behind the setters above: `key=value` on the selected text (`value` already written, quotes
/// included), or the key removed when `value` is `None`.
/// Sets or clears `key` on the selected text (`[text]{key=value}`). With a caret inside a word, the word; with a
/// caret elsewhere nothing changes (an empty span would show as `[]{…}`). Never changes what shows
/// (`edit::keep_visible`, owner 2026-12-03: no Markdown in sight).
fn set_attribute(text: &str, selection: Selection, key: &str, value: Option<String>) -> Edited {
    let edited = set_attribute_unchecked(text, selection, key, value);
    super::edit::keep_visible(text, selection, edited)
}

fn set_attribute_unchecked(text: &str, selection: Selection, key: &str, value: Option<String>) -> Edited {
    let unchanged = || Edited { text: text.to_owned(), selection };
    let Some(range) = super::edit::format_range(text, selection) else { return unchanged() };
    let selection = Selection::new(range.start, range.end);
    let (start, end) = (range.start, range.end);
    if let Some(edited) = rewrite_exact_span(text, start..end, key, value.as_deref()) {
        return edited;
    }
    // A selection of a whole span, brackets and attributes included (what a first set leaves selected).
    if let Some(content) = whole_span_content(text, start..end)
        && let Some(edited) = rewrite_exact_span(text, content, key, value.as_deref())
    {
        return edited;
    }
    let Some(value) = value else { return unchanged() };
    let suffix = format!("]{{{key}={value}}}");
    let mut edits = Vec::new();
    for line in &lines(text) {
        let from = selection.start().max(line.content.start);
        let to = selection.end().min(line.content.end);
        let (from, to) = trim_range(text, from, to);
        if from < to {
            edits.push((from..from, "[".to_owned()));
            edits.push((to..to, suffix.clone()));
        }
    }
    let edited = apply_edits(text, &edits);
    // Every edit sits inside the selection, so the selection grows by what was added and covers the new spans.
    let grown = edited.len() - text.len();
    Edited { text: edited, selection: Selection::new(selection.start(), selection.end() + grown) }
}

/// When `content` is exactly the inside of a `[...]{attributes}` span on one line, rewrites its attribute list with
/// `key` set to `value` (or removed). A list left empty unwraps the span.
fn rewrite_exact_span(text: &str, content: Range<usize>, key: &str, value: Option<&str>) -> Option<Edited> {
    let infos = lines(text);
    let line = infos.get(super::edit::line_at(&infos, content.start))?;
    if content.end > line.content.end || content.start < line.content.start {
        return None;
    }
    let runs = inline::runs(text, line.content.clone());
    let open = runs.iter().find(|run| {
        matches!(run.role, RunRole::Marker { .. }) && run.range.end == content.start && &text[run.range.clone()] == "["
    })?;
    let RunRole::Marker { construct } = &open.role else { return None };
    let close = runs.iter().find(|run| {
        matches!(&run.role, RunRole::Marker { construct: other } if other == construct)
            && run.range.start == content.end
            && text[run.range.clone()].starts_with("]{")
    })?;
    let list = &text[close.range.start + 2..close.range.end - 1];
    let key_prefix = format!("{key}=");
    let mut words: Vec<&str> = attribute_words(list).into_iter().filter(|word| !word.starts_with(&key_prefix)).collect();
    let new_word = value.map(|value| format!("{key_prefix}{value}"));
    if let Some(word) = &new_word {
        words.push(word);
    }
    if words.is_empty() {
        let edits = [(open.range.clone(), String::new()), (close.range.clone(), String::new())];
        let selection = Selection::new(open.range.start, content.end - 1);
        return Some(Edited { text: apply_edits(text, &edits), selection });
    }
    let rewritten = format!("]{{{}}}", words.join(" "));
    let edited = replace(text, close.range.clone(), &rewritten);
    Some(Edited { text: edited, selection: Selection::new(content.start, content.end) })
}

/// The words of the span `[words]{...}` that `range` covers exactly, brackets and attribute list included.
fn whole_span_content(text: &str, range: Range<usize>) -> Option<Range<usize>> {
    let infos = lines(text);
    let line = infos.get(super::edit::line_at(&infos, range.start))?;
    let runs = inline::runs(text, line.content.clone());
    let open = runs.iter().find(|run| {
        matches!(run.role, RunRole::Marker { .. }) && run.range.start == range.start && &text[run.range.clone()] == "["
    })?;
    let RunRole::Marker { construct } = &open.role else { return None };
    let close = runs.iter().find(|run| {
        matches!(&run.role, RunRole::Marker { construct: other } if other == construct)
            && run.range.end == range.end
            && text[run.range.clone()].starts_with("]{")
    })?;
    Some(open.range.end..close.range.start)
}

/// A link in the source: where its words and its address are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkSpan {
    /// The words the link shows (without brackets).
    pub label: Range<usize>,
    /// The address as written between the parentheses (still escaped).
    pub url: Range<usize>,
}

/// The link whose words contain the byte `offset` (a caret at either end of the words counts), the innermost when
/// links sit in links' brackets. `None` when the offset is not in a link.
pub fn link_at(text: &str, offset: usize) -> Option<LinkSpan> {
    let offset = offset.min(text.len());
    let infos = lines(text);
    let line = infos.get(super::edit::line_at(&infos, offset))?;
    let runs = inline::runs(text, line.content.clone());
    let mut found: Option<LinkSpan> = None;
    for close in &runs {
        let RunRole::Marker { construct } = &close.role else { continue };
        if !text[close.range.clone()].starts_with("](") || close.range.end != construct.end {
            continue;
        }
        let label = construct.start + 1..close.range.start;
        let is_inside = label.start <= offset && offset <= label.end;
        let is_tighter = found.as_ref().is_none_or(|current| label.len() < current.label.len());
        if is_inside && is_tighter {
            found = Some(LinkSpan { label, url: close.range.start + 2..close.range.end - 1 });
        }
    }
    found
}

/// The address of the link at `offset`, unescaped, for the popover's text field.
pub fn link_url_at(text: &str, offset: usize) -> Option<String> {
    let link = link_at(text, offset)?;
    Some(inline::unescape(&text[link.url]))
}

/// Points the link at `offset` to `url`, as typed in the link popover: the words and the selection stay. An empty
/// address leaves `[words]()` so the field can be cleared and typed again; [`remove_link`] drops the link. `None` when
/// the offset is not in a link.
pub fn set_link_url(text: &str, offset: usize, url: &str) -> Option<Edited> {
    let link = link_at(text, offset)?;
    let edited = replace(text, link.url, &escape_url(url.trim()));
    Some(Edited { text: edited, selection: Selection::caret(offset) })
}

/// Removes the link at `offset` and keeps its words. `None` when the offset is not in a link.
pub fn remove_link(text: &str, offset: usize) -> Option<Edited> {
    let link = link_at(text, offset)?;
    let edits = [
        (link.label.start - 1..link.label.start, String::new()),
        (link.label.end..link.url.end + 1, String::new()),
    ];
    let caret = offset.clamp(link.label.start, link.label.end) - 1;
    Some(Edited { text: apply_edits(text, &edits), selection: Selection::caret(caret) })
}

/// The style of the text at `offset` (a caret's neighbourhood): the text before the caret is what typing continues;
/// at the start of a line, the text after it. `None` for an empty line.
fn style_at(text: &str, offset: usize) -> Option<SpanStyle> {
    let offset = offset.min(text.len());
    let infos = lines(text);
    let line = infos.get(super::edit::line_at(&infos, offset))?;
    let runs = inline::runs(text, line.content.clone());
    let at = |run: &&inline::Run| !matches!(run.role, RunRole::Marker { .. });
    let run = runs
        .iter()
        .filter(at)
        .find(|run| run.range.start < offset && offset <= run.range.end)
        .or_else(|| runs.iter().filter(at).find(|run| run.range.start <= offset && offset < run.range.end));
    run.map(|run| run.style.clone())
}

/// The size and weight a span sets on the text at `offset` (a caret's neighbourhood), for the toolbar's buttons:
/// `(font_size, font_weight)`, each `None` when the text keeps the label's. The weight is the span's own, else
/// bold's 700.
pub fn font_at(text: &str, offset: usize) -> (Option<u16>, Option<u16>) {
    style_at(text, offset).map_or((None, None), |style| (style.font_size, style.effective_weight()))
}

/// The family and letter spacing a span sets on the text at `offset`, for the toolbar's controls: each `None` when
/// the text keeps the label's.
pub fn family_and_spacing_at(text: &str, offset: usize) -> (Option<String>, Option<i16>) {
    style_at(text, offset).map_or((None, None), |style| (style.font_family, style.letter_spacing))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::richtext::parse;

    /// Text with `|` marking the caret, or `«` `»` marking a selection.
    fn at(marked: &str) -> (String, Selection) {
        if let (Some(start), Some(end)) = (marked.find('«'), marked.find('»')) {
            let text = marked.replacen('«', "", 1).replacen('»', "", 1);
            return (text, Selection::new(start, end - '«'.len_utf8()));
        }
        let caret = marked.find('|').expect("a caret");
        (marked.replacen('|', "", 1), Selection::caret(caret))
    }

    fn show(edited: &Edited) -> String {
        let Selection { anchor, head } = edited.selection;
        let (start, end) = (anchor.min(head), anchor.max(head));
        if start == end {
            let mut text = edited.text.clone();
            text.insert(head, '|');
            return text;
        }
        format!("{}«{}»{}", &edited.text[..start], &edited.text[start..end], &edited.text[end..])
    }

    fn size(marked: &str, value: Option<u16>) -> String {
        let (text, selection) = at(marked);
        show(&set_font(&text, selection, FontAttribute::Size, value))
    }

    #[test]
    fn a_selection_becomes_a_sized_span_and_reads_back_with_that_size() {
        let (text, selection) = at("a «big» word");
        let edited = set_font(&text, selection, FontAttribute::Size, Some(32));
        assert_eq!(show(&edited), "a «[big]{size=32}» word");
        let spans = parse(&edited.text).blocks[0].content().unwrap().to_vec();
        assert_eq!(spans[1].style.font_size, Some(32));
        assert_eq!(spans[0].style.font_size, None);
    }

    #[test]
    fn picking_again_rewrites_the_span_instead_of_nesting_and_clearing_removes_it() {
        assert_eq!(size("a [«big»]{size=32} word", Some(48)), "a [«big»]{size=48} word");
        assert_eq!(size("a [«big»]{size=32 weight=700} word", None), "a [«big»]{weight=700} word");
        assert_eq!(size("a [«big»]{size=32} word", None), "a «big» word");
        assert_eq!(size("a «big» word", None), "a «big» word", "nothing to clear");
    }

    #[test]
    fn weight_goes_into_the_same_span_as_the_size() {
        let (text, selection) = at("a [«big»]{size=32} word");
        let edited = set_font(&text, selection, FontAttribute::Weight, Some(800));
        assert_eq!(show(&edited), "a [«big»]{size=32 weight=800} word");
        let parsed = parse(&edited.text);
        let style = &parsed.blocks[0].content().unwrap()[1].style;
        assert_eq!((style.font_size, style.font_weight), (Some(32), Some(800)));
    }

    #[test]
    fn every_selected_line_gets_its_own_span_and_a_caret_sizes_its_word_only() {
        assert_eq!(size("«one\n- two»", Some(20)), "«[one]{size=20}\n- [two]{size=20}»");
        assert_eq!(size("say |", Some(20)), "say |", "no empty span: it would show as brackets");
        assert_eq!(size("s|ay", Some(20)), "«[say]{size=20}»");
    }

    #[test]
    fn values_are_kept_inside_the_range_the_dialect_reads() {
        assert_eq!(size("«x»", Some(2)), "«[x]{size=4}»");
        assert_eq!(size("«x»", Some(5000)), "«[x]{size=1000}»");
    }

    #[test]
    fn a_family_is_set_quoted_rewritten_in_the_same_span_and_cleared() {
        let (text, selection) = at("a «big» word");
        let edited = set_font_family(&text, selection, Some("Open Sans"));
        assert_eq!(show(&edited), "a «[big]{family=\"Open Sans\"}» word");
        let parsed = parse(&edited.text);
        let style = &parsed.blocks[0].content().unwrap()[1].style;
        assert_eq!(style.font_family.as_deref(), Some("Open Sans"));
        let (inside, inside_selection) = at("a [«big»]{family=\"Open Sans\"} word");
        let again = set_font_family(&inside, inside_selection, Some("Inter"));
        assert_eq!(show(&again), "a [«big»]{family=\"Inter\"} word");
        let cleared = set_font_family(&again.text, again.selection, None);
        assert_eq!(show(&cleared), "a «big» word");
    }

    #[test]
    fn a_family_shares_the_span_with_a_size_and_keeps_it_when_cleared() {
        let (text, selection) = at("a [«big»]{family=\"Open Sans\" size=32} word");
        let edited = set_font_family(&text, selection, None);
        assert_eq!(show(&edited), "a [«big»]{size=32} word");
        let sized = set_font(&text, selection, FontAttribute::Size, Some(40));
        assert_eq!(show(&sized), "a [«big»]{family=\"Open Sans\" size=40} word");
    }

    #[test]
    fn a_family_the_attribute_cannot_carry_changes_nothing() {
        let (text, selection) = at("a «big» word");
        for name in ["", "  ", "a\"b", "a}b"] {
            assert_eq!(show(&set_font_family(&text, selection, Some(name))), "a «big» word", "{name:?}");
        }
    }

    #[test]
    fn letter_spacing_is_set_clamped_and_cleared() {
        let (text, selection) = at("a «big» word");
        let edited = set_letter_spacing(&text, selection, Some(-8));
        assert_eq!(show(&edited), "a «[big]{spacing=-8}» word");
        let parsed = parse(&edited.text);
        let style = &parsed.blocks[0].content().unwrap()[1].style;
        assert_eq!(style.letter_spacing, Some(-8));
        assert_eq!(show(&set_letter_spacing(&text, selection, Some(900))), "a «[big]{spacing=200}» word");
        assert_eq!(show(&set_letter_spacing(&edited.text, edited.selection, None)), "a «big» word");
        assert_eq!(show(&set_letter_spacing("say ", Selection::caret(4), Some(5))), "say |", "no empty span");
    }

    #[test]
    fn the_toolbar_reads_the_family_and_spacing_at_the_caret() {
        let text = "a [big]{family=\"Open Sans\" spacing=10} b";
        assert_eq!(family_and_spacing_at(text, 5), (Some("Open Sans".to_owned()), Some(10)));
        assert_eq!(family_and_spacing_at(text, 1), (None, None));
        assert_eq!(family_and_spacing_at("", 0), (None, None));
    }

    #[test]
    fn a_link_is_found_from_a_caret_in_its_words_and_its_address_is_unescaped() {
        let text = "see [the docs](https://a.b/c\\)d) now";
        let link = link_at(text, 8).unwrap();
        assert_eq!(&text[link.label], "the docs");
        assert_eq!(link_url_at(text, 8).as_deref(), Some("https://a.b/c)d"));
        assert!(link_at(text, 1).is_none());
        assert!(link_at(text, text.len()).is_none());
        assert!(link_at(text, 5).is_some(), "a caret at the start of the words counts");
    }

    #[test]
    fn the_link_address_is_replaced_and_read_back() {
        let text = "see [the docs](https://old.example) now";
        let edited = set_link_url(text, 8, "https://new.example/a)b").unwrap();
        assert_eq!(edited.text, "see [the docs](https://new.example/a\\)b) now");
        assert_eq!(edited.selection, Selection::caret(8));
        let spans = parse(&edited.text).blocks[0].content().unwrap().to_vec();
        let target = crate::richtext::LinkTarget::Url { url: "https://new.example/a)b".into() };
        assert_eq!(spans[1].style.link, Some(target));
    }

    #[test]
    fn an_empty_address_keeps_the_link_so_the_field_can_be_retyped_and_remove_link_drops_it() {
        let text = "see [the docs](https://old.example) now";
        let cleared = set_link_url(text, 8, "  ").unwrap();
        assert_eq!(cleared.text, "see [the docs]() now");
        assert_eq!(link_url_at(&cleared.text, 8).as_deref(), Some(""), "still a link, with no address");
        let retyped = set_link_url(&cleared.text, 8, "https://x.y").unwrap();
        assert_eq!(retyped.text, "see [the docs](https://x.y) now");
        let removed = remove_link(text, 8).unwrap();
        assert_eq!(removed.text, "see the docs now");
        assert_eq!(removed.selection, Selection::caret(7));
        assert!(set_link_url("no link here", 3, "https://x.y").is_none());
        assert!(remove_link("no link here", 3).is_none());
    }

    #[test]
    fn the_toolbar_reads_the_size_and_weight_of_the_text_at_the_caret() {
        let (text, selection) = at("a [big|]{size=32 weight=800} b **bold** plain");
        assert_eq!(font_at(&text, selection.head), (Some(32), Some(800)));
        assert_eq!(font_at(&text, 1), (None, None));
        let bold_at = text.find("bold").unwrap() + 2;
        assert_eq!(font_at(&text, bold_at), (None, Some(700)));
        assert_eq!(font_at("", 0), (None, None));
    }

    #[test]
    fn a_bold_link_keeps_its_marks_and_an_internal_address_becomes_a_board_link() {
        let text = "[**go**](https://a.b)";
        let edited = set_link_url(text, 4, "fc://board/12").unwrap();
        assert_eq!(edited.text, "[**go**](fc://board/12)");
        let parsed = parse(&edited.text);
        let style = &parsed.blocks[0].content().unwrap()[0].style;
        assert_eq!(style.link, Some(crate::richtext::LinkTarget::Board { board: 12 }));
        assert!(style.is_bold);
    }
}

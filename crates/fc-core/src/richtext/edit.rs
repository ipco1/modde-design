//! Editing a Markdown source as the rich-text editor does (DR6.4, DR6.5): pure functions on
//! (text, selection) → (text, selection), so every shortcut and typing conversion is tested without a UI.
//!
//! Offsets are **bytes** into the text and always sit on `char` boundaries. The editor widget converts to and from
//! egui's character offsets at its edge.
//!
//! Most of DR6.5 needs no conversion at all, because the source already is Markdown: typing `# ` makes a heading,
//! `**b**` makes bold and pasted Markdown keeps its format, and the editor only changes how the source looks. What
//! is here is what typing alone doesn't do: continuing lists on Enter, ending them on an empty item, closing code
//! fences and toggles, `[] ` → `- [ ] `, Tab indentation, Backspace on a marker, and the formatting shortcuts.

use super::inline::{RunRole, runs};
use super::lines::{CENTER_SUFFIX, INDENT_SPACES, LineInfo, LineKind, lines};
use super::tree::{Align, CalloutTone, HeadingLevel, MAX_INDENT};
use crate::color::ColorRef;
use std::ops::Range;

/// A selection in byte offsets. `anchor` is where it started and `head` is where the caret is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    pub anchor: usize,
    pub head: usize,
}

impl Selection {
    pub fn caret(at: usize) -> Self {
        Selection { anchor: at, head: at }
    }

    pub fn new(anchor: usize, head: usize) -> Self {
        Selection { anchor, head }
    }

    pub fn is_caret(self) -> bool {
        self.anchor == self.head
    }

    pub fn start(self) -> usize {
        self.anchor.min(self.head)
    }

    pub fn end(self) -> usize {
        self.anchor.max(self.head)
    }
}

/// The result of an edit: the new text and where the selection is now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edited {
    pub text: String,
    pub selection: Selection,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndentDirection {
    In,
    Out,
}

/// The inline marks with a shortcut (DR6.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InlineMark {
    Bold,
    Italic,
    Underline,
    Strike,
    Code,
    Highlight,
}

impl InlineMark {
    pub fn delimiter(self) -> &'static str {
        match self {
            InlineMark::Bold => "**",
            InlineMark::Italic => "*",
            InlineMark::Underline => "++",
            InlineMark::Strike => "~~",
            InlineMark::Code => "`",
            InlineMark::Highlight => "==",
        }
    }
}

/// The block styles a shortcut or menu can set on text lines (DR6.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockStyle {
    Body,
    Small,
    Heading(HeadingLevel),
    Quote,
    Callout(CalloutTone),
    Bullet,
    Numbered,
    Check,
}

/// The index of the line that holds `offset` (a line's end, before its `\n`, belongs to it).
pub fn line_at(infos: &[LineInfo], offset: usize) -> usize {
    infos.iter().position(|line| offset <= line.range.end).unwrap_or(infos.len() - 1)
}

/// The part of a line's start that the editor never shows: indentation, and list, quote, callout, toggle, heading
/// and small-text markers (drawn as bullets, boxes and bars, or as the heading's size, instead). The owner wants no
/// Markdown in sight while editing (2026-12-03), so the caret's line hides its markers too.
pub fn hidden_prefix(line: &LineInfo) -> Range<usize> {
    match line.kind {
        LineKind::Bullet(_)
        | LineKind::Numbered(_)
        | LineKind::Check { .. }
        | LineKind::Quote
        | LineKind::Callout(_)
        | LineKind::ToggleStart { .. }
        | LineKind::Paragraph(_)
        | LineKind::Heading(_)
        | LineKind::CodeLine => line.prefix(),
        LineKind::Divider
        | LineKind::CodeFence { .. }
        | LineKind::ToggleEnd
        | LineKind::TableHeader
        | LineKind::TableDelimiter
        | LineKind::TableRow
        | LineKind::Video => line.range.start..line.range.start + usize::from(line.indent) * INDENT_SPACES,
    }
}

/// The ` {.center}` after a centred line's content: never shown.
pub fn hidden_suffix(line: &LineInfo) -> Range<usize> {
    if line.is_text() { line.content.end..line.range.end } else { line.range.end..line.range.end }
}

/// The inline markers on `line` (`**`, backticks, `[`, `](address)`, a `\` escape), each with the construct it
/// belongs to. The editor never shows them.
fn inline_markers(text: &str, line: &LineInfo) -> Vec<(Range<usize>, Range<usize>)> {
    let has_inline = line.is_text() || matches!(line.kind, LineKind::ToggleStart { .. });
    if !has_inline || line.content.is_empty() {
        return Vec::new();
    }
    runs(text, line.content.clone())
        .into_iter()
        .filter_map(|run| match run.role {
            RunRole::Marker { construct } => Some((run.range, construct)),
            _ => None,
        })
        .collect()
}

fn is_marker_byte(markers: &[(Range<usize>, Range<usize>)], byte: usize) -> bool {
    markers.iter().any(|(marker, _)| marker.contains(&byte))
}

/// Every character of `text[range]` is a hidden marker.
fn is_all_markup(text: &str, markers: &[(Range<usize>, Range<usize>)], range: Range<usize>) -> bool {
    text[range.clone()].char_indices().all(|(offset, _)| is_marker_byte(markers, range.start + offset))
}

fn char_before(text: &str, at: usize) -> Option<usize> {
    text[..at].chars().next_back().map(|c| at - c.len_utf8())
}

fn char_after(text: &str, at: usize) -> Option<usize> {
    text[at..].chars().next().map(|c| at + c.len_utf8())
}

/// Keeps the caret out of hidden markup. `previous` is where it was last frame: moving left out of a line's start
/// goes to the end of the line above, moving right out of a hidden suffix goes to the next line's content. A step
/// of one character (an arrow key) keeps going until it has passed a character that shows, so no key press is spent
/// on invisible `**`; a click or a jump that lands inside a marker goes to the marker's nearer edge.
pub fn snap_caret(text: &str, previous: usize, caret: usize) -> usize {
    let snapped = snap_caret_to_line(text, previous, caret);
    if snapped != caret {
        return snapped;
    }
    let infos = lines(text);
    let line = &infos[line_at(&infos, caret)];
    let markers = inline_markers(text, line);
    if markers.is_empty() {
        return caret;
    }
    let is_step = previous != caret && text[previous.min(caret)..previous.max(caret)].chars().count() == 1;
    if is_step {
        let is_right = caret > previous;
        let mut at = caret;
        loop {
            let crossed = if is_right { previous..at } else { at..previous };
            if !is_all_markup(text, &markers, crossed) {
                return at;
            }
            let next = if is_right { char_after(text, at) } else { char_before(text, at) };
            match next {
                Some(next) if (line.content.start..=line.content.end).contains(&next) => at = next,
                _ => return at,
            }
        }
    }
    match markers.iter().find(|(marker, _)| marker.start < caret && caret < marker.end) {
        Some((marker, _)) if caret - marker.start < marker.end - caret => marker.start,
        Some((marker, _)) => marker.end,
        None => caret,
    }
}

/// Backspace or Delete next to hidden markup: removes the character that shows, not a `*` nobody sees. When it was
/// the last character of a bold, a link or another construct, the construct goes with it, so no empty `****` is left
/// in the text. `None` when the line has no inline markup (the `TextEdit` deletes as usual).
fn delete_across_markup(text: &str, caret: usize, is_backward: bool) -> Option<Edited> {
    let infos = lines(text);
    let line = &infos[line_at(&infos, caret)];
    let markers = inline_markers(text, line);
    if markers.is_empty() {
        return None;
    }
    let mut at = caret;
    let deleted = loop {
        let (start, end) = if is_backward { (char_before(text, at)?, at) } else { (at, char_after(text, at)?) };
        if start < line.content.start || end > line.content.end {
            return None;
        }
        if !is_marker_byte(&markers, start) {
            break start..end;
        }
        at = if is_backward { start } else { end };
    };
    let visible_len = |construct: &Range<usize>| {
        let hidden: usize = markers
            .iter()
            .filter(|(marker, _)| construct.start <= marker.start && marker.end <= construct.end)
            .map(|(marker, _)| marker.len())
            .sum();
        construct.len() - hidden
    };
    let removed = markers
        .iter()
        .map(|(_, construct)| construct.clone())
        .filter(|construct| construct.start <= deleted.start && deleted.end <= construct.end)
        .filter(|construct| visible_len(construct) == deleted.len())
        .max_by_key(|construct| construct.len())
        .unwrap_or(deleted);
    let caret_after = if caret >= removed.end {
        caret - removed.len()
    } else if caret <= removed.start {
        caret
    } else {
        removed.start
    };
    Some(Edited { text: replace(text, removed, ""), selection: Selection::caret(caret_after) })
}

/// Delete with a caret: across hidden markup like [`backspace`]. `None`: the `TextEdit` deletes as usual.
pub fn delete_forward(text: &str, selection: Selection) -> Option<Edited> {
    if !selection.is_caret() {
        return None;
    }
    delete_across_markup(text, selection.head, false)
}

/// The word around `caret` when the caret sits inside it (word characters on both sides), for a mark applied with
/// no selection.
fn word_around(text: &str, caret: usize) -> Option<Range<usize>> {
    let is_word = |c: char| c.is_alphanumeric() || c == '_' || c == '\'';
    let before = text[..caret].chars().next_back()?;
    let after = text[caret..].chars().next()?;
    if !is_word(before) || !is_word(after) {
        return None;
    }
    let start = text[..caret].char_indices().rev().take_while(|(_, c)| is_word(*c)).last().map_or(caret, |(i, _)| i);
    let end = caret + text[caret..].chars().take_while(|c| is_word(*c)).map(char::len_utf8).sum::<usize>();
    Some(start..end)
}

/// What the editor shows of `text`: every text line without its block marker and inline markup, the other lines
/// (code, tables, dividers) as written. Formatting never changes it ([`keep_visible`]); only typing does.
pub fn visible_text(text: &str) -> String {
    let infos = lines(text);
    let shown: Vec<String> = infos
        .iter()
        .map(|line| {
            let has_inline = line.is_text() || matches!(line.kind, LineKind::ToggleStart { .. });
            if !has_inline {
                return text[line.range.clone()].to_owned();
            }
            runs(text, line.content.clone())
                .into_iter()
                .filter(|run| !matches!(run.role, RunRole::Marker { .. }))
                .map(|run| &text[run.range])
                .collect()
        })
        .collect();
    shown.join("\n")
}

/// The formatting `edited` when it leaves what the editor shows as it was; otherwise `text` unchanged. A format
/// applied across a construct's edge or inside inline code would write markup that doesn't parse, and markup that
/// doesn't parse shows as characters (owner, 2026-12-03: no Markdown in sight).
pub(super) fn keep_visible(text: &str, selection: Selection, edited: Edited) -> Edited {
    if visible_text(&edited.text) == visible_text(text) { edited } else { Edited { text: text.to_owned(), selection } }
}

/// The range a format applies to: the selection without spaces or hidden markup at its edges, or with a caret
/// inside a word, that word. `None`: nothing that shows is selected.
pub(super) fn format_range(text: &str, selection: Selection) -> Option<Range<usize>> {
    if selection.is_caret() {
        return word_around(text, selection.head);
    }
    let (mut start, mut end) = trim_range(text, selection.start(), selection.end());
    let infos = lines(text);
    let markers = inline_markers(text, &infos[line_at(&infos, start)]);
    while start < end && is_marker_byte(&markers, start) {
        start = char_after(text, start).unwrap_or(end);
    }
    let markers = inline_markers(text, &infos[line_at(&infos, end)]);
    while start < end && char_before(text, end).is_some_and(|before| is_marker_byte(&markers, before)) {
        end = char_before(text, end).unwrap_or(start);
    }
    (start < end).then_some(start..end)
}

/// Wraps each run of text that shows inside `range` on its own, so the markup added never crosses the edge of a bold,
/// a link or a span already there. The fallback when wrapping the whole range at once would.
fn wrap_each_run(text: &str, range: Range<usize>, open: &str, close: &str) -> String {
    let infos = lines(text);
    let mut edits = Vec::new();
    for line in &infos[line_at(&infos, range.start)..=line_at(&infos, range.end)] {
        if !line.is_text() {
            continue;
        }
        for run in runs(text, line.content.clone()) {
            if matches!(run.role, RunRole::Marker { .. }) {
                continue;
            }
            let (from, to) = trim_range(text, run.range.start.max(range.start), run.range.end.min(range.end));
            if from < to {
                edits.push((from..from, open.to_owned()));
                edits.push((to..to, close.to_owned()));
            }
        }
    }
    apply_edits(text, &edits)
}

fn snap_caret_to_line(text: &str, previous: usize, caret: usize) -> usize {
    let infos = lines(text);
    let index = line_at(&infos, caret);
    let line = &infos[index];
    let prefix = hidden_prefix(line);
    if caret < prefix.end && !prefix.is_empty() {
        let is_moving_left = previous > caret && previous <= line.range.end;
        if is_moving_left && index > 0 {
            return snap_caret_to_line(text, line.range.start, line.range.start - 1);
        }
        return prefix.end;
    }
    let suffix = hidden_suffix(line);
    if caret > suffix.start && !suffix.is_empty() {
        let is_moving_right = previous < caret && previous >= suffix.start;
        if is_moving_right && index + 1 < infos.len() {
            let next = &infos[index + 1];
            return hidden_prefix(next).end;
        }
        return suffix.start;
    }
    caret
}

/// Enter (DR6.5, DR5.13.1): continues lists, quotes and callouts; ends them on an empty item; keeps indentation and
/// centring; closes a code fence or toggle that has no end yet. `None`: insert a plain newline.
pub fn enter(text: &str, selection: Selection) -> Option<Edited> {
    if !selection.is_caret() {
        return None;
    }
    let caret = selection.head;
    let infos = lines(text);
    let index = line_at(&infos, caret);
    let line = &infos[index];
    let indent = " ".repeat(usize::from(line.indent) * INDENT_SPACES);
    match line.kind {
        LineKind::CodeFence { is_opening: true } if caret == line.range.end && !is_code_closed(&infos, index) => {
            let fence: String = text[line.range.start..].trim_start().chars().take_while(|&c| c == '`').collect();
            let inserted = format!("\n{indent}\n{indent}{fence}");
            let caret_after = caret + 1 + indent.len();
            Some(insert(text, caret, &inserted, caret_after))
        }
        LineKind::ToggleStart { .. } if caret == line.range.end && !is_toggle_closed(&infos, index) => {
            let inserted = format!("\n{indent}\n{indent}:::");
            Some(insert(text, caret, &inserted, caret + 1 + indent.len()))
        }
        kind if kind.is_list_like() && line.content.is_empty() => {
            // Enter on an empty item ends the list: the line becomes empty.
            let edited = replace(text, line.range.clone(), "");
            Some(Edited { text: edited, selection: Selection::caret(line.range.start) })
        }
        kind if kind.is_text() && caret >= line.content.start && caret <= line.content.end => {
            let continuation = continuation_prefix(text, line);
            let is_plain = continuation.is_empty() && indent.is_empty() && line.align == Align::Left;
            if is_plain {
                return None;
            }
            let suffix = if line.align == Align::Center { format!(" {CENTER_SUFFIX}") } else { String::new() };
            let inserted = format!("{suffix}\n{indent}{continuation}");
            let caret_after = caret + inserted.len();
            Some(insert(text, caret, &inserted, caret_after))
        }
        _ => None,
    }
}

/// The marker a new line after `line` starts with (indentation not included).
fn continuation_prefix(text: &str, line: &LineInfo) -> String {
    let marker_start = line.range.start + usize::from(line.indent) * INDENT_SPACES;
    match line.kind {
        LineKind::Bullet(_) | LineKind::Quote | LineKind::Callout(_) => {
            text[marker_start..line.content.start].to_owned()
        }
        LineKind::Numbered(number) => format!("{}. ", number.saturating_add(1)),
        LineKind::Check { marker, .. } => format!("{} [ ] ", marker.as_char()),
        _ => String::new(),
    }
}

fn is_code_closed(infos: &[LineInfo], fence: usize) -> bool {
    infos[fence + 1..]
        .iter()
        .find(|line| line.kind != LineKind::CodeLine)
        .is_some_and(|line| line.kind == LineKind::CodeFence { is_opening: false })
}

fn is_toggle_closed(infos: &[LineInfo], start: usize) -> bool {
    let mut depth = 1usize;
    for line in &infos[start + 1..] {
        match line.kind {
            LineKind::ToggleStart { .. } => depth += 1,
            LineKind::ToggleEnd => {
                depth -= 1;
                if depth == 0 {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

/// Backspace at the start of a line's content: removes a block marker (the line keeps its indent), or outdents a
/// line that has only indentation, or joins a line to a centred line above without leaving `{.center}` in the
/// middle. `None`: delete one character as usual.
pub fn backspace(text: &str, selection: Selection) -> Option<Edited> {
    if !selection.is_caret() {
        return None;
    }
    let caret = selection.head;
    let infos = lines(text);
    let index = line_at(&infos, caret);
    let line = &infos[index];
    if caret > line.content.start
        && let Some(edited) = delete_across_markup(text, caret, true)
    {
        return Some(edited);
    }
    let has_marker = line.is_text() || matches!(line.kind, LineKind::ToggleStart { .. });
    if !has_marker || caret != line.content.start {
        return None;
    }
    let indent_end = line.range.start + usize::from(line.indent) * INDENT_SPACES;
    if line.content.start > indent_end {
        let edited = replace(text, indent_end..line.content.start, "");
        return Some(Edited { text: edited, selection: Selection::caret(indent_end) });
    }
    if line.indent > 0 {
        let start = line.range.start;
        let edited = replace(text, start..start + INDENT_SPACES, "");
        return Some(Edited { text: edited, selection: Selection::caret(caret - INDENT_SPACES) });
    }
    let above = index.checked_sub(1).map(|above| &infos[above])?;
    let suffix = hidden_suffix(above);
    if suffix.is_empty() {
        return None;
    }
    let edited = replace(text, suffix.start..line.content.start, "");
    Some(Edited { text: edited, selection: Selection::caret(suffix.start) })
}

/// Tab / Shift+Tab (DR6.4, DR5.13.2) on every line the selection touches. Code lines indent their code.
pub fn indent(text: &str, selection: Selection, direction: IndentDirection) -> Edited {
    let infos = lines(text);
    let first = line_at(&infos, selection.start());
    let last = line_at(&infos, selection.end());
    let mut edits = Vec::new();
    for line in &infos[first..=last] {
        let at = if line.kind == LineKind::CodeLine { line.content.start } else { line.range.start };
        match direction {
            IndentDirection::In if line.kind == LineKind::CodeLine || line.indent < MAX_INDENT => {
                edits.push((at..at, " ".repeat(INDENT_SPACES)));
            }
            IndentDirection::In => {}
            IndentDirection::Out => {
                let spaces = text[at..line.range.end].bytes().take(INDENT_SPACES).take_while(|&b| b == b' ').count();
                if spaces > 0 {
                    edits.push((at..at + spaces, String::new()));
                }
            }
        }
    }
    apply(text, &edits, selection)
}

/// Ctrl+B / I / U, Ctrl+Shift+X, Ctrl+J and the code mark (DR6.3). A selection already wrapped in the mark is
/// unwrapped; otherwise each line's selected text is wrapped (spaces at the edges stay outside). With a caret inside
/// a word, the word is wrapped or unwrapped and the caret stays where it was in it. With a caret anywhere else the
/// text is unchanged: the editor keeps the mark for what is typed next ([`wrap_typed`]), because an empty `****`
/// would show as stars. Never changes what shows ([`keep_visible`]).
pub fn toggle_mark(text: &str, selection: Selection, mark: InlineMark) -> Edited {
    let edited = toggle_mark_unchecked(text, selection, mark);
    if visible_text(&edited.text) == visible_text(text) || selection.is_caret() {
        return keep_visible(text, selection, edited);
    }
    // The whole range crossed a construct's edge: wrap the text runs one by one instead.
    let Some(range) = format_range(text, selection) else { return Edited { text: text.to_owned(), selection } };
    let delimiter = mark.delimiter();
    let each = wrap_each_run(text, range.clone(), delimiter, delimiter);
    let grown = each.len() - text.len();
    keep_visible(text, selection, Edited { text: each, selection: Selection::new(range.start, range.end + grown) })
}

fn toggle_mark_unchecked(text: &str, selection: Selection, mark: InlineMark) -> Edited {
    let delimiter = mark.delimiter();
    if selection.is_caret() {
        let caret = selection.head;
        let Some(word) = word_around(text, caret) else {
            return Edited { text: text.to_owned(), selection };
        };
        let toggled = toggle_mark_unchecked(text, Selection::new(word.start, word.end), mark);
        let caret_after = toggled.selection.start() + (caret - word.start);
        return Edited { text: toggled.text, selection: Selection::caret(caret_after) };
    }
    let Some(range) = format_range(text, selection) else { return Edited { text: text.to_owned(), selection } };
    let (start, end) = (range.start, range.end);
    if let Some(edited) = unwrap_mark(text, start, end, mark) {
        return edited;
    }
    if mark == InlineMark::Code
        && let Some(edited) = code_from_formatted(text, start..end)
    {
        return edited;
    }
    let infos = lines(text);
    let mut edits = Vec::new();
    for line in &infos[line_at(&infos, start)..=line_at(&infos, end)] {
        if !line.is_text() {
            continue;
        }
        let (from, to) = trim_range(text, start.max(line.content.start), end.min(line.content.end));
        if from < to {
            edits.push((from..from, delimiter.to_owned()));
            edits.push((to..to, delimiter.to_owned()));
        }
    }
    let Some((first, _)) = edits.first() else {
        return Edited { text: text.to_owned(), selection };
    };
    let (last, _) = edits.last().expect("edits come in pairs");
    let new_start = first.start + delimiter.len();
    let added = delimiter.len() * edits.len();
    let new_end = last.start + added - delimiter.len();
    let edited = Edited { text: apply_edits(text, &edits), selection: Selection::new(new_start, new_end) };
    Edited { selection: oriented(selection, edited.selection), ..edited }
}

/// Inline code shows its inside as written, so formatted text turned into code loses its markup first (as in
/// Notion): `**a** b` → `` `a b` ``. `None` when the range spans lines or holds a backtick.
fn code_from_formatted(text: &str, range: Range<usize>) -> Option<Edited> {
    let infos = lines(text);
    let line = &infos[line_at(&infos, range.start)];
    if range.end > line.content.end {
        return None;
    }
    let markers = inline_markers(text, line);
    if markers.iter().all(|(marker, _)| marker.end <= range.start || range.end <= marker.start) {
        return None;
    }
    let shown: String = text[range.clone()]
        .char_indices()
        .filter(|(offset, _)| !is_marker_byte(&markers, range.start + offset))
        .map(|(_, c)| c)
        .collect();
    if shown.contains('`') {
        return None;
    }
    let code = format!("`{shown}`");
    let selection = Selection::new(range.start + 1, range.start + 1 + shown.len());
    Some(Edited { text: replace(text, range, &code), selection })
}

/// Wraps the text just typed at `typed` in `marks` (the marks picked with a caret before typing, outermost first)
/// and leaves the caret after it, inside the marks, so what is typed next has them too.
pub fn wrap_typed(text: &str, typed: Range<usize>, marks: &[InlineMark]) -> Edited {
    let open: String = marks.iter().map(|mark| mark.delimiter()).collect();
    let close: String = marks.iter().rev().map(|mark| mark.delimiter()).collect();
    let wrapped = format!("{}{open}{}{close}{}", &text[..typed.start], &text[typed.clone()], &text[typed.end..]);
    Edited { text: wrapped, selection: Selection::caret(typed.end + open.len()) }
}

/// Removes `mark` when `start..end` sits right inside its delimiters. Star runs are counted so that unwrapping
/// italic from `***x***` leaves `**x**`, and unwrapping bold leaves `*x*`.
fn unwrap_mark(text: &str, start: usize, end: usize, mark: InlineMark) -> Option<Edited> {
    let delimiter = mark.delimiter();
    let before = &text[..start];
    let after = &text[end..];
    let is_wrapped = match mark {
        InlineMark::Bold | InlineMark::Italic => {
            let stars_before = before.bytes().rev().take_while(|&b| b == b'*').count();
            let stars_after = after.bytes().take_while(|&b| b == b'*').count();
            let has = |stars: usize| match mark {
                InlineMark::Bold => stars >= 2,
                _ => stars % 2 == 1,
            };
            has(stars_before) && has(stars_after)
        }
        _ => before.ends_with(delimiter) && after.starts_with(delimiter),
    };
    if !is_wrapped || start == end {
        return None;
    }
    let length = delimiter.len();
    let edits = [(start - length..start, String::new()), (end..end + length, String::new())];
    let edited = apply_edits(text, &edits);
    Some(Edited { text: edited, selection: Selection::new(start - length, end - length) })
}

/// Ctrl+K (DR6.3): `[selection]()` with the caret in the parentheses, or `[](url)` with the caret in the brackets
/// when the selection is an address.
pub fn insert_link(text: &str, selection: Selection) -> Edited {
    let unchanged = || Edited { text: text.to_owned(), selection };
    let Some(range) = format_range(text, selection) else { return unchanged() };
    let selected = &text[range.clone()];
    let is_address = ["http://", "https://", "fc://"].iter().any(|scheme| selected.starts_with(scheme));
    let address = if is_address && !selected.contains(char::is_whitespace) { selected } else { "" };
    let link = format!("[{selected}]({address})");
    // The caret ends on the link's words, where the toolbar shows the address field; never inside the hidden `()`.
    let caret = range.start + 1 + selected.len();
    let edited = Edited { text: replace(text, range, &link), selection: Selection::caret(caret) };
    keep_visible(text, selection, edited)
}

/// Ctrl+Shift+1 / 2 / 0 / 9 and the block menu (DR6.2): sets the style of every text line the selection touches.
/// Numbered lines count up from 1.
pub fn set_block_style(text: &str, selection: Selection, style: BlockStyle) -> Edited {
    let infos = lines(text);
    let mut edits = Vec::new();
    let mut number = 1u32;
    for line in &infos[line_at(&infos, selection.start())..=line_at(&infos, selection.end())] {
        if !line.is_text() {
            continue;
        }
        let marker = match style {
            BlockStyle::Body => String::new(),
            BlockStyle::Small => "-# ".to_owned(),
            BlockStyle::Heading(level) => format!("{} ", "#".repeat(level.hashes())),
            BlockStyle::Quote => "> ".to_owned(),
            BlockStyle::Callout(tone) => tone.prefix().to_owned(),
            BlockStyle::Bullet => "- ".to_owned(),
            BlockStyle::Check => "- [ ] ".to_owned(),
            BlockStyle::Numbered => {
                number += 1;
                format!("{}. ", number - 1)
            }
        };
        let marker_start = line.range.start + usize::from(line.indent) * INDENT_SPACES;
        edits.push((marker_start..line.content.start, marker));
    }
    apply(text, &edits, selection)
}

/// Ctrl+\ (DR6.4): centres the text lines the selection touches, or puts them back left when all are centred.
pub fn toggle_center(text: &str, selection: Selection) -> Edited {
    let infos = lines(text);
    let touched: Vec<&LineInfo> = infos[line_at(&infos, selection.start())..=line_at(&infos, selection.end())]
        .iter()
        .filter(|line| line.is_text())
        .collect();
    let are_all_centered = touched.iter().all(|line| line.align == Align::Center);
    let mut edits = Vec::new();
    for line in touched {
        match (are_all_centered, line.align) {
            (true, _) => edits.push((line.content.end..line.range.end, String::new())),
            (false, Align::Center) => {}
            (false, Align::Left) => {
                let suffix =
                    if line.content.is_empty() { CENTER_SUFFIX.to_owned() } else { format!(" {CENTER_SUFFIX}") };
                edits.push((line.range.end..line.range.end, suffix));
            }
        }
    }
    let edited = apply(text, &edits, selection);
    // Keep the selection on the content, before the new suffix.
    let clamp = |offset: usize| {
        let infos = lines(&edited.text);
        let line = &infos[line_at(&infos, offset)];
        offset.min(hidden_suffix(line).start.max(line.content.start))
    };
    let selection = Selection::new(clamp(edited.selection.anchor), clamp(edited.selection.head));
    Edited { selection, ..edited }
}

/// Typing conversions that Markdown itself doesn't cover (DR6.5.1): `[] `, `[ ] ` or `[x] ` at the start of a line
/// becomes a checklist item. Call after each insertion; `None` when nothing converts.
pub fn after_typing(text: &str, selection: Selection) -> Option<Edited> {
    if !selection.is_caret() {
        return None;
    }
    let caret = selection.head;
    let infos = lines(text);
    let line = &infos[line_at(&infos, caret)];
    if line.kind != LineKind::Paragraph(super::tree::TextSize::Body) {
        return None;
    }
    let typed = text.get(line.content.start..caret)?;
    let replacement = match typed {
        "[] " | "[ ] " => "- [ ] ",
        "[x] " | "[X] " => "- [x] ",
        _ => return None,
    };
    let edited = replace(text, line.content.start..caret, replacement);
    Some(Edited { text: edited, selection: Selection::caret(line.content.start + replacement.len()) })
}

/// Paste (DR6.5.3): the pasted Markdown goes in as it is, with Windows line ends and tab indentation turned into
/// the source's `\n` and two-space levels.
pub fn paste(text: &str, selection: Selection, pasted: &str) -> Edited {
    let unified = pasted.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<String> = unified
        .split('\n')
        .map(|line| {
            let tabs = line.bytes().take_while(|&b| b == b'\t').count();
            format!("{}{}", " ".repeat(tabs * INDENT_SPACES), &line[tabs..])
        })
        .collect();
    let inserted = lines.join("\n");
    let start = selection.start();
    let edited = replace(text, start..selection.end(), &inserted);
    Edited { text: edited, selection: Selection::caret(start + inserted.len()) }
}

/// Clicking a checklist box (DR5.13.4): flips `[ ]` and `[x]` on source line `line_index`. `None` if it isn't a
/// checklist line.
pub fn toggle_check(text: &str, line_index: usize) -> Option<String> {
    let infos = lines(text);
    let line = infos.get(line_index)?;
    let LineKind::Check { is_checked, .. } = line.kind else { return None };
    let box_start = line.range.start + usize::from(line.indent) * INDENT_SPACES + 2;
    let new_box = if is_checked { "[ ]" } else { "[x]" };
    Some(replace(text, box_start..box_start + 3, new_box))
}

/// Clicking a toggle's arrow: opens or closes the toggle on source line `line_index`.
pub fn toggle_fold(text: &str, line_index: usize) -> Option<String> {
    let infos = lines(text);
    let line = infos.get(line_index)?;
    let LineKind::ToggleStart { is_open } = line.kind else { return None };
    let marker_start = line.range.start + usize::from(line.indent) * INDENT_SPACES;
    let (old_len, new_marker) = if is_open { (5, "::: ") } else { (4, ":::+ ") };
    Some(replace(text, marker_start..marker_start + old_len, new_marker))
}

/// Which colour of a span (DR6.3): its text, or the highlight behind it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorAttribute {
    Text,
    Highlight,
}

impl ColorAttribute {
    fn key(self) -> &'static str {
        match self {
            ColorAttribute::Text => "color",
            ColorAttribute::Highlight => "highlight",
        }
    }
}

/// Colours the selection (the text toolbar's colour and highlight swatches): `[text]{color=red}`, one span per line
/// when it covers several. With a caret inside a word, colours the word; with a caret elsewhere nothing changes (an
/// empty span would show as `[]{…}`). Never changes what shows ([`keep_visible`]).
pub fn set_color(text: &str, selection: Selection, attribute: ColorAttribute, color: ColorRef) -> Edited {
    let suffix = format!("]{{{}={color}}}", attribute.key());
    let Some(range) = format_range(text, selection) else { return Edited { text: text.to_owned(), selection } };
    let edited = wrap_per_line(text, Selection::new(range.start, range.end), "[", &suffix);
    if visible_text(&edited.text) == visible_text(text) {
        return edited;
    }
    let each = wrap_each_run(text, range.clone(), "[", &suffix);
    let grown = each.len() - text.len();
    keep_visible(text, selection, Edited { text: each, selection: Selection::new(range.start, range.end + grown) })
}

/// Wraps each line's part of `selection` in `open` … `close`; the selection grows to cover the new spans.
pub(super) fn wrap_per_line(text: &str, selection: Selection, open: &str, suffix: &str) -> Edited {
    let infos = lines(text);
    let mut edits = Vec::new();
    for line in &infos {
        let start = selection.start().max(line.content.start);
        let end = selection.end().min(line.content.end);
        let (start, end) = trim_range(text, start, end);
        if start < end {
            edits.push((start..start, open.to_owned()));
            edits.push((end..end, suffix.to_owned()));
        }
    }
    // Every edit sits inside the selection, so the selection grows by what was added and covers the new spans.
    let edited = apply_edits(text, &edits);
    let grown = edited.len() - text.len();
    Edited { text: edited, selection: Selection::new(selection.start(), selection.end() + grown) }
}

pub(super) fn replace(text: &str, range: Range<usize>, with: &str) -> String {
    let mut out = String::with_capacity(text.len() + with.len());
    out.push_str(&text[..range.start]);
    out.push_str(with);
    out.push_str(&text[range.end..]);
    out
}

pub(super) fn insert(text: &str, at: usize, inserted: &str, caret_after: usize) -> Edited {
    Edited { text: replace(text, at..at, inserted), selection: Selection::caret(caret_after) }
}

/// Shrinks `start..end` past whitespace on both sides.
pub(super) fn trim_range(text: &str, start: usize, end: usize) -> (usize, usize) {
    if start >= end {
        return (start, start);
    }
    let selected = &text[start..end];
    let from = start + (selected.len() - selected.trim_start().len());
    let to = end - (selected.len() - selected.trim_end().len());
    if from >= to { (start, start) } else { (from, to) }
}

/// Applies non-overlapping edits sorted by position.
pub(super) fn apply_edits(text: &str, edits: &[(Range<usize>, String)]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (range, with) in edits {
        out.push_str(&text[at..range.start]);
        out.push_str(with);
        at = range.end;
    }
    out.push_str(&text[at..]);
    out
}

/// Applies edits and moves the selection with them: an offset inside a replaced range, or at an insertion point,
/// ends up after the new text.
fn apply(text: &str, edits: &[(Range<usize>, String)], selection: Selection) -> Edited {
    let map = |offset: usize| {
        let mut shift: isize = 0;
        for (range, with) in edits {
            let is_after = offset >= range.end;
            let is_inside = offset >= range.start && offset < range.end;
            if is_after {
                shift += with.len() as isize - range.len() as isize;
            } else if is_inside {
                shift += (range.start + with.len()) as isize - offset as isize;
            }
        }
        offset.saturating_add_signed(shift)
    };
    Edited { text: apply_edits(text, edits), selection: Selection::new(map(selection.anchor), map(selection.head)) }
}

/// `range` with the direction of `original` (anchor before or after head).
fn oriented(original: Selection, range: Selection) -> Selection {
    if original.anchor <= original.head { range } else { Selection::new(range.head, range.anchor) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Text with `|` marking the caret, or `«` `»` marking a selection, for readable tests.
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
        if anchor == head {
            let mut text = edited.text.clone();
            text.insert(head, '|');
            return text;
        }
        let (start, end) = (anchor.min(head), anchor.max(head));
        format!("{}«{}»{}", &edited.text[..start], &edited.text[start..end], &edited.text[end..])
    }

    fn enter_on(marked: &str) -> Option<String> {
        let (text, selection) = at(marked);
        enter(&text, selection).map(|edited| show(&edited))
    }

    #[test]
    fn set_color_wraps_the_selection_per_line_and_reads_back_as_coloured_text() {
        use crate::color::palette::PaletteColor;
        let red = ColorRef::Palette { name: PaletteColor::Red };
        let (text, selection) = at("a «big\n- bad» wolf");
        let edited = set_color(&text, selection, ColorAttribute::Text, red);
        assert_eq!(show(&edited), "a «[big]{color=red}\n- [bad]{color=red}» wolf");
        let parsed = super::super::parse(&edited.text);
        let first = parsed.blocks[0].content().unwrap();
        assert_eq!(first[1].style.color, Some(red));

        let mint = ColorRef::Palette { name: PaletteColor::Mint };
        let (text, selection) = at("say |");
        let edited = set_color(&text, selection, ColorAttribute::Highlight, mint);
        assert_eq!(show(&edited), "say |", "no empty span: it would show as brackets");
        let (text, selection) = at("say he|llo");
        let edited = set_color(&text, selection, ColorAttribute::Highlight, mint);
        assert_eq!(show(&edited), "say «[hello]{highlight=mint}»", "a caret in a word colours the word");
    }

    #[test]
    fn enter_continues_bullets_numbers_checks_quotes_and_callouts() {
        assert_eq!(enter_on("- a|").as_deref(), Some("- a\n- |"));
        assert_eq!(enter_on("* a|").as_deref(), Some("* a\n* |"));
        assert_eq!(enter_on("  9. a|").as_deref(), Some("  9. a\n  10. |"));
        assert_eq!(enter_on("- [x] done|").as_deref(), Some("- [x] done\n- [ ] |"));
        assert_eq!(enter_on("> q|").as_deref(), Some("> q\n> |"));
        assert_eq!(enter_on("!warning w|").as_deref(), Some("!warning w\n!warning |"));
    }

    #[test]
    fn enter_splits_an_item_at_the_caret() {
        assert_eq!(enter_on("- ab|cd").as_deref(), Some("- ab\n- |cd"));
    }

    #[test]
    fn enter_on_an_empty_item_ends_the_list() {
        assert_eq!(enter_on("- a\n  - |").as_deref(), Some("- a\n|"));
        assert_eq!(enter_on("- [ ] |").as_deref(), Some("|"));
    }

    #[test]
    fn enter_on_plain_text_is_left_to_the_widget_but_keeps_indent_and_centring() {
        assert_eq!(enter_on("plain|"), None);
        assert_eq!(enter_on("# heading|"), None);
        assert_eq!(enter_on("    deep|").as_deref(), Some("    deep\n    |"));
        assert_eq!(enter_on("a|b {.center}").as_deref(), Some("a {.center}\n|b {.center}"));
    }

    #[test]
    fn enter_closes_an_open_code_fence_and_toggle() {
        assert_eq!(enter_on("```rust|").as_deref(), Some("```rust\n|\n```"));
        assert_eq!(enter_on("```|\n```"), None, "already closed");
        assert_eq!(enter_on("::: More|").as_deref(), Some("::: More\n|\n:::"));
        assert_eq!(enter_on("```\ncode|"), None, "inside code Enter is a newline");
    }

    #[test]
    fn typing_empty_brackets_at_line_start_makes_a_checklist_item() {
        let (text, selection) = at("[] |");
        assert_eq!(show(&after_typing(&text, selection).unwrap()), "- [ ] |");
        let (text, selection) = at("  [x] |");
        assert_eq!(show(&after_typing(&text, selection).unwrap()), "  - [x] |");
        let (text, selection) = at("a [] |");
        assert_eq!(after_typing(&text, selection), None);
    }

    #[test]
    fn tab_and_shift_tab_indent_every_touched_line() {
        let (text, selection) = at("«a\nb»");
        let indented = indent(&text, selection, IndentDirection::In);
        assert_eq!(indented.text, "  a\n  b");
        assert_eq!(indent(&indented.text, indented.selection, IndentDirection::Out).text, "a\nb");
        let deepest = format!("{}- x", " ".repeat(usize::from(MAX_INDENT) * INDENT_SPACES));
        assert_eq!(indent(&deepest, Selection::caret(deepest.len()), IndentDirection::In).text, deepest);
    }

    #[test]
    fn backspace_at_a_marker_removes_it_then_outdents() {
        let (text, selection) = at("  - |item");
        let once = backspace(&text, selection).unwrap();
        assert_eq!(show(&once), "  |item");
        assert_eq!(show(&backspace(&once.text, once.selection).unwrap()), "|item");
        let (text, selection) = at("|item");
        assert_eq!(backspace(&text, selection), None);
        let (text, selection) = at("# |Title");
        assert_eq!(show(&backspace(&text, selection).unwrap()), "|Title");
    }

    #[test]
    fn backspace_joining_onto_a_centred_line_drops_its_suffix() {
        let (text, selection) = at("a {.center}\n|b");
        assert_eq!(show(&backspace(&text, selection).unwrap()), "a|b");
    }

    #[test]
    fn mark_shortcuts_wrap_and_unwrap_the_selection() {
        let (text, selection) = at("say «hello »world");
        let bold = toggle_mark(&text, selection, InlineMark::Bold);
        assert_eq!(show(&bold), "say **«hello»** world");
        assert_eq!(show(&toggle_mark(&bold.text, bold.selection, InlineMark::Bold)), "say «hello» world");
        for mark in [InlineMark::Underline, InlineMark::Strike, InlineMark::Code, InlineMark::Highlight] {
            let wrapped = toggle_mark(&text, selection, mark);
            let unwrapped = toggle_mark(&wrapped.text, wrapped.selection, mark);
            assert_eq!(unwrapped.text, text, "{mark:?}");
        }
    }

    #[test]
    fn italic_and_bold_unwrap_separately_from_triple_stars() {
        let (text, selection) = at("***«x»***");
        assert_eq!(show(&toggle_mark(&text, selection, InlineMark::Italic)), "**«x»**");
        assert_eq!(show(&toggle_mark(&text, selection, InlineMark::Bold)), "*«x»*");
        let (text, selection) = at("**«x»**");
        assert_eq!(show(&toggle_mark(&text, selection, InlineMark::Italic)), "***«x»***");
    }

    #[test]
    fn a_mark_with_a_caret_wraps_the_word_or_waits_for_typing() {
        let (text, selection) = at("say hel|lo");
        let bold = toggle_mark(&text, selection, InlineMark::Bold);
        assert_eq!(show(&bold), "say **hel|lo**");
        assert_eq!(show(&toggle_mark(&bold.text, bold.selection, InlineMark::Bold)), "say hel|lo");
        // Outside a word nothing is inserted: an empty `****` would show as stars.
        let (text, selection) = at("say |");
        assert_eq!(show(&toggle_mark(&text, selection, InlineMark::Bold)), "say |");
    }

    #[test]
    fn text_typed_after_a_mark_with_a_caret_gets_the_mark() {
        let typed = wrap_typed("say hi", 4..6, &[InlineMark::Bold, InlineMark::Italic]);
        assert_eq!(show(&typed), "say ***hi|***");
    }

    /// Every caret and every selection of a few texts with markup.
    fn every_selection(text: &str) -> Vec<Selection> {
        let bounds: Vec<usize> = text.char_indices().map(|(i, _)| i).chain([text.len()]).collect();
        let mut all = Vec::new();
        for &a in &bounds {
            for &b in &bounds {
                all.push(Selection::new(a, b));
            }
        }
        all
    }

    #[test]
    fn no_format_ever_changes_what_shows() {
        use crate::color::palette::PaletteColor;
        let samples = [
            "plain words here",
            "a **bold** and *it* text",
            "*[Text](https://x.y)* end",
            "x `code **raw**` y",
            "[col]{color=red} and ~~gone~~",
            "# Head **b**\n- item *i*",
        ];
        let red = ColorRef::Palette { name: PaletteColor::Red };
        let marks = [
            InlineMark::Bold,
            InlineMark::Italic,
            InlineMark::Underline,
            InlineMark::Strike,
            InlineMark::Code,
            InlineMark::Highlight,
        ];
        for text in samples {
            let shown = visible_text(text);
            for selection in every_selection(text) {
                for mark in marks {
                    let edited = toggle_mark(text, selection, mark);
                    assert_eq!(visible_text(&edited.text), shown, "{mark:?} on {text:?} at {selection:?}: {}", edited.text);
                }
                for attribute in [ColorAttribute::Text, ColorAttribute::Highlight] {
                    let edited = set_color(text, selection, attribute, red);
                    assert_eq!(visible_text(&edited.text), shown, "colour on {text:?} at {selection:?}: {}", edited.text);
                }
                let edited = insert_link(text, selection);
                assert_eq!(visible_text(&edited.text), shown, "link on {text:?} at {selection:?}: {}", edited.text);
            }
        }
    }

    #[test]
    fn formatted_text_turned_into_code_loses_its_markup() {
        let (text, selection) = at("«a **b** c»");
        assert_eq!(show(&toggle_mark(&text, selection, InlineMark::Code)), "`«a b c»`");
    }

    #[test]
    fn arrows_never_stop_on_hidden_markers() {
        let text = "a**b**c";
        assert_eq!(snap_caret(text, 1, 2), 4, "right from before the stars passes them and the b");
        assert_eq!(snap_caret(text, 4, 5), 7, "right from after the b passes the stars and the c");
        assert_eq!(snap_caret(text, 7, 6), 6, "left from the end stops after the stars");
        assert_eq!(snap_caret(text, 6, 5), 3, "left again passes the stars and the b");
        assert_eq!(snap_caret(text, 0, 2), 3, "a click inside the stars goes to their nearer edge");
    }

    #[test]
    fn backspace_and_delete_remove_what_shows_and_leave_no_empty_markers() {
        let (text, selection) = at("**ab**|c");
        assert_eq!(show(&backspace(&text, selection).unwrap()), "**a**|c");
        let (text, selection) = at("x **b**|");
        assert_eq!(show(&backspace(&text, selection).unwrap()), "x |");
        let (text, selection) = at("**b|**");
        assert_eq!(show(&backspace(&text, selection).unwrap()), "|");
        let (text, selection) = at("a|**b**");
        assert_eq!(show(&delete_forward(&text, selection).unwrap()), "a|");
        let (text, selection) = at("plain|");
        assert_eq!(backspace(&text, selection), None, "no markup: the text field deletes as usual");
    }

    #[test]
    fn marks_over_several_lines_wrap_each_line_after_its_marker() {
        let (text, selection) = at("- «a\n- b»");
        assert_eq!(toggle_mark(&text, selection, InlineMark::Italic).text, "- *a*\n- *b*");
    }

    #[test]
    fn ctrl_k_wraps_text_in_a_link_or_an_address_in_a_link() {
        let (text, selection) = at("see «docs»");
        assert_eq!(show(&insert_link(&text, selection)), "see [docs|]()");
        let (text, selection) = at("«https://x.y»");
        assert_eq!(show(&insert_link(&text, selection)), "[https://x.y|](https://x.y)");
        let (text, selection) = at("see |");
        assert_eq!(show(&insert_link(&text, selection)), "see |", "nothing to link");
    }

    #[test]
    fn block_style_shortcuts_replace_the_marker_and_keep_indent() {
        let (text, selection) = at("  - it|em");
        let heading = set_block_style(&text, selection, BlockStyle::Heading(HeadingLevel::One));
        assert_eq!(show(&heading), "  # it|em");
        assert_eq!(set_block_style(&heading.text, heading.selection, BlockStyle::Small).text, "  -# item");
        assert_eq!(set_block_style(&heading.text, heading.selection, BlockStyle::Body).text, "  item");
        let (text, selection) = at("«a\nb\nc»");
        assert_eq!(set_block_style(&text, selection, BlockStyle::Numbered).text, "1. a\n2. b\n3. c");
    }

    #[test]
    fn ctrl_backslash_centres_and_uncentres() {
        let (text, selection) = at("tit|le");
        let centred = toggle_center(&text, selection);
        assert_eq!(show(&centred), "tit|le {.center}");
        assert_eq!(show(&toggle_center(&centred.text, centred.selection)), "tit|le");
    }

    #[test]
    fn pasted_markdown_keeps_its_markup_with_unix_lines_and_space_indents() {
        let (text, selection) = at("x|");
        let pasted = paste(&text, selection, "# T\r\n\t- **a**\r\n");
        assert_eq!(show(&pasted), "x# T\n  - **a**\n|");
    }

    #[test]
    fn the_caret_skips_hidden_markers() {
        let text = "a\n- bullet";
        // Clicking or arriving from the line above lands on the content.
        assert_eq!(snap_caret(text, 1, 2), 4);
        // Moving left from the content start goes to the end of the line above.
        assert_eq!(snap_caret(text, 4, 3), 1);
        let centred = "a {.center}\nb";
        assert_eq!(snap_caret(centred, 0, 5), 1);
        assert_eq!(snap_caret(centred, 1, 2), 12, "moving right leaves the line");
    }

    #[test]
    fn clicking_a_checkbox_or_toggle_flips_it_in_the_source() {
        assert_eq!(toggle_check("a\n  - [ ] b", 1).as_deref(), Some("a\n  - [x] b"));
        assert_eq!(toggle_check("- [x] b", 0).as_deref(), Some("- [ ] b"));
        assert_eq!(toggle_check("- b", 0), None);
        assert_eq!(toggle_fold("::: s\nx\n:::", 0).as_deref(), Some(":::+ s\nx\n:::"));
        assert_eq!(toggle_fold(":::+ s\n:::", 0).as_deref(), Some("::: s\n:::"));
    }
}

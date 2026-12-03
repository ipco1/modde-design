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

/// The part of a line's start that the editor never shows: indentation, and list, quote, callout and toggle
/// markers (drawn as bullets, boxes and bars instead). Heading and small-text markers are shown on the caret's line,
/// so only their indentation is here.
pub fn hidden_prefix(line: &LineInfo) -> Range<usize> {
    match line.kind {
        LineKind::Bullet(_)
        | LineKind::Numbered(_)
        | LineKind::Check { .. }
        | LineKind::Quote
        | LineKind::Callout(_)
        | LineKind::ToggleStart { .. }
        | LineKind::CodeLine => line.prefix(),
        LineKind::Paragraph(_)
        | LineKind::Heading(_)
        | LineKind::Divider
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

/// Keeps the caret out of hidden markup. `previous` is where it was last frame: moving left out of a line's start
/// goes to the end of the line above, moving right out of a hidden suffix goes to the next line's content.
pub fn snap_caret(text: &str, previous: usize, caret: usize) -> usize {
    let infos = lines(text);
    let index = line_at(&infos, caret);
    let line = &infos[index];
    let prefix = hidden_prefix(line);
    if caret < prefix.end && !prefix.is_empty() {
        let is_moving_left = previous > caret && previous <= line.range.end;
        if is_moving_left && index > 0 {
            return snap_caret(text, line.range.start, line.range.start - 1);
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
/// unwrapped; otherwise each line's selected text is wrapped (spaces at the edges stay outside). With a caret, an
/// empty pair is inserted around it, or removed if the caret sits in one.
pub fn toggle_mark(text: &str, selection: Selection, mark: InlineMark) -> Edited {
    let delimiter = mark.delimiter();
    if selection.is_caret() {
        let caret = selection.head;
        let is_in_empty_pair = text[..caret].ends_with(delimiter) && text[caret..].starts_with(delimiter);
        if is_in_empty_pair {
            let edited = replace(text, caret - delimiter.len()..caret + delimiter.len(), "");
            return Edited { text: edited, selection: Selection::caret(caret - delimiter.len()) };
        }
        let doubled = format!("{delimiter}{delimiter}");
        return insert(text, caret, &doubled, caret + delimiter.len());
    }
    let (start, end) = trim_range(text, selection.start(), selection.end());
    if let Some(edited) = unwrap_mark(text, start, end, mark) {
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
    let (start, end) = (selection.start(), selection.end());
    let selected = &text[start..end];
    let is_address = ["http://", "https://", "fc://"].iter().any(|scheme| selected.starts_with(scheme));
    if is_address && !selected.contains(char::is_whitespace) {
        let link = format!("[]({selected})");
        let edited = replace(text, start..end, &link);
        return Edited { text: edited, selection: Selection::caret(start + 1) };
    }
    let link = format!("[{selected}]()");
    let caret = start + link.len() - 1;
    Edited { text: replace(text, start..end, &link), selection: Selection::caret(caret) }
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
/// when it covers several. With a caret only, inserts an empty span with the caret inside, so typing comes out
/// coloured.
pub fn set_color(text: &str, selection: Selection, attribute: ColorAttribute, color: ColorRef) -> Edited {
    let suffix = format!("]{{{}={color}}}", attribute.key());
    if selection.is_caret() {
        let at = selection.head;
        let inserted = format!("[{suffix}");
        return insert(text, at, &inserted, at + 1);
    }
    let infos = lines(text);
    let mut edits = Vec::new();
    for line in &infos {
        let start = selection.start().max(line.content.start);
        let end = selection.end().min(line.content.end);
        let (start, end) = trim_range(text, start, end);
        if start < end {
            edits.push((start..start, "[".to_owned()));
            edits.push((end..end, suffix.clone()));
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

        let (text, selection) = at("say |");
        let mint = ColorRef::Palette { name: PaletteColor::Mint };
        let edited = set_color(&text, selection, ColorAttribute::Highlight, mint);
        assert_eq!(show(&edited), "say [|]{highlight=mint}", "a caret gets an empty span to type into");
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
    fn a_mark_with_a_caret_inserts_or_removes_an_empty_pair() {
        let (text, selection) = at("a|");
        let pair = toggle_mark(&text, selection, InlineMark::Bold);
        assert_eq!(show(&pair), "a**|**");
        assert_eq!(show(&toggle_mark(&pair.text, pair.selection, InlineMark::Bold)), "a|");
    }

    #[test]
    fn marks_over_several_lines_wrap_each_line_after_its_marker() {
        let (text, selection) = at("- «a\n- b»");
        assert_eq!(toggle_mark(&text, selection, InlineMark::Italic).text, "- *a*\n- *b*");
    }

    #[test]
    fn ctrl_k_wraps_text_in_a_link_or_an_address_in_a_link() {
        let (text, selection) = at("see «docs»");
        assert_eq!(show(&insert_link(&text, selection)), "see [docs](|)");
        let (text, selection) = at("«https://x.y»");
        assert_eq!(show(&insert_link(&text, selection)), "[|](https://x.y)");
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

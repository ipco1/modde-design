//! The rich-text editor (DR6.5): an egui `TextEdit` over the Markdown source that looks formatted while typing.
//!
//! How it works:
//! - The `TextEdit` edits the source string itself. Its layouter returns [`layout`] in [`Mode::Edit`], so the
//!   source shows formatted, with its inline markup (`**`, backticks, link addresses) and its block markers always
//!   hidden: no Markdown shows, around the caret either (owner, 2026-12-03). Typing `# `, `**b**` or pasting
//!   Markdown needs no conversion: the text already is the format.
//! - Keys that do more than insert a character (Enter in a list, Tab, Backspace and Delete next to markup, the
//!   formatting shortcuts, paste) are taken out of egui's input before the `TextEdit` sees them and applied with
//!   `fc_core::richtext::edit`, pure functions with their own tests. Backspace and Delete remove the character that
//!   shows and never leave an empty `****`.
//! - Ctrl+B and the other marks with a caret inside a word format the word; elsewhere the mark waits and the next
//!   typed text gets it (`edit::wrap_typed`).
//! - After the `TextEdit` runs, `[] ` turns into a checklist item (`edit::after_typing`), and a caret that moved
//!   into hidden markup is put back on the text (`edit::snap_caret`); an arrow key steps over hidden markup in one
//!   press.
//!
//! - With a [`CompletionSource`], typing `@`, `/` or `:` opens the popup under the caret (`popup.rs`): people,
//!   commands, emoji, boards and items to link to.
//! - Focus stays in the editor while the pointer is over its popup or over a layer the caller names with
//!   [`RichEditor::keeps_focus_over`] (a formatting toolbar), so clicking them doesn't end editing.
//!
//! The editor lays out at the card's exact zoom with the rows of its own layout at the reference scale
//! (`rows.rs`), as a card at rest draws its text, so text doesn't move when editing starts.

use super::layout::{LayoutParams, Mode, Pin, RichLayout, layout, layout_pinned};
use super::rows::{REFERENCE_SCALE, RowSnap};
use super::popup::{self, CompletionSource, PopupFrame, PopupState};
use eframe::egui::text::{CCursor, CCursorRange, Galley};
use eframe::egui::text_edit::TextEditState;
use eframe::egui::{self, Event, Key, LayerId, Rect, Shape, SurrenderFocusOn, TextBuffer};
use fc_core::richtext::HeadingLevel;
use fc_core::richtext::edit::{self, BlockStyle, Edited, IndentDirection, InlineMark, Selection};
use std::sync::Arc;

/// What a shortcut does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EditAction {
    Mark(InlineMark),
    Link,
    Block(BlockStyle),
    Center,
    Indent(IndentDirection),
    Enter,
    Backspace,
    Delete,
}

/// One keyboard shortcut of the editor. `Ctrl` is Cmd on macOS.
struct Shortcut {
    key: Key,
    needs_command: bool,
    needs_shift: bool,
    action: EditAction,
}

const fn shortcut(key: Key, needs_command: bool, needs_shift: bool, action: EditAction) -> Shortcut {
    Shortcut { key, needs_command, needs_shift, action }
}

/// The editor's keys (spec appendix A and Milanote's text shortcuts, docs/research/milanote.md).
const SHORTCUTS: [Shortcut; 14] = [
    shortcut(Key::B, true, false, EditAction::Mark(InlineMark::Bold)),
    shortcut(Key::I, true, false, EditAction::Mark(InlineMark::Italic)),
    shortcut(Key::U, true, false, EditAction::Mark(InlineMark::Underline)),
    shortcut(Key::X, true, true, EditAction::Mark(InlineMark::Strike)),
    shortcut(Key::J, true, false, EditAction::Mark(InlineMark::Highlight)),
    shortcut(Key::K, true, false, EditAction::Link),
    shortcut(Key::Num1, true, true, EditAction::Block(BlockStyle::Heading(HeadingLevel::One))),
    shortcut(Key::Num2, true, true, EditAction::Block(BlockStyle::Heading(HeadingLevel::Two))),
    shortcut(Key::Num0, true, true, EditAction::Block(BlockStyle::Body)),
    shortcut(Key::Num9, true, true, EditAction::Block(BlockStyle::Small)),
    shortcut(Key::Backslash, true, false, EditAction::Center),
    shortcut(Key::Tab, false, false, EditAction::Indent(IndentDirection::In)),
    shortcut(Key::Tab, false, true, EditAction::Indent(IndentDirection::Out)),
    shortcut(Key::Enter, false, false, EditAction::Enter),
];

/// What one frame of the editor did.
pub struct EditorOutput {
    pub response: egui::Response,
    /// The source changed this frame (typing, a shortcut, a paste).
    pub changed: bool,
    /// Height of the text in world units, for cards whose height follows their text (DR5.1.2).
    pub height: f32,
    /// The layout this frame drew and where its top-left corner is on screen, so the caller can paint on the text
    /// (a video's poster, a line through a broken link).
    pub drawn: Option<DrawnText>,
}

/// The text as the editor drew it this frame.
pub struct DrawnText {
    pub layout: Arc<RichLayout>,
    /// Screen position of the layout's origin (points).
    pub origin: egui::Pos2,
}

/// The editor widget. Show it where the card's text is; the caller turns `changed` into a model command.
pub struct RichEditor<'a> {
    id: egui::Id,
    source: &'a mut String,
    params: LayoutParams,
    hint: Option<&'a str>,
    completions: Option<&'a dyn CompletionSource>,
    is_document: bool,
    keeps_focus_over: Vec<LayerId>,
}

/// The last layout, kept in egui's memory so an unchanged frame doesn't lay out again.
#[derive(Clone)]
struct Memo {
    source: String,
    caret: usize,
    params: LayoutParams,
    layout: Arc<RichLayout>,
    /// The same text at [`REFERENCE_SCALE`], whose rows `layout` keeps; kept while only the zoom changes.
    reference: Arc<RichLayout>,
}

impl<'a> RichEditor<'a> {
    pub fn new(id: egui::Id, source: &'a mut String, params: LayoutParams) -> Self {
        let keeps_focus_over = Vec::new();
        RichEditor { id, source, params, hint: None, completions: None, is_document: false, keeps_focus_over }
    }

    /// Opens the `@`, `/` and `:` popup with choices from `source` (DR6.6, DR6.7, DR6.9).
    pub fn completions(mut self, source: &'a dyn CompletionSource) -> Self {
        self.completions = Some(source);
        self
    }

    /// The text is a document's: the `/` menu also offers toggles and tables.
    pub fn document(mut self, is_document: bool) -> Self {
        self.is_document = is_document;
        self
    }

    /// Clicks on this layer (a toolbar the caller draws) don't take the focus from the editor.
    pub fn keeps_focus_over(mut self, layer: LayerId) -> Self {
        self.keeps_focus_over.push(layer);
        self
    }

    /// Placeholder shown while the text is empty (DR5.1: "Start typing…").
    pub fn hint(mut self, hint: &'a str) -> Self {
        self.hint = Some(hint);
        self
    }

    pub fn show(self, ui: &mut egui::Ui) -> EditorOutput {
        let RichEditor { id, source, params, hint, completions, is_document, keeps_focus_over } = self;
        let ctx = ui.ctx().clone();
        let previous = TextEditState::load(&ctx, id).and_then(|state| state.cursor.char_range());
        let mut changed = false;
        let has_focus = ctx.memory(|memory| memory.has_focus(id));
        let popup_keys = if has_focus && completions.is_some() {
            popup::take_keys(ui, &PopupState::load(&ctx, id))
        } else {
            popup::PopupKeys::default()
        };
        if has_focus {
            let selection = previous.map_or(Selection::caret(source.len()), |range| to_selection(source, range));
            let (edited, pending) = take_editing_keys(ui, source, selection);
            if let Some(edited) = edited {
                *source = edited.text;
                store_selection(&ctx, id, source, edited.selection);
                changed = true;
            }
            for (mark, at) in pending {
                toggle_pending_mark(&ctx, id, mark, at);
            }
        }
        let caret = TextEditState::load(&ctx, id)
            .and_then(|state| state.cursor.char_range())
            .map_or(0, |range| byte_at_char(source, range.primary.index.0));
        let length_before = source.len();

        let mut laid_out: Option<Arc<RichLayout>> = None;
        let mut layouter = |ui: &egui::Ui, text: &dyn TextBuffer, _wrap_width: f32| -> Arc<Galley> {
            let layout = memoized_layout(ui.ctx(), id, text.as_str(), caret, &params);
            let galley = layout.galley.clone();
            laid_out = Some(layout);
            galley
        };
        let behind = ui.painter().add(Shape::Noop);
        let text_edit = egui::TextEdit::multiline(source)
            .id(id)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .desired_width(params.width * params.scale)
            .desired_rows(1)
            .lock_focus(true)
            .layouter(&mut layouter);
        let mut layers = keeps_focus_over;
        layers.push(popup::layer(id));
        let output = show_keeping_focus(ui, text_edit, &layers);
        let height = laid_out.as_ref().map_or(0.0, |layout| layout.height());
        if let Some(layout) = &laid_out {
            ui.painter().set(behind, layout.behind_shape(output.galley_pos, 1.0));
            layout.paint_in_front(ui.painter(), output.galley_pos, 1.0);
        }

        // egui's own hint text is laid out in the default font at the editor's width times the zoom, so zoomed out it
        // wrapped one or two letters per line (QA 0.1.5b H5). The hint goes through the card's own layout instead.
        if let Some(hint) = hint.filter(|_| source.is_empty()) {
            paint_hint(ui, id, hint, &params, output.galley_pos);
        }
        let typed = output.response.changed();
        changed |= typed;
        if let Some(range) = output.cursor_range {
            let selection = to_selection(source, range);
            let pending = take_pending_marks(&ctx, id, caret);
            let typed_range = caret..selection.head;
            let is_insert = typed
                && selection.is_caret()
                && selection.head > caret
                && source.len() == length_before + typed_range.len();
            if is_insert && !pending.is_empty() {
                let edited = edit::wrap_typed(source, typed_range, &pending);
                *source = edited.text;
                store_selection(&ctx, id, source, edited.selection);
            } else if !typed && !pending.is_empty() && selection.head == caret {
                // Nothing typed yet and the caret hasn't moved: the marks keep waiting.
                for mark in pending {
                    toggle_pending_mark(&ctx, id, mark, caret);
                }
            } else if typed && let Some(edited) = edit::after_typing(source, selection) {
                *source = edited.text;
                store_selection(&ctx, id, source, edited.selection);
            } else if !typed && selection.is_caret() {
                let from = previous.map_or(selection.head, |previous| byte_at_char(source, previous.primary.index.0));
                let snapped = edit::snap_caret(source, from, selection.head);
                if snapped != selection.head {
                    store_selection(&ctx, id, source, Selection::caret(snapped));
                    ctx.request_repaint();
                }
            }
        }
        if let Some(source_of_choices) = completions {
            let caret = caret_byte(&ctx, id, source);
            let caret_rect = caret_rect(&output.galley, output.galley_pos, source, caret);
            let frame = PopupFrame {
                id,
                text: source,
                caret,
                caret_rect,
                source: source_of_choices,
                is_document,
                has_focus: output.response.response.has_focus(),
            };
            if let Some(edited) = popup::show(ui, &frame, popup_keys) {
                *source = edited.text;
                store_selection(&ctx, id, source, edited.selection);
                changed = true;
                ctx.request_repaint();
            }
        }
        let drawn = laid_out.map(|layout| DrawnText { layout, origin: output.galley_pos });
        EditorOutput { response: output.response.response, changed, height, drawn }
    }
}

/// Width a placeholder is laid out at (world units): it is a short line that never wraps, whatever the card's width
/// or the zoom.
const HINT_WIDTH: f32 = 10_000.0;

/// The placeholder of an empty editor, laid out like the card's text (its font, size and zoom) in the weak text colour.
fn paint_hint(ui: &egui::Ui, id: egui::Id, hint: &str, params: &LayoutParams, at: egui::Pos2) {
    let wide = LayoutParams { width: HINT_WIDTH, ..params.clone() };
    let layout = memoized_layout(ui.ctx(), id.with("hint"), hint, 0, &wide);
    ui.painter().galley_with_override_text_color(at, layout.galley.clone(), ui.visuals().weak_text_color());
}

/// Shows the `TextEdit`, without losing focus to a click on one of `layers`.
fn show_keeping_focus(ui: &mut egui::Ui, text_edit: egui::TextEdit<'_>, layers: &[LayerId]) -> egui::text_edit::TextEditOutput {
    let ctx = ui.ctx().clone();
    let pointer_layer = ctx.pointer_interact_pos().and_then(|pos| ctx.layer_id_at(pos));
    let is_over_own_layer = pointer_layer.is_some_and(|layer| layers.contains(&layer));
    let surrender_focus_on = ctx.options(|options| options.input_options.surrender_focus_on);
    if is_over_own_layer {
        ctx.options_mut(|options| options.input_options.surrender_focus_on = SurrenderFocusOn::Never);
    }
    let output = text_edit.show(ui);
    ctx.options_mut(|options| options.input_options.surrender_focus_on = surrender_focus_on);
    output
}

/// The caret's box on screen.
fn caret_rect(galley: &Galley, galley_pos: egui::Pos2, text: &str, caret: usize) -> Rect {
    galley.pos_from_cursor(CCursor::new(char_at_byte(text, caret))).translate(galley_pos.to_vec2())
}

/// The caret of editor `id` as a byte offset into `text` (the end when it has none yet).
pub fn caret_byte(ctx: &egui::Context, id: egui::Id, text: &str) -> usize {
    let range = TextEditState::load(ctx, id).and_then(|state| state.cursor.char_range());
    range.map_or(text.len(), |range| byte_at_char(text, range.primary.index.0))
}

/// Applies a mark as Ctrl+B does, for the toolbar's buttons: through `edit::toggle_mark`, and with a caret outside a
/// word the mark waits for the next typed text instead of inserting an empty pair that would show as stars.
pub fn toggle_mark(ctx: &egui::Context, id: egui::Id, source: &mut String, mark: InlineMark) -> bool {
    let range = TextEditState::load(ctx, id).and_then(|state| state.cursor.char_range());
    let selection = range.map_or(Selection::caret(source.len()), |range| to_selection(source, range));
    let edited = edit::toggle_mark(source, selection, mark);
    if selection.is_caret() && edited.text == *source {
        toggle_pending_mark(ctx, id, mark, selection.head);
        return false;
    }
    store_selection(ctx, id, &edited.text, edited.selection);
    *source = edited.text;
    true
}

/// The marks waiting for typed text in editor `id`, and the caret (byte) they were picked at.
type PendingMarks = (Vec<InlineMark>, usize);

fn pending_marks_id(id: egui::Id) -> egui::Id {
    id.with("pending_marks")
}

/// Adds `mark` to the marks waiting at `at`, or takes it away when it is already waiting (a second Ctrl+B).
fn toggle_pending_mark(ctx: &egui::Context, id: egui::Id, mark: InlineMark, at: usize) {
    ctx.data_mut(|data| {
        let pending = data.get_temp_mut_or_default::<PendingMarks>(pending_marks_id(id));
        if pending.1 != at {
            *pending = (Vec::new(), at);
        }
        match pending.0.iter().position(|waiting| *waiting == mark) {
            Some(index) => {
                pending.0.remove(index);
            }
            None => pending.0.push(mark),
        }
    });
}

/// The marks waiting at `caret`, removed from the editor. Marks picked elsewhere (the caret moved since) are dropped.
fn take_pending_marks(ctx: &egui::Context, id: egui::Id, caret: usize) -> Vec<InlineMark> {
    let pending = ctx.data_mut(|data| data.remove_temp::<PendingMarks>(pending_marks_id(id)));
    pending.filter(|(_, at)| *at == caret).map(|(marks, _)| marks).unwrap_or_default()
}

/// Whether `mark` waits for the next typed text in editor `id` (the toolbar shows its button on).
pub fn is_mark_pending(ctx: &egui::Context, id: egui::Id, mark: InlineMark) -> bool {
    ctx.data(|data| data.get_temp::<PendingMarks>(pending_marks_id(id))).is_some_and(|(marks, _)| marks.contains(&mark))
}

/// The selection of editor `id` in `source`, in byte offsets: a caret at the end when the editor has none yet.
pub fn selection(ctx: &egui::Context, id: egui::Id, source: &str) -> Selection {
    let range = TextEditState::load(ctx, id).and_then(|state| state.cursor.char_range());
    range.map_or(Selection::caret(source.len()), |range| to_selection(source, range))
}

/// Applies `edit` to the selection of editor `id` in `source`, as a toolbar button does. Returns true when the text
/// changed.
pub fn edit_source(
    ctx: &egui::Context,
    id: egui::Id,
    source: &mut String,
    edit: impl FnOnce(&str, Selection) -> Edited,
) -> bool {
    let edited = edit(source, selection(ctx, id, source));
    store_selection(ctx, id, &edited.text, edited.selection);
    let is_changed = edited.text != *source;
    *source = edited.text;
    is_changed
}

/// Puts the caret of editor `id` at char `index`, for the next time it shows.
pub fn place_caret(ctx: &egui::Context, id: egui::Id, index: usize) {
    let mut state = TextEditState::load(ctx, id).unwrap_or_default();
    state.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(index))));
    state.store(ctx, id);
}

/// Opens the emoji picker at the caret of editor `id` (the toolbar's emoji button, DR6.9).
pub fn open_emoji_picker(ctx: &egui::Context, id: egui::Id, source: &str) {
    popup::open_emoji_picker(ctx, id, caret_byte(ctx, id, source));
}

fn memoized_layout(
    ctx: &egui::Context,
    id: egui::Id,
    text: &str,
    caret: usize,
    params: &LayoutParams,
) -> Arc<RichLayout> {
    let caret = text.floor_char_boundary(caret);
    let memo_id = id.with("rich_text_layout");
    let memo: Option<Memo> = ctx.data(|data| data.get_temp(memo_id));
    let is_same_text = |memo: &Memo| memo.caret == caret && memo.source == text;
    if let Some(memo) = &memo
        && is_same_text(memo)
        && memo.params == *params
    {
        return memo.layout.clone();
    }
    let mode = Mode::Edit { caret };
    let at_reference = LayoutParams { scale: REFERENCE_SCALE, ..params.clone() };
    // Only the zoom changed: the reference still holds.
    let keeps_reference = |memo: &Memo| {
        let memo_at_reference = LayoutParams { scale: REFERENCE_SCALE, ..memo.params.clone() };
        is_same_text(memo) && memo_at_reference == at_reference
    };
    let reference = match memo.filter(keeps_reference) {
        Some(memo) => memo.reference,
        None => Arc::new(layout(ctx, text, &at_reference, mode)),
    };
    let laid_out = if params.scale == REFERENCE_SCALE {
        reference.clone()
    } else {
        match reference.row_plan() {
            Some(plan) => {
                let pin = Pin { plan: &plan, snap: RowSnap::ToPixels };
                Arc::new(layout_pinned(ctx, text, params, mode, pin))
            }
            None => Arc::new(layout(ctx, text, params, mode)),
        }
    };
    let memo = Memo { source: text.to_owned(), caret, params: params.clone(), layout: laid_out.clone(), reference };
    ctx.data_mut(|data| data.insert_temp(memo_id, memo));
    laid_out
}

/// Applies this frame's shortcut and paste events, in order, and removes them from egui's input. Stops at the
/// first event the `TextEdit` handles itself (typing, arrows), so edits keep their order.
/// The editing shortcuts in this frame's keys, applied in order. Also returns the marks picked with a caret outside
/// a word, which wait for the next typed text ([`toggle_pending_mark`]).
fn take_editing_keys(ui: &mut egui::Ui, source: &str, selection: Selection) -> (Option<Edited>, Vec<(InlineMark, usize)>) {
    let mut current: Option<Edited> = None;
    let mut pending = Vec::new();
    ui.input_mut(|input| {
        let mut index = 0;
        while index < input.events.len() {
            let text = current.as_ref().map_or(source, |edited| edited.text.as_str());
            let selection = current.as_ref().map_or(selection, |edited| edited.selection);
            let edited = match &input.events[index] {
                Event::Paste(pasted) => Some(edit::paste(text, selection, pasted)),
                Event::Key { key, physical_key, pressed: true, modifiers, .. } => {
                    let action = action_for(*key, *physical_key, *modifiers);
                    let Some(action) = action else {
                        if is_text_edit_key(*key) {
                            return;
                        }
                        index += 1;
                        continue;
                    };
                    let Some(edited) = apply(action, text, selection) else { return };
                    if let EditAction::Mark(mark) = action
                        && selection.is_caret()
                        && edited.text == text
                    {
                        pending.push((mark, selection.head));
                    }
                    Some(edited)
                }
                Event::Text(_) | Event::Cut | Event::Copy => return,
                _ => None,
            };
            match edited {
                Some(edited) => {
                    current = Some(edited);
                    input.events.remove(index);
                }
                None => index += 1,
            }
        }
    });
    (current, pending)
}

/// Keys the `TextEdit` acts on by itself; an editing shortcut after one of them waits for the next frame's order.
fn is_text_edit_key(key: Key) -> bool {
    !matches!(key, Key::Escape)
}

fn action_for(key: Key, physical_key: Option<Key>, modifiers: egui::Modifiers) -> Option<EditAction> {
    if key == Key::Backspace && modifiers.is_none() {
        return Some(EditAction::Backspace);
    }
    if key == Key::Delete && modifiers.is_none() {
        return Some(EditAction::Delete);
    }
    SHORTCUTS
        .iter()
        .find(|shortcut| {
            let is_key = key == shortcut.key || physical_key == Some(shortcut.key);
            let is_command = modifiers.command == shortcut.needs_command && !modifiers.alt;
            is_key && is_command && modifiers.shift == shortcut.needs_shift
        })
        .map(|shortcut| shortcut.action)
}

/// The edit for an action; `None` leaves the key to the `TextEdit` (Enter on plain text, an ordinary Backspace).
fn apply(action: EditAction, text: &str, selection: Selection) -> Option<Edited> {
    match action {
        EditAction::Mark(mark) => Some(edit::toggle_mark(text, selection, mark)),
        EditAction::Link => Some(edit::insert_link(text, selection)),
        EditAction::Block(style) => Some(edit::set_block_style(text, selection, style)),
        EditAction::Center => Some(edit::toggle_center(text, selection)),
        EditAction::Indent(direction) => Some(edit::indent(text, selection, direction)),
        EditAction::Enter => edit::enter(text, selection),
        EditAction::Backspace => edit::backspace(text, selection),
        EditAction::Delete => edit::delete_forward(text, selection),
    }
}

fn store_selection(ctx: &egui::Context, id: egui::Id, text: &str, selection: Selection) {
    let mut state = TextEditState::load(ctx, id).unwrap_or_default();
    let range = CCursorRange {
        primary: CCursor::new(char_at_byte(text, selection.head)),
        secondary: CCursor::new(char_at_byte(text, selection.anchor)),
        h_pos: None,
    };
    state.cursor.set_char_range(Some(range));
    state.store(ctx, id);
}

fn to_selection(text: &str, range: CCursorRange) -> Selection {
    Selection::new(byte_at_char(text, range.secondary.index.0), byte_at_char(text, range.primary.index.0))
}

/// Byte offset of char `index` (the end of the text past the last char).
fn byte_at_char(text: &str, index: usize) -> usize {
    text.char_indices().nth(index).map_or(text.len(), |(byte, _)| byte)
}

fn char_at_byte(text: &str, byte: usize) -> usize {
    text[..text.floor_char_boundary(byte)].chars().count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_match_with_ctrl_and_shift_as_listed() {
        let ctrl = egui::Modifiers::COMMAND;
        let ctrl_shift = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
        assert_eq!(action_for(Key::B, None, ctrl), Some(EditAction::Mark(InlineMark::Bold)));
        assert_eq!(action_for(Key::X, None, ctrl_shift), Some(EditAction::Mark(InlineMark::Strike)));
        assert_eq!(action_for(Key::X, None, ctrl), None, "Ctrl+X stays cut");
        assert_eq!(
            action_for(Key::Exclamationmark, Some(Key::Num1), ctrl_shift),
            Some(EditAction::Block(BlockStyle::Heading(HeadingLevel::One))),
            "Shift+1 reads as `!` on most layouts; the physical key still matches"
        );
        assert_eq!(action_for(Key::Tab, None, egui::Modifiers::SHIFT), Some(EditAction::Indent(IndentDirection::Out)));
        assert_eq!(action_for(Key::Enter, None, egui::Modifiers::SHIFT), None, "Shift+Enter is a plain newline");
    }

    #[test]
    fn char_and_byte_offsets_convert_both_ways() {
        let text = "aé€b";
        for (chars, bytes) in [(0, 0), (1, 1), (2, 3), (3, 6), (4, 7)] {
            assert_eq!(byte_at_char(text, chars), bytes);
            assert_eq!(char_at_byte(text, bytes), chars);
        }
    }
}

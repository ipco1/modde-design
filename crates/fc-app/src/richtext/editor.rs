//! The rich-text editor (DR6.5): an egui `TextEdit` over the Markdown source that looks formatted while typing.
//!
//! How it works:
//! - The `TextEdit` edits the source string itself. Its layouter returns [`layout`] in [`Mode::Edit`], so the
//!   source shows formatted, with its markup hidden except around the caret. Typing `# `, `**b**` or pasting
//!   Markdown needs no conversion: the text already is the format.
//! - Keys that do more than insert a character (Enter in a list, Tab, Backspace on a marker, the formatting
//!   shortcuts, paste) are taken out of egui's input before the `TextEdit` sees them and applied with
//!   `fc_core::richtext::edit`, pure functions with their own tests.
//! - After the `TextEdit` runs, `[] ` turns into a checklist item (`edit::after_typing`), and a caret that moved
//!   into hidden markup is put back on the text (`edit::snap_caret`).
//!
//! The editor lays out at the card's zoom step (see `cache.rs`), so text doesn't move when editing starts.

use super::cache::{scale_step, step_scale};
use super::layout::{LayoutParams, Mode, RichLayout, layout};
use eframe::egui::text::{CCursor, CCursorRange, Galley};
use eframe::egui::text_edit::TextEditState;
use eframe::egui::{self, Event, Key, Shape, TextBuffer};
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
}

/// The editor widget. Show it where the card's text is; the caller turns `changed` into a model command.
pub struct RichEditor<'a> {
    id: egui::Id,
    source: &'a mut String,
    params: LayoutParams,
    hint: Option<&'a str>,
}

/// The last layout, kept in egui's memory so an unchanged frame doesn't lay out again.
#[derive(Clone)]
struct Memo {
    source: String,
    caret: usize,
    params: LayoutParams,
    layout: Arc<RichLayout>,
}

impl<'a> RichEditor<'a> {
    pub fn new(id: egui::Id, source: &'a mut String, params: LayoutParams) -> Self {
        let snapped = LayoutParams { scale: step_scale(scale_step(params.scale)), ..params };
        RichEditor { id, source, params: snapped, hint: None }
    }

    /// Placeholder shown while the text is empty (DR5.1: "Start typing…").
    pub fn hint(mut self, hint: &'a str) -> Self {
        self.hint = Some(hint);
        self
    }

    pub fn show(self, ui: &mut egui::Ui) -> EditorOutput {
        let RichEditor { id, source, params, hint } = self;
        let ctx = ui.ctx().clone();
        let previous = TextEditState::load(&ctx, id).and_then(|state| state.cursor.char_range());
        let mut changed = false;
        if ctx.memory(|memory| memory.has_focus(id)) {
            let selection = previous.map_or(Selection::caret(source.len()), |range| to_selection(source, range));
            if let Some(edited) = take_editing_keys(ui, source, selection) {
                *source = edited.text;
                store_selection(&ctx, id, source, edited.selection);
                changed = true;
            }
        }
        let caret = TextEditState::load(&ctx, id)
            .and_then(|state| state.cursor.char_range())
            .map_or(0, |range| byte_at_char(source, range.primary.index.0));

        let mut laid_out: Option<Arc<RichLayout>> = None;
        let mut layouter = |ui: &egui::Ui, text: &dyn TextBuffer, _wrap_width: f32| -> Arc<Galley> {
            let layout = memoized_layout(ui.ctx(), id, text.as_str(), caret, &params);
            let galley = layout.galley.clone();
            laid_out = Some(layout);
            galley
        };
        let behind = ui.painter().add(Shape::Noop);
        let mut text_edit = egui::TextEdit::multiline(source)
            .id(id)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .desired_width(params.width * params.scale)
            .desired_rows(1)
            .lock_focus(true)
            .layouter(&mut layouter);
        if let Some(hint) = hint {
            text_edit = text_edit.hint_text(hint);
        }
        let output = text_edit.show(ui);
        let height = laid_out.as_ref().map_or(0.0, |layout| layout.height());
        if let Some(layout) = &laid_out {
            ui.painter().set(behind, layout.behind_shape(output.galley_pos, 1.0));
            layout.paint_in_front(ui.painter(), output.galley_pos, 1.0);
        }

        let typed = output.response.changed();
        changed |= typed;
        if let Some(range) = output.cursor_range {
            let selection = to_selection(source, range);
            if typed && let Some(edited) = edit::after_typing(source, selection) {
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
        EditorOutput { response: output.response.response, changed, height }
    }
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
    if let Some(memo) = memo
        && memo.caret == caret
        && memo.params == *params
        && memo.source == text
    {
        return memo.layout;
    }
    let layout = Arc::new(layout(ctx, text, params, Mode::Edit { caret }));
    let memo = Memo { source: text.to_owned(), caret, params: params.clone(), layout: layout.clone() };
    ctx.data_mut(|data| data.insert_temp(memo_id, memo));
    layout
}

/// Applies this frame's shortcut and paste events, in order, and removes them from egui's input. Stops at the
/// first event the `TextEdit` handles itself (typing, arrows), so edits keep their order.
fn take_editing_keys(ui: &mut egui::Ui, source: &str, selection: Selection) -> Option<Edited> {
    let mut current: Option<Edited> = None;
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
    current
}

/// Keys the `TextEdit` acts on by itself; an editing shortcut after one of them waits for the next frame's order.
fn is_text_edit_key(key: Key) -> bool {
    !matches!(key, Key::Escape)
}

fn action_for(key: Key, physical_key: Option<Key>, modifiers: egui::Modifiers) -> Option<EditAction> {
    if key == Key::Backspace && modifiers.is_none() {
        return Some(EditAction::Backspace);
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

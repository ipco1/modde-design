//! The fields of an open table: the cell editor, the title and column name composer, and the choices shown under
//! a selected status, tags or person cell.
//!
//! A text cell is edited as rich text (`RichEditor`: Ctrl+B, `**bold**` and the rest of DR6's inline marks); other
//! cells in a plain field, read back in the user's region when stored (`open::commit_cell`). Enter, Tab and Escape
//! are taken out of the input before the field sees them, so they move between cells instead of typing.

use super::look::{CELL_FONT, HEADER_FONT, TITLE_FONT};
use super::open::{self, Composer, Frame, OpenState, Step};
use crate::canvas::paint::Fonts;
use crate::canvas::rich_card::{self, RichContext, TextStyle};
use crate::richtext::editor::RichEditor;
use crate::richtext::layout::LayoutParams;
use crate::richtext::look::Weight;
use crate::theme;
use eframe::egui::{self, EventFilter, Key, Rect, Response, Stroke, UiBuilder, vec2};
use fc_core::Command;
use fc_core::kinds::table::cell::{self, TAG_SEPARATOR};
use fc_core::kinds::table::{TableColumnUpdate, TableUpdate};
use fc_core::kinds::{ColumnKind, TableCommand};
use crate::i18n::tr;

/// Outline of an open field (screen points).
const FIELD_OUTLINE: f32 = 2.0;
/// Width of the choices list under a cell (screen points).
const CHOICES_WIDTH: f32 = 180.0;
/// Most choices listed; the rest are typed.
const MAX_CHOICES_SHOWN: usize = 40;

/// The open field of this frame (the cell editor or a composer), if any.
pub fn show(
    ui: &mut egui::Ui,
    frame: &Frame<'_>,
    state: &mut OpenState,
    buffer: &mut String,
    commands: &mut Vec<Command>,
) -> Option<Response> {
    if state.is_editing_cell {
        return show_cell_editor(ui, frame, state, buffer, commands);
    }
    if state.composer.is_some() {
        return show_composer(ui, frame, state, buffer, commands);
    }
    None
}

/// The keys that leave the field this frame, taken out of the input.
struct LeavingKeys {
    enter: Option<egui::Modifiers>,
    tab: Option<egui::Modifiers>,
    is_escape: bool,
}

impl LeavingKeys {
    fn take(ui: &mut egui::Ui, has_focus: bool) -> Self {
        if !has_focus {
            return LeavingKeys { enter: None, tab: None, is_escape: false };
        }
        LeavingKeys {
            enter: open::take_key(ui, Key::Enter),
            tab: open::take_key(ui, Key::Tab),
            is_escape: open::take_key(ui, Key::Escape).is_some(),
        }
    }
}

fn show_cell_editor(
    ui: &mut egui::Ui,
    frame: &Frame<'_>,
    state: &mut OpenState,
    buffer: &mut String,
    commands: &mut Vec<Command>,
) -> Option<Response> {
    let at = state.selected?;
    let Some((row, column)) = frame.index(at) else {
        state.is_editing_cell = false;
        return None;
    };
    let local = frame.layout().cell_rect(row, column)?;
    let rect = frame.card.to_screen(local);
    ui.painter().rect_filled(rect, 0.0, theme::bg_panel());
    ui.painter().rect_stroke(rect, 0.0, Stroke::new(FIELD_OUTLINE, theme::accent()), egui::StrokeKind::Inside);
    let field_rect = frame.card.to_screen(open::cell_field(local));
    let editor_id = open::state_id(frame.item.id).with(("cell", at.row, at.column));
    let has_focus = ui.ctx().memory(|memory| memory.has_focus(editor_id));
    let keys = LeavingKeys::take(ui, has_focus);
    let response = if frame.table.columns[column].kind == ColumnKind::Text {
        rich_field(ui, frame, editor_id, field_rect, buffer)
    } else {
        plain_field(ui, frame, editor_id, field_rect, buffer, "")
    };
    let filter = EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true };
    ui.ctx().memory_mut(|memory| memory.set_focus_lock_filter(editor_id, filter));
    if state.focus_field {
        response.request_focus();
        state.focus_field = false;
        return Some(response);
    }
    if keys.is_escape {
        state.is_editing_cell = false;
        return None;
    }
    let step = match (keys.enter, keys.tab) {
        (Some(modifiers), _) => Some(if modifiers.shift { Step::Up } else { Step::Down }),
        (None, Some(modifiers)) => Some(if modifiers.shift { Step::Previous } else { Step::Next }),
        (None, None) => None,
    };
    if let Some(step) = step {
        open::commit_cell(frame, at, buffer, commands);
        state.is_editing_cell = false;
        open::move_selection(frame, state, step);
        return None;
    }
    if response.lost_focus() || !response.has_focus() {
        open::commit_cell(frame, at, buffer, commands);
        state.is_editing_cell = false;
        return None;
    }
    Some(response)
}

/// A text cell's editor: rich text in the cell's look, one line.
fn rich_field(ui: &mut egui::Ui, frame: &Frame<'_>, id: egui::Id, rect: Rect, buffer: &mut String) -> Response {
    let context = RichContext::new(ui.ctx(), frame.project);
    let style = TextStyle {
        font_size: CELL_FONT,
        weight: Weight::Regular,
        text_color: super::look::rgba(theme::text_primary()),
        background: super::look::rgba(theme::bg_panel()),
    };
    let look = rich_card::look(&context, &style);
    let params = LayoutParams { width: rect.width() / frame.card.scale, scale: frame.card.scale, look };
    let line_height = CELL_FONT * 1.4 * frame.card.scale;
    let top = rect.center().y - line_height * 0.5;
    let area = Rect::from_min_size(egui::pos2(rect.min.x, top), vec2(rect.width(), line_height));
    ui.scope_builder(UiBuilder::new().max_rect(area), |ui| RichEditor::new(id, buffer, params).show(ui)).inner.response
}

/// A single-line field over `rect` at the table's cell size.
fn plain_field(
    ui: &mut egui::Ui,
    frame: &Frame<'_>,
    id: egui::Id,
    rect: Rect,
    buffer: &mut String,
    hint: &str,
) -> Response {
    let fonts = Fonts::new(ui.painter());
    let edit = egui::TextEdit::singleline(buffer)
        .id(id)
        .hint_text(hint)
        .frame(egui::Frame::NONE)
        .margin(egui::Margin::ZERO)
        .font(fonts.regular(CELL_FONT * frame.card.scale))
        .text_color(theme::text_primary())
        .align(egui::Align2::LEFT_CENTER)
        .desired_width(rect.width());
    ui.put(rect, edit)
}

/// The title or a column name, edited where it shows. Enter or a click away stores it, Escape drops it.
fn show_composer(
    ui: &mut egui::Ui,
    frame: &Frame<'_>,
    state: &mut OpenState,
    buffer: &mut String,
    commands: &mut Vec<Command>,
) -> Option<Response> {
    let composer = state.composer?;
    let layout = frame.layout();
    let (local, font_size, hint) = match composer {
        Composer::Title => (layout.title, TITLE_FONT, "Table name"),
        Composer::ColumnName(column) => {
            let Some(index) = frame.table.columns.iter().position(|c| c.id == column) else {
                state.composer = None;
                return None;
            };
            (layout.header_cell(index), HEADER_FONT, "Column name")
        }
    };
    let rect = frame.card.to_screen(local);
    ui.painter().rect_filled(rect, 0.0, theme::bg_panel());
    ui.painter().rect_stroke(rect, 0.0, Stroke::new(FIELD_OUTLINE, theme::accent()), egui::StrokeKind::Inside);
    let fonts = Fonts::new(ui.painter());
    let id = open::state_id(frame.item.id).with(("composer", composer));
    let has_focus = ui.ctx().memory(|memory| memory.has_focus(id));
    let keys = LeavingKeys::take(ui, has_focus);
    let edit = egui::TextEdit::singleline(buffer)
        .id(id)
        .hint_text(hint)
        .frame(egui::Frame::NONE)
        .margin(egui::Margin::symmetric(8, 0))
        .font(fonts.strong(font_size * frame.card.scale))
        .text_color(theme::text_primary())
        .align(egui::Align2::LEFT_CENTER)
        .desired_width(rect.width());
    let response = ui.put(rect, edit);
    if state.focus_field {
        response.request_focus();
        state.focus_field = false;
        return Some(response);
    }
    let is_leaving = keys.enter.is_some() || keys.tab.is_some() || keys.is_escape || !response.has_focus();
    if !is_leaving {
        return Some(response);
    }
    if !keys.is_escape {
        commit_composer(frame, composer, buffer, commands);
    }
    state.composer = None;
    None
}

/// The command for a composer's text. An empty column name keeps the old one.
fn commit_composer(frame: &Frame<'_>, composer: Composer, buffer: &str, commands: &mut Vec<Command>) {
    let (board, item) = (frame.board, frame.item.id);
    let text = buffer.trim().to_owned();
    match composer {
        Composer::Title if text != frame.table.title => {
            let update = TableUpdate { board, item, title: Some(text), region: None };
            commands.push(Command::Table(TableCommand::Update(update)));
        }
        Composer::ColumnName(column) if !text.is_empty() => {
            let update = TableColumnUpdate { board, item, column, name: Some(text), ..Default::default() };
            commands.push(Command::Table(TableCommand::ColumnUpdate(update)));
        }
        Composer::Title | Composer::ColumnName(_) => {}
    }
}

// ------------------------------------------------------------------ choices

/// One choice in the list under a cell: its name in the list, the stored value it stands for, and whether the
/// cell has it.
struct Choice {
    label: String,
    value: String,
    is_on: bool,
}

/// The choices of a selected status, tags or person cell, listed under it while nothing is typed. A click sets
/// a status (or clears it when it is the current one) and toggles a tag or a person. Returns the list's rect.
pub fn choices(ctx: &egui::Context, frame: &Frame<'_>, state: &OpenState, commands: &mut Vec<Command>) -> Option<Rect> {
    if state.is_editing_cell || state.composer.is_some() || state.range_end.is_some() {
        return None;
    }
    let at = state.selected?;
    let (row, column) = frame.index(at)?;
    let column_data = &frame.table.columns[column];
    let stored = frame.table.cell(row, column);
    if stored.starts_with('=') {
        return None;
    }
    let choices = choice_list(frame, column_data.kind, &column_data.options, stored)?;
    let cell_rect = frame.card.to_screen(frame.layout().cell_rect(row, column)?);
    let area = egui::Area::new(open::state_id(frame.item.id).with("choices"))
        .order(egui::Order::Foreground)
        .fixed_pos(cell_rect.left_bottom())
        .show(ctx, |ui| {
            theme::island_frame().show(ui, |ui| {
                ui.set_width(CHOICES_WIDTH);
                for choice in choices.iter().take(MAX_CHOICES_SHOWN) {
                    if ui.selectable_label(choice.is_on, &choice.label).clicked() {
                        let value = toggled(column_data.kind, stored, choice);
                        commands.push(frame.set_cell(at, value));
                    }
                }
                if choices.is_empty() {
                    ui.label(
                        egui::RichText::new(tr("No choices yet: add them in the inspector"))
                            .color(theme::text_secondary()),
                    );
                }
            });
        });
    Some(area.response.rect)
}

fn choice_list(
    frame: &Frame<'_>,
    kind: ColumnKind,
    options: &[fc_core::kinds::ChoiceOption],
    stored: &str,
) -> Option<Vec<Choice>> {
    match kind {
        ColumnKind::Status => {
            let choice = |option: &fc_core::kinds::ChoiceOption| Choice {
                label: option.name.clone(),
                value: option.name.clone(),
                is_on: stored.trim() == option.name,
            };
            Some(options.iter().map(choice).collect())
        }
        ColumnKind::Tags => {
            let current: Vec<&str> = cell::tags(stored).collect();
            Some(
                options
                    .iter()
                    .map(|option| Choice {
                        label: option.name.clone(),
                        value: option.name.clone(),
                        is_on: current.contains(&option.name.as_str()),
                    })
                    .collect(),
            )
        }
        ColumnKind::Person => {
            let current = cell::people(stored).unwrap_or_default();
            Some(
                frame
                    .people
                    .iter()
                    .map(|person| Choice {
                        label: person.name.clone(),
                        value: person.id.0.to_string(),
                        is_on: current.contains(&person.id),
                    })
                    .collect(),
            )
        }
        _ => None,
    }
}

/// The cell's new stored value after clicking `choice`.
fn toggled(kind: ColumnKind, stored: &str, choice: &Choice) -> String {
    match kind {
        ColumnKind::Status => if choice.is_on { String::new() } else { choice.value.clone() },
        ColumnKind::Tags => {
            let mut names: Vec<&str> = cell::tags(stored).filter(|name| *name != choice.value).collect();
            if !choice.is_on {
                names.push(&choice.value);
            }
            names.join(TAG_SEPARATOR)
        }
        ColumnKind::Person => {
            let others = stored.split(',').map(str::trim).filter(|id| !id.is_empty() && *id != choice.value);
            let mut ids: Vec<&str> = others.collect();
            if !choice.is_on {
                ids.push(&choice.value);
            }
            ids.join(",")
        }
        ColumnKind::Text
        | ColumnKind::Number
        | ColumnKind::Currency
        | ColumnKind::Percent
        | ColumnKind::DateTime
        | ColumnKind::Duration
        | ColumnKind::Checkbox
        | ColumnKind::Rating
        | ColumnKind::Url
        | ColumnKind::Email
        | ColumnKind::Phone
        | ColumnKind::Document => stored.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choice(value: &str, is_on: bool) -> Choice {
        Choice { label: value.into(), value: value.into(), is_on }
    }

    #[test]
    fn a_click_sets_a_status_and_toggles_tags_and_people() {
        assert_eq!(toggled(ColumnKind::Status, "", &choice("Done", false)), "Done");
        assert_eq!(toggled(ColumnKind::Status, "Done", &choice("Done", true)), "");
        assert_eq!(toggled(ColumnKind::Tags, "Night", &choice("Exterior", false)), "Night, Exterior");
        assert_eq!(toggled(ColumnKind::Tags, "Night, Exterior", &choice("Night", true)), "Exterior");
        assert_eq!(toggled(ColumnKind::Person, "1", &choice("4", false)), "1,4");
        assert_eq!(toggled(ColumnKind::Person, "1,4", &choice("1", true)), "4");
    }
}

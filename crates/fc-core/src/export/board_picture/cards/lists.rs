//! Cards that hold rows of data: to-do lists, tables, kanban boards and tickets.

use super::{line, paragraph, plate};
use crate::export::board_picture::Context;
use crate::export::board_picture::look::{
    BODY, BODY_LINE, BORDER, CANVAS, CARD_RADIUS, GAP, INK, INK_MUTED, PADDING, SMALL, SMALL_LINE, WHITE,
};
use crate::export::board_picture::svg::{Anchor, Area, Font, Look, Svg};
use crate::export::board_picture::text::{self, MEDIUM, REGULAR, SEMIBOLD};
use crate::kinds::table::cell::{self, Region};
use crate::kinds::{Kanban, Table, Ticket, TodoList};
use crate::math::v2;
use crate::richtext;

/// The ticked check box of a task, and the room each task row takes (world units).
const CHECKBOX: f32 = 14.0;
const TASK_ROW: f32 = 28.0;
/// Width of one subtask level (world units) and the deepest level drawn.
const SUBTASK_STEP: f32 = 16.0;
const MAX_SUBTASK_LEVEL: u8 = 4;
/// Height of a list's or table's title row (world units).
const TITLE_ROW: f32 = 32.0;
/// Tables: row height, and the most cells worked out (a formula table of ten thousand rows is read as stored).
const TABLE_ROW: f32 = 28.0;
const MAX_EVALUATED_CELLS: usize = 20_000;
/// Kanban: header row, a column's header, a ticket's height, and the narrowest a column is drawn.
const KANBAN_HEADER: f32 = 36.0;
const COLUMN_HEADER: f32 = 28.0;
const TICKET_HEIGHT: f32 = 44.0;
const MIN_COLUMN_WIDTH: f32 = 96.0;
/// Height of the colour bar on a kanban column (world units).
const COLUMN_BAR: f32 = 3.0;

/// A to-do list: its title and how many tasks are done, then the tasks with their boxes, subtasks indented and due
/// dates on the right. Done tasks are ticked and struck through.
pub(super) fn todo(context: &Context<'_>, svg: &mut Svg, list: &TodoList, area: Area) {
    plate(svg, area, WHITE);
    let inner = area.inset(PADDING);
    let done = list.tasks.iter().filter(|task| task.is_done).count();
    let progress = format!("{done}/{}", list.tasks.len());
    let progress_width = text::width_of(&progress, SMALL, REGULAR, None);
    if !list.tasks.is_empty() {
        let font = Font::new(SMALL, REGULAR, INK_MUTED).anchored(Anchor::End);
        line(
            context,
            svg,
            (inner.right(), inner.y + (BODY_LINE - SMALL_LINE) * 0.5),
            progress_width + 1.0,
            &progress,
            &font,
        );
    }
    let (title, color) = if list.title.trim().is_empty() {
        ("To-do", INK_MUTED)
    } else {
        (list.title.as_str(), INK)
    };
    line(
        context,
        svg,
        (inner.x, inner.y),
        inner.w - progress_width - GAP,
        title,
        &Font::new(BODY, SEMIBOLD, color),
    );
    let rows_top = inner.y + BODY_LINE + GAP;
    let fitting = ((inner.bottom() - rows_top) / TASK_ROW).floor().max(0.0) as usize;
    let is_cut = list.tasks.len() > fitting;
    let shown = if is_cut {
        fitting.saturating_sub(1)
    } else {
        list.tasks.len()
    };
    for (index, task) in list.tasks.iter().take(shown).enumerate() {
        let top = rows_top + TASK_ROW * index as f32;
        let indent = f32::from(task.indent.min(MAX_SUBTASK_LEVEL)) * SUBTASK_STEP;
        let middle = top + TASK_ROW * 0.5;
        let boxed = Area::new(inner.x + indent, middle - CHECKBOX * 0.5, CHECKBOX, CHECKBOX);
        if task.is_done {
            svg.rect(boxed, 4.0, Look::fill(INK));
            let tick = [
                v2(boxed.x + 3.0, middle),
                v2(boxed.x + 6.0, middle + 3.0),
                v2(boxed.x + 11.0, middle - 3.5),
            ];
            svg.polyline(&tick, false, Look::outline(WHITE, 1.6));
        } else {
            svg.rect(boxed.inset(0.75), 4.0, Look::outline(INK_MUTED, 1.5));
        }
        let due = task
            .due_date
            .as_deref()
            .map(|date| due_label(date, task.due_time.as_deref()));
        let due_width = due
            .as_ref()
            .map_or(0.0, |text| text::width_of(text, SMALL, REGULAR, None) + GAP);
        let left = boxed.right() + GAP;
        let words = richtext::plain_text(text::capped(&task.text));
        let ink = if task.is_done { INK_MUTED } else { INK };
        let font = Font::new(BODY, REGULAR, ink).struck(task.is_done);
        line(
            context,
            svg,
            (left, top + (TASK_ROW - BODY_LINE) * 0.5),
            inner.right() - left - due_width,
            &words,
            &font,
        );
        if let Some(text) = due {
            let font = Font::new(SMALL, REGULAR, INK_MUTED).anchored(Anchor::End);
            line(
                context,
                svg,
                (inner.right(), top + (TASK_ROW - SMALL_LINE) * 0.5),
                due_width,
                &text,
                &font,
            );
        }
    }
    if is_cut && fitting > 0 {
        let rest = list.tasks.len() - shown;
        let top = rows_top + TASK_ROW * shown as f32;
        let font = Font::new(SMALL, REGULAR, INK_MUTED);
        line(
            context,
            svg,
            (inner.x, top + (TASK_ROW - SMALL_LINE) * 0.5),
            inner.w,
            &format!("+{rest} more"),
            &font,
        );
    }
}

/// A due date as the card writes it: "Dec 3", with the time after it when there is one. A date that isn't
/// `YYYY-MM-DD` is written as it is.
fn due_label(date: &str, time: Option<&str>) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let parts: Vec<&str> = date.split('-').collect();
    let named = match parts.as_slice() {
        [_, month, day] if date.is_ascii() => {
            let month = month
                .parse::<usize>()
                .ok()
                .and_then(|number| MONTHS.get(number.checked_sub(1)?));
            let day = day.parse::<u32>().ok();
            month.zip(day).map(|(month, day)| format!("{month} {day}"))
        }
        _ => None,
    };
    let day = named.unwrap_or_else(|| date.to_owned());
    match time {
        Some(time) if !time.is_empty() => format!("{day}, {time}"),
        _ => day,
    }
}

/// A table: its title, a header row and as many rows as fit, with the formulas worked out. Columns keep their
/// widths and are cut at the card's edge.
pub(super) fn table(context: &Context<'_>, svg: &mut Svg, table: &Table, area: Area) {
    plate(svg, area, WHITE);
    let mut top = 0.0;
    if !table.title.trim().is_empty() {
        line(
            context,
            svg,
            (PADDING, (TITLE_ROW - BODY_LINE) * 0.5),
            area.w - PADDING * 2.0,
            &table.title,
            &Font::new(BODY, SEMIBOLD, INK),
        );
        top = TITLE_ROW;
    }
    if table.columns.is_empty() {
        return;
    }
    let evaluated = table.rows.len() * table.columns.len() <= MAX_EVALUATED_CELLS;
    let values = if evaluated { table.evaluate() } else { Vec::new() };
    let visible: Vec<usize> = if evaluated {
        table.visible_rows(&values)
    } else {
        (0..table.rows.len()).collect()
    };
    let region = table.region.unwrap_or(Region::EnUs);
    svg.rect(Area::new(0.0, top, area.w, TABLE_ROW), 0.0, Look::fill(CANVAS));
    let mut left = 0.0;
    let mut edges = Vec::new();
    for column in &table.columns {
        if left >= area.w {
            break;
        }
        let width = column
            .width
            .max(crate::kinds::table::MIN_COLUMN_WIDTH)
            .min(area.w - left);
        let font = Font::new(SMALL, SEMIBOLD, INK);
        line(
            context,
            svg,
            (left + GAP, top + (TABLE_ROW - SMALL_LINE) * 0.5),
            width - GAP * 2.0,
            &column.name,
            &font,
        );
        edges.push((left, width));
        left += width;
    }
    let rows_top = top + TABLE_ROW;
    let fitting = ((area.bottom() - rows_top) / TABLE_ROW).floor().max(0.0) as usize;
    for (position, row) in visible.iter().take(fitting).enumerate() {
        let row_top = rows_top + TABLE_ROW * position as f32;
        svg.line(v2(0.0, row_top), v2(area.w, row_top), BORDER, 1.0, None);
        for (column_index, (cell_left, width)) in edges.iter().enumerate() {
            let column = &table.columns[column_index];
            let shown = if evaluated {
                cell::format_value(&values[*row][column_index], column, region)
            } else {
                table.cell(*row, column_index).to_owned()
            };
            let words = richtext::plain_text(text::capped(&shown));
            let font = Font::new(SMALL + 1.0, REGULAR, INK);
            line(
                context,
                svg,
                (cell_left + GAP, row_top + (TABLE_ROW - SMALL_LINE) * 0.5),
                width - GAP * 2.0,
                &words,
                &font,
            );
        }
    }
    let grid_bottom = (rows_top + TABLE_ROW * visible.len().min(fitting) as f32).min(area.bottom());
    for (cell_left, _) in edges.iter().skip(1) {
        svg.line(v2(*cell_left, top), v2(*cell_left, grid_bottom), BORDER, 1.0, None);
    }
}

/// A kanban board: its title and its columns side by side, each with its tickets.
pub(super) fn kanban(context: &Context<'_>, svg: &mut Svg, kanban: &Kanban, area: Area) {
    plate(svg, area, WHITE);
    let inner = area.inset(PADDING);
    if !kanban.title.trim().is_empty() {
        line(
            context,
            svg,
            (inner.x, inner.y),
            inner.w,
            &kanban.title,
            &Font::new(BODY + 1.0, SEMIBOLD, INK),
        );
    }
    let top = inner.y + KANBAN_HEADER;
    let fitting_columns = (((inner.w + GAP) / (MIN_COLUMN_WIDTH + GAP)).floor() as usize).max(1);
    let shown = kanban.columns.len().min(fitting_columns);
    if shown == 0 {
        return;
    }
    let width = (inner.w - GAP * (shown - 1) as f32) / shown as f32;
    for (index, column) in kanban.columns.iter().take(shown).enumerate() {
        let left = inner.x + (width + GAP) * index as f32;
        let body = Area::new(left, top, width, (inner.bottom() - top).max(0.0));
        svg.rect(body, CARD_RADIUS, Look::fill(CANVAS));
        if let Some(color) = column.color {
            let ink = color.fill(crate::color::palette::Theme::Light, &context.plan.facts.colors);
            svg.rect(
                Area::new(left, top, width, COLUMN_BAR),
                CARD_RADIUS.min(COLUMN_BAR),
                Look::fill(ink),
            );
        }
        let tickets: Vec<&Ticket> = kanban
            .tickets
            .iter()
            .filter(|ticket| ticket.column == column.id)
            .collect();
        let count = tickets.len().to_string();
        let count_width = text::width_of(&count, SMALL, REGULAR, None);
        let count_font = Font::new(SMALL, REGULAR, INK_MUTED).anchored(Anchor::End);
        line(
            context,
            svg,
            (body.right() - GAP, top + (COLUMN_HEADER - SMALL_LINE) * 0.5),
            count_width + 1.0,
            &count,
            &count_font,
        );
        let name = Font::new(SMALL + 1.0, SEMIBOLD, INK);
        line(
            context,
            svg,
            (left + GAP, top + (COLUMN_HEADER - BODY_LINE) * 0.5),
            width - GAP * 2.0 - count_width - GAP,
            &column.name,
            &name,
        );
        let mut ticket_top = top + COLUMN_HEADER;
        for ticket in tickets {
            if ticket_top + TICKET_HEIGHT > body.bottom() {
                break;
            }
            let card = Area::new(left + GAP * 0.5, ticket_top, width - GAP, TICKET_HEIGHT);
            svg.rect(card, 6.0, Look::fill(WHITE).stroked(BORDER, 1.0));
            let title_area = Area::new(
                card.x + GAP,
                card.y + GAP * 0.75,
                card.w - GAP * 2.0,
                card.h - GAP * 1.5,
            );
            paragraph(
                context,
                svg,
                title_area,
                &ticket.title,
                &Font::new(SMALL + 1.0, REGULAR, INK),
                BODY_LINE - 2.0,
            );
            ticket_top += TICKET_HEIGHT + GAP * 0.5;
        }
    }
}

/// One ticket as its own card: its title, the start of its description and its due date.
pub(super) fn ticket(context: &Context<'_>, svg: &mut Svg, ticket: &Ticket, area: Area) {
    plate(svg, area, WHITE);
    let inner = area.inset(PADDING);
    let due = ticket
        .due_date
        .as_deref()
        .map(|date| due_label(date, ticket.due_time.as_deref()));
    let title_area = Area::new(inner.x, inner.y, inner.w, (BODY_LINE * 2.0).min(inner.h));
    let next = paragraph(
        context,
        svg,
        title_area,
        &ticket.title,
        &Font::new(BODY, SEMIBOLD, INK),
        BODY_LINE,
    );
    let footer = if due.is_some() { SMALL_LINE } else { 0.0 };
    let room = Area::new(
        inner.x,
        next + GAP * 0.25,
        inner.w,
        inner.bottom() - next - footer - GAP * 0.25,
    );
    let words = richtext::plain_text(text::capped(&ticket.description));
    paragraph(
        context,
        svg,
        room,
        &words,
        &Font::new(SMALL, REGULAR, INK_MUTED),
        SMALL_LINE,
    );
    if let Some(text) = due {
        line(
            context,
            svg,
            (inner.x, inner.bottom() - SMALL_LINE),
            inner.w,
            &text,
            &Font::new(SMALL, MEDIUM, INK_MUTED),
        );
    }
}


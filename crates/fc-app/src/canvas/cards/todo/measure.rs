//! Task text through the rich text engine (DR6): one layout cache shared by every to-do card, the look of a task's
//! text, and the measured [`ListLayout`] of a list.
//!
//! Rows are measured at a fixed scale ([`MEASURE_SCALE`]), not at the zoom, so a card's height never changes while
//! zooming (a change of height is a command and an undo step). Text is drawn at the zoom's own scale.

use super::layout::{ListLayout, text_width};
use crate::canvas::rich_card::RichContext;
use crate::richtext::cache::LayoutCache;
use crate::richtext::layout::LayoutParams;
use crate::richtext::zoom::Shown;
use crate::richtext::look::{REFERENCE_BODY, RichLook};
use crate::theme;
use eframe::egui::{self, mutex::Mutex};
use fc_core::kinds::TodoList;
use std::sync::Arc;

/// Task text size (world units): the rich text body size.
pub const TASK_FONT: f32 = REFERENCE_BODY;
/// Scale the rows are measured at (see the module docs).
const MEASURE_SCALE: f32 = 1.0;
/// Task source bytes kept laid out, over every list. A laid-out character costs about 170 B (see
/// `richtext::cache`), so 120 000 B is about 20 MB: 100 lists of 20 tasks of 30 characters, each at the measuring
/// scale and at the zoom.
// ponytail: a cache of its own until the canvas hands cards the app's shared rich text cache; then use that one.
const TASK_TEXT_CACHE_BYTES: usize = 120_000;
/// Entries kept, whatever their size: 2 per task for 2 000 tasks.
const TASK_TEXT_CACHE_ENTRIES: usize = 4_096;

type SharedCache = Arc<Mutex<LayoutCache>>;

/// The look of a task's text: the project's colours and hashtag setting like every other text on the board, and a
/// done task dimmed (DR5.13.4; `TEXT_3` keeps 4.8:1 on white).
pub fn task_look(is_done: bool, context: &RichContext) -> RichLook {
    let text_color = if is_done { theme::text_secondary() } else { theme::text_primary() };
    RichLook {
        font_size: TASK_FONT,
        text_color,
        background: crate::canvas::paint::card_surface(),
        theme: crate::canvas::paint::content_theme(),
        shows_hashtags: context.shows_hashtags,
        tag_labels: context.tag_labels.clone(),
        project_colors: context.project_colors.clone(),
        ..RichLook::default()
    }
}

/// Where and how one task's text is drawn at `scale` (screen points per world unit).
#[derive(Clone, Copy)]
pub struct TaskText<'a> {
    pub width: f32,
    pub scale: f32,
    pub is_done: bool,
    pub context: &'a RichContext,
}

/// What one task's text is drawn with at the zoom (`richtext::zoom`): its rows are those it is measured with.
pub fn task_text(ctx: &egui::Context, source: &str, text: TaskText<'_>) -> Shown {
    let params = LayoutParams { width: text.width, scale: text.scale, look: task_look(text.is_done, text.context) };
    let cache = shared_cache(ctx);
    let mut cache = cache.lock();
    cache.display_now(ctx, source, &params)
}

/// The list's rows on a card `width` wide, with every task's text measured.
pub fn measure(ctx: &egui::Context, list: &TodoList, width: f32, context: &RichContext) -> ListLayout {
    let cache = shared_cache(ctx);
    let mut cache = cache.lock();
    let mut heights = Vec::with_capacity(list.tasks.len());
    for task in &list.tasks {
        if task.text.is_empty() {
            heights.push(0.0);
            continue;
        }
        // Measured with one look, so done and open tasks share the measuring entry.
        let task_width = text_width(width, task.indent);
        let params = LayoutParams { width: task_width, scale: MEASURE_SCALE, look: task_look(false, context) };
        heights.push(cache.get(ctx, &task.text, &params).height());
    }
    ListLayout::new(list, width, |index| has_chips(list, index), |index| heights[index])
}

/// Whether a task shows a line of chips under its text: a due date, subtask progress, assignees or the state of a
/// task shared with a kanban (a task that names a ticket; if the ticket is gone the line stays empty until the
/// link is cleared).
pub fn has_chips(list: &TodoList, index: usize) -> bool {
    let task = &list.tasks[index];
    task.due_date.is_some() || !task.assignees.is_empty() || task.ticket.is_some() || list.progress(index).is_some()
}

fn shared_cache(ctx: &egui::Context) -> SharedCache {
    let id = egui::Id::unique("fc-todo-task-text-cache");
    let new_cache = || {
        let cache = LayoutCache::with_budget(TASK_TEXT_CACHE_BYTES, TASK_TEXT_CACHE_ENTRIES);
        Arc::new(Mutex::new(cache))
    };
    ctx.data_mut(|data| data.get_temp_mut_or_insert_with::<SharedCache>(id, new_cache).clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::project_info::ProjectColor;
    use fc_core::tasks::TicketAt;

    #[test]
    fn a_tasks_look_takes_the_projects_hashtag_setting_and_colours() {
        let colors: Arc<[ProjectColor]> = Arc::from(Vec::new());
        let context = RichContext {
            project_colors: colors.clone(),
            shows_hashtags: true,
            tag_labels: Arc::default(),
            has_literal_colors: false,
        };
        let look = task_look(false, &context);
        assert!(look.shows_hashtags);
        assert!(Arc::ptr_eq(&look.project_colors, &colors));
        assert!(!task_look(true, &RichContext { shows_hashtags: false, ..context }).shows_hashtags);
    }

    #[test]
    fn a_task_shared_with_a_kanban_has_a_chip_line_for_its_state() {
        let mut list = TodoList { title: String::new(), tasks: vec![fc_core::kinds::Task::default()] };
        assert!(!has_chips(&list, 0));
        list.tasks[0].ticket = Some(TicketAt { board: 1, item: 2, ticket: fc_core::ids::TicketId(3) });
        assert!(has_chips(&list, 0));
    }
}

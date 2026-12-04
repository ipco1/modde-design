//! `@` mentions in a comment's text box, for the canvas popover and Motion's: the people and agents that match the
//! word under the caret, a click that puts the mention in the text, and the message text with the mentions in the
//! accent colour.

use crate::app::FrankApp;
use crate::theme;
use crate::widgets::{self, MenuRowKind};
use eframe::egui::{self, Ui};
use fc_core::kinds::comment::inbox::agents_in_comments;
use fc_core::richtext::complete::{self, TriggerKind};

/// Rows the `@` list shows.
const MAX_MENTIONS: usize = 5;

/// `text` with the `@mentions` in the accent colour, wrapped at `width`.
pub(crate) fn mention_job(text: &str, width: f32, font: egui::FontId, color: egui::Color32) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = width;
    for word in text.split_inclusive(char::is_whitespace) {
        let is_mention = word.starts_with('@') && word.trim().len() > 1;
        let word_color = if is_mention { theme::accent_text() } else { color };
        job.append(word, 0.0, egui::text::TextFormat::simple(font.clone(), word_color));
    }
    job
}

/// The people and agents that match the `@word` under the caret of the text field `field`; a click puts the
/// mention in `text`.
pub(crate) fn mention_list(app: &FrankApp, ui: &mut Ui, text: &mut String, field: egui::Id, caret_chars: usize) {
    let source = text.clone();
    let caret = source.char_indices().nth(caret_chars).map_or(source.len(), |(byte, _)| byte);
    let Some(trigger) = complete::trigger_at(&source, caret).filter(|trigger| trigger.kind == TriggerKind::Mention)
    else {
        return;
    };
    let names = candidates(app, &trigger.query);
    for (name, is_person) in names {
        let label = if is_person { name.clone() } else { format!("{name} · Agent") };
        if widgets::menu_row_verbatim(ui, MenuRowKind::Default, None, &label, "").clicked() {
            let mention = complete::mention_source(&name);
            let edited = complete::replace_trigger(&source, &trigger, caret, &complete::Snippet::new(mention.clone()));
            *text = edited.text;
            let end = trigger.start + mention.len();
            let caret_chars = text[..text.len().min(end)].chars().count();
            set_caret(ui.ctx(), field, caret_chars);
        }
    }
}

/// The people (then the agents that wrote in comments) whose name matches `query`, at most [`MAX_MENTIONS`], each
/// with whether it is a person.
fn candidates(app: &FrankApp, query: &str) -> Vec<(String, bool)> {
    let people: Vec<String> = app.ws.people.iter().map(|person| person.name.clone()).collect();
    let agents = agents_in_comments(&app.ws, Some(&app.doc));
    let is_known = |agent: &&String| !people.iter().any(|person| person.eq_ignore_ascii_case(agent));
    let mut names: Vec<(String, bool)> = people.iter().map(|name| (name.clone(), true)).collect();
    names.extend(agents.iter().filter(is_known).map(|name| (name.clone(), false)));
    names.retain(|(name, _)| complete::match_rank(query, name, "").is_some());
    names.truncate(MAX_MENTIONS);
    names
}

/// Puts the caret of the text field `field` after `chars` characters and gives it the keyboard.
pub(crate) fn set_caret(ctx: &egui::Context, field: egui::Id, chars: usize) {
    let mut state = egui::text_edit::TextEditState::load(ctx, field).unwrap_or_default();
    let cursor = egui::text::CCursor::new(chars);
    state.cursor.set_char_range(Some(egui::text::CCursorRange::one(cursor)));
    state.store(ctx, field);
    ctx.memory_mut(|memory| memory.request_focus(field));
}

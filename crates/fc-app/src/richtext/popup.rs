//! The rich-text editor's popup under the caret: `@` people (DR6.7), `/` commands (DR6.6), `:` emoji and the emoji
//! picker (DR6.9), and the boards and items to link to (DR6.8).
//!
//! What opens a popup and what a choice inserts are fc-core's rules (`richtext::complete`). This file lists the
//! choices, takes the keys it needs (arrows, Enter, Tab, Escape) before the `TextEdit` sees them, and turns a pick
//! into an edit of the source. Keyboard focus stays in the editor: `editor.rs` keeps it while the pointer is over
//! the popup's layer.
//!
//! A list that a `/` command opens (boards, items, the emoji picker) is "pending": it starts where the command was,
//! and what the user types after that point filters it, until a pick, Escape, a new line or the caret moving back.

use super::emoji::{self, PickerState};
use crate::theme;
use eframe::egui::{self, Event, Key, LayerId, Order, Rect, Sense, vec2};
use fc_core::richtext::complete::{self, Snippet, Trigger, TriggerKind};
use fc_core::richtext::complete::{SLASH_COMMANDS, SlashAction, SlashCommand, date_text};
use fc_core::richtext::edit::Edited;
use std::sync::Arc;

/// Rows a list shows.
const MAX_CHOICES: usize = 8;
/// Width of the popup (screen points).
const POPUP_WIDTH: f32 = 264.0;
/// Gap between the caret and the popup.
const POPUP_GAP: f32 = 4.0;
/// One choice of the list (`MenuItem`, 28 tall like `widgets::menu_row`): its height and the label's inset. The
/// rich-text module only uses `theme` (the `richtext` example builds it alone), so the kit's menu look is drawn here.
const CHOICE_HEIGHT: f32 = 28.0;
const CHOICE_PADDING_X: f32 = 8.0;
/// Gap between a choice's label and its detail.
const CHOICE_DETAIL_GAP: f32 = 12.0;
/// Longest filter typed after a pending list opened; past it the user is writing, and the list closes.
const MAX_PENDING_QUERY: usize = 40;

/// Where the popup's choices come from: the project, read when needed.
pub trait CompletionSource {
    /// Names of the project's people, for `@` (DR6.7).
    fn people(&self) -> Vec<String>;
    /// Names of the agents that took part in the project (clients that wrote in a comment thread), for `@` after the
    /// people. A person with the same name wins.
    fn agents(&self) -> Vec<String> {
        Vec::new()
    }
    /// The boards to link to. Called once, when the list opens.
    fn boards(&self) -> Vec<LinkChoice>;
    /// The items to link to (the open board's). Called once, when the list opens.
    fn items(&self) -> Vec<LinkChoice>;
    /// The video cards a document can show (`/Video`, DR5.3.3); each choice's `source` is the video block. Called
    /// once, when the list opens. Texts that are not documents never ask.
    fn videos(&self) -> Vec<LinkChoice> {
        Vec::new()
    }
    /// The picture cards (images and GIFs) a document can show (`/Image`, DR6.6); each choice's `source` is the
    /// picture block. Called once, when the list opens. Texts that are not documents never ask.
    fn images(&self) -> Vec<LinkChoice> {
        Vec::new()
    }
    /// `text` (a command's name, a "no match" row) in the user's language. This module doesn't know the languages;
    /// the app's source does. The text as written when it has no translation.
    fn words<'a>(&self, text: &'a str) -> &'a str {
        text
    }
}

/// One board or item to link to.
#[derive(Clone, Debug, PartialEq)]
pub struct LinkChoice {
    pub label: String,
    /// Shown dimmed after the label (the item's kind, the board's parent).
    pub detail: String,
    /// The Markdown the pick inserts (`[Name](fc://board/3)`).
    pub source: String,
}

/// A list opened by a `/` command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PendingKind {
    LinkBoard,
    LinkItem,
    /// The video cards to put in a document.
    Video,
    /// The picture cards to put in a document.
    Image,
    Emoji,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pending {
    kind: PendingKind,
    /// Byte offset where the filter text starts.
    start: usize,
}

/// What the popup remembers between frames.
#[derive(Clone, Default)]
pub struct PopupState {
    is_open: bool,
    highlighted: usize,
    /// The query the highlight was chosen for; another query starts from the top again.
    highlighted_query: String,
    /// Escape closed the trigger that starts here; it stays closed until the trigger changes.
    dismissed_start: Option<usize>,
    pending: Option<Pending>,
    picker: PickerState,
    /// The boards or items of the pending link list, read when it opened.
    links: Arc<[LinkChoice]>,
}

impl PopupState {
    pub fn load(ctx: &egui::Context, id: egui::Id) -> Self {
        ctx.data(|data| data.get_temp(state_id(id))).unwrap_or_default()
    }

    fn store(self, ctx: &egui::Context, id: egui::Id) {
        ctx.data_mut(|data| data.insert_temp(state_id(id), self));
    }
}

fn state_id(id: egui::Id) -> egui::Id {
    id.with("rich_text_popup_state")
}

/// The layer the popup paints on; the editor keeps focus while the pointer is over it.
pub fn layer(id: egui::Id) -> LayerId {
    LayerId::new(Order::Foreground, id.with("rich_text_popup"))
}

/// Opens the emoji picker at `caret` (the text toolbar's emoji button).
pub fn open_emoji_picker(ctx: &egui::Context, id: egui::Id, caret: usize) {
    let mut state = PopupState::load(ctx, id);
    state.pending = Some(Pending { kind: PendingKind::Emoji, start: caret });
    state.store(ctx, id);
}

/// Keys the popup took from this frame's input.
#[derive(Default)]
pub struct PopupKeys {
    down: usize,
    up: usize,
    accept: bool,
    dismiss: bool,
}

/// Takes the popup's keys out of the input while it is open, so the `TextEdit` doesn't move the caret or end the
/// line with them.
pub fn take_keys(ui: &mut egui::Ui, state: &PopupState) -> PopupKeys {
    if !state.is_open {
        return PopupKeys::default();
    }
    ui.input_mut(|input| PopupKeys {
        down: take_plain_key(input, Key::ArrowDown),
        up: take_plain_key(input, Key::ArrowUp),
        accept: take_plain_key(input, Key::Enter) + take_plain_key(input, Key::Tab) > 0,
        dismiss: take_plain_key(input, Key::Escape) > 0,
    })
}

fn take_plain_key(input: &mut egui::InputState, key: Key) -> usize {
    let mut count = 0;
    input.events.retain(|event| {
        let is_match = matches!(
            event,
            Event::Key { key: pressed, modifiers, pressed: true, .. } if *pressed == key && modifiers.is_none()
        );
        count += usize::from(is_match);
        !is_match
    });
    count
}

/// One choice of a list.
struct Choice {
    label: String,
    detail: String,
    action: ChoiceAction,
}

enum ChoiceAction {
    Insert(Snippet),
    /// Opens a pending list (boards, items, the emoji picker).
    Open(PendingKind),
    /// The "no match" row of a list.
    Nothing,
}

/// What the popup is for this frame: the bytes it replaces (`start..caret`) and its query.
struct Request {
    start: usize,
    query: String,
    kind: RequestKind,
}

enum RequestKind {
    Trigger(TriggerKind),
    Pending(PendingKind),
}

/// The editor's context for one frame of the popup.
pub struct PopupFrame<'a> {
    pub id: egui::Id,
    pub text: &'a str,
    /// Byte offset of the caret.
    pub caret: usize,
    /// The caret on screen.
    pub caret_rect: Rect,
    pub source: &'a dyn CompletionSource,
    pub is_document: bool,
    pub has_focus: bool,
}

/// Shows the popup for the caret and returns the edit a pick makes. Call after the `TextEdit` ran.
pub fn show(ui: &egui::Ui, frame: &PopupFrame<'_>, keys: PopupKeys) -> Option<Edited> {
    let ctx = ui.ctx();
    let mut state = PopupState::load(ctx, frame.id);
    let request = if frame.has_focus { request(&mut state, frame) } else { None };
    let Some(request) = request else {
        state.is_open = false;
        state.pending = None;
        state.store(ctx, frame.id);
        return None;
    };
    if keys.dismiss {
        close(&mut state, &request);
        state.store(ctx, frame.id);
        return None;
    }
    let edit = match request.kind {
        RequestKind::Pending(PendingKind::Emoji) => show_picker(ctx, &mut state, frame, &request, &keys),
        RequestKind::Trigger(kind) => {
            let choices = trigger_choices(ctx, kind, &request.query, frame);
            show_list(ctx, &mut state, frame, &request, choices, &keys)
        }
        RequestKind::Pending(kind) => {
            let choices = link_choices(&state.links, &request.query, kind, frame.source);
            show_list(ctx, &mut state, frame, &request, choices, &keys)
        }
    };
    let edit = edit.and_then(|picked| apply_pick(&mut state, frame, &request, picked));
    state.store(ctx, frame.id);
    edit
}

/// The popup the caret is in: a pending list, or a trigger that wasn't dismissed.
fn request(state: &mut PopupState, frame: &PopupFrame<'_>) -> Option<Request> {
    if let Some(pending) = state.pending {
        let typed = frame.text.get(pending.start..frame.caret);
        match typed {
            Some(query) if !query.contains('\n') && query.len() <= MAX_PENDING_QUERY => {
                let kind = RequestKind::Pending(pending.kind);
                return Some(Request { start: pending.start, query: query.to_owned(), kind });
            }
            _ => state.pending = None,
        }
    }
    let trigger = complete::trigger_at(frame.text, frame.caret);
    let Some(Trigger { kind, start, query }) = trigger else {
        state.dismissed_start = None;
        return None;
    };
    if state.dismissed_start == Some(start) {
        return None;
    }
    state.dismissed_start = None;
    Some(Request { start, query, kind: RequestKind::Trigger(kind) })
}

fn close(state: &mut PopupState, request: &Request) {
    state.is_open = false;
    match request.kind {
        RequestKind::Pending(_) => state.pending = None,
        RequestKind::Trigger(_) => state.dismissed_start = Some(request.start),
    }
}

fn trigger_choices(ctx: &egui::Context, kind: TriggerKind, query: &str, frame: &PopupFrame<'_>) -> Vec<Choice> {
    match kind {
        TriggerKind::Mention => mention_choices(&frame.source.people(), &frame.source.agents(), query),
        TriggerKind::Slash => slash_choices(query, frame.is_document, frame.source),
        TriggerKind::Emoji => emoji::search(ctx, query, emoji::MAX_RESULTS)
            .into_iter()
            .map(|found| Choice {
                label: format!("{}  {}", found.as_str(), found.name()),
                detail: found.shortcode().map(|code| format!(":{code}:")).unwrap_or_default(),
                action: ChoiceAction::Insert(Snippet::new(found.as_str())),
            })
            .collect(),
    }
}

fn mention_choices(people: &[String], agents: &[String], query: &str) -> Vec<Choice> {
    let is_known = |agent: &&String| !people.iter().any(|person| person.eq_ignore_ascii_case(agent));
    let new_agents = agents.iter().filter(is_known);
    let mut ranked: Vec<(usize, &String, &str)> = Vec::new();
    for (name, detail) in people.iter().map(|name| (name, "")).chain(new_agents.map(|name| (name, "Agent"))) {
        if let Some(rank) = complete::match_rank(query, name, "") {
            ranked.push((rank, name, detail));
        }
    }
    ranked.sort_by_key(|(rank, _, _)| *rank);
    // ponytail: everyone in the local people list has access; marking people without access and inviting them is
    // cloud work (DR10), and so is the notification a mention sends (DR10.7). An agent is offered once it has
    // written in a thread; a mention of it is read by agents through `comment_list`'s `mentions`.
    ranked
        .into_iter()
        .map(|(_, name, detail)| Choice {
            label: name.clone(),
            detail: detail.to_owned(),
            action: ChoiceAction::Insert(Snippet::new(complete::mention_source(name))),
        })
        .collect()
}

/// The `/` commands that match `query`, best first, named in the user's language. A command matches by its English
/// name and keywords and by its translated name, so "/enc" finds "Heading" in Spanish.
fn slash_choices(query: &str, is_document: bool, source: &dyn CompletionSource) -> Vec<Choice> {
    let offered = SLASH_COMMANDS.iter().filter(|command| is_document || !command.is_document_only);
    let mut ranked: Vec<(usize, &SlashCommand)> =
        offered.filter_map(|command| slash_rank(query, command, source).map(|rank| (rank, command))).collect();
    ranked.sort_by_key(|(rank, _)| *rank);
    ranked
        .into_iter()
        .map(|(_, command)| {
            let action = match command.action {
                SlashAction::Emoji => ChoiceAction::Open(PendingKind::Emoji),
                SlashAction::LinkBoard => ChoiceAction::Open(PendingKind::LinkBoard),
                SlashAction::LinkItem => ChoiceAction::Open(PendingKind::LinkItem),
                SlashAction::Video => ChoiceAction::Open(PendingKind::Video),
                SlashAction::Image => ChoiceAction::Open(PendingKind::Image),
                SlashAction::Date => ChoiceAction::Insert(Snippet::new(date_text(now_unix_secs()))),
                SlashAction::Insert { .. } | SlashAction::Mention => {
                    ChoiceAction::Insert(command.snippet().unwrap_or_else(|| Snippet::new("")))
                }
            };
            Choice { label: source.words(command.name).to_owned(), detail: String::new(), action }
        })
        .collect()
}

/// How well `query` matches `command`: the better of its English name with keywords and its translated name.
fn slash_rank(query: &str, command: &SlashCommand, source: &dyn CompletionSource) -> Option<usize> {
    let english = complete::match_rank(query, command.name, command.keywords);
    let translated = complete::match_rank(query, source.words(command.name), "");
    match (english, translated) {
        (Some(english), Some(translated)) => Some(english.min(translated)),
        (english, translated) => english.or(translated),
    }
}

fn now_unix_secs() -> u64 {
    let since_epoch = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    since_epoch.map_or(0, |elapsed| elapsed.as_secs())
}

fn link_choices(links: &[LinkChoice], query: &str, kind: PendingKind, source: &dyn CompletionSource) -> Vec<Choice> {
    let mut ranked: Vec<(usize, &LinkChoice)> = links
        .iter()
        .filter_map(|link| complete::match_rank(query, &link.label, &link.detail).map(|rank| (rank, link)))
        .collect();
    ranked.sort_by_key(|(rank, _)| *rank);
    let empty_label = match kind {
        PendingKind::LinkBoard => "No board matches",
        PendingKind::LinkItem | PendingKind::Emoji => "No item matches",
        PendingKind::Video => "No video card matches",
        PendingKind::Image => "No image card matches",
    };
    if ranked.is_empty() {
        let label = source.words(empty_label).to_owned();
        return vec![Choice { label, detail: String::new(), action: ChoiceAction::Nothing }];
    }
    ranked
        .into_iter()
        .map(|(_, link)| Choice {
            label: link.label.clone(),
            detail: link.detail.clone(),
            action: ChoiceAction::Insert(Snippet::new(link.source.clone())),
        })
        .collect()
}

/// What the user picked this frame.
enum Picked {
    Choice(ChoiceAction),
    Emoji(&'static str),
}

fn show_list(
    ctx: &egui::Context,
    state: &mut PopupState,
    frame: &PopupFrame<'_>,
    request: &Request,
    mut choices: Vec<Choice>,
    keys: &PopupKeys,
) -> Option<Picked> {
    choices.truncate(MAX_CHOICES);
    if choices.is_empty() {
        state.is_open = false;
        return None;
    }
    if state.highlighted_query != request.query {
        state.highlighted = 0;
        state.highlighted_query = request.query.clone();
    }
    let count = choices.len();
    // Up `n` times is down `n × (count − 1)` times, modulo the count.
    state.highlighted = (state.highlighted + keys.down + (count - 1) * keys.up) % count;
    if keys.accept {
        state.is_open = false;
        return Some(Picked::Choice(choices.swap_remove(state.highlighted).action));
    }
    state.is_open = true;
    let clicked = popup_area(ctx, frame, |ui| {
        let mut clicked = None;
        ui.spacing_mut().item_spacing.y = 0.0;
        for (index, choice) in choices.iter().enumerate() {
            let response = choice_row(ui, &choice.label, &choice.detail, index == state.highlighted);
            if response.hovered() {
                state.highlighted = index;
            }
            if response.clicked() {
                clicked = Some(index);
            }
        }
        clicked
    });
    let index = clicked?;
    state.is_open = false;
    Some(Picked::Choice(choices.swap_remove(index).action))
}

fn show_picker(
    ctx: &egui::Context,
    state: &mut PopupState,
    frame: &PopupFrame<'_>,
    request: &Request,
    keys: &PopupKeys,
) -> Option<Picked> {
    if keys.accept {
        let first = emoji::search(ctx, &request.query, 1).into_iter().next();
        state.is_open = false;
        let tone = emoji::SKIN_TONES[state.picker.tone.min(emoji::SKIN_TONES.len() - 1)].0;
        return first.map(|found| Picked::Emoji(emoji::with_tone(found, tone)));
    }
    state.is_open = true;
    let mut picker = state.picker;
    let picked = popup_area(ctx, frame, |ui| emoji::picker(ui, &mut picker, &request.query));
    state.picker = picker;
    let picked = picked?;
    state.is_open = false;
    Some(Picked::Emoji(picked))
}

/// One choice (`MenuItem`): the label, and its detail in secondary text on the right, both cut with "…" to fit.
/// The highlighted one (arrows or hover) is grey.
fn choice_row(ui: &mut egui::Ui, label: &str, detail: &str, is_highlighted: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), CHOICE_HEIGHT), Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::ListItem, true, is_highlighted, label));
    if is_highlighted {
        ui.painter().rect_filled(rect, theme::RADIUS_SM, theme::bg_hover());
    }
    let inner = rect.shrink2(vec2(CHOICE_PADDING_X, 0.0));
    let small = theme::regular(theme::UI_SM);
    let detail_width = if detail.is_empty() { 0.0 } else { (inner.width() * 0.4).max(0.0) };
    if !detail.is_empty() {
        let detail = one_line(ui, detail, small, theme::text_secondary(), detail_width);
        let pos = egui::pos2(inner.right() - detail.size().x, inner.center().y - detail.size().y / 2.0);
        ui.painter().galley(pos, detail, theme::text_secondary());
    }
    let gap = if detail.is_empty() { 0.0 } else { CHOICE_DETAIL_GAP };
    let label_width = (inner.width() - detail_width - gap).max(0.0);
    let font = theme::regular(theme::UI_MD);
    let label = one_line(ui, label, font, theme::text_primary(), label_width);
    let pos = egui::pos2(inner.left(), inner.center().y - label.size().y / 2.0);
    ui.painter().galley(pos, label, theme::text_primary());
    response
}

/// `text` on one line, cut with "…" to `max_width`.
fn one_line(ui: &egui::Ui, text: &str, font: egui::FontId, color: egui::Color32, max_width: f32) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::single_section(text.to_owned(), egui::TextFormat::simple(font, color));
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_width);
    ui.painter().layout_job(job)
}

/// The kit's `Menu` frame (`widgets::menu_frame`: elevated fill, hairline, `radius/md`, `shadow/sm`, 4 px padding).
fn menu_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::bg_elevated())
        .stroke(egui::Stroke::new(1.0, theme::border()))
        .corner_radius(theme::RADIUS_MD)
        .shadow(theme::shadow_sm())
        .inner_margin(egui::Margin::same(4))
}

/// The popup's frame under the caret, on the popup layer.
fn popup_area<R>(ctx: &egui::Context, frame: &PopupFrame<'_>, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let popup_layer = layer(frame.id);
    let at = frame.caret_rect.left_bottom() + vec2(0.0, POPUP_GAP);
    let area = egui::Area::new(popup_layer.id).order(popup_layer.order).fixed_pos(at).constrain(true);
    let shown = area.show(ctx, |ui| {
        menu_frame()
            .show(ui, |ui| {
                ui.set_width(POPUP_WIDTH);
                add(ui)
            })
            .inner
    });
    shown.inner
}

/// The edit a pick makes: the choice replaces the trigger or the pending filter; a list-opening choice removes
/// the `/command` and opens its list there.
fn apply_pick(state: &mut PopupState, frame: &PopupFrame<'_>, request: &Request, picked: Picked) -> Option<Edited> {
    let trigger = Trigger { kind: TriggerKind::Slash, start: request.start, query: request.query.clone() };
    let is_pending = matches!(request.kind, RequestKind::Pending(_));
    let snippet = match picked {
        Picked::Emoji(text) => Snippet::new(text),
        Picked::Choice(ChoiceAction::Insert(snippet)) => snippet,
        Picked::Choice(ChoiceAction::Nothing) => return None,
        Picked::Choice(ChoiceAction::Open(kind)) => {
            state.links = match kind {
                PendingKind::LinkBoard => Arc::from(frame.source.boards()),
                PendingKind::LinkItem => Arc::from(frame.source.items()),
                PendingKind::Video => Arc::from(frame.source.videos()),
                PendingKind::Image => Arc::from(frame.source.images()),
                PendingKind::Emoji => Arc::from(Vec::new()),
            };
            state.pending = Some(Pending { kind, start: request.start });
            return Some(complete::replace_trigger(frame.text, &trigger, frame.caret, &Snippet::new("")));
        }
    };
    if is_pending {
        state.pending = None;
    }
    let snippet = match request.kind {
        RequestKind::Pending(PendingKind::Video | PendingKind::Image) => {
            on_its_own_line(frame.text, request.start, snippet)
        }
        RequestKind::Pending(_) | RequestKind::Trigger(_) => snippet,
    };
    Some(complete::replace_trigger(frame.text, &trigger, frame.caret, &snippet))
}

/// A video or picture block must sit alone on its line: a line break goes before it unless the command was typed at
/// the start of a line, and another after it.
fn on_its_own_line(text: &str, start: usize, snippet: Snippet) -> Snippet {
    let is_line_start = start == 0 || text.get(..start).is_some_and(|before| before.ends_with('\n'));
    let lead = if is_line_start { "" } else { "\n" };
    let source = format!("{lead}{}\n", snippet.text);
    Snippet { caret: source.len(), text: source }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct People(Vec<String>);

    impl CompletionSource for People {
        fn people(&self) -> Vec<String> {
            self.0.clone()
        }

        fn boards(&self) -> Vec<LinkChoice> {
            vec![LinkChoice { label: "Moodboard".into(), detail: String::new(), source: "[Moodboard](fc://board/7)".into() }]
        }

        fn items(&self) -> Vec<LinkChoice> {
            Vec::new()
        }

        fn images(&self) -> Vec<LinkChoice> {
            let source = "![Sunset on the moor](asset:ab12cd.png)".to_owned();
            vec![LinkChoice { label: "Sunset on the moor".into(), detail: "Image".into(), source }]
        }
    }

    /// A source that names a few commands in another language, as the app's does.
    struct Spanish;

    impl CompletionSource for Spanish {
        fn people(&self) -> Vec<String> {
            Vec::new()
        }

        fn boards(&self) -> Vec<LinkChoice> {
            Vec::new()
        }

        fn items(&self) -> Vec<LinkChoice> {
            Vec::new()
        }

        fn words<'a>(&self, text: &'a str) -> &'a str {
            match text {
                "Heading" => "Encabezado",
                "Image" => "Imagen",
                "No image card matches" => "Ninguna imagen coincide",
                other => other,
            }
        }
    }

    fn frame<'a>(text: &'a str, source: &'a People) -> PopupFrame<'a> {
        PopupFrame {
            id: egui::Id::unique("popup-test"),
            text,
            caret: text.len(),
            caret_rect: Rect::from_min_size(egui::Pos2::ZERO, vec2(1.0, 16.0)),
            source,
            is_document: false,
            has_focus: true,
        }
    }

    #[test]
    fn a_mention_lists_matching_people_and_inserts_their_handle() {
        let people = vec!["Ana".to_owned(), "Bruno Díaz".to_owned()];
        let choices = mention_choices(&people, &[], "bru");
        assert_eq!(choices.len(), 1);
        let ChoiceAction::Insert(snippet) = &choices[0].action else { panic!("an insert") };
        assert_eq!(snippet.text, "@{Bruno Díaz} ");
    }

    #[test]
    fn a_mention_offers_agents_after_the_people_and_marks_them() {
        let people = vec!["Kiro Fan".to_owned()];
        let agents = vec!["kiro".to_owned(), "kiro fan".to_owned()];
        let choices = mention_choices(&people, &agents, "kir");
        let labels: Vec<(&str, &str)> = choices.iter().map(|c| (c.label.as_str(), c.detail.as_str())).collect();
        assert_eq!(labels, vec![("Kiro Fan", ""), ("kiro", "Agent")], "an agent named like a person is left out");
    }

    #[test]
    fn picking_link_to_a_board_removes_the_command_and_opens_the_board_list_there() {
        let source = People(Vec::new());
        let text = "/link to a b";
        let popup_frame = frame(text, &source);
        let mut state = PopupState::default();
        let opened = request(&mut state, &popup_frame).unwrap();
        let edited = apply_pick(&mut state, &popup_frame, &opened, Picked::Choice(ChoiceAction::Open(PendingKind::LinkBoard)));
        assert_eq!(edited.unwrap().text, "");
        assert_eq!(state.pending, Some(Pending { kind: PendingKind::LinkBoard, start: 0 }));
        assert_eq!(state.links.len(), 1);

        let typed = "mood";
        let popup_frame = frame(typed, &source);
        let opened = request(&mut state, &popup_frame).unwrap();
        assert_eq!(opened.query, "mood");
        let choices = link_choices(&state.links, &opened.query, PendingKind::LinkBoard, &source);
        let ChoiceAction::Insert(snippet) = &choices[0].action else { panic!("an insert") };
        let pick = Picked::Choice(ChoiceAction::Insert(snippet.clone()));
        let edited = apply_pick(&mut state, &popup_frame, &opened, pick).unwrap();
        assert_eq!(edited.text, "[Moodboard](fc://board/7)");
        assert_eq!(state.pending, None);
    }

    #[test]
    fn slash_image_is_offered_in_documents_only_and_opens_the_list_of_pictures() {
        let source = People(Vec::new());
        assert!(slash_choices("image", false, &source).is_empty(), "a note can't hold a picture inline");
        let choices = slash_choices("image", true, &source);
        assert_eq!(choices[0].label, "Image");
        assert!(matches!(choices[0].action, ChoiceAction::Open(PendingKind::Image)));
    }

    #[test]
    fn picking_image_lists_the_pictures_and_a_pick_goes_on_a_line_of_its_own() {
        let source = People(Vec::new());
        let document = |text| PopupFrame { is_document: true, ..frame(text, &source) };
        let mut state = PopupState::default();
        let popup_frame = document("see\n/image");
        let opened = request(&mut state, &popup_frame).unwrap();
        let open = Picked::Choice(ChoiceAction::Open(PendingKind::Image));
        let edited = apply_pick(&mut state, &popup_frame, &opened, open).unwrap();
        assert_eq!(edited.text, "see\n", "the command is removed and its list opens there");
        assert_eq!(state.pending, Some(Pending { kind: PendingKind::Image, start: 4 }));
        assert_eq!(state.links.len(), 1);

        let popup_frame = document("see\nsun");
        let opened = request(&mut state, &popup_frame).unwrap();
        let choices = link_choices(&state.links, &opened.query, PendingKind::Image, &source);
        assert_eq!(choices[0].label, "Sunset on the moor");
        let ChoiceAction::Insert(snippet) = &choices[0].action else { panic!("an insert") };
        let pick = Picked::Choice(ChoiceAction::Insert(snippet.clone()));
        let edited = apply_pick(&mut state, &popup_frame, &opened, pick).unwrap();
        assert_eq!(edited.text, "see\n![Sunset on the moor](asset:ab12cd.png)\n");
        assert_eq!(state.pending, None);
        let none = link_choices(&state.links, "zzz", PendingKind::Image, &source);
        assert_eq!(none[0].label, "No image card matches");
    }

    #[test]
    fn the_sources_words_name_the_commands_and_the_search_finds_them_by_the_translated_name_too() {
        let source = Spanish;
        let by_translation = slash_choices("encab", false, &source);
        assert_eq!(by_translation[0].label, "Encabezado");
        let by_english = slash_choices("head", false, &source);
        assert!(by_english.iter().any(|choice| choice.label == "Encabezado"), "English still finds it");
        let image = slash_choices("imag", true, &source);
        assert_eq!(image[0].label, "Imagen");
        let none = link_choices(&[], "x", PendingKind::Image, &source);
        assert_eq!(none[0].label, "Ninguna imagen coincide");
        assert_eq!(slash_choices("encab", false, &People(Vec::new())).len(), 0, "English names only without words()");
    }

    #[test]
    fn a_picked_video_goes_on_a_line_of_its_own() {
        let video = || Snippet::new("![](fc://item/1/5)");
        assert_eq!(on_its_own_line("intro /vid", 6, video()).text, "\n![](fc://item/1/5)\n");
        assert_eq!(on_its_own_line("intro\n/vid", 6, video()).text, "![](fc://item/1/5)\n");
        assert_eq!(on_its_own_line("/vid", 0, video()).text, "![](fc://item/1/5)\n");
    }

    #[test]
    fn a_pending_list_closes_on_a_new_line() {
        let source = People(Vec::new());
        let mut state = PopupState { pending: Some(Pending { kind: PendingKind::Emoji, start: 0 }), ..Default::default() };
        assert!(request(&mut state, &frame("cat\n", &source)).is_none());
        assert_eq!(state.pending, None);
    }

    #[test]
    fn escape_keeps_a_trigger_closed_until_it_changes() {
        let source = People(vec!["Ana".into()]);
        let mut state = PopupState::default();
        let request_at = request(&mut state, &frame("hi @an", &source)).unwrap();
        close(&mut state, &request_at);
        assert!(request(&mut state, &frame("hi @ana", &source)).is_none(), "same trigger, still closed");
        assert!(request(&mut state, &frame("hi @ana x", &source)).is_none(), "no trigger any more");
        assert!(request(&mut state, &frame("hi @ana x @b", &source)).is_some(), "a new trigger opens");
    }

    #[test]
    fn slash_date_inserts_a_date_and_slash_emoji_opens_the_picker() {
        let source = People(Vec::new());
        let choices = slash_choices("date", false, &source);
        let ChoiceAction::Insert(snippet) = &choices[0].action else { panic!("an insert") };
        assert_eq!(snippet.text.len(), "2026-11-22".len());
        let choices = slash_choices("emoji", false, &source);
        assert!(matches!(choices[0].action, ChoiceAction::Open(PendingKind::Emoji)));
    }
}

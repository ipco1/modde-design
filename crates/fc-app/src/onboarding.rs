//! The onboarding (pen `54 · Onboarding`, `mzJBQ`; notes in `docs/design/onboarding.md`): five steps over the whole
//! window on the first run (Welcome, Make it yours, Three modes, Connect your agent, Start), then three tips on the
//! board ([`coach`]). Help › Welcome tour shows it again.
//!
//! When it opens: the projects folder was empty, so the app started on the sample project, and the preferences say
//! the onboarding was never finished (`has_finished_onboarding`). Skip setup and the last step both set that flag.
//!
//! MCP parity: the onboarding changes nothing of its own. Its choices go through the paths the rest of the app
//! uses, each with its tool: the name is `people_rename` on person 0, the colour `prefs_set` `cursor_color`, the
//! theme `view_set` `theme` / `prefs_set` `theme_follows_system`, the sample `project_import_sample`, an empty board
//! `project_create`, files `media_import`. Which step shows, and the tips, are view state (UI-only, like Home).

mod coach;
mod preview;
mod steps;
#[cfg(test)]
mod tests;

pub(crate) use coach::{Target, note_target, show_tips};

use crate::app::FrankApp;
use crate::i18n::tr;
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize};
use eframe::egui::{self, Align, Key, Layout, Rect, Ui, pos2, vec2};
use fc_core::ids::PersonId;
use fc_core::people::{PeopleCommand, PersonRename};
use fc_core::remote::PrefsSet;
use fc_core::{BoardId, Command};

/// The top bar (pen `Top Bar`): 56 tall, 24 px in from the sides, the isotipo 20 px and 8 px to the name.
const TOP_BAR_HEIGHT: f32 = 56.0;
const TOP_BAR_PADDING_X: f32 = 24.0;
const LOGO_SIZE: f32 = 20.0;
const LOGO_GAP: f32 = 8.0;
/// The step dots (`Onboarding/StepDot`): 6 px, the current one 20 wide, 6 px apart.
const DOT_SIZE: f32 = 6.0;
const DOT_CURRENT_WIDTH: f32 = 20.0;
const DOT_GAP: f32 = 6.0;
/// The body under the top bar (pen `Body`): 8 px above, 32 on the other sides, 32 between the step and the preview.
const BODY_PADDING_TOP: f32 = 8.0;
const BODY_PADDING: f32 = 32.0;
const BODY_GAP: f32 = 32.0;
/// The step's column: 616 wide, its content 72 px from the top and 40 from the sides, the footer 16 from the bottom.
// ponytail: the pen pads the sides 48; 40 lets the three 168 px theme cards (536 with their gaps) fit the column.
const COLUMN_WIDTH: f32 = 616.0;
const COLUMN_PADDING_TOP: f32 = 72.0;
const COLUMN_PADDING_X: f32 = 40.0;
const COLUMN_PADDING_BOTTOM: f32 = 16.0;
const FOOTER_HEIGHT: f32 = 32.0;
/// Narrower than this, the preview gives its room to the step.
const MIN_PREVIEW_WIDTH: f32 = 240.0;
const PREVIEW_RADIUS: u8 = 16;

/// The five steps, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Welcome,
    Profile,
    Modes,
    Agent,
    Start,
}

impl Step {
    const ALL: [Step; 5] = [Step::Welcome, Step::Profile, Step::Modes, Step::Agent, Step::Start];

    fn index(self) -> usize {
        Step::ALL.iter().position(|step| *step == self).unwrap_or(0)
    }

    fn next(self) -> Option<Step> {
        Step::ALL.get(self.index() + 1).copied()
    }

    fn previous(self) -> Option<Step> {
        self.index().checked_sub(1).and_then(|index| Step::ALL.get(index).copied())
    }
}

/// Where the user wants to begin (step Start).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum StartChoice {
    #[default]
    Sample,
    EmptyBoard,
    ImportFiles,
}

/// Which harness the Connect your agent step explains.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum AgentHost {
    #[default]
    Kiro,
    Other,
}

/// Why the onboarding is on screen: the first run, where the sample is already the open project, or Help ›
/// Welcome tour, where "Open the sample project" adds a fresh copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Origin {
    FirstRun,
    Tour,
}

#[derive(Default)]
pub struct OnboardingState {
    /// The step on screen; `None` while the onboarding is closed.
    step: Option<Step>,
    origin: Option<Origin>,
    /// The name field of Make it yours, filled from person 0 when the onboarding opens.
    name: String,
    agent_host: AgentHost,
    start: StartChoice,
    /// The tip on the board after the last step, while the tips run.
    tip: Option<coach::Tip>,
}

impl OnboardingState {
    /// The state a new window starts with: the first step when this is a first run that never finished the
    /// onboarding, closed otherwise.
    pub fn at_start(is_first_run: bool) -> Self {
        let has_finished = crate::prefs::with(|prefs| prefs.has_finished_onboarding);
        let mut state = OnboardingState::default();
        if is_first_run && !has_finished {
            state.step = Some(Step::Welcome);
            state.origin = Some(Origin::FirstRun);
        }
        state
    }

}

/// Whether the onboarding takes the whole window this frame (the frame loop draws it instead of the shell).
pub fn covers_window(app: &FrankApp) -> bool {
    app.onboarding_ui.step.is_some()
}

/// Help › Welcome tour: the onboarding from its first step, over whatever is open.
pub fn open_tour(app: &mut FrankApp) {
    app.onboarding_ui.step = Some(Step::Welcome);
    app.onboarding_ui.origin = Some(Origin::Tour);
    app.onboarding_ui.tip = None;
    app.onboarding_ui.name = own_name(app);
}

/// The name of person 0, the local user, as the name field starts.
fn own_name(app: &FrankApp) -> String {
    let person = app.ws.people.iter().find(|person| person.id == PersonId::LOCAL);
    person.map(|person| person.name.clone()).unwrap_or_default()
}

/// Draws the step on screen over the whole window, and applies what was clicked.
pub fn show(app: &mut FrankApp, ui: &mut Ui) {
    let Some(step) = app.onboarding_ui.step else { return };
    if app.onboarding_ui.name.is_empty() && step == Step::Welcome {
        app.onboarding_ui.name = own_name(app);
    }
    let window = ui.max_rect();
    ui.painter().rect_filled(window, 0.0, theme::bg_canvas());
    let mut actions = Vec::new();
    let bar = Rect::from_min_size(window.min, vec2(window.width(), TOP_BAR_HEIGHT));
    top_bar(ui, bar, step, &mut actions);
    let body = Rect::from_min_max(pos2(window.left(), bar.bottom()), window.max);
    let inner = Rect::from_min_max(
        pos2(body.left() + BODY_PADDING, body.top() + BODY_PADDING_TOP),
        pos2(body.right() - BODY_PADDING, body.bottom() - BODY_PADDING),
    );
    let room_for_preview = inner.width() - COLUMN_WIDTH - BODY_GAP;
    let column_width = if room_for_preview >= MIN_PREVIEW_WIDTH { COLUMN_WIDTH } else { inner.width() };
    let column = Rect::from_min_size(inner.min, vec2(column_width, inner.height()));
    step_column(app, ui, column, step, &mut actions);
    if room_for_preview >= MIN_PREVIEW_WIDTH {
        let preview = Rect::from_min_max(pos2(column.right() + BODY_GAP, inner.top()), inner.max);
        preview_panel(app, ui, preview, step);
    }
    let is_typing = ui.ctx().egui_wants_keyboard_input();
    if !is_typing && ui.input(|input| input.key_pressed(Key::Enter)) {
        actions.push(Action::Next);
    }
    for action in actions {
        apply(app, ui.ctx(), action);
    }
}

/// What a click in the onboarding asks for, applied after it is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Next,
    Back,
    Skip,
    PickColor(u8),
    PickHost(AgentHost),
    PickStart(StartChoice),
    CopyConfig,
}

/// The top bar: the isotipo and the name, the step dots in the middle (not on Welcome), Skip setup on the right.
fn top_bar(ui: &mut Ui, bar: Rect, step: Step, actions: &mut Vec<Action>) {
    let painter = ui.painter();
    let logo_min = pos2(bar.left() + TOP_BAR_PADDING_X, bar.center().y - LOGO_SIZE / 2.0);
    let logo = Rect::from_min_size(logo_min, vec2(LOGO_SIZE, LOGO_SIZE));
    widgets::paint_logo(painter, logo);
    let name_pos = pos2(logo.right() + LOGO_GAP, bar.center().y);
    let name_font = theme::semibold(theme::UI_LG);
    painter.text(name_pos, egui::Align2::LEFT_CENTER, crate::settings::APP_NAME, name_font, theme::text_primary());
    if step != Step::Welcome {
        paint_dots(painter, bar.center(), step);
    }
    let right_max = pos2(bar.right() - TOP_BAR_PADDING_X, bar.bottom());
    let right = Rect::from_min_max(pos2(bar.center().x, bar.top()), right_max);
    let mut right_ui = child(ui, right, Layout::right_to_left(Align::Center));
    if widgets::button(&mut right_ui, ButtonKind::Ghost, ButtonSize::Small, None, "Skip setup").clicked() {
        actions.push(Action::Skip);
    }
}

/// A child `Ui` laid out in `rect`.
fn child(ui: &mut Ui, rect: Rect, layout: Layout) -> Ui {
    ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(layout))
}

/// One dot per step after Welcome: done, current (wide, the accent) or still to do.
fn paint_dots(painter: &egui::Painter, center: egui::Pos2, step: Step) {
    let dotted = &Step::ALL[1..];
    let width = DOT_CURRENT_WIDTH + (dotted.len() - 1) as f32 * DOT_SIZE + (dotted.len() - 1) as f32 * DOT_GAP;
    let mut left = center.x - width / 2.0;
    for dot in dotted {
        let is_current = *dot == step;
        let dot_width = if is_current { DOT_CURRENT_WIDTH } else { DOT_SIZE };
        let fill = if is_current {
            theme::accent()
        } else if dot.index() < step.index() {
            theme::text_secondary()
        } else {
            theme::border_strong()
        };
        let rect = Rect::from_min_size(pos2(left, center.y - DOT_SIZE / 2.0), vec2(dot_width, DOT_SIZE));
        painter.rect_filled(rect, DOT_SIZE / 2.0, fill);
        left = rect.right() + DOT_GAP;
    }
}

/// The step's column: its content (scrolling when the window is short), then the footer with Back and the step's
/// main button.
fn step_column(app: &mut FrankApp, ui: &mut Ui, column: Rect, step: Step, actions: &mut Vec<Action>) {
    let content = Rect::from_min_max(
        pos2(column.left() + COLUMN_PADDING_X, column.top() + COLUMN_PADDING_TOP),
        pos2(column.right() - COLUMN_PADDING_X, column.bottom() - COLUMN_PADDING_BOTTOM - FOOTER_HEIGHT - BODY_GAP),
    );
    let builder = egui::UiBuilder::new().id_salt("fc-onboarding-step").max_rect(content);
    let mut content_ui = ui.new_child(builder.layout(Layout::top_down(Align::Min)));
    let scroll = egui::ScrollArea::vertical().id_salt(("fc-onboarding-scroll", step.index()));
    scroll.auto_shrink([false, false]).show(&mut content_ui, |ui| {
        ui.set_width(content.width());
        steps::show(app, ui, step, actions);
    });
    let footer = Rect::from_min_size(
        pos2(content.left(), column.bottom() - COLUMN_PADDING_BOTTOM - FOOTER_HEIGHT),
        vec2(content.width(), FOOTER_HEIGHT),
    );
    footer_row(app, ui, footer, step, actions);
}

/// Back on the left (from the second step on), the step's main button on the right, and what sits beside them.
fn footer_row(app: &FrankApp, ui: &mut Ui, footer: Rect, step: Step, actions: &mut Vec<Action>) {
    let mut left_ui = child(ui, footer, Layout::left_to_right(Align::Center));
    match step {
        Step::Welcome => {
            let note = tr("No account needed. Projects stay on this computer.");
            left_ui.label(egui::RichText::new(note).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
        }
        Step::Profile | Step::Modes | Step::Agent | Step::Start => {
            if widgets::button(&mut left_ui, ButtonKind::Ghost, ButtonSize::Medium, None, "Back").clicked() {
                actions.push(Action::Back);
            }
        }
    }
    let mut right_ui = child(ui, footer, Layout::right_to_left(Align::Center));
    right_ui.spacing_mut().item_spacing.x = 8.0;
    let label = main_button_label(step, app.onboarding_ui.start);
    let main = widgets::button(&mut right_ui, ButtonKind::Primary, ButtonSize::Medium, None, label);
    if main.clicked() {
        actions.push(Action::Next);
    }
    if step == Step::Agent
        && widgets::button(&mut right_ui, ButtonKind::Ghost, ButtonSize::Medium, None, "Skip for now").clicked()
    {
        actions.push(Action::Next);
    }
}

/// The main button's words: Get started, Continue, or on the last step what the chosen start does.
fn main_button_label(step: Step, start: StartChoice) -> &'static str {
    match (step, start) {
        (Step::Welcome, _) => "Get started",
        (Step::Profile | Step::Modes | Step::Agent, _) => "Continue",
        (Step::Start, StartChoice::Sample) => "Open the sample project",
        (Step::Start, StartChoice::EmptyBoard) => "Create the board",
        (Step::Start, StartChoice::ImportFiles) => "Choose files…",
    }
}

/// The preview on the right: a rounded panel with the step's picture.
fn preview_panel(app: &FrankApp, ui: &mut Ui, rect: Rect, step: Step) {
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, PREVIEW_RADIUS, theme::bg_panel());
    let edge = egui::Stroke::new(1.0, theme::palette().border_subtle);
    painter.rect_stroke(rect, PREVIEW_RADIUS, edge, egui::StrokeKind::Inside);
    let seen = preview::Seen { name: shown_name(app), color: own_color() };
    preview::paint(&painter, rect, step, app.onboarding_ui.start, &seen);
}

/// The name the previews write on your cursor.
fn shown_name(app: &FrankApp) -> String {
    let typed = app.onboarding_ui.name.trim();
    if typed.is_empty() { tr("You").to_owned() } else { typed.to_owned() }
}

/// Your colour, as the preferences hold it.
fn own_color() -> egui::Color32 {
    widgets::person_color(usize::from(crate::prefs::with(|prefs| prefs.cursor_color)))
}

/// Applies one action of the onboarding.
pub(crate) fn apply(app: &mut FrankApp, ctx: &egui::Context, action: Action) {
    let Some(step) = app.onboarding_ui.step else { return };
    match action {
        Action::Next => leave_step(app, ctx, step),
        Action::Back => app.onboarding_ui.step = step.previous().or(Some(step)),
        Action::Skip => {
            save_name(app);
            close(app);
        }
        Action::PickColor(color) => {
            let set = PrefsSet { cursor_color: Some(color), ..Default::default() };
            crate::settings::apply(app, &set);
        }
        Action::PickHost(host) => app.onboarding_ui.agent_host = host,
        Action::PickStart(start) => app.onboarding_ui.start = start,
        Action::CopyConfig => {
            ctx.copy_text(crate::settings::agent::mcp_config(&app.root));
            crate::toast::push(ctx, crate::toast::Toast::success("Copied the MCP config"));
        }
    }
}

/// Continue: the name is kept when Make it yours is left; the last step starts the chosen way and the tips.
fn leave_step(app: &mut FrankApp, ctx: &egui::Context, step: Step) {
    if step == Step::Profile {
        save_name(app);
    }
    if let Some(next) = step.next() {
        app.onboarding_ui.step = Some(next);
        return;
    }
    let start = app.onboarding_ui.start;
    close(app);
    begin(app, ctx, start);
    app.onboarding_ui.tip = Some(coach::Tip::first());
}

/// Renames person 0 to the typed name, when it is new and not empty.
fn save_name(app: &mut FrankApp) {
    let name = app.onboarding_ui.name.trim().to_owned();
    if name.is_empty() || name == own_name(app) {
        return;
    }
    let rename = PersonRename { person: PersonId::LOCAL, name };
    // A refusal (editing locked) is on the status line; the onboarding goes on.
    let _ = app.dispatch(Command::People(PeopleCommand::Rename(rename)));
}

/// Closes the onboarding for good: the preferences remember it was seen.
fn close(app: &mut FrankApp) {
    app.onboarding_ui.step = None;
    crate::prefs::update(|prefs| prefs.has_finished_onboarding = true);
}

/// Opens what the last step chose: the sample (already open on a first run), a new empty project, or a new
/// project with the file picker over it.
fn begin(app: &mut FrankApp, ctx: &egui::Context, start: StartChoice) {
    app.dashboard_ui.is_open = false;
    match start {
        StartChoice::Sample => match app.onboarding_ui.origin {
            Some(Origin::FirstRun) => open_first_project(app),
            Some(Origin::Tour) | None => crate::sample::open_sample(app),
        },
        StartChoice::EmptyBoard => crate::dashboard::apply(app, crate::dashboard::Action::NewProject),
        StartChoice::ImportFiles => {
            crate::dashboard::apply(app, crate::dashboard::Action::NewProject);
            ctx.request_repaint();
            crate::import::open_upload_dialog(app, fc_core::v2(0.0, 0.0));
        }
    }
}

/// The first run's sample: the project the window started on, at its first board.
fn open_first_project(app: &mut FrankApp) {
    let first: Option<BoardId> = app.ws.projects.first().copied();
    if let Some(project) = first {
        app.open_board(project);
    }
}

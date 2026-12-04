//! The left column of each step (pen O-01 to O-05): the intro (step count, heading, lead) and the step's controls.

use super::{Action, AgentHost, StartChoice, Step};
use crate::app::FrankApp;
use crate::i18n::{tr, trf};
use crate::icons::{self, Icon};
use crate::remote::ClientState;
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize, FieldSize};
use eframe::egui::{self, Align2, Color32, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

/// Between the intro and the first group, and between groups (pen `Main` gap).
const GROUP_GAP: f32 = 32.0;
/// Inside the intro: the step count, the heading and the lead, 12 px apart.
const INTRO_GAP: f32 = 12.0;
/// Between a group's label and its control.
const LABEL_GAP: f32 = 10.0;
const HEADING_SIZE: f32 = 32.0;
const LEAD_SIZE: f32 = 15.0;
/// The lead's line: 15 px × 1.55 (pen).
const LEAD_LINE_HEIGHT: f32 = 23.0;
/// Welcome's isotipo (pen `Logo Large`).
const WELCOME_LOGO_SIZE: f32 = 48.0;
/// Welcome's four lines: an 18 px icon, 12 px to the text, 14 px between lines.
const FACT_ICON_SIZE: f32 = 18.0;
const FACT_GAP: f32 = 12.0;
const FACT_LINE_GAP: f32 = 14.0;
const FACT_HEIGHT: f32 = 20.0;
/// Make it yours's colours (`Onboarding/ColorSwatch`): a 32 px target with a 24 px dot, 8 px apart.
const SWATCH_SIZE: f32 = 32.0;
const SWATCH_DOT: f32 = 24.0;
const SWATCH_GAP: f32 = 8.0;
/// How many of the person colours the step offers (pen: eight).
const SWATCHES_SHOWN: u8 = 8;
/// Three modes's rows: a 40 px badge, 16 px to the text, 20 px between rows.
const BADGE_SIZE: f32 = 40.0;
const BADGE_RADIUS: u8 = 8;
const BADGE_ICON: f32 = 20.0;
const ROW_GAP: f32 = 16.0;
const MODE_ROW_GAP: f32 = 20.0;
/// `Onboarding/ChoiceCard`: 16 px inside, an 18 px radio, radius 12, 8 px between cards.
const CARD_PADDING: f32 = 16.0;
const CARD_RADIUS: u8 = 12;
const CARD_RADIO: f32 = 18.0;
const CARD_GAP: f32 = 8.0;
const TITLE_GAP: f32 = 2.0;
/// The MCP config block: 12 × 14 px inside, radius 8, 12 px mono text.
const CODE_PADDING: egui::Vec2 = egui::Vec2::new(14.0, 12.0);
const CODE_RADIUS: u8 = 8;
const CODE_SIZE: f32 = 12.0;
const STATUS_DOT: f32 = 8.0;

pub(super) fn show(app: &mut FrankApp, ui: &mut Ui, step: Step, actions: &mut Vec<Action>) {
    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
    match step {
        Step::Welcome => welcome(ui),
        Step::Profile => profile(app, ui, actions),
        Step::Modes => modes(ui),
        Step::Agent => agent(app, ui, actions),
        Step::Start => start(app, ui, actions),
    }
}

/// The step count (none on Welcome), the heading and the lead.
fn intro(ui: &mut Ui, count: Option<usize>, heading: &str, lead: &str) {
    if let Some(count) = count {
        let text = trf("Step {} of {}", &[&count, &4]);
        ui.label(RichText::new(text).font(theme::medium(theme::UI_SM)).color(theme::text_secondary()));
        ui.add_space(INTRO_GAP);
    }
    let heading = RichText::new(tr(heading)).font(theme::semibold(HEADING_SIZE)).color(theme::text_primary());
    ui.add(egui::Label::new(heading).wrap());
    ui.add_space(INTRO_GAP);
    let lead = RichText::new(tr(lead)).font(theme::regular(LEAD_SIZE)).color(theme::text_secondary());
    let lead = lead.line_height(Some(LEAD_LINE_HEIGHT));
    ui.add(egui::Label::new(lead).wrap());
    ui.add_space(GROUP_GAP);
}

/// A group's label (12 px medium) and the gap under it.
fn group_label(ui: &mut Ui, label: &str) {
    ui.label(RichText::new(tr(label)).font(theme::medium(theme::UI_SM)).color(theme::text_primary()));
    ui.add_space(LABEL_GAP);
}

// ---------------------------------------------------------------------------------------------------------------
// O-01 Welcome
// ---------------------------------------------------------------------------------------------------------------

const FACTS: [(Icon, &str); 4] = [
    (Icon::NotePencil, "Collect images, videos, GIFs and notes on a mood board"),
    (Icon::BoundingBox, "Turn them into web pages with frames and components"),
    (Icon::FilmStrip, "Animate a frame on an After Effects style timeline"),
    (Icon::Robot, "Every action is also an MCP tool for your agent"),
];

fn welcome(ui: &mut Ui) {
    let (logo, _) = ui.allocate_exact_size(vec2(WELCOME_LOGO_SIZE, WELCOME_LOGO_SIZE), Sense::hover());
    widgets::paint_logo(ui.painter(), logo);
    ui.add_space(GROUP_GAP);
    let lead = "One infinite canvas for your references, your story, your web designs and their motion. Your agent \
                can work on it with you.";
    intro(ui, None, "Welcome to Modde", lead);
    for (index, (icon, text)) in FACTS.into_iter().enumerate() {
        if index > 0 {
            ui.add_space(FACT_LINE_GAP);
        }
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), FACT_HEIGHT), Sense::hover());
        let icon_center = pos2(row.left() + FACT_ICON_SIZE / 2.0, row.center().y);
        let icon_rect = Rect::from_center_size(icon_center, egui::Vec2::splat(FACT_ICON_SIZE));
        icons::paint(ui.painter(), icon_rect, icon, theme::icon_secondary());
        let text_pos = pos2(icon_rect.right() + FACT_GAP, row.center().y);
        ui.painter().text(text_pos, Align2::LEFT_CENTER, tr(text), theme::regular(theme::UI_LG), theme::text_primary());
    }
}

// ---------------------------------------------------------------------------------------------------------------
// O-02 Make it yours
// ---------------------------------------------------------------------------------------------------------------

fn profile(app: &mut FrankApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    let lead = "Your name shows on the tasks you take and the comments you write; your colour on your cursor when \
                you share a board live.";
    intro(ui, Some(1), "Make it yours", lead);
    group_label(ui, "Your name");
    let width = ui.available_width();
    // The whole field's box: the response below is only the text inside it, inset by the field's padding.
    let field_rect = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(width, theme::FIELD_HEIGHT_LG));
    let field = widgets::Input::new(&mut app.onboarding_ui.name).hint("Your name").size(FieldSize::Large).width(width);
    let response = field.id_salt("fc-onboarding-name").show(ui);
    // ponytail: the shared field has no hairline at rest, and on the step's canvas colour it can't be seen; the pen's
    // `Auth/Field` box has one, drawn here until the shared field gets it. Focused, the field draws its own accent
    // outline, so this one would be a second box.
    if !response.has_focus() {
        ui.painter().rect_stroke(field_rect, theme::RADIUS_MD, Stroke::new(1.0, theme::border()), StrokeKind::Inside);
    }
    ui.add_space(GROUP_GAP);
    group_label(ui, "Your colour");
    let current = crate::prefs::with(|prefs| prefs.cursor_color);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = SWATCH_GAP;
        for color in 0..SWATCHES_SHOWN {
            if swatch(ui, color, color == current) {
                actions.push(Action::PickColor(color));
            }
        }
    });
    ui.add_space(GROUP_GAP);
    group_label(ui, "Theme");
    crate::settings::appearance::theme_picker(app, ui);
}

/// One colour of Make it yours. Returns whether it was clicked.
fn swatch(ui: &mut Ui, color: u8, is_selected: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(egui::Vec2::splat(SWATCH_SIZE), Sense::click());
    let fill = widgets::person_color(usize::from(color));
    let name = trf("Colour {}", &[&(usize::from(color) + 1)]);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, is_selected, &name));
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let painter = ui.painter();
    painter.circle_filled(rect.center(), SWATCH_DOT / 2.0, fill);
    let ring = if is_selected {
        Some(theme::text_primary())
    } else if response.hovered() {
        Some(theme::border_strong())
    } else {
        None
    };
    if let Some(ring) = ring {
        painter.circle_stroke(rect.center(), SWATCH_SIZE / 2.0 - 1.0, Stroke::new(2.0, ring));
    }
    widgets::focus_ring(ui, &response, rect, theme::RADIUS_XL);
    response.clicked()
}

// ---------------------------------------------------------------------------------------------------------------
// O-03 Three modes
// ---------------------------------------------------------------------------------------------------------------

/// The three modes, their switcher icons and what each is for.
const MODES: [(Icon, &str, &str); 3] = [
    (
        Icon::NotePencil,
        "Draft",
        "Mood boards and story. Drop images, videos, GIFs and notes, then link scenes into a branching story.",
    ),
    (
        Icon::BoundingBox,
        "Design",
        "Web pages with frames, auto layout, components and variables. Export to SVG and code.",
    ),
    (
        Icon::FilmStrip,
        "Motion",
        "Animate a frame on an After Effects style timeline, with eased keys and a graph editor.",
    ),
];

fn modes(ui: &mut Ui) {
    let lead = "Switch modes from the top bar. A frame you design can be animated in Motion and sent back to the mood \
                board as a preview card.";
    intro(ui, Some(2), "Three modes, one project", lead);
    let colors = [theme::mode_draft(), theme::mode_design(), theme::mode_motion()];
    for (index, ((icon, name, description), color)) in MODES.into_iter().zip(colors).enumerate() {
        if index > 0 {
            ui.add_space(MODE_ROW_GAP);
        }
        mode_row(ui, icon, name, description, color);
    }
}

/// A 40 px badge in the mode's colour, the mode's name and what it is for.
fn mode_row(ui: &mut Ui, icon: Icon, name: &str, description: &str, color: Color32) {
    let width = ui.available_width();
    let text_width = width - BADGE_SIZE - ROW_GAP;
    let title = ui.painter().layout_no_wrap(name.to_owned(), theme::semibold(LEAD_SIZE), theme::text_primary());
    let body = wrapped(ui, tr(description), theme::regular(theme::UI_MD), theme::text_secondary(), text_width);
    let height = BADGE_SIZE.max(title.size().y + 4.0 + body.size().y);
    let (row, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let badge = Rect::from_min_size(row.min, egui::Vec2::splat(BADGE_SIZE));
    let painter = ui.painter();
    painter.rect_filled(badge, BADGE_RADIUS, color);
    let icon_rect = Rect::from_center_size(badge.center(), egui::Vec2::splat(BADGE_ICON));
    icons::paint(painter, icon_rect, icon, theme::palette().icon_on_accent);
    let text_left = badge.right() + ROW_GAP;
    let title_height = title.size().y;
    painter.galley(pos2(text_left, row.top()), title, theme::text_primary());
    painter.galley(pos2(text_left, row.top() + title_height + 4.0), body, theme::text_secondary());
}

fn wrapped(ui: &Ui, text: &str, font: egui::FontId, color: Color32, width: f32) -> std::sync::Arc<egui::Galley> {
    ui.painter().layout(text.to_owned(), font, color, width)
}

// ---------------------------------------------------------------------------------------------------------------
// O-04 Connect your agent
// ---------------------------------------------------------------------------------------------------------------

fn agent(app: &mut FrankApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    let lead = "Every action in Modde is also an MCP tool. Connect Kiro or any MCP host and it builds boards next to \
                you, live. You can undo a whole agent turn.";
    intro(ui, Some(3), "Work next to your agent", lead);
    let host = app.onboarding_ui.agent_host;
    let hosts = [
        (AgentHost::Kiro, Icon::Robot, "Kiro", "Paste the config into .kiro/settings/mcp.json in your project."),
        (AgentHost::Other, Icon::Plug, "Another MCP host", "Paste the config into the host's MCP settings."),
    ];
    for (index, (choice, icon, title, description)) in hosts.into_iter().enumerate() {
        if index > 0 {
            ui.add_space(CARD_GAP);
        }
        if choice_card(ui, icon, title, description, choice == host) {
            actions.push(Action::PickHost(choice));
        }
    }
    ui.add_space(GROUP_GAP);
    let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
    let label_pos = pos2(head.left(), head.center().y);
    let label_font = theme::medium(theme::UI_SM);
    ui.painter().text(label_pos, Align2::LEFT_CENTER, tr("MCP config"), label_font, theme::text_primary());
    let builder = egui::UiBuilder::new().max_rect(head).layout(egui::Layout::right_to_left(egui::Align::Center));
    let mut button_ui = ui.new_child(builder);
    if widgets::button(&mut button_ui, ButtonKind::Ghost, ButtonSize::Small, Some(Icon::Copy), "Copy").clicked() {
        actions.push(Action::CopyConfig);
    }
    ui.add_space(LABEL_GAP);
    code_block(ui, &crate::settings::agent::mcp_config(&app.root));
    ui.add_space(LABEL_GAP * 2.0);
    connection_status(app, ui);
}

/// The config in mono on the canvas colour, wrapped to the column.
fn code_block(ui: &mut Ui, code: &str) {
    let width = ui.available_width();
    let galley = wrapped(ui, code, theme::mono(CODE_SIZE), theme::text_primary(), width - CODE_PADDING.x * 2.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, galley.size().y + CODE_PADDING.y * 2.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CODE_RADIUS, theme::bg_canvas());
    painter.rect_stroke(rect, CODE_RADIUS, Stroke::new(1.0, theme::palette().border_subtle), StrokeKind::Inside);
    painter.galley(rect.min + CODE_PADDING, galley, theme::text_primary());
}

/// Whether an agent reached the app: connected, waiting, or why it can't.
fn connection_status(app: &FrankApp, ui: &mut Ui) {
    let (dot, text) = connection(app);
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
    let dot_center = pos2(row.left() + STATUS_DOT / 2.0, row.center().y);
    ui.painter().circle_filled(dot_center, STATUS_DOT / 2.0, dot);
    let text_pos = pos2(dot_center.x + STATUS_DOT, row.center().y);
    ui.painter().text(text_pos, Align2::LEFT_CENTER, text, theme::regular(theme::UI_MD), theme::text_secondary());
    // The agent connects from another program: look again each second while the step waits.
    ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
}

/// The status dot's colour and its words.
fn connection(app: &FrankApp) -> (Color32, String) {
    let Some(server) = app.remote.as_ref().filter(|server| server.is_live()) else {
        return (theme::text_tertiary(), tr("Agents can reach this project while the app is closed.").to_owned());
    };
    if !crate::prefs::with(|prefs| prefs.is_agent_server_on) {
        return (theme::text_tertiary(), tr("The server for agents is stopped. Start it in Settings.").to_owned());
    }
    let now_ms = fc_core::author::unix_ms_now();
    let clients = server.clients(now_ms);
    match clients.iter().find(|client| client.state == ClientState::Connected) {
        Some(client) => (theme::success(), trf("{} is connected", &[&client.key.name])),
        None => (theme::warning(), tr("Waiting for an agent to connect…").to_owned()),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// O-05 Start
// ---------------------------------------------------------------------------------------------------------------

const EMPTY_BOARD: &str = "A blank mood board in a new project.";
const IMPORT_FILES: &str = "Images, videos, GIFs and PDFs, in a new project.";

fn start(app: &mut FrankApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    intro(ui, Some(4), "How do you want to start?", "You can open the sample again from Home at any time.");
    let current = app.onboarding_ui.start;
    let lead = "Hollow Pines: a game launch kit with a mood board, a trailer story, a website and a hero animation.";
    let choices = [
        (StartChoice::Sample, Icon::Sparkle, "Open the sample project", lead),
        (StartChoice::EmptyBoard, Icon::NotePencil, "Start with an empty board", EMPTY_BOARD),
        (StartChoice::ImportFiles, Icon::UploadSimple, "Import files", IMPORT_FILES),
    ];
    for (index, (choice, icon, title, description)) in choices.into_iter().enumerate() {
        if index > 0 {
            ui.add_space(CARD_GAP);
        }
        if choice_card(ui, icon, title, description, choice == current) {
            actions.push(Action::PickStart(choice));
        }
    }
}

/// `Onboarding/ChoiceCard`: a 40 px icon box, a title and its description, the radio on the right. Returns whether
/// it was clicked.
fn choice_card(ui: &mut Ui, icon: Icon, title: &str, description: &str, is_selected: bool) -> bool {
    let width = ui.available_width();
    let text_width = width - CARD_PADDING * 2.0 - BADGE_SIZE - ROW_GAP * 2.0 - CARD_RADIO;
    let title = tr(title);
    let title_galley = wrapped(ui, title, theme::medium(theme::UI_LG), theme::text_primary(), text_width);
    let body = wrapped(ui, tr(description), theme::regular(theme::UI_MD), theme::text_secondary(), text_width);
    let text_height = title_galley.size().y + TITLE_GAP + body.size().y;
    let height = BADGE_SIZE.max(text_height) + CARD_PADDING * 2.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, is_selected, title));
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let palette = theme::palette();
    let (fill, edge, edge_width) = if is_selected {
        (widgets::over(palette.accent_subtle, palette.bg_panel), palette.accent, 2.0)
    } else if response.hovered() {
        (widgets::over(palette.bg_hover, palette.bg_panel), palette.border_strong, 1.0)
    } else {
        (palette.bg_panel, palette.border_default, 1.0)
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CARD_RADIUS, fill);
    painter.rect_stroke(rect, CARD_RADIUS, Stroke::new(edge_width, edge), StrokeKind::Inside);
    let badge = Rect::from_min_size(
        pos2(rect.left() + CARD_PADDING, rect.center().y - BADGE_SIZE / 2.0),
        egui::Vec2::splat(BADGE_SIZE),
    );
    painter.rect_filled(badge, BADGE_RADIUS, theme::bg_canvas());
    let icon_rect = Rect::from_center_size(badge.center(), egui::Vec2::splat(BADGE_ICON));
    icons::paint(painter, icon_rect, icon, palette.icon_default);
    let text_left = badge.right() + ROW_GAP;
    let text_top = rect.center().y - text_height / 2.0;
    let title_height = title_galley.size().y;
    painter.galley(pos2(text_left, text_top), title_galley, theme::text_primary());
    painter.galley(pos2(text_left, text_top + title_height + TITLE_GAP), body, theme::text_secondary());
    let radio_center = pos2(rect.right() - CARD_PADDING - CARD_RADIO / 2.0, rect.center().y);
    if is_selected {
        painter.circle_filled(radio_center, CARD_RADIO / 2.0, palette.accent);
        painter.circle_filled(radio_center, 3.0, palette.icon_on_accent);
    } else {
        let edge = Stroke::new(1.5, palette.border_control);
        painter.circle(radio_center, CARD_RADIO / 2.0 - 0.75, palette.bg_panel, edge);
    }
    widgets::focus_ring(ui, &response, rect, CARD_RADIUS);
    response.clicked()
}

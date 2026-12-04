//! The Share modal (pen D-11, `Modal/share`), opened by the top bar's Share button.
//!
//! It shows what sharing means in a local app today, and only that: who can edit the project (you, and agents over
//! MCP), the board's stable link to copy (`fc://board/<id>/<slug>`, the one notes and MCP tools understand), and
//! the MCP config that connects an agent to this project. Invites with roles, the public read-only link and the
//! embed code need accounts and a server, so they are shown disabled with "Soon".
//!
//! Nothing here changes the model; copying goes to the clipboard and says so in a toast.

mod live;

use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::theme;
use crate::toast::{self, Toast};
use crate::widgets::{self, AvatarPerson, BadgeKind, ButtonKind, ButtonSize, IconButtonSize, TooltipExt};
use eframe::egui::{self, Align, Id, Layout, RichText, Ui, Vec2, vec2};
use crate::i18n::{tr, trf};

/// Width of the modal's content (the pen's modal is 600 wide with 24 px padding).
const CONTENT_WIDTH: f32 = 552.0;
/// Leading icon or avatar of a row.
const ROW_ICON_SIZE: f32 = 32.0;
const ROW_GAP: f32 = 12.0;
/// Space between the modal's sections.
const SECTION_GAP: f32 = 16.0;
/// Room on the right of a row for its trailing control (a role, a button, a badge).
const TRAILING_WIDTH: f32 = 120.0;
/// Inner padding of a read-only field (`Input/readonly`).
const FIELD_PADDING: i8 = 8;

/// Whether the modal is open, and what it shows, computed once when it opens.
pub struct ShareState {
    is_open: bool,
    project_name: String,
    board_link: String,
    mcp_config: String,
}

impl ShareState {
    pub const CLOSED: ShareState = ShareState {
        is_open: false,
        project_name: String::new(),
        board_link: String::new(),
        mcp_config: String::new(),
    };

    /// Opens the modal for the open board and its project.
    pub fn open(&mut self, app: &FrankApp) {
        let project = app.ws.path(app.current).first().copied().unwrap_or(app.current);
        let project_name = app.ws.board(project).map(|board| board.name.clone()).unwrap_or_default();
        let board_name = app.ws.board(app.current).map(|board| board.name.as_str()).unwrap_or_default();
        *self = ShareState {
            is_open: true,
            project_name,
            board_link: fc_core::board_info::board_link(app.current, board_name),
            mcp_config: crate::settings::mcp_config(&app.root, crate::settings::ConfigLayout::Indented),
        };
    }

    pub fn is_open(&self) -> bool {
        self.is_open
    }

    pub fn close(&mut self) {
        self.is_open = false;
    }
}

impl Default for ShareState {
    fn default() -> Self {
        Self::CLOSED
    }
}

/// What a click in the modal asks for.
enum Action {
    Live(live::LiveAction),
    Close,
    CopyLink,
    CopyConfig,
}

/// Draws the modal while it is open.
pub fn show(app: &mut FrankApp, ctx: &egui::Context, state: &mut ShareState) {
    if !state.is_open {
        return;
    }
    crate::collab::ui::probe_servers(&mut app.collab.share, ctx);
    let app_view: &FrankApp = app;
    let mut actions = Vec::new();
    let live_note = live_mode_note(app_view);
    let you = you(app_view);
    let mut live_actions = Vec::new();
    let modal = egui::Modal::new(Id::unique("fc-share"))
        .frame(widgets::modal_frame())
        .backdrop_color(theme::overlay_scrim())
        .show(ctx, |ui| {
            ui.set_width(CONTENT_WIDTH);
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            header(ui, &state.project_name, &mut actions);
            widgets::separator(ui);
            ui.add_space(SECTION_GAP / 2.0);
            live::section(app_view, ui, &state.project_name, &mut live_actions);
            ui.add_space(SECTION_GAP / 2.0);
            widgets::separator(ui);
            ui.add_space(SECTION_GAP / 2.0);
            invite_row(ui);
            ui.add_space(SECTION_GAP / 2.0);
            people_section(ui, &you, &live_note);
            ui.add_space(SECTION_GAP / 2.0);
            widgets::separator(ui);
            ui.add_space(SECTION_GAP / 2.0);
            link_section(ui, &state.board_link, &mut actions);
            ui.add_space(SECTION_GAP / 2.0);
            mcp_section(ui, &state.mcp_config, &mut actions);
            ui.add_space(SECTION_GAP / 2.0);
            soon_sections(ui);
        });
    if modal.should_close() {
        actions.push(Action::Close);
    }
    actions.extend(live_actions.into_iter().map(Action::Live));
    for action in actions {
        match action {
            Action::Live(action) => live::apply(app, ctx, action),
            Action::Close => state.is_open = false,
            Action::CopyLink => {
                ctx.copy_text(state.board_link.clone());
                toast::push(ctx, Toast::success(trf("Copied {}", &[&state.board_link])));
            }
            Action::CopyConfig => {
                ctx.copy_text(state.mcp_config.clone());
                toast::push(ctx, Toast::success("Copied the MCP config"));
            }
        }
    }
}

/// How agents reach this window: live (they edit as you watch) or not, and why.
fn live_mode_note(app: &FrankApp) -> String {
    match app.remote.as_ref().map(|remote| remote.note()) {
        Some(None) => "Live: an agent connected to this project edits it as you watch".to_owned(),
        Some(Some(note)) => note.to_owned(),
        None => "Starting live mode…".to_owned(),
    }
}

/// The local user's avatar (the same as in the top bar's avatar stack) and name. The first person of the workspace
/// is always the local user.
fn you(app: &FrankApp) -> (AvatarPerson, String) {
    let people = &app.ws.people;
    let Some(person) = people.first() else {
        return (AvatarPerson { initials: "?".to_owned(), color: theme::border_strong() }, "You".to_owned());
    };
    (widgets::person_avatar(people, person.id, &person.name), format!("{} (you)", person.name))
}

fn header(ui: &mut Ui, project_name: &str, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        let title = format!("Share “{project_name}”");
        ui.label(RichText::new(title).font(theme::semibold(theme::UI_LG)).color(theme::text_primary()));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if widgets::icon_button(ui, Icon::X, IconButtonSize::Small, false, "Close").clicked() {
                actions.push(Action::Close);
            }
        });
    });
}

/// Invite by email with a role: needs accounts, so disabled.
// ponytail: invites and roles are DR10.1–DR10.2; they need accounts and a server.
fn invite_row(ui: &mut Ui) {
    let reason = "Inviting people needs accounts: coming soon";
    ui.horizontal(|ui| {
        ui.add_enabled_ui(false, |ui| {
            let mut email = String::new();
            let field = egui::TextEdit::singleline(&mut email).hint_text(tr("Email address")).desired_width(300.0);
            ui.add(field).tooltip(reason);
            egui::ComboBox::from_id_salt("fc-share-role").selected_text("Can edit").width(112.0).show_ui(ui, |_| {});
            widgets::button(ui, ButtonKind::Primary, ButtonSize::Medium, None, "Invite").tooltip(reason);
        });
        widgets::badge(ui, BadgeKind::Soon, "Soon").tooltip(reason);
    });
}

fn people_section(ui: &mut Ui, you: &(AvatarPerson, String), live_note: &str) {
    section_label(ui, "People with access");
    let (avatar, name) = you;
    row(ui, RowLead::Avatar(avatar), name, "On this computer", |ui| {
        ui.label(RichText::new(tr("Owner")).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
    });
    row(ui, RowLead::Icon(Icon::PlugsConnected), "Agents over MCP", live_note, |ui| {
        ui.label(RichText::new(tr("Can edit")).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
    });
}

fn link_section(ui: &mut Ui, board_link: &str, actions: &mut Vec<Action>) {
    let detail = "Opens this board in Modde. Paste it in a note, a document or an agent's prompt.";
    row(ui, RowLead::Icon(Icon::Link), "Link to this board", detail, |_| {});
    ui.horizontal(|ui| {
        ui.add_space(ROW_ICON_SIZE + ROW_GAP - ui.spacing().item_spacing.x);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if widgets::button(ui, ButtonKind::Secondary, ButtonSize::Medium, Some(Icon::Copy), "Copy link").clicked() {
                actions.push(Action::CopyLink);
            }
            let width = ui.available_width() - f32::from(FIELD_PADDING) * 2.0;
            read_only_field(ui, board_link, width);
        });
    });
}

fn mcp_section(ui: &mut Ui, mcp_config: &str, actions: &mut Vec<Action>) {
    let detail = "Add this to your MCP host (Kiro, T3 Code…). Needs fc-mcp on your PATH.";
    row(ui, RowLead::Icon(Icon::Code), "Connect an agent", detail, |ui| {
        if widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, Some(Icon::Copy), "Copy config").clicked() {
            actions.push(Action::CopyConfig);
        }
    });
    ui.horizontal(|ui| {
        ui.add_space(ROW_ICON_SIZE + ROW_GAP - ui.spacing().item_spacing.x);
        egui::Frame::new()
            .fill(theme::bg_input())
            .corner_radius(theme::RADIUS_SM)
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let text = RichText::new(mcp_config).font(theme::mono(theme::UI_SM)).color(theme::text_primary());
                ui.add(egui::Label::new(text).selectable(true));
            });
    });
}

/// The public read-only link and the embed code: need a server, so disabled with "Soon".
// ponytail: DR10.4 (public link, password, downloads, comments) and DR10.4.6 (embed) need hosting.
fn soon_sections(ui: &mut Ui) {
    let public_detail = "Anyone with the link can view this board and its sub-boards.";
    row(ui, RowLead::Icon(Icon::Globe), "Public read-only link", public_detail, |ui| {
        ui.add_enabled_ui(false, |ui| {
            let mut is_public = false;
            widgets::switch(ui, &mut is_public, "");
        });
        widgets::badge(ui, BadgeKind::Soon, "Soon").tooltip("Public links need hosting: coming soon");
    });
    row(ui, RowLead::Icon(Icon::Code), "Embed code", "Show this board on a web page.", |ui| {
        widgets::badge(ui, BadgeKind::Soon, "Soon").tooltip("Embedding needs hosting: coming soon");
    });
}

fn section_label(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(theme::medium(theme::UI_SM)).color(theme::text_secondary()));
}

/// What leads a row: a person's avatar or an icon in a round chip.
enum RowLead<'a> {
    Avatar(&'a AvatarPerson),
    Icon(Icon),
}

/// One row: the lead, a title over a secondary detail line, and `trailing` on the right.
fn row(ui: &mut Ui, lead: RowLead<'_>, title: &str, detail: &str, trailing: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(ROW_ICON_SIZE), egui::Sense::hover());
        match lead {
            RowLead::Avatar(person) => widgets::paint_avatar(ui.painter(), rect.center(), ROW_ICON_SIZE, person),
            RowLead::Icon(icon) => {
                ui.painter().circle_filled(rect.center(), ROW_ICON_SIZE / 2.0, theme::bg_input());
                let icon_rect = egui::Rect::from_center_size(rect.center(), Vec2::splat(theme::ICON_SIZE));
                icons::paint(ui.painter(), icon_rect, icon, theme::icon_default());
            }
        }
        ui.add_space(ROW_GAP - ui.spacing().item_spacing.x);
        let text_width = ui.available_width() - TRAILING_WIDTH - ui.spacing().item_spacing.x;
        ui.allocate_ui_with_layout(vec2(text_width, ROW_ICON_SIZE), Layout::top_down(Align::Min), |ui| {
            ui.set_width(text_width);
            ui.spacing_mut().item_spacing.y = 0.0;
            let title = RichText::new(title).font(theme::medium(theme::UI_MD)).color(theme::text_primary());
            ui.add(egui::Label::new(title).truncate());
            let detail = RichText::new(detail).font(theme::regular(theme::UI_SM)).color(theme::text_secondary());
            ui.add(egui::Label::new(detail).wrap());
        });
        let trailing_size = vec2(ui.available_width(), ROW_ICON_SIZE);
        ui.allocate_ui_with_layout(trailing_size, Layout::right_to_left(Align::Center), trailing);
    });
}

/// A one-line field that shows `text` (truncated) and can't be edited (`Input/readonly`).
fn read_only_field(ui: &mut Ui, text: &str, width: f32) {
    egui::Frame::new()
        .fill(theme::bg_input())
        .corner_radius(theme::RADIUS_SM)
        .inner_margin(egui::Margin::same(FIELD_PADDING))
        .show(ui, |ui| {
            ui.set_width(width);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let shown = RichText::new(text).font(theme::regular(theme::UI_MD)).color(theme::text_secondary());
                ui.add(egui::Label::new(shown).truncate()).tooltip(text);
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn the_mcp_config_runs_fc_mcp_on_the_absolute_project_folder_in_both_layouts() {
        use crate::settings::{ConfigLayout, mcp_config};
        // Already absolute on each system, so the config carries it as it is; the quotes, the line break and (on
        // Windows) the backslashes must come out escaped and parse back.
        #[cfg(unix)]
        let path = "/tmp/fc-share \"quoted\"\nline";
        #[cfg(windows)]
        let path = "C:\\tmp\\fc-share \"quoted\"\nline";
        let root = Path::new(path);
        let indented = mcp_config(root, ConfigLayout::Indented);
        let one_line = mcp_config(root, ConfigLayout::OneLine);
        assert!(indented.lines().count() > 1);
        assert_eq!(one_line.lines().count(), 1);
        for config in [indented, one_line] {
            let parsed: serde_json::Value = serde_json::from_str(&config).unwrap();
            let server = &parsed["mcpServers"]["frankencanvas"];
            assert_eq!(server["command"], "fc-mcp");
            assert_eq!(server["args"][0], "--project");
            assert_eq!(server["args"][1], path);
        }
    }

    #[test]
    fn opening_the_modal_links_the_open_board_and_names_its_project() {
        let dir = std::env::temp_dir().join(format!("fc-share-open-{}", std::process::id()));
        let app = FrankApp::new(Some(dir));
        let mut state = ShareState::CLOSED;
        state.open(&app);
        assert!(state.is_open());
        assert_eq!(fc_core::board_info::parse_board_link(&state.board_link), Some(app.current));
        let project = app.ws.path(app.current)[0];
        assert_eq!(state.project_name, app.ws.board(project).unwrap().name);
    }
}

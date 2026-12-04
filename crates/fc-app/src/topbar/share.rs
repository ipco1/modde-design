//! The Share modal (pen D-11, `Modal/share`), opened by the top bar's Share button.
//!
//! It shows what sharing does today, and only that (pen `ipgdz`, "Signed out: local sharing"): the live session
//! (`live.rs`), who can edit the project (you, and agents over MCP), and the MCP config that connects an agent.
//! Nothing that doesn't work yet is shown, not even disabled: no email invites, public link or embed code (owner).
//!
//! Nothing here changes the model; copying goes to the clipboard and says so in a toast.

mod live;

use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::theme;
use crate::toast::{self, Toast};
use crate::widgets::{self, AvatarPerson, ButtonKind, ButtonSize, IconButtonSize};
use eframe::egui::{self, Align, Id, Layout, RichText, Ui, Vec2, vec2};
use crate::i18n::tr;

/// Width of the modal's content (the pen's modal is 600 wide with 24 px padding).
const CONTENT_WIDTH: f32 = 552.0;
/// Leading icon or avatar of a row.
const ROW_ICON_SIZE: f32 = 32.0;
const ROW_GAP: f32 = 12.0;
/// Space between the modal's sections.
const SECTION_GAP: f32 = 16.0;
/// Room on the right of a row for its trailing control (a role, a button, a badge).
const TRAILING_WIDTH: f32 = 120.0;
/// Inner padding of the MCP config's code block.
const CODE_PADDING: i8 = 12;

/// Whether the modal is open, and what it shows, computed once when it opens.
pub struct ShareState {
    is_open: bool,
    project_name: String,
    mcp_config: String,
}

impl ShareState {
    pub const CLOSED: ShareState = ShareState {
        is_open: false,
        project_name: String::new(),
        mcp_config: String::new(),
    };

    /// Opens the modal for the open board and its project.
    pub fn open(&mut self, app: &FrankApp) {
        let project = app.ws.path(app.current).first().copied().unwrap_or(app.current);
        let project_name = app.ws.board(project).map(|board| board.name.clone()).unwrap_or_default();
        *self = ShareState {
            is_open: true,
            project_name,
            mcp_config: crate::settings::mcp_config(&app.root, crate::settings::ConfigLayout::OneLine),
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
            people_section(ui, &you, &live_note);
            ui.add_space(SECTION_GAP / 2.0);
            widgets::separator(ui);
            ui.add_space(SECTION_GAP / 2.0);
            mcp_section(ui, &state.mcp_config, &mut actions);
        });
    if modal.should_close() {
        actions.push(Action::Close);
    }
    actions.extend(live_actions.into_iter().map(Action::Live));
    for action in actions {
        match action {
            Action::Live(action) => live::apply(app, ctx, action),
            Action::Close => state.is_open = false,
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

fn people_section(ui: &mut Ui, you: &(AvatarPerson, String), live_note: &str) {
    section_label(ui, "Who can edit");
    let (avatar, name) = you;
    row(ui, RowLead::Avatar(avatar), name, "On this computer", |ui| {
        ui.label(RichText::new(tr("Owner")).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
    });
    row(ui, RowLead::Icon(Icon::PlugsConnected), "Agents over MCP", live_note, |ui| {
        ui.label(RichText::new(tr("Can edit")).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
    });
}

/// "Connect an agent": the config in a code block, then what it does and Copy config (pen `ipgdz`).
fn mcp_section(ui: &mut Ui, mcp_config: &str, actions: &mut Vec<Action>) {
    section_label(ui, "Connect an agent");
    egui::Frame::new()
        .fill(theme::bg_input())
        .corner_radius(theme::RADIUS_SM)
        .inner_margin(egui::Margin::same(CODE_PADDING))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let text = RichText::new(mcp_config).font(theme::mono(theme::UI_SM)).color(theme::text_primary());
            ui.add(egui::Label::new(text).selectable(true).wrap());
        });
    ui.horizontal(|ui| {
        let note = RichText::new(tr("Agents connect over MCP to this project."));
        ui.label(note.font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if widgets::button(ui, ButtonKind::Secondary, ButtonSize::Medium, None, "Copy config").clicked() {
                actions.push(Action::CopyConfig);
            }
        });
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
    fn opening_the_modal_names_the_project_and_holds_its_mcp_config() {
        let dir = std::env::temp_dir().join(format!("fc-share-open-{}", std::process::id()));
        let app = FrankApp::new(Some(dir));
        let mut state = ShareState::CLOSED;
        state.open(&app);
        assert!(state.is_open());
        assert!(state.mcp_config.contains("--project"));
        let project = app.ws.path(app.current)[0];
        assert_eq!(state.project_name, app.ws.board(project).unwrap().name);
    }
}

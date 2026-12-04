//! The state behind the Share window's "Share live" section and the Join window, and the tasks they start
//! (collab-server.md §10). Drawing the Share section is `topbar/share/live.rs`; the Join window is here.
//!
//! No UI adds a server (owner, 2026-12-03). The Share window offers modde.design when it answers, and "Host on this
//! computer" or, when `collab_server` / `FRANKENCANVAS_SERVER` is set, that server named by its own `ServerInfo`.

use super::host::Host;
use super::http::{self, MODDE_DESIGN};
use super::start::{self, Progress, ShareInput, Task};
use crate::app::FrankApp;
use crate::i18n::tr;
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize};
use eframe::egui::{self, Id, RichText, Sense, vec2};
use fc_core::access::Role;
use fc_core::deep_link::JoinLink;
use fc_core::remote::{ShareServer, ShareStart};
use fc_sync::protocol::{MAX_NAME_CHARS, ServerInfo};
use std::path::PathBuf;
use std::sync::Arc;

/// Width of the Join windows' content (paste the link, then name and colour).
const JOIN_WINDOW_WIDTH: f32 = 420.0;

/// What asking a server who it is has come to.
#[derive(Default)]
pub enum Probe {
    #[default]
    NotAsked,
    Asking(Task<ServerInfo>),
    Ready(ServerInfo),
    Failed(String),
}

/// Which row of the Share window is picked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Choice {
    ModdeDesign,
    #[default]
    ThisComputer,
}

/// Where Start live session has got to.
#[derive(Default)]
pub enum Stage {
    #[default]
    Idle,
    /// Starting `fc-server` (and the tunnel); the share goes on when it is up.
    StartingHost { task: Task<Host>, project: Option<fc_core::BoardId> },
    Uploading { task: Task<PathBuf>, progress: Arc<Progress> },
    Failed(String),
}

#[derive(Default)]
pub struct ShareLive {
    pub modde: Probe,
    /// The `collab_server` / `FRANKENCANVAS_SERVER` server, when one is set.
    pub custom: Probe,
    pub choice: Choice,
    pub stage: Stage,
    /// The role the invite link on screen gives.
    pub link_role: Option<Role>,
    /// A server started by `collab_host_start` or the Host row, still coming up.
    pub hosting: Option<Task<Host>>,
    pub host_error: Option<String>,
}

impl ShareLive {
    /// The Share window opened: ask the servers again.
    pub fn reset_probes(&mut self) {
        self.modde = Probe::NotAsked;
        self.custom = Probe::NotAsked;
    }

    pub fn is_busy(&self) -> bool {
        matches!(self.stage, Stage::StartingHost { .. } | Stage::Uploading { .. })
    }

    /// The text of what is going on, for the Share window and `collab_status`.
    pub fn progress_text(&self) -> Option<String> {
        match &self.stage {
            Stage::Idle => None,
            Stage::StartingHost { .. } => Some("Starting a server on this computer…".to_owned()),
            Stage::Uploading { progress, .. } => Some(progress.text()),
            Stage::Failed(error) => Some(error.clone()),
        }
    }
}

/// The Join window: the link waiting for a name, then the task that gets the room.
#[derive(Default)]
pub struct JoinFlow {
    /// The "Join live session…" window where an invite link is pasted, with what is typed so far.
    pub paste: Option<PastedInvite>,
    pub prompt: Option<JoinPrompt>,
    task: Option<(Task<PathBuf>, Arc<Progress>)>,
    pub error: Option<String>,
}

impl JoinFlow {
    /// Whether a join is on its way.
    pub fn is_running(&self) -> bool {
        self.task.is_some()
    }
}

/// What the paste window holds: the text and, after Continue, why it isn't an invite link.
#[derive(Default)]
pub struct PastedInvite {
    pub text: String,
    pub error: Option<String>,
}

/// Opens the window to paste an invite link (the app menu's "Join live session…").
pub fn ask_for_invite(app: &mut FrankApp) {
    app.collab.join.paste = Some(PastedInvite::default());
}

pub struct JoinPrompt {
    pub link: JoinLink,
    pub name: String,
    pub color: usize,
}

/// A server of this app's own the Share window can offer (hidden unless set).
pub fn custom_server() -> Option<String> {
    http::custom_server()
}

fn asking(ctx: &egui::Context, server: String) -> Probe {
    Probe::Asking(Task::spawn(ctx, move || http::server_info(&server)))
}

/// Asks the servers the Share window may list, once per opening. Called while the window is drawn.
pub fn probe_servers(share: &mut ShareLive, ctx: &egui::Context) {
    if matches!(share.modde, Probe::NotAsked) {
        share.modde = asking(ctx, MODDE_DESIGN.to_owned());
    }
    if matches!(share.custom, Probe::NotAsked) {
        share.custom = match custom_server() {
            Some(server) => asking(ctx, server),
            None => Probe::Failed("none".to_owned()),
        };
    }
}

/// Asks the custom server again after "Try again".
pub fn retry_custom(share: &mut ShareLive, ctx: &egui::Context) {
    share.custom = match custom_server() {
        Some(server) => asking(ctx, server),
        None => Probe::Failed("none".to_owned()),
    };
}

fn settle(probe: &mut Probe) {
    if let Probe::Asking(task) = probe
        && let Some(result) = task.poll()
    {
        *probe = match result {
            Ok(info) => Probe::Ready(info),
            Err(error) => Probe::Failed(error),
        };
    }
}

/// Where the rooms of a server started on this computer are kept.
fn host_data_dir() -> PathBuf {
    let home = fc_core::project::default_root();
    home.with_file_name(format!("{} Hosted", home.file_name().map_or("Frankencanvas".into(), |name| name.to_string_lossy())))
}

/// The name and cursor colour the person shares as by default: the first person of the workspace.
fn default_person(app: &FrankApp) -> String {
    app.ws.people.first().map(|person| person.name.clone()).filter(|name| !name.trim().is_empty()).unwrap_or_else(|| "Me".to_owned())
}

/// The colour the user picked for themselves (onboarding › Make it yours, `prefs_set` `cursor_color`).
fn own_color() -> usize {
    usize::from(crate::prefs::with(|prefs| prefs.cursor_color))
}

/// `#RRGGBB` of the `index`-th colour a person can pick.
fn color_hex(index: usize) -> String {
    let [r, g, b, _] = widgets::person_color(index).to_array();
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// Start live session. Answers at once; the rest happens on worker threads and ends with the app switched to the
/// room's folder ([`poll_tasks`]).
pub fn begin_share(app: &mut FrankApp, ctx: &egui::Context, request: ShareStart) -> Result<(), String> {
    if app.collab.is_in_room() {
        return Err("this window is already in a live session; leave it first".to_owned());
    }
    if app.collab.share.is_busy() {
        return Err("a live session is already starting".to_owned());
    }
    let server = match request.server {
        ShareServer::ModdeDesign => Some(MODDE_DESIGN.to_owned()),
        ShareServer::ThisComputer => None,
        ShareServer::Default => custom_server(),
    };
    app.collab.share.stage = Stage::Idle;
    match server {
        Some(server) => {
            let token = if request.server == ShareServer::ModdeDesign { None } else { http::custom_admin_token() };
            upload(app, ctx, server, None, token, request.project);
        }
        None => {
            let running = app.collab.host.as_mut().and_then(|host| {
                host.is_running().then(|| (host.local_url.clone(), host.public_url.clone(), host.admin_token.clone()))
            });
            match running {
                Some((local, public, token)) => {
                    upload(app, ctx, local.clone(), Some(public).filter(|public| *public != local), token, request.project);
                }
                None => {
                    let data = host_data_dir();
                    let task = Task::spawn(ctx, move || Host::start(&data));
                    app.collab.share.stage = Stage::StartingHost { task, project: request.project };
                }
            }
        }
    }
    Ok(())
}

fn upload(
    app: &mut FrankApp,
    ctx: &egui::Context,
    server: String,
    public: Option<String>,
    admin_token: Option<String>,
    project: Option<fc_core::BoardId>,
) {
    let project = project.unwrap_or_else(|| app.ws.project_of(app.current));
    let input = ShareInput {
        workspace: app.snapshot(),
        project,
        assets_dir: fc_core::project::assets_dir(&app.root),
        server,
        public_server: public,
        admin_token,
        name: default_person(app),
        color: color_hex(own_color()),
        opened_from: app.root.clone(),
    };
    let progress = Arc::new(Progress::default());
    let worker_progress = progress.clone();
    let task = Task::spawn(ctx, move || start::share(input, &worker_progress));
    app.collab.share.stage = Stage::Uploading { task, progress };
}

/// Host on this computer, without sharing anything yet (`collab_host_start`).
pub fn begin_host(app: &mut FrankApp, ctx: &egui::Context) -> Result<(), String> {
    if app.collab.host.as_mut().is_some_and(|host| host.is_running()) || app.collab.share.hosting.is_some() {
        return Err("this computer is already hosting".to_owned());
    }
    let data = host_data_dir();
    app.collab.share.host_error = None;
    app.collab.share.hosting = Some(Task::spawn(ctx, move || Host::start(&data)));
    Ok(())
}

/// Opens the Join window for an invite link (an `fc://join?...` link was opened, or a link was pasted).
pub fn prompt_join(app: &mut FrankApp, link: JoinLink) {
    app.collab.join.error = None;
    let name = default_person(app);
    app.collab.join.prompt = Some(JoinPrompt { link, name, color: own_color() });
}

/// Join with a name and colour already chosen (`collab_join`).
pub fn begin_join(app: &mut FrankApp, ctx: &egui::Context, link: JoinLink, name: String, color: Option<String>) -> Result<(), String> {
    if app.collab.is_in_room() {
        return Err("this window is already in a live session; leave it first".to_owned());
    }
    if app.collab.join.task.is_some() {
        return Err("already joining a live session".to_owned());
    }
    let name = name.trim().to_owned();
    if name.is_empty() || name.chars().count() > MAX_NAME_CHARS {
        return Err(format!("the name must have 1 to {MAX_NAME_CHARS} characters"));
    }
    let color = color.unwrap_or_else(|| color_hex(own_color()));
    let progress = Arc::new(Progress::default());
    let worker_progress = progress.clone();
    let opened_from = app.root.clone();
    let task = Task::spawn(ctx, move || start::join(&link, &name, &color, opened_from, &worker_progress));
    app.collab.join.error = None;
    app.collab.join.task = Some((task, progress));
    Ok(())
}

/// Picks up what the worker threads finished.
pub fn poll_tasks(app: &mut FrankApp, ctx: &egui::Context) {
    settle(&mut app.collab.share.modde);
    settle(&mut app.collab.share.custom);
    if let Some(task) = &app.collab.share.hosting
        && let Some(result) = task.poll()
    {
        app.collab.share.hosting = None;
        match result {
            Ok(host) => app.collab.host = Some(host),
            Err(error) => app.collab.share.host_error = Some(error),
        }
    }
    poll_share(app, ctx);
    poll_join(app);
}

fn poll_share(app: &mut FrankApp, ctx: &egui::Context) {
    let stage = std::mem::take(&mut app.collab.share.stage);
    app.collab.share.stage = match stage {
        Stage::StartingHost { task, project } => match task.poll() {
            None => Stage::StartingHost { task, project },
            Some(Err(error)) => Stage::Failed(error),
            Some(Ok(host)) => {
                let (local, public, token) = (host.local_url.clone(), host.public_url.clone(), host.admin_token.clone());
                app.collab.host = Some(host);
                upload(app, ctx, local.clone(), Some(public).filter(|public| *public != local), token, project);
                std::mem::take(&mut app.collab.share.stage)
            }
        },
        Stage::Uploading { task, progress } => match task.poll() {
            None => {
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
                Stage::Uploading { task, progress }
            }
            Some(Err(error)) => Stage::Failed(error),
            Some(Ok(folder)) => {
                app.collab.open_invite = true;
                app.switch_project(folder);
                Stage::Idle
            }
        },
        other => other,
    };
}

fn poll_join(app: &mut FrankApp) {
    let Some((task, _)) = &app.collab.join.task else { return };
    match task.poll() {
        None => {}
        Some(Err(error)) => {
            app.collab.join.task = None;
            app.collab.join.error = Some(error);
        }
        Some(Ok(folder)) => {
            app.collab.join.task = None;
            app.collab.join.prompt = None;
            app.switch_project(folder);
        }
    }
}

/// The Join window. ponytail: the colour is stored in `.collab.json` but not sent (the protocol has no colour
/// yet), so others see this person in the colour of their place in the people list.
pub fn show_join(app: &mut FrankApp, ctx: &egui::Context) {
    show_paste(app, ctx);
    let busy = app.collab.join.task.as_ref().map(|(_, progress)| progress.text());
    let error = app.collab.join.error.clone();
    let Some(prompt) = app.collab.join.prompt.as_mut() else { return };
    let mut join = false;
    let mut cancel = false;
    let modal = egui::Modal::new(Id::unique("fc-join-live"))
        .frame(widgets::modal_frame())
        .backdrop_color(theme::overlay_scrim())
        .show(ctx, |ui| {
            ui.set_width(JOIN_WINDOW_WIDTH);
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            ui.label(RichText::new("Join live session").font(theme::semibold(theme::UI_LG)).color(theme::text_primary()));
            let host = prompt.link.server.split_once("://").map_or(prompt.link.server.as_str(), |(_, rest)| rest);
            let detail = format!("You were invited to a shared project on {host}. Others will see your name and cursor.");
            ui.label(RichText::new(detail).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
            ui.add_space(8.0);
            ui.label(RichText::new("Your name").font(theme::medium(theme::UI_SM)).color(theme::text_secondary()));
            ui.add_enabled(
                busy.is_none(),
                egui::TextEdit::singleline(&mut prompt.name).char_limit(MAX_NAME_CHARS).desired_width(f32::INFINITY),
            );
            ui.label(RichText::new("Cursor colour").font(theme::medium(theme::UI_SM)).color(theme::text_secondary()));
            ui.horizontal(|ui| {
                for index in 0..8 {
                    let (rect, response) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
                    ui.painter().circle_filled(rect.center(), 10.0, widgets::person_color(index));
                    if prompt.color == index {
                        ui.painter().circle_stroke(rect.center(), 12.0, egui::Stroke::new(2.0, theme::text_primary()));
                    }
                    if busy.is_none() && response.clicked() {
                        prompt.color = index;
                    }
                }
            });
            if let Some(text) = &busy {
                ui.label(RichText::new(text).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
            }
            if let Some(error) = &error {
                ui.label(RichText::new(error).font(theme::regular(theme::UI_SM)).color(theme::danger()));
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let label = if error.is_some() { "Try again" } else { "Join" };
                let can_join = busy.is_none() && !prompt.name.trim().is_empty();
                ui.add_enabled_ui(can_join, |ui| {
                    join = widgets::button(ui, ButtonKind::Primary, ButtonSize::Medium, None, label).clicked();
                });
                cancel = widgets::button(ui, ButtonKind::Secondary, ButtonSize::Medium, None, "Cancel").clicked();
            });
        });
    if modal.should_close() && busy.is_none() {
        cancel = true;
    }
    if cancel {
        app.collab.join.prompt = None;
        app.collab.join.error = None;
    } else if join {
        let (link, name, color) = (prompt.link.clone(), prompt.name.clone(), color_hex(prompt.color));
        if let Err(error) = begin_join(app, ctx, link, name, Some(color)) {
            app.collab.join.error = Some(error);
        }
    }
}

/// The paste window: an invite link in, the Join window (name and colour) out.
fn show_paste(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(paste) = app.collab.join.paste.as_mut() else { return };
    let mut next = false;
    let mut cancel = false;
    let modal = egui::Modal::new(Id::unique("fc-join-paste"))
        .frame(widgets::modal_frame())
        .backdrop_color(theme::overlay_scrim())
        .show(ctx, |ui| {
            ui.set_width(JOIN_WINDOW_WIDTH);
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            let title = RichText::new(tr("Join live session")).font(theme::semibold(theme::UI_LG));
            ui.label(title.color(theme::text_primary()));
            let detail = tr("Paste the invite link someone sent you.");
            ui.label(RichText::new(detail).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
            let field = egui::TextEdit::singleline(&mut paste.text)
                .hint_text("https://…/join/…")
                .char_limit(fc_core::deep_link::MAX_LINK_BYTES)
                .desired_width(f32::INFINITY);
            let response = ui.add(field);
            response.request_focus();
            let pressed_enter = response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
            if let Some(error) = &paste.error {
                ui.label(RichText::new(error).font(theme::regular(theme::UI_SM)).color(theme::danger()));
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add_enabled_ui(!paste.text.trim().is_empty(), |ui| {
                    let button = widgets::button(ui, ButtonKind::Primary, ButtonSize::Medium, None, "Continue");
                    next = button.clicked() || pressed_enter;
                });
                cancel = widgets::button(ui, ButtonKind::Secondary, ButtonSize::Medium, None, "Cancel").clicked();
            });
        });
    if modal.should_close() || cancel {
        app.collab.join.paste = None;
        return;
    }
    if !next {
        return;
    }
    match JoinLink::parse_pasted(&paste.text) {
        Some(link) => {
            app.collab.join.paste = None;
            prompt_join(app, link);
        }
        None => {
            let error = tr("That isn't an invite link. It looks like https://…/join/…?invite=…");
            paste.error = Some(error.to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picked_colour_is_written_as_a_hex_triplet() {
        let hex = color_hex(0);
        assert_eq!(hex.len(), 7);
        assert!(hex.starts_with('#') && hex[1..].bytes().all(|b| b.is_ascii_hexdigit()), "{hex}");
    }
}

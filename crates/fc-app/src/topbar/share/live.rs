//! The "Share live" part of the Share modal (collab-server.md §10): pick where the live copy lives, start the
//! session, and once in a room show the invite link, the members and Leave.
//!
//! Built after the nearest kit components (`Modal/share` rows, `Collab/PersonRow`, `Collab/InviteChip`); the final
//! Share live screens aren't designed yet. // ponytail: remade after `modde ui.pen` frame `53 · Collaboration
//! servers` (`Wc9Zy`) is finished. No row adds a server (owner, 2026-12-03).

use super::{ROW_ICON_SIZE, RowLead, read_only_field, row, section_label};
use crate::app::FrankApp;
use crate::collab::shared::lock;
use crate::collab::ui::{Choice, Probe, Stage};
use crate::i18n::tr;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize, IconButtonSize, TooltipExt};
use eframe::egui::{self, Align, Layout, RichText, Ui};
use fc_core::access::Role;
use fc_core::ids::PersonId;

/// What a click in the live section asks for; [`apply`] does it with the app.
pub(super) enum LiveAction {
    Pick(Choice),
    Start,
    TryAgain,
    LinkRole(Role),
    MakeLink(Role),
    Copy(String),
    Leave,
    StopHosting,
    SetRole(PersonId, Role),
    Remove(PersonId),
}

const ROLES: [(Role, &str); 3] = [(Role::Editor, "Can edit"), (Role::Commenter, "Can comment"), (Role::Viewer, "Can view")];

pub(super) fn section(app: &FrankApp, ui: &mut Ui, actions: &mut Vec<LiveAction>) {
    if app.collab.session().is_some() {
        in_room(app, ui, actions);
    } else {
        start(app, ui, actions);
    }
}

fn host_of(server: &str) -> &str {
    server.split_once("://").map_or(server, |(_, rest)| rest).trim_end_matches('/')
}

fn start(app: &FrankApp, ui: &mut Ui, actions: &mut Vec<LiveAction>) {
    let share = &app.collab.share;
    section_label(ui, "Share live");
    let busy = share.is_busy();
    let mut choice = share.choice;
    // modde.design, listed first, only when it answers.
    if let Probe::Ready(info) = &share.modde {
        let detail = "Hosted by Modde, nothing to set up";
        picked_row(ui, RowLead::Icon(Icon::Globe), &info.name, detail, Some("Free"), choice == Choice::ModdeDesign, || {
            actions.push(LiveAction::Pick(Choice::ModdeDesign));
        });
    } else {
        // Without modde.design the only row is the local one, so it is the choice.
        choice = Choice::ThisComputer;
    }
    let (title, detail, unreachable): (String, String, Option<String>) = match (&share.custom, crate::collab::ui::custom_server()) {
        (Probe::Ready(info), Some(server)) => (info.name.clone(), format!("Your server at {}", host_of(&server)), None),
        (Probe::Failed(why), Some(server)) => (host_of(&server).to_owned(), "Server not reachable".to_owned(), Some(why.clone())),
        (Probe::Asking(_) | Probe::NotAsked, Some(server)) => (host_of(&server).to_owned(), "Connecting…".to_owned(), None),
        (_, None) => (
            "Host on this computer".to_owned(),
            "Starts a server here. With cloudflared installed the link works anywhere; without it, on your local network."
                .to_owned(),
            None,
        ),
    };
    picked_row(ui, RowLead::Icon(Icon::Plug), &title, &detail, None, choice == Choice::ThisComputer, || {
        actions.push(LiveAction::Pick(Choice::ThisComputer));
    });
    ui.horizontal(|ui| {
        ui.add_space(ROW_ICON_SIZE + 12.0 - ui.spacing().item_spacing.x);
        if let Some(why) = &unreachable {
            let again = widgets::button(ui, ButtonKind::Secondary, ButtonSize::Medium, Some(Icon::ArrowClockwise), "Try again");
            if again.tooltip(why).clicked() {
                actions.push(LiveAction::TryAgain);
            }
        } else {
            ui.add_enabled_ui(!busy, |ui| {
                if widgets::button(ui, ButtonKind::Primary, ButtonSize::Medium, None, "Start live session").clicked() {
                    actions.push(LiveAction::Start);
                }
            });
        }
        if let Some(text) = share.progress_text() {
            let is_error = matches!(share.stage, Stage::Failed(_));
            let color = if is_error { theme::danger() } else { theme::text_secondary() };
            ui.add(egui::Label::new(RichText::new(text).font(theme::regular(theme::UI_SM)).color(color)).wrap());
            if is_error && widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, "Try again").clicked() {
                actions.push(LiveAction::Start);
            }
        }
    });
    let note = "The live copy lives on the server; your original project stays where it is.";
    ui.label(RichText::new(note).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
}

/// A row that picks a server: its title, detail, an optional word on the right and a check when it is the one.
fn picked_row(
    ui: &mut Ui,
    lead: RowLead<'_>,
    title: &str,
    detail: &str,
    word: Option<&str>,
    is_picked: bool,
    on_pick: impl FnOnce(),
) {
    let response = ui
        .scope(|ui| {
            row(ui, lead, title, detail, |ui| {
                if is_picked {
                    let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(theme::ICON_SIZE), egui::Sense::hover());
                    crate::icons::paint(ui.painter(), rect, Icon::Check, theme::accent());
                }
                if let Some(word) = word {
                    ui.label(RichText::new(tr(word)).font(theme::medium(theme::UI_SM)).color(theme::text_secondary()));
                }
            });
        })
        .response;
    if ui.interact(response.rect, response.id.with("pick"), egui::Sense::click()).clicked() {
        on_pick();
    }
}

fn in_room(app: &FrankApp, ui: &mut Ui, actions: &mut Vec<LiveAction>) {
    let Some(session) = app.collab.session() else { return };
    let status = session.shared.status(std::time::Instant::now());
    let (role, me, members, invites) = {
        let info = lock(&session.shared.info);
        (info.role, info.person, info.members.clone(), info.invites.clone())
    };
    let is_owner = role.is_some_and(Role::manages_members);
    section_label(ui, "Live session");
    let detail = format!("{} · {}", tr(&status.label()), host_of(&session.file.server));
    row(ui, RowLead::Icon(Icon::Plug), "You are in a live session", &detail, |ui| {
        if widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, "Leave").clicked() {
            actions.push(LiveAction::Leave);
        }
    });
    if is_owner {
        let wanted = app.collab.share.link_role.unwrap_or(Role::Editor);
        ui.horizontal(|ui| {
            for (role, label) in ROLES {
                if widgets::radio(ui, wanted == role, label).clicked() {
                    actions.push(LiveAction::LinkRole(role));
                }
            }
        });
        match session.invite_link(wanted).filter(|_| invites.contains_key(&wanted)) {
            Some(link) => {
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::button(ui, ButtonKind::Secondary, ButtonSize::Medium, Some(Icon::Copy), "Copy link").clicked() {
                            actions.push(LiveAction::Copy(link.clone()));
                        }
                        let width = ui.available_width() - 16.0;
                        read_only_field(ui, &link, width);
                    });
                });
            }
            None => {
                if widgets::button(ui, ButtonKind::Secondary, ButtonSize::Medium, Some(Icon::Link), "Make invite link").clicked() {
                    actions.push(LiveAction::MakeLink(wanted));
                }
            }
        }
        let reach = match &app.collab.host {
            Some(host) if host.is_public => "The link works anywhere (cloudflared tunnel).",
            Some(_) => "The link works on your local network only. Install cloudflared to open it to the internet.",
            None => "",
        };
        if !reach.is_empty() {
            ui.label(RichText::new(reach).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
        }
    }
    section_label(ui, "People in this session");
    for member in &members {
        let is_me = Some(member.person) == me;
        let avatar = widgets::person_avatar(&app.ws.people, member.person, &member.name);
        let name = if is_me { format!("{} (you)", member.name) } else { member.name.clone() };
        let detail = if member.is_online { "Online" } else { "Offline" };
        row(ui, RowLead::Avatar(&avatar), &name, detail, |ui| {
            if is_owner && !is_me {
                if widgets::icon_button(ui, Icon::X, IconButtonSize::Small, false, "Remove from this session").clicked() {
                    actions.push(LiveAction::Remove(member.person));
                }
                role_menu(ui, member.person, member.role, actions);
            } else {
                ui.label(RichText::new(role_label(member.role)).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
            }
        });
    }
    if let Some(host) = &app.collab.host {
        let detail = if host.is_public { "Open to the internet through cloudflared" } else { "Open on your local network" };
        row(ui, RowLead::Icon(Icon::Globe), "Hosting on this computer", detail, |ui| {
            if widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, "Stop hosting").clicked() {
                actions.push(LiveAction::StopHosting);
            }
        })
    }
}

fn role_label(role: Role) -> &'static str {
    match role {
        Role::Owner => "Owner",
        Role::Editor => "Can edit",
        Role::Commenter => "Can comment",
        Role::Viewer => "Can view",
    }
}

fn role_menu(ui: &mut Ui, person: PersonId, current: Role, actions: &mut Vec<LiveAction>) {
    egui::ComboBox::from_id_salt(("fc-live-role", person))
        .selected_text(tr(role_label(current)))
        .width(112.0)
        .show_ui(ui, |ui| {
            for (role, label) in [(Role::Owner, "Owner"), ROLES[0], ROLES[1], ROLES[2]] {
                if ui.selectable_label(current == role, tr(label)).clicked() && current != role {
                    actions.push(LiveAction::SetRole(person, role));
                }
            }
        })
        .response
        .tooltip("Change what this person can do");
}

/// Does what a click asked for.
pub(super) fn apply(app: &mut FrankApp, ctx: &egui::Context, action: LiveAction) {
    use crate::collab::engine::ToWorker;
    use fc_core::remote::ShareStart;
    use fc_sync::protocol::RoomAdmin;
    match action {
        LiveAction::Pick(choice) => app.collab.share.choice = choice,
        LiveAction::Start => {
            let server = match app.collab.share.choice {
                Choice::ModdeDesign => fc_core::remote::ShareServer::ModdeDesign,
                Choice::ThisComputer => fc_core::remote::ShareServer::Default,
            };
            app.collab.share.stage = Stage::Idle;
            if let Err(error) = crate::collab::ui::begin_share(app, ctx, ShareStart { server, project: None }) {
                app.collab.share.stage = Stage::Failed(error);
            }
        }
        LiveAction::TryAgain => crate::collab::ui::retry_custom(&mut app.collab.share, ctx),
        LiveAction::LinkRole(role) => app.collab.share.link_role = Some(role),
        LiveAction::MakeLink(role) => {
            if let Some(session) = app.collab.session() {
                session.send(ToWorker::Admin(RoomAdmin::InviteLinkCreate { role }));
            }
        }
        LiveAction::Copy(link) => {
            ctx.copy_text(link);
            crate::toast::push(ctx, crate::toast::Toast::success("Copied the invite link"));
        }
        LiveAction::Leave => {
            if let Err(error) = crate::collab::leave(app) {
                app.status = error;
            }
        }
        LiveAction::StopHosting => {
            // Stopping the server ends the session for everyone, this person included.
            if app.collab.is_in_room() {
                let _ = crate::collab::leave(app);
            }
            app.collab.host = None;
        }
        LiveAction::SetRole(person, role) => {
            if let Some(session) = app.collab.session() {
                session.send(ToWorker::Admin(RoomAdmin::MemberRoleSet { person, role }));
            }
        }
        LiveAction::Remove(person) => {
            if let Some(session) = app.collab.session() {
                session.send(ToWorker::Admin(RoomAdmin::MemberRemove { person }));
            }
        }
    }
}

//! The "Share live" part of the Share modal (collab-server.md §10): pick where the live copy lives, start the
//! session, and once in a room show the invite link, the members and Leave.
//!
//! Before a session it follows `modde ui.pen` frame `Wc9Zy` (Share live sketch, in `53 · Collaboration servers`):
//! a radio list of servers, Start with the broadcast icon, the invite link row. The in-room part still follows the
//! nearest kit components (`Modal/share` rows, `Collab/PersonRow`). No row adds a server (owner, 2026-12-03).

use super::{RowLead, row, section_label};
use crate::app::FrankApp;
use crate::collab::shared::lock;
use crate::collab::ui::{Choice, Probe, Stage};
use crate::i18n::{tr, trf};
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize, IconButtonSize, TooltipExt};
use eframe::egui::{self, Align, Layout, RichText, Ui, vec2};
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

pub(super) fn section(app: &FrankApp, ui: &mut Ui, project_name: &str, actions: &mut Vec<LiveAction>) {
    if app.collab.session().is_some() {
        in_room(app, ui, actions);
    } else {
        ui.scope(|ui| start(app, ui, project_name, actions));
    }
}

fn host_of(server: &str) -> &str {
    server.split_once("://").map_or(server, |(_, rest)| rest).trim_end_matches('/')
}

/// Gap between a server option's radio, its icon and its text (`Server option`, gap 12).
const OPTION_GAP: f32 = 12.0;
/// Inner padding of a server option (16 across, 12 down).
const OPTION_PADDING_X: i8 = 16;
const OPTION_PADDING_Y: i8 = 12;
/// The radio and the server's icon in an option (20 px).
const OPTION_ICON_SIZE: f32 = 20.0;
/// Between an option's title and its detail line (`Option text`, gap 2).
const OPTION_TEXT_GAP: f32 = 2.0;
/// Inner padding of the badge pill (8 across, 2 down).
const BADGE_PADDING_X: i8 = 8;
const BADGE_PADDING_Y: i8 = 2;
/// Space between the parts before a session (`Wc9Zy` gap 16).
const START_GAP: f32 = 16.0;
/// Size of the "Live session" title (`Sketch title`, 16 semibold).
const TITLE_SIZE: f32 = 16.0;
/// Inner padding of the invite link row (12 across, 8 down) and the gap after its link icon.
const LINK_PADDING_X: i8 = 12;
const LINK_PADDING_Y: i8 = 8;
const LINK_GAP: f32 = 8.0;

/// One server the live copy can live on, as `Server option` draws it.
struct ServerOption<'a> {
    icon: Icon,
    title: &'a str,
    detail: &'a str,
    badge: Option<&'a str>,
    is_picked: bool,
}

/// Before a session: the title, where the live copy of `project_name` lives (a radio list of servers), Start.
/// Laid out after `modde ui.pen` frame `Wc9Zy` (Share live sketch).
fn start(app: &FrankApp, ui: &mut Ui, project_name: &str, actions: &mut Vec<LiveAction>) {
    let share = &app.collab.share;
    // The sketch's gap between every part.
    ui.spacing_mut().item_spacing.y = START_GAP;
    let title = RichText::new(tr("Live session")).font(theme::semibold(TITLE_SIZE)).color(theme::text_primary());
    ui.label(title);
    let note = trf("Where the live copy of “{}” lives", &[&project_name]);
    ui.label(RichText::new(note).font(theme::regular(theme::UI_MD)).color(theme::text_secondary()));
    let busy = share.is_busy();
    let mut choice = share.choice;
    // modde.design, listed first, only when it answers.
    if let Probe::Ready(info) = &share.modde {
        let option = ServerOption {
            icon: Icon::Cloud,
            title: &info.name,
            detail: "Sign in. Works from anywhere.",
            badge: Some("Free"),
            is_picked: choice == Choice::ModdeDesign,
        };
        if server_option(ui, &option, !busy).clicked() {
            actions.push(LiveAction::Pick(Choice::ModdeDesign));
        }
    } else {
        // Without modde.design the only row is the local one, so it is the choice.
        choice = Choice::ThisComputer;
    }
    let custom = crate::collab::ui::custom_server();
    let (title, detail, unreachable): (String, String, Option<String>) = match (&share.custom, &custom) {
        (Probe::Ready(info), Some(server)) => (info.name.clone(), format!("Your server at {}", host_of(server)), None),
        (Probe::Failed(why), Some(server)) => {
            (host_of(server).to_owned(), "Server not reachable".to_owned(), Some(why.clone()))
        }
        (Probe::Asking(_) | Probe::NotAsked, Some(server)) => {
            (host_of(server).to_owned(), "Connecting…".to_owned(), None)
        }
        (_, None) => (
            "Host on this computer".to_owned(),
            "Starts the open server here. The invite link works from anywhere.".to_owned(),
            None,
        ),
    };
    // A server of your own (reached only through the config key) is a machine elsewhere, not this computer.
    let icon = if custom.is_some() { Icon::HardDrives } else { Icon::Desktop };
    let is_picked = choice == Choice::ThisComputer;
    let option = ServerOption { icon, title: &title, detail: &detail, badge: None, is_picked };
    if server_option(ui, &option, !busy).clicked() {
        actions.push(LiveAction::Pick(Choice::ThisComputer));
    }
    ui.horizontal(|ui| {
        if let Some(why) = &unreachable {
            let icon = Some(Icon::ArrowClockwise);
            let again = widgets::button(ui, ButtonKind::Secondary, ButtonSize::Medium, icon, "Try again");
            if again.tooltip(why).clicked() {
                actions.push(LiveAction::TryAgain);
            }
        } else {
            ui.add_enabled_ui(!busy, |ui| {
                let icon = Some(Icon::Broadcast);
                let start = widgets::button(ui, ButtonKind::Primary, ButtonSize::Medium, icon, "Start live session");
                if start.clicked() {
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
}

/// A server option (`Server option`): radio, icon, title over detail, an optional badge; the picked one has the
/// accent edge and tint. The whole row is the click target.
fn server_option(ui: &mut Ui, option: &ServerOption<'_>, is_enabled: bool) -> egui::Response {
    let fill = if option.is_picked { theme::accent_subtle() } else { egui::Color32::TRANSPARENT };
    let edge = if option.is_picked { theme::accent() } else { theme::border() };
    let frame = egui::Frame::new()
        .fill(fill)
        .stroke(egui::Stroke::new(1.0, edge))
        .corner_radius(theme::RADIUS_MD)
        .inner_margin(egui::Margin::symmetric(OPTION_PADDING_X, OPTION_PADDING_Y));
    let shown = frame.show(ui, |ui| {
        let width = ui.available_width();
        ui.set_width(width);
        let badge_room = option.badge.map_or(0.0, |badge| badge_width(ui, badge) + OPTION_GAP);
        let text_width = width - (OPTION_ICON_SIZE + OPTION_GAP) * 2.0 - badge_room;
        let title = RichText::new(option.title).font(theme::medium(theme::UI_LG)).color(theme::text_primary());
        let detail = RichText::new(tr(option.detail)).font(theme::regular(theme::UI_SM));
        let detail = detail.color(theme::text_secondary());
        // A layout centres what it places only across a known height, so the text's height is measured first.
        let title_font = theme::medium(theme::UI_LG);
        let title_galley = ui.painter().layout_no_wrap(option.title.to_owned(), title_font, egui::Color32::PLACEHOLDER);
        let title_height = title_galley.size().y;
        let wrap = Some(egui::TextWrapMode::Wrap);
        let detail_text = egui::WidgetText::from(detail.clone());
        let detail_galley = detail_text.into_galley(ui, wrap, text_width, egui::TextStyle::Body);
        let text_height = title_height + OPTION_TEXT_GAP + detail_galley.size().y;
        let row_height = text_height.max(OPTION_ICON_SIZE);
        // Radio, icon, text and badge centred on one line, as the kit's `alignItems: center`.
        ui.allocate_ui_with_layout(vec2(width, row_height), Layout::left_to_right(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = OPTION_GAP;
            let radio = if option.is_picked { Icon::RadioButton } else { Icon::Circle };
            let radio_color = if option.is_picked { theme::accent() } else { theme::icon_secondary() };
            option_icon(ui, radio, radio_color);
            option_icon(ui, option.icon, theme::icon_default());
            ui.allocate_ui_with_layout(vec2(text_width, text_height), Layout::top_down(Align::Min), |ui| {
                ui.set_width(text_width);
                ui.spacing_mut().item_spacing.y = OPTION_TEXT_GAP;
                ui.add(egui::Label::new(title).truncate());
                ui.add(egui::Label::new(detail).wrap());
            });
            // The text fills what the badge leaves, so the badge sits at the right edge.
            if let Some(badge) = option.badge {
                badge_pill(ui, badge);
            }
        });
    });
    let rect = shown.response.rect;
    let sense = if is_enabled { egui::Sense::click() } else { egui::Sense::hover() };
    let response = ui.interact(rect, shown.response.id.with("pick"), sense);
    if response.hovered() && is_enabled && !option.is_picked {
        ui.painter().rect_filled(rect, theme::RADIUS_MD, theme::bg_hover());
    }
    let label = option.title.to_owned();
    let is_picked = option.is_picked;
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, is_enabled, is_picked, &label));
    response
}

fn option_icon(ui: &mut Ui, icon: Icon, color: egui::Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(OPTION_ICON_SIZE), egui::Sense::hover());
    crate::icons::paint(ui.painter(), rect, icon, color);
}

/// A word in a round pill (`Option badge`). The kit's pill is white on a grey sketch; on the modal's own surface
/// it takes `bg/pressed` (the "Soon" badge's grey) so it shows in both themes.
// ponytail: kit colour adapted to the modal's surface; the owner may pick another.
fn badge_pill(ui: &mut Ui, word: &str) {
    let galley = badge_galley(ui, word);
    let padding = vec2(f32::from(BADGE_PADDING_X), f32::from(BADGE_PADDING_Y));
    // Painted, not framed: a frame in a centred row takes the row's whole height.
    let (rect, _) = ui.allocate_exact_size(galley.size() + padding * 2.0, egui::Sense::hover());
    ui.painter().rect_filled(rect, u8::MAX, theme::bg_pressed());
    ui.painter().galley(rect.min + padding, galley, theme::text_secondary());
}

fn badge_galley(ui: &Ui, word: &str) -> std::sync::Arc<egui::Galley> {
    ui.painter().layout_no_wrap(tr(word).to_string(), theme::medium(theme::UI_SM), theme::text_secondary())
}

/// The pill's whole width, so the option's text can fill the rest.
fn badge_width(ui: &Ui, word: &str) -> f32 {
    badge_galley(ui, word).size().x + f32::from(BADGE_PADDING_X) * 2.0
}

/// The invite link with what it lets people do (`Invite link row`): link icon, the address, "· can edit".
fn invite_link_row(ui: &mut Ui, link: &str, role: Role, width: f32) {
    let text = format!("{link} · {}", tr(role_label(role)).to_lowercase());
    egui::Frame::new()
        .fill(theme::bg_input())
        .stroke(egui::Stroke::new(1.0, theme::border_subtle()))
        .corner_radius(theme::RADIUS_MD)
        .inner_margin(egui::Margin::symmetric(LINK_PADDING_X, LINK_PADDING_Y))
        .show(ui, |ui| {
            ui.set_width(width);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = LINK_GAP;
                let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(theme::ICON_SIZE), egui::Sense::hover());
                crate::icons::paint(ui.painter(), rect, Icon::Link, theme::icon_secondary());
                let shown = RichText::new(&text).font(theme::regular(theme::UI_MD)).color(theme::text_secondary());
                ui.add(egui::Label::new(shown).truncate()).tooltip(link);
            });
        });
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
                        // The row's frame adds its padding and edge around this width.
                        let width = ui.available_width() - f32::from(LINK_PADDING_X) * 2.0 - 2.0;
                        invite_link_row(ui, &link, wanted, width);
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
            Some(host) if host.is_public => "The link works from anywhere.",
            // Release builds ship cloudflared next to the app, so this means it was removed (or a dev build without it).
            Some(_) => "The link works on your local network only: the internet tunnel isn't available.",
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
        let detail = if host.is_public { "Open to the internet" } else { "Open on your local network" };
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

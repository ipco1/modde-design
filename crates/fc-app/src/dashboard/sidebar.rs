//! Home's sidebar (pen `HomeSidebar`): Recent, All projects, Shared with me, Templates and Trash with their
//! counts, the favourite projects, and Settings and Help at the bottom. The open section is in `accent_subtle`.
//! Shared with me, Settings and Help need things the app doesn't have yet (accounts, a settings screen, a list of
//! shortcuts), so they are disabled with a "Soon" badge.

use super::{Action, HomeSection, listing};
use crate::app::FrankApp;
use crate::boards::{self, IconStyle};
use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets::{self, NavRow, NavTrailing, TooltipExt};
use eframe::egui::{self, Align2, Rect, Sense, Ui, UiBuilder, Vec2, pos2, vec2};
use fc_core::board_icon;
use fc_core::color::palette::Theme;
use fc_core::{BoardId, Workspace};
use crate::i18n::tr;

/// Inset of the rows from the sidebar's edges, of the Favourites header inside its row, and the header's gaps.
const SIDEBAR_INSET: f32 = 8.0;
const ROW_GAP: f32 = 2.0;
const ROW_PADDING_X: f32 = 8.0;
const ROW_ICON_GAP: f32 = 8.0;
/// Above the Favourites header.
const SECTION_GAP: f32 = 20.0;
const HEADER_HEIGHT: f32 = 24.0;
/// The small star before "Favourites".
const HEADER_ICON_SIZE: f32 = 12.0;

/// A row's leading icon: a Phosphor icon, or a project's own board icon.
enum RowIcon {
    Plain(Icon),
    Board(BoardId),
}

/// One sidebar row: the kit's navigation row, with the icon it shows.
struct Row<'a> {
    icon: RowIcon,
    label: &'a str,
    trailing: NavTrailing,
    is_selected: bool,
    is_enabled: bool,
}

pub(super) fn show(app: &mut FrankApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    let full = ui.max_rect();
    ui.painter().rect_filled(full, 0.0, theme::bg_panel());
    let inner = full.shrink(SIDEBAR_INSET);
    let mut top = ui.new_child(UiBuilder::new().max_rect(inner));
    top.spacing_mut().item_spacing.y = ROW_GAP;
    sections(app, &mut top, actions);
    top.add_space(SECTION_GAP);
    favourites(app, &mut top, actions);
    let bottom_height = 2.0 * widgets::NAV_ROW_HEIGHT + ROW_GAP;
    let bottom_rect = Rect::from_min_max(pos2(inner.left(), inner.bottom() - bottom_height), inner.max);
    // On a short window the favourites run under Settings and Help; those two stay on top.
    if bottom_rect.top() > top.min_rect().bottom() {
        let mut bottom = ui.new_child(UiBuilder::new().max_rect(bottom_rect));
        bottom.spacing_mut().item_spacing.y = ROW_GAP;
        footer(&mut bottom);
    }
}

fn sections(app: &FrankApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    let section = app.dashboard_ui.section;
    let section_row = |icon, label, count, is_selected| Row {
        icon: RowIcon::Plain(icon),
        label,
        trailing: NavTrailing::Count(count),
        is_selected,
        is_enabled: true,
    };
    let (recent_count, all_count, draft_count) = listing::section_counts(app);
    let recent = section_row(Icon::Clock, tr("Recent"), recent_count, section == HomeSection::Recent);
    if row(ui, &recent, None).clicked() {
        actions.push(Action::ShowSection(HomeSection::Recent));
    }
    let all = section_row(Icon::FolderSimple, tr("All projects"), all_count, section == HomeSection::AllProjects);
    if row(ui, &all, None).clicked() {
        actions.push(Action::ShowSection(HomeSection::AllProjects));
    }
    let drafts = section_row(Icon::FileText, tr("Drafts"), draft_count, section == HomeSection::Drafts);
    if row(ui, &drafts, None).clicked() {
        actions.push(Action::ShowSection(HomeSection::Drafts));
    }
    // ponytail: sharing needs accounts (DR10); the row is disabled with "Soon".
    let shared = Row {
        icon: RowIcon::Plain(Icon::Users),
        label: tr("Shared with me"),
        trailing: NavTrailing::Soon,
        is_selected: false,
        is_enabled: false,
    };
    row(ui, &shared, None).tooltip("Projects other people share with you need accounts, coming soon");
    let template_count = SYSTEM_TEMPLATE_COUNT + app.ws.templates.templates.len();
    let templates = section_row(Icon::Layout, tr("Templates"), template_count, section == HomeSection::Templates);
    if row(ui, &templates, None).clicked() {
        actions.push(Action::ShowSection(HomeSection::Templates));
    }
    let trash = section_row(Icon::Trash, tr("Trash"), app.ws.trash.len(), false);
    if row(ui, &trash, None).tooltip("Open the trash").clicked() {
        actions.push(Action::OpenTrash);
    }
}

/// The templates the app ships with, counted next to the user's own.
const SYSTEM_TEMPLATE_COUNT: usize = fc_core::templates::SystemTemplate::ALL.len();

/// "Favourites" and one row per favourite project, with the project's board icon. Empty, a hint says how to add.
fn favourites(app: &mut FrankApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEADER_HEIGHT), Sense::hover());
    let star = Rect::from_center_size(
        pos2(rect.left() + ROW_PADDING_X + HEADER_ICON_SIZE / 2.0, rect.center().y),
        Vec2::splat(HEADER_ICON_SIZE),
    );
    icons::paint(ui.painter(), star, Icon::Star, theme::icon_secondary());
    let label_pos = pos2(star.right() + ROW_ICON_GAP - 2.0, rect.center().y);
    let font = theme::medium(theme::UI_XS);
    ui.painter().text(label_pos, Align2::LEFT_CENTER, tr("Favourites"), font, theme::text_secondary());
    let projects = listing::favourite_projects(app);
    if projects.is_empty() {
        let hint = "Star a project to keep it here.";
        let text = egui::RichText::new(hint).font(theme::regular(theme::UI_SM)).color(theme::text_secondary());
        ui.horizontal(|ui| {
            ui.add_space(ROW_PADDING_X);
            ui.add(egui::Label::new(text).wrap());
        });
        return;
    }
    for project in projects {
        let Some(board) = app.ws.board(project) else { continue };
        let favourite = Row {
            icon: RowIcon::Board(project),
            label: &board.name,
            trailing: NavTrailing::None,
            is_selected: false,
            is_enabled: true,
        };
        let board_icons = BoardIcons { media: &mut app.media, ws: &app.ws };
        if row(ui, &favourite, Some(board_icons)).clicked() {
            actions.push(Action::OpenProject(project));
        }
    }
}

/// Settings and Help, disabled until they exist.
// ponytail: there is no settings screen nor a list of shortcuts yet; the theme lives in the top bar meanwhile.
fn footer(ui: &mut Ui) {
    let settings = Row {
        icon: RowIcon::Plain(Icon::GearSix),
        label: tr("Settings"),
        trailing: NavTrailing::Soon,
        is_selected: false,
        is_enabled: false,
    };
    row(ui, &settings, None).tooltip("Settings are coming soon; the theme is the moon button in the top bar");
    let help = Row {
        icon: RowIcon::Plain(Icon::Question),
        label: tr("Help and shortcuts"),
        trailing: NavTrailing::Soon,
        is_selected: false,
        is_enabled: false,
    };
    row(ui, &help, None).tooltip("A list of every shortcut is coming soon");
}

/// What a row with a project's board icon needs to paint it.
struct BoardIcons<'a> {
    media: &'a mut crate::media::MediaCache,
    ws: &'a Workspace,
}

/// One sidebar row (pen `HomeSidebar/item`), through `widgets::nav_row`; a project's board icon is painted into
/// the row's icon slot.
fn row(ui: &mut Ui, row: &Row<'_>, board_icons: Option<BoardIcons<'_>>) -> egui::Response {
    let icon = match row.icon {
        RowIcon::Plain(icon) => Some(icon),
        RowIcon::Board(_) if board_icons.is_none() => Some(Icon::SquaresFour),
        RowIcon::Board(_) => None,
    };
    let nav = NavRow {
        icon,
        label: row.label,
        trailing: row.trailing,
        is_selected: row.is_selected,
        is_enabled: row.is_enabled,
    };
    let response = widgets::nav_row(ui, &nav);
    if let (RowIcon::Board(project), Some(BoardIcons { media, ws })) = (&row.icon, board_icons) {
        let icon_rect = widgets::nav_row_icon_rect(response.rect);
        paint_board_icon(ui, media, icon_rect, ws, *project);
    }
    response
}

/// A project's icon as the breadcrumb shows it: its library icon, initials or image, on its colour when it has one.
fn paint_board_icon(ui: &Ui, media: &mut crate::media::MediaCache, rect: Rect, ws: &Workspace, project: BoardId) {
    let Some(board) = ws.board(project) else { return };
    let shown = board_icon::resolve(&board.settings.icon, &board.name, board.kind);
    let color_theme = match theme::mode() {
        theme::ThemeMode::Light => Theme::Light,
        theme::ThemeMode::Dark => Theme::Dark,
    };
    let project_colors = &ws.project_info(project).colors;
    let accent = board.settings.color.map(|color| color.fill(color_theme, project_colors));
    let style = IconStyle { accent, ink: theme::icon_default(), opacity: 1.0 };
    boards::paint_icon(ui.painter(), media, rect, &shown, &style);
}

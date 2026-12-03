//! The right panel (`RightPanel/Draft` in the interface kit). What it shows follows the selection:
//!
//! - nothing selected: the open board (`board.rs`, D-02): background, grid, view;
//! - one item: the item (`item.rs`, D-03): its card's content, labels, reactions, organise, style, position and
//!   size, its common fields and who made it;
//! - several items: the selection (`selection.rs`, D-04): align and distribute, layouts, connect, group;
//! - a line: the line's own panel (`canvas::link_inspector`);
//! - in a design space, the design properties instead (`design.rs`, kit G-03).
//!
//! MCP parity: widgets never bind to model fields. Each widget edits a local copy of the current value (read fresh
//! every frame) and, when it changes, the panel emits the matching `fc_core::Command` through `app.dispatch`.
//! `apply` is synchronous, so the next frame reads back what the user typed; undo steps are still only committed
//! when the user is at rest. Open popovers, collapsed sections and the layout spacing are view state (egui memory).
//!
//! Every panel is a header (title, subtitle, a "…" menu) and sections separated by hairlines, built with the
//! helpers below so they all have the kit's 16 px inset and 32 px section headers.

#[cfg(test)]
mod bench;
mod board;
mod design;
mod design_paint;
mod item;
mod organise;
mod selection;

use crate::app::FrankApp;
use crate::canvas;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, IconButtonSize, TooltipExt};
use eframe::egui::{self, Align, Layout, Margin, RectAlign, RichText, Vec2, vec2};
use fc_core::author::{Author, unix_ms_now};
use fc_core::ids::PersonId;
use fc_core::{Item, Rgba};

/// Space between widgets in the panel (4 px grid).
const ITEM_SPACING: Vec2 = vec2(8.0, 4.0);
/// Padding of the panel header, top and bottom.
const HEADER_PADDING_Y: i8 = 8;
/// Space under a section's content, above its hairline.
const SECTION_PADDING_BOTTOM: i8 = 12;
/// Gap between a title and its subtitle in the header.
const SUBTITLE_GAP: f32 = 2.0;
/// Gap between the header's icon buttons.
const HEADER_ACTION_GAP: f32 = 4.0;
/// Room the header keeps on the right for its icon buttons: two small buttons and their gap.
const HEADER_ACTIONS_WIDTH: f32 = 2.0 * theme::ICON_BUTTON_SIZE + HEADER_ACTION_GAP;
/// Width of the panel's popovers (label picker, reactions, colour picker).
const POPOVER_WIDTH: f32 = 232.0;

const MS_PER_MINUTE: u64 = 60_000;
const MS_PER_HOUR: u64 = 60 * MS_PER_MINUTE;
const MS_PER_DAY: u64 = 24 * MS_PER_HOUR;
/// Older changes show a date instead of "3 days ago".
const RELATIVE_DAYS: u64 = 7;
const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

pub fn show(app: &mut FrankApp, ui: &mut egui::Ui) {
    // The panel is exactly `PANEL_RIGHT_WIDTH`: content wider than that would push the docked panel's edge in
    // (egui keeps its right edge and clamps the width), so every row is laid out inside this width.
    let width = theme::PANEL_RIGHT_WIDTH.min(ui.available_width());
    ui.set_max_width(width);
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.set_max_width(width);
        ui.spacing_mut().item_spacing = ITEM_SPACING;
        let is_locked = crate::present::is_locked(app);
        if crate::design::is_design_board(app) && app.sel.link.is_none() {
            ui.add_enabled_ui(!is_locked, |ui| design::panel(app, ui));
        } else if let Some(link) = app.sel.link {
            ui.add_enabled_ui(!is_locked, |ui| link_panel(app, ui, link));
        } else if let Some(id) = app.sel.single() {
            ui.add_enabled_ui(!is_locked, |ui| item::panel(app, ui, id));
        } else if !app.sel.items.is_empty() {
            ui.add_enabled_ui(!is_locked, |ui| selection::panel(app, ui));
        } else {
            board::panel(app, ui);
        }
    });
}

/// A selected line: the links module draws its fields inside the panel's inset.
fn link_panel(app: &mut FrankApp, ui: &mut egui::Ui, link: fc_core::Id) {
    header(ui, "Line", "Connects two items", |_| {});
    section(ui, "Line", |ui| canvas::link_inspector(app, ui, link));
}

// ---------------------------------------------------------------------------------------------------------------
// Layout helpers
// ---------------------------------------------------------------------------------------------------------------

/// The panel header: a semibold title, a secondary subtitle, and a "…" button whose menu `menu` fills. Long texts
/// end in "…" instead of wrapping.
fn header(ui: &mut egui::Ui, title: &str, subtitle: &str, menu: impl FnOnce(&mut egui::Ui)) {
    header_with_actions(ui, title, subtitle, |_| {}, menu);
}

/// [`header`] with more icon buttons left of the "…" (`actions` adds them, right to left).
fn header_with_actions(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: &str,
    actions: impl FnOnce(&mut egui::Ui),
    menu: impl FnOnce(&mut egui::Ui),
) {
    let margin = Margin::symmetric(widgets::PANEL_INSET as i8, HEADER_PADDING_Y);
    egui::Frame::new().inner_margin(margin).show(ui, |ui| {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = HEADER_ACTION_GAP;
            let buttons_width = HEADER_ACTIONS_WIDTH;
            let text_width = ui.available_width() - buttons_width - ITEM_SPACING.x;
            ui.vertical(|ui| {
                ui.set_width(text_width);
                ui.spacing_mut().item_spacing.y = SUBTITLE_GAP;
                let title = RichText::new(title).font(theme::semibold(theme::UI_MD)).color(theme::text_primary());
                ui.add(egui::Label::new(title).truncate());
                if !subtitle.is_empty() {
                    let subtitle = RichText::new(subtitle).font(theme::regular(theme::UI_XS));
                    ui.add(egui::Label::new(subtitle.color(theme::text_secondary())).truncate());
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                let more = widgets::icon_button(ui, Icon::DotsThree, IconButtonSize::Small, false, "More actions");
                menu_popup(&more, menu);
                actions(ui);
            });
        });
    });
    widgets::separator(ui);
}

/// The kit's menu under `button`, opened by clicking it.
fn menu_popup(button: &egui::Response, content: impl FnOnce(&mut egui::Ui)) {
    egui::Popup::menu(button)
        .frame(widgets::menu_frame())
        .width(canvas::menu::MENU_WIDTH)
        .align(RectAlign::BOTTOM_END)
        .show(|ui| {
            canvas::menu::setup(ui);
            content(ui);
        });
}

/// A popover under `button` that stays open while the user works inside it (a text field, a picker). Returns
/// what `content` returned while it is open.
fn popover<R>(button: &egui::Response, content: impl FnOnce(&mut egui::Ui) -> R) -> Option<R> {
    let shown = egui::Popup::from_toggle_button_response(button)
        .frame(widgets::menu_frame().inner_margin(Margin::same(8)))
        .width(POPOVER_WIDTH)
        .align(RectAlign::BOTTOM_END)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_width(POPOVER_WIDTH);
            ui.spacing_mut().item_spacing = ITEM_SPACING;
            content(ui)
        });
    shown.map(|inner| inner.inner)
}

/// A panel section: a title, the content inset 16 px, then a full-width hairline.
fn section<R>(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    inset(ui, |ui| {
        widgets::section_header(ui, title, None);
        add(ui)
    })
}

/// A section whose title has an icon action on the right ("+" for labels). `add` gets the action's response.
fn section_with_action<R>(
    ui: &mut egui::Ui,
    title: &str,
    action: (Icon, &str),
    add: impl FnOnce(&mut egui::Ui, &egui::Response) -> R,
) -> R {
    inset(ui, |ui| {
        let response = widgets::section_header(ui, title, Some(action)).expect("a header with an action returns it");
        add(ui, &response)
    })
}

/// A section that opens and closes from its title (the kit's `PanelSection`, `widgets::collapsible_section`), in
/// the panel's inset. Closed unless `is_open_by_default`, and remembered per title for the session (view state).
fn collapsible_section(ui: &mut egui::Ui, title: &str, is_open_by_default: bool, add: impl FnOnce(&mut egui::Ui)) {
    inset(ui, |ui| {
        widgets::collapsible_section(ui, ("fc-inspector-section", title), title, is_open_by_default, add);
    });
}

/// The content inset of a section, then its hairline.
fn inset<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let inset = widgets::PANEL_INSET as i8;
    let margin = Margin { left: inset, right: inset, top: 0, bottom: SECTION_PADDING_BOTTOM };
    let inner = egui::Frame::new().inner_margin(margin).show(ui, add).inner;
    widgets::separator(ui);
    inner
}

/// Secondary text for hints and empty states inside a section.
fn hint(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
}

/// A colour field (`widgets::color_field`): the chip, then `label` (a name or a hex), and the opacity when given.
/// Returns its response; the caller opens a picker on click.
fn color_field(
    ui: &mut egui::Ui,
    chip: egui::Color32,
    label: &str,
    opacity_percent: Option<u8>,
    width: f32,
) -> egui::Response {
    let value = widgets::ColorFieldValue { color: chip, label, is_variable: false, opacity_percent };
    widgets::color_field(ui, &value, width).on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A full-width secondary button (the panel's group actions, "Wrap in a wall"), disabled unless `is_enabled`.
/// Returns true when clicked.
fn wide_button(ui: &mut egui::Ui, label: &str, is_enabled: bool) -> bool {
    let button = ui.add_enabled_ui(is_enabled, |ui| widgets::wide_button(ui, widgets::ButtonKind::Secondary, label));
    button.inner.clicked()
}

/// The red Delete row of a header's "…" menu. Greyed out while every item it acts on is locked, with a tooltip
/// that says so.
// ponytail: `menu::danger_entry` has no disabled tooltip; this moves there (a `why_disabled` argument) with the lead.
fn delete_entry(ui: &mut egui::Ui, is_enabled: bool) -> bool {
    let row = ui.add_enabled_ui(is_enabled, |ui| {
        widgets::menu_row(ui, widgets::MenuRowKind::Danger, None, "Delete", "Del")
    });
    why_disabled(row.inner, "Locked items can't be deleted. Unlock them first (Ctrl+Shift+L).").clicked()
}

/// A small icon button with the kit's tooltip `label`; greyed out unless `is_enabled`, and then its tooltip also
/// says `why_disabled` under the label.
fn icon_button_if(ui: &mut egui::Ui, icon: Icon, label: &str, is_enabled: bool, why_disabled: &str) -> egui::Response {
    let tooltip = if is_enabled { label } else { "" };
    let button = ui.add_enabled_ui(is_enabled, |ui| {
        widgets::icon_button(ui, icon, IconButtonSize::Small, false, tooltip)
    });
    if is_enabled {
        return button.inner;
    }
    button.inner.tooltip_with_hint(label, "", why_disabled)
}

/// The kit's tooltip with `why`, only while the widget is greyed out.
fn why_disabled(response: egui::Response, why: &str) -> egui::Response {
    if response.enabled() {
        return response;
    }
    response.tooltip(why)
}

/// "F5F5F5" for a colour, as the kit's colour fields show it.
fn hex(color: Rgba) -> String {
    let [red, green, blue, _] = color.0;
    format!("{red:02X}{green:02X}{blue:02X}")
}

/// "1 note", "3 images", "2 GIFs": a count of one item kind, from its label (`ItemKind::label`).
fn kind_count(label: &str, count: usize) -> String {
    let is_acronym = !label.chars().any(char::is_lowercase);
    let word = if is_acronym { label.to_owned() } else { label.to_lowercase() };
    if count == 1 {
        return format!("1 {word}");
    }
    let needs_es = ["ch", "sh", "s", "x"].iter().any(|ending| word.ends_with(ending));
    let plural = if needs_es { "es" } else { "s" };
    format!("{count} {word}{plural}")
}

// ---------------------------------------------------------------------------------------------------------------
// Who made it
// ---------------------------------------------------------------------------------------------------------------

/// "Created by Me · 5 min ago" and, when someone changed it since, "Edited by Me via kiro · 22 Nov 2026" (DR4.16).
/// Empty for items from files written before authorship was stored.
pub fn authorship_lines(app: &FrankApp, item: &Item) -> Vec<String> {
    let now_ms = unix_ms_now();
    let mut lines = Vec::new();
    if let Some(created) = &item.created {
        lines.push(format!("Created by {} · {}", author_name(app, &created.by), when(created.at_ms, now_ms)));
    }
    if let Some(edited) = item.edited.as_ref().filter(|edited| item.created.as_ref() != Some(*edited)) {
        lines.push(format!("Edited by {} · {}", author_name(app, &edited.by), when(edited.at_ms, now_ms)));
    }
    lines
}

/// The local person's name, with the agent's client for changes made through MCP.
fn author_name(app: &FrankApp, author: &Author) -> String {
    let local = app.ws.people.iter().find(|person| person.id == PersonId::LOCAL).map(|person| person.name.as_str());
    let local = local.unwrap_or("Me");
    match author {
        Author::User => local.to_owned(),
        Author::Agent { client } => format!("{local} via {client}"),
    }
}

/// "just now", "5 min ago", "3 h ago", "2 days ago", then the date (UTC) for changes older than a week.
fn when(at_ms: u64, now_ms: u64) -> String {
    let age_ms = now_ms.saturating_sub(at_ms);
    match age_ms {
        age if age < MS_PER_MINUTE => "just now".to_owned(),
        age if age < MS_PER_HOUR => format!("{} min ago", age / MS_PER_MINUTE),
        age if age < MS_PER_DAY => format!("{} h ago", age / MS_PER_HOUR),
        age if age < RELATIVE_DAYS * MS_PER_DAY => {
            let days = age / MS_PER_DAY;
            if days == 1 { "yesterday".to_owned() } else { format!("{days} days ago") }
        }
        _ => utc_date(at_ms),
    }
}

/// "22 Nov 2026" for a time in milliseconds since the Unix epoch (UTC; the civil-from-days algorithm by Howard
/// Hinnant).
// ponytail: UTC, because the app has no time zone database; local dates come with one.
fn utc_date(at_ms: u64) -> String {
    let days = i64::try_from(at_ms / MS_PER_DAY).unwrap_or(i64::MAX) + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 { month_index + 3 } else { month_index - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    let month_name = usize::try_from(month - 1).ok().and_then(|index| MONTHS.get(index)).copied().unwrap_or("?");
    format!("{day} {month_name} {year}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::{Command, ItemKind, MediaKind, command, v2};

    /// Window width of the layout test (the default window).
    const WINDOW_WIDTH: f32 = 1440.0;

    fn app_with_items() -> (FrankApp, Vec<fc_core::Id>) {
        let dir = std::env::temp_dir().join(format!("fc-inspector-layout-{}", std::process::id()));
        let mut app = FrankApp::new(Some(dir));
        let outcome = app.dispatch(Command::ProjectCreate(command::ProjectCreate { name: "Test".into() })).unwrap();
        app.open_board(outcome.boards[0]);
        let kinds = [
            ItemKind::Note { text: "## Cover ideas for the brand labels and the warm palette".into() },
            ItemKind::Note { text: "Second".into() },
            ItemKind::Media { media: MediaKind::Image, asset: "0123abcd.png".into() },
            ItemKind::Rect { radius: 4.0 },
        ];
        let mut ids = Vec::new();
        for (index, kind) in kinds.into_iter().enumerate() {
            let create = command::ItemCreate {
                board: app.current,
                kind,
                pos: Some(v2(index as f32 * 300.0, 0.0)),
                size: Some(v2(240.0, 120.0)),
                name: None,
                wall: None,
                index: None,
            };
            ids.push(app.dispatch(Command::ItemCreate(create)).unwrap().items[0]);
        }
        (app, ids)
    }

    /// The docked panel's rect and the content's rect after a few frames, drawn as the shell docks it.
    fn panel_rects(app: &mut FrankApp) -> (egui::Rect, egui::Rect) {
        let ctx = egui::Context::default();
        let mut rects = (egui::Rect::NOTHING, egui::Rect::NOTHING);
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(WINDOW_WIDTH, 900.0))),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                let panel = egui::Panel::right("inspector")
                    .resizable(false)
                    .exact_size(theme::PANEL_RIGHT_WIDTH)
                    .frame(widgets::docked_frame())
                    .show(ui, |ui| {
                        show(app, ui);
                        ui.min_rect()
                    });
                rects = (panel.response.rect, panel.inner);
            });
            output.textures_delta.clear();
        }
        rects
    }

    #[test]
    fn the_panel_stays_240_wide_for_every_selection_shape() {
        let (mut app, ids) = app_with_items();
        let shapes: Vec<Vec<fc_core::Id>> = vec![Vec::new(), vec![ids[0]], ids[..2].to_vec(), ids.clone()];
        for selection in shapes {
            app.sel.items = selection.clone();
            let (panel, content) = panel_rects(&mut app);
            let shape = selection.len();
            assert_eq!(panel.width(), theme::PANEL_RIGHT_WIDTH, "{shape} selected: panel {panel:?}");
            assert_eq!(panel.left(), WINDOW_WIDTH - theme::PANEL_RIGHT_WIDTH, "{shape} selected");
            assert!(content.right() <= WINDOW_WIDTH + 0.5, "{shape} selected: content {content:?}");
        }
    }

    #[test]
    fn recent_changes_read_relative_and_old_ones_as_a_utc_date() {
        let now_ms = 1_795_000_000_000;
        assert_eq!(when(now_ms - 5_000, now_ms), "just now");
        assert_eq!(when(now_ms - 5 * MS_PER_MINUTE, now_ms), "5 min ago");
        assert_eq!(when(now_ms - 3 * MS_PER_HOUR, now_ms), "3 h ago");
        assert_eq!(when(now_ms - MS_PER_DAY, now_ms), "yesterday");
        assert_eq!(when(now_ms - 3 * MS_PER_DAY, now_ms), "3 days ago");
        assert_eq!(utc_date(0), "1 Jan 1970");
        assert_eq!(utc_date(1_795_305_600_000), "22 Nov 2026");
        assert_eq!(utc_date(951_782_400_000), "29 Feb 2000");
    }

    #[test]
    fn kind_counts_are_lowercase_plurals_except_acronyms() {
        assert_eq!(kind_count("Note", 1), "1 note");
        assert_eq!(kind_count("Note", 2), "2 notes");
        assert_eq!(kind_count("GIF", 3), "3 GIFs");
        assert_eq!(kind_count("Swatch", 2), "2 swatches");
        assert_eq!(kind_count("Image stack", 2), "2 image stacks");
    }

    #[test]
    fn a_colour_reads_as_six_hex_digits() {
        assert_eq!(hex(Rgba([245, 245, 245, 255])), "F5F5F5");
        assert_eq!(hex(Rgba([0, 112, 214, 128])), "0070D6");
    }
}

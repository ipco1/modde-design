//! The panel for several selected items (`RightPanel/Draft/multiple`, D-04): what is selected, align and
//! distribute, layouts with their spacing and columns, connect, and grouping.
//!
//! Every button emits the same `Command::Arrange` as the context menu's Arrange and Connect submenus, built from
//! the same tables (`canvas::arrange_menu`), so both stay in step. Locked items are left out of what moves.
//!
//! Performance: what the panel needs from the board (the targets, the kinds subtitle, whether the images can be
//! stacked) is worked out once per board revision and selection ([`Summary`], cached in egui memory), and a
//! button's command is built only when it is clicked. Select all on a board of 1 380 items costs the panel about
//! what one selected item does.

use super::{header, kind_count, section, wide_button};
use crate::app::FrankApp;
use crate::canvas::arrange_menu::{
    self, ALIGN_CHOICES, CONNECT_CHOICES, Choice, DISTRIBUTE_CHOICES, LAYOUT_CHOICES, MAX_SPACING, Targets,
};
use crate::canvas::{self, image_menu, menu};
use crate::clipboard;
use crate::icons::Icon;
use crate::widgets::{self, IconButtonSize, MenuRowKind, TooltipExt};
use eframe::egui;
use fc_core::{BoardId, Command, Id, ItemKind, MediaKind};
use std::collections::HashSet;
use std::sync::Arc;

/// Kinds named in the header before the rest is cut off with "…".
const MAX_KINDS_NAMED: usize = 4;
/// Gap between icon buttons in a row (4 px grid).
const ICON_GAP: f32 = 4.0;
/// Where the summary of the selection is cached (egui memory, view state).
const SUMMARY_MEMORY: &str = "fc-inspector-selection-summary";

/// What the panel shows and acts on, worked out from the board and the selection.
pub(super) struct Summary {
    /// "4 items".
    title: String,
    /// "2 notes, 1 image, 1 link".
    kinds: String,
    targets: Targets,
    /// Every selected item is an image, a GIF or an image stack.
    can_stack: bool,
}

/// What a [`Summary`] was worked out from: it is stale once any of these changes.
#[derive(PartialEq)]
struct SummaryKey {
    board: BoardId,
    doc_revision: u64,
    selection: Vec<Id>,
}

/// One arrange button: the choice clicked in the panel, turned into a command after the panel is drawn.
enum Clicked {
    Align(fc_core::arrange::AlignEdge),
    Distribute(fc_core::arrange::Axis),
    Layout(fc_core::arrange::LayoutShape),
    Connect(fc_core::arrange::ConnectPattern),
    Disconnect,
    Swap,
    Wrap,
    Stack,
}

pub(super) fn panel(app: &mut FrankApp, ui: &mut egui::Ui) {
    let summary = summary(app, ui.ctx());
    let targets = &summary.targets;
    let mut clicked: Option<Clicked> = None;
    header(ui, &summary.title, &summary.kinds, |ui| selection_menu(app, ui, targets));
    section(ui, "Align and distribute", |ui| {
        // The kit's 6 + 2: the six edges on one row, the two distributions under them.
        icon_row(ui, |ui| {
            for align in &ALIGN_CHOICES {
                let why = "Select two or more free items";
                if choice_button(ui, align, targets.can_line_up(), why) {
                    clicked = Some(Clicked::Align(align.value));
                }
            }
        });
        icon_row(ui, |ui| {
            for distribute in &DISTRIBUTE_CHOICES {
                let why = "Select three or more free items";
                if choice_button(ui, distribute, targets.can_distribute(), why) {
                    clicked = Some(Clicked::Distribute(distribute.value));
                }
            }
        });
    });
    section(ui, "Auto layout", |ui| {
        if let Some(shape) = layout_rows(ui, targets) {
            clicked = Some(Clicked::Layout(shape));
        }
    });
    section(ui, "Connect", |ui| {
        icon_row(ui, |ui| {
            for (connect, minimum) in &CONNECT_CHOICES {
                let why = "Select more items to connect";
                if choice_button(ui, connect, targets.can_connect(*minimum), why) {
                    clicked = Some(Clicked::Connect(connect.value));
                }
            }
            let disconnect = ui.add_enabled_ui(targets.has_links, |ui| {
                widgets::icon_button(ui, Icon::LinkBreak, IconButtonSize::Small, false, "Disconnect")
            });
            if disconnect.inner.clicked() {
                clicked = Some(Clicked::Disconnect);
            }
        });
    });
    section(ui, "Group", |ui| {
        if wide_button(ui, "Wrap in a wall", targets.can_wrap()) {
            clicked = Some(Clicked::Wrap);
        }
        if wide_button(ui, "Swap positions", targets.can_swap()) {
            clicked = Some(Clicked::Swap);
        }
        if summary.can_stack && wide_button(ui, "Stack images", true) {
            clicked = Some(Clicked::Stack);
        }
    });
    if let Some(clicked) = clicked {
        act(app, ui.ctx(), targets, clicked);
    }
}

/// Runs what was clicked: one `Command::Arrange` (or the wrap and stack helpers, which also select the result).
fn act(app: &mut FrankApp, ctx: &egui::Context, targets: &Targets, clicked: Clicked) {
    let board = app.current;
    let command = match clicked {
        Clicked::Align(edge) => targets.align(board, edge),
        Clicked::Distribute(axis) => targets.distribute(board, axis),
        Clicked::Layout(shape) => targets.layout(board, shape, arrange_menu::layout_settings(ctx)),
        Clicked::Connect(pattern) => targets.connect(board, pattern),
        Clicked::Disconnect => targets.disconnect(board),
        Clicked::Swap => targets.swap(board),
        Clicked::Wrap => return arrange_menu::wrap(app, targets),
        Clicked::Stack => return image_menu::stack_selection(app),
    };
    canvas::emit(app, Command::Arrange(command));
}

/// The summary for the open board and the current selection: the cached one while neither changed, else a new
/// one (two passes over the board's items and one over its links).
fn summary(app: &FrankApp, ctx: &egui::Context) -> Arc<Summary> {
    let memory = egui::Id::unique(SUMMARY_MEMORY);
    let cached: Option<Arc<(SummaryKey, Arc<Summary>)>> = ctx.data(|data| data.get_temp(memory));
    let is_fresh = |key: &SummaryKey| {
        key.board == app.current && key.doc_revision == app.doc_revision && key.selection == app.sel.items
    };
    if let Some(cached) = cached.filter(|cached| is_fresh(&cached.0)) {
        return cached.1.clone();
    }
    let summary = Arc::new(summarize(app));
    let key = SummaryKey { board: app.current, doc_revision: app.doc_revision, selection: app.sel.items.clone() };
    ctx.data_mut(|data| data.insert_temp(memory, Arc::new((key, summary.clone()))));
    summary
}

/// Works the summary out from the board.
pub(super) fn summarize(app: &FrankApp) -> Summary {
    let selected: HashSet<Id> = app.sel.items.iter().copied().collect();
    let mut counts: Vec<(&'static str, usize)> = Vec::new();
    let mut found = 0;
    let mut are_all_stackable = true;
    for item in app.doc.items.iter().filter(|item| selected.contains(&item.id)) {
        found += 1;
        are_all_stackable &= is_stackable(&item.kind);
        let label = item.kind.label();
        match counts.iter_mut().find(|(known, _)| *known == label) {
            Some((_, count)) => *count += 1,
            None => counts.push((label, 1)),
        }
    }
    Summary {
        title: kind_count("Item", app.sel.items.len()),
        kinds: kinds_text(&counts),
        targets: Targets::of(app),
        can_stack: selected.len() >= 2 && found == selected.len() && are_all_stackable,
    }
}

/// Images, GIFs and image stacks go into an image stack (the rule of `image_menu::can_stack`).
fn is_stackable(kind: &ItemKind) -> bool {
    matches!(kind, ItemKind::Media { media: MediaKind::Image | MediaKind::Gif, .. } | ItemKind::ImageStack(_))
}

/// "2 notes, 1 image, 1 link" from the kinds in the order they come on the board.
fn kinds_text(counts: &[(&'static str, usize)]) -> String {
    let named = counts.iter().take(MAX_KINDS_NAMED);
    let mut parts: Vec<String> = named.map(|(label, count)| kind_count(label, *count)).collect();
    if counts.len() > MAX_KINDS_NAMED {
        parts.push("…".to_owned());
    }
    parts.join(", ")
}

/// The header's "…" menu: the actions on the whole selection.
fn selection_menu(app: &mut FrankApp, ui: &mut egui::Ui, targets: &Targets) {
    if menu::entry(ui, "Duplicate", "Ctrl+D") {
        clipboard::duplicate_selection(app);
        ui.close();
    }
    let is_all_locked = targets.unlocked.is_empty();
    let lock_label = if is_all_locked { "Unlock" } else { "Lock" };
    if menu::entry(ui, lock_label, "Ctrl+Shift+L") {
        clipboard::toggle_lock(app);
        ui.close();
    }
    menu::divider(ui);
    if delete_entry(ui, !is_all_locked) {
        clipboard::delete_selection(app);
        ui.close();
    }
}

/// The red Delete row. Greyed out while every selected item is locked, with a tooltip that says so.
// ponytail: `menu::danger_entry` has no disabled tooltip; move this there (a `why_disabled` argument) with the lead.
fn delete_entry(ui: &mut egui::Ui, is_enabled: bool) -> bool {
    let row = ui.add_enabled_ui(is_enabled, |ui| widgets::menu_row(ui, MenuRowKind::Danger, None, "Delete", "Del"));
    let response = row.inner;
    if !is_enabled {
        return response.tooltip("Locked items can't be deleted: unlock them first").clicked();
    }
    response.clicked()
}

/// The layout shapes, then their spacing and columns (remembered for the session, also used by the menu).
/// Returns the shape clicked.
fn layout_rows(ui: &mut egui::Ui, targets: &Targets) -> Option<fc_core::arrange::LayoutShape> {
    let mut clicked = None;
    icon_row(ui, |ui| {
        for layout in &LAYOUT_CHOICES {
            let why = "Select two or more free items";
            if choice_button(ui, layout, targets.can_line_up(), why) {
                clicked = Some(layout.value);
            }
        }
    });
    let mut settings = arrange_menu::layout_settings(ui.ctx());
    let mut spacing = arrange_menu::shown_spacing(settings);
    let mut columns = settings.columns.unwrap_or(0);
    widgets::property_row(ui, "Spacing", |ui| {
        let field = egui::DragValue::new(&mut spacing).range(0.0..=MAX_SPACING).speed(1.0).suffix(" px");
        let width = ui.available_width();
        if widgets::drag_value(ui, field, width).changed() {
            settings.spacing = Some(spacing);
        }
    });
    widgets::property_row(ui, "Columns", |ui| {
        let width = ui.available_width();
        let field = widgets::drag_value(ui, arrange_menu::columns_field(&mut columns), width);
        if field.tooltip("Columns for Grid and Masonry; 0 is Auto").changed() {
            settings.columns = if columns == 0 { None } else { Some(columns) };
        }
    });
    if settings != arrange_menu::layout_settings(ui.ctx()) {
        arrange_menu::set_layout_settings(ui.ctx(), settings);
    }
    clicked
}

/// A row of small icon buttons 4 px apart.
fn icon_row(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = ICON_GAP;
        add(ui);
    });
}

/// An icon button for one arrange choice; true when clicked. Greyed out unless `is_enabled`, and then its tooltip
/// also says `why_disabled`.
fn choice_button<T>(ui: &mut egui::Ui, choice: &Choice<T>, is_enabled: bool, why_disabled: &str) -> bool {
    let tooltip = if is_enabled { choice.label } else { "" };
    let button = ui.add_enabled_ui(is_enabled, |ui| {
        widgets::icon_button(ui, choice.icon, IconButtonSize::Small, false, tooltip)
    });
    if !is_enabled {
        button.inner.tooltip_with_hint(choice.label, "", why_disabled);
        return false;
    }
    button.inner.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::{command, v2};

    fn app(name: &str) -> FrankApp {
        let dir = std::env::temp_dir().join(format!("fc-selection-test-{}-{name}", std::process::id()));
        let mut app = FrankApp::new(Some(dir));
        let outcome = app.dispatch(Command::ProjectCreate(command::ProjectCreate { name: "Test".into() })).unwrap();
        app.open_board(outcome.boards[0]);
        app
    }

    fn create(app: &mut FrankApp, kind: ItemKind) -> Id {
        let board = app.current;
        let create = command::ItemCreate {
            board,
            kind,
            pos: Some(v2(0.0, 0.0)),
            size: Some(v2(100.0, 60.0)),
            name: None,
            wall: None,
            index: None,
        };
        app.dispatch(Command::ItemCreate(create)).unwrap().items[0]
    }

    #[test]
    fn the_summary_names_the_kinds_in_board_order() {
        let mut app = app("kinds");
        let first = create(&mut app, ItemKind::Note { text: String::new() });
        let second = create(&mut app, ItemKind::Rect { radius: 0.0 });
        let third = create(&mut app, ItemKind::Note { text: String::new() });
        app.sel.items = vec![second, third, first];
        let summary = summarize(&app);
        assert_eq!(summary.title, "3 items");
        assert_eq!(summary.kinds, "2 notes, 1 rectangle");
        assert!(!summary.can_stack, "notes don't stack");
    }

    #[test]
    fn the_cached_summary_follows_the_selection_and_the_board() {
        let mut app = app("cache");
        let ctx = egui::Context::default();
        let first = create(&mut app, ItemKind::Note { text: String::new() });
        let second = create(&mut app, ItemKind::Note { text: String::new() });
        app.sel.items = vec![first, second];
        let before = summary(&app, &ctx);
        assert!(Arc::ptr_eq(&before, &summary(&app, &ctx)), "nothing changed, so the summary is reused");
        let third = create(&mut app, ItemKind::Note { text: String::new() });
        app.sel.items.push(third);
        let after = summary(&app, &ctx);
        assert_eq!(after.title, "3 items");
        assert_eq!(after.targets.free.len(), 3);
    }
}

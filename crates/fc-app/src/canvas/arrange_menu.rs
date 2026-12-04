//! The selection's Arrange, Connect and Convert entries in the context menu (DR4.10–DR4.15, DR4.17), and the
//! avoid-overlaps preference (DR4.13) with its two hooks: a card that grows while it is edited pushes its neighbours,
//! and a wall dropped into a row of walls opens the row.
//!
//! Every entry emits one `Command::Arrange` (one undo step). Locked items are left out of the selection the entries
//! act on, so a mixed selection still arranges its unlocked items.

use super::menu::{divider, entry, entry_if, submenu, toggle_entry};
use super::{Field, emit};
use crate::app::FrankApp;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::TooltipExt;
use eframe::egui;
use fc_core::arrange::{
    AlignEdge, ArrangeCommand, Axis, ConnectPattern, ConvertTarget, DEFAULT_GAP, ItemsAlign, ItemsConnect,
    ItemsConvert, ItemsDisconnect, ItemsDistribute, ItemsLayout, ItemsMakeRoom, ItemsSwap, ItemsWrap, LayoutShape,
    RoomDirection, SequenceOrder, convert, layout::MAX_COLUMNS,
};
use fc_core::{BoardId, Command, Id, ItemKind, V2};
use std::collections::HashSet;
use std::ops::ControlFlow;

/// Growth smaller than this doesn't make room, so measuring noise doesn't send commands (world units).
const MIN_GROWTH: f32 = 0.5;
/// Where the layout choices remember the columns and spacing the user picked (egui memory, this session).
const LAYOUT_MEMORY: &str = "fc-arrange-layout-settings";
/// Largest spacing the layout field offers (world units).
pub const MAX_SPACING: f32 = 400.0;
/// The Layout submenu's number fields: inset like the menu rows' text, a label column, then the field.
const MENU_FIELD_INSET: f32 = 8.0;
const MENU_FIELD_LABEL_WIDTH: f32 = 64.0;
const MENU_FIELD_WIDTH: f32 = 72.0;

/// One arrange choice: what the menu row and the inspector's icon button say, and what it does.
pub struct Choice<T> {
    pub label: &'static str,
    pub icon: Icon,
    pub value: T,
}

const fn choice<T>(label: &'static str, icon: Icon, value: T) -> Choice<T> {
    Choice { label, icon, value }
}

/// Align (DR4.10), in the order of the kit's icon row.
pub const ALIGN_CHOICES: [Choice<AlignEdge>; 6] = [
    choice("Left", Icon::AlignLeft, AlignEdge::Left),
    choice("Centre", Icon::AlignCenterHorizontal, AlignEdge::Center),
    choice("Right", Icon::AlignRight, AlignEdge::Right),
    choice("Top", Icon::AlignTop, AlignEdge::Top),
    choice("Middle", Icon::AlignCenterVertical, AlignEdge::Middle),
    choice("Bottom", Icon::AlignBottom, AlignEdge::Bottom),
];

/// Distribute (DR4.10): even gaps along one axis, for three or more items.
pub const DISTRIBUTE_CHOICES: [Choice<Axis>; 2] = [
    choice("Distribute horizontally", Icon::ArrowsOutLineHorizontal, Axis::Horizontal),
    choice("Distribute vertically", Icon::ArrowsOutLineVertical, Axis::Vertical),
];

/// Layouts (DR4.11), and the graph layouts that follow the links between the items (DR16.5.8): a mind map growing
/// right from the first selected item, and a flow chart from top to bottom along the arrows.
// ponytail: share-network and flow-arrow stand in for a mind map and a flow chart; the kit has no icons for them.
pub const LAYOUT_CHOICES: [Choice<LayoutShape>; 7] = [
    choice("Row", Icon::Columns, LayoutShape::Row),
    choice("Stack", Icon::Rows, LayoutShape::Stack),
    choice("Grid", Icon::GridFour, LayoutShape::Grid),
    choice("Masonry", Icon::Layout, LayoutShape::Masonry),
    choice("Orbit around the first selected", Icon::CirclesThree, LayoutShape::Orbit),
    choice("Mind map from the first selected", Icon::ShareNetwork, LayoutShape::Tree),
    choice("Flow chart", Icon::FlowArrow, LayoutShape::Flow),
];

/// Connect patterns (DR4.15) and the fewest items each needs.
pub const CONNECT_CHOICES: [(Choice<ConnectPattern>, usize); 3] = [
    (choice("Chain", Icon::Path, ConnectPattern::Chain), 2),
    (choice("Star from the first selected", Icon::Graph, ConnectPattern::Star), 2),
    (choice("Cycle", Icon::ArrowsClockwise, ConnectPattern::Cycle), 3),
];

/// The selected items each entry can act on, read once per frame by the menu and the inspector.
pub struct Targets {
    /// Unlocked, in selection order.
    pub unlocked: Vec<Id>,
    /// Unlocked and not stacked in a wall: what align, distribute and layouts move.
    pub free: Vec<Id>,
    /// Unlocked and not walls: what can go into a wall.
    pub cards: Vec<Id>,
    /// Every selected item, locked or not: connecting doesn't move anything.
    pub all: Vec<Id>,
    pub has_links: bool,
    pub converts_to: Vec<ConvertTarget>,
    /// A single long note: the menu suggests turning it into a page (DR5.1.3).
    pub is_long_note: bool,
}

impl Targets {
    pub fn of(app: &FrankApp) -> Targets {
        let index: std::collections::HashMap<Id, usize> =
            app.doc.items.iter().enumerate().map(|(at, item)| (item.id, at)).collect();
        let selected: Vec<&fc_core::Item> =
            app.sel.items.iter().filter_map(|id| index.get(id).map(|at| &app.doc.items[*at])).collect();
        let unlocked: Vec<&fc_core::Item> = selected.iter().copied().filter(|item| !item.is_locked).collect();
        let ids = |items: &[&fc_core::Item]| items.iter().map(|item| item.id).collect::<Vec<Id>>();
        let free: Vec<&fc_core::Item> = unlocked.iter().copied().filter(|item| item.parent.is_none()).collect();
        let cards: Vec<&fc_core::Item> =
            unlocked.iter().copied().filter(|item| !matches!(item.kind, ItemKind::Wall { .. })).collect();
        let all_ids: HashSet<Id> = selected.iter().map(|item| item.id).collect();
        let touches = |end: Option<Id>| end.is_some_and(|id| all_ids.contains(&id));
        let has_links = app.doc.links.iter().any(|link| touches(link.from.item_id()) || touches(link.to.item_id()));
        let kinds: Vec<&ItemKind> = unlocked.iter().map(|item| &item.kind).collect();
        let is_long_note = crate::prefs::helpers().suggests_page_for_long_notes
            && matches!(kinds[..], [ItemKind::Note { text }] if convert::suggests_page(text));
        Targets {
            unlocked: ids(&unlocked),
            free: ids(&free),
            cards: ids(&cards),
            all: ids(&selected),
            has_links,
            converts_to: convert::targets_for(&kinds),
            is_long_note,
        }
    }

    /// Align and layouts need two free items.
    pub fn can_line_up(&self) -> bool {
        self.free.len() >= 2
    }

    pub fn can_distribute(&self) -> bool {
        self.free.len() >= 3
    }

    pub fn can_swap(&self) -> bool {
        self.unlocked.len() == 2
    }

    pub fn can_wrap(&self) -> bool {
        !self.cards.is_empty()
    }

    pub fn can_connect(&self, minimum: usize) -> bool {
        self.all.len() >= minimum
    }

    pub fn align(&self, board: BoardId, edge: AlignEdge) -> ArrangeCommand {
        ArrangeCommand::Align(ItemsAlign { board, items: self.free.clone(), edge, to: None, inset: 0.0 })
    }

    pub fn distribute(&self, board: BoardId, axis: Axis) -> ArrangeCommand {
        ArrangeCommand::Distribute(ItemsDistribute { board, items: self.free.clone(), axis })
    }

    pub fn swap(&self, board: BoardId) -> ArrangeCommand {
        ArrangeCommand::Swap(ItemsSwap { board, items: self.unlocked.clone() })
    }

    pub fn connect(&self, board: BoardId, pattern: ConnectPattern) -> ArrangeCommand {
        let items = self.all.clone();
        ArrangeCommand::Connect(ItemsConnect { board, items, pattern, order: SequenceOrder::Position, center: None })
    }

    pub fn disconnect(&self, board: BoardId) -> ArrangeCommand {
        ArrangeCommand::Disconnect(ItemsDisconnect { board, items: self.all.clone() })
    }

    /// A layout with the column count and spacing remembered this session (`layout_settings`).
    pub fn layout(&self, board: BoardId, shape: LayoutShape, settings: LayoutSettings) -> ArrangeCommand {
        // Orbit circles the first selected item, so it keeps the selection's order.
        let order = if shape == LayoutShape::Orbit { SequenceOrder::List } else { SequenceOrder::Position };
        ArrangeCommand::Layout(ItemsLayout {
            board,
            items: self.free.clone(),
            shape,
            gap: settings.spacing,
            columns: settings.columns,
            column_width: None,
            center: self.free.first().copied(),
            order,
        })
    }
}

/// What the layout choices use besides the shape: picked in the inspector or the Layout submenu, remembered in
/// egui memory for the session (view state, not saved). `None` is the default.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LayoutSettings {
    /// Columns for Grid and Masonry; `None` is Auto (about the square root of the count).
    pub columns: Option<u32>,
    /// Gap between items (world units); `None` is `DEFAULT_GAP`.
    pub spacing: Option<f32>,
}

/// The layout settings remembered this session.
pub fn layout_settings(ctx: &egui::Context) -> LayoutSettings {
    ctx.data(|data| data.get_temp(egui::Id::unique(LAYOUT_MEMORY))).unwrap_or_default()
}

pub fn set_layout_settings(ctx: &egui::Context, settings: LayoutSettings) {
    ctx.data_mut(|data| data.insert_temp(egui::Id::unique(LAYOUT_MEMORY), settings));
}

/// A number field for the columns: 0 reads "Auto".
pub fn columns_field(count: &mut u32) -> egui::DragValue<'_> {
    egui::DragValue::new(count)
        .range(0..=MAX_COLUMNS)
        .custom_formatter(|value, _| if value < 1.0 { "Auto".to_owned() } else { format!("{value}") })
}

/// The spacing shown when none was picked.
pub fn shown_spacing(settings: LayoutSettings) -> f32 {
    settings.spacing.unwrap_or(DEFAULT_GAP)
}

/// The item menu's structure rows (pen X-02): the long note's "Turn into a page", Arrange › (align, distribute,
/// layouts, swap, wrap, same size, add next, free walls, avoid overlaps), Connect › and Convert to ›.
pub fn section(app: &mut FrankApp, ui: &mut egui::Ui) -> ControlFlow<()> {
    let targets = Targets::of(app);
    if targets.is_long_note && entry(ui, "Turn this long note into a page", "") {
        convert_to(app, &targets, ConvertTarget::Page);
        ui.close();
    }
    let arranged = submenu(ui, "Arrange", true, |ui| {
        arrange_menu(app, ui, &targets);
        divider(ui);
        super::selection_menu::same_size(app, ui)?;
        super::selection_menu::create_next(app, ui)?;
        super::cards::free_wall_menu_section(app, ui)?;
        divider(ui);
        avoid_overlaps_entry(app, ui);
        ControlFlow::Continue(())
    });
    arranged.unwrap_or(ControlFlow::Continue(()))?;
    if targets.all.len() >= 2 || targets.has_links {
        submenu(ui, "Connect", true, |ui| connect_menu(app, ui, &targets));
    }
    if !targets.converts_to.is_empty() {
        submenu(ui, "Convert to", true, |ui| convert_menu(app, ui, &targets));
    }
    ControlFlow::Continue(())
}

/// Called after a card was resized to fit its content: when the card grew while the user edits it, its neighbours
/// make room (DR4.13). So do the neighbours of a wall whose card grew on its own (a picture sized to its file, a note
/// measured the first time it shows): the wall is stacked and grows with it, and the walls laid out beside and under
/// it would otherwise end up under it. A free card that grows on its own leaves its neighbours. `old_size` is the
/// card's size before the resize.
pub fn after_content_resize(app: &mut FrankApp, item: Id, old_size: Option<V2>) {
    let is_edited = app.canvas.editing.is_some_and(|(edited, _)| edited == item);
    let is_in_wall = app.doc.item(item).is_some_and(|found| found.parent.is_some());
    // Design pages are laid out by hand and by auto layout: a growing text never pushes layers aside there.
    if !app.canvas.view.prefs.avoids_overlaps || !(is_edited || is_in_wall) || crate::design::is_design_board(app) {
        return;
    }
    let (Some(old), Some(new)) = (old_size, app.doc.item(item).map(|found| found.transform.size)) else { return };
    let has_grown = new.x > old.x + MIN_GROWTH || new.y > old.y + MIN_GROWTH;
    if has_grown {
        make_room(app, item, RoomDirection::DownOrRight);
    }
}

/// Called when a move drag that carried walls ends: each dropped wall opens the row it landed in (DR4.13.1).
pub fn after_wall_drop(app: &mut FrankApp, dropped: &[Id]) {
    if !app.canvas.view.prefs.avoids_overlaps {
        return;
    }
    for id in dropped {
        if fc_core::wall::is_wall(&app.doc, *id) {
            make_room(app, *id, RoomDirection::Row);
        }
    }
}

fn make_room(app: &mut FrankApp, item: Id, direction: RoomDirection) {
    let room = ItemsMakeRoom { board: app.current, item, direction, gap: None };
    emit(app, Command::Arrange(ArrangeCommand::MakeRoom(room)));
}

fn arrange_menu(app: &mut FrankApp, ui: &mut egui::Ui, targets: &Targets) {
    let board = app.current;
    let can_line_up = targets.can_line_up();
    submenu(ui, "Align", can_line_up, |ui| {
        for align in &ALIGN_CHOICES {
            command_entry(app, ui, align.label, true, targets.align(board, align.value));
        }
    });
    for distribute in &DISTRIBUTE_CHOICES {
        let command = targets.distribute(board, distribute.value);
        command_entry(app, ui, distribute.label, targets.can_distribute(), command);
    }
    if crate::design::is_design_board(app) && fc_core::arrange::tidy::can_tidy(&app.doc, &targets.all) {
        let args = fc_core::arrange::ItemsTidy { board, items: targets.all.clone(), gap: None, reorder: None };
        command_entry(app, ui, "Tidy up", true, ArrangeCommand::Tidy(args));
    }
    submenu(ui, "Layout", can_line_up, |ui| {
        let settings = layout_fields(ui);
        for layout in &LAYOUT_CHOICES {
            command_entry(app, ui, layout.label, true, targets.layout(board, layout.value, settings));
        }
    });
    command_entry(app, ui, "Swap", targets.can_swap(), targets.swap(board));
    if entry_if(ui, targets.can_wrap(), "Wrap in wall", "", "") {
        wrap(app, targets);
        ui.close();
    }
}

/// A saved preference (Settings › Canvas › Avoid overlaps, `prefs_set avoids_overlaps` over MCP).
fn avoid_overlaps_entry(app: &mut FrankApp, ui: &mut egui::Ui) {
    let avoids_overlaps = app.canvas.view.prefs.avoids_overlaps;
    if toggle_entry(ui, avoids_overlaps, "Avoid overlaps") {
        let set = fc_core::remote::PrefsSet { avoids_overlaps: Some(!avoids_overlaps), ..Default::default() };
        crate::settings::apply(app, &set);
        app.canvas.view.prefs.avoids_overlaps = !avoids_overlaps;
    }
}

/// The Layout submenu's fields: the columns for grid and masonry, and the spacing, the same settings the right
/// panel's Auto layout edits (so a spacing picked there is visible here). Returns the settings picked.
// ponytail: plain number fields at the top of the submenu (my call); the spec only says "N columns".
fn layout_fields(ui: &mut egui::Ui) -> LayoutSettings {
    let mut settings = layout_settings(ui.ctx());
    let mut count = settings.columns.unwrap_or(0);
    let mut spacing = shown_spacing(settings);
    let columns = menu_field_row(ui, "Columns", |ui| {
        crate::widgets::drag_value(ui, columns_field(&mut count), MENU_FIELD_WIDTH)
            .tooltip("Columns for Grid and Masonry; 0 is Auto")
    });
    if columns.changed() {
        settings.columns = if count == 0 { None } else { Some(count) };
    }
    let spacing_field = menu_field_row(ui, "Spacing", |ui| {
        let field = egui::DragValue::new(&mut spacing).range(0.0..=MAX_SPACING).speed(1.0).suffix(" px");
        crate::widgets::drag_value(ui, field, MENU_FIELD_WIDTH).tooltip("Gap between the arranged items")
    });
    if spacing_field.changed() {
        settings.spacing = Some(spacing);
    }
    if settings != layout_settings(ui.ctx()) {
        set_layout_settings(ui.ctx(), settings);
    }
    settings
}

/// A label and a number field on one menu row, inset like the menu's text.
fn menu_field_row(
    ui: &mut egui::Ui,
    label: &str,
    field: impl FnOnce(&mut egui::Ui) -> egui::Response,
) -> egui::Response {
    ui.horizontal(|ui| {
        ui.add_space(MENU_FIELD_INSET);
        let label_size = egui::vec2(MENU_FIELD_LABEL_WIDTH, theme::FIELD_HEIGHT);
        let (rect, _) = ui.allocate_exact_size(label_size, egui::Sense::hover());
        let text_pos = egui::pos2(rect.left(), rect.center().y);
        let font = theme::regular(theme::UI_SM);
        let color = crate::widgets::overlay::secondary_text(ui);
        ui.painter().text(text_pos, egui::Align2::LEFT_CENTER, label, font, color);
        field(ui)
    })
    .inner
}

/// Wraps the cards in a new wall, selects it and starts editing its title.
pub fn wrap(app: &mut FrankApp, targets: &Targets) {
    let wrap = ItemsWrap { board: app.current, items: targets.cards.clone(), title: None };
    let Ok(outcome) = app.dispatch(Command::Arrange(ArrangeCommand::Wrap(wrap))) else { return };
    if let Some(wall) = outcome.items.first() {
        app.sel.set(*wall);
        app.canvas.start_editing(*wall, Field::Title);
    }
}

fn connect_menu(app: &mut FrankApp, ui: &mut egui::Ui, targets: &Targets) {
    let board = app.current;
    for (connect, minimum) in &CONNECT_CHOICES {
        let command = targets.connect(board, connect.value);
        command_entry(app, ui, connect.label, targets.can_connect(*minimum), command);
    }
    command_entry(app, ui, "Disconnect", targets.has_links, targets.disconnect(board));
}

fn convert_menu(app: &mut FrankApp, ui: &mut egui::Ui, targets: &Targets) {
    let first = targets.unlocked.first().and_then(|id| app.doc.item(*id));
    let is_todo = first.is_some_and(|item| matches!(item.kind, ItemKind::Todo(_)));
    for target in targets.converts_to.clone() {
        if entry(ui, convert_label(target, is_todo), "") {
            convert_to(app, targets, target);
            ui.close();
        }
    }
}

fn convert_label(target: ConvertTarget, is_todo: bool) -> &'static str {
    match target {
        ConvertTarget::Page => "Page",
        ConvertTarget::Note => "Note",
        ConvertTarget::Notes if is_todo => "Notes, one per task",
        ConvertTarget::Notes => "Notes, one per heading",
        ConvertTarget::Todo => "To-do list",
        ConvertTarget::Kanban => "Kanban",
    }
}

/// Converts the unlocked selection and selects what it became.
fn convert_to(app: &mut FrankApp, targets: &Targets, to: ConvertTarget) {
    convert_items(app, targets.unlocked.clone(), to);
}

/// Turns one note into a page and selects it: the button of the text toolbar's long-note suggestion (DR5.1.3).
pub fn convert_note_to_page(app: &mut FrankApp, note: Id) {
    convert_items(app, vec![note], ConvertTarget::Page);
}

/// Emits one conversion and selects what it became. A refused conversion (a locked item) changes nothing.
fn convert_items(app: &mut FrankApp, items: Vec<Id>, to: ConvertTarget) {
    let convert = ItemsConvert { board: app.current, items, to, status_column: None };
    if let Ok(outcome) = app.dispatch(Command::Arrange(ArrangeCommand::Convert(convert))) {
        app.sel.items = outcome.items;
    }
}

/// An entry that emits `command` and closes the menu; greyed out unless `is_enabled`.
fn command_entry(app: &mut FrankApp, ui: &mut egui::Ui, label: &str, is_enabled: bool, command: ArrangeCommand) {
    if entry_if(ui, is_enabled, label, "", "") {
        emit(app, Command::Arrange(command));
        ui.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::items::{ItemsCommand, ItemsLock};
    use fc_core::{command, v2};

    /// An app on a fresh, empty project board.
    fn app(name: &str) -> FrankApp {
        let dir = std::env::temp_dir().join(format!("fc-arrange-test-{}-{name}", std::process::id()));
        let mut app = FrankApp::new(Some(dir));
        let outcome = app.dispatch(Command::ProjectCreate(command::ProjectCreate { name: "Test".into() })).unwrap();
        app.open_board(outcome.boards[0]);
        app
    }

    fn note(app: &mut FrankApp, pos: V2, size: V2) -> Id {
        let kind = ItemKind::Note { text: String::new() };
        let board = app.current;
        let (pos, size) = (Some(pos), Some(size));
        let create = command::ItemCreate { board, kind, pos, size, name: None, wall: None, index: None };
        app.dispatch(Command::ItemCreate(create)).unwrap().items[0]
    }

    fn grow(app: &mut FrankApp, item: Id, size: V2) -> Option<V2> {
        let old_size = app.doc.item(item).map(|found| found.transform.size);
        let resize = command::ItemTransform { board: app.current, item, size: Some(size), ..Default::default() };
        app.dispatch(Command::ItemTransform(resize)).unwrap();
        old_size
    }

    #[test]
    fn a_note_that_grows_while_edited_pushes_the_note_below_it() {
        let mut app = app("grow");
        let edited = note(&mut app, v2(50.0, 25.0), v2(100.0, 50.0));
        let below = note(&mut app, v2(50.0, 100.0), v2(100.0, 50.0));
        app.canvas.editing = Some((edited, Field::Main));
        let old_size = grow(&mut app, edited, v2(100.0, 150.0));
        after_content_resize(&mut app, edited, old_size);
        let edited_bottom = app.doc.item(edited).unwrap().transform.aabb().max.y;
        assert!(app.doc.item(below).unwrap().transform.aabb().min.y > edited_bottom);
    }

    #[test]
    fn a_note_that_grows_without_being_edited_leaves_its_neighbours() {
        let mut app = app("measure");
        let measured = note(&mut app, v2(50.0, 25.0), v2(100.0, 50.0));
        let below = note(&mut app, v2(50.0, 100.0), v2(100.0, 50.0));
        let before = app.doc.item(below).unwrap().transform.pos;
        let old_size = grow(&mut app, measured, v2(100.0, 150.0));
        after_content_resize(&mut app, measured, old_size);
        assert_eq!(app.doc.item(below).unwrap().transform.pos, before);
    }

    #[test]
    fn a_picture_in_a_wall_that_grows_on_its_own_pushes_the_wall_below_it_down() {
        let mut app = app("wall-grows");
        let board = app.current;
        let wall_at = |app: &mut FrankApp, pos: V2| {
            let kind = ItemKind::Wall { title: "W".into() };
            let size = Some(v2(288.0, 120.0));
            let create = command::ItemCreate { board, kind, pos: Some(pos), size, name: None, wall: None, index: None };
            app.dispatch(Command::ItemCreate(create)).unwrap().items[0]
        };
        let upper = wall_at(&mut app, v2(0.0, 60.0));
        let lower = wall_at(&mut app, v2(0.0, 300.0));
        let kind = ItemKind::Note { text: String::new() };
        let create = command::ItemCreate {
            board,
            kind,
            pos: None,
            size: Some(v2(268.0, 60.0)),
            name: None,
            wall: Some(upper),
            index: None,
        };
        let card = app.dispatch(Command::ItemCreate(create)).unwrap().items[0];
        let lower_top = |app: &FrankApp| app.doc.item(lower).unwrap().transform.aabb().min.y;
        let upper_bottom = |app: &FrankApp| app.doc.item(upper).unwrap().transform.aabb().max.y;
        assert!(upper_bottom(&app) < lower_top(&app), "the walls start apart");
        let old_size = grow(&mut app, card, v2(268.0, 400.0));
        assert!(upper_bottom(&app) > lower_top(&app), "the wall grew over the one below");
        after_content_resize(&mut app, card, old_size);
        assert!(upper_bottom(&app) < lower_top(&app), "the wall below made room");
    }

    #[test]
    fn with_avoid_overlaps_off_a_growing_note_leaves_its_neighbours() {
        let mut app = app("prefs-off");
        app.canvas.view.prefs.avoids_overlaps = false;
        let edited = note(&mut app, v2(50.0, 25.0), v2(100.0, 50.0));
        let below = note(&mut app, v2(50.0, 100.0), v2(100.0, 50.0));
        let before = app.doc.item(below).unwrap().transform.pos;
        app.canvas.editing = Some((edited, Field::Main));
        let old_size = grow(&mut app, edited, v2(100.0, 150.0));
        after_content_resize(&mut app, edited, old_size);
        assert_eq!(app.doc.item(below).unwrap().transform.pos, before);
    }

    #[test]
    fn view_set_turns_avoid_overlaps_off() {
        let mut app = app("view-set");
        let view_set = fc_core::remote::ViewSet { avoids_overlaps: Some(false), ..Default::default() };
        super::super::view::apply_view_set(&mut app, &view_set);
        assert!(!app.canvas.view.prefs.avoids_overlaps);
    }

    #[test]
    fn the_long_note_button_turns_the_note_into_a_selected_page() {
        let mut app = app("long-note");
        let long_note = note(&mut app, v2(0.0, 0.0), v2(240.0, 400.0));
        let text = "word ".repeat(fc_core::arrange::convert::PAGE_SUGGESTION_WORDS + 1);
        let board = app.current;
        let update = command::ItemUpdate { board, item: long_note, text: Some(text), ..Default::default() };
        app.dispatch(Command::ItemUpdate(update)).unwrap();
        convert_note_to_page(&mut app, long_note);
        assert!(matches!(app.doc.item(long_note).unwrap().kind, ItemKind::Page(_)));
        assert_eq!(app.sel.items, vec![long_note]);
    }

    #[test]
    fn locked_items_are_left_out_of_what_the_entries_act_on() {
        let mut app = app("locked");
        let free = note(&mut app, v2(0.0, 0.0), v2(100.0, 50.0));
        let pinned = note(&mut app, v2(300.0, 0.0), v2(100.0, 50.0));
        let lock = ItemsCommand::Lock(ItemsLock { board: app.current, items: vec![pinned], is_locked: true });
        app.dispatch(Command::Items(lock)).unwrap();
        app.sel.items = vec![free, pinned];
        let targets = Targets::of(&app);
        assert_eq!(targets.free, vec![free]);
        assert_eq!(targets.all, vec![free, pinned], "connecting doesn't move, so locked items connect");
        assert_eq!(targets.converts_to, vec![ConvertTarget::Page, ConvertTarget::Todo]);
    }

    #[test]
    fn the_layout_menu_offers_a_mind_map_and_a_flow_chart_along_the_links() {
        let shapes: Vec<LayoutShape> = LAYOUT_CHOICES.iter().map(|layout| layout.value).collect();
        assert!(shapes.contains(&LayoutShape::Tree) && shapes.contains(&LayoutShape::Flow));
        let mut app = app("graph");
        let root = note(&mut app, v2(0.0, 0.0), v2(100.0, 50.0));
        let child = note(&mut app, v2(0.0, 400.0), v2(100.0, 50.0));
        app.sel.items = vec![root, child];
        let targets = Targets::of(&app);
        app.dispatch(Command::Arrange(targets.connect(app.current, ConnectPattern::Chain))).unwrap();
        let tree = targets.layout(app.current, LayoutShape::Tree, LayoutSettings::default());
        app.dispatch(Command::Arrange(tree)).unwrap();
        let root_box = app.doc.item(root).unwrap().transform.aabb();
        let child_box = app.doc.item(child).unwrap().transform.aabb();
        assert!(child_box.min.x > root_box.max.x, "the first selected is the root; its child goes to its right");
        let flow = targets.layout(app.current, LayoutShape::Flow, LayoutSettings::default());
        app.dispatch(Command::Arrange(flow)).unwrap();
        let root_box = app.doc.item(root).unwrap().transform.aabb();
        let child_box = app.doc.item(child).unwrap().transform.aabb();
        assert!(child_box.min.y > root_box.max.y, "the flow chart follows the arrow down");
    }
}

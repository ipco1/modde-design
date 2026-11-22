//! The selection's Arrange, Connect and Convert entries in the context menu (DR4.10–DR4.15, DR4.17), and the
//! avoid-overlaps preference (DR4.13) with its two hooks: a card that grows while it is edited pushes its neighbours,
//! and a wall dropped into a row of walls opens the row.
//!
//! Every entry emits one `Command::Arrange` (one undo step). Locked items are left out of the selection the entries
//! act on, so a mixed selection still arranges its unlocked items.

use super::{Field, emit};
use crate::app::FrankApp;
use eframe::egui;
use fc_core::arrange::{
    AlignEdge, ArrangeCommand, Axis, ConnectPattern, ConvertTarget, ItemsAlign, ItemsConnect, ItemsConvert,
    ItemsDisconnect, ItemsDistribute, ItemsLayout, ItemsMakeRoom, ItemsSwap, ItemsWrap, LayoutShape, RoomDirection,
    SequenceOrder, convert, layout::MAX_COLUMNS,
};
use fc_core::{Command, Id, ItemKind, V2};
use std::collections::HashSet;
use std::ops::ControlFlow;

/// Growth smaller than this doesn't make room, so measuring noise doesn't send commands (world units).
const MIN_GROWTH: f32 = 0.5;
/// Where the Layout submenu remembers the column count the user picked (egui memory, this session).
const COLUMNS_MEMORY: &str = "fc-arrange-layout-columns";

const ALIGN_ENTRIES: [(&str, AlignEdge); 6] = [
    ("Left", AlignEdge::Left),
    ("Centre", AlignEdge::Center),
    ("Right", AlignEdge::Right),
    ("Top", AlignEdge::Top),
    ("Middle", AlignEdge::Middle),
    ("Bottom", AlignEdge::Bottom),
];

const LAYOUT_ENTRIES: [(&str, LayoutShape); 5] = [
    ("Row", LayoutShape::Row),
    ("Stack", LayoutShape::Stack),
    ("Grid", LayoutShape::Grid),
    ("Masonry", LayoutShape::Masonry),
    ("Orbit around the first selected", LayoutShape::Orbit),
];

/// The selected items each entry can act on, read once per menu frame.
struct Targets {
    /// Unlocked, in selection order.
    unlocked: Vec<Id>,
    /// Unlocked and not stacked in a wall: what align, distribute and layouts move.
    free: Vec<Id>,
    /// Unlocked and not walls: what can go into a wall.
    cards: Vec<Id>,
    /// Every selected item, locked or not: connecting doesn't move anything.
    all: Vec<Id>,
    has_links: bool,
    converts_to: Vec<ConvertTarget>,
    /// A single long note: the menu suggests turning it into a page (DR5.1.3).
    is_long_note: bool,
}

impl Targets {
    fn of(app: &FrankApp) -> Targets {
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
        let is_long_note = matches!(kinds[..], [ItemKind::Note { text }] if convert::suggests_page(text));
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
}

/// The context menu section: Arrange, Connect and Convert submenus. Listed in `menu::SELECTION_SECTIONS`.
pub fn section(app: &mut FrankApp, ui: &mut egui::Ui) -> ControlFlow<()> {
    let targets = Targets::of(app);
    if targets.is_long_note && ui.button("Turn this long note into a page").clicked() {
        convert_to(app, &targets, ConvertTarget::Page);
        ui.close();
    }
    ui.menu_button("Arrange", |ui| arrange_menu(app, ui, &targets));
    if targets.all.len() >= 2 || targets.has_links {
        ui.menu_button("Connect", |ui| connect_menu(app, ui, &targets));
    }
    if !targets.converts_to.is_empty() {
        ui.menu_button("Convert to", |ui| convert_menu(app, ui, &targets));
    }
    ControlFlow::Continue(())
}

/// Called after a card was resized to fit its content: when the card grew while the user edits it, its neighbours
/// make room (DR4.13). `old_size` is its size before the resize.
pub fn after_content_resize(app: &mut FrankApp, item: Id, old_size: Option<V2>) {
    let is_edited = app.canvas.editing.is_some_and(|(edited, _)| edited == item);
    if !app.canvas.view.prefs.avoids_overlaps || !is_edited {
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
    let can_line_up = targets.free.len() >= 2;
    ui.add_enabled_ui(can_line_up, |ui| {
        ui.menu_button("Align", |ui| {
            for (label, edge) in ALIGN_ENTRIES {
                let align = ItemsAlign { board, items: targets.free.clone(), edge };
                command_button(app, ui, label, true, ArrangeCommand::Align(align));
            }
        });
    });
    for (label, axis) in [("Distribute horizontally", Axis::Horizontal), ("Distribute vertically", Axis::Vertical)] {
        let distribute = ItemsDistribute { board, items: targets.free.clone(), axis };
        command_button(app, ui, label, targets.free.len() >= 3, ArrangeCommand::Distribute(distribute));
    }
    ui.add_enabled_ui(can_line_up, |ui| {
        ui.menu_button("Layout", |ui| {
            let columns = column_choice(ui);
            for (label, shape) in LAYOUT_ENTRIES {
                let layout = layout(board, targets, shape, columns);
                command_button(app, ui, label, true, ArrangeCommand::Layout(layout));
            }
        });
    });
    let swap = ItemsSwap { board, items: targets.unlocked.clone() };
    command_button(app, ui, "Swap", targets.unlocked.len() == 2, ArrangeCommand::Swap(swap));
    if ui.add_enabled(!targets.cards.is_empty(), egui::Button::new("Wrap in wall")).clicked() {
        wrap(app, targets);
        ui.close();
    }
    ui.separator();
    // The preference lives with the view preferences (session only, `view_set avoids_overlaps` over MCP).
    ui.checkbox(&mut app.canvas.view.prefs.avoids_overlaps, "Avoid overlaps");
}

/// The Layout submenu's column field, for grid and masonry: `None` is Auto (about the square root of the count).
// ponytail: a plain number field at the top of the submenu (my call); the spec only says "N columns".
fn column_choice(ui: &mut egui::Ui) -> Option<u32> {
    let memory = egui::Id::unique(COLUMNS_MEMORY);
    let mut count: u32 = ui.data(|data| data.get_temp(memory)).unwrap_or(0);
    ui.horizontal(|ui| {
        ui.label("Columns");
        let field = egui::DragValue::new(&mut count)
            .range(0..=MAX_COLUMNS)
            .custom_formatter(|value, _| if value < 1.0 { "Auto".to_owned() } else { format!("{value}") });
        ui.add(field).on_hover_text("Columns for Grid and Masonry; 0 is Auto");
    });
    ui.data_mut(|data| data.insert_temp(memory, count));
    if count == 0 { None } else { Some(count) }
}

fn layout(board: fc_core::BoardId, targets: &Targets, shape: LayoutShape, columns: Option<u32>) -> ItemsLayout {
    // Orbit circles the first selected item, so it keeps the selection's order.
    let order = if shape == LayoutShape::Orbit { SequenceOrder::List } else { SequenceOrder::Position };
    ItemsLayout {
        board,
        items: targets.free.clone(),
        shape,
        gap: None,
        columns,
        column_width: None,
        center: targets.free.first().copied(),
        order,
    }
}

/// Wraps the cards in a new wall, selects it and starts editing its title.
fn wrap(app: &mut FrankApp, targets: &Targets) {
    let wrap = ItemsWrap { board: app.current, items: targets.cards.clone(), title: None };
    let Ok(outcome) = app.dispatch(Command::Arrange(ArrangeCommand::Wrap(wrap))) else { return };
    if let Some(wall) = outcome.items.first() {
        app.sel.set(*wall);
        app.canvas.start_editing(*wall, Field::Title);
    }
}

fn connect_menu(app: &mut FrankApp, ui: &mut egui::Ui, targets: &Targets) {
    let board = app.current;
    let patterns = [
        ("Chain", ConnectPattern::Chain, 2),
        ("Star from the first selected", ConnectPattern::Star, 2),
        ("Cycle", ConnectPattern::Cycle, 3),
    ];
    for (label, pattern, minimum) in patterns {
        let items = targets.all.clone();
        let connect = ItemsConnect { board, items, pattern, order: SequenceOrder::Position, center: None };
        command_button(app, ui, label, targets.all.len() >= minimum, ArrangeCommand::Connect(connect));
    }
    let disconnect = ItemsDisconnect { board, items: targets.all.clone() };
    command_button(app, ui, "Disconnect", targets.has_links, ArrangeCommand::Disconnect(disconnect));
}

fn convert_menu(app: &mut FrankApp, ui: &mut egui::Ui, targets: &Targets) {
    let first = targets.unlocked.first().and_then(|id| app.doc.item(*id));
    let is_todo = first.is_some_and(|item| matches!(item.kind, ItemKind::Todo(_)));
    for target in targets.converts_to.clone() {
        if ui.button(convert_label(target, is_todo)).clicked() {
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

/// A button that emits `command` and closes the menu; greyed out unless `is_enabled`.
fn command_button(app: &mut FrankApp, ui: &mut egui::Ui, label: &str, is_enabled: bool, command: ArrangeCommand) {
    if ui.add_enabled(is_enabled, egui::Button::new(label)).clicked() {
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
}

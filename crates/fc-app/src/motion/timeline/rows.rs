//! The layer rows (MO8, MO9): the frame's layers nested as in Design, each a row with the switches (eye, solo,
//! lock), the label colour, the number, the name, the Mode column and the Matte, Parent & Link and Orient cells
//! (`switches.rs`, pen frame `Motion · MOA10 + MOA11`), and in the
//! time area a flat bar from its in point to its out point in the label colour (AGENTS.md, 2026-11-30). An open
//! layer shows its animated properties (or what P, S, R, T, A, U revealed) as rows with their keys.
//!
//! Gestures, each one command on release (`edit.rs`): drag the ruler to scrub; click a key to select it (Shift adds),
//! drag keys to move them on the frame grid; Alt+drag the first or last selected key to stretch the selection in
//! time around the other end (After Effects, MO10.5.1); right-click a key for its easing (pen X-07); double-click a
//! property row to add a key there; drag a bar to move the layer with its keys, its ends to trim it.

use super::super::edit::{self, KeyRef, LayerEnd};
use super::TimelineState;
use super::switches;
use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::theme;
use eframe::egui::{self, Align2, Color32, Rect, Sense, Stroke, Ui, Vec2, pos2, vec2};
use fc_core::motion::composition::{Composition, KeyValue, Property, TimeLayer};
use fc_core::motion::easing::Interpolation;
use fc_core::{Document, Id, ItemKind};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

pub const ROW_HEIGHT: f32 = 28.0;
/// Indent per nesting level in the name column (points).
const INDENT: f32 = 16.0;
/// Where the list's columns start (points from the list's left edge), as in the pen.
const EYE_X: f32 = 18.0;
const SOLO_X: f32 = 40.0;
const LOCK_X: f32 = 62.0;
const LABEL_X: f32 = 86.0;
const NUMBER_X: f32 = 108.0;
const NAME_X: f32 = 128.0;
const MODE_X: f32 = 320.0;
const MATTE_X: f32 = 400.0;
const PARENT_X: f32 = 496.0;
/// The Orient switch's centre (the switches column after Parent & Link).
const ORIENT_X: f32 = 618.0;
/// Half the side of a key's diamond, and how far from a bar's end a press trims instead of moving (points).
const KEY_HALF: f32 = 5.0;
const BAR_EDGE: f32 = 6.0;
/// Most nesting levels the rows show (deeper layers stay inside their parent's row).
const MAX_DEPTH: usize = 12;

/// Label colours of layers, by layer number (AE gives each layer one; the pen shows grey, blue, purple, green):
/// the chip in the list, the bar, and the bar of a selected layer.
// ponytail: the four first come from the pen (M-02); yellow and pink are the lead's picks on the same lightness.
// Labels can't be chosen yet (MO8.2 "Label" is P1).
const LABELS: [(Color32, Color32, Color32); 6] = [
    (Color32::from_rgb(0x6B, 0x6B, 0x6B), Color32::from_rgb(0xB3, 0xB3, 0xB3), Color32::from_rgb(0x9A, 0x9A, 0x9A)),
    (Color32::from_rgb(0x1F, 0x66, 0xC9), Color32::from_rgb(0xCD, 0xE4, 0xF8), Color32::from_rgb(0x7C, 0xC4, 0xF0)),
    (Color32::from_rgb(0x74, 0x40, 0xD0), Color32::from_rgb(0xE5, 0xD6, 0xFF), Color32::from_rgb(0xC9, 0xB0, 0xF7)),
    (Color32::from_rgb(0x18, 0x7A, 0x35), Color32::from_rgb(0xC8, 0xF0, 0xC8), Color32::from_rgb(0x96, 0xDE, 0x9C)),
    (Color32::from_rgb(0xA1, 0x62, 0x07), Color32::from_rgb(0xF6, 0xE7, 0xB0), Color32::from_rgb(0xEC, 0xCF, 0x6E)),
    (Color32::from_rgb(0xBE, 0x18, 0x5D), Color32::from_rgb(0xF9, 0xD3, 0xE3), Color32::from_rgb(0xF0, 0xA0, 0xC2)),
];

/// What the rows area draws: the list and the time area, or only the list (the graph editor takes the rest).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Both,
    ListOnly,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    Layer { node: Id, depth: usize, number: usize, has_children: bool },
    Property { node: Id, depth: usize, property: Property },
}

/// The rows, kept until the board, the composition or the open rows change.
#[derive(Default)]
pub struct RowCache {
    key: Option<u64>,
    pub rows: Vec<Row>,
}

/// A drag in the time area.
#[derive(Clone, Debug, PartialEq)]
pub enum TimeDrag {
    Scrub,
    Keys { delta_ms: f32 },
    /// Alt+drag of the selection's first or last key: the key grabbed at `grab_ms` follows the pointer and the
    /// other selected keys stretch with it, while the key at `anchor_ms` (the other end) stays put.
    ScaleKeys { anchor_ms: f32, grab_ms: f32, delta_ms: f32 },
    Bar { nodes: Vec<Id>, part: BarPart, delta_ms: f32 },
    /// The pick whip of `child`, dragged from `from` (screen) towards a row to link it to (MO8.10.1).
    PickWhip { child: Id, from: egui::Pos2 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarPart {
    Move,
    In,
    Out,
}

/// The strong label colour `index` (0 grey, 1 blue, 2 purple, 3 green, 4 yellow, 5 pink): a marker's flag.
pub fn label_strong(index: usize) -> Color32 {
    LABELS[index % LABELS.len()].0
}

/// The label colours of layer number `number`.
fn label(number: usize) -> (Color32, Color32, Color32) {
    LABELS[number.saturating_sub(1) % LABELS.len()]
}

fn row_key(app: &FrankApp, composition: &Composition) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    app.doc_revision.hash(&mut hasher);
    composition.frame.hash(&mut hasher);
    let mut expanded: Vec<&Id> = app.motion_ui.timeline.expanded.iter().collect();
    expanded.sort();
    expanded.hash(&mut hasher);
    let mut revealed: Vec<(&Id, &Vec<Property>)> = app.motion_ui.timeline.revealed.iter().collect();
    revealed.sort_by_key(|(id, _)| **id);
    revealed.hash(&mut hasher);
    for layer in &composition.layers {
        layer.node.hash(&mut hasher);
        for track in &layer.tracks {
            track.property.hash(&mut hasher);
        }
    }
    hasher.finish()
}

/// The rows of the open composition (rebuilt only when [`row_key`] changes).
pub fn current_rows(app: &mut FrankApp, composition: &Composition) -> Vec<Row> {
    let key = row_key(app, composition);
    if app.motion_ui.timeline.rows.key != Some(key) {
        let rows = build(&app.doc, composition, &app.motion_ui.timeline);
        app.motion_ui.timeline.rows = RowCache { key: Some(key), rows };
    }
    app.motion_ui.timeline.rows.rows.clone()
}

/// Every layer row under the frame, nested, with its property rows when open.
pub fn build(doc: &Document, composition: &Composition, timeline: &TimelineState) -> Vec<Row> {
    let mut children: HashMap<Id, Vec<Id>> = HashMap::new();
    // Front first, as Design's layers panel and After Effects list them.
    for item in doc.items.iter().rev() {
        if let Some(parent) = fc_core::design_tree::tree_parent(item) {
            children.entry(parent).or_default().push(item.id);
        }
    }
    let mut rows = Vec::new();
    let top = children.get(&composition.frame).cloned().unwrap_or_default();
    for (index, node) in top.into_iter().enumerate() {
        push_layer(&mut rows, &children, composition, timeline, node, 0, index + 1);
    }
    rows
}

fn push_layer(
    rows: &mut Vec<Row>,
    children: &HashMap<Id, Vec<Id>>,
    composition: &Composition,
    timeline: &TimelineState,
    node: Id,
    depth: usize,
    number: usize,
) {
    let inside = children.get(&node).cloned().unwrap_or_default();
    rows.push(Row::Layer { node, depth, number, has_children: !inside.is_empty() });
    let is_open = timeline.expanded.contains(&node);
    let properties = match timeline.revealed.get(&node) {
        Some(revealed) => revealed.clone(),
        None if is_open => animated_properties(composition.layer(node)),
        None => Vec::new(),
    };
    for property in properties {
        rows.push(Row::Property { node, depth, property });
    }
    if is_open && depth < MAX_DEPTH {
        for child in inside {
            push_layer(rows, children, composition, timeline, child, depth + 1, number);
        }
    }
}

/// A layer's animated properties, in the panel's order.
pub fn animated_properties(layer: Option<&TimeLayer>) -> Vec<Property> {
    let Some(layer) = layer else { return Vec::new() };
    Property::ALL.into_iter().filter(|property| layer.track(*property).is_some_and(|track| !track.keys.is_empty())).collect()
}

/// The header: the time code over the list's column names, and the ruler over the time area.
pub fn header(app: &mut FrankApp, ui: &mut Ui, rect: Rect, composition: &Composition) {
    let painter = ui.painter();
    let code = super::super::bars::timecode(app.motion_ui.playhead_ms, composition.fps);
    painter.text(pos2(rect.left() + 12.0, rect.center().y), Align2::LEFT_CENTER, code, theme::mono(theme::UI_MD), theme::accent_text());
    let names = [(NAME_X, "Source name"), (MODE_X, "Mode"), (MATTE_X, "Matte"), (PARENT_X, "Parent & Link")];
    for (x, name) in names {
        painter.text(pos2(rect.left() + x, rect.center().y), Align2::LEFT_CENTER, name, theme::regular(theme::UI_XS), theme::text_secondary());
    }
    let orient = Rect::from_center_size(pos2(rect.left() + ORIENT_X, rect.center().y), Vec2::splat(12.0));
    icons::paint(painter, orient, Icon::Compass, theme::icon_secondary());
    painter.text(pos2(rect.left() + NUMBER_X, rect.center().y), Align2::LEFT_CENTER, "#", theme::regular(theme::UI_XS), theme::text_secondary());
    let ruler = Rect::from_min_max(pos2(rect.left() + super::LIST_WIDTH, rect.top()), rect.max);
    paint_ruler(app, ui, ruler, composition);
}

fn paint_ruler(app: &mut FrankApp, ui: &mut Ui, ruler: Rect, composition: &Composition) {
    let response = ui.interact(ruler, ui.scope_id().with("motion-ruler"), Sense::click_and_drag());
    let timeline = &app.motion_ui.timeline;
    let painter = ui.painter().with_clip_rect(ruler);
    let step_ms = tick_step(timeline.px_per_ms);
    let first = (timeline.scroll_ms / step_ms).floor().max(0.0) as u32;
    let last = ((timeline.time_at(ruler.right())) / step_ms).ceil() as u32;
    for index in first..=last {
        let time_ms = index as f32 * step_ms;
        if time_ms > composition.duration_ms + 0.5 {
            break;
        }
        let x = timeline.x_of(time_ms);
        let is_major = index % 2 == 0;
        let top = if is_major { ruler.bottom() - 10.0 } else { ruler.bottom() - 5.0 };
        painter.vline(x, top..=ruler.bottom(), Stroke::new(1.0, theme::border_strong()));
        if is_major {
            let text = format!("{}s", trim_seconds(time_ms / 1_000.0));
            painter.text(pos2(x + 3.0, ruler.top() + 9.0), Align2::LEFT_CENTER, text, theme::regular(theme::UI_XS), theme::text_secondary());
        }
    }
    let end_x = timeline.x_of(composition.duration_ms);
    painter.rect_filled(Rect::from_min_max(pos2(end_x, ruler.top()), ruler.max), 0.0, theme::palette().bg_hover);
    if response.drag_started() || response.clicked() {
        app.motion_ui.timeline.drag = Some(TimeDrag::Scrub);
    }
    if app.motion_ui.timeline.drag == Some(TimeDrag::Scrub)
        && let Some(pointer) = response.interact_pointer_pos()
    {
        let time_ms = app.motion_ui.timeline.time_at(pointer.x);
        super::super::seek(app, composition.snap(time_ms));
    }
    if response.drag_stopped() || response.clicked() {
        app.motion_ui.timeline.drag = None;
    }
    super::markers::ruler_menu(app, &response);
    super::markers::ruler(app, ui, ruler, composition);
}

/// Ruler ticks: a step that leaves room for a label every other tick.
fn tick_step(px_per_ms: f32) -> f32 {
    const STEPS: [f32; 10] = [10.0, 20.0, 50.0, 100.0, 125.0, 250.0, 500.0, 1_000.0, 2_000.0, 5_000.0];
    const MIN_GAP: f32 = 36.0;
    STEPS.into_iter().find(|step| step * px_per_ms >= MIN_GAP).unwrap_or(10_000.0)
}

fn trim_seconds(seconds: f32) -> String {
    let text = format!("{seconds:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// The playhead across the ruler and the rows (MO7.3).
pub fn playhead(app: &FrankApp, ui: &Ui, composition: &Composition, area: Rect) {
    let _ = composition;
    let x = app.motion_ui.timeline.x_of(app.motion_ui.playhead_ms);
    if x < area.left() || x > area.right() {
        return;
    }
    let painter = ui.painter().with_clip_rect(area);
    painter.vline(x, area.y_range(), Stroke::new(1.0, theme::accent()));
    let handle = Rect::from_center_size(pos2(x, area.top() + 6.0), vec2(10.0, 12.0));
    painter.rect_filled(handle, 2.0, theme::accent());
}

/// The rows in a virtualised scroll area: each row spans the list and the time area, so both scroll together.
pub fn rows(app: &mut FrankApp, ui: &mut Ui, rect: Rect, composition: &Composition, part: Part) {
    let rows = current_rows(app, composition);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    child.spacing_mut().item_spacing = Vec2::ZERO;
    if rows.is_empty() {
        child.painter().text(rect.center(), Align2::CENTER_CENTER, "This frame has no layers", theme::regular(theme::UI_SM), theme::text_secondary());
        return;
    }
    let mut events = Vec::new();
    egui::ScrollArea::vertical().id_salt("motion-rows").auto_shrink([false, false]).show_rows(
        &mut child,
        ROW_HEIGHT,
        rows.len(),
        |ui, range| {
            for row in &rows[range] {
                let (row_rect, _) = ui.allocate_exact_size(vec2(rect.width(), ROW_HEIGHT), Sense::hover());
                paint_row(app, ui, row, row_rect, composition, part, &mut events);
            }
        },
    );
    finish_drag(app, ui, composition, &events);
    for event in events {
        apply(app, ui, composition, event);
    }
    easing_popup(app, ui);
}

/// What a row asked for this frame, applied after every row is drawn.
enum RowEvent {
    SelectLayer { node: Id, is_adding: bool },
    ToggleOpen(Id),
    ToggleHidden(Id),
    ToggleSolo(Id),
    ToggleLock(Id),
    ToggleKey { node: Id, property: Property },
    SelectKey { key: KeyRef, is_adding: bool },
    ClearKeys,
    AddKeyAt { node: Id, property: Property, time_ms: f32 },
    /// A drag starts on the key at `grab`; `wants_scale` when Alt was held (stretch instead of move).
    BeginKeyDrag { grab: KeyRef, wants_scale: bool },
    BeginBarDrag { node: Id, part: BarPart },
    /// A layer management action: rename, duplicate, lock, stacking order, delete, remove animation (MO8.11, MO9.5).
    Action(super::super::layer_edit::RowAction),
    /// Open the composition a nested layer plays (its main's, by `Composition::id`), in a tab.
    OpenComposition(Id),
    Stagger,
    /// The layer menu's "Precompose…" on `node` (with the other selected layers).
    Precompose(Id),
    /// A right-click on a key: the easing menu at `at` for `keys` (pen X-07).
    EasingMenu { keys: Vec<KeyRef>, at: egui::Pos2 },
    /// A layer marker's gesture (`markers.rs`).
    Marker(super::markers::MarkerEvent),
    /// A Matte, Parent & Link or Orient cell (`switches.rs`).
    Cell(switches::CellEvent),
    /// The pick whip being dragged is over layer `node`'s row this frame.
    WhipOver(Id),
    /// The pick whip is over a row the core refuses as its parent, for `reason`.
    WhipRefused { reason: String },
}

fn paint_row(app: &FrankApp, ui: &mut Ui, row: &Row, rect: Rect, composition: &Composition, part: Part, events: &mut Vec<RowEvent>) {
    let list = Rect::from_min_max(rect.min, pos2(rect.left() + super::LIST_WIDTH, rect.bottom()));
    let time = Rect::from_min_max(pos2(list.right(), rect.top()), rect.max);
    let node = match row {
        Row::Layer { node, .. } | Row::Property { node, .. } => *node,
    };
    let is_selected = app.sel.items.contains(&node);
    let painter = ui.painter();
    if is_selected && matches!(row, Row::Layer { .. }) {
        painter.rect_filled(list, 0.0, theme::accent_subtle());
    }
    painter.hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, theme::border_subtle()));
    match row {
        Row::Layer { node, depth, number, has_children } => {
            layer_list(app, ui, list, *node, *depth, *number, *has_children, events);
            if part == Part::Both {
                layer_time(app, ui, time, composition, *node, *number, events);
            }
        }
        Row::Property { node, depth, property } => {
            property_list(app, ui, list, composition, *node, *depth, *property, events);
            if part == Part::Both {
                property_time(app, ui, time, composition, *node, *property, events);
            }
        }
    }
}

#[expect(clippy::too_many_arguments, reason = "one row's cells; a struct would only rename the same values")]
fn layer_list(app: &FrankApp, ui: &mut Ui, list: Rect, node: Id, depth: usize, number: usize, has_children: bool, events: &mut Vec<RowEvent>) {
    let Some(item) = app.doc.item(node) else { return };
    let center_y = list.center().y;
    let switch = |ui: &mut Ui, x: f32, icon: Icon, is_on: bool, tooltip: &str, salt: &str| {
        let rect = Rect::from_center_size(pos2(list.left() + x, center_y), Vec2::splat(18.0));
        let response = ui.interact(rect, ui.scope_id().with((salt, node)), Sense::click()).on_hover_text(tooltip);
        let color = if is_on { theme::icon_default() } else { theme::icon_disabled() };
        icons::paint(ui.painter(), rect.shrink(1.0), icon, color);
        response.clicked()
    };
    let eye_icon = if item.is_hidden { Icon::EyeSlash } else { Icon::Eye };
    if switch(ui, EYE_X, eye_icon, !item.is_hidden, "Show or hide the layer (hidden layers don't render)", "eye") {
        events.push(RowEvent::ToggleHidden(node));
    }
    let is_solo = app.motion_ui.timeline.solo.contains(&node);
    if switch(ui, SOLO_X, Icon::Headphones, is_solo, "Solo: show only the soloed layers in the viewer", "solo") {
        events.push(RowEvent::ToggleSolo(node));
    }
    if switch(ui, LOCK_X, Icon::Lock, item.is_locked, "Lock the layer", "lock") {
        events.push(RowEvent::ToggleLock(node));
    }
    let painter = ui.painter();
    if depth == 0 {
        let (chip, _, _) = label(number);
        painter.rect_filled(Rect::from_center_size(pos2(list.left() + LABEL_X, center_y), Vec2::splat(10.0)), 2.0, chip);
        painter.text(pos2(list.left() + NUMBER_X, center_y), Align2::LEFT_CENTER, number.to_string(), theme::regular(theme::UI_SM), theme::text_secondary());
    }
    let indent = NAME_X + depth as f32 * INDENT;
    if has_children || super::super::composition(app).and_then(|composition| composition.layer(node)).is_some() {
        let caret_rect = Rect::from_center_size(pos2(list.left() + indent - 10.0, center_y), Vec2::splat(14.0));
        let is_open = app.motion_ui.timeline.expanded.contains(&node);
        let caret = ui.interact(caret_rect, ui.scope_id().with(("open", node)), Sense::click());
        icons::paint(ui.painter(), caret_rect, if is_open { Icon::CaretDown } else { Icon::CaretRight }, theme::icon_secondary());
        if caret.clicked() {
            events.push(RowEvent::ToggleOpen(node));
        }
    }
    let name_rect = Rect::from_min_max(pos2(list.left() + indent, list.top()), pos2(list.left() + MODE_X - 8.0, list.bottom()));
    let name_response = ui.interact(name_rect, ui.scope_id().with(("name", node)), Sense::click());
    let icon = match item.kind {
        ItemKind::Frame(_) => Icon::FrameCorners,
        ItemKind::Text { .. } => Icon::TextT,
        ItemKind::Ellipse => Icon::Circle,
        ItemKind::Icon(_) => Icon::Star,
        ItemKind::Media { .. } => Icon::Image,
        _ => Icon::Square,
    };
    icons::paint(ui.painter(), Rect::from_center_size(pos2(name_rect.left() + 7.0, center_y), Vec2::splat(14.0)), icon, theme::icon_secondary());
    if super::super::layer_edit::is_renaming(app, node) {
        let field = Rect::from_min_max(pos2(name_rect.left() + 20.0, list.top() + 2.0), pos2(name_rect.right(), list.bottom() - 2.0));
        let mut actions = Vec::new();
        super::super::layer_edit::rename_field(app, ui, field, &mut actions);
        events.extend(actions.into_iter().map(RowEvent::Action));
    } else {
        ui.painter().with_clip_rect(name_rect).text(pos2(name_rect.left() + 20.0, center_y), Align2::LEFT_CENTER, &item.name, theme::regular(theme::UI_SM), theme::text_primary());
    }
    let painter = ui.painter();
    if let Some(composition) = super::super::composition(app)
        && let Some(inherited) = super::super::component::inherited(&app.doc, composition, node)
    {
        let mark = pos2(list.left() + MODE_X - 18.0, center_y);
        super::super::component::paint_mark(ui, mark, &inherited.animation.name, node);
    }
    let mode = item.paint.as_ref().map_or("normal", |paint| paint.blend.css_name());
    painter.text(pos2(list.left() + MODE_X, center_y), Align2::LEFT_CENTER, capitalised(mode), theme::regular(theme::UI_SM), theme::text_primary());
    if let Some(composition) = super::super::composition(app) {
        let cells = [
            switches::matte_cell(app, ui, composition, node, list.left() + MATTE_X, center_y),
            switches::parent_cell(app, ui, composition, node, list.left() + PARENT_X, center_y),
            switches::orient_switch(ui, composition, node, pos2(list.left() + ORIENT_X, center_y)).into_iter().collect(),
        ];
        events.extend(cells.into_iter().flatten().map(RowEvent::Cell));
        paint_whip_target(app, ui, list, node, events);
    }
    if name_response.clicked() {
        let is_adding = ui.input(|input| input.modifiers.shift || input.modifiers.command);
        events.push(RowEvent::SelectLayer { node, is_adding });
    }
    // A nested composition (an instance that plays its main's) opens with a double-click, as a precomp in After
    // Effects; other layers open their rows.
    let nested = super::super::composition(app)
        .and_then(|composition| super::super::component::inherited(&app.doc, composition, node))
        .map(|inherited| inherited.animation.id());
    if name_response.double_clicked() {
        events.push(nested.map_or(RowEvent::ToggleOpen(node), RowEvent::OpenComposition));
    }
    name_response.context_menu(|ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let open_row = |ui: &mut Ui| {
            crate::widgets::menu_row(ui, crate::widgets::MenuRowKind::Default, None, "Open composition", "")
        };
        if let Some(main) = nested
            && open_row(ui).clicked()
        {
            events.push(RowEvent::OpenComposition(main));
            ui.close();
        }
        if crate::widgets::menu_row(ui, crate::widgets::MenuRowKind::Default, None, "Precompose…", "Ctrl+Shift+C").clicked() {
            events.push(RowEvent::Precompose(node));
            ui.close();
        }
        if crate::widgets::menu_row(ui, crate::widgets::MenuRowKind::Default, None, "Add layer marker", "*").clicked() {
            events.push(RowEvent::Marker(super::markers::MarkerEvent::AddOnLayer(node)));
            ui.close();
        }
        if crate::widgets::menu_row(ui, crate::widgets::MenuRowKind::Default, None, "Stagger selected layers", "").clicked() {
            events.push(RowEvent::Stagger);
            ui.close();
        }
        let mut actions = Vec::new();
        if crate::widgets::menu_row(ui, crate::widgets::MenuRowKind::Danger, None, "Remove animation", "").clicked() {
            actions.push(super::super::layer_edit::RowAction::RemoveAnimation { node, property: None });
            ui.close();
        }
        crate::widgets::menu_separator(ui);
        super::super::layer_edit::menu_rows(ui, node, item.is_locked, &mut actions);
        events.extend(actions.into_iter().map(RowEvent::Action));
    });
}

/// While a pick whip is dragged: the row under the pointer is its target (an accent outline, or nothing when the
/// core would refuse the link, whose reason a drop shows), and the whip's line follows the pointer.
fn paint_whip_target(app: &FrankApp, ui: &Ui, list: Rect, node: Id, events: &mut Vec<RowEvent>) {
    let Some(TimeDrag::PickWhip { child, .. }) = &app.motion_ui.timeline.drag else { return };
    let Some(pointer) = ui.ctx().pointer_latest_pos() else { return };
    if !list.contains(pointer) || *child == node {
        return;
    }
    let Some(composition) = super::super::composition(app) else { return };
    if let Some(refusal) = switches::parent_refusal(app, composition, *child, node) {
        events.push(RowEvent::WhipRefused { reason: refusal.sentence });
        return;
    }
    let outline = list.shrink(1.0);
    ui.painter().rect_stroke(outline, 0.0, Stroke::new(1.5, theme::accent()), egui::StrokeKind::Inside);
    events.push(RowEvent::WhipOver(node));
}

fn capitalised(text: &str) -> String {
    let mut characters = text.chars();
    match characters.next() {
        Some(first) => first.to_uppercase().chain(characters).collect(),
        None => String::new(),
    }
}

/// Where a layer's bar starts and ends: its in and out points, else the composition's start and end (AE).
pub fn bar_span(layer: Option<&TimeLayer>, duration_ms: f32) -> (f32, f32) {
    let start = layer.and_then(|layer| layer.in_ms).unwrap_or(0.0);
    let end = layer.and_then(|layer| layer.out_ms).unwrap_or(duration_ms);
    (start, end)
}

fn layer_time(app: &FrankApp, ui: &mut Ui, time: Rect, composition: &Composition, node: Id, number: usize, events: &mut Vec<RowEvent>) {
    let timeline = &app.motion_ui.timeline;
    let layer = composition.layer(node);
    let (mut start, mut end) = bar_span(layer, composition.duration_ms);
    if let Some(TimeDrag::Bar { nodes, part, delta_ms }) = &timeline.drag
        && nodes.contains(&node)
    {
        let delta = snap_delta(composition, *delta_ms);
        match part {
            BarPart::Move => {
                start += delta;
                end += delta;
            }
            BarPart::In => start = (start + delta).min(end),
            BarPart::Out => end = (end + delta).max(start),
        }
    }
    let bar = Rect::from_min_max(pos2(timeline.x_of(start), time.top() + 1.0), pos2(timeline.x_of(end), time.bottom() - 1.0));
    let (_, fill, selected_fill) = label(number.max(1));
    let is_selected = app.sel.items.contains(&node);
    let painter = ui.painter().with_clip_rect(time);
    painter.rect_filled(bar, 0.0, if is_selected { selected_fill } else { fill });
    // A closed layer shows all its keys on its bar (MO9.3.1).
    if let Some(layer) = layer.filter(|_| !timeline.expanded.contains(&node) && !timeline.revealed.contains_key(&node)) {
        for track in &layer.tracks {
            for key in &track.keys {
                let x = timeline.x_of(key.time_ms + layer.offset_ms);
                paint_key_shape(&painter, pos2(x, time.center().y), KEY_HALF * 0.7, key_shape(key), theme::text_primary());
            }
        }
    }
    if let Some(inherited) = super::super::component::inherited(&app.doc, composition, node) {
        super::super::component::paint_strip(app, ui, time, &inherited);
    }
    let mut marker_events = Vec::new();
    super::markers::layer(app, ui, time, composition, node, &mut marker_events);
    events.extend(marker_events.into_iter().map(RowEvent::Marker));
    let response = ui.interact(bar.intersect(time), ui.scope_id().with(("bar", node)), Sense::click_and_drag());
    let hover = response.hover_pos();
    let edge = hover.map(|pointer| {
        if (pointer.x - bar.left()).abs() <= BAR_EDGE {
            BarPart::In
        } else if (pointer.x - bar.right()).abs() <= BAR_EDGE {
            BarPart::Out
        } else {
            BarPart::Move
        }
    });
    if matches!(edge, Some(BarPart::In | BarPart::Out)) {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }
    if response.clicked() {
        let is_adding = ui.input(|input| input.modifiers.shift || input.modifiers.command);
        events.push(RowEvent::SelectLayer { node, is_adding });
    }
    if response.drag_started() {
        events.push(RowEvent::BeginBarDrag { node, part: edge.unwrap_or(BarPart::Move) });
    }
}

#[expect(clippy::too_many_arguments, reason = "one row's cells; a struct would only rename the same values")]
fn property_list(app: &FrankApp, ui: &mut Ui, list: Rect, composition: &Composition, node: Id, depth: usize, property: Property, events: &mut Vec<RowEvent>) {
    let center_y = list.center().y;
    let time_ms = app.motion_ui.playhead_ms;
    let state = super::super::properties::diamond_state(composition, node, property, time_ms);
    let diamond_rect = Rect::from_center_size(pos2(list.left() + SOLO_X + 6.0, center_y), Vec2::splat(18.0));
    let response = ui.interact(diamond_rect, ui.scope_id().with(("row-diamond", node, property)), Sense::click());
    super::super::properties::paint_diamond(ui.painter(), diamond_rect.shrink(4.0), state, response.hovered());
    if response.on_hover_text("Add or remove the key at the playhead").clicked() {
        events.push(RowEvent::ToggleKey { node, property });
    }
    let x = list.left() + NAME_X + depth as f32 * INDENT + 20.0;
    let name_rect = Rect::from_min_max(pos2(x, list.top()), pos2(x + 72.0, list.bottom()));
    ui.interact(name_rect, ui.scope_id().with(("row-name", node, property)), Sense::click()).context_menu(|ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let mut actions = Vec::new();
        super::super::layer_edit::property_menu_rows(ui, node, property, &mut actions);
        events.extend(actions.into_iter().map(RowEvent::Action));
    });
    let painter = ui.painter();
    painter.text(pos2(x, center_y), Align2::LEFT_CENTER, label_of(property), theme::regular(theme::UI_SM), theme::text_primary());
    let value = edit::current_value(app, composition, node, property, time_ms);
    let text = match value {
        KeyValue::Number(number) => value_text(property, number),
        KeyValue::Color(color) => fc_core::design_tree::hex(color),
    };
    painter.text(pos2(x + 72.0, center_y), Align2::LEFT_CENTER, text, theme::regular(theme::UI_SM), theme::accent_text());
}

/// A property's name in the rows (After Effects' words).
pub fn label_of(property: Property) -> &'static str {
    match property {
        Property::X => "Position X",
        Property::Y => "Position Y",
        Property::Scale => "Scale",
        Property::Rotation => "Rotation",
        Property::Opacity => "Opacity",
        Property::Width => "Width",
        Property::Height => "Height",
        Property::Radius => "Radius",
        Property::Fill => "Fill",
        Property::Blur => "Blur",
    }
}

/// A key's relative value as the rows show it: an offset in pixels or degrees, scale and opacity in per cent.
fn value_text(property: Property, number: f32) -> String {
    match property {
        Property::Scale | Property::Opacity => format!("{:.0} %", number * 100.0),
        Property::Rotation => format!("{number:+.1}°"),
        Property::X | Property::Y | Property::Width | Property::Height | Property::Radius | Property::Blur => {
            format!("{number:+.1}")
        }
        Property::Fill => String::new(),
    }
}

/// How a key looks: a square holds, a circle eases (bezier or spring), a diamond is linear (pen U85jN).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeyShape {
    Linear,
    Eased,
    Hold,
}

fn key_shape(key: &fc_core::motion::composition::Key) -> KeyShape {
    if key.ease_out == Interpolation::Hold {
        return KeyShape::Hold;
    }
    let is_curve = |side: Interpolation| matches!(side, Interpolation::Bezier(_) | Interpolation::Spring(_));
    let is_eased = is_curve(key.ease_in) || is_curve(key.ease_out);
    if is_eased { KeyShape::Eased } else { KeyShape::Linear }
}

fn paint_key_shape(painter: &egui::Painter, center: egui::Pos2, half: f32, shape: KeyShape, color: Color32) {
    match shape {
        KeyShape::Hold => {
            painter.rect_filled(Rect::from_center_size(center, Vec2::splat(half * 1.6)), 1.0, color);
        }
        KeyShape::Eased => {
            painter.circle_filled(center, half * 0.9, color);
        }
        KeyShape::Linear => {
            let points = vec![center + vec2(0.0, -half), center + vec2(half, 0.0), center + vec2(0.0, half), center + vec2(-half, 0.0)];
            painter.add(egui::Shape::convex_polygon(points, color, Stroke::NONE));
        }
    }
}

fn property_time(app: &FrankApp, ui: &mut Ui, time: Rect, composition: &Composition, node: Id, property: Property, events: &mut Vec<RowEvent>) {
    let timeline = &app.motion_ui.timeline;
    let background = ui.interact(time, ui.scope_id().with(("track", node, property)), Sense::click());
    if background.double_clicked()
        && let Some(pointer) = background.interact_pointer_pos()
    {
        events.push(RowEvent::AddKeyAt { node, property, time_ms: composition.snap(timeline.time_at(pointer.x)) });
    } else if background.clicked() {
        events.push(RowEvent::ClearKeys);
    }
    let Some(layer) = composition.layer(node) else { return };
    let Some(track) = layer.track(property) else { return };
    let shown_at = |time_ms: f32| match &timeline.drag {
        Some(TimeDrag::Keys { delta_ms }) => time_ms + snap_delta(composition, *delta_ms),
        Some(TimeDrag::ScaleKeys { anchor_ms, grab_ms, delta_ms }) => {
            let factor = edit::scale_factor(composition, *anchor_ms, *grab_ms, *delta_ms);
            anchor_ms + (time_ms - anchor_ms) * factor
        }
        _ => time_ms,
    };
    let painter = ui.painter().with_clip_rect(time);
    for key in &track.keys {
        let key_ref = KeyRef { node, property, time_ms: key.time_ms + layer.offset_ms };
        let is_selected = timeline.selected_keys.iter().any(|selected| same_key(selected, &key_ref));
        let shown_ms = if is_selected { shown_at(key_ref.time_ms) } else { key_ref.time_ms };
        let center = pos2(timeline.x_of(shown_ms), time.center().y);
        let color = if is_selected { theme::accent() } else { theme::text_primary() };
        paint_key_shape(&painter, center, KEY_HALF, key_shape(key), color);
        let hit = Rect::from_center_size(center, Vec2::splat(KEY_HALF * 2.8));
        let salt = ("key", node, property, (key.time_ms * 100.0).round() as i64);
        let response = ui.interact(hit.intersect(time), ui.scope_id().with(salt), Sense::click_and_drag());
        if response.clicked() || (response.drag_started() && !is_selected) {
            let is_adding = ui.input(|input| input.modifiers.shift || input.modifiers.command);
            events.push(RowEvent::SelectKey { key: key_ref, is_adding });
        }
        if response.drag_started() {
            let wants_scale = ui.input(|input| input.modifiers.alt);
            events.push(RowEvent::BeginKeyDrag { grab: key_ref, wants_scale });
        }
        if response.secondary_clicked() {
            let keys = if is_selected { timeline.selected_keys.clone() } else { vec![key_ref] };
            let at = response.interact_pointer_pos().unwrap_or(center);
            events.push(RowEvent::EasingMenu { keys, at });
        }
    }
}

pub fn same_key(a: &KeyRef, b: &KeyRef) -> bool {
    a.node == b.node && a.property == b.property && (a.time_ms - b.time_ms).abs() < 0.5
}

fn snap_delta(composition: &Composition, delta_ms: f32) -> f32 {
    edit::whole_frames(composition, delta_ms)
}

/// Follows a key or bar drag in progress and ends it with its command on release.
fn finish_drag(app: &mut FrankApp, ui: &Ui, composition: &Composition, events: &[RowEvent]) {
    let (delta_x, is_down) = ui.input(|input| (input.pointer.delta().x, input.pointer.primary_down()));
    if let Some(TimeDrag::PickWhip { from, .. }) = &app.motion_ui.timeline.drag
        && let Some(pointer) = ui.ctx().pointer_latest_pos()
    {
        let line = Stroke::new(1.5, theme::accent());
        let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("motion-pick-whip"));
        ui.ctx().layer_painter(layer).line_segment([*from, pointer], line);
    }
    let px_per_ms = app.motion_ui.timeline.px_per_ms.max(f32::EPSILON);
    match &mut app.motion_ui.timeline.drag {
        Some(
            TimeDrag::Keys { delta_ms } | TimeDrag::ScaleKeys { delta_ms, .. } | TimeDrag::Bar { delta_ms, .. },
        ) if is_down => *delta_ms += delta_x / px_per_ms,
        _ => {}
    }
    if is_down {
        return;
    }
    let Some(drag) = app.motion_ui.timeline.drag.take() else { return };
    match drag {
        TimeDrag::Keys { delta_ms } => {
            let keys = app.motion_ui.timeline.selected_keys.clone();
            let moved = edit::move_keys(app, &keys, delta_ms);
            app.motion_ui.timeline.selected_keys = moved;
        }
        TimeDrag::ScaleKeys { anchor_ms, grab_ms, delta_ms } => {
            let keys = app.motion_ui.timeline.selected_keys.clone();
            let factor = edit::scale_factor(composition, anchor_ms, grab_ms, delta_ms);
            let scaled = edit::scale_keys(app, &keys, anchor_ms, factor);
            app.motion_ui.timeline.selected_keys = scaled;
        }
        TimeDrag::Bar { nodes, part, delta_ms } => {
            let delta = snap_delta(composition, delta_ms);
            if delta == 0.0 {
                return;
            }
            match part {
                BarPart::Move => shift_bars(app, composition, &nodes, delta),
                BarPart::In | BarPart::Out => {
                    for node in nodes {
                        let (start, end) = bar_span(composition.layer(node), composition.duration_ms);
                        let (end_kind, time_ms) = if part == BarPart::In {
                            (LayerEnd::In, (start + delta).min(end))
                        } else {
                            (LayerEnd::Out, (end + delta).max(start))
                        };
                        edit::trim_layers(app, &[node], end_kind, Some(time_ms));
                    }
                }
            }
        }
        TimeDrag::PickWhip { child, .. } => {
            let target = events.iter().rev().find_map(|event| match event {
                RowEvent::WhipOver(node) => Some(*node),
                _ => None,
            });
            if let Some(parent) = target {
                edit::update_layers(app, &[child], edit::LayerSwitch::Parent(Some(parent)));
                return;
            }
            // A drop on a refused row sends nothing; the properties panel says why.
            let refusal = events.iter().rev().find_map(|event| match event {
                RowEvent::WhipRefused { reason } => Some(reason.clone()),
                _ => None,
            });
            if let Some(reason) = refusal {
                app.motion_ui.timeline.whip_refusal = Some((child, reason));
            }
        }
        TimeDrag::Scrub => {}
    }
}

/// What an Alt+drag of `grab` stretches around: the other end of the selection when `grab` is its first or last
/// key and the selection spans some time; `None` (a plain move) otherwise, as in After Effects.
pub fn scale_anchor(selected: &[KeyRef], grab: &KeyRef) -> Option<f32> {
    let first_ms = selected.iter().map(|key| key.time_ms).fold(f32::INFINITY, f32::min);
    let last_ms = selected.iter().map(|key| key.time_ms).fold(f32::NEG_INFINITY, f32::max);
    if selected.len() < 2 || last_ms - first_ms < fc_core::motion::composition::SAME_INSTANT_MS {
        return None;
    }
    if (grab.time_ms - last_ms).abs() < 0.5 {
        Some(first_ms)
    } else if (grab.time_ms - first_ms).abs() < 0.5 {
        Some(last_ms)
    } else {
        None
    }
}

/// Moves bars: their keys move with them, and a layer without in and out points gets them where its bar was, so
/// the bar moves on screen too.
fn shift_bars(app: &mut FrankApp, composition: &Composition, nodes: &[Id], delta: f32) {
    use fc_core::motion::apply::LayerTimingUpdate;
    use fc_core::motion::MotionOp;
    let ops = nodes
        .iter()
        .map(|node| {
            let layer = composition.layer(*node);
            let (start, end) = bar_span(layer, composition.duration_ms);
            // An instance that plays its main's animation moves only that animation: trimming it in or out
            // would hide the instance before its animation starts.
            let plays_main = super::super::component::inherited(&app.doc, composition, *node).is_some();
            let keeps_in = plays_main || layer.is_some_and(|layer| layer.in_ms.is_some());
            let keeps_out = plays_main || layer.is_some_and(|layer| layer.out_ms.is_some());
            MotionOp::LayerTimingUpdate(LayerTimingUpdate {
                composition: Some(fc_core::design_tree::NodeRef::Id(composition.id())),
                nodes: vec![fc_core::design_tree::NodeRef::Id(*node)],
                shift_ms: Some(delta),
                in_ms: if keeps_in { None } else { Some(Some(start + delta)) },
                out_ms: if keeps_out { None } else { Some(Some(end + delta)) },
                ..Default::default()
            })
        })
        .collect();
    edit::run(app, ops);
}

fn apply(app: &mut FrankApp, ui: &Ui, composition: &Composition, event: RowEvent) {
    let board = app.current;
    match event {
        RowEvent::SelectLayer { node, is_adding } => {
            if is_adding {
                if let Some(position) = app.sel.items.iter().position(|id| *id == node) {
                    app.sel.items.remove(position);
                } else {
                    app.sel.items.push(node);
                }
            } else {
                app.sel.set(node);
            }
        }
        RowEvent::ToggleOpen(node) => {
            let timeline = &mut app.motion_ui.timeline;
            if !timeline.expanded.remove(&node) {
                timeline.expanded.insert(node);
            }
            timeline.revealed.remove(&node);
        }
        RowEvent::ToggleHidden(node) => {
            let is_hidden = app.doc.item(node).is_some_and(|item| !item.is_hidden);
            let hide = fc_core::layers::LayerHide { board, items: vec![node], is_hidden };
            crate::canvas::emit(app, fc_core::Command::Layer(fc_core::layers::LayerCommand::Hide(hide)));
        }
        RowEvent::ToggleSolo(node) => {
            let solo = &mut app.motion_ui.timeline.solo;
            if !solo.remove(&node) {
                solo.insert(node);
            }
        }
        RowEvent::ToggleLock(node) => {
            let is_locked = app.doc.item(node).is_some_and(|item| !item.is_locked);
            let lock = fc_core::items::ItemsLock { board, items: vec![node], is_locked };
            crate::canvas::emit(app, fc_core::Command::Items(fc_core::items::ItemsCommand::Lock(lock)));
        }
        RowEvent::ToggleKey { node, property } => edit::toggle_key(app, node, property),
        RowEvent::SelectKey { key, is_adding } => {
            let selected = &mut app.motion_ui.timeline.selected_keys;
            if is_adding {
                if let Some(position) = selected.iter().position(|other| same_key(other, &key)) {
                    selected.remove(position);
                } else {
                    selected.push(key);
                }
            } else {
                *selected = vec![key];
            }
            if !app.sel.items.contains(&key.node) {
                app.sel.set(key.node);
            }
        }
        RowEvent::ClearKeys => app.motion_ui.timeline.selected_keys.clear(),
        RowEvent::AddKeyAt { node, property, time_ms } => {
            super::super::seek(app, time_ms);
            if !edit::has_key_at(composition, node, property, time_ms) {
                edit::toggle_key(app, node, property);
            }
        }
        RowEvent::BeginKeyDrag { grab, wants_scale } => {
            let timeline = &mut app.motion_ui.timeline;
            let anchor_ms = if wants_scale { scale_anchor(&timeline.selected_keys, &grab) } else { None };
            timeline.drag = Some(match anchor_ms {
                Some(anchor_ms) => TimeDrag::ScaleKeys { anchor_ms, grab_ms: grab.time_ms, delta_ms: 0.0 },
                None => TimeDrag::Keys { delta_ms: 0.0 },
            });
        }
        RowEvent::BeginBarDrag { node, part } => {
            if !app.sel.items.contains(&node) {
                app.sel.set(node);
            }
            let nodes = if part == BarPart::Move { edit::selected_nodes(app) } else { vec![node] };
            let nodes = if nodes.is_empty() { vec![node] } else { nodes };
            app.motion_ui.timeline.drag = Some(TimeDrag::Bar { nodes, part, delta_ms: 0.0 });
        }
        RowEvent::OpenComposition(composition) => super::super::open_tab(app, composition),
        RowEvent::Action(action) => super::super::layer_edit::run(app, action),
        RowEvent::Stagger => super::super::style_menu::open_stagger(app),
        RowEvent::Precompose(node) => {
            if !app.sel.items.contains(&node) {
                app.sel.set(node);
            }
            super::super::precompose::begin(app);
        }
        RowEvent::EasingMenu { keys, at } => {
            app.motion_ui.timeline.selected_keys = keys.clone();
            app.motion_ui.timeline.easing_menu = Some((keys, at));
            app.motion_ui.timeline.is_easing_menu_new = true;
        }
        RowEvent::Marker(event) => super::markers::apply(app, composition, event),
        RowEvent::Cell(switches::CellEvent::Switch { node, switch }) => {
            // A switch on a selected row changes every selected layer, as After Effects' switches do.
            let selected = edit::selected_nodes(app);
            let nodes = if selected.contains(&node) && !matches!(switch, edit::LayerSwitch::Parent(_)) {
                selected
            } else {
                vec![node]
            };
            edit::update_layers(app, &nodes, switch);
        }
        RowEvent::Cell(switches::CellEvent::BeginWhip { node, from }) => {
            app.motion_ui.timeline.drag = Some(TimeDrag::PickWhip { child: node, from });
        }
        RowEvent::WhipOver(_) | RowEvent::WhipRefused { .. } => {}
    }
    let _ = ui;
}

/// The easing menu a right-click on a key opened, until a row is picked or the user clicks elsewhere.
fn easing_popup(app: &mut FrankApp, ui: &Ui) {
    let Some((keys, at)) = app.motion_ui.timeline.easing_menu.clone() else { return };
    let mut is_done = false;
    let area = egui::Area::new(egui::Id::unique("motion-easing-menu"))
        .order(egui::Order::Foreground)
        .fixed_pos(at)
        .show(ui.ctx(), |ui| {
            crate::widgets::menu_frame().show(ui, |ui| {
                is_done = super::super::bars::easing_rows(app, ui, &keys);
            });
        });
    let is_new = std::mem::take(&mut app.motion_ui.timeline.is_easing_menu_new);
    let is_dismissed = !is_new && area.response.clicked_elsewhere();
    if is_done || is_dismissed || ui.input(|input| input.key_pressed(egui::Key::Escape)) {
        app.motion_ui.timeline.easing_menu = None;
    }
}

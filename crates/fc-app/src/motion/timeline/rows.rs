//! The layer rows (MO8, MO9): the frame's layers nested as in Design, each a row with the switches (eye, solo,
//! lock), the label colour, the number, the name, the Mode column and the Matte, Parent & Link and Orient cells
//! (`switches.rs`, pen frame `Motion · MOA10 + MOA11`), and in the
//! time area a flat bar from its in point to its out point in the label colour (AGENTS.md, 2026-11-30). An open
//! layer shows its animated properties (or what P, S, R, T, A, U revealed) as rows with their keys.
//!
//! Gestures, each one command on release (`edit.rs`): drag the ruler to scrub; click a key to select it (Shift adds),
//! drag keys to move them on the time grid, sticking to targets with Shift (`snap.rs`); drag on blank space to
//! select keys in a rectangle (MO10.3); click a property's or group's name to select its keys; click a diamond on a
//! closed layer's bar or a group row to select the keys of all its properties at that instant (MO9.3); Alt+drag the
//! first or last selected key to stretch the selection in time around the other end (After Effects, MO10.5.1);
//! right-click a key for its easing (pen X-07); double-click a property row to add a key there; drag a bar to move
//! the layer with its keys, its ends to trim it, Alt+drag its end to stretch it (MO8.4.3); drag a layer's name onto
//! another row to reorder or nest it (MO8.1); Shift+click layers for a range (MO8.6).

use super::super::edit::{self, KeyRef, LayerEnd};
use super::columns::{Column, Layout};
use super::dimensions;
use super::groups::{self, PropertyGroup};
use super::switches;
use super::summary::{self, is_key_selected, shown_time};
use super::{TimelineState, reorder, select, snap};
use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::theme;
use eframe::egui::{self, Align2, Color32, Rect, Sense, Stroke, Ui, Vec2, pos2, vec2};
use fc_core::motion::composition::{Composition, DimensionPair, KeyValue, Property, TimeLayer};
use fc_core::motion::easing::Interpolation;
use fc_core::{Document, Id, ItemKind};
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};

pub const ROW_HEIGHT: f32 = 28.0;
/// Indent per nesting level in the name column (points).
pub(super) const INDENT: f32 = 16.0;
/// Where the list's columns start (points from the list's left edge), as in the pen.
const EYE_X: f32 = 18.0;
const SOLO_X: f32 = 42.0;
const LOCK_X: f32 = 66.0;
const LABEL_X: f32 = 85.0;
pub(super) const NUMBER_X: f32 = 100.0;
pub(super) const EYE_COLUMN_X: [f32; 3] = [EYE_X, SOLO_X, LOCK_X];
pub(super) const NAME_X: f32 = super::columns::NAME_X;
/// Half the side of a key's diamond, and how far from a bar's end a press trims instead of moving (points).
pub(super) const KEY_HALF: f32 = 5.0;
const BAR_EDGE: f32 = 6.0;
/// A bar's gap above and below in its row: the kit's 24-point bar in a 28-point row.
const BAR_INSET: f32 = 2.0;
/// Most nesting levels the rows show (deeper layers stay inside their parent's row).
const MAX_DEPTH: usize = 12;
/// The part of a frame's or group's row (from each edge) that puts a dropped layer before or after it, not inside.
pub(super) const CONTAINER_EDGE: f32 = 0.25;
pub(super) const DROP_LINE_WIDTH: f32 = 2.0;
/// How wide a property's name is as a click target, before its value (points).
const PROPERTY_NAME_WIDTH: f32 = 68.0;
/// A key within this of the design's value counts as "as designed".
const MODIFIED_EPSILON: f32 = 1e-4;

/// Label colours of layers, by layer number (AE gives each layer one; the pen shows grey, blue, purple, green):
/// the chip in the list, the bar, and the bar of a selected layer.
// ponytail: the four first come from the pen (M-02); yellow and pink are the lead's picks on the same lightness.
// Labels can't be chosen yet (MO8.2 "Label" is P1).
const LABELS: [(Color32, Color32, Color32); 6] = [
    (Color32::from_rgb(0x6B, 0x6B, 0x6B), Color32::from_rgb(0xB3, 0xB3, 0xB3), Color32::from_rgb(0x9A, 0x9A, 0x9A)),
    (Color32::from_rgb(0x1F, 0x66, 0xC9), Color32::from_rgb(0xCD, 0xE3, 0xFF), Color32::from_rgb(0x7C, 0xC4, 0xF0)),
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
    /// A group of an open layer's properties (Transform, Size…), with the keys of all of them on its row.
    Group { node: Id, depth: usize, group: PropertyGroup },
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
    /// Alt+drag of a bar's end: the layer's keys stretch with the bar around the other end (MO8.4.3).
    StretchBar { node: Id, part: BarPart, delta_ms: f32 },
    /// A rectangle dragged from `from` (screen) over blank space: the keys inside are selected, added to `base`
    /// when Shift or Ctrl was held (MO10.3).
    Marquee { from: egui::Pos2, is_adding: bool, base: Vec<KeyRef> },
    /// A layer row dragged by its name: dropped on another row it goes in front of, behind or inside it (MO8.1).
    Row { node: Id },
    /// The pick whip of `child`, dragged from `from` (screen) towards a row to link it to (MO8.10.1).
    PickWhip { child: Id, from: egui::Pos2 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarPart {
    Move,
    In,
    Out,
    /// Alt+drag on a layer with a time of its own: its content slides inside the bar, which stays (MO8.4.4).
    Slip,
}

/// What a click on a layer's name or bar does to the layer selection (MO8.6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LayerClick {
    /// A plain click: only this layer.
    Replace,
    /// Ctrl+click: this layer joins or leaves.
    Toggle,
    /// Shift+click: every layer from the last one clicked to this one.
    Range,
}

fn layer_click(ui: &Ui) -> LayerClick {
    ui.input(|input| {
        if input.modifiers.shift {
            LayerClick::Range
        } else if input.modifiers.command {
            LayerClick::Toggle
        } else {
            LayerClick::Replace
        }
    })
}

/// Whether Shift or Ctrl is held: a click adds to the key selection or takes away from it.
pub(super) fn is_adding(ui: &Ui) -> bool {
    ui.input(|input| input.modifiers.shift || input.modifiers.command)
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
    let mut groups: Vec<(&(Id, PropertyGroup), &bool)> = app.motion_ui.timeline.groups.iter().collect();
    groups.sort();
    groups.hash(&mut hasher);
    for layer in &composition.layers {
        layer.node.hash(&mut hasher);
        layer.separated.hash(&mut hasher);
        for track in &layer.tracks {
            track.property.hash(&mut hasher);
        }
    }
    // What the header's search and shy button leave out.
    app.motion_ui.timeline.search.hash(&mut hasher);
    app.motion_ui.timeline.hides_shy.hash(&mut hasher);
    let mut shy: Vec<&Id> = app.motion_ui.timeline.shy.iter().collect();
    shy.sort();
    shy.hash(&mut hasher);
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
    let found = search_matches(doc, &children, composition.frame, &timeline.search);
    let scene = Scene { children: &children, composition, timeline, found: found.as_ref() };
    // Layer numbers stay as they are while layers leave the list, as in After Effects.
    for (index, node) in top.into_iter().enumerate() {
        push_layer(&mut rows, &scene, node, 0, index + 1);
    }
    rows
}

/// What the rows are built from.
struct Scene<'a> {
    children: &'a HashMap<Id, Vec<Id>>,
    composition: &'a Composition,
    timeline: &'a TimelineState,
    /// While the header's search has text: the layers whose names hold it and the layers that hold those.
    found: Option<&'a HashSet<Id>>,
}

/// The layers a search leaves in the list: those whose name holds `search`, and every layer around them, so a match
/// inside a closed layer can be reached. `None` when the search is empty.
fn search_matches(doc: &Document, children: &HashMap<Id, Vec<Id>>, frame: Id, search: &str) -> Option<HashSet<Id>> {
    if search.trim().is_empty() {
        return None;
    }
    let mut found = HashSet::new();
    // Deepest first: a layer is in when its name matches or any layer in it is.
    fn visit(doc: &Document, children: &HashMap<Id, Vec<Id>>, node: Id, search: &str, found: &mut HashSet<Id>, depth: usize) -> bool {
        let name = doc.item(node).map(|item| item.name.as_str()).unwrap_or_default();
        let mut is_in = super::super::browser::matches_search(search, name);
        if depth < MAX_DEPTH {
            for child in children.get(&node).into_iter().flatten() {
                is_in |= visit(doc, children, *child, search, found, depth + 1);
            }
        }
        if is_in {
            found.insert(node);
        }
        is_in
    }
    for node in children.get(&frame).into_iter().flatten() {
        visit(doc, children, *node, search, &mut found, 0);
    }
    Some(found)
}

fn push_layer(rows: &mut Vec<Row>, scene: &Scene<'_>, node: Id, depth: usize, number: usize) {
    let Scene { children, composition, timeline, found } = *scene;
    if (timeline.hides_shy && timeline.shy.contains(&node)) || found.is_some_and(|found| !found.contains(&node)) {
        return;
    }
    let inside = children.get(&node).cloned().unwrap_or_default();
    rows.push(Row::Layer { node, depth, number, has_children: !inside.is_empty() });
    // A search opens the layers around its matches; it doesn't open their properties.
    let is_open = timeline.expanded.contains(&node);
    match timeline.revealed.get(&node) {
        Some(revealed) => {
            let shown = dimensions::shown_properties(composition.layer(node), revealed);
            rows.extend(shown.into_iter().map(|property| Row::Property { node, depth, property }));
        }
        None if is_open => push_groups(rows, composition, timeline, node, depth),
        None => {}
    }
    if (is_open || found.is_some()) && depth < MAX_DEPTH {
        for child in inside {
            push_layer(rows, scene, child, depth + 1, number);
        }
    }
}

/// The group rows of an open layer, each followed by every property in it when the group is open (MO9.2).
fn push_groups(rows: &mut Vec<Row>, composition: &Composition, timeline: &TimelineState, node: Id, depth: usize) {
    let layer = composition.layer(node);
    for group in PropertyGroup::ALL {
        rows.push(Row::Group { node, depth, group });
        if groups::is_open(&timeline.groups, node, group, layer) {
            let property_depth = depth + 1;
            let shown = dimensions::shown_properties(layer, group.properties());
            rows.extend(shown.into_iter().map(|property| Row::Property { node, depth: property_depth, property }));
        }
    }
}

// ponytail: "modified" is read as a key that differs from the design's value; the spec doesn't define it for
// Motion, where un-animated edits go to Design.
/// A layer's modified properties: the animated ones with a key that differs from the design (UU, MO9.2.1), so a
/// track whose keys all say "as designed" doesn't count. A fill key is a colour of its own, so it always does.
pub fn modified_properties(layer: Option<&TimeLayer>) -> Vec<Property> {
    let Some(layer) = layer else { return Vec::new() };
    let is_modified = |property: Property| {
        let Some(track) = layer.track(property) else { return false };
        match property.identity() {
            Some(identity) => track.keys.iter().any(|key| match key.value {
                KeyValue::Number(number) => (number - identity).abs() > MODIFIED_EPSILON,
                KeyValue::Color(_) => true,
            }),
            None => !track.keys.is_empty(),
        }
    };
    Property::ALL.into_iter().filter(|property| is_modified(*property)).collect()
}

/// The properties with at least one of `keys`, in the panel's order (SS, MO9.2.1).
pub fn properties_of_keys(keys: &[KeyRef]) -> Vec<Property> {
    Property::ALL.into_iter().filter(|property| keys.iter().any(|key| key.property == *property)).collect()
}

/// A layer's animated properties, in the panel's order.
pub fn animated_properties(layer: Option<&TimeLayer>) -> Vec<Property> {
    let Some(layer) = layer else { return Vec::new() };
    Property::ALL.into_iter().filter(|property| layer.track(*property).is_some_and(|track| !track.keys.is_empty())).collect()
}

pub(super) fn paint_ruler(app: &mut FrankApp, ui: &mut Ui, ruler: Rect, composition: &Composition) {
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
        // The kit's ticks (`Timeline/Ruler`): a label centred over each mark, a dot over the minor ones, the marks
        // 24 down from the ruler's top, 6 long (major) or 4.
        let x = timeline.x_of(time_ms);
        let is_major = index % 2 == 0;
        let mark_bottom = ruler.top() + if is_major { 30.0 } else { 28.0 };
        painter.vline(x, (ruler.top() + 24.0)..=mark_bottom, Stroke::new(1.0, theme::border_strong()));
        let text = if is_major { format!("{}s", trim_seconds(time_ms / 1_000.0)) } else { "·".to_owned() };
        painter.text(pos2(x, ruler.top() + 15.0), Align2::CENTER_CENTER, text, theme::regular(theme::UI_XS), theme::text_secondary());
    }
    let end_x = timeline.x_of(composition.duration_ms);
    painter.rect_filled(Rect::from_min_max(pos2(end_x, ruler.top()), ruler.max), 0.0, theme::palette().bg_hover);
    if response.drag_started() || response.clicked() {
        app.motion_ui.timeline.drag = Some(TimeDrag::Scrub);
        snap::begin_scrub(app, composition);
    }
    if app.motion_ui.timeline.drag == Some(TimeDrag::Scrub)
        && let Some(pointer) = response.interact_pointer_pos()
    {
        let is_shift_down = ui.input(|input| input.modifiers.shift);
        let time_ms = snap::scrub_time(app, composition, app.motion_ui.timeline.time_at(pointer.x), is_shift_down);
        super::super::seek(app, time_ms);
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
    app.motion_ui.timeline.marquee_rect = marquee_rect(app, ui);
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
pub(super) enum RowEvent {
    SelectLayer { node: Id, click: LayerClick },
    ToggleOpen(Id),
    /// A group's caret: open it (`is_open`) or close it.
    ToggleGroup { node: Id, group: PropertyGroup, is_open: bool },
    ToggleHidden(Id),
    /// The shy switch: the layer leaves the list while the header's shy button is on.
    ToggleShy(Id),
    ToggleSolo(Id),
    /// Alt+click on solo: this layer alone.
    SoloAlone(Id),
    ToggleLock(Id),
    /// Renaming from the Name column (MO8.2): the text typed so far, and the end (`None`: cancelled).
    TypeRename { node: Id, text: String },
    EndRename { node: Id, text: Option<String> },
    /// The ◆ of a row: the key of each of `properties` (both axes of a unified row) at the playhead.
    ToggleKey { node: Id, properties: Vec<Property> },
    /// A value of a row scrubbed or typed.
    SetValue { node: Id, property: Property, change: edit::Change },
    /// A click on a Visibility row's value: key the layer shown or hidden at the playhead (MO9.1.1).
    SetVisibility { node: Id, is_shown: bool },
    SelectKey { key: KeyRef, is_adding: bool },
    /// Select `keys` (a property's, a group's, a layer's, or the keys of one instant); Shift or Ctrl toggles them.
    SelectKeys { keys: Vec<KeyRef>, is_adding: bool },
    ClearKeys,
    /// A drag from blank space at `from` starts a rectangle that selects keys.
    BeginMarquee { from: egui::Pos2, is_adding: bool },
    /// A key whose row is drawn this frame lies inside the rectangle.
    MarqueeHit(KeyRef),
    /// Alt+drag on a bar's end.
    BeginStretch { node: Id, part: BarPart },
    /// A drag on a layer's name.
    BeginRowDrag(Id),
    /// The dragged row is over layer `node`'s row, in `drop`.
    RowDropOver { node: Id, drop: edit::LayerDrop },
    /// A double-click on a row's blank time: a key of each of `properties` at `time_ms`.
    AddKeyAt { node: Id, properties: Vec<Property>, time_ms: f32 },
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
    let layout = app.motion_ui.timeline.columns.layout();
    let list = Rect::from_min_max(rect.min, pos2(rect.left() + layout.width, rect.bottom()));
    let time = Rect::from_min_max(pos2(list.right(), rect.top()), rect.max);
    let node = match row {
        Row::Layer { node, .. } | Row::Group { node, .. } | Row::Property { node, .. } => *node,
    };
    let is_selected = app.sel.items.contains(&node);
    let painter = ui.painter();
    if is_selected && matches!(row, Row::Layer { .. }) {
        painter.rect_filled(list, 0.0, theme::accent_subtle());
    }
    // A property with a selected key is tinted across the list and the keys (M-03).
    if let Row::Property { property, .. } = row
        && let properties = dimensions::row_properties(composition.layer(node), *property)
        && app.motion_ui.timeline.selected_keys.iter().any(|key| key.node == node && properties.contains(&key.property))
    {
        painter.rect_filled(rect, 0.0, theme::accent_subtle());
    }
    painter.hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, theme::border_subtle()));
    match row {
        Row::Layer { node, depth, number, has_children } => {
            layer_list(app, ui, list, &layout, *node, *depth, *number, *has_children, events);
            if part == Part::Both {
                layer_time(app, ui, time, composition, *node, *number, events);
            }
        }
        Row::Group { node, depth, group } => {
            summary::group_list(app, ui, list, composition, *node, *depth, *group, events);
            if part == Part::Both {
                summary::group_time(app, ui, time, composition, *node, *group, events);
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
fn layer_list(app: &FrankApp, ui: &mut Ui, list: Rect, layout: &Layout, node: Id, depth: usize, number: usize, has_children: bool, events: &mut Vec<RowEvent>) {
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
    if switch(ui, SOLO_X, Icon::Headphones, is_solo, "Solo: show only the soloed layers in the viewer (Alt+click: this one alone)", "solo") {
        let is_alone = ui.input(|input| input.modifiers.alt);
        events.push(if is_alone { RowEvent::SoloAlone(node) } else { RowEvent::ToggleSolo(node) });
    }
    if switch(ui, LOCK_X, Icon::Lock, item.is_locked, "Lock the layer", "lock") {
        events.push(RowEvent::ToggleLock(node));
    }
    if let Some(x) = layout.center(Column::Shy) {
        let is_shy = app.motion_ui.timeline.shy.contains(&node);
        let tooltip = "Shy: with the header's shy button on, this layer leaves the list (it still renders)";
        if switch(ui, x, Icon::EyeClosed, is_shy, tooltip, "shy") {
            events.push(RowEvent::ToggleShy(node));
        }
    }
    let painter = ui.painter();
    if depth == 0 {
        let (chip, _, _) = label(number);
        painter.rect_filled(Rect::from_center_size(pos2(list.left() + LABEL_X, center_y), Vec2::splat(10.0)), 2.0, chip);
        painter.text(pos2(list.left() + NUMBER_X, center_y), Align2::LEFT_CENTER, number.to_string(), theme::regular(theme::UI_XS), theme::text_secondary());
    }
    let indent = NAME_X + depth as f32 * INDENT;
    if has_children || super::super::composition(app).and_then(|composition| composition.layer(node)).is_some() {
        // The kit's chevron: 12 points wide from the column's left edge.
        let caret_rect = Rect::from_center_size(pos2(list.left() + indent + 6.0, center_y), Vec2::splat(14.0));
        let is_open = app.motion_ui.timeline.expanded.contains(&node);
        let caret = ui.interact(caret_rect, ui.scope_id().with(("open", node)), Sense::click());
        icons::paint(ui.painter(), caret_rect, if is_open { Icon::CaretDown } else { Icon::CaretRight }, theme::icon_secondary());
        if caret.clicked() {
            events.push(RowEvent::ToggleOpen(node));
        }
    }
    let name_rect = Rect::from_min_max(pos2(list.left() + indent + 14.0, list.top()), pos2(list.left() + layout.name_right() - 8.0, list.bottom()));
    let is_renaming = app.motion_ui.timeline.renaming.as_ref().is_some_and(|(renaming, _)| *renaming == node);
    let name_response = ui.interact(name_rect, ui.scope_id().with(("name", node)), Sense::click_and_drag());
    let is_selected_row = app.sel.items.contains(&node);
    let icon = match item.kind {
        ItemKind::Frame(_) => Icon::FrameCorners,
        ItemKind::Text { .. } => Icon::TextT,
        ItemKind::Ellipse => Icon::Circle,
        ItemKind::Icon(_) => Icon::Star,
        ItemKind::Media { .. } => Icon::Image,
        _ => Icon::Square,
    };
    let painter = ui.painter();
    let name_font = if is_selected_row { theme::medium(theme::UI_SM) } else { theme::regular(theme::UI_SM) };
    icons::paint(painter, Rect::from_center_size(pos2(name_rect.left() + 10.0, center_y), Vec2::splat(theme::ICON_SIZE)), icon, theme::icon_default());
    if is_renaming {
        rename_field(app, ui, name_rect, node, events);
    } else {
        painter.with_clip_rect(name_rect).text(pos2(name_rect.left() + 22.0, center_y), Align2::LEFT_CENTER, &item.name, name_font, theme::text_primary());
    }
    if let Some(composition) = super::super::composition(app)
        && let Some(inherited) = super::super::component::inherited(&app.doc, composition, node)
    {
        let mark = pos2(list.left() + layout.name_right() - 18.0, center_y);
        super::super::component::paint_mark(ui, mark, &inherited.animation.name, node);
    }
    if let Some(composition) = super::super::composition(app) {
        let mut cells: Vec<Vec<switches::CellEvent>> = Vec::new();
        if let Some(x) = layout.x(Column::Mode) {
            cells.push(switches::mode_cell(app, ui, node, list.left() + x, center_y).into_iter().collect());
        }
        if let Some(x) = layout.center(Column::Track) {
            cells.push(switches::track_cell(app, ui, composition, node, pos2(list.left() + x, center_y)).into_iter().collect());
        }
        if let Some(x) = layout.x(Column::Matte) {
            cells.push(switches::matte_cell(app, ui, composition, node, list.left() + x, center_y));
        }
        if let Some(x) = layout.x(Column::Parent) {
            cells.push(switches::parent_cell(app, ui, composition, node, list.left() + x, center_y));
        }
        if let Some(x) = layout.center(Column::Orient) {
            cells.push(switches::orient_switch(ui, composition, node, pos2(list.left() + x, center_y)).into_iter().collect());
        }
        if let Some(x) = layout.center(Column::MotionBlur) {
            cells.push(switches::blur_switch(ui, composition, node, pos2(list.left() + x, center_y)).into_iter().collect());
        }
        if let Some(x) = layout.center(Column::Preserve) {
            cells.push(switches::preserve_switch(ui, composition, node, pos2(list.left() + x, center_y)).into_iter().collect());
        }
        events.extend(cells.into_iter().flatten().map(RowEvent::Cell));
        paint_whip_target(app, ui, list, node, events);
    }
    if name_response.clicked() && !is_renaming {
        events.push(RowEvent::SelectLayer { node, click: layer_click(ui) });
    }
    if name_response.drag_started() && !is_renaming {
        events.push(RowEvent::BeginRowDrag(node));
    }
    reorder::paint_row_drop(app, ui, list, node, events);
    // A nested composition (an instance that plays its main's) opens with a double-click, as a precomp in After
    // Effects; other layers open their rows.
    let nested = super::super::composition(app)
        .and_then(|composition| super::super::component::inherited(&app.doc, composition, node))
        .map(|inherited| inherited.animation.id());
    if name_response.double_clicked() && !is_renaming {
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
        let precompose_keys = crate::shortcuts::hint("motion.precompose");
        if crate::widgets::menu_row(ui, crate::widgets::MenuRowKind::Default, None, "Precompose…", &precompose_keys).clicked() {
            events.push(RowEvent::Precompose(node));
            ui.close();
        }
        let marker_keys = crate::shortcuts::hint("motion.add_marker");
        if crate::widgets::menu_row(ui, crate::widgets::MenuRowKind::Default, None, "Add layer marker", &marker_keys).clicked() {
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

/// The name column's text field while the layer is renamed: Enter or a click away keeps the name, Esc drops it.
fn rename_field(app: &FrankApp, ui: &mut Ui, name_rect: Rect, node: Id, events: &mut Vec<RowEvent>) {
    let Some((_, typed)) = &app.motion_ui.timeline.renaming else { return };
    let mut text = typed.clone();
    let field_rect = Rect::from_min_max(pos2(name_rect.left() + 22.0, name_rect.top() + 2.0), pos2(name_rect.right(), name_rect.bottom() - 2.0));
    let edit_id = ui.scope_id().with(("motion-layer-rename", node));
    let field = egui::TextEdit::singleline(&mut text).id(edit_id).desired_width(field_rect.width()).font(theme::regular(theme::UI_SM));
    let response = ui.put(field_rect, field);
    if !response.has_focus() && !response.lost_focus() {
        response.request_focus();
    }
    let is_cancelled = ui.input(|input| input.key_pressed(egui::Key::Escape));
    if is_cancelled {
        events.push(RowEvent::EndRename { node, text: None });
    } else if response.lost_focus() {
        events.push(RowEvent::EndRename { node, text: Some(text) });
    } else if text != *typed {
        events.push(RowEvent::TypeRename { node, text });
    }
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

/// Where a layer's bar starts and ends: its in and out points, else the composition's start and end (AE).
pub fn bar_span(layer: Option<&TimeLayer>, duration_ms: f32) -> (f32, f32) {
    let start = layer.and_then(|layer| layer.in_ms).unwrap_or(0.0);
    let end = layer.and_then(|layer| layer.out_ms).unwrap_or(duration_ms);
    (start, end)
}

/// Where a bar is drawn while `drag` moves it: its ends after the drag's shift (the snapped one, `shown_ms`).
fn dragged_span(drag: Option<&TimeDrag>, node: Id, span: (f32, f32), shown_ms: f32) -> (f32, f32) {
    let (mut start, mut end) = span;
    let (part, delta) = match drag {
        Some(TimeDrag::Bar { nodes, part, .. }) if nodes.contains(&node) => (*part, shown_ms),
        Some(TimeDrag::StretchBar { node: dragged, part, .. }) if *dragged == node => (*part, shown_ms),
        _ => return (start, end),
    };
    match part {
        BarPart::Move => {
            start += delta;
            end += delta;
        }
        BarPart::In => start = (start + delta).min(end),
        BarPart::Out => end = (end + delta).max(start),
        // The bar stays; what plays inside it moves.
        BarPart::Slip => {}
    }
    (start, end)
}

fn layer_time(app: &FrankApp, ui: &mut Ui, time: Rect, composition: &Composition, node: Id, number: usize, events: &mut Vec<RowEvent>) {
    let timeline = &app.motion_ui.timeline;
    let layer = composition.layer(node);
    let span = bar_span(layer, composition.duration_ms);
    let (start, end) = dragged_span(timeline.drag.as_ref(), node, span, timeline.shown_delta_ms);
    let bar = Rect::from_min_max(pos2(timeline.x_of(start), time.top() + BAR_INSET), pos2(timeline.x_of(end), time.bottom() - BAR_INSET));
    let (_, fill, selected_fill) = label(number.max(1));
    let is_selected = app.sel.items.contains(&node);
    let painter = ui.painter().with_clip_rect(time);
    painter.rect_filled(bar, 0.0, if is_selected { selected_fill } else { fill });
    // A closed layer shows all its keys on its bar (MO9.3.1).
    let summary = layer.filter(|_| !timeline.expanded.contains(&node) && !timeline.revealed.contains_key(&node));
    if summary.is_some() {
        summary::paint_summary(app, ui, time, composition, node, &Property::ALL, events);
    }
    if let Some(inherited) = super::super::component::inherited(&app.doc, composition, node) {
        super::super::component::paint_strip(app, ui, time, &inherited);
    }
    let mut marker_events = Vec::new();
    super::markers::layer(app, ui, time, composition, node, &mut marker_events);
    events.extend(marker_events.into_iter().map(RowEvent::Marker));
    // Blank space beside the bar: a click clears the key selection, a drag draws a rectangle (MO10.3).
    let background = ui.interact(time, ui.scope_id().with(("layer-time", node)), Sense::click_and_drag());
    blank_gesture(ui, &background, events);
    let response = ui.interact(bar.intersect(time), ui.scope_id().with(("bar", node)), Sense::click_and_drag());
    let part_at = |pointer: egui::Pos2| {
        if (pointer.x - bar.left()).abs() <= BAR_EDGE {
            BarPart::In
        } else if (pointer.x - bar.right()).abs() <= BAR_EDGE {
            BarPart::Out
        } else {
            BarPart::Move
        }
    };
    if response.hover_pos().is_some_and(|pointer| part_at(pointer) != BarPart::Move) {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }
    let modifiers = ui.input(|input| input.modifiers);
    // What a click or a drag grabbed: where the button went down, or on the release frame, where it came up. The
    // pointer may have moved a few points by the frame a drag is noticed.
    let grabbed_at = ui.input(|input| input.pointer.press_origin()).or_else(|| response.interact_pointer_pos());
    let edge = grabbed_at.map(part_at);
    let summary_key = summary
        .zip(grabbed_at)
        .and_then(|(_, pointer)| summary::summary_key_at(&app.motion_ui.timeline, composition, node, &Property::ALL, pointer));
    if response.clicked() {
        match summary_key.as_ref() {
            Some(keys) => events.push(RowEvent::SelectKeys { keys: keys.clone(), is_adding: is_adding(ui) }),
            // ponytail: Alt+click on a bar selects all the layer's keys; the spec's "click the summary row" (MO10.3)
            // has no single bar to click, and a plain click on the bar selects the layer.
            None if modifiers.alt => {
                let keys = select::keys_of(composition, node, &Property::ALL);
                events.push(RowEvent::SelectKeys { keys, is_adding: is_adding(ui) });
            }
            None => events.push(RowEvent::SelectLayer { node, click: layer_click(ui) }),
        }
    }
    if response.drag_started() {
        match summary_key {
            Some(keys) => summary::begin_summary_drag(app, keys, modifiers.alt, events),
            None if (modifiers.alt || timeline.is_stretch_mode) && matches!(edge, Some(BarPart::In | BarPart::Out)) => {
                events.push(RowEvent::BeginStretch { node, part: edge.unwrap_or(BarPart::Move) });
            }
            // Alt+drag on the middle of a nested composition's bar slips its content (MO8.4.4).
            None if modifiers.alt && has_own_time(app, composition, node) => {
                events.push(RowEvent::BeginBarDrag { node, part: BarPart::Slip });
            }
            None => events.push(RowEvent::BeginBarDrag { node, part: edge.unwrap_or(BarPart::Move) }),
        }
    }
}

/// Whether `node` is an instance of an animated component (a nested composition): a layer with a time of its own,
/// the only kind whose content can slip inside its bar.
fn has_own_time(app: &FrankApp, composition: &Composition, node: Id) -> bool {
    fc_core::motion::instances::plays(&app.doc, composition).iter().any(|play| play.instance == node)
}

/// A click or drag on blank space in the time area: a click clears the key selection, a drag starts a rectangle
/// that selects keys (Shift or Ctrl adds to the selection).
pub(super) fn blank_gesture(ui: &Ui, response: &egui::Response, events: &mut Vec<RowEvent>) {
    if response.drag_started_by(egui::PointerButton::Primary) {
        let from = ui.input(|input| input.pointer.press_origin()).unwrap_or_default();
        events.push(RowEvent::BeginMarquee { from, is_adding: is_adding(ui) });
    } else if response.clicked() && !is_adding(ui) {
        events.push(RowEvent::ClearKeys);
    }
}






/// The rectangle of a marquee in progress, from where it began to the pointer.
fn marquee_rect(app: &FrankApp, ui: &Ui) -> Option<Rect> {
    let Some(TimeDrag::Marquee { from, .. }) = &app.motion_ui.timeline.drag else { return None };
    let pointer = ui.ctx().pointer_latest_pos()?;
    Some(Rect::from_two_pos(*from, pointer))
}





#[expect(clippy::too_many_arguments, reason = "one row's cells; a struct would only rename the same values")]
fn property_list(app: &FrankApp, ui: &mut Ui, list: Rect, composition: &Composition, node: Id, depth: usize, property: Property, events: &mut Vec<RowEvent>) {
    let center_y = list.center().y;
    let time_ms = app.motion_ui.playhead_ms;
    // A unified row stands for both axes of its pair (MO9.4): one diamond, one name, two values.
    let layer = composition.layer(node);
    let properties = dimensions::row_properties(layer, property);
    let pair = DimensionPair::of(property);
    let state = dimensions::diamond_state(composition, node, &properties, time_ms);
    let diamond_rect = Rect::from_center_size(pos2(list.left() + SOLO_X + 6.0, center_y), Vec2::splat(18.0));
    let response = ui.interact(diamond_rect, ui.scope_id().with(("row-diamond", node, property)), Sense::click());
    super::super::properties::paint_diamond(ui.painter(), diamond_rect.shrink(4.0), state, response.hovered());
    if response.on_hover_text("Add or remove the key at the playhead").clicked() {
        events.push(RowEvent::ToggleKey { node, properties: properties.clone() });
    }
    let x = list.left() + NAME_X + depth as f32 * INDENT + 20.0;
    // The name selects the property's keys (MO10.3); its menu removes the animation or reverses the keys (MO8.11)
    // and separates or joins the dimensions of a Position, Scale or Anchor row (MO9.4).
    let name_rect = Rect::from_min_max(pos2(x - 2.0, list.top()), pos2(x + PROPERTY_NAME_WIDTH, list.bottom()));
    let name = ui.interact(name_rect, ui.scope_id().with(("property-name", node, property)), Sense::click());
    if name.clicked() {
        let keys = select::keys_of(composition, node, &properties);
        events.push(RowEvent::SelectKeys { keys, is_adding: is_adding(ui) });
    }
    let separation = pair.map(|pair| (pair, layer.is_some_and(|layer| layer.is_separated(pair))));
    name.context_menu(|ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let mut actions = Vec::new();
        super::super::layer_edit::property_menu_rows(ui, node, &properties, separation, &mut actions);
        events.extend(actions.into_iter().map(RowEvent::Action));
    });
    let label = match dimensions::unified_pair(layer, property) {
        Some(pair) => dimensions::pair_label(pair),
        None => label_of(property),
    };
    let painter = ui.painter();
    painter.text(pos2(x, center_y), Align2::LEFT_CENTER, label, theme::regular(theme::UI_SM), theme::text_primary());
    if property.takes_color() {
        if let KeyValue::Color(color) = edit::current_value(app, composition, node, property, time_ms) {
            let text = fc_core::design_tree::hex(color);
            painter.text(pos2(x + 72.0, center_y), Align2::LEFT_CENTER, text, theme::regular(theme::UI_SM), theme::accent_text());
        }
        return;
    }
    if property == Property::Visibility {
        // A discrete property: its value is a switch, and a click keys the other value at the playhead (MO9.1.1).
        let is_shown = matches!(edit::current_value(app, composition, node, property, time_ms), KeyValue::Number(number) if number >= 0.5);
        let text = if is_shown { "Shown" } else { "Hidden" };
        painter.text(pos2(x + 72.0, center_y), Align2::LEFT_CENTER, text, theme::regular(theme::UI_SM), theme::accent_text());
        let value_rect = Rect::from_min_size(pos2(x + 68.0, list.top()), vec2(64.0, list.height()));
        let switch = ui.interact(value_rect, ui.scope_id().with(("visibility-value", node)), Sense::click());
        if switch.on_hover_text("Key the layer shown or hidden here; the value holds until the next key").clicked() {
            events.push(RowEvent::SetVisibility { node, is_shown: !is_shown });
        }
        return;
    }
    dimensions::value_cells(app, ui, x + 72.0, center_y, composition, node, &properties, events);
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
        Property::AnchorX => "Anchor X",
        Property::AnchorY => "Anchor Y",
        Property::ScaleX => "Scale X",
        Property::ScaleY => "Scale Y",
        Property::TrimStart => "Trim start",
        Property::TrimEnd => "Trim end",
        Property::TrimOffset => "Trim offset",
        Property::GradientAngle => "Gradient angle",
        Property::ImageScale => "Image scale",
        Property::Visibility => "Visibility",
        Property::StrokeColor => "Stroke color",
        Property::StrokeOpacity => "Stroke opacity",
        Property::StrokeWidth => "Stroke weight",
    }
}

/// How a key looks: a square holds, a circle eases (bezier or spring), a diamond is linear (pen U85jN).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum KeyShape {
    Linear,
    Eased,
    Hold,
}

pub(super) fn key_shape(key: &fc_core::motion::composition::Key) -> KeyShape {
    if key.ease_out == Interpolation::Hold {
        return KeyShape::Hold;
    }
    let is_curve = |side: Interpolation| matches!(side, Interpolation::Bezier(_) | Interpolation::Spring(_) | Interpolation::Steps(_));
    let is_eased = is_curve(key.ease_in) || is_curve(key.ease_out);
    if is_eased { KeyShape::Eased } else { KeyShape::Linear }
}

pub(super) fn paint_key_shape(painter: &egui::Painter, center: egui::Pos2, half: f32, shape: KeyShape, color: Color32) {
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
    // A unified row draws the keys of both axes: one diamond per instant, and a click, a drag, a menu or a double-click
    // takes the keys of that instant on both (MO9.4).
    let properties = dimensions::row_properties(composition.layer(node), property);
    let is_unified = properties.len() > 1;
    let background = ui.interact(time, ui.scope_id().with(("track", node, property)), Sense::click_and_drag());
    if background.double_clicked()
        && let Some(pointer) = background.interact_pointer_pos()
    {
        let time_ms = composition.grid_snap(timeline.time_at(pointer.x));
        events.push(RowEvent::AddKeyAt { node, properties: properties.clone(), time_ms });
    } else {
        blank_gesture(ui, &background, events);
    }
    let Some(layer) = composition.layer(node) else { return };
    let painter = ui.painter().with_clip_rect(time);
    for &property in &properties {
        let Some(track) = layer.track(property) else { continue };
        for key in &track.keys {
            let key_ref = KeyRef { node, property, time_ms: key.time_ms + layer.offset_ms };
            let is_selected = is_key_selected(timeline, &key_ref);
            let shown_ms = shown_time(timeline, composition, &key_ref, is_selected);
            let center = pos2(timeline.x_of(shown_ms), time.center().y);
            if timeline.marquee_rect.is_some_and(|rect| rect.contains(pos2(timeline.x_of(key_ref.time_ms), center.y))) {
                events.push(RowEvent::MarqueeHit(key_ref));
            }
            let color = if is_selected { theme::accent() } else { theme::text_primary() };
            paint_key_shape(&painter, center, KEY_HALF, key_shape(key), color);
            let hit = Rect::from_center_size(center, Vec2::splat(KEY_HALF * 2.8));
            let salt = ("key", node, property, (key.time_ms * 100.0).round() as i64);
            let response = ui.interact(hit.intersect(time), ui.scope_id().with(salt), Sense::click_and_drag());
            // The keys this diamond stands for: this one, or both axes' keys at its instant.
            let instant = if is_unified { select::keys_at(composition, node, &properties, key_ref.time_ms) } else { vec![key_ref] };
            let is_instant_selected = instant.iter().all(|other| is_key_selected(timeline, other));
            if response.clicked() || (response.drag_started() && !is_instant_selected) {
                if is_unified {
                    events.push(RowEvent::SelectKeys { keys: instant.clone(), is_adding: is_adding(ui) });
                } else {
                    events.push(RowEvent::SelectKey { key: key_ref, is_adding: is_adding(ui) });
                }
            }
            if response.drag_started() {
                let wants_scale = ui.input(|input| input.modifiers.alt);
                events.push(RowEvent::BeginKeyDrag { grab: key_ref, wants_scale });
            }
            if response.secondary_clicked() {
                let keys = if is_instant_selected { timeline.selected_keys.clone() } else { instant };
                let at = response.interact_pointer_pos().unwrap_or(center);
                events.push(RowEvent::EasingMenu { keys, at });
            }
        }
    }
}

pub fn same_key(a: &KeyRef, b: &KeyRef) -> bool {
    a.node == b.node && a.property == b.property && (a.time_ms - b.time_ms).abs() < 0.5
}

/// Follows a key or bar drag in progress and ends it with its command on release.
fn finish_drag(app: &mut FrankApp, ui: &Ui, composition: &Composition, events: &[RowEvent]) {
    let (delta_x, is_down, is_shift_down) =
        ui.input(|input| (input.pointer.delta().x, input.pointer.primary_down(), input.modifiers.shift));
    paint_drag_feedback(app, ui);
    let px_per_ms = app.motion_ui.timeline.px_per_ms.max(f32::EPSILON);
    match &mut app.motion_ui.timeline.drag {
        Some(
            TimeDrag::Keys { delta_ms }
            | TimeDrag::ScaleKeys { delta_ms, .. }
            | TimeDrag::Bar { delta_ms, .. }
            | TimeDrag::StretchBar { delta_ms, .. },
        ) if is_down => *delta_ms += delta_x / px_per_ms,
        _ => {}
    }
    if is_down {
        follow_drag(app, composition, events, is_shift_down);
        return;
    }
    let Some(drag) = app.motion_ui.timeline.drag.take() else { return };
    let delta = snap::drag_delta(app, composition, &drag, is_shift_down);
    app.motion_ui.timeline.shown_delta_ms = 0.0;
    match drag {
        TimeDrag::Keys { .. } => {
            let keys = app.motion_ui.timeline.selected_keys.clone();
            let moved = edit::move_keys_by(app, &keys, delta);
            app.motion_ui.timeline.selected_keys = moved;
        }
        TimeDrag::ScaleKeys { anchor_ms, grab_ms, .. } => {
            let keys = app.motion_ui.timeline.selected_keys.clone();
            let factor = edit::scale_factor(composition, anchor_ms, grab_ms, delta);
            let scaled = edit::scale_keys(app, &keys, anchor_ms, factor);
            app.motion_ui.timeline.selected_keys = scaled;
        }
        TimeDrag::Bar { nodes, part, .. } => {
            if delta == 0.0 {
                return;
            }
            match part {
                BarPart::Move => shift_bars(app, composition, &nodes, delta),
                BarPart::Slip => {
                    edit::layers::slip_layers(app, &nodes, delta);
                }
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
        TimeDrag::StretchBar { node, part, .. } => {
            let (start, end) = bar_span(composition.layer(node), composition.duration_ms);
            match part {
                BarPart::In => edit::stretch_layer_end(app, node, LayerEnd::In, start + delta),
                BarPart::Out => edit::stretch_layer_end(app, node, LayerEnd::Out, end + delta),
                BarPart::Move | BarPart::Slip => false,
            };
        }
        TimeDrag::Row { node } => {
            let target = events.iter().rev().find_map(|event| match event {
                RowEvent::RowDropOver { node, drop } => Some((*node, *drop)),
                _ => None,
            });
            let Some((target, drop)) = target else { return };
            let selected = edit::selected_nodes(app);
            let dragged = if selected.contains(&node) { selected } else { vec![node] };
            edit::move_layers(app, &dragged, target, drop);
        }
        TimeDrag::PickWhip { child, .. } => {
            let target = events.iter().rev().find_map(|event| match event {
                RowEvent::WhipOver(node) => Some(*node),
                _ => None,
            });
            if let Some(parent) = target {
                // The Links form's pick whip chooses the followed layer, not a parent (MO19.1).
                if !super::super::saved_style_ui::take_whip(app, child, parent) {
                    edit::update_layers(app, &[child], edit::LayerSwitch::Parent(Some(parent)));
                }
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
        TimeDrag::Marquee { .. } | TimeDrag::Scrub => {}
    }
}

/// What a drag in progress shows this frame: the shift it would make after snapping (the rows draw it), and for a
/// rectangle the keys inside it as the selection.
fn follow_drag(app: &mut FrankApp, composition: &Composition, events: &[RowEvent], is_shift_down: bool) {
    let Some(drag) = &app.motion_ui.timeline.drag else { return };
    if let TimeDrag::Marquee { is_adding, base, .. } = drag {
        let hits: Vec<KeyRef> = events
            .iter()
            .filter_map(|event| match event {
                RowEvent::MarqueeHit(key) => Some(*key),
                _ => None,
            })
            .collect();
        let selected = if *is_adding { select::union(base, &hits) } else { hits };
        app.motion_ui.timeline.selected_keys = selected;
        return;
    }
    let delta = snap::drag_delta(app, composition, drag, is_shift_down);
    app.motion_ui.timeline.shown_delta_ms = delta;
}

/// The pick whip's line, the marquee's rectangle and the dragged row's cursor.
fn paint_drag_feedback(app: &FrankApp, ui: &Ui) {
    let Some(pointer) = ui.ctx().pointer_latest_pos() else { return };
    let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("motion-drag-feedback"));
    let painter = ui.ctx().layer_painter(layer);
    match &app.motion_ui.timeline.drag {
        Some(TimeDrag::PickWhip { from, .. }) => {
            painter.line_segment([*from, pointer], Stroke::new(1.5, theme::accent()));
        }
        Some(TimeDrag::Marquee { from, .. }) => {
            let rect = Rect::from_two_pos(*from, pointer);
            painter.rect_filled(rect, 0.0, theme::accent_subtle());
            painter.rect_stroke(rect, 0.0, Stroke::new(1.0, theme::accent()), egui::StrokeKind::Inside);
        }
        Some(TimeDrag::Row { .. }) => ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing),
        _ => {}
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
        RowEvent::SelectLayer { node, click } => select_layer(app, composition, node, click),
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
        RowEvent::ToggleShy(node) => {
            let shy = &mut app.motion_ui.timeline.shy;
            if !shy.remove(&node) {
                shy.insert(node);
            }
        }
        RowEvent::SoloAlone(node) => super::super::layer_columns::solo_alone(app, node),
        RowEvent::TypeRename { node, text } => app.motion_ui.timeline.renaming = Some((node, text)),
        RowEvent::EndRename { node, text } => match text {
            Some(text) => super::super::layer_columns::finish_rename(app, node, &text),
            None => app.motion_ui.timeline.renaming = None,
        },
        RowEvent::ToggleLock(node) => {
            let is_locked = app.doc.item(node).is_some_and(|item| !item.is_locked);
            let lock = fc_core::items::ItemsLock { board, items: vec![node], is_locked };
            crate::canvas::emit(app, fc_core::Command::Items(fc_core::items::ItemsCommand::Lock(lock)));
        }
        RowEvent::ToggleKey { node, properties } => edit::toggle_keys(app, node, &properties),
        RowEvent::SetValue { node, property, change } => {
            let is_unified = dimensions::unified_pair(composition.layer(node), property).is_some();
            if is_unified {
                edit::set_pair_value(app, node, property, change);
            } else {
                edit::set_value(app, node, property, change);
            }
        }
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
        RowEvent::SelectKeys { keys, is_adding } => {
            let selected = &mut app.motion_ui.timeline.selected_keys;
            *selected = if is_adding { select::toggle(selected, &keys) } else { keys };
        }
        RowEvent::ToggleGroup { node, group, is_open } => {
            app.motion_ui.timeline.groups.insert((node, group), is_open);
        }
        RowEvent::ClearKeys => app.motion_ui.timeline.selected_keys.clear(),
        RowEvent::BeginMarquee { from, is_adding } => {
            let base = if is_adding { app.motion_ui.timeline.selected_keys.clone() } else { Vec::new() };
            app.motion_ui.timeline.drag = Some(TimeDrag::Marquee { from, is_adding, base });
        }
        RowEvent::BeginStretch { node, part } => {
            snap::begin_bars(app, composition, &[node]);
            app.motion_ui.timeline.drag = Some(TimeDrag::StretchBar { node, part, delta_ms: 0.0 });
        }
        RowEvent::BeginRowDrag(node) => {
            if !app.sel.items.contains(&node) {
                app.sel.set(node);
            }
            app.motion_ui.timeline.drag = Some(TimeDrag::Row { node });
        }
        RowEvent::MarqueeHit(_) | RowEvent::RowDropOver { .. } => {}
        RowEvent::AddKeyAt { node, properties, time_ms } => {
            super::super::seek(app, time_ms);
            // Only the axes without a key there get one; a pair with both keyed already is left alone.
            let missing: Vec<Property> =
                properties.into_iter().filter(|property| !edit::has_key_at(composition, node, *property, time_ms)).collect();
            if !missing.is_empty() {
                edit::toggle_keys(app, node, &missing);
            }
        }
        RowEvent::BeginKeyDrag { grab, wants_scale } => {
            snap::begin_keys(app, composition);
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
            snap::begin_bars(app, composition, &nodes);
            app.motion_ui.timeline.drag = Some(TimeDrag::Bar { nodes, part, delta_ms: 0.0 });
        }
        RowEvent::SetVisibility { node, is_shown } => {
            edit::keys::set_visibility_key(app, node, is_shown);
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
        RowEvent::Cell(switches::CellEvent::Single { node, switch }) => {
            edit::update_layers(app, &[node], switch);
        }
        RowEvent::Cell(switches::CellEvent::Blend { node, mode }) => {
            // The Mode of a selected row changes every selected layer, as the other cells do.
            let selected = edit::selected_nodes(app);
            let nodes = if selected.contains(&node) { selected } else { vec![node] };
            super::super::layer_columns::set_blend(app, &nodes, mode);
        }
        RowEvent::Cell(switches::CellEvent::BeginWhip { node, from }) => {
            app.motion_ui.timeline.drag = Some(TimeDrag::PickWhip { child: node, from });
        }
        RowEvent::WhipOver(_) | RowEvent::WhipRefused { .. } => {}
    }
    let _ = ui;
}

/// A click on a layer's name or bar (MO8.6): only it, it joining or leaving the selection, or the range from the
/// last layer clicked.
fn select_layer(app: &mut FrankApp, composition: &Composition, node: Id, click: LayerClick) {
    match click {
        LayerClick::Replace => app.sel.set(node),
        LayerClick::Toggle => {
            if let Some(position) = app.sel.items.iter().position(|id| *id == node) {
                app.sel.items.remove(position);
            } else {
                app.sel.items.push(node);
            }
        }
        LayerClick::Range => {
            let anchor = app.motion_ui.timeline.layer_anchor.or_else(|| app.sel.items.last().copied());
            let rows = current_rows(app, composition);
            app.sel.items = select::layer_range(&rows, anchor.unwrap_or(node), node);
            return;
        }
    }
    app.motion_ui.timeline.layer_anchor = Some(node);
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

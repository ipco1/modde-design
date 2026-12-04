//! The component pickers of a design space (kit `Popover/SwapInstance` and `Popover/SlotFill`): a floating card with a
//! search field and a list of components: preferred ones first, then this page's, then the other pages' (folded,
//! with a count). Up and Down move the highlighted row, Enter picks it, Esc closes.
//!
//! One picker is open at a time. It opens from the properties panel's Instance row, an instance-swap property row, a
//! slot's Fill button and the context menu's "Swap instance". The property popover (`Popover/EditProperty`) shares
//! its state and lives in `component_property_popover.rs`.
//!
//! Picking is one `design_apply` through `component_actions`: `instance_set` (a swap or a property value), `insert`
//! (a slot fill) or `instance_reset` (Reset slot).

use super::component_actions::{self as actions, SwapTarget, main_label};
use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets::{self, IconButtonSize};
use eframe::egui::{self, Align2, Key, Modifiers, Pos2, Rect, Sense, Ui, vec2};
use fc_core::components::{self, ComponentRole, PropertyValue};
use fc_core::design_tree::apply::{ComponentSpec, InsertOp};
use fc_core::design_tree::{DesignOp, NodeProps, NodeRef, NodeSpec, NodeType};
use fc_core::{BoardId, Document, Id};
use std::collections::BTreeSet;

/// Width of a picker (screen points): the kit's popover is 188 wide, the panel's column 240.
const PICKER_WIDTH: f32 = 224.0;
/// Height of a list row, and of a section's title (4 px grid).
const ROW_HEIGHT: f32 = 28.0;
const TITLE_HEIGHT: f32 = 24.0;
/// Rows the list shows before it scrolls.
const LIST_HEIGHT: f32 = 280.0;
/// Inset of a row's icon and label from its edge, and the gap between them.
const ROW_INSET: f32 = 8.0;
const ROW_GAP: f32 = 8.0;
/// Gap between the picker and the point it opened at.
const OPEN_GAP: f32 = 4.0;
/// What the footer says about the keys.
const KEYS_HINT: &str = "↑ ↓ to move · Enter to pick · Esc to close";

/// What a picker is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The instances' own main (Swap instance).
    Swap { instances: Vec<Id> },
    /// The main an instance-swap property shows on the instances.
    SwapProperty { instances: Vec<Id>, property: String },
    /// The content of an instance's slot (Fill slot).
    SlotFill { slot: Id },
    /// A property's name, default and preferred values (`Popover/EditProperty`).
    EditProperty { component: Id, property: String },
    /// A slot's preferred components, edited from the layer's Component property section.
    SlotPreferred { slot: Id },
}

/// The open picker.
#[derive(Debug)]
pub struct Open {
    pub kind: Kind,
    /// Where it opened, in screen points: the picker's top-left, kept inside the window.
    pub at: Pos2,
    pub query: String,
    /// The highlighted row, among the rows that can be picked.
    pub cursor: usize,
    /// Other pages whose components are listed.
    pub expanded: BTreeSet<BoardId>,
    /// "All components" of a slot picker is unfolded.
    pub shows_all: bool,
    /// What the name field of the property popover holds while it is edited, and the default's text field.
    pub buffer: String,
    pub default_buffer: String,
    /// Set until the first frame drew, so the click that opened it doesn't close it.
    pub is_fresh: bool,
}

/// The picker's view state (`DesignState::picker`).
#[derive(Debug, Default)]
pub struct PickerState {
    open: Option<Open>,
}

impl PickerState {
    /// What the open picker is for.
    #[cfg(test)]
    pub fn kind(&self) -> Option<&Kind> {
        self.open.as_ref().map(|open| &open.kind)
    }

    #[cfg(test)]
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }
}

/// Opens a picker with its top-left near `at` (screen points).
pub fn open(app: &mut FrankApp, kind: Kind, at: Pos2) {
    let buffer = String::new();
    let state = Open {
        kind,
        at: at + vec2(0.0, OPEN_GAP),
        query: String::new(),
        cursor: 0,
        expanded: BTreeSet::new(),
        shows_all: false,
        buffer,
        default_buffer: String::new(),
        is_fresh: true,
    };
    app.design_ui.picker.open = Some(state);
}

/// What a row of the list does when it is picked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    Main(SwapTarget),
    /// Unfold or fold another page's components.
    TogglePage(BoardId),
    /// Unfold or fold "All components" of a slot picker.
    ToggleAll,
    SelectSlot,
    ResetSlot,
}

/// One line of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    Title(String),
    Separator,
    Row(Row),
}

/// A line that can be picked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub pick: Pick,
    pub label: String,
    pub icon: Icon,
    /// A check mark: the main the instance has now.
    pub is_current: bool,
    /// Right-aligned text: a page's component count.
    pub count: Option<usize>,
    /// Indented under a page row.
    pub is_nested: bool,
}

impl Row {
    fn main(target: SwapTarget, label: String, is_current: bool, is_nested: bool) -> Row {
        Row {
            pick: Pick::Main(target),
            label,
            icon: Icon::Diamond,
            is_current,
            count: None,
            is_nested,
        }
    }
}

/// Draws the open picker, and runs what the user picked.
pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(mut open) = app.design_ui.picker.open.take() else {
        return;
    };
    if !super::is_design_board(app) {
        return;
    }
    let outcome = match &open.kind {
        Kind::Swap { .. } | Kind::SwapProperty { .. } | Kind::SlotFill { .. } => list_popover(app, ctx, &mut open),
        Kind::EditProperty { .. } | Kind::SlotPreferred { .. } => {
            super::component_property_popover::show(app, ctx, &mut open)
        }
    };
    open.is_fresh = false;
    match outcome {
        Outcome::Keep => app.design_ui.picker.open = Some(open),
        Outcome::Close => {}
        Outcome::Pick(pick) => {
            if let Some(still_open) = apply(app, open, pick) {
                app.design_ui.picker.open = Some(still_open);
            }
        }
    }
}

/// What a frame of a picker decided.
pub enum Outcome {
    Keep,
    Close,
    Pick(Pick),
}

/// Runs a pick. Returns the picker when it stays open (a fold or unfold).
fn apply(app: &mut FrankApp, mut open: Open, pick: Pick) -> Option<Open> {
    match pick {
        Pick::TogglePage(page) => {
            if !open.expanded.remove(&page) {
                open.expanded.insert(page);
            }
            return Some(open);
        }
        Pick::ToggleAll => {
            open.shows_all = !open.shows_all;
            return Some(open);
        }
        Pick::SelectSlot => {
            if let Kind::SlotFill { slot } = open.kind {
                app.sel.set(slot);
            }
        }
        Pick::ResetSlot => {
            if let Kind::SlotFill { slot } = open.kind {
                actions::reset(app, slot, Some(vec![components::Group::Slot]), None);
            }
        }
        Pick::Main(target) => match &open.kind {
            Kind::Swap { instances } => actions::swap(app, instances, target),
            Kind::SwapProperty { instances, property } => {
                if let SwapTarget::Local(main) = target {
                    actions::set_property(app, instances, property, PropertyValue::Component(main));
                }
            }
            Kind::SlotFill { slot } => {
                if let SwapTarget::Local(main) = target {
                    fill_slot(app, *slot, main);
                }
            }
            Kind::EditProperty { .. } | Kind::SlotPreferred { .. } => {}
        },
    }
    None
}

/// Puts an instance of `main` in the instance's copy of a slot.
pub fn fill_slot(app: &mut FrankApp, slot: Id, main: Id) {
    let component = ComponentSpec {
        component: Some(NodeRef::Id(main)),
        ..ComponentSpec::default()
    };
    let node = NodeSpec {
        node_type: NodeType::Instance,
        key: None,
        props: NodeProps::default(),
        children: Vec::new(),
        component,
    };
    let insert = InsertOp {
        parent: Some(NodeRef::Id(slot)),
        index: None,
        node,
    };
    super::components::apply_ops(app, vec![DesignOp::Insert(insert)], None);
}

// ------------------------------------------------------------------ the list

/// A title row and its close button.
fn title_bar(ui: &mut Ui, title: &str) -> bool {
    let mut is_closed = false;
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(title)
                .font(theme::semibold(theme::UI_MD))
                .color(theme::text_primary()),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            is_closed = widgets::icon_button(ui, Icon::X, IconButtonSize::Small, false, "Close").clicked();
        });
    });
    is_closed
}

/// The title of a picker for the kind it is.
fn title_of(app: &FrankApp, kind: &Kind) -> String {
    match kind {
        Kind::Swap { .. } | Kind::SwapProperty { .. } => "Swap instance".to_owned(),
        Kind::SlotFill { slot } => {
            let name = app.doc.item(*slot).map_or("", |item| item.name.as_str());
            format!("Fill slot · {name}")
        }
        Kind::EditProperty { .. } => "Edit property".to_owned(),
        Kind::SlotPreferred { .. } => "Preferred components".to_owned(),
    }
}

fn list_popover(app: &mut FrankApp, ctx: &egui::Context, open: &mut Open) -> Outcome {
    super::assets::refresh_library_pages(app);
    let lines = lines(app, open);
    let pickable: Vec<&Row> = lines
        .iter()
        .filter_map(|line| if let Line::Row(row) = line { Some(row) } else { None })
        .collect();
    open.cursor = open.cursor.min(pickable.len().saturating_sub(1));
    let (up, down, enter, escape) = ctx.input_mut(|input| {
        let none = Modifiers::NONE;
        (
            input.consume_key(none, Key::ArrowUp),
            input.consume_key(none, Key::ArrowDown),
            input.consume_key(none, Key::Enter),
            input.consume_key(none, Key::Escape),
        )
    });
    if up {
        open.cursor = open.cursor.saturating_sub(1);
    }
    if down && open.cursor + 1 < pickable.len() {
        open.cursor += 1;
    }
    let title = title_of(app, &open.kind);
    let mut picked = None;
    let mut is_closed = escape;
    let area = egui::Area::new(egui::Id::unique("fc-component-picker"))
        .order(egui::Order::Foreground)
        .fixed_pos(open.at)
        .constrain(true)
        .show(ctx, |ui| {
            widgets::popover_frame().show(ui, |ui| {
                ui.set_width(PICKER_WIDTH);
                ui.spacing_mut().item_spacing.y = 4.0;
                is_closed |= title_bar(ui, &title);
                let search = widgets::Input::search(&mut open.query)
                    .hint("Search components")
                    .width(PICKER_WIDTH);
                let response = search.show(ui);
                if open.is_fresh {
                    response.request_focus();
                }
                if response.changed() {
                    open.cursor = 0;
                }
                ui.spacing_mut().item_spacing.y = 0.0;
                egui::ScrollArea::vertical()
                    .max_height(LIST_HEIGHT)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        picked = paint_lines(ui, &lines, open.cursor);
                    });
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(KEYS_HINT)
                        .font(theme::regular(theme::UI_XS))
                        .color(theme::text_secondary()),
                );
            });
        });
    if picked.is_none() && enter {
        picked = pickable.get(open.cursor).map(|row| row.pick.clone());
    }
    let is_outside_click = !open.is_fresh
        && ctx.input(|input| input.pointer.any_pressed())
        && ctx
            .pointer_interact_pos()
            .is_some_and(|pointer| !area.response.rect.contains(pointer));
    match picked {
        Some(pick) => Outcome::Pick(pick),
        None if is_closed || is_outside_click => Outcome::Close,
        None => Outcome::Keep,
    }
}

/// Paints the lines; returns the row clicked.
fn paint_lines(ui: &mut Ui, lines: &[Line], cursor: usize) -> Option<Pick> {
    let mut picked = None;
    let mut index = 0;
    for line in lines {
        match line {
            Line::Title(text) => {
                let (rect, _) = ui.allocate_exact_size(vec2(PICKER_WIDTH, TITLE_HEIGHT), Sense::hover());
                let font = theme::medium(theme::UI_XS);
                let at = rect.left_center() + vec2(ROW_INSET, 0.0);
                ui.painter()
                    .text(at, Align2::LEFT_CENTER, text, font, theme::text_secondary());
            }
            Line::Separator => widgets::menu_separator(ui),
            Line::Row(row) => {
                let is_highlighted = index == cursor;
                if paint_row(ui, row, is_highlighted).clicked() {
                    picked = Some(row.pick.clone());
                }
                index += 1;
            }
        }
    }
    picked
}

fn paint_row(ui: &mut Ui, row: &Row, is_highlighted: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(PICKER_WIDTH, ROW_HEIGHT), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &row.label));
    if is_highlighted || response.hovered() {
        ui.painter().rect_filled(rect, theme::RADIUS_SM, theme::bg_hover());
    }
    let painter = ui.painter();
    let nested = if row.is_nested { ROW_INSET * 2.0 } else { 0.0 };
    let icon_rect = Rect::from_center_size(
        egui::pos2(
            rect.left() + ROW_INSET + nested + theme::ICON_SIZE / 2.0,
            rect.center().y,
        ),
        egui::Vec2::splat(theme::ICON_SIZE),
    );
    let icon_color = if row.icon == Icon::Diamond {
        theme::selection_component()
    } else {
        theme::icon_default()
    };
    icons::paint(painter, icon_rect, row.icon, icon_color);
    let label_at = egui::pos2(icon_rect.right() + ROW_GAP, rect.center().y);
    let font = theme::regular(theme::UI_MD);
    painter.with_clip_rect(rect.shrink2(vec2(0.0, 0.0))).text(
        label_at,
        Align2::LEFT_CENTER,
        &row.label,
        font,
        theme::text_primary(),
    );
    if row.is_current {
        let check = Rect::from_center_size(
            egui::pos2(rect.right() - ROW_INSET - theme::ICON_SIZE / 2.0, rect.center().y),
            egui::Vec2::splat(theme::ICON_SIZE),
        );
        icons::paint(painter, check, Icon::Check, theme::icon_default());
    }
    if let Some(count) = row.count {
        let at = egui::pos2(rect.right() - ROW_INSET, rect.center().y);
        painter.text(
            at,
            Align2::RIGHT_CENTER,
            count.to_string(),
            theme::regular(theme::UI_SM),
            theme::text_secondary(),
        );
    }
    response
}

// ------------------------------------------------------------------ what the list holds

/// Whether `query` (lowercase) matches `label`.
fn is_match(query: &str, label: &str) -> bool {
    query.is_empty() || label.to_lowercase().contains(query)
}

/// This page's mains, as swap targets with their pickers' labels.
fn local_mains(doc: &Document) -> Vec<(Id, String)> {
    doc.items
        .iter()
        .filter(|item| components::is_main(item) && components::linked(item).is_none())
        .map(|item| (item.id, main_label(doc, item)))
        .collect()
}

/// The main the instance shows now (or the property's value), as a swap target.
fn current_target(doc: &Document, kind: &Kind) -> Option<SwapTarget> {
    match kind {
        Kind::Swap { instances } => {
            let main = doc.item(*instances.first()?).and_then(components::instance)?.main;
            match doc.item(main).and_then(components::linked) {
                Some(link) => Some(SwapTarget::Page(link.page, link.source)),
                None => Some(SwapTarget::Local(main)),
            }
        }
        Kind::SwapProperty { instances, property } => {
            let inner = doc.item(*instances.first()?).and_then(components::instance)?;
            let value = inner.properties.get(property).cloned().or_else(|| {
                components::definitions(doc, inner.main)
                    .into_iter()
                    .find(|d| d.name == *property)
                    .map(|d| d.default)
            });
            match value {
                Some(PropertyValue::Component(main)) => Some(SwapTarget::Local(main)),
                _ => None,
            }
        }
        Kind::SlotFill { .. } | Kind::EditProperty { .. } | Kind::SlotPreferred { .. } => None,
    }
}

/// The components that come first: an instance-swap property's preferred values, or a slot's.
fn preferred_of(doc: &Document, kind: &Kind) -> Vec<Id> {
    match kind {
        Kind::SwapProperty { instances, property } => {
            let Some(inner) = instances
                .first()
                .and_then(|id| doc.item(*id))
                .and_then(components::instance)
            else {
                return Vec::new();
            };
            let definitions = components::definitions(doc, inner.main);
            definitions
                .into_iter()
                .find(|definition| definition.name == *property)
                .map(|d| d.preferred)
                .unwrap_or_default()
        }
        Kind::SlotFill { slot } => slot_preferred(doc, *slot),
        Kind::Swap { .. } | Kind::EditProperty { .. } | Kind::SlotPreferred { .. } => Vec::new(),
    }
}

/// The preferred components of a slot of an instance (stored on the main that holds the slot).
pub fn slot_preferred(doc: &Document, slot: Id) -> Vec<Id> {
    let Some(ComponentRole::Part(part)) = doc.item(slot).and_then(|item| item.component.as_ref()) else {
        return Vec::new();
    };
    let Some(instance) = actions::root_instance_of(doc, slot) else {
        return Vec::new();
    };
    let Some(inner) = doc.item(instance).and_then(components::instance) else {
        return Vec::new();
    };
    match doc.item(inner.main).and_then(components::role) {
        Some(ComponentRole::Main(main)) => main.slot_preferred.get(&part.source).cloned().unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// Every line of the list for the picker's kind and query, in the order they are drawn.
fn lines(app: &FrankApp, open: &Open) -> Vec<Line> {
    let doc = &app.doc;
    let query = open.query.to_lowercase();
    let current = current_target(doc, &open.kind);
    let locals = local_mains(doc);
    let is_current = |target: SwapTarget| current == Some(target);
    let mut lines = Vec::new();
    let preferred = preferred_of(doc, &open.kind);
    let shown_preferred: Vec<&(Id, String)> = preferred
        .iter()
        .filter_map(|id| locals.iter().find(|(local, _)| local == id))
        .filter(|(_, label)| is_match(&query, label))
        .collect();
    if !shown_preferred.is_empty() {
        lines.push(Line::Title("Preferred".to_owned()));
        for (id, label) in &shown_preferred {
            let target = SwapTarget::Local(*id);
            lines.push(Line::Row(Row::main(target, label.clone(), is_current(target), false)));
        }
    }
    let is_slot = matches!(open.kind, Kind::SlotFill { .. });
    if is_slot && query.is_empty() {
        lines.push(Line::Separator);
        let all = Row {
            pick: Pick::ToggleAll,
            label: "All components".to_owned(),
            icon: Icon::DiamondsFour,
            is_current: false,
            count: Some(locals.len()),
            is_nested: false,
        };
        lines.push(Line::Row(all));
        if open.shows_all {
            for (id, label) in &locals {
                lines.push(Line::Row(Row::main(SwapTarget::Local(*id), label.clone(), false, true)));
            }
        }
        let select = Row {
            pick: Pick::SelectSlot,
            label: "Select slot".to_owned(),
            icon: Icon::RectangleDashed,
            is_current: false,
            count: None,
            is_nested: false,
        };
        let reset = Row {
            pick: Pick::ResetSlot,
            label: "Reset slot".to_owned(),
            icon: Icon::ArrowCounterClockwise,
            ..select.clone()
        };
        lines.push(Line::Row(select));
        lines.push(Line::Row(reset));
        return lines;
    }
    let others: Vec<&(Id, String)> = locals
        .iter()
        .filter(|(id, label)| !preferred.contains(id) && is_match(&query, label))
        .collect();
    if !others.is_empty() {
        lines.push(Line::Title("This page".to_owned()));
        for (id, label) in others {
            let target = SwapTarget::Local(*id);
            lines.push(Line::Row(Row::main(target, label.clone(), is_current(target), false)));
        }
    }
    if !matches!(open.kind, Kind::Swap { .. }) {
        // A property value and a slot fill name a main of this page; another page's components come through Swap.
        return lines;
    }
    let pages = super::assets::library_pages(app);
    let mut page_lines = Vec::new();
    for page in pages {
        let page_matches = is_match(&query, &page.name);
        let entries: Vec<_> = page
            .entries
            .iter()
            .filter(|entry| page_matches || is_match(&query, &entry.label))
            .collect();
        if entries.is_empty() {
            continue;
        }
        let is_open = open.expanded.contains(&page.board) || !query.is_empty();
        let row = Row {
            pick: Pick::TogglePage(page.board),
            label: page.name.clone(),
            icon: if is_open { Icon::CaretDown } else { Icon::CaretRight },
            is_current: false,
            count: Some(entries.len()),
            is_nested: false,
        };
        page_lines.push(Line::Row(row));
        if is_open {
            for entry in entries {
                let target = SwapTarget::Page(page.board, entry.main);
                page_lines.push(Line::Row(Row::main(
                    target,
                    entry.label.clone(),
                    is_current(target),
                    true,
                )));
            }
        }
    }
    if !page_lines.is_empty() {
        lines.push(Line::Title("Other pages".to_owned()));
        lines.extend(page_lines);
    }
    lines
}
